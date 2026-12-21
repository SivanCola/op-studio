// Authored layers are ordered back to front here, then stored front to back.
import board from '../demo.mjs';
let next = 0;
const ink = '#123D32',
  forest = '#155340',
  pear = '#E2F4A6',
  milk = '#FCFBF3';
const fill = (color) => [{ type: 'solid', color }];
const box = (name, x, y, width, height, color, cornerRadius = 0) => ({
  id: 'shape' + ++next,
  type: 'rectangle',
  name,
  x,
  y,
  width,
  height,
  cornerRadius,
  fill: fill(color),
});
const label = (content, x, y, fontSize, color = ink, fontWeight = 500) => ({
  id: 'label' + ++next,
  type: 'text',
  name: content,
  content,
  x,
  y,
  fontSize,
  fontFamily: 'Noto Sans SC',
  fontWeight,
  textGrowth: 'auto',
  fill: fill(color),
});
const page = (name, width, height, color, children) => ({
  version: '1.1',
  children: [
    {
      id: 'canvas',
      name,
      type: 'frame',
      layout: 'none',
      x: 0,
      y: 0,
      width,
      height,
      fill: fill(color),
      children: children.reverse(),
    },
  ],
});
const phone = page('习惯打卡', 390, 844, '#F5F5ED', [
  label('9:41', 28, 16, 14, ink, 700),
  label('5G    98%', 300, 16, 12),
  label('今天', 24, 65, 32, ink, 700),
  label('12 月 18 日   周五', 222, 80, 14),
  box('统计', 20, 129, 350, 214, forest, 24),
  label('本周坚持', 42, 151, 15, milk),
  label('5', 42, 179, 58, milk, 700),
  label('天', 82, 218, 16, milk),
  ...[38, 50, 33, 66, 82, 29, 45].flatMap((n, i) => [
    box('每日进度', 160 + 26 * i, 273 - n, 15, n, i < 5 ? pear : '#386C5B', 7),
    label('一二三四五六日'[i], 160 + 26 * i, 286, 12, milk),
  ]),
  label('比上周多 1 天', 42, 284, 13, pear),
  label('我的习惯', 24, 377, 20, ink, 700),
  ...['晨间散步', '读 20 页书', '喝八杯水', '写一句日记'].flatMap((title, i) => {
    const y = 427 + i * 77;
    return [
      box('习惯卡片', 20, y, 350, 68, '#FFFFFF', 15),
      box('标记', 38, y + 20, 28, 28, ['#EEBE75', '#A9CFB6', '#AACBEF', '#DFB3D4'][i], 10),
      label(title, 82, y + 21, 16, ink, 600),
      label(i < 2 ? '已完成' : '去打卡', 294, y + 24, 14, i < 2 ? forest : '#72827C'),
    ];
  }),
  box('底部操作', 20, 755, 350, 52, pear, 26),
  label('＋ 添加习惯', 143, 769, 16, ink, 600),
  box('系统指示条', 134, 829, 122, 4, ink, 2),
]);
const landing = page('产品官网', 1200, 740, milk, [
  label('Leafnote', 60, 34, 27, ink, 750),
  label('功能介绍        使用指南        价格', 668, 42, 16),
  box('登录按钮', 1014, 28, 126, 48, forest, 24),
  label('立即体验', 1044, 40, 16, milk, 600),
  box('分隔', 60, 100, 1080, 1, '#DEE3D7'),
  label('LEAFNOTE     /     01', 60, 195, 15, forest, 600),
  label('记下灵感，', 57, 245, 68, ink, 750),
  label('也让它生长。', 57, 334, 68, ink, 750),
  label('收集零散想法，把笔记整理成下一步计划。', 60, 462, 20, '#53675E'),
  box('主要操作', 60, 546, 196, 62, forest, 31),
  label('开始记录     →', 91, 561, 20, milk, 650),
  box('插图底色', 623, 155, 517, 520, pear, 44),
  box('插图圆', 685, 205, 393, 393, '#CAEA82', 197),
  box('笔记阴影', 731, 273, 339, 304, forest, 24),
  box('笔记', 717, 259, 339, 304, '#FFFFFF', 24),
  label('周末的小计划', 747, 295, 26, ink, 700),
  label('12 月 19 日    ·    周六', 747, 342, 15, '#597362'),
  ...['去花市买一盆薄荷', '整理上次旅行的照片', '邀请朋友来吃晚饭'].flatMap((t, i) => [
    box('待办', 747, 397 + i * 44, 22, 22, i === 0 ? forest : '#DDE9DC', 6),
    label(t, 786, 394 + i * 44, 17),
  ]),
]);
export const templates = [
  { name: '每周任务看板', hint: '数据看板 · 1200 × 740', doc: board },
  { name: '习惯打卡', hint: '移动应用 · 390 × 844', doc: phone },
  { name: '产品官网', hint: '网页首屏 · 1200 × 740', doc: landing },
];
