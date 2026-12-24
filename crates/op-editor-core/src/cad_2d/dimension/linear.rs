//! Shared definition points for DXF and the native dimension overlay.
//! Only unambiguous drawing landmarks become references on import.
use super::*;
use crate::cad_2d::Shape;
use std::collections::HashMap;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(super) struct Format {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub angle: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
}
impl Format {
    pub fn empty(&self) -> bool {
        self.angle.is_none() && self.template.is_none()
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Linear {
    pub a: Point,
    pub b: Point,
    pub placement: Point,
    // No fixed axis for aligned measurements.
    pub angle: Option<f64>,
    pub template: Option<String>,
}
impl Linear {
    pub fn axis(&self) -> Option<Point> {
        self.angle
            .map(Point::from_angle)
            .or_else(|| (self.b - self.a).try_normalize())
    }
    pub fn draw(&self) -> Option<Annotation> {
        let mut result = Annotation::default();
        result.linear(self.a, self.b, self.axis()?, self.placement)?;
        result.customize(self.template.as_deref());
        Some(result)
    }
}

#[derive(Default)]
pub(crate) struct Landmarks(HashMap<(i64, i64), Option<Target>>);

fn key(p: Point) -> (i64, i64) {
    ((p.x * 1e6).round() as i64, (p.y * 1e6).round() as i64)
}
impl Landmarks {
    pub fn record(&mut self, id: &str, shape: &Shape) {
        for (index, e) in shape.edges().into_iter().enumerate() {
            let edge = Edge {
                id: id.into(),
                index,
                kind: tag(e),
            };
            let mut add = |p: Point, t: Target| {
                if p.abs().max_element() > 1e11 {
                    return;
                }
                self.0
                    .entry(key(p))
                    .and_modify(|entry| {
                        if let Some(previous) = entry {
                            let owner = match previous {
                                Target::On(x, _) | Target::Center(x) => &x.id,
                                _ => return,
                            };
                            if owner != id {
                                *entry = None;
                            }
                        }
                    })
                    .or_insert(Some(t));
            };
            if let Entity::Circle { center, .. } = e.carrier() {
                add(center, Target::Center(edge.clone()));
            }
            if !matches!(e, Entity::Circle { .. }) {
                for t in [0., 0.5, 1.] {
                    add(at(e, t), Target::On(edge.clone(), t));
                }
            }
        }
    }

    pub fn node(&self, linear: &Linear, board: &Board) -> Result<PenNode> {
        let sources = [linear.a, linear.b].map(|p| {
            self.0
                .get(&key(p))
                .cloned()
                .flatten()
                .unwrap_or(Target::Fixed(p.to_array()))
        });
        Definition {
            kind: if linear.angle.is_some() {
                Horizontal
            } else {
                Aligned
            },
            sources: sources.into(),
            placement: linear.placement.to_array(),
            origin: Some(linear.a.to_array()),
            format: Format {
                angle: linear.angle,
                template: linear.template.clone(),
            },
        }
        .node(board)
    }
}
