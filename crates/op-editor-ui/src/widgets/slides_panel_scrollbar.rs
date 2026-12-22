use super::{contains, Color, PaintCx, Point2D, Rect, SlidesPanelLayout, Theme};
use jian_core::scroll::ScrollState;
use op_editor_core::SlidesPanelState;

const RESIZE_CLEARANCE: f32 = 5.0;
const TRACK_WIDTH: f32 = 10.0;

impl SlidesPanelLayout {
    fn scrollbar_track(&self) -> Rect {
        Rect::xywh(
            self.list.origin.x + self.list.size.x - RESIZE_CLEARANCE - TRACK_WIDTH,
            self.list.origin.y,
            TRACK_WIDTH,
            self.list.size.y,
        )
    }

    fn min_thumb_length(&self) -> f32 {
        24.0_f32.min(self.list.size.y * 0.5)
    }

    fn scrollbar_thumb(&self, expanded: bool) -> Option<Rect> {
        let track = self.scrollbar_track();
        let thumb = ScrollState {
            offset: self.offset,
        }
        .thumb(
            track.size.y,
            self.content_height(),
            self.list.size.y,
            self.min_thumb_length(),
        )?;
        let width = if expanded { 8.0 } else { 4.0 };
        Some(Rect::xywh(
            track.origin.x + track.size.x - width,
            track.origin.y + thumb.offset,
            width,
            thumb.len,
        ))
    }

    pub(super) fn scrollbar_hit(&self, point: Point2D) -> bool {
        self.max_scroll() > 0.0 && contains(self.scrollbar_track(), point)
    }

    pub(super) fn paint_scrollbar(&self, cx: &mut PaintCx<'_>, theme: &Theme, expanded: bool) {
        if let Some(thumb) = self.scrollbar_thumb(expanded) {
            cx.backend.fill_round_rect(
                thumb,
                thumb.size.x * 0.5,
                Color {
                    a: if expanded { 0.85 } else { 0.5 },
                    ..theme.muted_foreground
                },
            );
        }
    }

    pub(in crate::widgets) fn begin_scrollbar_drag(
        &self,
        panel: &mut SlidesPanelState,
        pointer_y: f32,
    ) {
        let Some(thumb) = self.scrollbar_thumb(true) else {
            return;
        };
        let grab = pointer_y - thumb.origin.y;
        if (0.0..=thumb.size.y).contains(&grab) {
            panel.scroll_grab_y = grab;
        } else {
            panel.scroll_grab_y = thumb.size.y * 0.5;
            self.drag_scrollbar(panel, pointer_y);
        }
    }

    pub(in crate::widgets) fn drag_scrollbar(
        &self,
        panel: &mut SlidesPanelState,
        pointer_y: f32,
    ) -> bool {
        let previous = panel.scroll.offset;
        let track = self.scrollbar_track();
        panel.scroll.set_from_thumb(
            pointer_y - track.origin.y - panel.scroll_grab_y,
            track.size.y,
            self.content_height(),
            self.list.size.y,
            self.min_thumb_length(),
        );
        previous != panel.scroll.offset
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::slides_panel::{SlidesPanelTabs, SlidesTabRow, DEFAULT_BOARD_ASPECT};
    use crate::widgets::slides_panel_flow::{
        cursor_move, press, release, SlidesPress, SlidesRelease,
    };
    use op_editor_core::{EditorState, LeftPanelTab, SlidesPanelTarget};

    fn layout(count: usize, offset: f32) -> SlidesPanelLayout {
        let panel = Rect::xywh(20.0, 48.0, 240.0, 700.0);
        let tabs = SlidesPanelTabs::new(
            panel,
            LeftPanelTab::Slides,
            &SlidesTabRow {
                chat_label: "Chat",
                layers_label: "Layers",
                slides_label: "Slides",
                chat_available: true,
                slides_available: true,
            },
        );
        SlidesPanelLayout::new(
            panel,
            tabs,
            &vec![DEFAULT_BOARD_ASPECT; count],
            offset,
            Default::default(),
        )
        .unwrap()
    }

    #[test]
    fn only_overflow_scrolls_and_the_resize_gutter_stays_free() {
        let short = layout(2, 0.0);
        let long = layout(1000, 0.0);
        let point = Point2D::new(253.0, 180.0);
        assert!(short.scrollbar_thumb(false).is_none());
        assert!(!short.scrollbar_hit(point));
        assert_eq!(long.hit(point), Some(SlidesPanelTarget::Scrollbar));
        assert!(!long.scrollbar_hit(Point2D::new(256.0, point.y)));
        assert!(!long.scrollbar_hit(Point2D::new(point.x, long.list.origin.y - 1.0)));
        assert!(!long.scrollbar_hit(Point2D::new(
            point.x,
            long.list.origin.y + long.list.size.y + 1.0
        )));
        assert_eq!(long.scrollbar_thumb(false).unwrap().size.x, 4.0);
        assert_eq!(
            long.scrollbar_thumb(true).unwrap().size,
            Point2D::new(8.0, 24.0)
        );
        assert_eq!(long.thumb_rect(0), short.thumb_rect(0));
    }

    #[test]
    fn track_click_centers_and_drag_keeps_the_grab_offset_without_reordering() {
        let mut state = EditorState::default();
        let first = layout(81, 0.0);
        let middle = Point2D::new(253.0, first.list.origin.y + first.list.size.y * 0.5);
        assert_eq!(
            press(&mut state, &first, middle),
            SlidesPress::Claimed(Some(SlidesPanelTarget::Scrollbar))
        );
        let offset = state.editor_ui.slides_panel.scroll.offset;
        assert!((offset - first.max_scroll() * 0.5).abs() < 0.01);
        assert_eq!(release(&mut state, &first), SlidesRelease::Cancelled);
        let scrolled = layout(81, offset);
        let thumb = scrolled.scrollbar_thumb(true).unwrap();
        let grab = Point2D::new(middle.x, thumb.origin.y + 2.0);
        press(&mut state, &scrolled, grab);
        assert_eq!(state.editor_ui.slides_panel.scroll.offset, offset);
        assert!(state.editor_ui.slides_panel.drag.is_none());
        cursor_move(&mut state, &scrolled, Point2D::new(700.0, grab.y + 30.0));
        let moved = layout(81, state.editor_ui.slides_panel.scroll.offset);
        assert!(
            (moved.scrollbar_thumb(true).unwrap().origin.y - thumb.origin.y - 30.0).abs() < 0.01
        );
        cursor_move(&mut state, &moved, Point2D::new(700.0, 1100.0));
        assert_eq!(
            state.editor_ui.slides_panel.scroll.offset,
            moved.max_scroll()
        );
        cursor_move(&mut state, &moved, Point2D::new(700.0, 0.0));
        assert_eq!(state.editor_ui.slides_panel.scroll.offset, 0.0);
        assert_eq!(release(&mut state, &moved), SlidesRelease::Cancelled);
        cursor_move(&mut state, &moved, middle);
        assert_eq!(state.editor_ui.slides_panel.scroll.offset, 0.0);
    }
}
