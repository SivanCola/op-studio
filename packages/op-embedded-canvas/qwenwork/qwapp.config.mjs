import { defineQwenWorkApp, capability } from 'qwenwork-open-sdk/qwenwork-app-desktop/config';
export default defineQwenWorkApp({
  id: 'tech.zseven.openpencil.canvas',
  name: 'OpenPencil',
  displayName: { zh: 'OpenPencil 设计画布', en: 'OpenPencil Canvas' },
  version: '0.2.1',
  description:
    '打开、编辑和导出 .op 设计稿，使用本地 Rust 画布，无需安装独立的 OpenPencil 客户端。',
  author: 'ZSeven-W',
  icon: 'icon.png',
  runtime: { minVersion: '2.2.0' },
  sdk: { global: 'qw' },
  main: { entry: 'main.ts', environment: 'node', scope: 'installation' },
  views: [
    {
      id: 'main',
      entry: 'index.html',
      title: 'OpenPencil 设计画布',
      security: { csp: { wasmUnsafeEval: true } },
    },
  ],
  resources: [{ source: 'assets', target: 'canvas' }],
  permissions: [capability.files.chooseSavePath, capability.files.chooseFiles],
  entrypoints: { primaryView: 'main' },
});
