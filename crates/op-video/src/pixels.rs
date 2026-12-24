//! Turn a decoded 4:2:0 picture into upright RGBA pixels.

use crate::recording::{ColorSpace, Rotation};
use rusty_h264_common::YuvFrame;
use std::sync::Arc;

pub(crate) struct Pixels {
    pub width: u32,
    pub height: u32,
    pub rgba: Arc<[u8]>,
}

/// Fixed-point factors with 16 fractional bits.
struct Matrix {
    luma: i32,
    black: i32,
    red_v: i32,
    green_u: i32,
    green_v: i32,
    blue_u: i32,
}

impl Matrix {
    fn new(color: ColorSpace) -> Self {
        let (kr, kb) = if color.bt709 {
            (0.2126, 0.0722)
        } else {
            (0.299, 0.114)
        };
        let kg = 1.0 - kr - kb;
        let (luma, chroma, black) = if color.full_range {
            (1.0, 1.0, 0)
        } else {
            (255.0 / 219.0, 255.0 / 224.0, 16)
        };
        let fixed = |value: f64| (value * 65536.0).round() as i32;
        Self {
            luma: fixed(luma),
            black,
            red_v: fixed(2.0 * (1.0 - kr) * chroma),
            green_u: fixed(-2.0 * kb * (1.0 - kb) / kg * chroma),
            green_v: fixed(-2.0 * kr * (1.0 - kr) / kg * chroma),
            blue_u: fixed(2.0 * (1.0 - kb) * chroma),
        }
    }

    /// Convert one line. A plain loop over equally long lines, which becomes
    /// vector code unless arithmetic is checked for overflow.
    fn convert(&self, luma: &[u8], u: &[u8], v: &[u8], out: &mut [u8]) {
        let channel = |value: i32| (value >> 16).clamp(0, 255) as u8;
        let chroma = u.iter().zip(v);
        for ((pixel, luma), (u, v)) in out.chunks_exact_mut(4).zip(luma).zip(chroma) {
            let luma = (i32::from(*luma) - self.black) * self.luma + 0x8000;
            let cb = i32::from(*u) - 128;
            let cr = i32::from(*v) - 128;
            pixel[0] = channel(luma + self.red_v * cr);
            pixel[1] = channel(luma + self.green_u * cb + self.green_v * cr);
            pixel[2] = channel(luma + self.blue_u * cb);
            pixel[3] = 255;
        }
    }
}

/// How many stored pixels become one along each axis so that neither edge
/// exceeds `max_edge`.
fn reduction(frame: &YuvFrame, max_edge: u32) -> usize {
    frame
        .width
        .max(frame.height)
        .div_ceil(max_edge.max(1) as usize)
        .max(1)
}

pub(crate) fn to_rgba(
    frame: &YuvFrame,
    color: ColorSpace,
    rotation: Rotation,
    max_edge: u32,
) -> Pixels {
    let step = reduction(frame, max_edge);
    let (columns, rows) = ((frame.width / step).max(1), (frame.height / step).max(1));
    let mut lines = Lines::new(frame, Matrix::new(color), step, columns);
    let mut rgba: Arc<[u8]> = std::iter::repeat_n(255, columns * rows * 4).collect();
    let out = Arc::get_mut(&mut rgba).expect("nothing else holds new pixels");
    // Where the pixel after (x, y) lands: start, then the move per column and
    // per row, all in pixels of the upright picture.
    let (width, height, origin, across, down) = match rotation {
        Rotation::None => {
            for (y, line) in out.chunks_exact_mut(columns * 4).enumerate() {
                lines.convert(y, line);
            }
            return Pixels {
                width: columns as u32,
                height: rows as u32,
                rgba,
            };
        }
        Rotation::Half => (columns, rows, columns * rows - 1, -1, -(columns as isize)),
        Rotation::Quarter => (rows, columns, rows - 1, rows as isize, -1),
        Rotation::ThreeQuarter => (rows, columns, (columns - 1) * rows, -(rows as isize), 1),
    };
    // A few lines at a time, so that turned pixels land next to each other.
    let mut block = vec![0_u8; columns * 4 * TURNED_LINES];
    for top in (0..rows).step_by(TURNED_LINES) {
        let count = TURNED_LINES.min(rows - top);
        for (row, line) in block.chunks_exact_mut(columns * 4).take(count).enumerate() {
            lines.convert(top + row, line);
        }
        for x in 0..columns {
            let mut target = origin as isize + across * x as isize + down * top as isize;
            for line in block.chunks_exact(columns * 4).take(count) {
                out[target as usize * 4..][..4].copy_from_slice(&line[x * 4..][..4]);
                target += down;
            }
        }
    }
    Pixels {
        width: width as u32,
        height: height as u32,
        rgba,
    }
}

const TURNED_LINES: usize = 16;

/// Converts one line at a time in the orientation the picture is stored in.
struct Lines<'a> {
    frame: &'a YuvFrame,
    matrix: Matrix,
    step: usize,
    luma: Vec<u8>,
    u: Vec<u8>,
    v: Vec<u8>,
}

impl<'a> Lines<'a> {
    fn new(frame: &'a YuvFrame, matrix: Matrix, step: usize, columns: usize) -> Self {
        Self {
            frame,
            matrix,
            step,
            luma: vec![0; columns],
            u: vec![0; columns],
            v: vec![0; columns],
        }
    }

    fn convert(&mut self, y: usize, out: &mut [u8]) {
        let Self { frame, step, .. } = *self;
        if step == 1 {
            let columns = self.luma.len();
            (self.luma).copy_from_slice(&frame.y[y * frame.width..][..columns]);
        } else {
            average_row(frame, y * step, step, &mut self.luma);
        }
        let chroma_width = frame.width / 2;
        let chroma_row = (y * step / 2).min((frame.height / 2).saturating_sub(1)) * chroma_width;
        for (plane, line) in [(&frame.u, &mut self.u), (&frame.v, &mut self.v)] {
            let plane = &plane[chroma_row..][..chroma_width];
            if step == 1 {
                for (pair, value) in line.chunks_exact_mut(2).zip(plane) {
                    pair[0] = *value;
                    pair[1] = *value;
                }
                if let (true, Some(last)) = (line.len() % 2 == 1, plane.last()) {
                    line[plane.len() * 2..].fill(*last);
                }
            } else {
                for (x, out) in line.iter_mut().enumerate() {
                    *out = plane[(x * step / 2).min(chroma_width.saturating_sub(1))];
                }
            }
        }
        self.matrix.convert(&self.luma, &self.u, &self.v, out);
    }
}

/// A quick small copy of a picture, taking one pixel out of several.
pub(crate) fn shrink(frame: &YuvFrame, max_edge: u32) -> YuvFrame {
    let step = reduction(frame, max_edge);
    let (columns, rows) = (frame.width / step / 2, frame.height / step / 2);
    let take = |plane: &[u8], stride: usize, columns: usize, rows: usize| {
        let mut small = Vec::with_capacity(columns * rows);
        for line in plane.chunks_exact(stride.max(1)).step_by(step).take(rows) {
            small.extend(line.iter().step_by(step).take(columns));
        }
        small
    };
    YuvFrame {
        width: columns * 2,
        height: rows * 2,
        y: take(&frame.y, frame.width, columns * 2, rows * 2),
        u: take(&frame.u, frame.width / 2, columns, rows),
        v: take(&frame.v, frame.width / 2, columns, rows),
    }
}

fn average_row(frame: &YuvFrame, top: usize, step: usize, out: &mut [u8]) {
    let area = (step * step) as u32;
    for (x, out) in out.iter_mut().enumerate() {
        let sum: u32 = (top..top + step)
            .map(|y| {
                frame.y[y * frame.width + x * step..][..step]
                    .iter()
                    .map(|value| u32::from(*value))
                    .sum::<u32>()
            })
            .sum();
        *out = ((sum + area / 2) / area) as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIDEO_709: ColorSpace = ColorSpace {
        bt709: true,
        full_range: false,
    };

    fn flat(width: usize, height: usize, y: u8, u: u8, v: u8) -> YuvFrame {
        YuvFrame {
            width,
            height,
            y: vec![y; width * height],
            u: vec![u; width * height / 4],
            v: vec![v; width * height / 4],
        }
    }

    fn first_pixel(frame: &YuvFrame, color: ColorSpace) -> [u8; 4] {
        to_rgba(frame, color, Rotation::None, 4096).rgba[..4]
            .try_into()
            .unwrap()
    }

    #[test]
    fn video_levels_reach_full_black_white_and_red() {
        assert_eq!(
            first_pixel(&flat(2, 2, 16, 128, 128), VIDEO_709),
            [0, 0, 0, 255]
        );
        assert_eq!(
            first_pixel(&flat(2, 2, 235, 128, 128), VIDEO_709),
            [255, 255, 255, 255]
        );
        let [r, g, b, _] = first_pixel(&flat(2, 2, 63, 102, 240), VIDEO_709);
        assert!(r >= 253 && g <= 2 && b <= 2, "{r} {g} {b}");
    }

    #[test]
    fn full_range_grey_is_untouched() {
        let color = ColorSpace {
            bt709: false,
            full_range: true,
        };
        assert_eq!(
            first_pixel(&flat(2, 2, 77, 128, 128), color),
            [77, 77, 77, 255]
        );
    }

    #[test]
    fn rotation_moves_the_marked_corner() {
        // A 4x2 picture whose top-left pixel is white.
        let mut frame = flat(4, 2, 16, 128, 128);
        frame.y[0] = 235;
        let white_at = |rotation| {
            let pixels = to_rgba(&frame, VIDEO_709, rotation, 4096);
            let index = pixels.rgba.chunks(4).position(|p| p[0] == 255).unwrap() as u32;
            (
                (pixels.width, pixels.height),
                (index % pixels.width, index / pixels.width),
            )
        };
        assert_eq!(white_at(Rotation::None), ((4, 2), (0, 0)));
        assert_eq!(white_at(Rotation::Quarter), ((2, 4), (1, 0)));
        assert_eq!(white_at(Rotation::Half), ((4, 2), (3, 1)));
        assert_eq!(white_at(Rotation::ThreeQuarter), ((2, 4), (0, 3)));
    }

    #[test]
    fn large_pictures_shrink_by_whole_steps() {
        let pixels = to_rgba(&flat(8, 4, 235, 128, 128), VIDEO_709, Rotation::None, 4);
        assert_eq!((pixels.width, pixels.height), (4, 2));
        assert!(pixels.rgba.iter().all(|value| *value == 255));
    }

    #[test]
    fn turning_keeps_every_pixel_of_a_picture_larger_than_one_block() {
        let (width, height) = (38, 50);
        let mut frame = flat(width, height, 0, 128, 128);
        for (index, luma) in frame.y.iter_mut().enumerate() {
            *luma = (index * 7 % 219 + 16) as u8;
        }
        let upright = to_rgba(&frame, VIDEO_709, Rotation::None, 4096);
        let turned = to_rgba(&frame, VIDEO_709, Rotation::Quarter, 4096);
        for y in 0..height {
            for x in 0..width {
                let from = &upright.rgba[(y * width + x) * 4..][..4];
                let to = &turned.rgba[(x * height + height - 1 - y) * 4..][..4];
                assert_eq!(from, to, "{x} {y}");
            }
        }
    }

    #[test]
    fn a_shrunk_picture_keeps_its_shape_and_colours() {
        let mut frame = flat(1920, 1080, 63, 102, 240);
        frame.y[0] = 235;
        let small = shrink(&frame, 480);
        assert_eq!((small.width, small.height), (480, 270));
        assert_eq!(small.y.len(), 480 * 270);
        assert_eq!((small.u.len(), small.v.len()), (240 * 135, 240 * 135));
        assert_eq!(
            (small.y[0], small.y[1], small.u[5], small.v[5]),
            (235, 63, 102, 240)
        );
    }
}
