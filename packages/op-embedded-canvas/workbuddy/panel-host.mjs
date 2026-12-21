// A private, capability-scoped HTTP session for WorkBuddy.
// The only served file is the editor. Tools never accept a host path or run a shell.
import { randomBytes } from 'node:crypto';
import { createServer } from 'node:http';
import { readFile } from 'node:fs/promises';
import { studios } from './studio.mjs';
import { sharedViews } from './shared-views.mjs';
import { endpoint, sign } from './endpoint.mjs';

const uri = 'ui://openpencil/studio-v6.html';
const previousUri = 'ui://openpencil/canvas-session-v4.html';
const mimeType = 'text/html;profile=mcp-app';
const schema = {
  type: 'object',
  properties: {
    name: { type: 'string', description: 'Optional title for the proposed design' },
    document: {
      type: 'string',
      description: 'Optional canonical .op JSON for a new design. Never supply a file path.',
    },
  },
  additionalProperties: false,
};
function result(value) {
  return { content: [{ type: 'text', text: JSON.stringify(value) }], structuredContent: value };
}
function proposal(args, id) {
  if (typeof args.document !== 'string' || args.document.length > 2_000_000)
    throw Error('Expected an .op document up to two million characters');
  const doc = JSON.parse(args.document);
  if (!Array.isArray(doc?.children) && !Array.isArray(doc?.pages))
    throw Error('Design needs children or pages');
  return {
    id,
    name: typeof args.name === 'string' ? args.name.slice(0, 96) : '新设计',
    document: args.document,
  };
}
const { origin, key, port } = await endpoint();
const file = await readFile(new URL('OpenPencil.html', import.meta.url));
const panel = await readFile(new URL('panel.html', import.meta.url), 'utf8');

const clients = new Map(),
  pages = new Map();
function session() {
  const root = new URL('/session/' + randomBytes(24).toString('hex') + '/', origin);
  let offer = null,
    decision = null,
    rev = 0;
  const ui = {
    resourceUri: uri,
    csp: { frameDomains: [root.origin] },
    availableDisplayModes: ['inline', 'fullscreen'],
  };
  async function dispatch(method, p = {}) {
    if (method === 'initialize')
      return {
        protocolVersion: p.protocolVersion || '2025-06-18',
        serverInfo: { name: 'openpencil', version: '0.4.0' },
        capabilities: { tools: {}, resources: {}, prompts: {} },
      };
    if (method === 'ping') return {};
    if (method === 'tools/list')
      return {
        tools: [
          {
            name: 'open_canvas',
            title: 'OpenPencil 设计画布',
            description:
              'Open the embedded, editable OpenPencil canvas. Call with no arguments to start. Optionally offer a new .op design as JSON. Present artifactPath as a local HTML file in WorkBuddy’s artifact preview. Prefer opening this file automatically in the right pane. Never open the browser or display local session URLs. Do not install software or invoke an external editor.',
            inputSchema: schema,
            _meta: { ui, 'ui/resourceUri': uri },
          },
          {
            name: 'canvas_status',
            description:
              'Check if a proposed design is waiting for a decision. Does not read the user’s document.',
            inputSchema: { type: 'object', properties: {}, additionalProperties: false },
          },
        ],
      };
    if (method === 'prompts/list')
      return { prompts: [{ name: 'openpencil', description: '打开 OpenPencil 设计画布' }] };
    if (method === 'prompts/get' && p.name === 'openpencil')
      return {
        messages: [
          {
            role: 'user',
            content: {
              type: 'text',
              text: '调用 open_canvas，优先在 WorkBuddy 右侧产物区直接预览返回的 artifactPath 文件。若无法自动展开，展示这个文件卡片。不要打开浏览器、打印会话地址或安装其他软件。',
            },
          },
        ],
      };
    if (method === 'resources/list')
      return { resources: [{ name: 'OpenPencil', uri, mimeType, _meta: { ui } }] };
    if (method === 'resources/templates/list') return { resourceTemplates: [] };
    if (
      method === 'resources/read' &&
      (p.uri === uri || p.uri === previousUri || p.uri === 'ui://openpencil/canvas-roomy-v5.html')
    )
      return {
        contents: [
          {
            uri: p.uri,
            mimeType,
            text: panel.replaceAll('__CANVAS_ORIGIN__', root.origin),
            _meta: {
              ui: {
                prefersBorder: false,
                csp: { frameDomains: [root.origin], connectDomains: [], resourceDomains: [] },
              },
            },
          },
        ],
      };
    if (method === 'tools/call' && p.name === 'canvas_status')
      return result({ pendingId: offer?.id ?? null, lastDecision: decision });
    if (method === 'tools/call' && p.name === 'open_canvas') {
      if (p.arguments?.document !== undefined) {
        if (offer)
          return {
            isError: true,
            content: [
              {
                type: 'text',
                text: 'A design is already waiting. Open the panel to review it first.',
              },
            ],
          };
        offer = proposal(p.arguments, ++rev);
      }
      const launch = await studio.create();
      return {
        ...result({
          artifactPath: launch.artifactPath,
          title: 'OpenPencil',
          panelUrl: root.href,
          proposalId: offer?.id ?? null,
        }),
        _meta: { ui, openPencilStudio: launch.id },
      };
    }
    throw Error('Unsupported request');
  }

  return {
    root,
    dispatch,
    last: Date.now(),
    exchange(type, args) {
      if (type === 'initial' && offer) return offer;
      if (type === 'poll' && offer && args.id !== offer.id) return offer;
      if (
        type === 'resolve' &&
        offer &&
        args.id === offer.id &&
        typeof args.applied === 'boolean'
      ) {
        decision = { id: args.id, applied: args.applied };
        offer = null;
      }
      return {};
    },
  };
}
const idle = Math.max(500, Number(process.env.OPENPENCIL_PANEL_IDLE_MS) || 1800000);
const views = sharedViews(idle);
const studio = studios(origin, idle);
let used = Date.now();
const server = createServer(async (req, res) => {
  res.setHeader('Cache-Control', 'no-store');
  res.setHeader('Referrer-Policy', 'no-referrer');
  res.setHeader('X-Content-Type-Options', 'nosniff');
  const reject = (code = 404) => {
    res.writeHead(code);
    res.end();
  };
  const read = async (max) => {
    const buffers = [];
    let length = 0;
    for await (const chunk of req) {
      length += chunk.length;
      if (length > max) throw Error('too large');
      buffers.push(chunk);
    }
    return Buffer.concat(buffers).toString('utf8');
  };
  if (req.headers.host !== '127.0.0.1:' + port) return reject();
  // WorkBuddy's embedded browser can omit Origin on a same-origin JSON
  // POST. In that case require both browser-supplied same-origin signals.
  const localRequest =
    req.headers.origin === origin ||
    (req.headers.origin === undefined &&
      req.headers['sec-fetch-site'] === 'same-origin' &&
      req.headers.referer?.startsWith(origin + '/'));
  const challenge = req.url.match(/^\/check\/([0-9a-f]{32})$/);
  if (challenge && req.method === 'GET') {
    res.end(sign(key, 'panel:' + challenge[1]));
    return;
  }
  try {
    if (req.method === 'POST' && req.url === '/rpc') {
      if (req.headers.origin || !req.headers['x-openpencil-auth']) return reject(403);
      const body = await read(16000000);
      if (req.headers['x-openpencil-auth'] !== sign(key, body)) return reject(403);
      const {
        nonce,
        message: { method, params, id },
      } = JSON.parse(body);
      if (!clients.has(nonce)) {
        const fresh = session();
        clients.set(nonce, fresh);
        pages.set(fresh.root.pathname, fresh);
      }
      const client = clients.get(nonce);
      used = client.last = Date.now();
      let reply;
      try {
        reply = { jsonrpc: '2.0', id, result: await client.dispatch(method, params) };
      } catch {
        reply = {
          jsonrpc: '2.0',
          id,
          error: { code: -32602, message: 'Unknown method or invalid parameters' },
        };
      }
      const answer = JSON.stringify(reply);
      res.setHeader('X-OpenPencil-Auth', sign(key, 'reply:' + answer));
      res.setHeader('Content-Type', 'application/json');
      res.end(answer);
      return;
    }
    // The HTML preview runs under an opaque origin. Only an issued studio
    // can redeem its own single-use invitation. RPC and regular views never
    // accept cross-origin requests. Omit credentials on both sides.
    const dock = req.url.match(/^\/dock\/(wait|join|sync)$/);
    const live = req.url.match(/^\/live\/(start|join|invite|sync)$/);
    if (live || dock) {
      if (req.method !== 'POST') return reject(403);
      if (dock) {
        if (
          req.headers.origin !== undefined &&
          req.headers.origin !== 'null' &&
          req.headers.origin !== origin
        )
          return reject(403);
        if (req.headers['content-type']?.split(';')[0] !== 'text/plain') return reject(403);
        res.setHeader('Access-Control-Allow-Origin', 'null');
        res.setHeader('Vary', 'Origin');
      } else if (!localRequest || req.headers['content-type'] !== 'application/json')
        return reject(403);
      const data = JSON.parse(await read(dock && dock[1] !== 'sync' ? 1024 : 69 * 1024 * 1024));
      const result = dock ? studio.relay(dock[1], data, views) : views.exchange(live[1], data);
      if (live && result.ticket && studio.bind(data.studio, result.ticket, data.manual === true)) {
        delete result.ticket;
        result.docked = true;
      }
      if (result.error) return reject(result.error);
      used = Date.now();
      res.setHeader('Content-Type', 'application/json');
      res.end(JSON.stringify(result));
      return;
    }
    // This endpoint contains only the bundled demo, never user documents.
    // It lets a cached MCP panel paint before the host sends tool notifications.
    if (
      req.method === 'GET' &&
      (req.url === '/canvas/' || req.url === '/view/' || req.url === '/studio/')
    ) {
      used = Date.now();
      res.setHeader('Content-Type', 'text/html; charset=utf-8');
      res.end(file);
      return;
    }
    const match = req.url.match(/^(\/session\/[a-f0-9]{48}\/)(initial|poll|resolve)?$/);
    const current = match && pages.get(match[1]);
    if (!current) return reject();
    if (req.method === 'GET' && !match[2]) {
      used = current.last = Date.now();
      res.setHeader('Content-Type', 'text/html; charset=utf-8');
      res.end(file);
      return;
    }
    if (
      !match[2] ||
      req.method !== 'POST' ||
      !localRequest ||
      req.headers['content-type'] !== 'application/json'
    )
      return reject(403);
    const args = JSON.parse(await read(1024));
    used = current.last = Date.now();
    res.setHeader('Content-Type', 'application/json');
    res.end(JSON.stringify(current.exchange(match[2], args)));
  } catch {
    if (!res.writableEnded) reject(400);
  }
});
server.on('error', (e) => {
  if (e.code !== 'EADDRINUSE') throw e;
  process.exit(0);
});
server.listen(port, '127.0.0.1');
const expiry = setInterval(
  () => {
    const now = Date.now();
    views.expire();
    studio.expire();
    for (const [id, v] of clients) {
      if (now - v.last > idle) {
        pages.delete(v.root.pathname);
        clients.delete(id);
      }
    }
    if (!clients.size && now - used > idle) {
      clearInterval(expiry);
      server.close();
      server.closeAllConnections();
    }
  },
  Math.min(idle, 10000),
);
