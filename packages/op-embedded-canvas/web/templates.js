// The previews use the actual editable rectangles and labels in each example.
export function bindTemplates(items, open) {
  const menu = document.getElementById('templates');
  const gallery = document.getElementById('gallery');
  const button = document.getElementById('library');
  button.hidden = false;
  button.onclick = () => menu.showModal();
  for (const item of items) {
    const frame = item.doc.children[0];
    const choice = document.createElement('button');
    const preview = document.createElement('canvas');
    preview.width = 480;
    preview.height = 310;
    const ctx = preview.getContext('2d');
    const scale = Math.min(464 / frame.width, 294 / frame.height);
    ctx.translate((480 - frame.width * scale) / 2, (310 - frame.height * scale) / 2);
    ctx.scale(scale, scale);
    function draw(node) {
      ctx.save();
      ctx.translate(node.x, node.y);
      ctx.fillStyle = node.fill[0].color;
      if (node.type === 'text') {
        ctx.font = node.fontWeight + ' ' + node.fontSize + 'px system-ui';
        ctx.textBaseline = 'top';
        ctx.fillText(node.content, 0, 0);
      } else {
        ctx.beginPath();
        ctx.roundRect(0, 0, node.width, node.height, node.cornerRadius || 0);
        ctx.fill();
        node.children?.slice().reverse().forEach(draw);
      }
      ctx.restore();
    }
    draw(frame);
    const label = document.createElement('strong');
    label.textContent = item.name;
    const dimensions = document.createElement('small');
    dimensions.textContent = item.hint;
    choice.append(preview, label, dimensions);
    choice.onclick = () => {
      menu.close();
      open(item);
    };
    gallery.append(choice);
  }
}
