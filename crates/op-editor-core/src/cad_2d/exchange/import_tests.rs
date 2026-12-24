//! End-to-end regressions for foreign DXF records. Build records independently
//! of the writer and go through the same native document as interactive edits.
use super::*;

fn drawing(blocks: &str, records: &str) -> String {
    format!("0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nBLOCKS\n{blocks}0\nENDSEC\n0\nSECTION\n2\nENTITIES\n{records}0\nENDSEC\n0\nEOF\n")
}

fn state(plot: &Plot) -> EditorState {
    let doc = plot.document(7.).unwrap();
    let text = serde_json::to_string(&doc).unwrap();
    EditorState::from_document(jian_ops_schema::load_str(&text).unwrap().value)
}

fn reload(plot: &Plot) -> Plot {
    let s = state(plot);
    let dxf = Board::initial(&s).plot(&s).unwrap().dxf().unwrap();
    Plot::read_dxf(&dxf).unwrap()
}

const BORE: &str =
    "0\nBLOCK\n2\nBore\n10\n5\n20\n2\n0\nCIRCLE\n10\n6\n20\n2\n40\n1.5\n62\n0\n0\nENDBLK\n";
const LINE: &str = "0\nLINE\n10\n0\n20\n0\n11\n5\n21\n0\n";
const INSERT: &str = "0\nINSERT\n2\nBORE\n10\n10\n20\n20\n";
const DIM: &str = "0\nDIMENSION\n70\n32\n10\n21\n20\n12\n13\n11\n23\n20\n14\n21\n24\n20\n";

#[test]
fn nested_arrays_rotate_pitch_and_inherit_the_insertion_layer() {
    let defs =
        format!("{BORE}0\nBLOCK\n2\nROW\n{INSERT}62\n0\n70\n2\n44\n10\n41\n-2\n42\n2\n0\nENDBLK\n");
    let p = Plot::read_dxf(&drawing(
        &defs,
        "0\nINSERT\n2\nRow\n10\n100\n20\n200\n8\nDRILL\n50\n90\n62\n1\n",
    ))
    .unwrap();
    for q in [&p, &reload(&p)] {
        assert_eq!(q.object_counts(), [2, 0, 0]);
        for (g, y) in q.graphics.iter().zip([208., 218.]) {
            let Shape::Curve(Entity::Circle { center, radius }) = g.shape else {
                panic!()
            };
            assert!(center.distance(Point::new(80., y)) < 1e-7);
            assert_eq!(radius, 3.);
            assert_eq!(g.layer, "DRILL");
            assert_eq!(g.style.color, "#FF0000");
        }
    }
}

#[test]
fn attribute_in_parent_coordinates_repeats_once_per_array_member() {
    let rec = format!(
        "{INSERT}66\n1\n71\n2\n45\n30\n0\nATTRIB\n10\n11\n20\n24\n40\n2\n1\nA-1\n0\nSEQEND\n"
    );
    let plot = Plot::read_dxf(&drawing(BORE, &rec)).unwrap();
    assert_eq!(plot.object_counts(), [2, 2, 0]);
    assert_eq!(plot.labels[1].at, Point::new(11., 54.));
    assert_eq!(reload(&plot).labels[0].text, "A-1");
}

#[test]
fn imported_dimensions_track_unique_centres_through_id_remap_save_and_undo() {
    let dxf = drawing(BORE, &format!("{INSERT}70\n2\n44\n10\n{DIM}1\nPitch <>\n"));
    let mut session = EditorState::from_document(crate::state::empty_document());
    session.import_dxf(None, &dxf, 1).unwrap();
    let initial = session.cad_plot().unwrap();
    assert_eq!(initial.object_counts(), [2, 0, 1]);
    assert!(initial.labels.iter().any(|l| l.text == "Pitch 10"));
    let mut s = state(&reload(&initial));
    let b = Board::initial(&s);
    let second = &b.objects(&s)[1].id;
    let (move_hole, _) = s
        .cad_command(None, &format!("MOVE {} 3,0", second.as_str()))
        .unwrap();
    assert!(s.apply(move_hole));
    assert_eq!(b.annotations(&s)[0].text, "Pitch 13");
    let after = reload(&b.plot(&s).unwrap());
    assert_eq!(after.object_counts(), [2, 0, 1]);
    assert_eq!(after.labels[0].text, "Pitch 13");
    assert!(s.undo());
    assert_eq!(b.annotations(&s)[0].text, "Pitch 10");
}

#[test]
fn ambiguous_centres_stay_fixed_and_unsupported_dimensions_use_their_picture() {
    let picture = format!("0\nBLOCK\n2\n*D2\n{LINE}0\nENDBLK\n");
    let extra = "0\nDIMENSION\n70\n35\n2\n*D2\n0\nDIMENSION\n70\n36\n";
    let plot = Plot::read_dxf(&drawing(
        &format!("{BORE}{picture}"),
        &format!("{INSERT}{INSERT}{DIM}{extra}"),
    ))
    .unwrap();
    assert_eq!(plot.object_counts(), [3, 0, 1]);
    assert_eq!(plot.skipped, 1);
    assert!(plot.warnings.iter().any(|w| w.contains("static graphics")));
    let mut s = state(&plot);
    let b = Board::initial(&s);
    let id = &b.objects(&s)[0].id;
    let (cmd, _) = s
        .cad_command(None, &format!("MOVE {} 4,0", id.as_str()))
        .unwrap();
    assert!(s.apply(cmd));
    assert_eq!(b.annotations(&s)[0].text, "10");
}

#[test]
fn mtext_segments_escape_unicode_and_explicit_lines_survive_multiple_saves() {
    let long = "板".repeat(151);
    let record=format!("0\nMTEXT\n10\n5\n20\n10\n40\n3\n3\n{{\\C2;{long}}}\\P\n1\n%%c5 \\\\ \\{{A\\}} \\U+00B1\\S1#2;\n");
    let p = Plot::read_dxf(&drawing("", &record)).unwrap();
    assert!(p.warnings.iter().any(|w| w.contains("inline styling")));
    let q = reload(&reload(&p));
    assert_eq!(q.labels[0].text, format!("{long}\nØ5 \\ {{A}} ±1/2"));
    assert_eq!(q.labels[0].at, p.labels[0].at);
    assert!(q.labels[0].mtext);
}

#[test]
fn a_mirrored_two_arc_loop_stays_one_editable_object_and_is_not_a_plate_cut() {
    let block="0\nBLOCK\n2\nBore\n0\nLWPOLYLINE\n90\n2\n70\n1\n10\n-3\n20\n0\n42\n1\n10\n3\n20\n0\n42\n1\n0\nENDBLK\n";
    let p = Plot::read_dxf(&drawing(block, &format!("{INSERT}41\n-1\n"))).unwrap();
    let q = reload(&p);
    let Shape::Chain {
        ref edges,
        closed: true,
    } = q.graphics[0].shape
    else {
        panic!()
    };
    assert_eq!(edges.len(), 2);
    for e in edges {
        let Entity::Arc(a) = e else { panic!() };
        assert!((a.sweep + std::f64::consts::PI).abs() < 1e-7);
    }
    let s = state(&q);
    let b = Board::initial(&s);
    let id = &b.objects(&s)[0].id;
    let err = s
        .cad_command(None, &format!("PLATE {} 2", id.as_str()))
        .err()
        .unwrap();
    assert!(err.contains("bulged"), "{err}");
}

#[test]
fn classic_polyline_keeps_bulges_and_skips_3d_sequences_as_a_unit() {
    let poly="0\nPOLYLINE\n70\n0\n0\nVERTEX\n10\n0\n20\n0\n42\n-0.5\n0\nVERTEX\n10\n10\n20\n0\n0\nVERTEX\n10\n10\n20\n5\n0\nSEQEND\n";
    let p = Plot::read_dxf(&drawing(
        "",
        &format!("{poly}{}", poly.replace("70\n0", "70\n8")),
    ))
    .unwrap();
    assert_eq!(p.skipped, 1);
    let q = reload(&p);
    assert_eq!(q.object_counts(), [1, 0, 0]);
    let Shape::Chain {
        ref edges,
        closed: false,
    } = q.graphics[0].shape
    else {
        panic!()
    };
    assert_eq!(edges.len(), 2);
    assert!(matches!(edges[0],Entity::Arc(a) if a.sweep < 0.));
}

#[test]
fn skipped_records_are_counted_without_confusing_notices_with_losses() {
    let rec = format!(
        "{LINE}{INSERT}41\n2\n0\nPOINT\n0\nPOINT\n0\nSPLINE\n67\n1\n0\nINSERT\n2\nMISSING\n"
    );
    let mut s = EditorState::from_document(crate::state::empty_document());
    let warnings = s.import_dxf(None, &drawing(BORE, &rec), 1).unwrap();
    let output = &s.cad.as_ref().unwrap().output;
    assert!(output.open);
    let r = output.report.as_ref().unwrap();
    assert_eq!(r.skipped, 5);
    assert_eq!(r.objects, Some([1, 0, 0]));
    assert_eq!(r.details.len(), warnings.len());
    assert_eq!(r.details.iter().filter(|d| d.loss).count(), 4);
    assert!(warnings.iter().any(|w| w == "2 × Skipped POINT"));
    assert!(Plot::read_dxf(&drawing("", "0\nHATCH\n"))
        .unwrap_err()
        .contains("Skipped HATCH"));
}

#[test]
fn recursion_broken_sequences_and_oversize_arrays_cannot_commit_a_partial_board() {
    let cycle = format!("0\nBLOCK\n2\nBore\n{INSERT}0\nENDBLK\n");
    let mut s = EditorState::from_document(crate::state::empty_document());
    let before = s.document_revision();
    for bad in [
        drawing(&cycle, &format!("{LINE}{INSERT}")),
        drawing(BORE, &format!("{LINE}{INSERT}70\n2147483647\n71\n2\n")),
        drawing(BORE, &format!("{LINE}{INSERT}41\n0\n")),
        drawing("", &format!("{LINE}0\nPOLYLINE\n0\nVERTEX\n10\n0\n20\n1\n")),
        drawing("", &format!("{LINE}0\nLWPOLYLINE\n90\n3\n10\n0\n20\n0\n")),
        drawing("", &format!("{LINE}0\nEOF\n")),
    ] {
        assert!(s.import_dxf(None, &bad, 1).is_err());
        assert_eq!(s.document_revision(), before);
    }
}

#[test]
fn layer_case_and_nested_insert_cannot_bypass_a_lock_or_hidden_parent() {
    let tables="0\nSECTION\n2\nTABLES\n0\nLAYER\n2\nLocked\n70\n4\n0\nLAYER\n2\nHidden\n62\n-7\n0\nENDSEC\n";
    let records = format!("{INSERT}8\nLOCKED\n{INSERT}8\nhidden\n");
    let src = drawing(BORE, &records).replace(
        "0\nSECTION\n2\nBLOCKS",
        &format!("{tables}0\nSECTION\n2\nBLOCKS"),
    );
    let plot = Plot::read_dxf(&src).unwrap();
    assert_eq!(plot.graphics[0].layer, "Locked");
    assert_eq!(plot.graphics[1].layer, "Hidden");
    assert!(plot.warnings.iter().any(|s| s.contains("Hidden")));
    let s = state(&plot);
    let b = Board::initial(&s);
    let objects = b.objects(&s);
    assert_eq!(objects.len(), 1);
    assert!(objects[0].locked);
    assert!(s
        .cad_command(None, &format!("MOVE {} 3,0", objects[0].id.as_str()))
        .is_err());
    assert_eq!(b.plot(&s).unwrap().object_counts(), [1, 0, 0]);
}

#[test]
fn external_and_non_planar_blocks_do_not_leak_their_local_geometry() {
    for header in ["70\n4\n1\nexternal.dwg\n", "30\n1\n"] {
        let defs = BORE.replace("2\nBore\n", &format!("2\nBore\n{header}"));
        let p = Plot::read_dxf(&drawing(&defs, &format!("{LINE}{INSERT}"))).unwrap();
        assert_eq!(p.skipped, 1);
        assert_eq!(p.object_counts(), [1, 0, 0]);
        assert!(p.warnings.iter().any(|msg| msg.contains("Skipped INSERT")));
    }
}

#[test]
fn nearly_axial_lines_keep_the_long_axis_and_unmatched_section_ends_are_reported() {
    let src = drawing("", "0\nLINE\n10\n10\n20\n1\n11\n10.00000000000001\n21\n8\n")
        .replace("0\nEOF", "0\nENDSEC\n0\nEOF");
    let p = Plot::read_dxf(&src).unwrap();
    assert!(p.warnings.iter().any(|s| s.contains("ENDSEC")));
    let saved = reload(&p);
    let Shape::Curve(Entity::Line { start, end }) = saved.graphics[0].shape else {
        panic!()
    };
    assert!((end.y - start.y - 7.).abs() < 1e-10);
}

#[test]
fn nested_array_expansion_has_a_cumulative_limit() {
    let defs = format!("{BORE}0\nBLOCK\n2\nARRAY\n{INSERT}70\n100\n0\nENDBLK\n");
    let data = drawing(&defs, "0\nINSERT\n2\nARRAY\n10\n0\n20\n0\n70\n3000\n");
    assert!(Plot::read_dxf(&data).unwrap_err().contains("limit"));
}
