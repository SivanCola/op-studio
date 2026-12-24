use super::{canvas, chrome, chrome::label, fit, HostInteractionSurface, PaintCx, Panel, Rect, P};
use crate::{widgets::editor_state_ext::translate, Theme};
use op_editor_core::{
    cad_2d::{exchange::FileAction, CadSession, CadTool},
    EditorState,
};

pub fn import_dxf(
    host: &mut impl HostInteractionSurface,
    src: &str,
) -> Result<Vec<String>, String> {
    let (_, _, w, h) = host.ix_flags();
    let now = host.host_now_ms();
    let (state, ids, _, _) = host.ix_alloc_fields_mut();
    let warnings = state.import_dxf(ids, src, now)?;
    if let Some(r) = state.cad.as_mut().and_then(|s| s.output.report.as_mut()) {
        for detail in &mut r.details {
            detail.text = localize(&detail.text, |key| translate(&state.editor_ui, key));
        }
    }
    let full = canvas::canvas_rect(state, w, h);
    fit(state, full);
    host.host_mark_dirty();
    Ok(warnings)
}

const SCALES: &[(f64, &str)] = &[
    (1., "1:1"),
    (0.5, "1:2"),
    (0.2, "1:5"),
    (0.1, "1:10"),
    (0.05, "1:20"),
    (0.02, "1:50"),
    (0.01, "1:100"),
    (0.005, "1:200"),
    (2., "2:1"),
    (5., "5:1"),
];
const REPORT: &str = "M5 3h14v18H5zM9 8h6M9 12h6M9 16h4";
const IMPORT: &str = "M3 15v5h18v-5M12 3v13M6 10l6 6 6-6";
const EXPORT: &str = "M3 15v5h18v-5M12 16V3M6 9l6-6 6 6";
const WINDOW: &str = "M3 9V4h5M16 4h5v5M21 15v5h-5M8 20H3v-5M8 9h8v6H8z";

fn area(panel: &Panel, report: bool) -> Rect {
    let mut r = panel.popover();
    r.size.y = if report { 310. } else { 262. };
    r
}

fn cell(panel: &Panel, i: usize) -> Rect {
    let r = panel.popover();
    let w = r.size.x;
    let pair = (w - 36.) / 2.;
    let third = (w - 44.) / 3.;
    let row = |x, y, width| Rect::xywh(r.origin.x + x, r.origin.y + y, width, 34.);
    match i {
        0 | 1 => row(14. + i as f32 * (pair + 8.), 46., pair),
        8 | 9 => row(14. + (i - 8) as f32 * (pair + 8.), 88., pair),
        2..=4 => row(14. + (i - 2) as f32 * (third + 8.), 172., third),
        5 | 6 => row(14. + (i - 5) as f32 * (pair + 8.), 214., pair),
        7 => row(w - 42., 6., 30.),
        _ => row(14., 262., w - 28.),
    }
}

pub(super) fn click(cad: &mut CadSession, panel: &Panel, p: P) {
    if cad.output.report_page.is_some() {
        report_click(cad, panel, p);
        return;
    }
    if cad.output.report.is_some() && cell(panel, 10).contains(p) {
        cad.output.report_page = Some(0);
        return;
    }
    let page = &mut cad.output.page;
    let Some(index) = (0..10).find(|&i| cell(panel, i).contains(p)) else {
        if !area(panel, cad.output.report.is_some()).contains(p) {
            cad.output.open = false;
        }
        return;
    };
    cad.output.notice = None;
    match index {
        0 | 1 | 6 | 8 | 9 => {
            cad.output.request = Some(match index {
                0 => FileAction::Import,
                1 => FileAction::Dxf,
                8 => FileAction::Cut,
                9 => FileAction::Stl,
                _ => FileAction::Pdf(*page),
            });
            cad.output.open = false
        }
        2 => {
            let [w, h] = page.paper_mm;
            let mut sheet = if w.max(h) > 300. {
                [297., 210.]
            } else {
                [420., 297.]
            };
            if w < h {
                sheet.swap(0, 1)
            }
            page.paper_mm = sheet
        }
        3 => page.paper_mm.swap(0, 1),
        4 => {
            let current = SCALES
                .iter()
                .position(|(s, _)| *s == page.scale)
                .unwrap_or_default();
            page.scale = SCALES[(current + 1) % SCALES.len()].0;
        }
        5 if page.window.is_some() => page.window = None,
        5 => cad.set_tool(CadTool::Window),
        _ => cad.output.open = false,
    }
}

pub(super) fn paint(
    cx: &mut PaintCx<'_>,
    state: &EditorState,
    t: &Theme,
    panel: &Panel,
    cad: &CadSession,
) {
    if !cad.output.open {
        return;
    }
    if let (Some(page), Some(report)) = (cad.output.report_page, &cad.output.report) {
        paint_report(cx, state, t, panel, report, page);
        return;
    }
    let page = cad.output.page;
    let [w, h] = page.paper_mm;
    let tr = |key| translate(&state.editor_ui, key);
    let scale = SCALES
        .iter()
        .find(|(s, _)| *s == page.scale)
        .map_or("1:1", |(_, l)| l);
    let texts = [
        tr("cad.importDxf"),
        tr("cad.exportDxf"),
        if w.max(h) > 300. { "A3" } else { "A4" },
        if w > h {
            tr("cad.landscape")
        } else {
            tr("cad.portrait")
        },
        scale,
        if page.window.is_some() {
            tr("cad.clearWindow")
        } else {
            tr("cad.window")
        },
        tr("cad.exportPdf"),
        tr("common.close"),
        tr("cad.cutDxf"),
        tr("cad.partStl"),
    ];
    let report = cad.output.report.is_some();
    let r = area(panel, report);
    chrome::card(cx, r, t);
    chrome::icon(
        cx,
        r.origin + P::new(23., 22.),
        chrome::FOLDER,
        20.,
        t.foreground,
    );
    chrome::heading(
        cx,
        r.origin + P::new(40., 22.),
        r.size.x - 84.,
        tr("cad.files"),
        t.foreground,
    );
    chrome::rule(cx, r, 136., t);
    for (i, key) in ["cad.paper", "cad.orientation", "cad.plotScale"]
        .iter()
        .enumerate()
    {
        let rect = cell(panel, i + 2);
        chrome::left(
            cx,
            rect.origin + P::new(2., -14.),
            rect.size.x - 4.,
            tr(key),
            t.muted_foreground,
        );
    }
    if report {
        chrome::rule(cx, r, 259., t);
    }
    let icons = [
        IMPORT,
        EXPORT,
        "",
        "",
        "",
        WINDOW,
        EXPORT,
        chrome::CLOSE,
        chrome::PART,
        chrome::CUBE,
        REPORT,
    ];
    for (i, text) in texts
        .into_iter()
        .chain(report.then(|| tr("cad.importReport")))
        .enumerate()
    {
        let b = cell(panel, i);
        let center = b.origin + b.size * 0.5;
        let hover = cad.pointer.is_some_and(|p| b.contains(P::from_array(p)));
        let active = i == 5 && page.window.is_some();
        let bg = if i == 6 {
            t.primary
        } else if active {
            t.row_selected_primary
        } else if hover {
            t.button_hover
        } else {
            t.popover
        };
        let fg = if i == 6 {
            t.primary_foreground
        } else if active || i == 10 {
            chrome::accent(t)
        } else {
            t.foreground
        };
        cx.backend.fill_round_rect(b, 7., bg);
        if !matches!(i, 6 | 7 | 10) {
            cx.backend.stroke_round_rect(b, 7., t.border, 1.);
        }
        if i == 7 {
            chrome::icon(cx, center, icons[i], 17., fg);
            continue;
        }
        if (2..=4).contains(&i) {
            chrome::left(cx, b.origin + P::new(10., 17.), b.size.x - 38., text, fg);
            chrome::icon(
                cx,
                b.origin + P::new(b.size.x - 15., 17.),
                "M19 10a8 8 0 1 0-2 8M19 4v6h-6",
                15.,
                t.muted_foreground,
            );
        } else if b.size.x >= 104. {
            let w = chrome::measure(cx, text).min(b.size.x - 44.);
            chrome::icon(cx, center - P::X * (w * 0.5 + 9.), icons[i], 17., fg);
            chrome::left(cx, center + P::X * (5. - w * 0.5), w + 2., text, fg);
        } else {
            label(cx, center, b.size.x - 6., text, fg);
        }
    }
}

use op_editor_core::cad_2d::exchange::ImportReport;

const ROWS: usize = 8;
const LINE: f32 = 25.;

fn report_rect(panel: &Panel, total: usize, success: bool) -> Rect {
    let mut rect = panel.popover();
    let header = if success { 113. } else { 48. };
    rect.size.y = header + total.clamp(1, ROWS) as f32 * LINE + 62.;
    rect
}

fn controls(r: Rect, index: usize) -> Rect {
    let w = r.size.x;
    let step = ((w - 104.) / 4.).clamp(18., 32.);
    let (x, width) = match index {
        0 => (12., step),
        1 => (12. + step, step * 2.),
        2 => (12. + step * 3., step),
        _ => (w - 96., 82.),
    };
    Rect::xywh(r.origin.x + x, r.origin.y + r.size.y - 43., width, 31.)
}

// Keep all diagnostics accessible at narrow canvas widths. Use the same
// conservative glyph budget for paint, keyboard and pointer pagination.
fn rows(panel: &Panel, report: &ImportReport) -> Vec<(String, bool)> {
    let width = (panel.popover().size.x - 60.).max(14.) as usize;
    let mut lines = Vec::new();
    for detail in &report.details {
        let loss = detail.loss;
        let mut row = String::new();
        let mut used = 0;
        for c in detail.text.chars() {
            let advance = match c {
                'a'..='z' if c != 'w' && c != 'm' => 9,
                '0'..='9' | ' ' | '.' | ',' => 8,
                'A'..='Z' => 12,
                _ => 14,
            };
            if used + advance > width && !row.is_empty() {
                lines.push((std::mem::take(&mut row), loss));
                used = 0;
            }
            used += advance;
            row.push(c);
        }
        lines.push((row, loss));
    }
    lines
}
pub(super) fn report_key(cad: &mut CadSession, panel: &Panel, key: &str) {
    let out = &mut cad.output;
    let (Some(page), Some(report)) = (&mut out.report_page, &out.report) else {
        return;
    };
    let last = rows(panel, report).len().saturating_sub(1) / ROWS;
    *page = (*page).min(last);
    match key {
        "ArrowLeft" | "PageUp" => *page = page.saturating_sub(1),
        "ArrowRight" | "PageDown" => *page = (*page + 1).min(last),
        "Escape" | "Enter" => {
            out.open = false;
            out.report_page = None;
        }
        _ => {}
    }
}
fn report_click(cad: &mut CadSession, panel: &Panel, p: P) {
    let Some(report) = &cad.output.report else {
        return;
    };
    let r = report_rect(panel, rows(panel, report).len(), report.objects.is_some());
    let key = match (0..4).find(|&i| controls(r, i).contains(p)) {
        Some(0) => "ArrowLeft",
        Some(2) => "ArrowRight",
        Some(3) => "Escape",
        _ if !r.contains(p) => "Escape",
        _ => return,
    };
    report_key(cad, panel, key)
}

fn paint_report(
    cx: &mut PaintCx<'_>,
    state: &EditorState,
    t: &Theme,
    panel: &Panel,
    report: &ImportReport,
    page: usize,
) {
    let rows = rows(panel, report);
    let pages = rows.len().div_ceil(ROWS).max(1);
    let page = page.min(pages - 1);
    let success = report.objects.is_some();
    let r = report_rect(panel, rows.len(), success);
    let tr = |key| translate(&state.editor_ui, key);
    let w = r.size.x;
    let warning = if t.background.r > 0.5 {
        crate::Color::rgb_u8(161, 86, 3)
    } else {
        t.status_warning
    };
    chrome::card(cx, r, t);
    let title = if success {
        "cad.importReport"
    } else {
        "cad.importFailed"
    };
    let color = if success { t.foreground } else { t.destructive };
    chrome::icon(cx, r.origin + P::new(23., 23.), REPORT, 19., color);
    chrome::heading(
        cx,
        r.origin + P::new(40., 23.),
        if success { w - 166. } else { w - 56. },
        tr(title),
        color,
    );
    if let Some([g, l, d]) = report.objects {
        let unit = report.source_unit_mm.unwrap_or(1.);
        chrome::right(
            cx,
            r.origin + P::new(w - 16., 23.),
            114.,
            &format!("1 DXF = {unit} mm"),
            t.muted_foreground,
        );
        let stats = Rect::xywh(r.origin.x + 14., r.origin.y + 45., w - 28., 58.);
        cx.backend
            .fill_round_rect(stats, 7., t.muted.with_alpha(0.60));
        let step = stats.size.x / 4.;
        for (i, (key, n)) in [
            ("cad.importedGeometry", g),
            ("cad.importedText", l),
            ("cad.importedDims", d),
            ("cad.skipped", report.skipped),
        ]
        .into_iter()
        .enumerate()
        {
            let origin = stats.origin + P::X * (i as f32 * step);
            if i > 0 {
                cx.backend.fill_rect(
                    Rect::xywh(origin.x.round(), origin.y + 11., 1., 36.),
                    t.border,
                );
            }
            let at = origin + P::new(12., 17.);
            let loss = i == 3 && n > 0;
            chrome::left(
                cx,
                at,
                step - 16.,
                tr(key),
                if loss { warning } else { t.muted_foreground },
            );
            chrome::heading(
                cx,
                at + P::Y * 23.,
                step - 16.,
                &n.to_string(),
                if loss { warning } else { t.foreground },
            );
        }
    }
    let origin = r.origin + P::new(23., if success { 125. } else { 60. });
    if rows.is_empty() && success {
        let color = chrome::success(t);
        chrome::icon(cx, origin, chrome::CHECK, 18., color);
        chrome::left(
            cx,
            origin + P::X * 18.,
            w - 56.,
            tr("cad.cleanImport"),
            color,
        );
    }
    for (i, (line, loss)) in rows.iter().skip(page * ROWS).take(ROWS).enumerate() {
        let at = origin + P::Y * (i as f32 * LINE);
        let color = if !success {
            t.destructive
        } else if *loss {
            warning
        } else {
            chrome::accent(t)
        };
        let path = if *loss || !success {
            "M12 3L2 21h20zM12 9v5M12 16v2"
        } else {
            "M12 2a10 10 0 1 0 0 20 10 10 0 1 0 0-20M12 11v6M12 7v2"
        };
        chrome::icon(cx, at, path, 15., color);
        chrome::left(cx, at + P::X * 18., w - 54., line, t.foreground);
    }
    chrome::rule(cx, r, r.size.y - 55., t);
    for i in 0..4 {
        let b = controls(r, i);
        let at = b.origin + b.size * 0.5;
        let hover = state
            .cad
            .as_ref()
            .and_then(|c| c.pointer)
            .is_some_and(|p| b.contains(P::from_array(p)));
        match i {
            3 => {
                cx.backend.fill_round_rect(b, 7., t.primary);
                label(
                    cx,
                    at,
                    b.size.x - 8.,
                    tr("common.close"),
                    t.primary_foreground,
                );
            }
            _ if pages == 1 => continue,
            1 => label(
                cx,
                at,
                b.size.x - 2.,
                &format!("{} / {pages}", page + 1),
                t.muted_foreground,
            ),
            _ => {
                let enabled = if i == 0 { page > 0 } else { page + 1 < pages };
                if enabled && hover {
                    cx.backend.fill_round_rect(b, 6., t.button_hover);
                }
                let path = if i == 0 {
                    "M15 5l-7 7 7 7"
                } else {
                    "M9 5l7 7-7 7"
                };
                chrome::icon(
                    cx,
                    at,
                    path,
                    18.,
                    if enabled { t.foreground } else { t.border },
                );
            }
        }
    }
}

fn localize(raw: &str, tr: impl Fn(&'static str) -> &'static str) -> String {
    let (prefix, reason) = raw
        .split_once(" × ")
        .map_or((String::new(), raw), |(n, msg)| (format!("{n} × "), msg));
    let value = match reason {
        "Expanded INSERT into editable objects" => format!("INSERT · {}", tr("cad.expanded")),
        "DIMENSION restyled in mm" => format!("DIMENSION · {}", tr("cad.dimensionStyle")),
        "DIMENSION imported as static graphics" => format!("DIMENSION · {}", tr("cad.staticDim")),
        "MTEXT inline styling flattened" => format!("MTEXT · {}", tr("cad.flattenedStyle")),
        "MTEXT layout approximated" => format!("MTEXT · {}", tr("cad.textLayout")),
        "Text alignment approximated" | "Text font or transform approximated" => {
            format!("TEXT · {}", tr("cad.textLayout"))
        }
        "No drawing units. Assumed millimeters" => tr("cad.assumedMm").to_owned(),
        "Hidden content excluded from visible exports" => tr("cad.hiddenExport").to_owned(),
        _ if reason.starts_with("Skipped ") => {
            let s = reason.trim_start_matches("Skipped ");
            let item = if let Some((obj, suffix)) = s.split_once(" (") {
                let detail = match suffix.trim_end_matches(')') {
                    "nonuniform curve scale" => tr("cad.nonUniform"),
                    "non-planar" => tr("cad.nonPlanar"),
                    "paper space" => tr("cad.paperSpace"),
                    rest => rest,
                };
                format!("{obj} · {detail}")
            } else {
                s.into()
            };
            format!("{} {item}", tr("cad.skipped"))
        }
        _ => reason.into(),
    };
    prefix + &value
}
