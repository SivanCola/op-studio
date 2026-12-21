import { bindAgent } from './workbuddy-agent.js';
import { sharedView } from './shared.js';
import { panelFraming } from './framing.js';
import { bindTheme } from './theme.js';
import init, { mount_portable } from './op_host_web.js';
import { bindTemplates } from './templates.js';
import { icon, files, demo, templates } from './catalog.js';

const el = (id) => document.getElementById(id);
const max = 32 * 1024 * 1024;
const clean = (name) =>
  String(name || '新设计')
    .replace(/[\\/:*?"<>|\p{Cc}]/gu, '-')
    .slice(0, 96)
    .replace(/\.op$/i, '');
const key = (state) => [state.generation, state.revision].join('/');
let live, fileId, editor, baseline, pending, timer, transport, framing, frameTimer;
const status = () => JSON.parse(editor.status());
const notice = (message) => {
  clearTimeout(timer);
  el('notice').textContent = String(message);
  el('notice').hidden = false;
  timer = setTimeout(() => {
    el('notice').hidden = true;
  }, 5000);
};
function guard() {
  if (key(status()) === baseline) return Promise.resolve(true);
  const modal = el('confirm');
  if (modal.open) return Promise.resolve(false);
  modal.returnValue = 'cancel';
  return new Promise((resolve) => {
    modal.addEventListener('close', () => resolve(modal.returnValue === 'discard'), { once: true });
    modal.showModal();
  });
}
function load(json, name) {
  if (typeof json !== 'string' || new Blob([json]).size > max)
    throw Error('仅支持 32 MB 以内的 .op 文件');
  const doc = JSON.parse(json);
  if (!doc || (!Array.isArray(doc.children) && !Array.isArray(doc.pages)))
    throw Error('文件缺少 OpenPencil 页面或图层');
  editor.open(json);
  if (transport.panel && !transport.buddy) fileId = crypto.randomUUID();
  editor.set_theme(document.documentElement.dataset.theme === 'dark');
  el('title').textContent = clean(name) + '.op';
  if (framing) markFit(framing.load(baseline === undefined));
  baseline = key(status());
  refresh();
}
function refresh() {
  const current = status();
  const dirty = key(current) !== baseline;
  el('state').textContent = dirty
    ? '已修改 · 请另存'
    : current.selection.length
      ? '已选 ' + current.selection.length + ' 层'
      : '本地画布';
  return current;
}
async function select(file) {
  if (!file) return;
  try {
    if (file.size > max) throw Error('文件超过 32 MB');
    const text = await file.text();
    if (await guard()) load(text, file.name);
  } catch (e) {
    notice('无法打开文件 · ' + e.message);
  }
}
async function save() {
  try {
    const data = editor.snapshot(),
      name = el('title').textContent;
    const token = key(status());
    if (transport?.save) {
      await transport.save(name, data);
      baseline = token;
      notice('已保存 ' + name);
    } else if (window.showSaveFilePicker && window.top === window) {
      const handle = await window.showSaveFilePicker({
        suggestedName: name,
        types: [{ description: 'OpenPencil', accept: { 'application/json': ['.op'] } }],
      });
      const stream = await handle.createWritable();
      await stream.write(data);
      await stream.close();
      baseline = token;
      notice('已保存 ' + name);
    } else {
      const url = URL.createObjectURL(new Blob([data], { type: 'application/octet-stream' }));
      const a = document.createElement('a');
      a.href = url;
      a.download = name;
      document.body.append(a);
      a.click();
      a.remove();
      setTimeout(() => URL.revokeObjectURL(url), 60000);
      notice('已请求导出，请在下载列表中确认文件');
    }
  } catch (e) {
    if (e.name !== 'AbortError') notice('导出失败 · ' + e.message);
  }
}
function markFit(mode) {
  for (const id of ['wide', 'fit'])
    el(id).setAttribute('aria-pressed', String(mode === (id === 'wide' ? 'width' : 'all')));
}
function checkLayout() {
  if (!framing || document.hidden) return;
  clearTimeout(frameTimer);
  frameTimer = setTimeout(() => framing.layout(), 70);
}
async function offerSplit(studio) {
  const split = el('split');
  if (split.disabled) return;
  split.disabled = true;
  try {
    const ticket = await live.invite(studio);
    if (!ticket) {
      el('large-window').hidden = true;
      if (!studio) notice('正在连接右侧设计画布…');
      return;
    }
    if (studio) return;
    const url = new URL('/view/#join=' + ticket, location.origin).href;
    el('window-link').href = el('panel-address').value = url;
    el('large-window').hidden = false;
    el('panel-address').select();
  } catch (e) {
    notice(
      '无法连接本机同步服务 · ' +
        (e.status || e.name || '未知') +
        ' · ' +
        (window.origin === 'null' ? '隔离视图' : '本机视图') +
        '。请保留当前窗口并另存 .op。',
    );
  } finally {
    split.disabled = false;
  }
}
function connectView() {
  const pointers = new Set();
  const track = (event) => pointers.delete(event.pointerId);
  window.addEventListener('pointerdown', (e) => pointers.add(e.pointerId), true);
  window.addEventListener('pointerup', track, true);
  window.addEventListener('pointercancel', track, true);
  window.addEventListener('blur', () => pointers.clear());
  const dialog = el('conflict');
  el('backup').onclick = save;
  dialog.oncancel = (event) => event.preventDefault();
  return sharedView({
    request: transport.live,
    remember: transport.remember,
    theme: () => document.documentElement.dataset.theme,
    skin: (theme) => transport.receiveTheme?.(theme),
    focus: () => {
      const state = status();
      return { page: state.pageIndex, ids: state.selection };
    },
    follow({ page, ids }) {
      editor.follow_selection(page, JSON.stringify(ids));
      checkLayout();
      refresh();
    },
    busy: () => pointers.size > 0 || status().editing || el('confirm').open,
    stamp: () => [fileId, key(status()), baseline].join('/'),
    snapshot: () => ({
      name: el('title').textContent,
      document: editor.snapshot(),
      file: fileId,
      dirty: key(status()) !== baseline,
    }),
    apply(value) {
      if (fileId !== value.file) {
        load(value.document, value.name);
        fileId = value.file;
      } else {
        editor.apply_shared(value.document);
        checkLayout();
      }
      baseline = value.dirty ? null : key(status());
      refresh();
    },
    indicate(label, version) {
      const element = el('live');
      element.hidden = false;
      element.textContent = label;
      element.dataset.ready = label === '已同步';
      element.title = version ? '当前共享版本 ' + version : label;
      if (label === '已同步' && element.dataset.paired !== 'true') {
        el('large-window').hidden = true;
        element.dataset.paired = 'true';
      }
      if (label === '等待连接') element.dataset.paired = 'false';
      if (label === '连接失效') notice('本机同步已过期，请另存设计，再重新分栏。');
    },
    choose() {
      return new Promise((resolve) => {
        dialog.addEventListener('close', () => resolve(dialog.returnValue), { once: true });
        dialog.showModal();
      });
    },
  });
}
function wirePanel() {
  el('fit').textContent = '全图';
  el('wide').hidden = false;
  el('expand').hidden = !transport.embedded && !document.fullscreenEnabled;
  el('split').hidden = !transport.embedded;
  el('split').onclick = () => offerSplit();
  transport.onStudio?.((id) => offerSplit(id));
  el('copy-address').onclick = async () => {
    const input = el('panel-address');
    input.select();
    try {
      await navigator.clipboard.writeText(input.value);
      notice('地址已复制，请粘贴到右侧浏览器。');
    } catch {
      notice('地址已选中，请按 ⌘C 或 Ctrl+C 复制。');
    }
  };
  el('wide').onclick = () => markFit(framing.fit('width'));
  el('expand').onclick = async () => {
    try {
      if (document.fullscreenElement) {
        await document.exitFullscreen();
        return;
      }
      if (document.fullscreenEnabled) {
        try {
          await document.documentElement.requestFullscreen();
          return;
        } catch {}
      }
      if (!transport.embedded) return notice('请点击 WorkBuddy 右上角的「进入全屏」。');
      const previous = innerHeight;
      transport.expand();
      setTimeout(() => {
        if (innerHeight > previous + 64 || document.fullscreenElement) return;
        offerSplit();
      }, 800);
    } catch (e) {
      notice('无法切换全屏 · ' + e.message);
    }
  };
  document.addEventListener('fullscreenchange', () => {
    el('expand').textContent = document.fullscreenElement ? '退出全屏' : '全屏';
    checkLayout();
  });
  el('close-link').onclick = () => {
    el('large-window').hidden = true;
  };
  el('window-link').onclick = () => {
    el('large-window').hidden = true;
  };
  for (const event of ['resize', 'pointerup', 'pointercancel', 'keyup', 'click'])
    window.addEventListener(event, checkLayout, true);
  document.addEventListener('visibilitychange', checkLayout);
}
function bind() {
  for (const b of document.querySelectorAll('header button')) b.disabled = false;
  el('new').onclick = async () => {
    if (await guard()) load('{"version":"1.1","children":[]}', '新设计');
  };
  el('fit').onclick = () => (framing ? markFit(framing.fit('all')) : editor.fit());
  if (framing) {
    wirePanel();
    bindAgent({
      editor,
      status,
      apply({ doc, frame }) {
        const serialized = JSON.stringify(doc);
        if (new Blob([serialized]).size > max) throw Error('文档过大');
        editor.apply_shared(serialized);
        if (frame) {
          editor.follow_selection(status().pageIndex, JSON.stringify([frame]));
          markFit(framing.fit('all'));
        }
        refresh();
        checkLayout();
        notice('已应用设计，可撤销。退出前请另存 .op。');
      },
    });
  }
  if (transport.studio || transport.buddy || (transport.panel && !transport.embedded))
    bindTemplates(templates, async (item) => {
      if (await guard()) load(JSON.stringify(item.doc), item.name);
    });
  el('save').onclick = save;
  el('pick').onclick = async () => {
    if (!transport.open) {
      el('file').click();
      return;
    }
    try {
      const file = await transport.open();
      if (!file.canceled && (await guard())) load(file.document, file.name);
    } catch (e) {
      notice('无法打开文件 · ' + e.message);
    }
  };
  el('file').onchange = (e) => {
    select(e.target.files[0]);
    e.target.value = '';
  };
  window.addEventListener('dragover', (e) => e.preventDefault());
  window.addEventListener('drop', (e) => {
    e.preventDefault();
    select(e.dataTransfer.files[0]);
  });
  window.addEventListener(
    'keydown',
    (e) => {
      if (el('wb-dialog').open) return;
      if ((e.ctrlKey || e.metaKey) && ['s', 'o'].includes(e.key.toLowerCase())) {
        e.preventDefault();
        e.stopImmediatePropagation();
        if (e.repeat) return;
        if (e.key.toLowerCase() === 's') save();
        else el('pick').click();
      }
    },
    true,
  );
  window.addEventListener('beforeunload', (e) => {
    if (key(status()) !== baseline) {
      e.preventDefault();
      e.returnValue = '';
    }
  });
  el('accept').onclick = async () => {
    if (pending && (await guard())) {
      try {
        load(pending.document, pending.name);
        await resolveOffer(true);
      } catch (e) {
        notice('无法打开 · ' + e.message);
      }
    }
  };
  el('dismiss').onclick = () => resolveOffer(false);
}
async function resolveOffer(applied) {
  if (!pending) return;
  const id = pending.id;
  pending = null;
  el('offer').hidden = true;
  try {
    await transport.resolve(id, applied);
  } catch {
    notice('无法更新对话状态');
  }
}
async function tick() {
  try {
    if (!document.hidden) {
      refresh();
      if (transport?.poll) {
        const result = await transport.poll(pending?.id);
        if (result?.document && result.id !== pending?.id) {
          pending = result;
          el('offer-text').textContent = '收到设计 · ' + clean(result.name);
          el('offer').hidden = false;
        }
      }
    }
  } catch {
    if (!transport?.warned) {
      notice('连接中断，仍可本地编辑和另存');
      if (transport) transport.warned = true;
    }
  } finally {
    setTimeout(tick, 1200);
  }
}
async function openStudio(host) {
  let saved;
  try {
    saved = sessionStorage.getItem('op-view-' + host.dock);
  } catch {}
  if (saved) {
    try {
      await live.resume(saved);
      return;
    } catch (e) {
      if (e.status !== 410) throw e;
    }
  }
  el('phase').textContent = '正在连接同一份设计…';
  el('boot').querySelector('progress').hidden = true;
  const solo = el('start-solo');
  solo.hidden = false;
  let alone = false;
  solo.onclick = () => {
    alone = true;
    solo.disabled = true;
  };
  for (;;) {
    if (alone) {
      load(JSON.stringify(demo), '示例 · 每周任务看板');
      el('live').hidden = false;
      el('live').textContent = '独立编辑';
      return;
    }
    let result;
    try {
      result = await host.live('wait', { receive: host.dock });
    } catch (e) {
      if (e.status !== 410) throw e;
      el('phase').textContent = '此分栏已结束。请从应用重新打开，或进入独立画布。';
      if (!alone)
        await new Promise((resolve) => solo.addEventListener('click', resolve, { once: true }));
      continue;
    }
    if (result.ticket) {
      await live.join(result.ticket);
      return;
    }
    el('phase').textContent = '请在左侧 OpenPencil 卡片点「分栏」，即可连接这份设计。';
    await new Promise((resolve) => setTimeout(resolve, 500));
  }
}
async function inflate(encoded) {
  const binary = atob(encoded);
  const zipped = Uint8Array.from(binary, (c) => c.charCodeAt(0));
  const decompressed = new Blob([zipped]).stream().pipeThrough(new DecompressionStream('gzip'));
  return new Uint8Array(await new Response(decompressed).arrayBuffer());
}
export async function start(host) {
  try {
    el('logo').src = 'data:image/png;base64,' + icon;
    transport = host;
    if (host.panel) document.documentElement.dataset.inline = 'true';
    const root = document.documentElement;
    const stopTheme = bindTheme(
      (receive) => {
        let previous;
        host.receiveTheme = (value) => {
          if (value !== previous) {
            previous = value;
            receive(value);
          }
        };
        return host.onTheme?.(receive);
      },
      (theme) => {
        root.dataset.theme = theme;
        root.style.colorScheme = theme;
        editor?.set_theme(theme === 'dark');
      },
    );
    window.addEventListener(
      'pagehide',
      (event) => {
        if (!event.persisted) stopTheme();
      },
      { once: true },
    );
    const data = {};
    for (const [i, name] of files.entries()) {
      el('phase').textContent = '载入编辑器与字体  ' + (i + 1) + ' / ' + files.length;
      const bytes = await inflate(await host.asset(i));
      if (i === 0) await init({ module_or_path: bytes });
      else data[name] = bytes;
    }
    const canvas = el('op');
    canvas.width = Math.max(1, canvas.clientWidth);
    canvas.height = Math.max(1, canvas.clientHeight);
    editor = await mount_portable('op', data);
    editor.set_theme(root.dataset.theme === 'dark');
    if (host.panel) framing = panelFraming(editor, status, () => [innerWidth, innerHeight]);
    if (host.panel && !host.buddy) live = connectView();
    const initial = await host.initial?.();
    if (host.dock) {
      await openStudio(host);
    } else if (host.resume) {
      await live.resume(host.resume);
    } else if (host.ticket) {
      try {
        await live.join(host.ticket);
      } catch (e) {
        if (e.status === 410) throw Error('地址已使用或已过期，请在原画布重新点「分栏」。');
        throw e;
      }
    } else if (initial?.document) {
      load(initial.document, initial.name);
      await host.resolve(initial.id, true);
    } else {
      const entry =
        host.buddy && templates.find((item) => item.name === decodeURI(location.hash.slice(1)));
      load(JSON.stringify(entry?.doc ?? demo), entry?.name ?? '示例 · 每周任务看板');
    }
    bind();
    el('boot').hidden = true;
    document.body.dataset.editor = 'ready';
    host.mounted?.(true);
    tick();
  } catch (e) {
    document.body.dataset.editor = 'error';
    host.mounted?.(false);
    el('phase').textContent = '无法启动画布 · ' + String(e).slice(0, 240);
    el('boot').querySelector('progress').hidden = true;
    console.error(e);
  }
}
