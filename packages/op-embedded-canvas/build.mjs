import {
  readFileSync as read,
  writeFileSync as write,
  mkdirSync,
  cpSync,
  existsSync,
} from 'node:fs';
import { join, resolve, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { gzipSync } from 'node:zlib';
import { buildSync } from 'esbuild';
import { spawnSync } from 'node:child_process';
import demo from './demo.mjs';
import { templates } from './buddy/examples.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const source = resolve(process.argv[2] || join(here, '../../crates/op-host-web/pkg'));
const out = resolve(process.argv[3] || join(here, 'dist'));
const host = join(out, 'web'),
  qwen = join(out, 'qwen'),
  assets = join(qwen, 'assets');
const plugin = join(out, 'workbuddy');
for (const dir of [host, qwen, assets, plugin]) mkdirSync(dir, { recursive: true });
const icon = read(join(here, '../op-qwenwork/plugins/openpencil/assets/icon.png'));
const fontPath = join(source, 'assets/fonts');
const resources = [
  'editor.wasm',
  'fonts/Roboto-Regular.ttf',
  'fonts/Inter-VF.ttf',
  'fonts/NotoSansSC-VF.ttf',
  'iconify-catalog-core.json',
];
const engine = read(join(source, 'op_host_web_bg.wasm'));
if (
  !WebAssembly.Module.exports(new WebAssembly.Module(engine)).some(
    (e) => e.name === 'mount_portable',
  )
)
  throw Error('Build op-host-web with --features portable-editor first.');
const data = resources.map((name, i) => {
  const bytes = i === 0 ? engine : read(join(source, 'assets', name));
  const compressed = gzipSync(bytes, { level: 9 });
  write(join(assets, i + '.gz'), compressed);
  return compressed.toString('base64');
});
for (const file of ['op_host_web.js', 'snippets'])
  cpSync(join(source, file), join(host, file), { recursive: true });
for (const file of [
  'templates.js',
  'workbuddy-agent.js',
  'workbuddy-origin.js',
  'workbuddy-design.js',
  'browser.js',
  'editor.js',
  'theme.js',
  'shared.js',
  'framing.js',
  'index.html',
  'style.css',
])
  cpSync(join(here, 'web', file), join(host, file));
const legal = ['NOTICE.txt', 'OFL-Inter.txt', 'OFL-NotoSansSC.txt']
  .map((name) => read(join(fontPath, name), 'utf8'))
  .join('\n');
const notice = read(join(here, '../../LICENSE'), 'utf8') + '\n' + legal;
write(
  join(host, 'catalog.js'),
  'export const files=' +
    JSON.stringify(resources) +
    ',icon=' +
    JSON.stringify(icon.toString('base64')) +
    ',demo=' +
    JSON.stringify(demo) +
    ',templates=' +
    JSON.stringify(templates) +
    ';',
);
const bundle = (file, format) =>
  buildSync({
    entryPoints: [join(host, file)],
    bundle: true,
    write: false,
    format,
    platform: 'browser',
    minify: true,
    target: 'es2022',
    define: { 'import.meta.url': 'location.href' },
    legalComments: 'inline',
  }).outputFiles[0].text;
const html = read(join(host, 'index.html'), 'utf8'),
  styles = read(join(host, 'style.css'), 'utf8');
const script = bundle('browser.js', 'iife').replace(/<\/script/gi, '<\\/script');
const policy =
  "default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline' 'wasm-unsafe-eval'; img-src blob: data:; font-src blob: data:; connect-src 'self' blob: data: https://op.zseven.cn/api/v1/workbuddy/; object-src 'none'; base-uri 'none'; form-action 'none'";
const page = html
  .replace('<title>', '<meta http-equiv="Content-Security-Policy" content="' + policy + '"><title>')
  .replace('<link rel="stylesheet" href="./style.css" />', '<style>' + styles + '</style>')
  .replace(
    '<script type="module" src="./ui.js"></script>',
    () =>
      '<script id="bundle" type="text/plain">' +
      data.join('\n') +
      '</script>\n<script>' +
      script +
      '</script>\n<!-- ' +
      notice.replaceAll('--', '—') +
      ' -->',
  );
if (page.includes('href="./style.css"') || !page.includes('id="bundle"'))
  throw Error('Missing inline resources');
write(join(out, 'OpenPencil.html'), page);
const buddy = join(out, 'buddy');
mkdirSync(buddy, { recursive: true });
write(
  join(buddy, 'OpenPencil 设计画布.html'),
  page.replace('<html lang="zh-CN">', '<html lang="zh-CN" data-buddy>'),
);
write(join(buddy, 'NOTICE.txt'), notice);
cpSync(join(here, 'buddy/application.json'), join(buddy, 'application.json'));
for (const item of templates) write(join(buddy, item.name + '.op'), JSON.stringify(item.doc));
write(join(out, 'NOTICE.txt'), notice);
console.log('Portable HTML:', Buffer.byteLength(page));
if (existsSync(join(here, 'qwenwork/qwapp.config.mjs'))) {
  cpSync(join(here, 'qwenwork'), qwen, { recursive: true });
  write(join(qwen, 'icon.png'), icon);
  write(join(qwen, 'index.html'), html);
  write(join(qwen, 'style.css'), styles);
  write(join(qwen, 'runtime.js'), bundle('editor.js', 'esm'));
  write(join(assets, 'NOTICE.txt'), notice);
}
if (existsSync(join(here, 'workbuddy/server.mjs'))) {
  cpSync(join(here, 'workbuddy'), plugin, { recursive: true });
  mkdirSync(join(plugin, '.codebuddy-plugin'), { recursive: true });
  for (const rel of ['.codebuddy-plugin/plugin.json', 'plugin.json'])
    cpSync(join(plugin, '.workbuddy-plugin/plugin.json'), join(plugin, rel));
  write(join(plugin, 'OpenPencil.html'), page);
  write(join(plugin, 'NOTICE.txt'), notice);
  write(join(plugin, 'icon.png'), icon);
  const artifact = join(out, 'OpenPencil-WorkBuddy-0.4.0.zip');
  const zip = spawnSync('zip', ['-q', '-X', '-r', artifact, '.', '-x', '*.DS_Store'], {
    cwd: plugin,
    env: { ...process.env, COPYFILE_DISABLE: '1' },
  });
  if (zip.status !== 0) throw Error(zip.stderr);
}
