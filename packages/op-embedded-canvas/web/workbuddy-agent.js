import { propose, shareSelection } from './workbuddy-design.js';

import { agentService } from './workbuddy-origin.js';
const service = agentService(location.origin);
const hosted = location.origin === new URL(service).origin && window.top === window;
const byId = (id) => document.getElementById('wb-' + id);
const messages = {
  configuration_pending: '服务尚未配置腾讯应用凭据，当前可继续本地编辑。',
  connect: '请先连接 WorkBuddy。',
  busy: '已有任务正在处理，请稍后重试。',
  invalid_selection: '请选择较少的图层，再试一次。',
  expired: '连接码已过期或已用过，请重新授权。',
  invalid_code: '请检查连接码。',
  task_unavailable: '未获得可用的云端会话，请检查授权或稍后重试。',
  invalid_design: '回复中没有可应用的设计，请尝试更明确的描述。',
  timeout: '等待回复超时，云端任务可能仍在运行。',
  agent_unavailable: '未收到完整的 Agent 回复，当前设计保持不变。',
};
function stamp(s) {
  return JSON.stringify([s.generation, s.revision, s.pageIndex, s.selection]);
}
export function bindAgent({ editor, status, apply }) {
  const dialog = byId('dialog'),
    button = byId('agent'),
    note = byId('note'),
    send = byId('send');
  let view = '',
    pending,
    controller,
    check,
    connected = false,
    selection = [],
    baseline;
  button.hidden = false;
  const request = async (path, body, signal = AbortSignal.timeout(12000)) => {
    const headers = {};
    if (body) headers['Content-Type'] = 'application/json';
    if (!hosted && view) headers.Authorization = 'Bearer ' + view;
    const response = await fetch(service + path, {
      method: body ? 'POST' : 'GET',
      body: body ? JSON.stringify(body) : undefined,
      headers,
      credentials: hosted ? 'same-origin' : 'omit',
      redirect: 'error',
      signal,
      referrerPolicy: 'origin',
    });
    const result = await response.json();
    if (!response.ok) {
      if (response.status === 401) {
        view = '';
        show(false, true);
      }
      throw Error(messages[result.error] ?? 'WorkBuddy 请求失败，请检查配置。');
    }
    return result;
  };
  function feedback(err) {
    note.textContent =
      err.name === 'TypeError' ? '无法连接 WorkBuddy 服务，请检查网络。' : err.message;
  }
  function show(active, configured) {
    connected = active;
    byId('login').hidden = active || !configured;
    byId('disconnect').hidden = !active;
    byId('badge').textContent = active ? '已连接' : configured ? '未连接' : '待开通';
    byId('pair').hidden = hosted || active || !configured;
    send.disabled = !active || !!controller || !!pending;
  }
  async function refresh() {
    try {
      const r = await request('/status');
      if (!dialog.open || controller || pending) return;
      show(r.connected, r.configured);
      note.textContent = !r.configured
        ? messages.configuration_pending
        : r.connected
          ? ''
          : messages.connect;
      if (r.connected) clearInterval(check);
    } catch (e) {
      feedback(e);
    }
  }
  function readContext() {
    const state = status();
    baseline = stamp(state);
    selection = [];
    if (byId('share').checked) selection = shareSelection(JSON.parse(editor.snapshot()), state);
    byId('details').textContent = selection
      .map((item) =>
        [item.type, item.id, item.text, item.color, item.fontSize]
          .filter((v) => v !== undefined)
          .join(' · '),
      )
      .join('\n');
    byId('details').hidden = !selection.length;
    send.textContent = selection.length ? '请求修改选区' : '生成新画板';
  }
  function reset() {
    pending = undefined;
    byId('preview').hidden = true;
    byId('compose').hidden = false;
    send.disabled = !connected;
  }
  button.addEventListener('click', () => {
    reset();
    byId('share').checked = false;
    byId('share').disabled = !status().selection.length;
    byId('label').textContent = byId('share').disabled
      ? '选中图层后，可在此修改选区'
      : '附上选区并仅修改这些图层';
    readContext();
    show(false, false);
    byId('badge').textContent = '检查连接';
    note.textContent = '';
    dialog.showModal();
    refresh();
  });
  byId('share').addEventListener('change', () => {
    try {
      readContext();
      note.textContent = '';
    } catch (e) {
      byId('share').checked = false;
      readContext();
      feedback(e);
    }
  });
  byId('login').href = service + '/oauth/start' + (hosted ? '' : '?mode=pair');
  byId('login').addEventListener('click', () => {
    if (hosted) {
      clearInterval(check);
      check = setInterval(refresh, 2500);
    }
  });
  byId('link').addEventListener('click', async () => {
    const code = byId('code').value.trim();
    byId('code').value = '';
    if (!/^[a-zA-Z0-9_-]{32}$/.test(code)) {
      note.textContent = messages.invalid_code;
      return;
    }
    try {
      view = (await request('/pair', { code })).view;
      await refresh();
    } catch (e) {
      feedback(e);
    }
  });
  byId('disconnect').addEventListener('click', async () => {
    try {
      await request('/disconnect', {});
      view = '';
      reset();
      show(false, true);
      note.textContent = '已断开本次授权会话。';
    } catch (e) {
      feedback(e);
    }
  });
  send.addEventListener('click', async () => {
    const prompt = byId('prompt').value.trim();
    if (!prompt) {
      byId('prompt').focus();
      return;
    }
    if (stamp(status()) !== baseline) {
      note.textContent = '画布已变化，请关闭后重新选择。';
      return;
    }
    const op = new AbortController();
    controller = op;
    send.disabled = true;
    byId('compose').hidden = true;
    byId('disconnect').hidden = true;
    note.textContent = '正在等待 WorkBuddy 云端任务返回设计…';
    try {
      const data = await request('/agent', { prompt, selection }, op.signal);
      if (op.signal.aborted) return;
      if (stamp(status()) !== baseline) throw Error('画布已经更新，本次结果未覆盖你的更改。');
      pending = propose(JSON.parse(editor.snapshot()), status(), data.proposal, !!selection.length);
      byId('summary').textContent = pending.summary.join('\n');
      byId('apply').textContent = pending.frame ? '添加到当前页' : '应用到选区';
      byId('preview').hidden = false;
      note.textContent = '';
    } catch (e) {
      if (!op.signal.aborted) {
        reset();
        feedback(e);
      }
    } finally {
      if (controller === op) {
        controller = null;
        send.disabled = !connected;
        byId('disconnect').hidden = !connected;
      }
    }
  });
  byId('back').addEventListener('click', reset);
  byId('apply').addEventListener('click', () => {
    if (!pending || stamp(status()) !== baseline || status().editing) {
      note.textContent = '当前设计已变化，请重新生成。';
      return;
    }
    try {
      apply(pending);
      byId('prompt').value = '';
      dialog.close();
    } catch {
      note.textContent = '无法应用这份设计，请检查图层内容。';
    }
  });
  byId('close').addEventListener('click', () => dialog.close());
  dialog.addEventListener('close', () => {
    clearInterval(check);
    controller?.abort();
    controller = null;
    pending = undefined;
    selection = [];
    byId('details').textContent = '';
    byId('code').value = '';
  });
}
