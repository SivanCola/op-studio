// Treat the assistant's output as data, never as HTML, code, or a complete
// replacement for an existing document. Only allowlisted properties cross.
const valid = (value) => {
  if (!value) throw Error('Agent 返回的设计格式不符合要求，请缩小需求后重试。');
};
const number = (n, min, max) => {
  valid(Number.isFinite(n) && n >= min && n <= max);
  return n;
};
const label = (v, max = 1000) => {
  valid(typeof v === 'string' && v.trim() && v.length <= max);
  return v;
};
const color = (v) => {
  valid(typeof v === 'string' && /^#[0-9a-f]{6}$/i.test(v));
  return v;
};
const fill = (v) => [{ type: 'solid', color: color(v) }];
function pageNodes(doc, page) {
  const nodes = doc.pages?.length ? doc.pages[page]?.children : doc.children;
  valid(Array.isArray(nodes));
  return nodes;
}
function selected(doc, state) {
  const ids = new Set(state.selection),
    found = new Map();
  const stack = [...pageNodes(doc, state.pageIndex)];
  while (stack.length) {
    const node = stack.pop();
    if (ids.has(node.id)) found.set(node.id, node);
    if (node.children) for (const child of node.children) stack.push(child);
  }
  if (!ids.size || ids.size > 24 || found.size !== ids.size)
    throw Error('请在当前页面选中 1 至 24 个图层。');
  return found;
}
export function shareSelection(doc, state) {
  return [...selected(doc, state).values()].map((node) => {
    const detail = { id: node.id, type: node.type };
    if (node.type === 'text' && typeof node.content === 'string') {
      if (node.content.length > 1200) throw Error('选区文字过长，请选中更短的文字图层。');
      detail.text = node.content;
      if (Number.isFinite(node.fontSize)) detail.fontSize = node.fontSize;
    }
    if (
      node.fill?.length === 1 &&
      node.fill[0].type === 'solid' &&
      /^#[0-9a-f]{6}$/i.test(node.fill[0].color)
    )
      detail.color = node.fill[0].color;
    return detail;
  });
}
function edit(doc, state, proposal) {
  const selectedNodes = selected(doc, state);
  valid(
    Array.isArray(proposal.edits) &&
      proposal.edits.length > 0 &&
      proposal.edits.length <= selectedNodes.size,
  );
  const summary = [];
  for (const change of proposal.edits) {
    const node = selectedNodes.get(change.id);
    valid(node && !node.locked);
    selectedNodes.delete(change.id);
    const fields = [];
    if (change.color !== undefined) {
      node.fill = fill(change.color);
      fields.push('填充 ' + change.color);
    }
    if (change.text !== undefined) {
      valid(node.type === 'text' && typeof node.content === 'string');
      node.content = label(change.text);
      fields.push('文字「' + node.content + '」');
    }
    if (change.fontSize !== undefined) {
      valid(node.type === 'text');
      node.fontSize = number(change.fontSize, 6, 256);
      fields.push('字号 ' + node.fontSize);
    }
    valid(fields.length);
    summary.push((node.name || node.id) + ' · ' + fields.join('、'));
  }
  return { summary, doc };
}

export function propose(doc, state, proposal, hasSelection) {
  valid(proposal && typeof proposal === 'object');
  if (hasSelection) return edit(doc, state, proposal);
  const nodes = pageNodes(doc, state.pageIndex);
  const width = number(proposal.width, 100, 5000),
    height = number(proposal.height, 100, 5000);
  valid(
    Array.isArray(proposal.layers) && proposal.layers.length > 0 && proposal.layers.length <= 150,
  );
  const id = 'wb-' + crypto.randomUUID();
  const children = proposal.layers.map((layer, i) => {
    const x = number(layer.x, 0, width - 1),
      y = number(layer.y, 0, height - 1);
    const shape = { id: id + '-' + i, type: layer.type, x, y, fill: fill(layer.color) };
    if (layer.type === 'text') {
      const content = label(layer.text);
      return {
        ...shape,
        content,
        name: content.slice(0, 40),
        textGrowth: 'auto',
        fontFamily: 'Noto Sans SC',
        fontSize: number(layer.fontSize ?? 16, 6, 256),
        fontWeight: number(layer.weight ?? 500, 100, 900),
      };
    }
    valid(layer.type === 'rectangle');
    return {
      ...shape,
      name: '矩形 ' + (i + 1),
      width: number(layer.width, 0.1, width - x),
      height: number(layer.height, 0.1, height - y),
      cornerRadius: number(layer.radius ?? 0, 0, 2500),
    };
  });
  const right = nodes.reduce(
    (max, node) => Math.max(max, (Number(node.x) || 0) + (Number(node.width) || 0)),
    0,
  );
  const name = label(proposal.title, 96);
  nodes.unshift({
    id,
    type: 'frame',
    name,
    layout: 'none',
    x: nodes.length ? right + 80 : 0,
    y: 0,
    width,
    height,
    fill: fill(proposal.background ?? '#ffffff'),
    children: children.reverse(),
  });
  return {
    doc,
    frame: id,
    summary: [
      name + ' · ' + width + ' × ' + height + ' · ' + children.length + ' 个图层',
      ...children
        .filter((n) => n.type === 'text')
        .slice(-5)
        .map((n) => n.content.slice(0, 55)),
    ],
  };
}
