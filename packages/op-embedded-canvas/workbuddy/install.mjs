// Install only the bundled MCP App, with its own name. Preserve existing integrations.
import { readFile, lstat, mkdir, writeFile, rename, rm } from 'node:fs/promises';
import { homedir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { randomUUID } from 'node:crypto';
import { spawnSync } from 'node:child_process';
const root = dirname(fileURLToPath(import.meta.url));
const configDir = process.env.WORKBUDDY_CONFIG_DIR || join(homedir(), '.workbuddy');
const destination = join(configDir, 'mcp.json');
const ownName = 'openpencil-canvas';
const entry = {
  type: 'stdio',
  command: process.execPath,
  args: [join(root, 'server.mjs')],
  cwd: root,
};
const cmd = process.argv[2] || 'config';
if (!['config', 'install', 'remove'].includes(cmd))
  throw Error('Usage: node install.mjs [config|install|remove]');
if (cmd === 'config') {
  console.log(JSON.stringify({ mcpServers: { [ownName]: entry } }, null, 2));
} else {
  if (cmd === 'install') {
    const result = spawnSync(entry.command, entry.args, {
      cwd: root,
      input: JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'tools/list' }) + '\n',
      encoding: 'utf8',
      timeout: 12000,
    });
    if (
      result.status !== 0 ||
      !JSON.parse(result.stdout).result.tools.some((t) => t.name === 'open_canvas')
    )
      throw Error('OpenPencil launch check failed');
  }
  const readConfig = async () => {
    try {
      if (!(await lstat(destination)).isFile())
        throw Error('Refusing to replace a link or non-file');
      return await readFile(destination, 'utf8');
    } catch (e) {
      if (e.code !== 'ENOENT') throw e;
      return null;
    }
  };
  const raw = await readConfig();
  const parsed = JSON.parse(raw ?? '{}');
  if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed))
    throw Error('Invalid WorkBuddy config');
  const servers = parsed.mcpServers ?? {};
  if (typeof servers !== 'object' || Array.isArray(servers)) throw Error('Invalid mcpServers');
  const current = servers[ownName];
  if (current !== undefined && JSON.stringify(current) !== JSON.stringify(entry))
    throw Error('A different openpencil-canvas entry already exists. No changes made.');
  if (cmd === 'install') servers[ownName] = entry;
  else delete servers[ownName];
  if ((cmd === 'install') !== (current !== undefined)) {
    await mkdir(configDir, { recursive: true, mode: 0o700 });
    const temp = join(configDir, '.openpencil-' + randomUUID() + '.tmp');
    try {
      await writeFile(temp, JSON.stringify({ ...parsed, mcpServers: servers }, null, 2) + '\n', {
        mode: 0o600,
        flag: 'wx',
      });
      if ((await readConfig()) !== raw)
        throw Error('Config changed during installation. No changes made.');
      await rename(temp, destination);
    } finally {
      await rm(temp, { force: true });
    }
  }
  console.log(
    cmd === 'install' ? 'OpenPencil canvas registered.' : 'OpenPencil canvas entry removed.',
  );
}
