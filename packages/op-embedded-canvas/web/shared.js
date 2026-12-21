// Each view owns its camera and selection. Only committed document revisions
// travel to the loopback host. A local edit made during a fetch always wins
// the right to be reviewed before applying the incoming document.
export function sharedView({
  request,
  stamp,
  snapshot,
  apply,
  busy,
  indicate,
  choose,
  remember,
  focus,
  follow,
  theme,
  skin,
}) {
  let lastFocus,
    owner = false;
  function mirror(reply) {
    if (!owner && reply.theme) skin?.(reply.theme);
    if (reply.focus && JSON.stringify(reply.focus) !== JSON.stringify(focus?.()))
      follow?.(reply.focus);
    lastFocus = JSON.stringify(focus?.());
  }
  let key,
    version,
    sent,
    pending,
    interval,
    failed = false,
    running = false;
  function connect(reply, initial) {
    key = reply.key;
    lastFocus = JSON.stringify(focus?.());
    version = reply.version;
    sent = initial;
    indicate('等待连接');
    interval = setInterval(sync, 240);
  }
  function stop() {
    clearInterval(interval);
    key = pending = undefined;
  }
  async function invite(studio) {
    const options = { studio, manual: !studio };
    if (key) return (await request('invite', { key, ...options })).ticket;
    const initial = stamp();
    const reply = await request('start', {
      design: snapshot(),
      theme: theme?.(),
      focus: focus?.(),
      ...options,
    });
    owner = true;
    connect(reply, initial);
    return reply.ticket;
  }
  async function join(ticket) {
    const reply = await request('join', { ticket });
    apply(reply.design);
    mirror(reply);
    remember?.(reply.key);
    connect(reply, stamp());
  }
  async function resume(key) {
    const reply = await request('sync', { key, version: 0 });
    apply(reply.design);
    mirror(reply);
    connect({ key, version: reply.version }, stamp());
  }
  async function sync() {
    if (running || !key || busy()) return;
    running = true;
    try {
      const current = stamp();
      if (!pending && sent !== current) {
        pending = { change: crypto.randomUUID(), update: snapshot(), stamp: current };
        indicate('同步中');
      }
      const selection = focus?.();
      const before = JSON.stringify(selection);
      const reply = await request('sync', {
        focus: before !== lastFocus || pending ? selection : undefined,
        theme: owner ? theme?.() : undefined,
        key,
        version,
        update: pending?.update,
        change: pending?.change,
      });
      if (!key) return;
      const canFollow = !busy() && before === JSON.stringify(focus?.());
      if (reply.design) {
        if (busy()) return;
        if (stamp() !== sent) {
          const choice = await choose();
          if (choice === 'local') {
            // The user explicitly chose this revision, still conditional on
            // the version they reviewed. A third edit will conflict again.
            version = reply.version;
            pending = { change: crypto.randomUUID(), update: snapshot(), stamp: stamp() };
            return;
          }
          if (choice !== 'remote') return;
        }
        apply(reply.design);
        sent = stamp();
      } else if (pending) sent = pending.stamp;
      if (canFollow) mirror(reply);
      version = reply.version;
      pending = undefined;
      failed = false;
      indicate(stamp() !== sent ? '同步中' : reply.peers ? '已同步' : '等待连接', version);
    } catch (error) {
      if (error.status === 410) {
        stop();
        indicate('连接失效');
      } else if (!failed) {
        failed = true;
        indicate('同步中断');
      }
    } finally {
      running = false;
    }
  }
  return { invite, join, resume, sync, stop };
}
