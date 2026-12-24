use super::*;
use crate::EditorCommand;

fn sample() -> Plot {
    let d=Drawing::parse("RECT 0,0 80,50; CIRCLE 6,6 1.6; LINE 20,20 40,40; ARC 10,6 26.97056275,-1.02943725 34,-18; PLINE 2,12 2,18 9,15 CLOSE").unwrap();
    let s = EditorState::from_document(d.document(6.).unwrap());
    Board::initial(&s).plot(&s).unwrap()
}

#[test]
fn dxf_recovers_projection_layers_and_clockwise_arc_across_zero() {
    let mut plot = sample();
    assert!(plot.warnings.is_empty());
    assert_eq!(plot.graphics.len(), 5);
    plot.graphics[0].layer = "出图".into();
    plot.graphics[0].style.line_type = LineType::Center;
    plot.graphics[0].style.width = 0.35;
    let text = plot.dxf().unwrap();
    let next = Plot::read_dxf(&text).unwrap();
    assert!(next.warnings.is_empty());
    let doc = next.document(7.).unwrap();
    let loaded = jian_ops_schema::load_str(&serde_json::to_string(&doc).unwrap())
        .unwrap()
        .value;
    let s = EditorState::from_document(loaded);
    let board = Board::initial(&s);
    let p = board.plot(&s).unwrap();
    let frame = p.graphics.iter().find(|g| g.layer == "出图").unwrap();
    assert_eq!(frame.style.line_type, LineType::Center);
    assert!((frame.style.width - 0.35).abs() < 1e-6);
    assert_eq!(p.graphics.len(), 5);
    let arc = p
        .graphics
        .iter()
        .find_map(|g| match g.shape {
            Shape::Curve(Entity::Arc(a)) => Some(a),
            _ => None,
        })
        .unwrap();
    assert!((arc.radius - 24.).abs() < 1e-6);
    assert!(arc.at(0.).distance(Point::new(34., -18.)) < 1e-6);
    assert!(arc.at(1.).distance(Point::new(10., 6.)) < 1e-6);
}

fn fixture(text: &str) -> String {
    format!("0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n1\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n{text}\n0\nENDSEC\n0\nEOF\n")
}

#[test]
fn foreign_units_polyline_bulge_and_unsupported_entities_are_reported() {
    let dxf=fixture("0\nCIRCLE\n10\n1\n20\n2\n40\n0.125\n0\nLWPOLYLINE\n90\n2\n10\n-1\n20\n0\n42\n1\n10\n1\n20\n0\n0\nSPLINE\n10\n1\n20\n2\n0\nLINE\n10\n1\n20\n1\n30\n4\n11\n2\n21\n2");
    let p = Plot::read_dxf(&dxf).unwrap();
    let Shape::Curve(Entity::Circle { radius, .. }) = p.graphics[0].shape else {
        panic!()
    };
    let Shape::Curve(Entity::Arc(a)) = p.graphics[1].shape else {
        panic!()
    };
    assert!((radius - 3.175).abs() < 1e-9);
    assert!((a.radius - 25.4).abs() < 1e-9);
    assert!((a.at(0.5).y + 25.4).abs() < 1e-9);
    assert_eq!(p.warnings.len(), 2);
    assert!(p.warnings.iter().any(|w| w.contains("SPLINE")));
}

#[test]
fn bad_input_and_import_undo_are_atomic() {
    let mut s = EditorState::from_document(sample().document(1.).unwrap());
    let before = (*s.doc).clone();
    let rev = s.document_revision();
    for bad in [
        "\0".into(),
        "0\nSECTION".into(),
        fixture("0\nLINE\n10\n0"),
        fixture("0\nCIRCLE\n10\n0\n20\n0\n40\nNaN"),
    ] {
        assert!(s.import_dxf(None, &bad, 0).is_err());
        assert_eq!(rev, s.document_revision());
    }
    assert!(s.import_dxf(None, &sample().dxf().unwrap(), 0).is_ok());
    let roots = s.active_children();
    assert_eq!(roots.len(), 2);
    assert!(roots[1].base().x > roots[0].base().x);
    assert_eq!(s.cad_plot().unwrap().graphics.len(), 5);
    assert!(s.apply(EditorCommand::Undo));
    assert_eq!(*s.doc, before);
}

#[test]
fn plot_refuses_silent_rescale_or_nonfinite_settings_and_emits_vector_paths() {
    let mut plot = sample();
    for scale in [0., -1., f64::NAN, 10.] {
        assert!(plot
            .pdf(
                Page {
                    scale,
                    ..Page::default()
                },
                None
            )
            .is_err());
    }
    let bytes = plot.pdf(Page::default(), None).unwrap();
    assert!(bytes.starts_with(b"%PDF-"));
    assert!(!String::from_utf8_lossy(&bytes).contains("/Image"));
    plot.labels.push(Label {
        hidden: false,
        locked: false,
        mtext: false,
        at: Point::ZERO,
        height: 6.,
        text: "平面图".into(),
        layer: "0".into(),
        color: "#000000".into(),
        rotation: 0.,
    });
    assert!(plot.pdf(Page::default(), None).is_err());
    assert!(plot
        .pdf(
            Page::default(),
            Some(include_bytes!(
                "../../../../../packaging/shared/fonts/NotoSansSC-VF.ttf"
            ))
        )
        .is_ok());
}

#[test]
fn pdf_places_filled_background_behind_front_openings() {
    let mut plot = sample();
    plot.graphics.truncate(2);
    plot.graphics[0].style.color = "#FF0000".into();
    plot.graphics[1].style.color = "#0000FF".into();
    plot.graphics[1].fill = Some("#0000FF".into());
    let bytes = plot.pdf(Page::default(), None).unwrap();
    let pdf = String::from_utf8_lossy(&bytes);
    assert!(pdf.find("0 0 1 RG").unwrap() < pdf.find("1 0 0 RG").unwrap());
}
