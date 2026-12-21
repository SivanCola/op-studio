// WorkBuddy discovers the UI resource and runs tools in separate stdio processes.
// The cached frame CSP and the live tool result must always share one origin.
import { join } from 'node:path';
import { homedir } from 'node:os';
import { mkdir, readFile, writeFile, link, unlink } from 'node:fs/promises';
import { randomBytes, randomInt, createHmac } from 'node:crypto';

const directory = join(homedir(), '.workbuddy-openpencil', 'panel');
const config = join(directory, 'endpoint-v2.json');
export async function endpoint() {
  await mkdir(directory, { recursive: true, mode: 0o700 });
  try {
    return await load();
  } catch (e) {
    if (e.code !== 'ENOENT') throw e;
  }
  const file = config + '.' + randomBytes(8).toString('hex');
  await writeFile(
    file,
    JSON.stringify({ port: randomInt(32500, 46000), key: randomBytes(32).toString('hex') }),
    { flag: 'wx', mode: 0o600 },
  );
  try {
    await link(file, config);
  } catch (e) {
    if (e.code !== 'EEXIST') throw e;
  } finally {
    await unlink(file);
  }
  return load();
}
async function load() {
  const { port, key } = JSON.parse(await readFile(config, 'utf8'));
  if (!Number.isSafeInteger(port) || port < 32500 || port >= 46000 || !/^[0-9a-f]{64}$/.test(key))
    throw Error('Invalid local endpoint settings');
  return { port, key, origin: 'http://127.0.0.1:' + port };
}
export const sign = (key, text) => createHmac('sha256', key).update(text).digest('hex');
