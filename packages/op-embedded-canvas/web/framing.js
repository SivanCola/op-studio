// The host may resize the card, or add the inspector after the user selects a layer.
// Respect the user's camera when it has moved away from our last fit.
export function panelFraming(editor, status, dimensions) {
  let mode = 'width';
  let bounds, last;
  const camera = (s) => [s.zoom, s.panX, s.panY].join('/');
  const area = (s) => [...dimensions(), s.layersOpen, s.inspectorOpen].join('/');
  function fit(next = mode, collapse = false) {
    mode = next;
    editor.fit_panel(next === 'width', collapse);
    const now = status();
    bounds = area(now);
    last = camera(now);
    return mode;
  }
  function layout() {
    const now = status();
    const next = area(now);
    if (next === bounds) return;
    bounds = next;
    if (camera(now) === last) fit();
  }
  return {
    load(first) {
      const [w, h] = dimensions();
      return fit(h < 510 && w >= 500 ? 'width' : 'all', first && (w < 1024 || h < 510));
    },
    fit,
    layout,
  };
}
