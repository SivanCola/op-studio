use super::*;
use std::cell::RefCell;
use std::collections::HashSet;
use std::sync::{Arc, Weak};

#[derive(Default)]
struct Retained {
    owner: Weak<Vec<Link>>,
    anchor: Option<NodeId>,
    endpoints: HashMap<String, Vec<usize>>,
    complete: bool,
    routes: Vec<Option<Route>>,
}

struct Route {
    origin: Point2D,
    zoom: f32,
    source: Rect,
    target: Rect,
    curve: Curve,
    bounds: Rect,
}

thread_local! {
    static LAST: RefCell<Retained> = RefCell::new(Retained::default());
}

impl Retained {
    fn bind(&mut self, links: &Arc<Vec<Link>>) {
        let owner = Arc::downgrade(links);
        if !self.owner.ptr_eq(&owner) {
            *self = Self {
                owner,
                ..Self::default()
            };
            self.routes.resize_with(links.len(), || None);
        }
    }

    fn index(&mut self, nodes: &[SceneNode], links: &[Link], anchor: Option<&NodeId>) {
        let mut needed: HashSet<_> = links
            .iter()
            .flat_map(|link| [link.source.as_str(), link.target.as_str()])
            .collect();
        if let Some(id) = anchor {
            needed.insert(id.as_str());
        }
        self.anchor = anchor.cloned();
        self.endpoints.clear();
        fn visit(
            nodes: &[SceneNode],
            path: &mut Vec<usize>,
            needed: &HashSet<&str>,
            endpoints: &mut HashMap<String, Vec<usize>>,
        ) {
            for (index, node) in nodes.iter().enumerate() {
                path.push(index);
                if needed.contains(node.id.as_str()) {
                    endpoints.insert(node.id.clone(), path.clone());
                }
                visit(&node.children, path, needed, endpoints);
                path.pop();
            }
        }
        visit(nodes, &mut Vec::new(), &needed, &mut self.endpoints);
        self.complete = self.endpoints.len() == needed.len();
    }

    fn resolve<'scene>(
        &self,
        roots: &'scene [SceneNode],
        view: &CanvasViewport<'scene>,
        canvas: Rect,
    ) -> Option<Geometry<'scene>> {
        let zoom = view.viewport.zoom;
        let origin = view.viewport_origin(canvas);
        let mut geometry = Geometry {
            origin,
            zoom,
            rects: HashMap::with_capacity(self.endpoints.len()),
            order: Vec::new(),
        };
        'endpoint: for (id, path) in &self.endpoints {
            let mut nodes = roots;
            let mut offset = origin;
            for (depth, index) in path.iter().enumerate() {
                let node = nodes.get(*index)?;
                if node.hidden {
                    continue 'endpoint;
                }
                if let Some(active) = view
                    .node_drag_overlay
                    .as_ref()
                    .filter(|drag| drag.node_id == node.id)
                {
                    let bounds = node.aggregate_bounds();
                    offset.x += (active.target_origin_doc.x - bounds.origin.x) * zoom;
                    offset.y += (active.target_origin_doc.y - bounds.origin.y) * zoom;
                }
                if depth + 1 == path.len() {
                    if node.id != *id {
                        return None;
                    }
                    let bounds = node.aggregate_bounds();
                    geometry.rects.insert(
                        &node.id,
                        Rect::xywh(
                            offset.x + bounds.origin.x * zoom,
                            offset.y + bounds.origin.y * zoom,
                            bounds.size.x * zoom,
                            bounds.size.y * zoom,
                        ),
                    );
                } else {
                    nodes = &node.children;
                    if let Some(next) = path.get(depth + 1) {
                        let child = nodes.get(*next)?;
                        let visible = node.visible_children();
                        if visible.len() != nodes.len()
                            && !visible.iter().any(|item| std::ptr::eq(item, child))
                        {
                            continue 'endpoint;
                        }
                    }
                }
            }
        }
        Some(geometry)
    }
}

pub(super) fn geometry<'scene>(
    state: &EditorState,
    view: &CanvasViewport<'scene>,
    canvas: Rect,
    links: &Arc<Vec<Link>>,
) -> Geometry<'scene> {
    let Some(page) = view.scene.active_page() else {
        return Geometry::default();
    };
    let anchor = (state.selection_count() == 1).then_some(&state.selection.anchor);
    LAST.with_borrow_mut(|retained| {
        retained.bind(links);
        if retained.complete && retained.anchor.as_ref() == anchor {
            if let Some(result) = retained.resolve(&page.children, view, canvas) {
                return result;
            }
        }
        retained.index(&page.children, links, anchor);
        retained
            .resolve(&page.children, view, canvas)
            .unwrap_or_else(|| Geometry::new(view, canvas))
    })
}

impl Route {
    fn new(geometry: &Geometry<'_>, link: &Link, source: Rect, target: Rect) -> Option<Self> {
        let curve = geometry.route(link)?;
        let mut min = curve.points[0];
        let mut max = min;
        for point in &curve.points {
            min.x = min.x.min(point.x);
            min.y = min.y.min(point.y);
            max.x = max.x.max(point.x);
            max.y = max.y.max(point.y);
        }
        Some(Self {
            origin: geometry.origin,
            zoom: geometry.zoom,
            source,
            target,
            bounds: Rect::xywh(min.x, min.y, max.x - min.x, max.y - min.y),
            curve,
        })
    }

    fn offset(&self, geometry: &Geometry<'_>, source: Rect, target: Rect) -> Option<Point2D> {
        let delta = Point2D::new(
            geometry.origin.x - self.origin.x,
            geometry.origin.y - self.origin.y,
        );
        let translated = |mut rect: Rect| {
            rect.origin.x += delta.x;
            rect.origin.y += delta.y;
            rect
        };
        (self.zoom == geometry.zoom
            && translated(self.source) == source
            && translated(self.target) == target)
            .then_some(delta)
    }

    fn visible(&self, canvas: Rect, delta: Point2D, label: bool, scale: f32) -> bool {
        let outside = |rect: Rect, pad: f32| {
            let left = rect.origin.x + delta.x;
            let top = rect.origin.y + delta.y;
            left > canvas.origin.x + canvas.size.x + pad
                || top > canvas.origin.y + canvas.size.y + pad
                || left + rect.size.x + pad < canvas.origin.x
                || top + rect.size.y + pad < canvas.origin.y
        };
        !outside(self.bounds, 14.)
            || (label && !outside(square(self.curve.middle, 0.), 110. * scale.max(1.)))
    }
}

pub(super) fn paths<'link>(
    geometry: &Geometry<'_>,
    links: &'link Arc<Vec<Link>>,
    state: &EditorState,
    canvas: Rect,
) -> Vec<(&'link Link, Curve)> {
    LAST.with_borrow_mut(|retained| {
        retained.bind(links);
        let visible = state.editor_ui.connection_visibility();
        let scale = label_scale(state, geometry.zoom);
        links
            .iter()
            .zip(&mut retained.routes)
            .filter_map(|(link, slot)| {
                if !visible.shows(link.annotation()) {
                    return None;
                }
                let source = *geometry.rects.get(link.source.as_str())?;
                let target = *geometry.rects.get(link.target.as_str())?;
                let delta = match slot
                    .as_ref()
                    .and_then(|route| route.offset(geometry, source, target))
                {
                    Some(delta) => delta,
                    None => {
                        *slot = Route::new(geometry, link, source, target);
                        Point2D::ZERO
                    }
                };
                let route = slot.as_ref()?;
                if state.editor_ui.prototype.selected.as_ref() != Some(link)
                    && !route.visible(canvas, delta, link.annotation(), scale)
                {
                    return None;
                }
                let mut path = route.curve.clone();
                for point in path
                    .points
                    .iter_mut()
                    .chain([&mut path.middle, &mut path.end])
                {
                    point.x += delta.x;
                    point.y += delta.y;
                }
                Some((link, path))
            })
            .collect()
    })
}
