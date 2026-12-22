//! Frame-time probes for large documents (issues #309 and #349).
//!
//! The drag/pinch probe generates its own document. For the pan probe
//! also point `OP_PERF_DOC` at a `.op` file. Run both with
//! `cargo test --release -p op-host-native --features desktop-host --test large_doc_frame_probe -- --ignored --nocapture`.
//! It fits the document into a HiDPI viewport, then times still frames and
//! wheel-pan frames through the real headless `wgpu` renderer.

#![cfg(feature = "desktop-host")]

use std::time::{Duration, Instant};

use op_editor_core::EditorState;
use op_host_native::{WgpuDesktopRenderer, WidgetHostNative};

const WIDTH: f32 = 1600.0;
const HEIGHT: f32 = 900.0;
const DPI: f32 = 2.0;

fn summarize(label: &str, samples: &mut [Duration]) {
    samples.sort();
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    let total: Duration = samples.iter().sum();
    eprintln!(
        "{label}: n={} mean={:.1}ms p50={:.1}ms p90={:.1}ms max={:.1}ms",
        samples.len(),
        ms(total) / samples.len() as f64,
        ms(samples[samples.len() / 2]),
        ms(samples[samples.len() * 9 / 10]),
        ms(samples[samples.len() - 1]),
    );
}

#[test]
#[ignore = "needs OP_PERF_DOC pointing at a large .op document"]
fn large_doc_frame_times() {
    let Some(path) = std::env::var_os("OP_PERF_DOC") else {
        eprintln!("OP_PERF_DOC unset; skipping");
        return;
    };
    let json = std::fs::read_to_string(&path).expect("read OP_PERF_DOC");
    let document = jian_ops_schema::load_str(&json)
        .expect("parse OP_PERF_DOC")
        .value;
    let mut host = WidgetHostNative::new();
    host.install_imported_state(EditorState::from_document(document));
    host.fit_content_to_viewport(WIDTH, HEIGHT);
    // Optional fixed zoom: fitting a huge page usually lands below the
    // greeking threshold, where text never reaches the shaper.
    if let Some(zoom) = std::env::var("OP_PERF_ZOOM")
        .ok()
        .and_then(|z| z.parse::<f32>().ok())
    {
        let viewport = &mut host.editor_state_mut().viewport;
        viewport.zoom = zoom;
        viewport.pan_x = 0.0;
        viewport.pan_y = 0.0;
    }
    let mut renderer =
        WgpuDesktopRenderer::new_headless(WIDTH as u32, HEIGHT as u32, DPI).expect("renderer");

    let started = Instant::now();
    let paint = |host: &mut WidgetHostNative, renderer: &mut WgpuDesktopRenderer| {
        host.set_now_ms(started.elapsed().as_millis() as u64);
        let t = Instant::now();
        renderer.paint_host_to_rgba8(host).expect("frame");
        t.elapsed()
    };

    let first = paint(&mut host, &mut renderer);
    eprintln!("first frame: {:.1}ms", first.as_secs_f64() * 1000.0);

    let mut still: Vec<Duration> = (0..20).map(|_| paint(&mut host, &mut renderer)).collect();
    summarize("still", &mut still);

    // Hover sweep across the boards: the outline moves, the scene does not.
    let mut hover = Vec::new();
    for i in 0..40 {
        host.apply_cursor_move(300.0 + i as f32 * 30.0, 300.0 + (i % 7) as f32 * 40.0);
        hover.push(paint(&mut host, &mut renderer));
    }
    summarize("hover", &mut hover);

    let mut pan = Vec::new();
    for i in 0..40 {
        let dy = if (i / 10) % 2 == 0 { 24.0 } else { -24.0 };
        host.apply_pan_gesture(WIDTH * 0.6, HEIGHT * 0.5, 0.0, dy, WIDTH, HEIGHT);
        pan.push(paint(&mut host, &mut renderer));
    }
    summarize("pan", &mut pan);

    // A one-way fling keeps exposing new content, so the pan layer has to
    // be re-recorded as the viewport leaves it.
    let mut fling = Vec::new();
    for _ in 0..60 {
        host.apply_pan_gesture(WIDTH * 0.6, HEIGHT * 0.5, 0.0, 40.0, WIDTH, HEIGHT);
        fling.push(paint(&mut host, &mut renderer));
    }
    summarize("fling", &mut fling);
    let viewport = &host.editor_state().viewport;
    eprintln!(
        "viewport after fling: pan=({}, {})",
        viewport.pan_x, viewport.pan_y
    );
    let (blits, scrolls, builds) = host.pan_cache_stats();
    eprintln!("pan layer: blits={blits} rebuilds={scrolls} builds={builds}");

    // The last gesture frame against a cold full repaint of the same view.
    host.apply_pan_gesture(WIDTH * 0.6, HEIGHT * 0.5, 0.0, 40.0, WIDTH, HEIGHT);
    host.set_now_ms(started.elapsed().as_millis() as u64);
    let hot = renderer.paint_host_to_rgba8(&mut host).expect("hot frame");
    host.set_now_ms(started.elapsed().as_millis() as u64 + 60_000);
    let cold = renderer.paint_host_to_rgba8(&mut host).expect("cold frame");
    let differing = hot
        .chunks_exact(4)
        .zip(cold.chunks_exact(4))
        .filter(|(a, b)| a.iter().zip(b.iter()).any(|(x, y)| x.abs_diff(*y) > 24))
        .count();
    eprintln!(
        "layer vs direct: {differing} of {} pixels differ",
        hot.len() / 4
    );

    if let Some(out) = std::env::var_os("OP_PERF_PNG") {
        let rgba = renderer.paint_host_to_rgba8(&mut host).expect("capture");
        let (w, h) = renderer.physical_size();
        let png = op_host_native::encode_rgba8_to_png(&rgba, w, h).expect("png");
        std::fs::write(out, png).expect("write png");
    }
}

fn dense_boards() -> WidgetHostNative {
    use serde_json::json;

    let boards: Vec<_> = (0..100)
        .map(|i| {
            let rows: Vec<_> = (0..100)
                .map(|j| {
                    let mut row = json!({
                        "id": format!("{i}-{j}"), "name": format!("Row {j}"),
                        "x": 20 + j % 5 * 280, "y": 16 + j / 5 * 43,
                        "width": 252, "height": 32, "fill": [{"type":"solid","color":"#354657"}]
                    });
                    if j % 3 == 0 {
                        row["type"] = json!("rectangle");
                    } else {
                        row["type"] = json!("text");
                        row["content"] = json!(format!("用户操作 {j} 等待处理"));
                        row["fontSize"] = json!(16);
                    }
                    row
                })
                .collect();
            json!({
                "id": format!("board-{i}"), "name": format!("运营后台 / 用户列表 / {i}"),
                "type": "frame", "layout": "none", "clipContent": true, "children": rows,
                "x": i % 10 * 1550, "y": i / 10 * 1030, "width": 1440, "height": 900,
                "fill": [{"type":"solid","color":"#f0f5ff"}]
            })
        })
        .collect();
    let doc = json!({"version":"1.1", "children":boards}).to_string();
    let mut host = WidgetHostNative::new();
    host.install_imported_state(EditorState::from_document(
        jian_ops_schema::load_str(&doc).unwrap().value,
    ));
    host.fit_content_to_viewport(WIDTH, HEIGHT);
    host
}

/// Model the dense board overview in #349. Assert cache reuse and eventual
/// quiescence rather than a machine-specific wall-clock threshold.
#[test]
#[ignore = "requires a headless wgpu adapter"]
fn dense_board_drag_and_pinch() {
    let mut host = dense_boards();
    let mut renderer = WgpuDesktopRenderer::new_headless(WIDTH as u32, HEIGHT as u32, DPI).unwrap();
    let mut paint = |host: &mut WidgetHostNative| {
        let start = Instant::now();
        renderer.paint_host_to_rgba8(host).unwrap();
        start.elapsed()
    };
    paint(&mut host);
    let (left, top, _, _) = op_editor_ui::widgets::host_canvas_geometry::canvas_region(
        host.editor_state(),
        WIDTH,
        HEIGHT,
    );
    let v = &host.editor_state().viewport;
    // Cell zero of board 56, clear of editor chrome.
    let x = left + v.pan_x + (6.0 * 1550.0 + 150.0) * v.zoom;
    let y = top + v.pan_y + (5.0 * 1030.0 + 30.0) * v.zoom;
    let start = Instant::now();
    host.apply_press(x, y, WIDTH, HEIGHT);
    assert_eq!(host.editor_state().selection.anchor.as_str(), "56-0");
    let selection = paint(&mut host);
    eprintln!(
        "press through selection: {:?} (paint {selection:?})",
        start.elapsed()
    );
    let mut drag = Vec::new();
    let mut drag_total = Vec::new();
    for i in 1..=25 {
        host.set_now_ms(start.elapsed().as_millis() as u64);
        let tick = Instant::now();
        host.apply_cursor_move(x + i as f32, y + i as f32);
        drag.push(paint(&mut host));
        drag_total.push(tick.elapsed());
    }
    summarize("drag", &mut drag);
    summarize("drag including input", &mut drag_total);
    assert!(host.pan_cache_stats().0 > 0);
    let release = Instant::now();
    host.apply_release_with_viewport(WIDTH, HEIGHT);
    host.set_now_ms(start.elapsed().as_millis() as u64 + 1_000);
    let drop_frame = paint(&mut host);
    eprintln!(
        "release through paint: {:?} (paint {drop_frame:?})",
        release.elapsed()
    );
    let before = host.pan_cache_stats();
    assert!(
        before.1 >= 2,
        "lift and drop should reuse the previous layer"
    );
    let mut pinch = Vec::new();
    for i in 0..35 {
        host.set_now_ms(start.elapsed().as_millis() as u64 + 1_000);
        let delta = if i % 20 < 10 { 20.0 } else { -20.0 };
        assert!(host.apply_pinch_gesture(x, y, delta, WIDTH, HEIGHT));
        pinch.push(paint(&mut host));
    }
    summarize("pinch", &mut pinch);
    assert!(host.pan_cache_stats().0 > before.0);
    host.set_now_ms(host.next_animation_deadline_ms().expect("pinch restore"));
    eprintln!("settle: {:?}", paint(&mut host));
    assert_eq!(host.next_animation_deadline_ms(), None);
}

/// Shrink *below* the recorded zoom, exposing new content on every tick.
/// The in/out sweep above only returns to the original fit.
#[test]
#[ignore = "requires a headless wgpu adapter"]
fn dense_board_zoom_out() {
    use op_editor_ui::Point2D;
    let mut host = dense_boards();
    let (left, top, w, h) = op_editor_ui::widgets::host_canvas_geometry::canvas_region(
        host.editor_state(),
        WIDTH,
        HEIGHT,
    );
    let center = Point2D::new(w * 0.57, h * 0.45);
    let (x, y) = (left + center.x, top + center.y);
    host.editor_state_mut().viewport.zoom_at(center, 225.);
    let mut renderer = WgpuDesktopRenderer::new_headless(WIDTH as u32, HEIGHT as u32, DPI).unwrap();
    renderer.paint_host_to_rgba8(&mut host).unwrap();
    let mut shrink = Vec::new();
    let mut input = Vec::new();
    let mut record = Vec::new();
    let start = Instant::now();
    for _ in 0..30 {
        host.set_now_ms(start.elapsed().as_millis() as u64);
        let tick = Instant::now();
        assert!(host.apply_pinch_gesture(x, y, -6.0, WIDTH, HEIGHT));
        input.push(tick.elapsed());
        let paint = Instant::now();
        renderer
            .paint_to_rgba8(|backend| {
                let t = Instant::now();
                host.paint(backend, WIDTH, HEIGHT);
                record.push(t.elapsed());
            })
            .unwrap();
        shrink.push(paint.elapsed());
    }
    summarize("outward-input", &mut input);
    summarize("outward-record", &mut record);
    summarize("outward", &mut shrink);
    eprintln!("outward cache: {:?}", host.pan_cache_stats());
    host.set_now_ms(
        host.next_animation_deadline_ms()
            .expect("final exact frame"),
    );
    let start = Instant::now();
    let settled = renderer.paint_host_to_rgba8(&mut host).unwrap();
    eprintln!("outward settle: {:?}", start.elapsed());
    assert_eq!(host.next_animation_deadline_ms(), None);
    if let Some(path) = std::env::var_os("OP_PERF_SETTLED") {
        std::fs::write(path, &settled).unwrap();
    }
}
