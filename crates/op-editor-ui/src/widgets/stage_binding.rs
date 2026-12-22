//! Edit an isolated copy of the binding while auditioning any clip.
//! Only Apply writes the model. A stale or invalid preview is discarded.
use super::{
    short, text, EditorState, Model3d, PaintCx, Rect, Rig, RigPreview, Skin, Stage, Theme, P,
};
use op_editor_core::model3d::{BindingDraft, Influence, Part};

fn family(s: &str) -> &str {
    s.split(" · 毛束")
        .next()
        .unwrap_or(s)
        .split(" · 卷绒")
        .next()
        .unwrap_or(s)
}

pub(super) fn valid(d: &BindingDraft, s: &Model3d) -> bool {
    let Some(part) = s.parts.iter().find(|p| p.id == d.part) else {
        return false;
    };
    !part.locked
        && part.skin == d.original
        && s.rig
            .as_ref()
            .is_some_and(|r| d.candidate.as_ref().is_none_or(|c| c.validate(r).is_ok()))
}
pub(super) fn open(p: &mut RigPreview, part: &Part) {
    if part.locked {
        return;
    }
    p.bone = part
        .skin
        .as_ref()
        .map_or(p.bone, |s| s.chain.first().copied().unwrap_or(s.bone));
    p.binding = Some(BindingDraft {
        part: part.id.clone(),
        original: part.skin.clone(),
        candidate: part.skin.clone(),
        layer: 0,
        linked: true,
    });
}
pub(super) fn apply(spec: &mut Model3d, d: &BindingDraft) {
    if !valid(d, spec) {
        return;
    }
    for part in &mut spec.parts {
        if !part.locked
            && (part.id == d.part
                || (d.linked && family(&part.id) == family(&d.part) && part.skin == d.original))
        {
            part.skin = d.candidate.clone();
        }
    }
}
#[derive(Copy, Clone, PartialEq)]
enum Button {
    PrevPart,
    Part,
    NextPart,
    PrevBone,
    Target,
    NextBone,
    Rigid,
    Add,
    Clear,
    PrevLayer,
    Layer,
    NextLayer,
    Dec,
    Strength,
    Inc,
    Set,
    Remove,
    Linked,
    Cancel,
    Commit,
}
fn panel(r: Rect) -> Rect {
    Rect::xywh(r.origin.x + 12., r.origin.y + 62., 238., 327.)
}
fn layout(r: Rect) -> Vec<(Button, Rect)> {
    use Button::*;
    let mut out = vec![];
    let mut row = |dy: f32, parts: &[(Button, f32)]| {
        let mut x = r.origin.x + 10.;
        for &(id, width) in parts {
            out.push((id, Rect::xywh(x, r.origin.y + dy, width, 26.)));
            x += width + 4.;
        }
    };
    row(35., &[(PrevPart, 24.), (Part, 162.), (NextPart, 24.)]);
    row(67., &[(PrevBone, 24.), (Target, 162.), (NextBone, 24.)]);
    row(101., &[(Rigid, 74.), (Add, 75.), (Clear, 61.)]);
    row(140., &[(PrevLayer, 24.), (Layer, 162.), (NextLayer, 24.)]);
    row(171., &[(Dec, 33.), (Strength, 144.), (Inc, 33.)]);
    row(202., &[(Set, 107.), (Remove, 107.)]);
    row(234., &[(Linked, 218.)]);
    row(291., &[(Cancel, 90.), (Commit, 124.)]);
    out
}
fn selected(d: &BindingDraft) -> Option<&Influence> {
    d.candidate.as_ref()?.blend.get(d.layer)
}
fn allow(a: Button, d: &BindingDraft) -> bool {
    use Button::*;
    match a {
        PrevPart | Part | NextPart => d.candidate == d.original,
        PrevLayer | Layer | NextLayer | Dec | Strength | Inc | Remove | Set => {
            selected(d).is_some()
        }
        Clear => d.candidate.is_some(),
        Add => d.candidate.as_ref().is_some_and(|s| s.blend.len() < 16),
        Commit => d.original != d.candidate,
        _ => true,
    }
}

pub(super) fn paint(
    stage: &Stage,
    cx: &mut PaintCx<'_>,
    full: Rect,
    rig: &Rig,
    p: &RigPreview,
    t: &Theme,
) {
    use Button::*;
    let Some(d) = &p.binding else {
        return;
    };
    let panel = panel(full);
    let l = |cn: &str, en: &str| {
        if stage.zh {
            cn.to_owned()
        } else {
            en.to_owned()
        }
    };
    let center = |y| panel.origin + P::new(119., y);
    cx.backend.fill_round_rect(panel, 12., t.popover);
    cx.backend.stroke_round_rect(panel, 12., t.border, 1.);
    text(
        cx,
        center(17.),
        &l("部件绑定 · 预览", "Skin binding · Preview"),
        t.foreground,
    );
    let layer = selected(d);
    let base = d.candidate.as_ref().map_or_else(
        || l("未绑定", "Unbound"),
        |s| {
            if s.chain.is_empty() {
                format!(
                    "{}  {}",
                    l("主骨", "Base"),
                    short(&rig.bones[s.bone].name, 16)
                )
            } else {
                format!(
                    "{}  {} → {}",
                    l("骨链", "Chain"),
                    short(&rig.bones[s.chain[0]].name, 7),
                    short(&rig.bones[*s.chain.last().unwrap()].name, 7)
                )
            }
        },
    );
    text(cx, center(275.), &base, t.muted_foreground);
    for (a, r) in layout(panel) {
        let enabled = allow(a, d);
        let accent = (a == Commit && enabled) || (a == Linked && d.linked);
        let mut col = if accent {
            t.primary_foreground
        } else {
            t.foreground
        };
        if !enabled {
            col.a *= 0.44;
        }
        cx.backend
            .fill_round_rect(r, 6., if accent { t.primary } else { t.button_hover });
        let mut mid = r.origin + r.size * 0.5;
        let label = match a {
            PrevPart | PrevBone | PrevLayer => "‹".to_owned(),
            NextPart | NextBone | NextLayer => "›".to_owned(),
            Part => format!("{}  {}", l("部件", "Part"), short(&d.part, 11)),
            Target => format!(
                "{}  {}",
                l("骨骼", "Joint"),
                short(&rig.bones[p.bone].name, 13)
            ),
            Rigid => l("单骨绑定", "Rigid"),
            Add => l("添加混合", "Blend +"),
            Clear => l("解绑", "Unbind"),
            Layer => match layer {
                None => l("无混合层", "No layers"),
                Some(a) => format!(
                    "{}/{}  {}",
                    d.layer + 1,
                    d.candidate.as_ref().unwrap().blend.len(),
                    short(&rig.bones[a.bone].name, 13)
                ),
            },
            Set => l("替换此层骨骼", "Swap joint"),
            Remove => l("移除此层", "Remove"),
            Dec => "−".to_owned(),
            Inc => "+".to_owned(),
            Strength => {
                if let Some(a) = layer {
                    let line = r.origin + P::new(9., 20.);
                    let end = line + P::new((r.size.x - 18.) * a.strength, 0.);
                    cx.backend
                        .stroke_line(line, line + P::new(r.size.x - 18., 0.), t.border, 3.);
                    cx.backend.stroke_line(line, end, t.primary, 3.);
                    super::dot(cx, end, 3.5, t.primary);
                    mid.y -= 4.;
                    format!("{}  {:.0}%", l("影响强度", "Strength"), 100. * a.strength)
                } else {
                    "—".to_owned()
                }
            }
            Linked => {
                if d.linked {
                    l("同步同组配套毛束 · 开", "Link matching fur · On")
                } else {
                    l("同步同组配套毛束 · 关", "Link matching fur · Off")
                }
            }
            Cancel => l("取消", "Cancel"),
            Commit => l("应用绑定", "Apply"),
        };
        text(cx, mid, &label, col);
    }
}
fn select_part(spec: &Model3d, p: &mut RigPreview, action: Button) {
    let Some(d) = p.binding.as_ref() else {
        return;
    };
    let old = spec
        .parts
        .iter()
        .position(|q| q.id == d.part)
        .unwrap_or(spec.active);
    let n = spec.parts.len();
    for i in 1..=n {
        let which = match action {
            Button::Part => spec.active,
            Button::PrevPart => (old + n - i) % n,
            _ => (old + i) % n,
        };
        let q = &spec.parts[which];
        if !q.locked {
            open(p, q);
            break;
        }
    }
}
pub(super) fn press(
    stage: &Stage,
    state: &mut EditorState,
    full: Rect,
    pt: P,
    p: &mut RigPreview,
) -> bool {
    use Button::*;
    let Some(d) = p.binding.as_mut() else {
        return false;
    };
    let bounds = panel(full);
    if !bounds.contains(pt) {
        return false;
    }
    let Some((a, rect)) = layout(bounds).into_iter().find(|(_, b)| b.contains(pt)) else {
        return true;
    };
    if !allow(a, d) {
        return true;
    }
    let n = stage.spec.rig.as_ref().unwrap().bones.len();
    let spec = &stage.spec;
    match a {
        PrevPart | NextPart | Part => select_part(spec, p, a),
        PrevBone => p.bone = (p.bone + n - 1) % n,
        Target | NextBone => p.bone = (p.bone + 1) % n,
        Rigid => {
            d.candidate = Some(Skin {
                bone: p.bone,
                chain: vec![],
                blend: vec![],
            });
            d.layer = 0;
        }
        Clear => {
            d.candidate = None;
            d.layer = 0;
        }
        Linked => d.linked = !d.linked,
        Cancel => p.binding = None,
        Commit => {
            if let Some(mut fresh) = state.stage_spec() {
                if valid(d, &fresh) && state.model_editable(&state.selection.anchor) {
                    apply(&mut fresh, d);
                    super::save(state, &fresh);
                }
            }
            p.binding = None;
        }
        Add => {
            let skin = d.candidate.as_mut().unwrap();
            d.layer = skin.blend.len();
            // This plane spans the entire allowed stage, giving an even mix.
            skin.blend.push(Influence {
                bone: p.bone,
                from: [0., -8192., 0.],
                to: [0., -8100., 0.],
                mask: None,
                strength: 0.5,
            });
        }
        PrevLayer | NextLayer | Layer => {
            let layers = &d.candidate.as_ref().unwrap().blend;
            d.layer = if a == PrevLayer {
                (d.layer + layers.len() - 1) % layers.len()
            } else {
                (d.layer + 1) % layers.len()
            };
            p.bone = layers[d.layer].bone;
        }
        Set | Remove | Dec | Inc | Strength => {
            let layers = &mut d.candidate.as_mut().unwrap().blend;
            if a == Remove {
                layers.remove(d.layer);
                d.layer = d.layer.min(layers.len().saturating_sub(1));
            } else {
                let selected = &mut layers[d.layer];
                if a == Set {
                    selected.bone = p.bone;
                } else {
                    let amount = if a == Strength {
                        (pt.x - rect.origin.x - 9.) / (rect.size.x - 18.)
                    } else {
                        selected.strength + if a == Inc { 0.05 } else { -0.05 }
                    };
                    selected.strength = (amount.clamp(0., 1.) * 100.).round() / 100.;
                }
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::stage3d::scene_bounds;
    #[test]
    fn model3d_draft_can_be_cancelled_applied_and_undone() {
        let mut st = EditorState::starter();
        let mut m = Model3d::default();
        let mut b = m.parts[0].clone();
        b.id = "test limb".into();
        m.parts.push(b);
        st.create_model_3d(m, (0., 0.)).unwrap();
        let full = Rect::xywh(0., 0., 920., 710.);
        let click = |st: &mut EditorState, a: Button| {
            let stage = Stage::new(st).unwrap();
            let (_, r) = layout(panel(full))
                .into_iter()
                .find(|(button, _)| *button == a)
                .unwrap();
            assert!(super::super::press(
                &stage,
                st,
                full,
                scene_bounds(full),
                r.origin + r.size * 0.5,
                1.
            ));
        };
        let show = |st: &mut EditorState| {
            let stage = Stage::new(st).unwrap();
            let (_, r) = super::super::controls(full, true, true)
                .into_iter()
                .find(|(a, _)| *a == super::super::Action::Bind)
                .unwrap();
            assert!(super::super::press(
                &stage,
                st,
                full,
                scene_bounds(full),
                r.origin + r.size * 0.5,
                1.
            ));
        };
        super::super::make(&mut st);
        let old = st.stage_spec().unwrap();
        let len = st.history.past.len();
        show(&mut st);
        click(&mut st, Button::NextBone);
        click(&mut st, Button::Add);
        click(&mut st, Button::Inc);
        assert_eq!(old, st.stage_spec().unwrap());
        let mut test = old.clone();
        apply(
            &mut test,
            st.editor_ui
                .stage
                .preview
                .as_ref()
                .unwrap()
                .binding
                .as_ref()
                .unwrap(),
        );
        let layer = &test.parts[0].skin.as_ref().unwrap().blend[0];
        assert_eq!((layer.bone, layer.strength), (1, 0.55));
        click(&mut st, Button::Cancel);
        assert_eq!(len, st.history.past.len());
        show(&mut st);
        click(&mut st, Button::NextBone);
        click(&mut st, Button::Rigid);
        click(&mut st, Button::Commit);
        assert_eq!(
            st.stage_spec().unwrap().parts[0]
                .skin
                .as_ref()
                .unwrap()
                .bone,
            1
        );
        assert!(st.undo());
        assert_eq!(st.stage_spec().unwrap(), old);
    }
}
