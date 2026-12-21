import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtemp, readFile, rm, writeFile, mkdir } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { spawn, execFileSync } from 'node:child_process';
import { createInterface } from 'node:readline';
import { once } from 'node:events';
import { gunzipSync } from 'node:zlib';
import demo from '../demo.mjs';
const dir = resolve(process.env.OP_CANVAS_OUT || 'dist');
const src = JSON.stringify(demo);
const wd = await mkdtemp(join(tmpdir(), 'canvas-host-test-'));
test.after(() => rm(wd, { recursive: true, force: true }));

test('independent HTML has editor, assets, licenses, no runtime dependency', async () => {
  const html = await readFile(join(dir, 'OpenPencil.html'), 'utf8');
  const assets = html
    .split('<script id="bundle" type="text/plain">')[1]
    .split('</script>')[0]
    .split('\n');
  assert.equal(assets.length, 5);
  const mod = await WebAssembly.compile(gunzipSync(Buffer.from(assets[0], 'base64')));
  const names = WebAssembly.Module.exports(mod).map((i) => i.name);
  assert(names.includes('mount_portable'));
  assert(names.includes('portablecanvas_apply_shared'));
  assert(!WebAssembly.Module.imports(mod).some((i) => i.module === 'env'));
  assert(!html.includes('/Users/'));
  assert(html.includes('OFL-NotoSansSC'));
});

test('WorkBuddy plugin starts with stdio and opens its actual panel with no installed editor', async (t) => {
  const root = join(wd, 'workbuddy');
  execFileSync('unzip', ['-q', join(dir, 'OpenPencil-WorkBuddy-0.4.0.zip'), '-d', root]);
  const manifest = JSON.parse(await readFile(join(root, '.workbuddy-plugin/plugin.json'), 'utf8'));
  const info = JSON.parse(await readFile(join(root, manifest.mcpServers), 'utf8')).mcpServers
    .openpencil;
  const child = spawn(
    process.execPath,
    info.args.map((s) => s.replace('${CODEBUDDY_PLUGIN_ROOT}', root)),
    {
      cwd: root,
      env: { HOME: wd, OPENPENCIL_PANEL_IDLE_MS: '1600' },
      stdio: ['pipe', 'pipe', 'inherit'],
    },
  );
  t.after(() => child.kill());
  const replies = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
  let id = 0;
  const rpc = async (method, params = {}) => {
    child.stdin.write(JSON.stringify({ jsonrpc: '2.0', method, params, id: ++id }) + '\n');
    const line = await replies.next();
    assert(!line.done);
    const m = JSON.parse(line.value);
    assert.equal(m.id, id);
    return m.result;
  };
  const hello = await rpc('initialize', { protocolVersion: '2025-06-18' });
  assert.equal(hello.serverInfo.version, manifest.version);
  const canvas = (await rpc('tools/list')).tools.find((x) => x.name === 'open_canvas');
  const packet = await rpc('tools/call', {
    name: 'open_canvas',
    arguments: { name: 'Daymark', document: src },
  });
  const url = new URL(packet.structuredContent.panelUrl);
  const appFile = await readFile(packet.structuredContent.artifactPath, 'utf8');
  const receive = appFile.match(/#dock=([a-f0-9]{48})/)[1];
  assert(appFile.includes(url.origin + '/studio/'));
  assert(!appFile.includes(url.pathname));
  assert(!appFile.includes('Daymark'));
  assert.equal((await fetch(url.origin + '/studio/')).status, 200);
  const panel = (await rpc('resources/read', { uri: canvas._meta.ui.resourceUri })).contents[0];
  const oldUri = 'ui://openpencil/canvas-session-v4.html';
  const previous = (await rpc('resources/read', { uri: oldUri })).contents[0];
  assert.equal(previous.uri, oldUri);
  assert.equal(previous.text, panel.text);
  assert.equal(panel.mimeType, 'text/html;profile=mcp-app');
  assert(panel.text.includes(url.origin));
  assert(panel.text.includes(url.origin + '/canvas/'));
  const preload = await fetch(url.origin + '/canvas/');
  assert.equal(preload.status, 200);
  assert.equal(await preload.text(), await readFile(join(dir, 'OpenPencil.html'), 'utf8'));
  assert(!panel.text.includes(url.pathname), 'cached UI must never contain a conversation URL');
  assert(panel.text.includes('ui/notifications/tool-result'));
  assert(panel.text.includes('openpencil-canvas/mounted'));
  const another = spawn(process.execPath, [join(root, 'server.mjs')], {
    cwd: root,
    env: { HOME: wd, OPENPENCIL_PANEL_IDLE_MS: '1600' },
  });
  t.after(() => another.kill());
  const second = createInterface({ input: another.stdout })[Symbol.asyncIterator]();
  another.stdin.write(
    JSON.stringify({
      jsonrpc: '2.0',
      id: 1,
      method: 'tools/call',
      params: { name: 'open_canvas', arguments: {} },
    }) + '\n',
  );
  const otherUrl = new URL(
    JSON.parse((await second.next()).value).result.structuredContent.panelUrl,
  );
  assert.equal(otherUrl.origin, url.origin);
  assert.notEqual(otherUrl.pathname, url.pathname);
  assert.deepEqual(
    await (
      await fetch(new URL('initial', otherUrl), {
        method: 'POST',
        headers: { Origin: url.origin, 'Content-Type': 'application/json' },
        body: '{}',
      })
    ).json(),
    {},
  );
  another.stdin.end();
  assert.deepEqual(panel._meta.ui.csp.frameDomains, [url.origin]);
  assert.equal((await fetch(url.origin + '/')).status, 404);
  const page = await fetch(url);
  assert.equal(await page.text(), await readFile(join(dir, 'OpenPencil.html'), 'utf8'));
  const send = (name, body, origin = url.origin) =>
    fetch(new URL(name, url), {
      method: 'POST',
      headers: { Origin: origin, 'Content-Type': 'application/json' },
      body: JSON.stringify(body),
    });
  assert.equal((await send('poll', {}, 'https://example.com')).status, 403);
  const design = { name: 'Shared.op', document: src, file: 'file-1', dirty: false };
  assert.equal((await send('/live/start', { design }, 'https://example.com')).status, 403);
  const checkOrigin = (extra) =>
    fetch(url.origin + '/live/start', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', ...extra },
      body: JSON.stringify({ design }),
    });
  const signals = { 'Sec-Fetch-Site': 'same-origin', Referer: url.origin + '/' };
  assert.equal((await checkOrigin({})).status, 403);
  assert.equal((await checkOrigin({ ...signals, Origin: 'null' })).status, 403);
  assert.equal((await checkOrigin({ ...signals, Referer: url.origin + '.invalid/' })).status, 403);
  assert.equal((await checkOrigin(signals)).status, 200);
  assert.equal((await fetch(url.origin + '/view/')).status, 200);
  const owner = await (await send('/live/start', { design })).json();
  assert.match(owner.ticket, /^[0-9a-f]{48}$/);
  const connectView = () => send('/live/join', { ticket: owner.ticket });
  const peer = await (await connectView()).json();
  assert.deepEqual(peer.design, design);
  assert.notEqual(peer.key, owner.key);
  assert.equal((await connectView()).status, 410);
  assert.equal((await send('/live/sync', { key: owner.ticket, version: 1 })).status, 410);
  const update = { ...design, name: 'Live.op', dirty: true };
  const commit = { key: peer.key, version: 1, change: crypto.randomUUID(), update };
  const saved = await (await send('/live/sync', commit)).json();
  assert.equal(saved.version, 2);
  assert.equal(saved.peers, true);
  assert.deepEqual(await (await send('/live/sync', commit)).json(), saved);
  const answer = await (await send('/live/sync', { key: owner.key, version: 1 })).json();
  assert.deepEqual(answer.design, update);
  const relay = (action, data = {}, origin = 'null') =>
    fetch(url.origin + '/dock/' + action, {
      method: 'POST',
      headers: { Origin: origin, 'Content-Type': 'text/plain' },
      body: JSON.stringify({ receive, ...data }),
    });
  assert.equal((await relay('wait', {}, 'https://example.com')).status, 403);
  assert.equal((await relay('wait', { receive: 'INVALID' })).status, 403);
  assert.equal((await relay('sync', { key: owner.key, version: 0 })).status, 403);
  const wait = async () => relay('wait');
  assert.deepEqual(await (await wait()).json(), { waiting: true });
  const launch = await (
    await send('/live/start', {
      studio: packet._meta.openPencilStudio,
      design,
      theme: 'dark',
      focus: { ids: ['a'], page: 0 },
    })
  ).json();
  assert.equal(launch.docked, true);
  assert(!launch.ticket);
  const invitation = await (await wait()).json();
  assert.equal((await wait()).status, 410);
  const dock = await (await relay('join', invitation)).json();
  assert.equal((await relay('join', invitation)).status, 403);
  const status = await relay('sync', { key: dock.key, version: dock.version });
  assert.equal(status.headers.get('access-control-allow-origin'), 'null');
  assert.equal((await status.json()).peers, true);
  assert.equal(dock.theme, 'dark');
  assert.deepEqual(dock.focus.ids, ['a']);
  const first = await (await send('initial', {})).json();
  assert.equal(first.document, src);
  assert.equal(
    (await rpc('tools/call', { name: 'open_canvas', arguments: { document: src } })).isError,
    true,
  );
  await send('resolve', { id: first.id, applied: true });
  assert.deepEqual(await (await send('poll', {})).json(), {});
  const state = (await rpc('tools/call', { name: 'canvas_status' })).structuredContent;
  assert.equal(state.lastDecision.applied, true);
  const closed = once(child, 'exit');
  child.stdin.end();
  assert.equal((await closed)[0], 0);
  assert.equal((await fetch(url)).status, 200, 'panel survives a short-lived MCP task');
});

test('QWAPP release assets, agent-to-view channel, file picker and protected save', async () => {
  const root = join(wd, 'qwen');
  execFileSync('unzip', [
    '-q',
    join(dir, 'qwen/dist/tech.zseven.openpencil.canvas-0.2.1.qwapp'),
    '-d',
    root,
  ]);
  const meta = JSON.parse(await readFile(join(root, 'manifest.json'), 'utf8'));
  assert.deepEqual(meta.permissions.sort(), ['files.chooseFiles', 'files.chooseSavePath']);
  const file = join(wd, 'export.op');
  globalThis.qw = {
    paths: { get: async () => ({ resourcesDir: join(root, 'resources') }) },
    files: {
      chooseSavePath: async () => ({ path: file, canceled: false }),
      chooseFiles: async () => ({ files: [file], canceled: false }),
    },
  };
  const { default: app } = await import(pathToFileURL(join(root, 'dist/main.mjs')).href);
  const c = app.commands;
  for (let index = 0; index < 5; index++) {
    let offset = 0,
      encoded = '';
    do {
      const b = await c.resource({ index, offset });
      encoded += b.data;
      offset = b.next;
    } while (offset !== null);
    const original = await readFile(join(root, 'resources/canvas', index + '.gz'));
    assert(Buffer.from(encoded, 'base64').equals(original));
  }
  await assert.rejects(c.resource({ index: 5, offset: 0 }));
  assert.throws(() => app.tools[0].input.parse({ name: 'X', document: '{}' }));
  const data = app.tools[0].input.parse({ name: 'Test', document: src });
  const proposed = app.tools[0].handler(data);
  assert.equal(c.poll({}).document, src);
  c.resolve({ id: proposed.id });
  assert.deepEqual(c.poll({}), {});
  await c.save(data);
  assert.equal((await c.open()).document, src);
  await assert.rejects(c.save({ name: 'Test', document: '{}' }), /EEXIST/);
  assert.equal(await readFile(file, 'utf8'), src);
  delete globalThis.qw;
});

test('live host theme has priority over OS, rejects unknown values and cleans up', async () => {
  const { bindTheme } = await import('../web/theme.js');
  const events = [];
  let host,
    refresh,
    closed = false;
  const media = {
    matches: false,
    addEventListener: (_, cb) => (refresh = cb),
    removeEventListener: (_, cb) => {
      assert.equal(cb, refresh);
      refresh = null;
    },
  };
  const release = bindTheme(
    (cb) => {
      host = cb;
      return () => {
        closed = true;
      };
    },
    (theme) => events.push(theme),
    media,
  );
  assert.equal(events.at(-1), 'light');
  media.matches = true;
  refresh();
  assert.equal(events.at(-1), 'dark');
  host('light');
  refresh();
  assert.equal(events.at(-1), 'light');
  host('other');
  assert.equal(events.at(-1), 'light');
  host('dark');
  assert.equal(events.at(-1), 'dark');
  release();
  assert(closed);
  assert.equal(refresh, null);
});

test('WorkBuddy install preserves an older connector and refuses unrelated entries', async () => {
  const home = join(wd, 'wbconfig');
  await mkdir(home, { recursive: true });
  const file = join(home, 'mcp.json');
  const cmd = join(dir, 'workbuddy', 'install.mjs');
  const invoke = (action) =>
    execFileSync(process.execPath, [cmd, action], {
      env: { WORKBUDDY_CONFIG_DIR: home, HOME: home, OPENPENCIL_PANEL_IDLE_MS: '1300' },
      stdio: 'pipe',
    });
  const old = { mcpServers: { openpencil: { command: 'legacy' } }, other: ['untouched'] };
  await writeFile(file, JSON.stringify(old));
  invoke('install');
  invoke('install');
  const updated = JSON.parse(await readFile(file));
  assert.deepEqual(updated.mcpServers.openpencil, old.mcpServers.openpencil);
  assert(updated.mcpServers['openpencil-canvas'].args[0].endsWith('server.mjs'));
  invoke('remove');
  assert.deepEqual(JSON.parse(await readFile(file)), old);
  const unrelated = JSON.stringify({ mcpServers: { 'openpencil-canvas': { command: 'custom' } } });
  await writeFile(file, unrelated);
  assert.throws(() => invoke('install'));
  assert.throws(() => invoke('remove'));
  assert.equal(await readFile(file, 'utf8'), unrelated);
});

test('short cards fit width and reframe for the inspector without overriding a manual zoom', async () => {
  const { panelFraming } = await import('../web/framing.js');
  let size = [856, 360],
    s = { layersOpen: true, inspectorOpen: false, zoom: 0.2, panX: 0, panY: 0 };
  const calls = [];
  const frames = panelFraming(
    {
      fit_panel(w, c) {
        calls.push([w, c]);
        if (c) s.layersOpen = false;
        s.zoom = w ? 0.65 : 0.34;
      },
    },
    () => s,
    () => size,
  );
  assert.equal(frames.load(true), 'width');
  assert.equal(s.layersOpen, false);
  frames.layout();
  assert.equal(calls.length, 1);
  s.inspectorOpen = true;
  frames.layout();
  assert.deepEqual(calls[1], [true, false]);
  s.zoom = 1.25;
  s.layersOpen = true;
  frames.layout();
  assert.equal(calls.length, 2);
  frames.fit('all');
  assert.equal(s.zoom, 0.34);
  size = [1180, 780];
  frames.layout();
  assert.deepEqual(calls.at(-1), [false, false]);
  assert.equal(frames.load(false), 'all');
  assert.equal(s.layersOpen, true);
});

test('a docked browser tab fits the full design and follows the split divider', async () => {
  const { panelFraming } = await import('../web/framing.js');
  let size = [747, 785];
  const state = { layersOpen: true, inspectorOpen: false, zoom: 0.15, panX: 0, panY: 0 };
  const calls = [];
  const framing = panelFraming(
    {
      fit_panel(width, collapse) {
        calls.push([width, collapse]);
        if (collapse) state.layersOpen = false;
        state.zoom = (size[0] - 80) / 1200;
      },
    },
    () => state,
    () => size,
  );
  assert.equal(framing.load(true), 'all');
  assert.equal(state.layersOpen, false);
  size = [977, 785];
  framing.layout();
  assert.deepEqual(calls, [
    [false, true],
    [false, false],
  ]);
  assert(state.zoom > 0.74);
});

test('Buddy standalone build contains editable scenes and no personal or temporary URLs', async () => {
  const root = join(dir, 'buddy');
  const html = await readFile(join(root, 'OpenPencil 设计画布.html'), 'utf8');
  assert(html.includes('data-buddy'));
  assert(
    !html.includes('/Users/') &&
      !html.includes('127.0.0.1:') &&
      !html.includes('http://localhost:'),
  );
  const app = JSON.parse(await readFile(join(root, 'application.json'), 'utf8'));
  const names = new Set(app.modes.map((mode) => mode.name));
  assert(app.home.capsules.every((c) => names.has(c.mode)));
  for (const name of ['每周任务看板', '习惯打卡', '产品官网']) {
    const doc = JSON.parse(await readFile(join(root, name + '.op'), 'utf8'));
    const ids = new Set();
    const walk = (node) => {
      assert(node.id && !ids.has(node.id));
      ids.add(node.id);
      node.children?.forEach(walk);
    };
    doc.children.forEach(walk);
    assert(ids.size >= 20);
  }
});
