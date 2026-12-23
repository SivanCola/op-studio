use super::*;
use op_editor_core::prototype::Endpoint;

fn to_doc(state: &EditorState, canvas: Rect, point: Point2D) -> [f32; 2] {
    let view = state.viewport;
    [
        (point.x - canvas.origin.x - view.pan_x) / view.zoom,
        (point.y - canvas.origin.y - view.pan_y) / view.zoom,
    ]
}

pub(super) fn anchor_at(state: &mut EditorState, canvas: Rect, point: Point2D) {
    state.editor_ui.prototype.toolbar_anchor = Some(to_doc(state, canvas, point));
}

fn anchor(state: &EditorState, path: &Curve, canvas: Rect) -> Point2D {
    if canvas.contains(path.middle) {
        return path.middle;
    }
    if let Some([left, top]) = state.editor_ui.prototype.toolbar_anchor {
        let view = state.viewport;
        let point = Point2D::new(
            canvas.origin.x + view.pan_x + left * view.zoom,
            canvas.origin.y + view.pan_y + top * view.zoom,
        );
        if canvas.contains(point) {
            return point;
        }
    }
    path.points
        .iter()
        .copied()
        .filter(|point| canvas.contains(*point))
        .min_by(|first, second| {
            let distance =
                |point: Point2D| (point.x - path.middle.x).hypot(point.y - path.middle.y);
            distance(*first).total_cmp(&distance(*second))
        })
        .unwrap_or(path.middle)
}

pub(super) fn tools(
    state: &EditorState,
    link: &Link,
    path: &Curve,
    canvas: Rect,
    scale: f32,
) -> Vec<(Point2D, Icon)> {
    let expanded = labels::expanded(state, link);
    let mut icons = if link.annotation() {
        let mut buttons = vec![Icon::Pencil];
        if !link.element_note() {
            buttons.extend([Icon::Minus, Icon::ArrowUpRight]);
        }
        buttons.extend([
            if expanded {
                Icon::Minimize
            } else {
                Icon::Maximize
            },
            Icon::Copy,
            Icon::Trash,
        ]);
        buttons
    } else {
        vec![Icon::Trash]
    };
    if link.routing.custom_curve() {
        icons.insert(icons.len() - 1, Icon::RotateCw);
    }
    let gap_after_nav = if link.element_note() {
        0.
    } else {
        icons.splice(0..0, [Icon::ArrowLeft, Icon::ArrowRight]);
        8.
    };
    let origin = anchor(state, path, canvas);
    let half = 14. * (icons.len() - 1) as f32 + gap_after_nav * 0.5;
    let left = canvas.origin.x + half + 14.;
    let right = (canvas.origin.x + canvas.size.x - half - 14.).max(left);
    let start = origin.x.clamp(left, right) - half;
    let top = canvas.origin.y + 14.;
    let bottom = (canvas.origin.y + canvas.size.y - 14.).max(top);
    let gap = if link.annotation() && origin == path.middle {
        20. + layout::label_rect(link, path.middle, scale).size.y * 0.5
    } else {
        32.
    };
    let row = if origin.y - gap < top {
        origin.y + gap
    } else {
        origin.y - gap
    };
    icons
        .into_iter()
        .enumerate()
        .map(|(index, icon)| {
            (
                Point2D::new(
                    start + index as f32 * 28. + if index >= 2 { gap_after_nav } else { 0. },
                    row.clamp(top, bottom),
                ),
                icon,
            )
        })
        .collect()
}

pub(super) fn go(
    state: &mut EditorState,
    scene: &LayoutScene,
    canvas: Rect,
    link: &Link,
    path: &Curve,
    side: Endpoint,
    now: u64,
) {
    let Some(page) = scene.active_page() else {
        return;
    };
    let id = side.id(link).as_str();
    let Some((root, node)) = page
        .children
        .iter()
        .find_map(|root| root.find(id).map(|node| (root, node)))
    else {
        return;
    };
    let board = root.aggregate_bounds();
    let view = state.viewport;
    let fits = board.size.x * view.zoom <= canvas.size.x - 40.
        && board.size.y * view.zoom <= canvas.size.y - 40.;
    let focus = if !link.annotation() && side == Endpoint::Source && fits {
        board
    } else {
        node.aggregate_bounds()
    };
    let mid = center(focus);
    let delta = [
        canvas.size.x * 0.5 - mid.x * view.zoom - view.pan_x,
        canvas.size.y * 0.5 - mid.y * view.zoom - view.pan_y,
    ];
    let span: f32 = path
        .points
        .windows(2)
        .map(|pair| (pair[1].x - pair[0].x).hypot(pair[1].y - pair[0].y))
        .sum();
    let inset = if link.annotation() { 156. } else { 88. };
    let fraction = (inset / span).min(0.5);
    let point = curve::at(
        &path.points,
        match side {
            Endpoint::Source => fraction,
            Endpoint::Target => 1. - fraction,
        },
    );
    let screen = Point2D::new(
        (point.x + delta[0]).clamp(canvas.origin.x, canvas.origin.x + canvas.size.x - 1.),
        (point.y + delta[1]).clamp(canvas.origin.y, canvas.origin.y + canvas.size.y - 1.),
    );
    anchor_at(
        state,
        canvas,
        Point2D::new(screen.x - delta[0], screen.y - delta[1]),
    );
    state.navigate_connection(side, delta, now);
}

pub(super) fn highlight(
    cx: &mut PaintCx<'_>,
    state: &EditorState,
    link: &Link,
    geometry: &Geometry<'_>,
    canvas: Rect,
    now: u64,
    ink: Color,
) {
    let Some(flight) = &state.editor_ui.prototype.navigation else {
        return;
    };
    let alpha = flight.highlight(now);
    if alpha <= 0. {
        return;
    }
    let Some(rect) = geometry.rects.get(flight.endpoint.id(link).as_str()) else {
        return;
    };
    let left = (rect.origin.x - 4.).max(canvas.origin.x + 5.);
    let top = (rect.origin.y - 4.).max(canvas.origin.y + 5.);
    let right = (rect.origin.x + rect.size.x + 4.).min(canvas.origin.x + canvas.size.x - 5.);
    let bottom = (rect.origin.y + rect.size.y + 4.).min(canvas.origin.y + canvas.size.y - 5.);
    if right <= left || bottom <= top {
        return;
    }
    let bounds = Rect::xywh(left, top, right - left, bottom - top);
    cx.backend.fill_round_rect(
        bounds,
        6.,
        Color {
            a: alpha * 0.08,
            ..ink
        },
    );
    for (width, opacity) in [(9., 0.18), (4., 0.42), (2., 1.)] {
        cx.backend.stroke_round_rect(
            bounds,
            6.,
            Color {
                a: alpha * opacity,
                ..ink
            },
            width,
        );
    }
}

pub(super) fn destination_name(state: &EditorState, side: Endpoint) -> Option<String> {
    let link = state.editor_ui.prototype.selected.as_ref()?;
    let id = side.id(link);
    let (owner, _) = state.prototype_owner(id)?;
    let roots = state.active_children();
    let board = roots
        .iter()
        .find(|root| op_editor_core::walkers::descendant_contains(root, &owner))?;
    let name = board.base().name.as_deref().unwrap_or(board.id_str());
    let field = op_editor_core::walkers::find_node(roots, &owner)?
        .base()
        .name
        .as_deref();
    if let Some(field) = field.filter(|field| !field.is_empty() && *field != name) {
        return Some(format!("{name} › {field}"));
    }
    Some(name.to_owned())
}

pub(super) fn action(state: &mut EditorState, link: &Link, icon: Icon) {
    if icon == Icon::Trash {
        state.delete_prototype_selection();
        return;
    }
    state.editor_ui.prototype.selected_waypoint = None;
    if icon == Icon::RotateCw {
        let routing = op_editor_core::prototype::Routing {
            label_offset: link.routing.label_offset,
            label_position: link.routing.label_position,
            ..Default::default()
        };
        if state.adjust_connection(link, routing.clone()) {
            state.editor_ui.prototype.selected = Some(Link {
                routing,
                ..link.clone()
            });
        }
        return;
    }
    if let LinkKind::Annotation {
        id,
        style,
        label,
        details,
    } = &link.kind
    {
        if matches!(icon, Icon::Maximize | Icon::Minimize) {
            let ui = &mut state.editor_ui.prototype;
            ui.expanded_note = (icon == Icon::Maximize).then(|| id.clone());
            ui.note_scroll = 0;
            return;
        }
        if icon == Icon::Copy {
            state.chat.queue_copy_text(
                format!("{label}\n{}", details.description)
                    .trim_end()
                    .to_owned(),
            );
            return;
        }
        if icon == Icon::Pencil {
            rename(state, id.clone());
            return;
        }
        let next = FlowStyle {
            dashed: style.dashed ^ (icon == Icon::Minus),
            arrow: style.arrow ^ (icon == Icon::ArrowUpRight),
        };
        if state
            .edit_annotation(&link.source, &link.target, Some(link), next)
            .is_some()
        {
            state.editor_ui.prototype.selected = connections(state.active_children())
                .into_iter()
                .find(|item| matches!(&item.kind,LinkKind::Annotation{id:key,..} if id==key));
        }
    }
}
