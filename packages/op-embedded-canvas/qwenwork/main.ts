import type {} from 'qwenwork-open-sdk/qwenwork-app-desktop/globals/qw/main';
import { defineAppMain, defineAppTool } from 'qwenwork-open-sdk/qwenwork-app-desktop/main';
import { defineSchema } from 'qwenwork-open-sdk/qwenwork-app-desktop/contract';
import { readFile, writeFile, stat } from 'node:fs/promises';
import { join, basename } from 'node:path';
import { contract, record } from './contract.js';
const input = defineSchema<{ name: string; document: string }>({
  jsonSchema: {
    type: 'object',
    properties: {
      name: { type: 'string' },
      document: {
        type: 'string',
        description: 'Complete editable .op JSON, e.g. {"version":"1.1","children":[]}',
      },
    },
    required: ['name', 'document'],
    additionalProperties: false,
  },
  parse(value) {
    const v = record.parse(value);
    if (
      typeof v.name !== 'string' ||
      typeof v.document !== 'string' ||
      v.document.length > 2_000_000
    )
      throw Error('Invalid proposal');
    const doc = JSON.parse(v.document);
    if (!Array.isArray(doc?.children) && !Array.isArray(doc?.pages))
      throw Error('Missing pages or layers');
    return { name: v.name.slice(0, 96), document: v.document };
  },
});
let next = 0,
  offer: { id: number; name: string; document: string } | null = null;
const propose = defineAppTool({
  name: 'canvas.propose',
  description:
    'Offer an editable .op design in OpenPencil. The user chooses whether to open it. Does not save or replace any file.',
  input,
  output: record,
  handler(data) {
    if (offer) throw Error('A design is already awaiting review');
    offer = { ...data, id: ++next };
    return { id: offer.id, awaitingUser: true };
  },
});
const filters = [{ name: 'OpenPencil', extensions: ['op'] }];
const limit = 32 * 1024 * 1024;
const chunks = new Map<number, Buffer>();
export default defineAppMain({
  contract,
  tools: [propose],
  commands: {
    async resource({ index, offset }) {
      if (
        typeof index !== 'number' ||
        !Number.isInteger(index) ||
        index < 0 ||
        index > 4 ||
        typeof offset !== 'number' ||
        !Number.isSafeInteger(offset) ||
        offset < 0
      )
        throw Error('Invalid resource');
      let bytes = chunks.get(index);
      if (!bytes) {
        const root = (await qw.paths.get()).resourcesDir;
        bytes = await readFile(join(root, 'canvas', index + '.gz'));
        chunks.set(index, bytes);
      }
      const part = bytes.subarray(offset, offset + 192 * 1024);
      const end = offset + part.length;
      if (end >= bytes.length) chunks.delete(index);
      return { data: part.toString('base64'), next: end >= bytes.length ? null : end };
    },
    async open() {
      const res = await qw.files.chooseFiles({ multiple: false, filters });
      if (res.canceled || !res.files[0]) return { canceled: true };
      const file = res.files[0],
        info = await stat(file);
      if (!info.isFile() || info.size > limit || !file.toLowerCase().endsWith('.op'))
        throw Error('请选择 32 MB 以内的 .op 文件');
      return { name: basename(file), document: await readFile(file, 'utf8') };
    },
    async save({ name, document }) {
      if (
        typeof name !== 'string' ||
        typeof document !== 'string' ||
        Buffer.byteLength(document) > limit
      )
        throw Error('保存内容无效');
      const chosen = await qw.files.chooseSavePath({
        suggestedName: basename(name),
        title: '另存 OpenPencil 设计稿',
        filters,
      });
      if (chosen.canceled || !('path' in chosen)) return { canceled: true };
      const path = chosen.path.toLowerCase().endsWith('.op') ? chosen.path : chosen.path + '.op';
      await writeFile(path, document, { flag: 'wx', mode: 0o600 });
      return { saved: true };
    },
    poll({ id }) {
      return offer && offer.id !== id ? offer : {};
    },
    resolve({ id }) {
      if (offer?.id === id) offer = null;
      return {};
    },
  },
  provideAgentContext() {
    return offer
      ? '用户正在决定是否打开新稿。'
      : 'OpenPencil 本地画布。用户文件和画布内容不会自动分享给助手。';
  },
  provideAgent() {
    return {
      instructions:
        'Use canvas.propose for new UI designs. Send a complete .op document using version 1.1, children, frame and text nodes with unique ids and numeric dimensions. Tell the user to click 打开设计 to accept. Never claim it has been saved.',
      capabilities: { tools: [{ name: 'canvas.propose' }] },
    };
  },
});
