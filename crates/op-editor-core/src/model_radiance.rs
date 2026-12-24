//! vr1 adds a fixed-size ring of view samples to a vc1 surface.
//! Each azimuth contains one unpremultiplied display RGBA per vertex.
//! Here alpha measures confidence, not geometric coverage.
use super::{painted, Arc, Mesh3d};
use base64::{engine::general_purpose::STANDARD, Engine};

const VIEWS: usize = 12;
const LIMIT: usize = 16 + painted::LIMIT + 65536 * VIEWS * 4;
#[derive(Debug)]
pub(super) struct Capture {
    pitch: f32,
    light: f32,
    fill: f32,
    pub(super) bytes: Arc<[u8]>,
}

pub(super) fn decode(data: &str) -> Result<(Mesh3d, Capture), &'static str> {
    const BAD: &str = "invalid directional surface";
    if data.len() > LIMIT * 2 {
        return Err(BAD);
    }
    let compressed = STANDARD.decode(data).map_err(|_| BAD)?;
    let bytes = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&compressed, LIMIT)
        .map_err(|_| BAD)?;
    let header: &[u8; 16] = bytes.first_chunk().ok_or(BAD)?;
    let n = u32::from_le_bytes(header[0..4].try_into().unwrap()) as usize;
    if n > painted::LIMIT || n + 16 > bytes.len() {
        return Err(BAD);
    }
    let float = |i: usize| f32::from_le_bytes(header[i..i + 4].try_into().unwrap());
    let (pitch, light, fill) = (float(4), float(8), float(12));
    let mesh = painted::decode(&bytes[16..16 + n])?;
    let samples = &bytes[16 + n..];
    if samples.len() != mesh.positions().len() * VIEWS * 4
        || !(-90.0..=90.).contains(&pitch)
        || !light.is_finite()
        || !(0.0..=1.).contains(&fill)
    {
        return Err(BAD);
    }
    Ok((
        mesh,
        Capture {
            pitch,
            light,
            fill,
            bytes: samples.into(),
        },
    ))
}
impl Capture {
    pub(super) fn blend(
        &self,
        yaw: f32,
        pitch: f32,
        light: f32,
        fill: f32,
    ) -> Option<(usize, f32, u8)> {
        if ![yaw, pitch, light, fill].iter().all(|n| n.is_finite()) {
            return None;
        }
        let delta = ((light - self.light + 180.).rem_euclid(360.) - 180.).abs();
        let fade = ((pitch - self.pitch).abs() / 16.)
            .max(delta / 32.)
            .max((fill - self.fill).abs() / 0.25);
        if fade >= 1. {
            return None;
        }
        let weight = ((1. - fade * fade * (3. - 2. * fade)) * 255.).round() as u8;
        let angle = yaw.rem_euclid(360.) / 30.;
        let i = angle.floor() as usize;
        let t = angle.fract();
        Some((i % VIEWS, t, weight))
    }

    pub(super) fn sample(
        &self,
        yaw: f32,
        pitch: f32,
        light: f32,
        fill: f32,
    ) -> Option<Vec<[u8; 4]>> {
        let (i, t, weight) = self.blend(yaw, pitch, light, fill)?;
        let stride = self.bytes.len() / VIEWS;
        let view = |i: usize| {
            let start = i % VIEWS * stride;
            self.bytes[start..start + stride].chunks_exact(4)
        };
        Some(
            view(i)
                .zip(view(i + 1))
                .map(|(a, b)| {
                    let wa = (1. - t) * (0.24 + 0.76 * f32::from(a[3]) / 255.);
                    let wb = t * (0.24 + 0.76 * f32::from(b[3]) / 255.);
                    let blend = |k: usize| {
                        ((wa * f32::from(a[k]) + wb * f32::from(b[k])) / (wa + wb)).round() as u8
                    };
                    [blend(0), blend(1), blend(2), weight]
                })
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn model3d_capture_wraps_and_relaxes_under_new_light() {
        let c = Capture {
            pitch: 10.,
            light: -50.,
            fill: 0.5,
            bytes: (0..12u8).flat_map(|i| [i * 20, 1, 5, 255]).collect(),
        };
        let sample = |a| c.sample(a, 10., -50., 0.5).unwrap()[0];
        assert_eq!(sample(-15.), [110, 1, 5, 255]);
        assert_eq!(sample(345.), sample(-15.));
        assert_eq!(sample(360.), sample(0.));
        assert_eq!(sample(30.), [20, 1, 5, 255]);
        assert!(c.sample(0., 30., -50., 0.5).is_none());
        assert!(c.sample(0., 10., 20., 0.5).is_none());
        assert!(c.sample(0., 10., -50., 0.9).is_none());
        assert!(c.sample(0., 10., -38., 0.5).unwrap()[0][3] < 255);
    }
    #[test]
    fn model3d_capture_checks_lengths_and_round_trips() {
        let source: painted::Painted = serde_json::from_str(r#"{"vertices":[[0,0,0],[0,0.5,0],[0.5,0,0]],"colors":[[0,0,0],[0,0,0],[0,0,0]],"faces":[[0,1,2]]}"#).unwrap();
        let base = source.encode().unwrap();
        let mut raw = vec![0u8; 16];
        raw[0..4].copy_from_slice(&(base.len() as u32).to_le_bytes());
        raw.extend(base);
        let packed = |v: &[u8]| STANDARD.encode(miniz_oxide::deflate::compress_to_vec_zlib(v, 4));
        assert!(decode(&packed(&raw)).is_err());
        raw.extend([23; 12 * 4 * 3]);
        let s = format!("\"vr1:{}\"", packed(&raw));
        let surface: super::super::Surface = serde_json::from_str(&s).unwrap();
        assert_eq!(
            surface.sampled_radiance(0., 0., 0., 0.).unwrap(),
            [[23, 23, 23, 255]; 3]
        );
        let a = surface
            .viewport_radiance(&surface.mesh, 345., 0., 0., 0.)
            .unwrap();
        let b = surface
            .viewport_radiance(&surface.mesh, 30., 0., 0., 0.)
            .unwrap();
        let a = a.radiance_views().unwrap();
        let b = b.radiance_views().unwrap();
        assert!(std::ptr::eq(a.samples(), b.samples()));
        assert_eq!(a.offsets(), [11 * 12, 0]);
        assert_eq!(a.blend(), [0.5, 1.]);
        assert_eq!(b.offsets(), [12, 24]);
        assert!(surface
            .viewport_radiance(&surface.mesh, 0., 20., 0., 0.)
            .is_none());
        assert_eq!(serde_json::to_string(&surface).unwrap(), s);
        raw[4..8].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(decode(&packed(&raw)).is_err());
        assert!(decode("invalid").is_err());
    }
}
