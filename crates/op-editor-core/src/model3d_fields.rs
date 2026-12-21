//! Property inputs shared by the two editor hosts. A field can only write to
//! the active 3D part or its own camera, never to the outer 2D rectangle.
use super::{EditorState, Model3d};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field3d {
    Name,
    Color,
    Position(usize),
    Size(usize),
    Rotation(usize),
    Orbit,
    Tilt,
    Fov,
    FillLight,
    Zoom,
    Light,
    Metallic,
    Roughness,
    Specular,
    Clearcoat,
    CoatRoughness,
    Sheen,
    SheenRoughness,
    Anisotropy,
    Opacity,
    Openwork,
    Emission,
    TileSize,
    Bump,
    Smooth,
    Depth,
    Thickness,
}
impl Field3d {
    pub fn is_view(self) -> bool {
        matches!(
            self,
            Self::Orbit | Self::Tilt | Self::Zoom | Self::Light | Self::Fov | Self::FillLight
        )
    }
    pub fn seed(self, m: &Model3d) -> String {
        let p = &m.parts[m.active];
        match self {
            Self::Color => p.color.clone(),
            Self::Name => p.id.clone(),
            Self::Opacity => (p.opacity * 100.).to_string(),
            Self::Openwork => (p.openwork * 100.).to_string(),
            Self::Metallic => p.metallic.to_string(),
            Self::Roughness => p.roughness.to_string(),
            Self::Specular => p.specular.to_string(),
            Self::Clearcoat => p.clearcoat.to_string(),
            Self::CoatRoughness => p.coat_roughness.to_string(),
            Self::Sheen => p.sheen.to_string(),
            Self::SheenRoughness => p.sheen_roughness.to_string(),
            Self::Anisotropy => p.anisotropy.to_string(),
            Self::Emission => p.emission.to_string(),
            Self::TileSize => p.tile_size.to_string(),
            Self::Bump => p.bump.to_string(),
            Self::Depth | Self::Thickness => p
                .surface
                .as_ref()
                .and_then(|s| s.sculpt)
                .map(|(_, d, t)| if self == Self::Depth { d } else { t })
                .unwrap_or(1.)
                .to_string(),
            Self::Smooth => p.smooth.to_string(),
            Self::Position(i) => p.at.get(i).map(ToString::to_string).unwrap_or_default(),
            Self::Size(i) => p.size.get(i).map(ToString::to_string).unwrap_or_default(),
            Self::Rotation(i) => p.rotate.get(i).map(ToString::to_string).unwrap_or_default(),
            Self::Fov => m.fov.to_string(),
            Self::FillLight => m.fill_light.to_string(),
            Self::Orbit => m.yaw.to_string(),
            Self::Tilt => m.pitch.to_string(),
            Self::Light => m.light.to_string(),
            Self::Zoom => (m.zoom * 100.).to_string(),
        }
    }
}

impl EditorState {
    pub fn edit_stage_field(&mut self, field: Field3d, value: &str) -> bool {
        let Some(mut m) = self.stage_spec() else {
            return false;
        };
        let id = self.selection.anchor.clone();
        if !self.model_editable(&id) || (m.parts[m.active].locked && !field.is_view()) {
            return false;
        }
        let input = value.trim();
        if input == field.seed(&m) {
            return false;
        }
        let p = &mut m.parts[m.active];
        match field {
            Field3d::Name => p.id = input.to_owned(),
            Field3d::Color => {
                p.color = format!("#{}", input.trim_start_matches('#').to_ascii_uppercase())
            }
            _ => {
                let Ok(v) = input.parse::<f32>() else {
                    return false;
                };
                if !v.is_finite() {
                    return false;
                }
                match field {
                    Field3d::Position(i) if i < 3 => p.at[i] = v,
                    Field3d::Size(i) if i < 3 => p.size[i] = v,
                    Field3d::Rotation(i) if i < 3 => p.rotate[i] = v,
                    Field3d::Orbit => {
                        m.yaw = v;
                        m.spin = false;
                    }
                    Field3d::Fov => m.fov = v,
                    Field3d::FillLight => m.fill_light = v,
                    Field3d::Tilt => m.pitch = v,
                    Field3d::Zoom => m.zoom = v / 100.,
                    Field3d::Light => m.light = v,
                    Field3d::Opacity => p.opacity = v / 100.,
                    Field3d::Openwork => p.openwork = v / 100.,
                    Field3d::Metallic => p.metallic = v,
                    Field3d::Roughness => p.roughness = v,
                    Field3d::Specular => p.specular = v,
                    Field3d::Clearcoat => p.clearcoat = v,
                    Field3d::CoatRoughness => p.coat_roughness = v,
                    Field3d::Sheen => p.sheen = v,
                    Field3d::SheenRoughness => p.sheen_roughness = v,
                    Field3d::Anisotropy => p.anisotropy = v,
                    Field3d::Emission => p.emission = v,
                    Field3d::TileSize => p.tile_size = v,
                    Field3d::Bump => p.bump = v,
                    Field3d::Depth | Field3d::Thickness => {
                        let Some(s) = p
                            .surface
                            .as_ref()
                            .and_then(|s| s.adjust(field == Field3d::Depth, v))
                        else {
                            return false;
                        };
                        p.surface = Some(s);
                    }
                    Field3d::Smooth => p.smooth = v,
                    _ => return false,
                }
            }
        }
        self.set_model_3d(&id, &m)
    }
}
