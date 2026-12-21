// A native HTML artifact is a view, never a second source of document data.
// Its private, per-launch rendezvous expires with the local process.
import { randomBytes } from 'node:crypto';
import { mkdir, mkdtemp, writeFile } from 'node:fs/promises';
import { homedir } from 'node:os';
import { join } from 'node:path';

const random = () => randomBytes(24).toString('hex');
export function studios(origin, idle, now = Date.now) {
  const slots = new Map();
  function expire() {
    for (const [id, slot] of slots) if (now() - slot.created > idle) slots.delete(id);
  }
  async function create() {
    expire();
    const id = random(),
      receive = random();
    const folder = join(homedir(), '.workbuddy-openpencil', 'studios');
    await mkdir(folder, { recursive: true, mode: 0o700 });
    const dir = await mkdtemp(join(folder, 'canvas-'));
    const artifactPath = join(dir, 'OpenPencil 设计画布.html');
    const html = `<!doctype html><html lang="zh-CN"><meta charset="UTF-8">
<meta name="referrer" content="no-referrer"><title>OpenPencil 设计画布</title>
<style>html,body,iframe{display:block;margin:0;border:none;height:100%;width:100%;overflow:hidden}body{background:#fafafa}</style>
<iframe title="OpenPencil 设计画布" src="${origin}/studio/#dock=${receive}" allow="fullscreen" referrerpolicy="no-referrer"></iframe></html>`;
    await writeFile(artifactPath, html, { mode: 0o600, flag: 'wx' });
    slots.set(id, { receive, created: now() });
    return { id, artifactPath };
  }
  function relay(action, data, views) {
    const { receive } = data;
    if (!/^[a-f0-9]{48}$/.test(receive)) return { error: 403 };
    expire();
    const pair = [...slots].find(([, slot]) => slot.receive === receive);
    if (!pair) return { error: 410 };
    const [, slot] = pair;
    if (action === 'sync') {
      if (!slot.key || slot.key !== data.key) return { error: 403 };
      slot.created = now();
      return views.exchange('sync', data);
    }
    if (action === 'join') {
      if (!slot.claim || slot.claim !== data.ticket) return { error: 403 };
      const result = views.exchange('join', data);
      if (result.key) {
        slot.key = result.key;
        slot.claim = null;
      }
      return result;
    }
    if (action !== 'wait' || slot.key || slot.claim) return { error: 410 };
    slot.seen = now();
    if (!slot.ticket) return { waiting: true };
    slot.claim = slot.ticket;
    return { ticket: slot.ticket };
  }
  function bind(id, ticket, manual) {
    expire();
    // Legacy cached cards have no tool result. Only a deliberate click can
    // pair one to a single waiting local artifact. Never guess among several.
    const candidates = [...slots.values()].filter(
      (s) => !s.ticket && s.seen !== undefined && now() - s.seen < 5000,
    );
    const slot = id ? slots.get(id) : manual && candidates.length === 1 ? candidates[0] : null;
    if (!slot || slot.ticket) return false;
    slot.ticket = ticket;
    return true;
  }
  return { create, relay, bind, expire };
}
