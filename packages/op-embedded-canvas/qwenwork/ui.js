import { contract } from './contract.js';
import { start } from './runtime.js';

async function boot() {
  await qw.connect({ timeout: 15000 });
  const client = await qw.app.connect(contract);
  qw.onteardown = () => {
    client.close();
    return {};
  };
  const c = client.commands;
  await start({
    onTheme(receive) {
      if (!qw.ui?.theme) return;
      receive(qw.ui.theme.get());
      return qw.ui.theme.onChange(receive);
    },
    async asset(index) {
      let offset = 0,
        parts = [];
      do {
        const chunk = await c.resource({ index, offset });
        if (
          typeof chunk.data !== 'string' ||
          (chunk.next !== null && typeof chunk.next !== 'number')
        )
          throw Error('Invalid canvas data');
        parts.push(chunk.data);
        offset = chunk.next === null ? null : Number(chunk.next);
      } while (offset !== null);
      return parts.join('');
    },
    open: () => c.open({}),
    async save(name, document) {
      const result = await c.save({ name, document });
      if (result.canceled) throw new DOMException('Canceled', 'AbortError');
      if (!result.saved) throw Error('未能写入文件');
    },
    poll: (id) => c.poll({ id: id ?? 0 }),
    resolve: (id, applied) => c.resolve({ id, applied }),
  });
}
boot().catch((e) => {
  document.getElementById('phase').textContent = '千问应用连接失败 · ' + e.message;
});
