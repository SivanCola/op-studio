import {
  defineAppContract,
  defineCommand,
  defineSchema,
} from 'qwenwork-open-sdk/qwenwork-app-desktop/contract';

export const record = defineSchema<Record<string, unknown>>({
  jsonSchema: { type: 'object', additionalProperties: true },
  parse(value) {
    if (!value || typeof value !== 'object' || Array.isArray(value))
      throw Error('Expected an object');
    return value as Record<string, unknown>;
  },
});
const command = (summary: string) => defineCommand({ summary, input: record, output: record });
export const contract = defineAppContract({
  id: 'tech.zseven.openpencil.canvas',
  version: '0.2.1',
  commands: {
    resource: command('Read a bounded chunk of a bundled editor resource'),
    open: command('Choose an OpenPencil document'),
    save: command('Save a new .op file with a native picker'),
    poll: command('Receive a proposed design'),
    resolve: command('Acknowledge the user decision'),
  },
  events: {},
});
