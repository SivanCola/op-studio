//! APP MODE screen-switcher pill row shared by paint and hit-testing.
//!
//! Track C-2 of the interactive-preview plan: one pill per routed screen,
//! the currently-mounted screen highlighted, click dispatches
//! `router.replace(path)` (the host wires the click, see
//! `op-host-native/src/widget_host/preview_frame.rs`). This is also the
//! escape hatch for a screen whose nav tab Track A never managed to bind to
//! `on_tap` — the row always lets every screen be reached directly.
//!
//! Sibling of `preview_device_switcher.rs` — same paint/hit-test split,
//! positioned directly BELOW its pill (never the same row) so the two
//! floating controls can never collide.

use crate::widgets::file_menu::truncate_to_width;
use crate::widgets::preview_device_switcher::PreviewDeviceSwitcher;
use crate::widgets::PaintCx;
use crate::{Point2D, Rect, TextLayout, Theme};

const PILL_H: f32 = 24.0;
const PILL_W: f32 = 88.0;
const PILL_GAP: f32 = 6.0;
const RADIUS: f32 = 10.0;
/// Gap below the device switcher's pill so the two rows never touch.
const ROW_GAP: f32 = 8.0;
const LABEL_FONT: f32 = 11.0;
const LABEL_PAD_X: f32 = 8.0;

#[derive(Clone, Copy, Debug, Default)]
pub struct ScreenScroll {
    active: Option<usize>,
    offset: f32,
    width: f32,
    pub grab: Option<f32>,
}

pub struct ScreenStrip {
    pub content: Rect,
    pub row: Rect,
    pub track: Rect,
    pub thumb: Rect,
    active: Option<usize>,
    pub offset: f32,
    pub limit: f32,
}

impl ScreenStrip {
    pub fn new(canvas: Rect, count: usize, active: Option<usize>, scroll: ScreenScroll) -> Self {
        let natural = ScreenSwitcherPills::row_rect(canvas, count);
        let width = natural.size.x.min((canvas.size.x - 24.0).max(0.0));
        let limit = (natural.size.x - width).max(0.0);
        let mut offset = scroll.offset.clamp(0.0, limit);
        if active != scroll.active || width != scroll.width {
            if let Some(index) = active {
                let start = index as f32 * (PILL_W + PILL_GAP);
                if start < offset || start + PILL_W > offset + width {
                    offset = (start + (PILL_W - width) / 2.0).clamp(0.0, limit);
                }
            }
        }
        let left = canvas.origin.x + (canvas.size.x - width) / 2.0;
        let row = Rect::xywh(left, natural.origin.y, width, PILL_H);
        let content = Rect::xywh(
            left - offset,
            canvas.origin.y,
            natural.size.x,
            canvas.size.y,
        );
        let track = Rect::xywh(left, row.origin.y + PILL_H, width, 12.0);
        let thumb_width = (width * width / natural.size.x.max(1.0))
            .max(32.0)
            .min(width);
        let travel = width - thumb_width;
        let thumb = Rect::xywh(
            left + travel * offset / limit.max(0.001),
            track.origin.y + 3.0,
            thumb_width,
            6.0,
        );
        Self {
            content,
            row,
            track,
            thumb,
            active,
            offset,
            limit,
        }
    }

    pub fn scroll_to(&self, scroll: &mut ScreenScroll, offset: f32) {
        scroll.offset = offset.clamp(0.0, self.limit);
        scroll.width = self.row.size.x;
        scroll.active = self.active;
    }

    pub fn drag(&self, scroll: &mut ScreenScroll, x: f32) {
        let grab = scroll.grab.unwrap_or(self.thumb.size.x / 2.0);
        let position = x - self.track.origin.x - grab;
        let travel = (self.track.size.x - self.thumb.size.x).max(0.001);
        self.scroll_to(scroll, position * self.limit / travel);
    }

    pub fn contains(&self, point: Point2D) -> bool {
        self.row.contains(point) || (self.limit > 0.0 && self.track.contains(point))
    }
}

/// One pill per screen. Only meaningful in APP MODE (multi-screen); the
/// host paints/hit-tests this row only when `PreviewSession::is_app_mode`.
pub struct ScreenSwitcherPills<'a> {
    /// Display labels, in the SAME order as the session's screen list
    /// (`PreviewSession::screen_switcher_entries`) — index `i` here is the
    /// path at index `i` there.
    pub labels: &'a [String],
    /// Index of the currently-mounted screen, if resolvable.
    pub active: Option<usize>,
    /// Index of the pill under the cursor (hover wash).
    pub hover: Option<usize>,
}

impl ScreenSwitcherPills<'_> {
    fn row_width(count: usize) -> f32 {
        if count == 0 {
            return 0.0;
        }
        count as f32 * PILL_W + count.saturating_sub(1) as f32 * PILL_GAP
    }

    /// Row bounds: horizontally centered like the device switcher's pill,
    /// its top edge `ROW_GAP` below that pill's bottom edge.
    pub fn row_rect(canvas: Rect, count: usize) -> Rect {
        let width = Self::row_width(count);
        let device_pill = PreviewDeviceSwitcher::pill_rect(canvas);
        Rect {
            origin: Point2D::new(
                canvas.origin.x + (canvas.size.x - width) / 2.0,
                device_pill.origin.y + device_pill.size.y + ROW_GAP,
            ),
            size: Point2D::new(width, PILL_H),
        }
    }

    /// Fixed-width pill rects (no text measurement needed) so hit-testing
    /// never depends on a `RenderBackend` — only paint truncates labels.
    pub fn pill_rects(canvas: Rect, count: usize) -> Vec<Rect> {
        let row = Self::row_rect(canvas, count);
        (0..count)
            .map(|i| Rect {
                origin: Point2D::new(row.origin.x + i as f32 * (PILL_W + PILL_GAP), row.origin.y),
                size: Point2D::new(PILL_W, PILL_H),
            })
            .collect()
    }

    pub fn hit_test(canvas: Rect, count: usize, point: Point2D) -> Option<usize> {
        let row = Self::row_rect(canvas, count);
        let offset = point.x - row.origin.x;
        let index = (offset / (PILL_W + PILL_GAP)) as usize;
        (index < count
            && offset >= 0.0
            && offset - index as f32 * (PILL_W + PILL_GAP) <= PILL_W
            && point.y >= row.origin.y
            && point.y <= row.origin.y + PILL_H)
            .then_some(index)
    }

    pub fn paint(&self, cx: &mut PaintCx<'_>, canvas: Rect, theme: &Theme) {
        self.paint_range(cx, canvas, theme, canvas);
    }

    pub fn paint_scrollable(&self, cx: &mut PaintCx<'_>, strip: &ScreenStrip, theme: &Theme) {
        cx.backend.save();
        cx.backend.clip_rect(strip.row);
        self.paint_range(cx, strip.content, theme, strip.row);
        cx.backend.restore();
        if strip.limit > 0.0 {
            let mut track = strip.track;
            track.origin.y += 3.0;
            track.size.y = 6.0;
            cx.backend.fill_round_rect(track, 3.0, theme.border);
            cx.backend
                .fill_round_rect(strip.thumb, 3.0, theme.muted_foreground);
        }
    }

    fn paint_range(&self, cx: &mut PaintCx<'_>, canvas: Rect, theme: &Theme, clip: Rect) {
        let row = Self::row_rect(canvas, self.labels.len());
        let stride = PILL_W + PILL_GAP;
        let first = ((clip.origin.x - row.origin.x) / stride) as usize;
        let end = ((clip.origin.x + clip.size.x - row.origin.x) / stride).ceil() as usize;
        for index in first..end.min(self.labels.len()) {
            let rect = Rect::xywh(
                row.origin.x + index as f32 * stride,
                row.origin.y,
                PILL_W,
                PILL_H,
            );
            let active = self.active == Some(index);
            let fill = if active {
                theme.accent
            } else if self.hover == Some(index) {
                theme.muted
            } else {
                theme.card
            };
            cx.backend.fill_round_rect(rect, RADIUS, fill);
            cx.backend
                .stroke_round_rect(rect, RADIUS, theme.border, 1.0);

            let max_label_w = (rect.size.x - LABEL_PAD_X * 2.0).max(0.0);
            let label = truncate_to_width(cx, &self.labels[index], LABEL_FONT, max_label_w);
            let text_width = cx
                .backend
                .measure_text_family(&label, LABEL_FONT, "system-ui");
            let text_color = if active {
                theme.accent_foreground
            } else {
                theme.foreground
            };
            let layout = TextLayout::single_run(
                &label,
                "system-ui",
                LABEL_FONT,
                text_color.to_jian(),
                Point2D::new(0.0, 0.0),
            );
            let text_x = rect.origin.x + (rect.size.x - text_width) / 2.0;
            let baseline_y = rect.origin.y + rect.size.y / 2.0 + 4.0;
            cx.backend
                .draw_text(&layout, Point2D::new(text_x, baseline_y));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Point2D, Rect};

    fn canvas() -> Rect {
        Rect {
            origin: Point2D::new(100.0, 40.0),
            size: Point2D::new(1000.0, 700.0),
        }
    }

    #[test]
    fn row_is_centered_below_device_switcher_pill() {
        let row = ScreenSwitcherPills::row_rect(canvas(), 3);
        let device_pill = PreviewDeviceSwitcher::pill_rect(canvas());
        assert_eq!(row.size.y, PILL_H);
        assert!((row.origin.y - (device_pill.origin.y + device_pill.size.y + ROW_GAP)).abs() < 0.5);
        let expected_w = 3.0 * PILL_W + 2.0 * PILL_GAP;
        assert!((row.size.x - expected_w).abs() < 0.5);
        assert!(
            (row.origin.x - (canvas().origin.x + (canvas().size.x - expected_w) / 2.0)).abs() < 0.5
        );
    }

    #[test]
    fn zero_screens_yields_empty_row() {
        let row = ScreenSwitcherPills::row_rect(canvas(), 0);
        assert_eq!(row.size.x, 0.0);
        assert!(ScreenSwitcherPills::pill_rects(canvas(), 0).is_empty());
    }

    #[test]
    fn scrolled_row_hit_ignores_gaps_and_outside_points() {
        let row = ScreenSwitcherPills::row_rect(canvas(), 81);
        let hit = |offset| {
            ScreenSwitcherPills::hit_test(
                canvas(),
                81,
                Point2D::new(row.origin.x + offset, row.origin.y + 2.0),
            )
        };
        assert_eq!(hit(-1.0), None);
        assert_eq!(hit(PILL_W + 1.0), None);
        assert_eq!(hit(row.size.x - 1.0), Some(80));
        assert_eq!(hit(row.size.x + 1.0), None);
    }

    #[test]
    fn pills_are_evenly_spaced_and_hit_test_by_index() {
        let rects = ScreenSwitcherPills::pill_rects(canvas(), 3);
        assert_eq!(rects.len(), 3);
        for rect in &rects {
            assert_eq!(rect.size.x, PILL_W);
            assert_eq!(rect.size.y, PILL_H);
        }
        assert!((rects[1].origin.x - (rects[0].origin.x + PILL_W + PILL_GAP)).abs() < 0.5);

        let midpoint = |rect: Rect| {
            Point2D::new(
                rect.origin.x + rect.size.x / 2.0,
                rect.origin.y + rect.size.y / 2.0,
            )
        };
        assert_eq!(
            ScreenSwitcherPills::hit_test(canvas(), 3, midpoint(rects[2])),
            Some(2)
        );
        assert_eq!(
            ScreenSwitcherPills::hit_test(canvas(), 3, Point2D::new(0.0, 0.0)),
            None
        );
    }
}
