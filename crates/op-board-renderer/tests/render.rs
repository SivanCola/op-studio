//! Paints a real document through the shared headless renderer.

use op_board_renderer::{render_document, RenderError};
use std::path::PathBuf;

fn output(name: &str) -> PathBuf {
    let directory =
        std::env::temp_dir().join(format!("op-board-renderer-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("temporary directory");
    directory
}

const DECK: &str = r##"{"version":"1.0.0","children":[
    {"type":"frame","id":"one","name":"Opening","x":0,"y":0,"width":1920,"height":1080,
     "fill":[{"type":"solid","color":"#ff0000"}],
     "children":[{"type":"text","id":"t","x":80,"y":80,"content":"Hello",
                  "fontSize":120,"fontFamily":"No Such Family"}]},
    {"type":"frame","id":"two","name":"Phone","x":2000,"y":0,"width":390,"height":844,
     "fill":[{"type":"solid","color":"#00ff00"}]}
]}"##;

#[test]
fn a_deck_becomes_one_image_per_board() {
    let directory = output("deck");
    let report = render_document(DECK, Some("two"), &directory).expect("the deck renders");

    assert_eq!(report.cover, "two");
    assert_eq!(report.audit.node_count, 3);
    let boards = &report.boards;
    assert_eq!(boards.len(), 2);
    assert_eq!(
        (boards[0].id.as_str(), boards[0].name.as_str()),
        ("one", "Opening")
    );
    assert_eq!(boards[0].background, "#ff0000");
    assert_eq!(
        (boards[0].image.width, boards[0].image.height),
        (1920, 1080)
    );
    assert_eq!((boards[1].image.width, boards[1].image.height), (780, 1688));
    assert_eq!((report.og_image.width, report.og_image.height), (1200, 630));
    for image in boards
        .iter()
        .flat_map(|board| [&board.image, &board.thumb])
        .chain([&report.og_image])
    {
        let bytes = std::fs::read(directory.join(&image.file)).expect("the image was written");
        assert_eq!(
            op_util::encoded_image_dimensions(&bytes),
            Some((image.width, image.height)),
            "{}",
            image.file
        );
    }
    assert_eq!(report.fonts.substitutions.len(), 1);
    let substitution = &report.fonts.substitutions[0];
    assert_eq!(substitution.requested_family, "No Such Family");
    assert_eq!(substitution.affected_node_count, 1);
    std::fs::remove_dir_all(directory).expect("clean up");
}

#[test]
fn unusable_documents_name_their_problem() {
    let directory = output("invalid");
    for (source, code) in [
        ("not json", "INVALID_OP_SCHEMA"),
        (r#"{"version":"1.0.0","children":[]}"#, "INVALID_OP_SCHEMA"),
    ] {
        let error = render_document(source, None, &directory).expect_err("must be refused");
        assert_eq!(error.code(), code);
    }
    let boards: Vec<String> = (0..41)
        .map(|index| {
            format!(r#"{{"type":"frame","id":"f{index}","x":0,"y":0,"width":10,"height":10}}"#)
        })
        .collect();
    let many = format!(r#"{{"version":"1.0.0","children":[{}]}}"#, boards.join(","));
    assert!(matches!(
        render_document(&many, None, &directory),
        Err(RenderError::TooManyBoards)
    ));
    std::fs::remove_dir_all(directory).expect("clean up");
}

#[test]
fn a_page_taller_than_a_texture_is_painted_whole() {
    let directory = output("tall");
    let source = r##"{"version":"1.0.0","children":[
        {"type":"frame","id":"page","x":0,"y":0,"width":1000,"height":6000,
         "fill":[{"type":"solid","color":"#ffffff"}],"children":[
            {"type":"rectangle","id":"end","x":0,"y":5900,"width":1000,"height":100,
             "fill":[{"type":"solid","color":"#000000"}]}]}]}"##;
    let report = render_document(source, None, &directory).expect("the page renders");
    let image = &report.boards[0].image;
    assert_eq!((image.width, image.height), (1920, 11_520));
    std::fs::remove_dir_all(directory).expect("clean up");
}
