use super::*;

const SAMPLES: usize = 32;
const ARROW_LENGTH: f32 = 10.;
const LEAD_IN: f32 = 10.;

#[derive(Clone)]
pub(super) struct Curve {
    pub(super) points: Vec<Point2D>,
    pub end: Point2D,
    pub middle: Point2D,
    pub(super) axis: Point2D,
}

pub(super) fn center(rect: Rect) -> Point2D {
    Point2D::new(
        rect.origin.x + rect.size.x * 0.5,
        rect.origin.y + rect.size.y * 0.5,
    )
}

fn offset(point: Point2D, axis: Point2D, along: f32, across: f32) -> Point2D {
    Point2D::new(
        point.x + axis.x * along - axis.y * across,
        point.y + axis.y * along + axis.x * across,
    )
}

fn mix(start: Point2D, end: Point2D, amount: f32) -> Point2D {
    Point2D::new(
        start.x + (end.x - start.x) * amount,
        start.y + (end.y - start.y) * amount,
    )
}

fn distance(start: Point2D, end: Point2D) -> f32 {
    (end.x - start.x).hypot(end.y - start.y)
}

fn direction(start: Point2D, end: Point2D) -> Point2D {
    let length = distance(start, end).max(0.001);
    Point2D::new((end.x - start.x) / length, (end.y - start.y) / length)
}

fn project(pair: &[Point2D], point: Point2D) -> (f32, f32) {
    let (start, end) = (pair[0], pair[1]);
    let dx = end.x - start.x;
    let dy = end.y - start.y;
    let projection =
        ((point.x - start.x) * dx + (point.y - start.y) * dy) / (dx * dx + dy * dy).max(0.001);
    let fraction = projection.clamp(0., 1.);
    (distance(point, mix(start, end, fraction)), fraction)
}

fn segment_distance(pair: &[Point2D], point: Point2D) -> f32 {
    project(pair, point).0
}

pub(super) fn at(points: &[Point2D], fraction: f32) -> Point2D {
    let mut remaining = points
        .windows(2)
        .map(|pair| distance(pair[0], pair[1]))
        .sum::<f32>()
        * fraction;
    for pair in points.windows(2) {
        let length = distance(pair[0], pair[1]);
        if remaining <= length && length > 0. {
            return mix(pair[0], pair[1], remaining / length);
        }
        remaining -= length;
    }
    points[points.len() - 1]
}

fn arrow_run(span: f32) -> f32 {
    (ARROW_LENGTH + LEAD_IN).min(span * 0.5)
}

fn cubic(
    points: &mut Vec<Point2D>,
    start: Point2D,
    first: Point2D,
    last: Point2D,
    end: Point2D,
    tip: Option<Point2D>,
) {
    let samples = SAMPLES - usize::from(tip.is_some());
    for index in 1..samples {
        let fraction = index as f32 / samples as f32;
        let between = mix(first, last, fraction);
        points.push(mix(
            mix(mix(start, first, fraction), between, fraction),
            mix(between, mix(last, end, fraction), fraction),
            fraction,
        ));
    }
    points.push(end);
    points.extend(tip);
}

impl Curve {
    pub(super) fn snap_fraction(&self, point: Point2D) -> Option<f32> {
        let mut length = 0.;
        let mut closest = 10.;
        let mut along = None;
        for pair in self.points.windows(2) {
            let span = distance(pair[0], pair[1]);
            let (gap, fraction) = project(pair, point);
            if gap <= closest {
                closest = gap;
                along = Some(length + span * fraction);
            }
            length += span;
        }
        let along = along?;
        if length <= 0. {
            return None;
        }
        Some(if (along - length * 0.5).abs() <= 5. {
            0.5
        } else {
            along / length
        })
    }

    pub fn between(source: Rect, target: Rect) -> Option<Self> {
        let from = center(source);
        let to = center(target);
        let dx = to.x - from.x;
        let dy = to.y - from.y;
        let horizontal = dx.abs() - (source.size.x + target.size.x) * 0.5;
        let vertical = dy.abs() - (source.size.y + target.size.y) * 0.5;
        let (axis, tail, tip, gap) = if horizontal >= vertical {
            (
                Point2D::new(dx.signum(), 0.),
                source.size.x * 0.5,
                target.size.x * 0.5,
                horizontal,
            )
        } else {
            (
                Point2D::new(0., dy.signum()),
                source.size.y * 0.5,
                target.size.y * 0.5,
                vertical,
            )
        };
        if gap < 6. || !gap.is_finite() {
            return None;
        }
        let start = offset(from, axis, tail, 0.);
        let end = offset(to, axis, -tip, 0.);
        let middle = mix(start, end, 0.5);
        let mut points = vec![start];
        if (start.x - end.x).abs() > 0.1 && (start.y - end.y).abs() > 0.1 {
            let run = arrow_run(gap);
            let join = offset(end, axis, -run, 0.);
            let bend = (gap * 0.52).clamp(12., 240.).min(gap * 0.8);
            let first = offset(start, axis, bend, 0.);
            let last = offset(end, axis, -bend, 0.);
            cubic(&mut points, start, first, last, join, Some(end));
        } else {
            points.push(end);
        }
        Some(Self {
            points,
            end,
            middle,
            axis,
        })
    }

    pub(super) fn through(
        knots: &[Point2D],
        departure: Point2D,
        arrival: Point2D,
        arrow: bool,
    ) -> Self {
        let mut points = Vec::with_capacity((knots.len() - 1) * SAMPLES + 1);
        points.push(knots[0]);
        let tangent = |index: usize| {
            if index == 0 {
                return departure;
            }
            if index + 1 == knots.len() {
                return arrival;
            }
            let incoming = direction(knots[index], knots[index - 1]);
            let outgoing = direction(knots[index], knots[index + 1]);
            direction(incoming, outgoing)
        };
        for (index, pair) in knots.windows(2).enumerate() {
            let start = pair[0];
            let tip = (arrow && index + 2 == knots.len()).then_some(pair[1]);
            let end = match tip {
                Some(point) => offset(point, arrival, -arrow_run(distance(start, point)), 0.),
                None => pair[1],
            };
            let span = distance(start, end);
            let handle = |axis: Point2D| {
                let along = (end.x - start.x) * axis.x + (end.y - start.y) * axis.y;
                (span * 0.38)
                    .min(along.abs() * 0.62 + span * 0.09)
                    .min(240.)
            };
            let from = tangent(index);
            let to = tangent(index + 1);
            cubic(
                &mut points,
                start,
                offset(start, from, handle(from), 0.),
                offset(end, to, -handle(to), 0.),
                end,
                tip,
            );
        }
        Self {
            middle: at(&points, 0.5),
            points,
            end: knots[knots.len() - 1],
            axis: arrival,
        }
    }

    pub(super) fn waypoints(&self, count: usize) -> Vec<Point2D> {
        self.points
            .iter()
            .step_by(SAMPLES)
            .skip(1)
            .take(count)
            .copied()
            .collect()
    }

    pub(super) fn insertion_index(&self, point: Point2D) -> usize {
        self.points
            .windows(2)
            .enumerate()
            .min_by(|(_, left), (_, right)| {
                segment_distance(left, point).total_cmp(&segment_distance(right, point))
            })
            .map_or(0, |(index, _)| index / SAMPLES)
    }

    pub fn hit(&self, point: Point2D) -> bool {
        self.points
            .windows(2)
            .any(|pair| segment_distance(pair, point) <= 6.)
    }

    pub fn paint(&self, cx: &mut PaintCx<'_>, color: Color, style: FlowStyle, selected: bool) {
        let width = if selected { 3.0 } else { 2.0 };
        let mut phase = 0.0_f32;
        let last = self.points.len() - 2;
        let length = (distance(self.points[last], self.end) * 0.5).clamp(3., ARROW_LENGTH);
        for (index, pair) in self.points.windows(2).enumerate() {
            let landing = style.arrow && index == last;
            let end = if landing {
                offset(self.end, self.axis, 0.75 - length, 0.)
            } else {
                pair[1]
            };
            if !style.dashed || landing {
                cx.backend.stroke_line(pair[0], end, color, width);
                continue;
            }
            let len = distance(pair[0], pair[1]);
            let mut pos = 0.;
            while pos < len && len < 100000. {
                let step = if phase < 7. { 7. - phase } else { 12. - phase };
                let next = (pos + step).min(len);
                if next <= pos {
                    break;
                }
                if phase < 7. {
                    cx.backend.stroke_line(
                        mix(pair[0], pair[1], pos / len),
                        mix(pair[0], pair[1], next / len),
                        color,
                        width,
                    );
                }
                phase = (phase + (next - pos)) % 12.;
                if 12. - phase < 0.01 {
                    phase = 0.;
                } else if (phase - 7.).abs() < 0.01 {
                    phase = 7.;
                }
                pos = next;
            }
        }
        let start = self.points[0];
        cx.backend.fill_oval(square(start, 5.), Color::WHITE);
        cx.backend.fill_oval(square(start, 4.), color);
        if style.arrow {
            cx.backend.fill_polygon(
                &[
                    self.end,
                    offset(self.end, self.axis, -length, -length * 0.5),
                    offset(self.end, self.axis, -length, length * 0.5),
                ],
                color,
            );
        } else {
            cx.backend.fill_oval(square(self.end, 4.), color);
        }
        if selected {
            cx.backend.fill_oval(square(self.end, 7.), color);
            cx.backend.fill_oval(square(self.end, 4.), Color::WHITE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn automatic_arrows_reserve_a_straight_landing_inside_the_gap() {
        for gap in [6., 18., 200.] {
            let source = Rect::xywh(0., 0., 100., 100.);
            let target = Rect::xywh(100. + gap, 80., 100., 100.);
            let curve = Curve::between(source, target).unwrap();
            let join = curve.points[curve.points.len() - 2];
            assert_eq!(curve.end, Point2D::new(100. + gap, 130.));
            assert_eq!(join.y, curve.end.y);
            assert_eq!(curve.end.x - join.x, (gap * 0.5).min(20.));
            assert!(curve
                .points
                .iter()
                .all(|point| point.x >= 100. && point.x <= curve.end.x));
        }
    }
}
