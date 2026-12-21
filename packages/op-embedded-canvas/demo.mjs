// Small, entirely editable product example. Paint the rear layer last in .op order.
let serial = 0;
const solid = (color) => [{ type: 'solid', color }];
const shape = (x, y, width, height, color, r = 0) => ({
  type: 'rectangle',
  id: 'r' + ++serial,
  name: '色块',
  x,
  y,
  width,
  height,
  cornerRadius: r,
  fill: solid(color),
});
const text = (x, y, content, fontSize = 16, color = '#202D3D', fontWeight = 500) => ({
  type: 'text',
  id: 't' + ++serial,
  name: content,
  x,
  y,
  content,
  fontFamily: 'Noto Sans SC',
  fontSize,
  fontWeight,
  textGrowth: 'auto',
  fill: solid(color),
});
const frame = (id, name, x, y, width, height, color, children, r = 20) => ({
  type: 'frame',
  id,
  name,
  x,
  y,
  width,
  height,
  layout: 'none',
  cornerRadius: r,
  fill: solid(color),
  children: children.reverse(),
});
const blue = '#335CE5',
  muted = '#64748B',
  white = '#FFFFFF';
const bars = [3, 5, 4, 6, 8, 2, 1].flatMap((v, i) => [
  shape(52 + 61 * i, 284 - v * 20, 32, v * 20, i === 4 ? blue : '#ABC2FC', 6),
  text(63 + 61 * i, 252 - v * 20, String(v), 16, i === 4 ? blue : muted),
  text(51 + 61 * i, 300, '周' + '一二三四五六日'[i], 14, muted),
]);
const tasks = ['完成首页线框稿', '整理访谈笔记', '联调仪表盘数据', '提交本周复盘'].flatMap(
  (t, i) => {
    const y = 86 + i * 67;
    const colors = ['#167958', '#325AD1', '#325AD1', '#657083'];
    return [
      shape(26, y - 10, 536, 1, '#EAEFF6'),
      shape(28, y + 5, 32, 32, '#F0F3F9', 9),
      text(39, y + 9, String(i + 1), 15, muted),
      text(79, y + 7, t, 18),
      text(342, y + 9, '12/' + [16, 17, 18, 20][i], 15, muted),
      shape(472, y + 6, 84, 30, ['#E3F6F0', '#EBF1FF', '#EBF1FF', '#EFF2F6'][i], 14),
      text(493, y + 10, ['已完成', '进行中', '进行中', '待开始'][i], 14, colors[i]),
    ];
  },
);
export default {
  version: '1.1',
  children: [
    frame(
      'board',
      '每周任务看板',
      0,
      0,
      1200,
      740,
      '#F3F6FA',
      [
        text(50, 40, '每周任务看板', 35, '#162A44', 700),
        text(52, 101, '产品设计组    /    12 月 14 日 – 12 月 20 日', 17, muted),
        shape(1037, 55, 114, 40, '#DFE8FF', 20),
        text(1062, 63, '示例数据', 16, blue, 600),
        frame('progress', '本周整体进度', 50, 157, 1100, 152, blue, [
          text(30, 23, '本周整体进度', 20, white, 600),
          text(979, 18, '72.5%', 28, white, 700),
          shape(30, 69, 1040, 12, '#6482ED', 6),
          shape(30, 69, 754, 12, white, 6),
          text(30, 101, '已完成 29 项    /    共 40 项', 16, '#E4EBFF'),
        ]),
        frame('daily', '每日完成量', 50, 335, 485, 355, white, [
          text(28, 24, '每日完成量', 22, '#162A44', 600),
          ...bars,
        ]),
        frame('tasks', '重点任务', 559, 335, 591, 355, white, [
          text(28, 24, '重点任务', 22, '#162A44', 600),
          ...tasks,
        ]),
      ],
      0,
    ),
  ],
};
