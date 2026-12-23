use super::{gradient_payload, mesh_colors};
use jian_ops_schema::style::{MeshGradientBody, MeshVertexStop, PenFill};

fn mesh_body(rows: u32, cols: u32) -> MeshGradientBody {
    MeshGradientBody {
        rows,
        cols,
        stops: vec![MeshVertexStop {
            row: 0,
            col: 0,
            color: "#ff0000".to_string(),
        }],
        explain: None,
        opacity: None,
        blend_mode: None,
    }
}

#[test]
fn mesh_gradient_rejects_overflowing_or_huge_vertex_counts() {
    let overflow = mesh_body(65_536, 65_536);
    assert!(mesh_colors(&overflow).is_none());

    let u32_max = mesh_body(u32::MAX, u32::MAX);
    assert!(mesh_colors(&u32_max).is_none());
    assert!(gradient_payload(&PenFill::MeshGradient(u32_max)).is_none());

    let over_cap = mesh_body(300, 300);
    assert!(mesh_colors(&over_cap).is_none());
}

#[test]
fn mesh_gradient_accepts_valid_grids_within_the_cap() {
    let body = mesh_body(64, 64);
    let colors = mesh_colors(&body).expect("64x64 mesh is allowed");
    assert_eq!(colors.len(), 64 * 64);
    assert_eq!(colors[0][0], 1.0);

    let max_ok = mesh_body(256, 256);
    let colors = mesh_colors(&max_ok).expect("256x256 mesh is the cap");
    assert_eq!(colors.len(), 65_536);
}
