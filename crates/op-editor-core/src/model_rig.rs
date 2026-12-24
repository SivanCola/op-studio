//! Native skeletal clips. Rest pivots are in stage space, with aligned local
//! axes. Keyframes store offsets from rest in the parent's local coordinates.
use jian_widgets::scene3d::{EulerRot, Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rig {
    /// Opt into dual quaternion blending for rigid palettes.
    #[serde(default, skip_serializing_if = "super::off")]
    pub preserve_volume: bool,
    pub bones: Vec<Bone>,
    pub clips: Vec<Clip>,
    #[serde(default)]
    pub active: usize,
    #[serde(default)]
    pub playing: bool,
    #[serde(default)]
    pub time: f32,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bone {
    pub name: String,
    pub parent: Option<usize>,
    pub pivot: [f32; 3],
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Clip {
    pub name: String,
    pub duration: f32,
    pub tracks: Vec<Track>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Track {
    pub bone: usize,
    pub keys: Vec<Key>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Key {
    pub time: f32,
    #[serde(default)]
    pub translation: [f32; 3],
    #[serde(default)]
    pub rotation: [f32; 3],
    #[serde(default = "ones")]
    pub scale: [f32; 3],
}
fn ones() -> [f32; 3] {
    [1.; 3]
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Skin {
    pub bone: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chain: Vec<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blend: Vec<Influence>,
}

/// A directed linear falloff (from..to), optionally restricted to an
/// ellipsoid. Ellipsoids are in bind-pose stage units, like the skeleton.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Influence {
    #[serde(default = "full_strength", skip_serializing_if = "is_full")]
    pub strength: f32,
    pub bone: usize,
    pub from: [f32; 3],
    pub to: [f32; 3],
    pub mask: Option<[f32; 6]>,
}

fn full_strength() -> f32 {
    1.
}
fn is_full(v: &f32) -> bool {
    *v == 1.
}

pub struct Palette {
    pub matrices: Vec<Mat4>,
    pub joints: Vec<Vec3>,
}

fn finite(v: [f32; 3], limit: f32) -> bool {
    v.iter().all(|f| f.abs() <= limit)
}
fn name_ok(n: &str) -> bool {
    !n.trim().is_empty() && n.len() <= 96 && !n.chars().any(char::is_control)
}

impl Rig {
    pub fn validate(&self) -> Result<(), String> {
        if !(1..=128).contains(&self.bones.len())
            || !(1..=32).contains(&self.clips.len())
            || self.active >= self.clips.len()
            || !(0.0..=self.clips[self.active].duration).contains(&self.time)
        {
            return Err("invalid rig counts, active clip or playhead".into());
        }
        let mut names = HashSet::new();
        let mut depths = Vec::new();
        for (i, b) in self.bones.iter().enumerate() {
            if !name_ok(&b.name)
                || !names.insert(&b.name)
                || !finite(b.pivot, 4096.)
                || b.parent.is_some_and(|p| p >= i)
            {
                return Err(
                    "expected unique bone names, finite pivots and parents before children".into(),
                );
            }
            let depth = b.parent.map_or(0usize, |p| depths[p] + 1);
            if depth > 32 {
                return Err("bone hierarchy exceeds 32 levels".into());
            }
            depths.push(depth);
        }
        names.clear();
        let mut total = 0;
        for clip in &self.clips {
            if !name_ok(&clip.name)
                || !names.insert(&clip.name)
                || !(0.01..=3600.).contains(&clip.duration)
                || clip.tracks.is_empty()
                || clip.tracks.len() > self.bones.len()
            {
                return Err("invalid animation name, duration or tracks".into());
            }
            let mut seen = HashSet::new();
            for track in &clip.tracks {
                total += track.keys.len();
                if total > 65536
                    || track.bone >= self.bones.len()
                    || !seen.insert(track.bone)
                    || track.keys.is_empty()
                {
                    return Err("invalid, duplicate or oversized joint track".into());
                }
                let mut prev = -1.;
                for k in &track.keys {
                    if !(0.0..=clip.duration).contains(&k.time)
                        || k.time <= prev
                        || !finite(k.translation, 4096.)
                        || !finite(k.rotation, 36000.)
                        || !k.scale.iter().all(|s| (0.01..=4.).contains(s))
                    {
                        return Err("invalid keyframe: require ordered times, bounded transforms and positive scale".into());
                    }
                    prev = k.time;
                }
            }
        }
        Ok(())
    }
    pub fn clock(&self, seconds: f32) -> f32 {
        if self.playing {
            (self.time + seconds).rem_euclid(self.clips[self.active].duration)
        } else {
            self.time
        }
    }
    pub fn offset(&self, i: usize) -> Vec3 {
        Vec3::from(self.bones[i].pivot)
            - self.bones[i]
                .parent
                .map_or(Vec3::ZERO, |p| self.bones[p].pivot.into())
    }
    pub fn sample(&self, clip: usize, t: f32) -> Palette {
        let mut local = vec![(Vec3::ZERO, Quat::IDENTITY, Vec3::ONE); self.bones.len()];
        for tr in &self.clips[clip].tracks {
            local[tr.bone] = tr.sample(t);
        }
        let mut globals = Vec::with_capacity(self.bones.len());
        let mut out = Palette {
            matrices: Vec::with_capacity(self.bones.len()),
            joints: Vec::with_capacity(self.bones.len()),
        };
        for (i, b) in self.bones.iter().enumerate() {
            let (pos, q, scale) = local[i];
            let m = b.parent.map_or(Mat4::IDENTITY, |p| globals[p])
                * Mat4::from_scale_rotation_translation(scale, q, self.offset(i) + pos);
            globals.push(m);
            out.joints.push(m.w_axis.truncate());
            out.matrices
                .push(m * Mat4::from_translation(-Vec3::from(b.pivot)));
        }
        out
    }
}
impl Key {
    pub fn quaternion(&self) -> Quat {
        let [x, y, z] = self.rotation.map(f32::to_radians);
        Quat::from_euler(EulerRot::XYZ, x, y, z).normalize()
    }
}
impl Track {
    pub fn sample(&self, t: f32) -> (Vec3, Quat, Vec3) {
        let at = self.keys.partition_point(|k| k.time <= t);
        let a = &self.keys[at.saturating_sub(1)];
        let b = &self.keys[at.min(self.keys.len() - 1)];
        let u = if a.time == b.time {
            0.
        } else {
            (t - a.time) / (b.time - a.time)
        };
        (
            Vec3::from(a.translation).lerp(b.translation.into(), u),
            a.quaternion().slerp(b.quaternion(), u).normalize(),
            Vec3::from(a.scale).lerp(b.scale.into(), u),
        )
    }
}

pub use jian_widgets::scene3d::VertexWeights;
fn smooth(t: f32) -> f32 {
    let u = t.clamp(0., 1.);
    u * u * (3. - 2. * u)
}
impl Skin {
    pub fn validate(&self, rig: &Rig) -> Result<(), String> {
        let count = rig.bones.len();
        if self.bone >= count
            || self.blend.len() > 16
            || self.chain.len() > 64
            || self.chain.len() == 1
            || self.chain.iter().any(|i| *i >= count)
        {
            return Err("invalid skin indices or influence count".into());
        }
        for w in self.chain.windows(2) {
            if rig.bones[w[1]].parent != Some(w[0])
                || Vec3::from(rig.bones[w[0]].pivot).distance_squared(rig.bones[w[1]].pivot.into())
                    < 1e-6
            {
                return Err("expected a connected, nonzero-length joint chain".into());
            }
        }
        for a in &self.blend {
            if !(0.0..=1.0).contains(&a.strength)
                || a.bone >= count
                || !finite(a.from, 8192.)
                || !finite(a.to, 8192.)
                || Vec3::from(a.from).distance_squared(a.to.into()) < 1e-6
                || a.mask.is_some_and(|m| {
                    !finite([m[0], m[1], m[2]], 8192.)
                        || !m[3..].iter().all(|r| (0.001..=8192.).contains(r))
                })
            {
                return Err("invalid skin falloff or bone".into());
            }
        }
        Ok(())
    }
    pub fn rigid(&self) -> bool {
        self.blend.is_empty() && self.chain.is_empty()
    }
    pub fn weights(&self, rig: &Rig, point: Vec3) -> VertexWeights {
        let mut out = VertexWeights::single(self.bone as u8);
        let mut best = f32::INFINITY;
        for nodes in self.chain.windows(2) {
            let a = Vec3::from(rig.bones[nodes[0]].pivot);
            let line = Vec3::from(rig.bones[nodes[1]].pivot) - a;
            let u = ((point - a).dot(line) / line.length_squared()).clamp(0., 1.);
            let dist = point.distance_squared(a + u * line);
            if dist < best {
                best = dist;
                out = VertexWeights::single(nodes[0] as u8);
                out.push(nodes[1] as u8, u);
            }
        }
        for influence in &self.blend {
            let a = Vec3::from(influence.from);
            let d = Vec3::from(influence.to) - a;
            let mut w = smooth((point - a).dot(d) / d.length_squared());
            if let Some([x, y, z, rx, ry, rz]) = influence.mask {
                w *= 1.
                    - smooth(
                        (((point - Vec3::new(x, y, z)) / Vec3::new(rx, ry, rz)).length() - 0.54)
                            / 0.46,
                    );
            }
            out.push(influence.bone as u8, w * influence.strength)
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model3d::Model3d;
    use serde_json::json;

    fn sample() -> Model3d {
        Model3d::parse(&json!({
            "parts":[{"id":"chain","kind":"box","skin":{"bone":0,"chain":[0,1]}}],
            "rig":{"playing":true,"bones":[{"name":"root","pivot":[2,0,0]},{"parent":0,"name":"tip","pivot":[4,0,0]}],
                   "clips":[{"name":"bend","duration":2,"tracks":[
                       {"bone":0,"keys":[{"time":0},{"time":2,"rotation":[0,0,90]}]},
                       {"bone":1,"keys":[{"time":0,"translation":[0,1,0]}]}
                   ]}]}
        }).to_string()).unwrap()
    }
    #[test]
    fn model3d_rig_parent_space_clocks_and_bind_weights() {
        let model = sample();
        let r = model.rig.as_ref().unwrap();
        let skin = model.parts[0].skin.as_ref().unwrap();
        assert_eq!(r.clock(2.5), 0.5);
        let pose = r.sample(0, 2.);
        assert!(pose.joints[1].distance(Vec3::new(1., 2., 0.)) < 0.00001);
        let at = Vec3::new(3., 0., 0.);
        let w = skin.weights(r, at);
        assert_eq!(w.weights, [0.5, 0.5, 0., 0.]);
        let pt = w.weighted(&pose.matrices).unwrap().transform_point3(at);
        assert!(pt.distance(Vec3::new(1.5, 1., 0.)) < 0.00001);
        assert_eq!(
            model,
            Model3d::parse(&model.encode().unwrap()[6..]).unwrap()
        );
    }
    #[test]
    fn model3d_rejects_bad_rigs() {
        let mut m = sample();
        m.rig.as_mut().unwrap().bones[1].parent = Some(1);
        assert!(m.validate().is_err());
        let mut m = sample();
        m.parts[0].skin.as_mut().unwrap().bone = 2;
        assert!(m.validate().is_err());
        let mut m = sample();
        m.rig.as_mut().unwrap().clips[0].tracks[0].keys[1].time = 0.;
        assert!(m.validate().is_err());
        let mut m = sample();
        m.rig = None;
        assert!(m.validate().is_err());
        assert!(!Model3d::default().encode().unwrap().contains("rig"));
    }
    #[test]
    fn model3d_mask_fade_preserves_four_normalized_influences() {
        let mut m = sample();
        let r = m.rig.as_mut().unwrap();
        let mut skin = Skin {
            bone: 0,
            blend: vec![],
            chain: vec![],
        };
        for i in 2..10 {
            r.bones.push(Bone {
                name: format!("joint{i}"),
                parent: Some(0),
                pivot: [0.; 3],
            });
            skin.blend.push(Influence {
                strength: 1.,
                bone: i,
                from: [-1., 0., 0.],
                to: [1., 0., 0.],
                mask: Some([0., 0., 0., 2., 2., 2.]),
            });
        }
        assert!(skin.validate(r).is_ok());
        let w = skin.weights(r, Vec3::ZERO);
        assert!((w.weights.iter().sum::<f32>() - 1.).abs() < 1e-6);
        assert_eq!(skin.weights(r, Vec3::splat(10.)).weights, [1., 0., 0., 0.]);
    }
}
