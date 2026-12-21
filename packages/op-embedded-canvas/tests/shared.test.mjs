import test from 'node:test';
import assert from 'node:assert/strict';
import { sharedViews } from '../workbuddy/shared-views.mjs';
import { sharedView } from '../web/shared.js';

const design = (name) => ({
  name,
  document: JSON.stringify({ children: [{ name }] }),
  file: 'test',
  dirty: true,
});
test('only invited views can read a revision, invitations expire before the shared document', () => {
  let time = 0;
  const { exchange } = sharedViews(1800000, () => time);
  const a = exchange('start', { design: design('A') });
  const b = exchange('start', { design: design('B') });
  assert.equal(exchange('join', { ticket: b.ticket }).design.name, 'B');
  assert.equal(exchange('sync', { key: b.key, version: 0 }).design.name, 'B');
  time += 120001;
  assert.equal(exchange('join', { ticket: a.ticket }).error, 410);
  assert.equal(exchange('sync', { key: a.key, version: 0 }).design.name, 'A');
  time += 1800001;
  assert.equal(exchange('sync', { key: a.key, version: 0 }).error, 410);
});
test('two live editors exchange commits, pause during input and ask before resolving races', async (t) => {
  const { exchange } = sharedViews(1800000);
  const pair = () => {
    const view = { value: 'First', active: false, conflicts: 0, pick: 'remote', revision: 0 };
    const client = sharedView({
      request: async (action, data) => exchange(action, data),
      stamp: () => view.value,
      busy: () => view.active,
      snapshot: () => design(view.value),
      apply: (state) => {
        view.value = state.name;
      },
      indicate: (_, version) => {
        view.revision = version;
      },
      choose: async () => {
        view.conflicts++;
        return view.pick;
      },
    });
    t.after(client.stop);
    return Object.assign(view, client);
  };
  const left = pair(),
    right = pair();
  await right.join(await left.invite());
  right.value = 'Right';
  await right.sync();
  left.active = true;
  await left.sync();
  assert.equal(left.value, 'First');
  left.active = false;
  await left.sync();
  assert.equal(left.value, 'Right');
  left.value = 'Left';
  await left.sync();
  await right.sync();
  assert.equal(right.value, 'Left');
  assert.equal(right.revision, 3);
  left.value = 'A';
  right.value = 'B';
  await left.sync();
  await right.sync();
  assert.equal(right.value, 'A');
  assert.equal(right.conflicts, 1);
  right.pick = 'local';
  left.value = 'C';
  right.value = 'D';
  await left.sync();
  await right.sync();
  await right.sync();
  await left.sync();
  assert.equal(left.value, 'D');
  assert.equal(right.conflicts, 2);
  assert.equal(left.conflicts, 0);
});
test('both views share the focused layer and follow the host palette without editing the document', async (t) => {
  const { exchange } = sharedViews(1800000);
  const make = (theme) => {
    const view = { theme, page: 0, ids: [], version: 0 };
    const client = sharedView({
      request: async (action, data) => exchange(action, data),
      stamp: () => 1,
      snapshot: () => design('one'),
      busy: () => false,
      apply: () => {},
      theme: () => view.theme,
      skin: (next) => (view.theme = next),
      focus: () => ({ page: view.page, ids: view.ids }),
      follow: ({ page, ids }) => {
        view.page = page;
        view.ids = ids;
      },
      indicate: (_, version) => (view.version = version),
    });
    t.after(client.stop);
    return Object.assign(view, client);
  };
  const left = make('light'),
    right = make('dark');
  left.ids = ['progress'];
  await right.join(await left.invite());
  assert.equal(right.theme, 'light');
  assert.deepEqual(right.ids, ['progress']);
  right.ids = ['title', 'subtitle'];
  right.page = 1;
  await right.sync();
  left.theme = 'dark';
  await left.sync();
  await right.sync();
  assert.deepEqual(left.ids, ['title', 'subtitle']);
  assert.equal(left.page, 1);
  assert.equal(right.theme, 'dark');
  left.ids = [];
  await left.sync();
  await right.sync();
  assert.deepEqual(right.ids, []);
  assert.equal(left.version, 1);
  assert.equal(right.version, 1);
});
