// Local stdio connector. A random, per-installation origin keeps the cached MCP
// Apps CSP valid. A private conversation key isolates each open document.
import { fork } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { createInterface } from 'node:readline';
import { setTimeout as delay } from 'node:timers/promises';
import { once } from 'node:events';
import { endpoint, sign } from './endpoint.mjs';

const { origin, key } = await endpoint();
const nonce = randomBytes(24).toString('hex');
async function available() {
  const challenge = randomBytes(16).toString('hex');
  try {
    const res = await fetch(origin + '/check/' + challenge, {
      signal: AbortSignal.timeout(1400),
      redirect: 'error',
    });
    if (res.ok && (await res.text()) === sign(key, 'panel:' + challenge)) return true;
  } catch (e) {
    if (e.cause?.code === 'ECONNREFUSED') return false;
    throw e;
  }
  throw Error('The OpenPencil port is in use by a different service');
}
async function ensurePanel() {
  if (await available()) return;
  const worker = fork(new URL('./panel-host.mjs', import.meta.url), [], {
    stdio: ['ignore', 'ignore', 'ignore', 'ipc'],
    detached: true,
    env: {
      HOME: process.env.HOME,
      USERPROFILE: process.env.USERPROFILE,
      SystemRoot: process.env.SystemRoot,
      OPENPENCIL_PANEL_IDLE_MS: process.env.OPENPENCIL_PANEL_IDLE_MS,
    },
  });
  worker.disconnect();
  worker.unref();
  for (let i = 0; i < 50; i++) {
    await delay(50);
    if (await available()) return;
  }
  throw Error('OpenPencil canvas failed to start');
}
const input = createInterface({ input: process.stdin, crlfDelay: Infinity });
async function dispatch(message) {
  // The stdio client can outlive an idle panel. Check before, never replay a tool call.
  await ensurePanel();
  const body = JSON.stringify({ nonce, message });
  const res = await fetch(origin + '/rpc', {
    method: 'POST',
    redirect: 'error',
    signal: AbortSignal.timeout(10000),
    headers: { 'Content-Type': 'application/json', 'X-OpenPencil-Auth': sign(key, body) },
    body,
  });
  if (!res.ok) throw Error('Local canvas request failed');
  const data = await res.text();
  if (sign(key, 'reply:' + data) !== res.headers.get('x-openpencil-auth'))
    throw Error('Unrecognized canvas response');
  return JSON.parse(data);
}
for await (const line of input) {
  if (!line.trim()) continue;
  let m, reply;
  try {
    if (line.length > 4500000) throw Error('Request too large');
    m = JSON.parse(line);
    if (!Object.hasOwn(m, 'id')) continue;
    reply = await dispatch(m);
  } catch {
    reply = {
      jsonrpc: '2.0',
      id: m?.id ?? null,
      error: {
        code: -32603,
        message: 'Unable to process request. Check the local OpenPencil service.',
      },
    };
  }
  if (!process.stdout.write(JSON.stringify(reply) + '\n')) await once(process.stdout, 'drain');
}
