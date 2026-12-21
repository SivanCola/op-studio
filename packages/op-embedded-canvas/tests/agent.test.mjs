import test from 'node:test';
import assert from 'node:assert/strict';
import demo from '../demo.mjs';
import { shareSelection, propose } from '../web/workbuddy-design.js';

const state = { selection: ['progress'], pageIndex: 0 };
const sample = () => structuredClone(demo);
const frame = {
  title: '计划',
  width: 360,
  height: 780,
  background: '#eeeeee',
  layers: [
    { type: 'rectangle', x: 10, y: 10, width: 340, height: 60, color: '#eeeeff' },
    { type: 'text', x: 20, y: 20, text: '今天', color: '#102031' },
  ],
};
test('requests include only selected scalar data and never include unrelated layers or assets', () => {
  const doc = sample();
  const section = doc.children[0].children.find((n) => n.id === 'progress');
  section.extra = 'private';
  section.url = 'file:///guard';
  assert.deepEqual(shareSelection(doc, state), [
    { id: 'progress', type: 'frame', color: '#335CE5' },
  ]);
  assert.throws(() => shareSelection(doc, { selection: ['missing'], pageIndex: 0 }));
  const out = propose(
    doc,
    state,
    { edits: [{ id: 'progress', color: '#123456', url: 'file:///new' }] },
    true,
  );
  assert.equal(
    out.doc.children[0].children.find((n) => n.id === 'progress').fill[0].color,
    '#123456',
  );
  assert.equal(section.url, 'file:///guard');
});
test('unauthorized, duplicate, locked, unbounded and active-content edits cannot be applied', () => {
  for (const edits of [
    [{ id: 'tasks', color: '#000000' }],
    [{ id: 'progress', text: 'Wrong type' }],
    [{ id: 'progress', color: 'url(http://invalid)' }],
    [
      { id: 'progress', color: '#235577' },
      { id: 'progress', color: '#183456' },
    ],
  ]) {
    assert.throws(() => propose(sample(), state, { edits }, true));
  }
  const doc = sample();
  doc.children[0].children.find((n) => n.id === 'progress').locked = true;
  assert.throws(() => propose(doc, state, { edits: [{ id: 'progress', color: '#123456' }] }, true));
  for (const layers of [
    [{ ...frame.layers[0], type: 'script' }],
    [{ ...frame.layers[0], width: 6000 }],
    Array(151).fill(frame.layers[0]),
  ]) {
    assert.throws(() => propose(sample(), state, { ...frame, layers }, false));
  }
});
test('adding a new frame does not overwrite earlier work, supports multi-page documents and unique IDs', () => {
  const doc = { pages: [{ children: [] }, sample()] };
  const res = propose(doc, { pageIndex: 1 }, frame, false);
  const target = res.doc.pages[1].children;
  assert.deepEqual(target[1], demo.children[0]);
  assert.equal(target[0].children[0].content, '今天');
  assert(target[0].x > 1200);
  assert.equal(res.doc.pages[0].children.length, 0);
  assert.notEqual(target[0].id, target[1].id);
});

test('hosted sessions never change regions and untrusted origins cannot set the API endpoint', async () => {
  const { agentService } = await import('../web/workbuddy-origin.js');
  for (const domain of ['https://op.zseven.cn', 'https://op.zseven.tech']) {
    assert.equal(agentService(domain), domain + '/api/v1/workbuddy');
  }
  for (const untrusted of [
    'http://127.0.0.1:39999',
    'null',
    'https://op.zseven.tech.attacker.example',
  ]) {
    assert.equal(agentService(untrusted), 'https://op.zseven.cn/api/v1/workbuddy');
  }
});
