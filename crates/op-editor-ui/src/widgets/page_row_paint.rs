use super::*;
impl LayerPanel {
    pub(super) fn paint_page_rows(&self, cx: &mut PaintCx<'_>, rect: Rect, r: &LayerRegions) {
        let mut y = r.pages_header_y;

        // Pages section header.
        paint_section_header_with_metrics(
            cx,
            &self.theme,
            rect.origin.x,
            y,
            rect.size.x,
            self.pages_label,
            self.metrics,
        );
        // "+" add-page affordance, top-right of header row.
        let plus = glyph_rect_in(
            add_page_target(rect, y, self.metrics),
            self.metrics.glyph_size,
        );
        draw_icon(
            cx.backend,
            Icon::Plus,
            plus.origin,
            self.metrics.glyph_size,
            self.theme.muted_foreground,
            1.4,
        );
        {
            let step = if self.metrics.touch {
                add_page_target(rect, y, self.metrics).size.x.max(36.)
            } else {
                28.
            };
            for (shift, icon) in [(step, Icon::FolderOpen), (step * 2., Icon::MoreHorizontal)] {
                draw_icon(
                    cx.backend,
                    icon,
                    Point2D::new(plus.origin.x - shift, plus.origin.y),
                    self.metrics.glyph_size,
                    self.theme.muted_foreground,
                    1.4,
                );
            }
        }
        // Page rows — clipped + scrolled inside the bounded viewport.
        cx.backend.save();
        cx.backend.clip_rect(Rect {
            origin: Point2D::new(rect.origin.x, r.pages_rows_top),
            size: Point2D::new(rect.size.x, r.pages_view_h),
        });
        for index in visible_row_range(
            self.pages.len(),
            r.pages.offset,
            r.pages_view_h,
            self.metrics.page_row_height,
        ) {
            let page = &self.pages[index];
            y = r.pages_rows_top - r.pages.offset + index as f32 * self.metrics.page_row_height;
            let row = Rect {
                origin: Point2D::new(rect.origin.x + 6.0, y + 2.0),
                size: Point2D::new(rect.size.x - 12.0, self.metrics.page_row_height - 4.0),
            };
            let page_hovered = page.header.is_none() && self.is_page_hovered(page.page_index);
            if page.active {
                paint_row_surface(cx, &self.theme, row, 6.0, self.theme.row_selected, None);
            } else if page_hovered {
                paint_row_surface(cx, &self.theme, row, 6.0, self.theme.button_hover, None);
            }
            if self.metrics.touch && !matches!(&page.member, Some((_, _, 0))) {
                for dx in [9., 14.] {
                    for dy in [-5., 0., 5.] {
                        cx.backend.fill_round_rect(
                            Rect::xywh(
                                row.origin.x + dx,
                                y + self.metrics.page_row_height * 0.5 + dy,
                                2.5,
                                2.5,
                            ),
                            1.,
                            self.theme.muted_foreground,
                        );
                    }
                }
            }
            if let Some((id, closed, count)) = &page.header {
                let active = self.metrics.touch
                    || self.focused_group.as_ref() == Some(id)
                    || self.hovered_group.as_ref() == Some(id);
                if self
                    .emphasis
                    .as_ref()
                    .is_some_and(|(target, until)| target == id && *until > self.now_ms)
                {
                    paint_row_surface(
                        cx,
                        &self.theme,
                        row,
                        6.,
                        self.theme.primary.with_alpha(0.30),
                        None,
                    );
                } else if active && !self.metrics.touch {
                    paint_row_surface(cx, &self.theme, row, 6., self.theme.button_hover, None);
                }
                if self.focused_group.as_ref() == Some(id) {
                    paint_row_surface(cx, &self.theme, row, 6., self.theme.row_selected, None);
                }
                let center = y + self.metrics.page_row_height * 0.5;
                let right = row.origin.x + row.size.x;
                let color = if page.active {
                    self.theme.primary
                } else {
                    self.theme.foreground
                };
                for (icon, left) in [
                    (
                        if *closed {
                            Icon::ChevronRight
                        } else {
                            Icon::ChevronDown
                        },
                        row.origin.x + if self.metrics.touch { 25. } else { 5. },
                    ),
                    (Icon::Plus, right - 48.),
                    (Icon::MoreHorizontal, right - 21.),
                ] {
                    if !active && matches!(icon, Icon::Plus) {
                        continue;
                    }
                    draw_icon(
                        cx.backend,
                        icon,
                        Point2D::new(left, center - 7.),
                        14.,
                        self.theme.muted_foreground,
                        1.5,
                    );
                }
                let label = truncate_to_fit(
                    &page.label,
                    self.metrics.row_font,
                    (row.size.x - if self.metrics.touch { 131. } else { 111. }).max(12.),
                );
                for (value, left, tint) in [
                    (
                        &label,
                        row.origin.x + if self.metrics.touch { 44. } else { 24. },
                        color,
                    ),
                    (&count.to_string(), right - 78., self.theme.muted_foreground),
                ] {
                    let layout = TextLayout::single_run(
                        value,
                        "system-ui",
                        self.metrics.row_font,
                        tint.to_jian(),
                        Point2D::ZERO,
                    );
                    cx.backend
                        .draw_text(&layout, Point2D::new(left, center + 5.));
                }
                continue;
            }
            let label_x = row.origin.x
                + if self.metrics.touch {
                    if page.member.is_some() {
                        46.
                    } else {
                        28.
                    }
                } else if page.member.is_some() {
                    32.
                } else {
                    12.
                };
            let delete_target = delete_page_target(rect, y, self.metrics);
            let label_max_x = if self.metrics.touch {
                delete_target.origin.x - 4.0
            } else {
                rect.origin.x + rect.size.x - self.metrics.row_pad_x - 18.0
            };
            let available_w = (label_max_x - label_x).max(0.0);
            if page.renaming {
                paint_rename_input_with_metrics(
                    cx,
                    &self.theme,
                    self.rename_input.as_ref().expect("renaming row has input"),
                    label_x,
                    y + 2.0,
                    available_w.max(40.0),
                    self.now_ms,
                    self.metrics,
                );
            } else {
                let display = truncate_to_fit(&page.label, self.metrics.row_font, available_w);
                let label = TextLayout::single_run(
                    &display,
                    "system-ui",
                    self.metrics.row_font,
                    (if page.active {
                        self.theme.foreground
                    } else {
                        self.theme.muted_foreground
                    })
                    .to_jian(),
                    Point2D::new(0.0, 0.0),
                );
                let baseline = if self.metrics.touch {
                    jian_widgets::centered_text_baseline_y(row, self.metrics.row_font)
                } else {
                    row.origin.y + 19.0
                };
                cx.backend
                    .draw_text(&label, Point2D::new(label_x, baseline));
            }
            // Hover-reveal × delete button on the trailing edge —
            // matches TS page-row hover affordance. Hit-test geometry
            // mirrors the paint exactly.
            if (page_hovered || self.metrics.touch) && page.page_index != usize::MAX {
                let close = glyph_rect_in(delete_target, self.metrics.glyph_size);
                draw_icon(
                    cx.backend,
                    Icon::Close,
                    close.origin,
                    self.metrics.glyph_size,
                    self.theme.muted_foreground,
                    1.4,
                );
            }
        }
        cx.backend.restore();
    }
}
