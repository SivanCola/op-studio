// Keep design data in this user's loopback process. The app never exposes these
// keys through MCP. A one-use invitation becomes a private key for a single view.
import { randomBytes } from 'node:crypto';

const token = () => randomBytes(24).toString('hex');
const maxDocument = 32 * 1024 * 1024;
const ticketLifetime = 120000;

function design(value) {
  if (typeof value?.document !== 'string' || Buffer.byteLength(value.document) > maxDocument)
    throw Error('Invalid design size');
  const doc = JSON.parse(value.document);
  if (!Array.isArray(doc?.children) && !Array.isArray(doc?.pages)) throw Error('Invalid design');
  return {
    name: String(value.name || '新设计').slice(0, 100),
    document: value.document,
    dirty: value.dirty === true,
    file: String(value.file || '').slice(0, 64),
  };
}

function selected(focus) {
  if (
    !Number.isSafeInteger(focus?.page) ||
    focus.page < 0 ||
    !Array.isArray(focus.ids) ||
    focus.ids.length > 20000 ||
    !focus.ids.every((id) => typeof id === 'string' && id.length <= 512)
  )
    return undefined;
  return { page: focus.page, ids: focus.ids };
}
export function sharedViews(idle, now = Date.now) {
  const rooms = new Set();
  function expire() {
    for (const room of rooms) {
      if (now() - room.last > idle) rooms.delete(room);
      else if (room.inviteUntil <= now()) room.ticket = null;
    }
  }
  function invite(room) {
    room.ticket = token();
    room.inviteUntil = now() + ticketLifetime;
    return { ticket: room.ticket };
  }
  function exchange(action, data) {
    expire();
    if (action === 'start') {
      if (rooms.size >= 12) return { error: 429 };
      const key = token();
      const room = {
        design: design(data.design),
        owner: key,
        theme: data.theme === 'dark' ? 'dark' : 'light',
        focus: selected(data.focus),
        version: 1,
        last: now(),
        change: null,
        views: new Map([[key, now()]]),
      };
      rooms.add(room);
      return { key, version: 1, ...invite(room) };
    }
    if (action === 'join') {
      const room = data.ticket && [...rooms].find((r) => r.ticket === data.ticket);
      if (!room) return { error: 410 };
      room.ticket = null;
      const key = token();
      room.last = now();
      room.views.set(key, now());
      return {
        key,
        version: room.version,
        design: room.design,
        theme: room.theme,
        focus: room.focus,
      };
    }
    const room = [...rooms].find((r) => r.views.has(data.key));
    if (!room) return { error: 410 };
    room.last = now();
    room.views.set(data.key, room.last);
    if (action === 'invite') return invite(room);
    if (action !== 'sync' || !Number.isSafeInteger(data.version)) return { error: 400 };
    const peers = [...room.views].some(([key, seen]) => key !== data.key && now() - seen < 10000);
    // Conditional writes prevent two overlapping edits from silently winning
    // over each other. Retry an acknowledged write without applying it twice.
    if (data.update && data.version === room.version) {
      if (!/^[a-f0-9-]{36}$/.test(data.change)) return { error: 400 };
      room.design = design(data.update);
      room.change = data.change;
      room.version++;
    }
    if (room.owner === data.key && ['light', 'dark'].includes(data.theme)) room.theme = data.theme;
    if (data.version === room.version || (data.update && data.change === room.change)) {
      if (data.focus) room.focus = selected(data.focus) ?? room.focus;
    }
    const result = {
      version: room.version,
      peers,
      change: room.change,
      theme: room.theme,
      focus: room.focus,
    };
    if (data.version !== room.version && (!data.update || room.change !== data.change))
      result.design = room.design;
    return result;
  }
  return { exchange, expire };
}
