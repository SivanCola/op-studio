//! Open a working copy on its own page. The ordinary page allocator remaps
//! the outer contour, all cut links and associative dimension targets together.
use super::{chrome, fit, HostInteractionSurface, PaintCx, Panel, Rect, P};
use crate::{widgets::editor_state_ext::translate, Color, Theme};
use op_editor_core::{
    cad_2d::{Board, CadSession, DraftError, Entity, Point},
    CollabDocumentMutation, CollabUnsupportedFeature, EditorState,
};
use std::sync::OnceLock;

const EXAMPLES: [(&str, &str); 5] = [
    (
        "cad.panel",
        include_str!("../../../../../docs/examples/linked-panel.op"),
    ),
    (
        "cad.gear",
        include_str!("../../../../../docs/examples/cad-gear.op"),
    ),
    (
        "cad.rotor",
        include_str!("../../../../../docs/examples/cad-rotor.op"),
    ),
    (
        "cad.console",
        include_str!("../../../../../docs/examples/cad-console.op"),
    ),
    (
        "cad.wrench",
        include_str!("../../../../../docs/examples/cad-wrench.op"),
    ),
];

struct Preview {
    edges: Vec<Entity>,
    size: String,
    center: Point,
    scale: f32,
}

fn previews() -> &'static [Preview] {
    static DATA: OnceLock<Vec<Preview>> = OnceLock::new();
    DATA.get_or_init(|| {
        EXAMPLES
            .iter()
            .map(|(_, json)| {
                let doc = jian_ops_schema::load_str(json)
                    .expect("bundled CAD example")
                    .value;
                let s = EditorState::from_document(doc);
                let b = Board::read(&s.active_children()[0]).expect("CAD board");
                let p = b.plate(&s).expect("valid geometry").expect("linked plate");
                let mm = [p.size().x, p.size().y, p.thickness].map(super::paint::number);
                Preview {
                    edges: b.features(&s).into_iter().map(|f| f.geometry).collect(),
                    size: format!("{} mm", mm.join(" × ")),
                    center: (p.low + p.high) * 0.5,
                    scale: (74. / p.size().x).min(46. / p.size().y) as f32,
                }
            })
            .collect()
    })
}

fn row(panel: &Panel, index: usize) -> Rect {
    let r = panel.popover();
    Rect::xywh(
        r.origin.x + 8.,
        r.origin.y + 42. + 64. * index as f32,
        r.size.x - 16.,
        62.,
    )
}

pub(super) fn click(host: &mut impl HostInteractionSurface, full: Rect, panel: &Panel, p: P) {
    let now = host.host_now_ms();
    let (state, ids, _, _) = host.ix_alloc_fields_mut();
    let cad = state.cad.as_mut().unwrap();
    cad.examples = false;
    let Some(i) = (0..EXAMPLES.len()).find(|&i| row(panel, i).contains(p)) else {
        return;
    };
    let mutation = CollabDocumentMutation::Unsupported(CollabUnsupportedFeature::PageStructure);
    if !state.allows_document_edit(mutation, now) {
        return;
    }
    let (title, raw) = EXAMPLES[i];
    let name = Some(translate(&state.editor_ui, title).to_owned());
    let doc = jian_ops_schema::load_str(raw)
        .expect("bundled CAD example")
        .value;
    let children = Some(doc.children);
    let before = state.snapshot_for_history();
    let page = if let Some(ids) = ids {
        state
            .add_page_with_allocator(name, children, ids)
            .ok()
            .flatten()
    } else {
        state.add_page_with_name_and_children(name, children)
    };
    if page.is_none() {
        state.cad.as_mut().unwrap().error = Some(DraftError::Rejected);
        return;
    }
    state.history_push_past(before);
    state.cad_open_part();
    fit(state, full);
}

fn thumbnail(cx: &mut PaintCx<'_>, preview: &Preview, center: P, ink: Color) {
    let at = |p: Point| center + (p - preview.center).as_vec2() * P::new(1., -1.) * preview.scale;
    for edge in &preview.edges {
        match *edge {
            Entity::Line { start, end } => cx.backend.stroke_line(at(start), at(end), ink, 1.),
            Entity::Circle { center, radius } => {
                let r = P::splat(radius as f32 * preview.scale);
                cx.backend.stroke_oval(
                    Rect {
                        origin: at(center) - r,
                        size: 2. * r,
                    },
                    ink,
                    1.,
                );
            }
            _ => {}
        }
    }
}

pub(super) fn paint(
    cx: &mut PaintCx<'_>,
    state: &EditorState,
    t: &Theme,
    panel: &Panel,
    cad: &CadSession,
) {
    if !cad.examples {
        return;
    }
    let tr = |key| translate(&state.editor_ui, key);
    let mut r = panel.popover();
    r.size.y = 50. + EXAMPLES.len() as f32 * 64.;
    chrome::card(cx, r, t);
    chrome::heading(
        cx,
        r.origin + P::new(16., 21.),
        r.size.x - 32.,
        tr("cad.examplePage"),
        t.foreground,
    );
    let ink = chrome::accent(t);
    for (i, demo) in previews().iter().enumerate() {
        let row = row(panel, i);
        let at = row.origin + P::Y * 31.;
        let hover = cad.pointer.is_some_and(|p| row.contains(P::from_array(p)));
        if hover {
            cx.backend.fill_round_rect(row, 7., t.row_selected_primary);
        }
        thumbnail(cx, demo, at + P::X * 49., ink);
        chrome::heading(
            cx,
            at + P::new(102., -10.),
            row.size.x - 134.,
            tr(EXAMPLES[i].0),
            t.foreground,
        );
        chrome::left(
            cx,
            at + P::new(102., 11.),
            row.size.x - 134.,
            &demo.size,
            t.muted_foreground,
        );
        chrome::icon(
            cx,
            at + P::X * (row.size.x - 17.),
            "M5 12h14M12 5v14",
            17.,
            ink,
        );
    }
}
