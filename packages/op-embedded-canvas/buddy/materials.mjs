// Generate the editable listing copy and the optional featured scene graphics.
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { join } from 'node:path';
const application = JSON.parse(
  readFileSync(new URL('./application.json', import.meta.url), 'utf8'),
);
const out = process.argv[2];
if (!out) throw Error('Provide output directory');
mkdirSync(out, { recursive: true });
const write = (name, value) => writeFileSync(join(out, name), value);
const icons = {
  打开画布: 'M3 11V4a1 1 0 0 1 1-1h8a1 1 0 0 1 1 1v4M3 7h10M8 13l2-4 3 4-3-1z',
  手机界面: 'M5 14h6a1 1 0 0 0 1-1V3a1 1 0 0 0-1-1H5a1 1 0 0 0-1 1v8M7 11.5h2',
  数据看板: 'M2 3v10h12M5 10V7m3 3V4m3 6V6',
  产品官网: 'M3 13V4a1 1 0 0 1 1-1h8a1 1 0 0 1 1 1v8a1 1 0 0 1-1 1H6M3 6h10M5 4.5h.1M7 4.5h.1',
};
for (const [name, path] of Object.entries(icons)) {
  write(
    name + '.svg',
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" width="16" height="16"><path d="${path}" stroke="#506176" fill="none" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.2"/></svg>`,
  );
}
function banner(dark) {
  const [bg, paper, ink, line, brand, soft, spot] = dark
    ? ['#17223F', '#26375F', '#DBE6FF', '#425681', '#74AAFF', '#455DA0', '#A0DCF0']
    : ['#E6EFFF', '#FFFFFF', '#1B315F', '#E5EBFA', '#316AF4', '#B6CEFF', '#36C3BB'];
  return `<svg xmlns="http://www.w3.org/2000/svg" width="792" height="240" viewBox="0 0 792 240">
  <rect width="792" height="240" fill="${bg}"/>
  <g transform="translate(453 41) rotate(-7 136 80)">
  <rect x="9" y="11" width="271" height="165" rx="12" fill="${soft}" opacity=".56"/>
  <rect width="271" height="165" rx="12" fill="${paper}"/>
  <path stroke="${line}" d="M0 26h271M64 26v139"/>
  ${[0, 1, 2].map((_, i) => `<circle cx="${14 + i * 10}" cy="13" r="3" fill="${i === 0 ? spot : soft}"/>`).join('')}
  ${[0, 1, 2, 3, 4, 5].map((i) => `<rect x="12" y="${44 + i * 16}" width="${i % 2 ? 28 : 40}" height="5" rx="2.5" fill="${i === 2 ? brand : line}"/>`).join('')}
  <rect x="83" y="43" width="83" height="9" rx="4" fill="${ink}"/>
  <rect x="84" y="62" width="164" height="7" rx="3" fill="${line}"/>
  ${[28, 43, 35, 52, 29, 41, 59].map((n, i) => `<rect x="${84 + 24 * i}" y="${143 - n}" width="15" height="${n}" rx="3" fill="${i === 3 ? brand : i === 6 ? spot : soft}"/>`).join('')}
  <rect x="76" y="36" width="99" height="23" fill="none" stroke="${brand}" stroke-width="1.5"/>
  ${[
    [76, 36],
    [76, 59],
    [175, 36],
    [175, 59],
  ]
    .map(
      ([x, y]) =>
        `<rect x="${x - 3}" y="${y - 3}" width="6" height="6" fill="${paper}" stroke="${brand}"/>`,
    )
    .join('')}
  </g>
  <path d="M620 79l53 26-22 6-8 22z" fill="${brand}" stroke="${paper}" stroke-width="4" stroke-linejoin="round"/>
  <g transform="translate(708 135) rotate(12)">
  <rect width="55" height="55" rx="16" fill="${brand}"/><path d="M13 16h29M27.5 16v25M21 41h13" stroke="${paper}" stroke-width="4" stroke-linecap="round"/></g>
  <path d="M415 101h25m-12-13v26m304-77h16m-8-8v16" stroke="${spot}" stroke-width="4" stroke-linecap="round"/>
  </svg>`;
}
write('场景背景-浅色.svg', banner(false));
write('场景背景-深色.svg', banner(true));
const a = application,
  h = a.home;
const values = [
  ['中文名称', a.name],
  ['英文名称', a.nameEn],
  ['中文简介', a.description],
  ['英文简介', a.descriptionEn],
  ['产品主页', a.homepage],
  ['首页标题', h.title],
  ['首页标题 · 英文', h.titleEn],
  ['输入提示', h.placeholder],
  ['输入提示 · 英文', h.placeholderEn],
  ...h.capsules.map((c) => [c.title + ' · ' + c.mode, c.prompt]),
  ...a.modes.map((m) => [m.name + ' · 系统提示词', a.instructions + '\n' + m.instruction]),
];
const enc = (s) => s.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;');
write(
  '建档文案.html',
  `<!doctype html><html lang="zh-CN"><head><meta charset="utf-8"><title>OpenPencil · Buddy 应用配置</title>
<meta name="viewport" content="width=device-width,initial-scale=1"><style>
*{box-sizing:border-box}body{font:15px/1.7 system-ui;color:#17263c;margin:0;background:#f6f8fb}main{max-width:920px;margin:auto;padding:52px 22px}header{display:flex;align-items:center;gap:10px;font-weight:600;color:#405375}img{width:32px;border-radius:8px}h1{font-size:32px;margin:30px 0 5px}h2{font-size:19px;margin:34px 0 12px}p{color:#52627a;margin:6px 0}a{color:#175dd9;text-decoration:none}a:hover{text-decoration:underline}section{border:1px solid #e3e8ef;border-radius:14px;background:white;padding:0 20px}article{display:grid;grid-template-columns:168px 1fr 64px;gap:20px;padding:17px 0}article+article{border-top:1px solid #edf1f6}b{font-size:14px;color:#53627c}span{white-space:pre-wrap}button{border:none;border-radius:8px;font:inherit;color:#195ecc;background:#edf4ff;align-self:start;cursor:pointer;padding:4px}button:hover{background:#dbe8fc}button:focus-visible{outline:2px solid #2253dd}@media(max-width:620px){article{grid-template-columns:1fr 65px;gap:5px}span{grid-row:2;grid-column:1/-1}}
</style></head><body><main>
<header><img src="头像.png" alt="">OpenPencil　/　Buddy 应用　·　${a.version}</header>
<h1>创建「OpenPencil 设计画布」</h1>
<p>先在腾讯开放平台提交基础信息。创建审核通过后，按下面的顺序配置首页和工作模式。</p>
<p><a href="https://open.workbuddy.cn/buddy-app/all" rel="noreferrer" target="_blank">进入腾讯后台 ↗</a>　<a href="../应用/index.html">打开独立画布</a>　<a href="https://open.workbuddy.cn/docs/buddy-app" target="_blank" rel="noreferrer">官方配置指引 ↗</a></p>
${[
  ['基础信息', 0, 5],
  ['首页', 5, 9],
  ['场景胶囊', 9, 13],
  ['工作模式', 13, 16],
]
  .map(
    ([title, start, end]) =>
      `<h2>${title}</h2><section>${values
        .slice(start, end)
        .map(
          ([k, v]) =>
            `<article><b>${enc(k)}</b><span>${enc(v)}</span><button>复制</button></article>`,
        )
        .join('')}</section>`,
  )
  .join('')}
<h2>提交前核对</h2><p>内置连接器使用经平台接入测试的 OpenPencil。真实的连接器 ID、回调地址和可信来源由发布环境确定，避免填写本机地址。平台模型按账号可用范围配置。完成正式预览后再提交审核。</p>
</main><script>
for(const button of document.querySelectorAll('button')) button.onclick=async()=>{const value=button.previousElementSibling;try{await navigator.clipboard.writeText(value.innerText);button.textContent='已复制'}catch{const range=document.createRange();range.selectNodeContents(value);getSelection().removeAllRanges();getSelection().addRange(range);button.textContent='已选中'}setTimeout(()=>button.textContent='复制',1600)}
</script></body></html>`,
);
