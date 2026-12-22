//! Jian batches consecutive quads and consecutive glyphs. Dense tables
//! otherwise switch GPU pipelines for almost every cell. Move a solid
//! background next to the previous one only across disjoint text runs.

use jian_render::{Affine2D, QuadFill, RectF, SceneOp};

// Bound both the bounds checks and the in-place moves on long documents.
const MAX_OPS: usize = 192;

fn solid(op: &SceneOp) -> Option<RectF> {
    let SceneOp::SdfQuad(q) = op else { return None };
    (q.stroke_width == 0.0
        && matches!(q.fill, QuadFill::Solid(_))
        && q.rect.w > 0.0
        && q.rect.h > 0.0)
        .then_some(q.rect)
}

// Only recognize a complete save/scale+translate/sprites/restore block.
// Clips, layers, unbalanced state, rotations and other draws are barriers.
// Measure actual bitmap quads, including overhang, instead of text layout boxes.
fn text_run(ops: &[SceneOp]) -> Option<(usize, RectF)> {
    let [SceneOp::Save, SceneOp::ConcatTransform(a), SceneOp::ConcatTransform(b), rest @ ..] = ops
    else {
        return None;
    };
    let Affine2D([sx, 0.0, 0.0, sy, x, y]) = a.concat(*b) else {
        return None;
    };
    if !(sx > 0.0 && sy > 0.0) {
        return None;
    }
    let (mut l, mut t, mut r, mut bottom) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for (i, op) in rest.iter().enumerate() {
        match op {
            SceneOp::AtlasSprite(g) => {
                let rect = g.rect;
                if !(rect.x.is_finite() && rect.y.is_finite() && rect.w >= 0.0 && rect.h >= 0.0) {
                    return None;
                }
                l = l.min(rect.x);
                t = t.min(rect.y);
                r = r.max(rect.x + rect.w);
                bottom = bottom.max(rect.y + rect.h);
            }
            SceneOp::Restore if i > 0 => {
                return Some((
                    4 + i,
                    RectF::new(l * sx + x, t * sy + y, (r - l) * sx, (bottom - t) * sy),
                ))
            }
            _ => return None,
        }
    }
    None
}

fn separated(rect: RectF, text: RectF) -> bool {
    // Include the SDF shader's 2-unit vertex fringe on each side.
    const PAD: f32 = 2.0;
    text.x + text.w < rect.x - PAD
        || text.x > rect.x + rect.w + PAD
        || text.y + text.h < rect.y - PAD
        || text.y > rect.y + rect.h + PAD
}

pub(super) fn compact(ops: &mut [SceneOp]) {
    let mut i = 0;
    let mut runs = Vec::new();
    while i < ops.len() {
        if let SceneOp::RenderLayer(layer) = &mut ops[i] {
            compact(&mut layer.scene.ops);
        }
        if solid(&ops[i]).is_none() {
            i += 1;
            continue;
        }
        i += 1;
        let mut start = i;
        runs.clear();
        while i < ops.len() && i - start < MAX_OPS {
            if let Some(rect) = solid(&ops[i]) {
                if !runs.iter().all(|&run| separated(rect, run)) {
                    break;
                }
                if start != i {
                    ops[start..=i].rotate_right(1);
                }
                start += 1;
                i += 1;
            } else if let Some((len, bounds)) = text_run(&ops[i..ops.len().min(start + MAX_OPS)]) {
                runs.push(bounds);
                i += len;
            } else {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jian_render::{AtlasSpritePrimitive, Color4, CornerRadii, SdfQuadPrimitive, SpriteFormat};

    fn quad(x: f32) -> SceneOp {
        SceneOp::SdfQuad(SdfQuadPrimitive {
            rect: RectF::new(x, 0., 10., 10.),
            radii: CornerRadii::ZERO,
            fill: QuadFill::Solid(Color4::WHITE),
            stroke_color: Color4::TRANSPARENT,
            stroke_width: 0.,
            opacity: 1.,
        })
    }

    fn run() -> Vec<SceneOp> {
        vec![
            SceneOp::Save,
            SceneOp::ConcatTransform(Affine2D::translation(20., 0.)),
            SceneOp::ConcatTransform(Affine2D::scale(2., 2.)),
            SceneOp::AtlasSprite(AtlasSpritePrimitive {
                key: 1,
                rect: RectF::new(0., 0., 5., 5.),
                color: Color4::BLACK,
                format: SpriteFormat::AlphaR8,
                upload: None,
            }),
            SceneOp::Restore,
        ]
    }

    #[test]
    fn disjoint_solids_batch_without_reordering_text_or_quads() {
        let mut ops = [
            vec![quad(0.)],
            run(),
            vec![quad(40.)],
            run(),
            vec![quad(55.)],
        ]
        .concat();
        compact(&mut ops);
        assert_eq!(
            ops,
            [vec![quad(0.), quad(40.), quad(55.)], run(), run()].concat()
        );
    }

    #[test]
    fn overlapping_ink_aa_fringe_and_state_changes_are_barriers() {
        for x in [15., 23., 31., 32.] {
            let mut ops = [vec![quad(0.)], run(), vec![quad(x)]].concat();
            let original = ops.clone();
            compact(&mut ops);
            assert_eq!(ops, original);
        }
        for barrier in [
            SceneOp::Save,
            SceneOp::Restore,
            SceneOp::ConcatTransform(Affine2D::rotation(1.)),
        ] {
            let mut ops = [vec![quad(0.)], run(), vec![barrier, quad(100.)]].concat();
            let original = ops.clone();
            compact(&mut ops);
            assert_eq!(ops, original);
        }
    }
}
