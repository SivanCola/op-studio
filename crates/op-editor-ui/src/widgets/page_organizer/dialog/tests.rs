use super::*;
use crate::widgets::test_capture_backend::CaptureBackend;

#[test]
fn page_group_transfer_search_uses_document_threshold_and_pins_the_source_action() {
    let mut state = EditorState::new();
    state.add_page();
    assert!(state.organize_pages(Change::Create("当前组".into(), vec![0])));
    for number in 1..=9 {
        assert!(state.organize_pages(Change::Create(format!("Group {number}"), vec![])));
    }
    open(&mut state, Panel::Transfer(0), [0., 0.]);
    let small = state.page_nav.dialog.take().unwrap();
    assert!(small.active_field().is_none());
    let compact = View::new(&state, &small, 900., 680.);
    assert_eq!(compact.total, 10);
    assert!(compact.pinned.is_none());
    open(&mut state, Panel::Transfer(1), [0., 0.]);
    let mut ungrouped = state.page_nav.dialog.take().unwrap();
    ungrouped.top = 1;
    let scrolled = View::new(&state, &ungrouped, 900., 680.);
    assert_eq!(scrolled.total, 11);
    assert_eq!(scrolled.top, 1);
    assert!(scrolled.items.last().unwrap().label.starts_with("Group 9"));
    assert!(state.organize_pages(Change::Create("库存管理".into(), vec![])));
    let target = state.page_groups.last().unwrap().id.clone();
    for page in [0, 1] {
        open(&mut state, Panel::Transfer(page), [0., 0.]);
        let mut dialog = state.page_nav.dialog.take().unwrap();
        assert!(dialog.active_field().is_some());
        let original = View::new(&state, &dialog, 900., 380.);
        assert_eq!(original.total, 10 + page);
        let (button, item) = original.pinned.as_ref().unwrap();
        assert_eq!(matches!(item.action, Action::New(_)), page == 1);
        assert!(matches!(
            original.hit(&state, &dialog, button.origin + Point2D::new(4., 4.)),
            Hit::Pinned
        ));
        dialog.top = 9;
        dialog.field().set_text("  库存  ");
        let filtered = View::new(&state, &dialog, 900., 380.);
        assert_eq!(filtered.total, 1);
        assert_eq!(filtered.top, 0);
        assert_eq!(filtered.rect, original.rect);
        assert!(matches!(
            transfer::selection(&filtered, &dialog),
            Some(Action::Set(Change::Move(Entry::Page(source), Slot::Inside(id, 0))))
                if id == target && source == page
        ));
        dialog.field().set_text("gRoUp");
        let mixed = View::new(&state, &dialog, 900., 380.);
        assert_eq!(mixed.total, 9);
        assert!(mixed.top > 0);
        assert_eq!(&mixed.pinned.as_ref().unwrap().0, button);
        dialog
            .field()
            .set_text(if page == 0 { "当前组" } else { "missing" });
        let empty = View::new(&state, &dialog, 900., 380.);
        assert_eq!(empty.total, 0);
        assert_eq!(&empty.pinned.as_ref().unwrap().0, button);
        assert!(transfer::selection(&empty, &dialog).is_none());
    }
}

#[test]
fn page_group_picker_virtualizes_and_preserves_hidden_choices() {
    let mut state = EditorState::new();
    for index in 1..100 {
        state.add_page_with_name(Some(format!("Example {index}")));
    }
    open(&mut state, Panel::Create, [0., 0.]);
    let mut dialog = state.page_nav.dialog.take().unwrap();
    dialog.checked.insert(1);
    dialog.top = 70;
    let view = View::new(&state, &dialog, 1200., 800.);
    assert_eq!(view.total, 100);
    assert_eq!(view.items.len(), 7);
    assert!(matches!(view.items[0].action, Action::Check(70)));
    dialog.filtering = true;
    dialog.field().set_text("Example 99");
    let filtered = View::new(&state, &dialog, 1200., 800.);
    assert_eq!(filtered.total, 1);
    assert!(matches!(filtered.items[0].action, Action::Check(99)));
    assert!(dialog.checked.contains(&1));
}

#[test]
fn page_group_confirmation_height_is_independent_of_member_count() {
    let mut expected = None;
    for count in [0, 1, 42, 100] {
        let mut state = EditorState::new();
        for _ in 0..count {
            state.add_page();
        }
        assert!(state.organize_pages(Change::Create("Group".into(), (0..count).collect())));
        let id = state.page_groups[0].id.clone();
        for folded in [false, true] {
            if folded {
                state.page_nav.collapsed.insert(id.clone());
            }
            open(&mut state, Panel::Delete(id.clone()), [0., 0.]);
            let dialog = state.page_nav.dialog.as_ref().unwrap();
            let view = View::new(&state, dialog, 1200., 800.);
            assert!(!dialog.confirm && view.valid && view.items.is_empty());
            assert_eq!(*expected.get_or_insert(view.rect), view.rect);
        }
    }
}

#[test]
fn page_group_choice_uses_vector_check_only_on_selected_rows() {
    use crate::widgets::icons::Icon;
    for theme in [Theme::dark(), Theme::light()] {
        for panel in [Panel::Create, Panel::Append("group".into())] {
            let mut state = EditorState::new();
            open(&mut state, panel, [0., 0.]);
            for checked in [false, true] {
                if checked {
                    state.page_nav.dialog.as_mut().unwrap().checked.insert(0);
                }
                let mut backend = CaptureBackend::default();
                paint(&state, &theme, &mut backend, 1200., 800., 0);
                let count = backend
                    .svg_strokes
                    .iter()
                    .filter(|(path, _, _, color, _)| {
                        Icon::Check.paths().contains(&path.as_str())
                            && *color == theme.primary_foreground
                    })
                    .count();
                assert_eq!(
                    count,
                    if checked {
                        Icon::Check.paths().len()
                    } else {
                        0
                    }
                );
                assert!(!backend.texts.iter().any(|(text, _)| text == "✓"));
            }
        }
    }
}

#[test]
fn page_group_dialog_uses_action_hit_boxes_for_hover_and_cursor() {
    use jian_core::CursorHint;
    let mut state = EditorState::new();
    for panel in [
        Panel::Create,
        Panel::Rename("group".into()),
        Panel::Append("group".into()),
        Panel::Delete("group".into()),
        Panel::Transfer(0),
    ] {
        open(&mut state, panel, [0., 0.]);
        let dialog = state.page_nav.dialog.as_ref().unwrap();
        let view = View::new(&state, dialog, 1200., 800.);
        let buttons = Buttons::new(&state, dialog, view.rect);
        let mut targets = vec![close_rect(view.rect), buttons.cancel];
        if let Some((area, _)) = buttons.submit {
            let gap = Point2D::new(area.origin.x - 4., area.origin.y + 10.);
            assert_eq!(
                cursor_hint(&state, gap, 1200., 800.),
                Some(CursorHint::Default)
            );
            if view.valid {
                targets.push(area);
            } else {
                assert_eq!(
                    cursor_hint(&state, area.origin + Point2D::new(8., 8.), 1200., 800.),
                    Some(CursorHint::Default)
                );
            }
        }
        for target in targets {
            let point = target.origin + Point2D::new(8., 8.);
            assert_eq!(
                cursor_hint(&state, point, 1200., 800.),
                Some(CursorHint::Pointer)
            );
            let mut idle = CaptureBackend::default();
            let mut active = CaptureBackend::default();
            let theme = Theme::dark();
            paint(&state, &theme, &mut idle, 1200., 800., 0);
            hover(&mut state, point, None, 1200., 800., 0);
            paint(&state, &theme, &mut active, 1200., 800., 0);
            let fills = |backend: &CaptureBackend| {
                backend
                    .round_fills
                    .iter()
                    .filter(|(area, _, _)| *area == target)
                    .count()
            };
            assert!(fills(&active) > fills(&idle));
        }
    }
}

#[test]
fn page_group_input_paints_selection_and_empty_caret_in_both_themes() {
    for theme in [Theme::dark(), Theme::light()] {
        let mut state = EditorState::new();
        open(&mut state, Panel::Create, [0., 0.]);
        let mut backend = CaptureBackend::default();
        let dialog = state.page_nav.dialog.as_ref().unwrap();
        let geometry = paint(&state, &theme, &mut backend, 1200., 800., 0).unwrap();
        let caret = ime_anchor(dialog, Some(&geometry), 1200., 800.).unwrap();
        assert!(backend.rect_fills.contains(&(caret, theme.foreground)));
        assert!(backend.round_fills.iter().any(|(area, _, color)| {
            *color == theme.primary.with_alpha(0.35) && area.size.x < 200. && area.size.x > 1.
        }));
        let dialog = state.page_nav.dialog.as_mut().unwrap();
        dialog.input.set_text("");
        let start = ime_anchor(dialog, Some(&geometry), 1200., 800.).unwrap();
        assert!(start.origin.x < caret.origin.x);
        backend = CaptureBackend::default();
        paint(&state, &theme, &mut backend, 1200., 800., 0);
        assert!(backend.rect_fills.contains(&(start, theme.foreground)));
        backend = CaptureBackend::default();
        paint(&state, &theme, &mut backend, 1200., 800., 501);
        assert!(!backend.rect_fills.contains(&(start, theme.foreground)));
    }
}

#[test]
fn page_group_rename_and_filters_use_the_painted_line_for_selection_and_ime() {
    let mut state = EditorState::new();
    for number in 0..11 {
        assert!(state.organize_pages(Change::Create(format!("Group {number}"), vec![])));
    }
    let id = state.page_groups[0].id.clone();
    for panel in [
        Panel::Create,
        Panel::Rename(id.clone()),
        Panel::Append(id),
        Panel::Transfer(0),
    ] {
        open(&mut state, panel, [0., 800.]);
        let dialog = state.page_nav.dialog.as_mut().unwrap();
        let long = "Wi规则".repeat(18);
        dialog.field().set_text(&long);
        dialog.field().set_caret(long.len(), 0);
        let mut backend = crate::widgets::test_family_gap_backend::FamilyGapBackend::default();
        let geometry = paint(&state, &Theme::dark(), &mut backend, 1200., 800., 0).unwrap();
        let dialog = state.page_nav.dialog.as_ref().unwrap();
        let input = dialog.active_field().unwrap();
        let caret = ime_anchor(dialog, Some(&geometry), 1200., 800.).unwrap();
        let area = geometry.rect();
        let run = backend.runs.iter().find(|run| run.text == long).unwrap();
        let clip = run.clip.unwrap();
        assert!(clip.origin.x > area.origin.x);
        assert!(clip.origin.x + clip.size.x < area.origin.x + area.size.x);
        assert!(area.contains(caret.origin));
        assert_eq!(caret, geometry.caret_rect(input).unwrap());
        let end = area.origin.x + area.size.x;
        assert_eq!(
            fields::byte_at(input, area, Point2D::new(end + 1., 0.), Some(&geometry)),
            Some(long.len())
        );
        assert_eq!(
            fields::byte_at(
                input,
                area,
                Point2D::new(area.origin.x - 1., 0.),
                Some(&geometry)
            ),
            Some(0)
        );
        let at = fields::byte_at(
            input,
            area,
            caret.origin - Point2D::new(10., 0.),
            Some(&geometry),
        )
        .unwrap();
        assert!(at > 0 && at < long.len() && long.is_char_boundary(at));
    }
}

#[test]
fn page_group_footer_centers_button_labels_and_keeps_separate_targets() {
    let mut state = EditorState::new();
    open(&mut state, Panel::Create, [0., 0.]);
    let dialog = state.page_nav.dialog.as_ref().unwrap();
    for width in [240., 1200.] {
        let mut backend = CaptureBackend::default();
        paint(&state, &Theme::dark(), &mut backend, width, 800., 0);
        let rect = View::new(&state, dialog, width, 800.).rect;
        let buttons = Buttons::new(&state, dialog, rect);
        let (submit, _) = buttons.submit.unwrap();
        assert_eq!(
            submit.origin.x + submit.size.x,
            rect.origin.x + rect.size.x - 16.
        );
        assert_eq!(
            buttons.cancel.origin.x + buttons.cancel.size.x + 8.,
            submit.origin.x
        );
        assert!(buttons.cancel.origin.x >= rect.origin.x + 16.);
        for area in [buttons.cancel, submit] {
            let (label, origin) = backend
                .texts
                .iter()
                .find(|(_, origin)| area.contains(*origin))
                .cloned()
                .unwrap();
            let text_width = backend.measure_text_family(&label, FONT, "system-ui");
            assert!(
                (origin.x + text_width * 0.5 - (area.origin.x + area.size.x * 0.5)).abs() < 0.01
            );
        }
    }
}
