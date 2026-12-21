import { start } from './editor.js';
const content = document.querySelector('#bundle').textContent.split('\n');
const local = location.protocol === 'http:' && location.hostname === '127.0.0.1';
const paired = local && /^\/session\/[0-9a-f]{48}\/$/.test(location.pathname);
// WorkBuddy's browser tab is a top-level page, even when docked next to chat.
const view = local && location.pathname === '/view/';
const studio = local && location.pathname === '/studio/';
const dock = studio && /^#dock=([a-f0-9]{48})$/.exec(location.hash)?.[1];
const buddy = document.documentElement.hasAttribute('data-buddy');
const panel = buddy || studio || view || paired || (local && location.pathname === '/canvas/');
const embedded = panel && !buddy && !studio && parent !== window;
const ticket = panel && /^#join=([a-f0-9]{48})$/.exec(location.hash)?.[1];
if (ticket) history.replaceState(null, '', location.pathname);
async function request(command, body) {
  const res = await fetch(command, {
    signal: AbortSignal.timeout(10000),
    method: 'POST',
    credentials: 'omit',
    redirect: 'error',
    headers: { 'Content-Type': dock ? 'text/plain' : 'application/json' },
    body: JSON.stringify(body),
    referrerPolicy: 'origin',
  });
  if (!res.ok) throw Object.assign(Error('无法连接本地工作区'), { status: res.status });
  return res.json();
}
start({
  panel,
  buddy,
  studio,
  dock,
  onStudio(callback) {
    if (!embedded) return;
    window.addEventListener('message', (event) => {
      if (
        event.source === parent &&
        event.data?.type === 'openpencil-canvas/studio' &&
        /^[a-f0-9]{48}$/.test(event.data.studio)
      )
        callback(event.data.studio);
    });
  },
  embedded,
  expand() {
    parent.postMessage({ type: 'openpencil-canvas/expand' }, '*');
  },
  ticket,
  resume: view && !ticket && history.state?.viewKey,
  remember: (viewKey) => {
    if (studio) {
      try {
        sessionStorage.setItem('op-view-' + dock, viewKey);
      } catch {}
    } else history.replaceState({ viewKey }, '', '/view/');
  },
  live: (action, data) =>
    dock
      ? request('/dock/' + action, { ...data, receive: dock })
      : request('/live/' + action, data),
  mounted(ok) {
    if (embedded)
      parent.postMessage(
        { type: ok ? 'openpencil-canvas/mounted' : 'openpencil-canvas/error' },
        '*',
      );
  },
  asset: (i) => content[i],
  onTheme(receive) {
    if (!embedded) return;
    const listener = (event) => {
      if (event.source === parent && event.data?.type === 'openpencil-canvas/theme')
        receive(event.data.colorScheme);
    };
    window.addEventListener('message', listener);
    parent.postMessage({ type: 'openpencil-canvas/ready' }, '*');
    return () => window.removeEventListener('message', listener);
  },
  ...(paired
    ? {
        initial: () => request('initial', {}),
        poll: (id) => request('poll', { id }),
        resolve: (id, applied) => request('resolve', { id, applied }),
      }
    : {}),
});
