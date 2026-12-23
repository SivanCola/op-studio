use super::*;
use crate::layout_scene::{NodeKind, SceneNode, ScenePage};
use crate::widgets::test_capture_backend::CaptureBackend;
use op_editor_core::comment_ui;
use op_editor_core::comments::{CommentAnchor, CommentAuthor, CommentAuthorKind, CommentCommand};
use op_editor_core::EditorCommand;

const NOW: u64 = 1_800_000_000_000;

fn scene() -> LayoutScene {
    let mut card = SceneNode::leaf("card", NodeKind::Rect);
    card.bounds = Rect::xywh(100.0, 100.0, 200.0, 120.0);
    LayoutScene {
        pages: vec![ScenePage {
            id: "page-1".into(),
            name: "Page 1".into(),
            children: vec![card],
        }],
        active_page_index: 0,
    }
}

fn state_with_thread() -> EditorState {
    let doc = jian_ops_schema::load_str(
        r#"{"version":"1.0","children":[{"type":"rectangle","id":"card","name":"Card","x":100,"y":100,"width":200,"height":120}]}"#,
    )
    .unwrap()
    .value;
    let mut s = EditorState::from_document(doc);
    assert!(s.apply(EditorCommand::Comment(CommentCommand::Add {
        id: "c1".into(),
        anchor: CommentAnchor {
            node_id: Some("card".into()),
            ..CommentAnchor::default()
        },
        author: CommentAuthor {
            kind: CommentAuthorKind::Agent,
            name: "Claude".into(),
        },
        text: "Padding updated".into(),
        at_ms: NOW - 5 * 60_000,
    })));
    s
}

fn paint(s: &mut EditorState) -> CaptureBackend {
    let mut backend = CaptureBackend::default();
    paint_comment_popover(
        &mut PaintCx {
            backend: &mut backend,
        },
        s,
        &scene(),
        Point2D::new(1440.0, 900.0),
        NOW,
    );
    backend
}

#[test]
fn thread_shows_agent_author_and_status_buttons() {
    let mut s = state_with_thread();
    s.editor_ui.locale = op_i18n::Locale::EnUs;
    comment_ui::open_comment_thread(&mut s, "c1");
    let backend = paint(&mut s);
    let texts: Vec<&str> = backend.texts.iter().map(|(t, _)| t.as_str()).collect();
    assert!(texts.contains(&"Claude"), "{texts:?}");
    assert!(texts.contains(&"Padding updated"), "{texts:?}");
    assert!(texts.contains(&"Mark addressed"), "{texts:?}");
    assert!(texts.contains(&"Reply…"), "{texts:?}");
    assert!(texts.contains(&"5m ago"), "{texts:?}");
    assert!(s.editor_ui.comments.popover_rect.is_some());
}

#[test]
fn a_thread_that_vanished_closes_the_popover() {
    let mut s = state_with_thread();
    comment_ui::open_comment_thread(&mut s, "c1");
    assert!(s.apply(EditorCommand::Comment(CommentCommand::Delete {
        comment_id: "c1".into()
    })));
    paint(&mut s);
    assert!(s.editor_ui.comments.open.is_none());
    assert!(s.editor_ui.comments.popover_rect.is_none());
}

#[test]
fn archived_threads_offer_only_reopen() {
    assert_eq!(
        status_actions(CommentStatus::Archived),
        &[(CommentStatus::Pending, "comments.reopen")]
    );
}

fn reply(s: &mut EditorState, text: &str, at_ms: u64) {
    let command = CommentCommand::Reply {
        comment_id: "c1".into(),
        author: CommentAuthor {
            kind: CommentAuthorKind::User,
            name: "Ada".into(),
        },
        text: text.into(),
        at_ms,
    };
    assert!(s.apply(EditorCommand::Comment(command)));
}

#[test]
fn a_time_from_before_comments_had_real_clocks_is_left_out() {
    let mut s = state_with_thread();
    s.editor_ui.locale = op_i18n::Locale::EnUs;
    reply(&mut s, "Old", 42);
    comment_ui::open_comment_thread(&mut s, "c1");
    let texts = paint(&mut s).texts;
    let times = texts.iter().filter(|(text, _)| text.ends_with("ago"));
    assert_eq!(times.count(), 1);
}

#[test]
fn a_long_thread_scrolls_from_its_newest_message_back() {
    let mut s = state_with_thread();
    for index in 0..30 {
        reply(&mut s, &format!("Reply {index}"), NOW);
    }
    comment_ui::open_comment_thread(&mut s, "c1");
    let shows = |backend: &CaptureBackend, wanted: &str| {
        backend.texts.iter().any(|(text, _)| text == wanted)
    };
    let newest = paint(&mut s);
    assert!(shows(&newest, "Reply 29") && !shows(&newest, "Padding updated"));

    let (view, max) = s.editor_ui.comments.log.expect("the log was painted");
    let (x, y) = (view[0] + 10.0, view[1] + 10.0);
    assert_eq!(
        comment_ui::scroll_comment_log(&mut s, x, y, max),
        Some(true)
    );
    let oldest = paint(&mut s);
    assert!(shows(&oldest, "Padding updated") && !shows(&oldest, "Reply 29"));
    let outside = comment_ui::scroll_comment_log(&mut s, 1.0, 1.0, 5.0);
    assert_eq!(outside, None, "the canvas keeps the wheel elsewhere");
}

#[test]
fn every_language_fits_its_buttons_in_the_card() {
    for locale in op_i18n::Locale::ALL {
        for status in [CommentStatus::Pending, CommentStatus::Addressed] {
            let mut s = state_with_thread();
            s.editor_ui.locale = locale;
            if status == CommentStatus::Addressed {
                let command = CommentCommand::SetStatus {
                    comment_id: "c1".into(),
                    status,
                    at_ms: NOW,
                };
                assert!(s.apply(EditorCommand::Comment(command)));
            }
            comment_ui::open_comment_thread(&mut s, "c1");
            paint(&mut s);
            let card = s.editor_ui.comments.popover_rect.unwrap();
            for (hit, rect) in &s.editor_ui.comments.popover_hits {
                let inside = rect[0] >= card[0] && rect[0] + rect[2] <= card[0] + card[2];
                assert!(inside, "{locale:?} {hit:?}");
            }
        }
    }
}
