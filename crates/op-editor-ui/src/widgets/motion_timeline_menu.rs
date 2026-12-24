//! The menu that edits one item of a timeline lane: a recording or a part of
//! a video. It rises over the canvas like the screen dropdown.

use crate::theme::Theme;
use crate::widgets::icons::{draw_icon, Icon};
use crate::widgets::motion_timeline_layout::MENU_ROW_H;
use crate::widgets::{text_metrics, PaintCx};
use crate::{Point2D, Rect, TextLayout};
use jian_ops_schema::motion::MotionTrigger;
use op_editor_core::Locale;

const MENU_W: f32 = 200.0;
pub(crate) const MENU_PAD: f32 = 4.0;
/// Volumes the menu offers, in percent.
const VOLUMES: [u8; 5] = [25, 50, 75, 100, 150];

#[derive(Debug, Clone, PartialEq)]
pub struct LaneMenuRow<A> {
    pub label: String,
    pub icon: Option<Icon>,
    pub checked: bool,
    pub enabled: bool,
    pub destructive: bool,
    pub action: A,
}

impl<A> LaneMenuRow<A> {
    pub(crate) fn new(label: impl Into<String>, action: A) -> Self {
        Self {
            label: label.into(),
            icon: None,
            checked: false,
            enabled: true,
            destructive: false,
            action,
        }
    }

    pub(crate) fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }
}

/// The open menu of `item_id` on the lane of layer `node_id`.
#[derive(Debug, Clone, PartialEq)]
pub struct LaneMenu<A> {
    pub node_id: String,
    pub item_id: String,
    pub rows: Vec<LaneMenuRow<A>>,
}

impl<A> LaneMenu<A> {
    /// The menu's frame, its bottom at `bottom`, and one rect per row.
    pub(crate) fn layout(&self, x: f32, bottom: f32) -> (Rect, Vec<Rect>) {
        let height = self.rows.len() as f32 * MENU_ROW_H + MENU_PAD * 2.0;
        let frame = Rect::xywh(x, (bottom - height).max(MENU_PAD), MENU_W, height);
        let rows = (0..self.rows.len())
            .map(|index| {
                Rect::xywh(
                    x + MENU_PAD,
                    frame.origin.y + MENU_PAD + index as f32 * MENU_ROW_H,
                    MENU_W - MENU_PAD * 2.0,
                    MENU_ROW_H,
                )
            })
            .collect();
        (frame, rows)
    }

    pub(crate) fn paint(&self, cx: &mut PaintCx<'_>, theme: &Theme, layout: &(Rect, Vec<Rect>)) {
        let (frame, rows) = layout;
        cx.backend.fill_round_rect(*frame, 8.0, theme.popover);
        cx.backend.stroke_round_rect(*frame, 8.0, theme.border, 1.0);
        for (row, rect) in self.rows.iter().zip(rows) {
            let color = if !row.enabled {
                theme.muted_foreground
            } else if row.destructive {
                theme.destructive
            } else {
                theme.popover_foreground
            };
            let glyph = if row.checked {
                Some(Icon::Check)
            } else {
                row.icon
            };
            if let Some(glyph) = glyph {
                draw_icon(
                    cx.backend,
                    glyph,
                    Point2D::new(rect.origin.x + 6.0, rect.origin.y + 7.0),
                    12.0,
                    color,
                    1.4,
                );
            }
            let label = text_metrics::fit_chrome(cx.backend, &row.label, rect.size.x - 34.0, 12.0);
            let text = TextLayout::single_run(
                &label,
                "system-ui",
                12.0,
                color.to_jian(),
                Point2D::new(0.0, 0.0),
            );
            cx.backend.draw_text(
                &text,
                Point2D::new(
                    rect.origin.x + 26.0,
                    jian_widgets::centered_text_baseline_y(*rect, 12.0),
                ),
            );
        }
    }
}

/// Mute and the volumes to choose from.
pub(crate) fn sound_rows<A>(
    muted: bool,
    volume: f32,
    locale: Locale,
    toggle: A,
    set: impl Fn(u8) -> A,
) -> Vec<LaneMenuRow<A>> {
    let tr = |key| op_i18n::translate(locale, key);
    let mut rows = vec![LaneMenuRow::new(tr("audio.mute"), toggle).checked(muted)];
    rows.extend(VOLUMES.map(|percent| {
        LaneMenuRow::new(format!("{} {percent}%", tr("audio.volume")), set(percent))
            .checked((volume * 100.0).round() == f32::from(percent))
    }));
    rows
}

/// What can start the item: the screen loading, scrolling into view, or one
/// of the screen's manual animations.
pub(crate) fn trigger_rows<A>(
    current: (MotionTrigger, Option<&str>),
    manual_ids: &[String],
    locale: Locale,
    set: impl Fn(MotionTrigger, Option<String>) -> A,
) -> Vec<LaneMenuRow<A>> {
    let tr = |key| op_i18n::translate(locale, key);
    let plays = |on: &str| format!("{}: {on}", tr("audio.playsOn"));
    let mut rows: Vec<_> = [
        ("motion.trigger.mount", MotionTrigger::Mount),
        ("motion.trigger.inView", MotionTrigger::InView),
    ]
    .into_iter()
    .map(|(key, trigger)| {
        LaneMenuRow::new(plays(tr(key)), set(trigger, None)).checked(current.0 == trigger)
    })
    .collect();
    rows.extend(manual_ids.iter().map(|id| {
        LaneMenuRow::new(plays(id), set(MotionTrigger::Manual, Some(id.clone())))
            .checked(current == (MotionTrigger::Manual, Some(id)))
    }));
    rows
}

pub(crate) fn delete_row<A>(locale: Locale, action: A) -> LaneMenuRow<A> {
    let mut row = LaneMenuRow::new(op_i18n::translate(locale, "common.delete"), action);
    row.destructive = true;
    row
}
