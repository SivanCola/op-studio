//! Stage-local transport and joint overlay. Only authored keyframe changes
//! create document history; the preview clock never does.
#[path = "stage_binding.rs"]
mod binding;
use super::{
    dot, fitted_text, model3d, project, text, translate, Camera3d, Color, EditorState, Model3d,
    PaintCx, Rect, Stage, Theme, P,
};
use jian_widgets::scene3d::{EulerRot, Scene3d};
use op_editor_core::model3d::{Bone, Clip, Key, Rig, RigPreview, Skin, Track};

pub(super) fn transport(state: &EditorState, spec: &Model3d) -> Option<RigPreview> {
    let r = spec.rig.as_ref()?;
    if let Some(p) = state.editor_ui.stage.preview.as_ref().filter(|p| {
        p.root == state.selection.anchor && p.clip < r.clips.len() && p.bone < r.bones.len()
    }) {
        let mut p = p.clone();
        if p.binding.as_ref().is_some_and(|d| !binding::valid(d, spec)) {
            p.binding = None;
        }
        return Some(p);
    }
    Some(RigPreview {
        root: state.selection.anchor.clone(),
        clip: r.active,
        bone: 0,
        playing: r.playing,
        overlay: false,
        start: 0.,
        base: r.time,
        axis: 2,
        binding: None,
    })
}
fn cursor(r: &Rig, p: &RigPreview, t: f32) -> f32 {
    let end = r.clips[p.clip].duration;
    if p.playing {
        (p.base + t - p.start).rem_euclid(end)
    } else {
        p.base.clamp(0., end)
    }
}
pub(super) fn scene(stage: &Stage, r: Rect, time: f32) -> Scene3d {
    let mut preview;
    let mut spec = &stage.spec;
    if let Some(draft) = stage.transport.as_ref().and_then(|p| p.binding.as_ref()) {
        preview = stage.spec.clone();
        binding::apply(&mut preview, draft);
        spec = &preview;
    }
    let mut scene = model3d::bind_scene(spec, r.size.x / r.size.y, time);
    let show_capture = spec.rig.as_ref().is_none_or(|r| {
        let clip = stage.transport.as_ref().map_or(r.active, |p| p.clip);
        model3d::capture_pose(r, clip)
    });
    if show_capture {
        model3d::apply_capture(spec, &mut scene, time, model3d::rig_skin::Target::Viewport);
    }
    if let (Some(p), Some(rig)) = (&stage.transport, &stage.spec.rig) {
        use model3d::rig_skin::{self, Target};
        // The pat tool and ruler both need posed CPU vertices for their
        // geometry queries. Other views may skin in the vertex shader.
        let target = if stage.pats.is_empty() && stage.mode != super::StageTool::Measure {
            Target::Viewport
        } else {
            Target::Geometry
        };
        rig_skin::apply_at(
            spec,
            &mut scene.objects,
            p.clip,
            cursor(rig, p, time),
            target,
        );
    }
    scene
}
#[derive(Copy, Clone, Debug, PartialEq)]
enum Action {
    Make,
    Play,
    Next,
    Seek,
    Show,
    PreviousBone,
    NextBone,
    Axis,
    Minus,
    Plus,
    Bind,
    Start,
    DefaultClip,
}

fn controls(rect: Rect, rigged: bool, overlay: bool) -> Vec<(Action, Rect)> {
    use Action::*;
    let width = (rect.size.x - 24.).min(448.);
    if width < 190. || rect.size.y < 218. {
        return vec![];
    }
    let right = rect.origin.x + rect.size.x - 12.;
    let y = rect.origin.y + rect.size.y - 53.;
    if !rigged {
        return vec![(Make, Rect::xywh(right - 102., y, 98., 31.))];
    }
    let x = right - width;
    let mut buttons = vec![
        (Play, Rect::xywh(x, y, 48., 30.)),
        (Show, Rect::xywh(right - 59., y, 59., 30.)),
    ];
    let split = if width < 340. { x + 54. } else { x + 91. };
    if width >= 340. {
        buttons.push((Start, Rect::xywh(x + 51., y, 36., 30.)));
    }
    let label = ((width - 120.) * 0.42).clamp(38., 116.);
    buttons.push((Next, Rect::xywh(split, y, label, 30.)));
    buttons.push((
        Seek,
        Rect::xywh(split + label + 4., y, right - split - label - 68., 30.),
    ));
    if overlay {
        let y = y - 38.;
        let unit = ((width - 16.) / 7.).min(43.);
        let w = width - 4. * unit - 16.;
        buttons.push((PreviousBone, Rect::xywh(x, y, unit, 30.)));
        buttons.push((NextBone, Rect::xywh(x + unit + 3., y, w, 30.)));
        for (i, a) in [Axis, Minus, Plus].into_iter().enumerate() {
            buttons.push((
                a,
                Rect::xywh(right - (3 - i) as f32 * (unit + 3.), y, unit, 30.),
            ));
        }
        if width >= 280. && rect.size.y >= 360. {
            buttons.push((Bind, Rect::xywh(right - 100., y - 37., 100., 29.)));
            buttons.push((DefaultClip, Rect::xywh(right - 215., y - 37., 109., 29.)));
        }
    }
    buttons
}
pub(super) fn on_controls(stage: &Stage, full: Rect, point: P) -> bool {
    let preview = stage.transport.as_ref();
    controls(full, preview.is_some(), preview.is_some_and(|p| p.overlay))
        .iter()
        .any(|(_, r)| r.contains(point))
        || (preview.is_some_and(|p| p.binding.is_some()) && binding::panel(full).contains(point))
}

fn short(name: &str, max: usize) -> String {
    if name.chars().count() <= max {
        name.to_owned()
    } else {
        format!(
            "{}…",
            name.chars().take(max.saturating_sub(1)).collect::<String>()
        )
    }
}
pub(super) fn paint(
    stage: &Stage,
    cx: &mut PaintCx<'_>,
    full: Rect,
    r: Rect,
    cam: &Camera3d,
    t: &Theme,
    time: f32,
) {
    use Action::*;
    let meta = stage.spec.rig.as_ref().zip(stage.transport.as_ref());
    let show = meta.is_some_and(|(_, p)| p.overlay);
    if let Some((rig, p)) = meta.filter(|(_, p)| p.overlay) {
        let pose = rig.sample(p.clip, cursor(rig, p, time));
        let screen: Vec<_> = pose.joints.iter().map(|&j| project(cam, r, j)).collect();
        let mint = Color::rgb_u8(93, 231, 211);
        let gold = Color::rgb_u8(255, 180, 40);
        let ink = Color::rgb_u8(28, 37, 57);
        for (i, b) in rig.bones.iter().enumerate() {
            if let (Some(a), Some(b)) = (screen[i], b.parent.and_then(|k| screen[k])) {
                cx.backend.stroke_line(a, b, ink, 4.5);
                cx.backend
                    .stroke_line(a, b, if i == p.bone { gold } else { mint }, 2.1);
            }
        }
        for (i, &v) in screen.iter().enumerate() {
            if let Some(x) = v {
                dot(cx, x, 4.6, ink);
                dot(cx, x, 3., if i == p.bone { gold } else { mint });
            }
        }
        if let Some(x) = screen[p.bone] {
            dot(cx, x, 6., ink);
            dot(cx, x, 4.4, gold);
        }
    }
    if meta.is_none()
        && (stage.spec.parts.len() > 128 || stage.spec.parts.iter().any(|part| part.locked))
    {
        return;
    }
    let word = |key| translate(stage.locale, key).to_owned();
    for (action, rect) in controls(full, meta.is_some(), show) {
        let mid = rect.origin + rect.size * 0.5;
        let active = action == Play || (action == Show && show);
        cx.backend
            .fill_round_rect(rect, 8., if active { t.primary } else { t.popover });
        if !active {
            cx.backend.stroke_round_rect(rect, 8., t.border, 1.);
        }
        let label = if let Some((rig, p)) = meta {
            let clip = &rig.clips[p.clip];
            match action {
                Play => word(if p.playing { "rig.pause" } else { "rig.play" }),
                Show => word("rig.bones"),
                Start => {
                    cx.backend.stroke_svg_path(
                        "M5 5v14M19 5L8 12l11 7Z",
                        mid - P::splat(8.),
                        16.,
                        t.foreground,
                        1.8,
                    );
                    continue;
                }
                Next => format!(
                    "{} ›",
                    short(&clip.name, ((rect.size.x - 14.) / 12.).max(1.) as usize)
                ),
                PreviousBone => "‹".into(),
                NextBone => format!(
                    "{} ›",
                    short(
                        &rig.bones[p.bone].name,
                        ((rect.size.x - 20.) / 12.).max(1.) as usize
                    )
                ),
                Axis => ["X", "Y", "Z"][p.axis].to_string(),
                Minus => "−5°".into(),
                Plus => "+5°".into(),
                Bind => word("rig.editBinding"),
                DefaultClip => word("rig.setDefault"),
                Seek => {
                    let x = cursor(rig, p, time);
                    let track = Rect::xywh(rect.origin.x + 6., mid.y + 6., rect.size.x - 12., 3.);
                    cx.backend.fill_round_rect(track, 1.5, t.border);
                    let pos = track.origin + P::new(track.size.x * x / clip.duration, 1.5);
                    cx.backend
                        .stroke_line(track.origin + P::new(0., 1.5), pos, t.primary, 2.5);
                    if show {
                        if let Some(track_keys) = clip.tracks.iter().find(|tr| tr.bone == p.bone) {
                            let mut last = f32::NEG_INFINITY;
                            for key in &track_keys.keys {
                                let x = track.origin.x + track.size.x * (key.time / clip.duration);
                                if x - last < 3. {
                                    continue;
                                }
                                last = x;
                                let y = track.origin.y + 1.5;
                                cx.backend.stroke_line(
                                    P::new(x, y - 2.5),
                                    P::new(x, y + 2.5),
                                    Color::rgb_u8(214, 139, 32),
                                    1.6,
                                );
                            }
                        }
                    }
                    dot(cx, pos, 3.7, t.primary);
                    if rect.size.x > 69. {
                        text(cx, mid - P::new(0., 4.), &format!("{x:.2} s"), t.foreground);
                    }
                    continue;
                }
                Make => unreachable!(),
            }
        } else {
            word("rig.create")
        };
        fitted_text(
            cx,
            mid,
            rect.size.x - 8.,
            &label,
            if active {
                t.primary_foreground
            } else {
                t.foreground
            },
        );
    }
    if let Some((rig, preview)) = meta {
        binding::paint(stage, cx, full, rig, preview, t);
    }
}
fn save(state: &mut EditorState, spec: &Model3d) {
    let root = state.selection.anchor.clone();
    if state.model_editable(&root) && spec.validate().is_ok() {
        op_editor_core::host_press_transitions::with_doc_history(state, |s| {
            s.set_model_3d(&root, spec)
        });
    }
}
fn make(state: &mut EditorState) {
    let Some(mut spec) = state.stage_spec() else {
        return;
    };
    if spec.rig.is_some() || spec.parts.len() > 128 || spec.parts.iter().any(|p| p.locked) {
        return;
    }
    let mut bones = vec![];
    for (i, part) in spec.parts.iter_mut().enumerate() {
        bones.push(Bone {
            name: part.id.clone(),
            pivot: part.at,
            parent: (i > 0).then_some(0),
        });
        part.skin = Some(Skin {
            bone: i,
            chain: vec![],
            blend: vec![],
        });
    }
    spec.rig = Some(Rig {
        preserve_volume: false,
        bones,
        active: 0,
        playing: false,
        time: 0.,
        clips: vec![Clip {
            name: "Pose".into(),
            duration: 3.,
            tracks: vec![Track {
                bone: 0,
                keys: vec![Key {
                    time: 0.,
                    translation: [0.; 3],
                    rotation: [0.; 3],
                    scale: [1.; 3],
                }],
            }],
        }],
    });
    save(state, &spec);
    if let Some(mut p) = transport(state, &spec) {
        p.overlay = true;
        p.playing = false;
        p.bone = spec.active;
        state.editor_ui.stage.preview = Some(p)
    }
}
fn rotate(rig: &mut Rig, bone: usize, clip: usize, time: f32, axis: usize, delta: f32) {
    let clip = &mut rig.clips[clip];
    let index = clip
        .tracks
        .iter()
        .position(|t| t.bone == bone)
        .unwrap_or_else(|| {
            let keys = vec![Key {
                time: 0.,
                translation: [0.; 3],
                rotation: [0.; 3],
                scale: [1.; 3],
            }];
            clip.tracks.push(Track { bone, keys });
            clip.tracks.len() - 1
        });
    let track = &mut clip.tracks[index];
    let (translation, q, scale) = track.sample(time);
    let (x, y, z) = q.to_euler(EulerRot::XYZ);
    let mut rotation = [x, y, z].map(f32::to_degrees);
    rotation[axis] += delta;
    let key = Key {
        time,
        translation: translation.into(),
        rotation,
        scale: scale.into(),
    };
    if let Some(slot) = track
        .keys
        .iter_mut()
        .find(|k| (k.time - time).abs() < 0.0001)
    {
        *slot = Key {
            time: slot.time,
            ..key
        }
    } else {
        let i = track.keys.partition_point(|k| k.time < time);
        track.keys.insert(i, key);
    }
}
pub(super) fn press(
    stage: &Stage,
    state: &mut EditorState,
    full: Rect,
    r: Rect,
    pt: P,
    now: f32,
) -> bool {
    use Action::*;
    let buttons = controls(
        full,
        stage.transport.is_some(),
        stage.transport.as_ref().is_some_and(|p| p.overlay),
    );
    let hit = buttons.iter().find(|(_, b)| b.contains(pt));
    if matches!(hit, Some((Make, _))) {
        if stage.spec.parts.len() > 128 || stage.spec.parts.iter().any(|part| part.locked) {
            return false;
        }
        if state.model_editable(&state.selection.anchor) {
            make(state);
        }
        return true;
    }
    let Some((rig, mut p)) = stage.spec.rig.as_ref().zip(stage.transport.clone()) else {
        return false;
    };
    let time = cursor(rig, &p, now);
    if binding::press(stage, state, full, pt, &mut p) {
        state.editor_ui.stage.preview = Some(p);
        return true;
    }
    if let Some(&(action, rect)) = hit {
        p.base = time;
        p.start = now;
        match action {
            Show => {
                p.overlay = !p.overlay;
                if !p.overlay {
                    p.binding = None;
                }
            }
            Play => p.playing = !p.playing,
            Start => {
                p.base = 0.;
                p.playing = false;
            }
            Next => {
                p.clip = (p.clip + 1) % rig.clips.len();
                p.base = 0.;
                p.playing = true;
            }
            Seek => {
                p.playing = false;
                p.base = rig.clips[p.clip].duration
                    * ((pt.x - rect.origin.x - 6.) / (rect.size.x - 12.)).clamp(0., 1.);
            }
            NextBone => p.bone = (p.bone + 1) % rig.bones.len(),
            PreviousBone => p.bone = (p.bone + rig.bones.len() - 1) % rig.bones.len(),
            Axis => p.axis = (p.axis + 1) % 3,
            Bind => {
                p.playing = false;
                if p.binding.is_none() {
                    binding::open(&mut p, &stage.spec.parts[stage.spec.active]);
                }
            }
            DefaultClip => {
                if let Some(mut spec) = state.stage_spec() {
                    if let Some(r) = spec.rig.as_mut() {
                        r.active = p.clip;
                        r.playing = p.playing;
                        r.time = if p.playing { 0. } else { p.base };
                    }
                    save(state, &spec);
                }
            }
            Minus | Plus => {
                p.playing = false;
                if let Some(mut spec) = state.stage_spec() {
                    if let Some(rig) = spec.rig.as_mut() {
                        rotate(
                            rig,
                            p.bone,
                            p.clip,
                            time,
                            p.axis,
                            if action == Plus { 5. } else { -5. },
                        );
                    }
                    save(state, &spec);
                }
            }
            Make => unreachable!(),
        }
    } else if p.overlay {
        let pose = rig.sample(p.clip, time);
        let scene = model3d::bind_scene(&stage.spec, r.size.x / r.size.y, now);
        let nearest = pose
            .joints
            .iter()
            .enumerate()
            .filter_map(|(i, &j)| {
                let d = project(&scene.camera, r, j)?.distance(pt);
                (d <= 12.).then_some((i, d))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let Some((i, _)) = nearest else { return false };
        p.bone = i;
        p.base = time;
        p.start = now;
        p.playing = false;
    } else {
        return false;
    }
    state.editor_ui.stage.preview = Some(p);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn model3d_ruler_picks_only_the_paused_pose_and_clears_on_resume() {
        use super::super::{press as stage_press, scene_bounds, StageTool};
        let mut state = EditorState::starter();
        state.create_model_3d(Model3d::default(), (0., 0.)).unwrap();
        make(&mut state);
        state.editor_ui.stage.tool = StageTool::Measure;
        let full = Rect::xywh(0., 0., 840., 720.);
        let view = scene_bounds(full);
        let point = view.origin + view.size * 0.5 + P::new(32., 0.);
        let button = controls(full, true, true)
            .into_iter()
            .find(|(a, _)| *a == Action::Play)
            .unwrap()
            .1;
        let play = button.origin + button.size * 0.5;
        let before = state.document_revision();
        assert!(stage_press(&mut state, full, play));
        assert!(stage_press(&mut state, full, point));
        assert!(state.stage_ruler().is_none());
        assert!(stage_press(&mut state, full, play));
        assert!(stage_press(&mut state, full, point));
        assert!(state.stage_ruler().is_some());
        assert!(stage_press(&mut state, full, play));
        assert!(state.stage_ruler().is_none());
        assert_eq!(state.document_revision(), before);
    }

    #[test]
    fn model3d_rig_preview_no_history_and_key_undo() {
        let mut state = EditorState::starter();
        state.create_model_3d(Model3d::default(), (0., 0.)).unwrap();
        let full = Rect::xywh(0., 0., 840., 720.);
        let view = super::super::scene_bounds(full);
        let click = |st: &mut EditorState, a, time| {
            let stage = Stage::new(st).unwrap();
            let (_, rect) = controls(
                full,
                stage.transport.is_some(),
                stage.transport.as_ref().is_some_and(|p| p.overlay),
            )
            .into_iter()
            .find(|(k, _)| *k == a)
            .unwrap();
            assert!(press(
                &stage,
                st,
                full,
                view,
                rect.origin + rect.size * 0.5,
                time
            ));
        };
        click(&mut state, Action::Make, 1.);
        let rest = state.stage_spec().unwrap();
        let before = state.history.past.len();
        click(&mut state, Action::Play, 1.);
        click(&mut state, Action::Play, 2.);
        assert_eq!(state.editor_ui.stage.preview.as_ref().unwrap().base, 1.);
        click(&mut state, Action::Seek, 3.);
        assert_eq!(state.history.past.len(), before);
        click(&mut state, Action::Plus, 3.);
        let edited = state.stage_spec().unwrap();
        let keys = &edited.rig.unwrap().clips[0].tracks[0].keys;
        assert_eq!(
            (keys.len(), keys[1].time, keys[1].rotation[2]),
            (2, 1.5, 5.)
        );
        assert!(state.undo());
        assert_eq!(state.stage_spec().unwrap(), rest);
    }
}
