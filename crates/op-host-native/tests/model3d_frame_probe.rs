//! Exercise real stage input, painting and GPU readback on a saved custom mesh.
//! OP_PERF_3D=/path/to/model.op cargo test --release -p op-host-native
//! --features desktop-host --test model3d_frame_probe -- --ignored --nocapture

#![cfg(feature = "desktop-host")]

use op_editor_core::{
    model3d::{AxisDrag, Model3d, StageTool},
    EditorState, NodeId, PenNodeExt,
};
use op_host_native::{WgpuDesktopRenderer, WidgetHostNative};
use std::time::{Duration, Instant};

fn summarize(label: &str, mut v: Vec<Duration>) {
    v.sort();
    let ms = |x: Duration| x.as_secs_f64() * 1000.;
    eprintln!(
        "{label}: p50={:.2}ms p90={:.2}ms max={:.2}ms",
        ms(v[v.len() / 2]),
        ms(v[v.len() * 9 / 10]),
        ms(v[v.len() - 1])
    );
}

#[test]
#[ignore = "requires OP_PERF_3D and a headless wgpu adapter"]
fn orbit_and_part_rotation() {
    let Some(path) = std::env::var_os("OP_PERF_3D") else {
        return;
    };
    let raw = std::fs::read_to_string(path).unwrap();
    let mut state = EditorState::from_document(jian_ops_schema::load_str(&raw).unwrap().value);
    drop(raw);
    let id = state
        .active_children()
        .iter()
        .find_map(|n| Model3d::read(n).map(|_| NodeId::new(n.id_str())))
        .unwrap();
    state.set_single_selection(id.clone());
    let mut host = WidgetHostNative::new();
    host.install_imported_state(state);
    let mut renderer = WgpuDesktopRenderer::new_headless(1440, 900, 2.).unwrap();
    let start = Instant::now();
    let n = std::env::var("OP_PERF_3D_TICKS")
        .ok()
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(20);
    for (tag, tool) in [("orbit", StageTool::View), ("rotate", StageTool::Rotate)] {
        host.editor_state_mut().editor_ui.stage.tool = tool;
        let model = host.editor_state().stage_spec().unwrap();
        let part = &model.parts[model.active];
        eprintln!(
            "{tag}: {} parts, {} triangles",
            model.parts.len(),
            model
                .parts
                .iter()
                .filter_map(|p| p.surface.as_ref())
                .map(|s| s.mesh.indices().len() / 3)
                .sum::<usize>()
        );
        renderer.paint_host_to_rgba8(&mut host).unwrap();
        let history = host.editor_state().history.past.len();
        let anchor = [790., 410.];
        if tool == StageTool::View {
            assert!(host
                .editor_state_mut()
                .begin_model_orbit(id.clone(), anchor, None, 0.));
        } else {
            assert!(host.editor_state_mut().begin_axis(
                anchor,
                AxisDrag {
                    axis: 1,
                    tool,
                    direction: [1., 0.],
                    initial: part.rotate[1],
                    part: part.id.clone(),
                    units_per_pixel: 1.
                },
                0.
            ));
        }
        let mut times = Vec::new();
        let mut input = Vec::new();
        let mut record = Vec::new();
        for i in 1..=n {
            host.set_now_ms(start.elapsed().as_millis() as u64);
            let t = Instant::now();
            assert!(host.apply_cursor_move(anchor[0] + i as f32 * 4., anchor[1] + i as f32));
            input.push(t.elapsed());
            let pixels = renderer
                .paint_to_rgba8(|backend| {
                    let r = Instant::now();
                    host.paint(backend, 1440., 900.);
                    record.push(r.elapsed());
                })
                .unwrap();
            times.push(t.elapsed());
            if i == n {
                if let Some(dir) = std::env::var_os("OP_PERF_FRAMES") {
                    std::fs::write(
                        std::path::PathBuf::from(dir).join(format!("{tag}.rgba")),
                        pixels,
                    )
                    .unwrap();
                }
            }
        }
        summarize(&format!("{tag}-input"), input);
        summarize(&format!("{tag}-record"), record);
        summarize(tag, times);
        let t = Instant::now();
        assert!(host.apply_release_with_viewport(1440., 900.));
        let commit = t.elapsed();
        let layout_started = Instant::now();
        let _ = host.layout_scene();
        let layout = layout_started.elapsed();
        let mut record = Duration::ZERO;
        let pixels = renderer
            .paint_to_rgba8(|backend| {
                let r = Instant::now();
                host.paint(backend, 1440., 900.);
                record = r.elapsed();
            })
            .unwrap();
        let total = t.elapsed();
        eprintln!("{tag}-release: {total:?}");
        eprintln!(
            "{tag}-write: {commit:?} layout={layout:?} record={record:?} gpu={:?}",
            total - commit - layout - record
        );
        if let Some(dir) = std::env::var_os("OP_PERF_FRAMES") {
            std::fs::write(
                std::path::PathBuf::from(dir).join(format!("{tag}-release.rgba")),
                pixels,
            )
            .unwrap();
        }
        assert_eq!(host.editor_state().history.past.len(), history + 1);
        assert_ne!(host.editor_state().stage_spec().unwrap(), model);
    }
}
