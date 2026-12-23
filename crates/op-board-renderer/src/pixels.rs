//! Small raster operations on opaque RGBA frames.

use op_render_export::Rgba8Frame;

/// Tall boards are cut to this many widths before they become a thumbnail.
const THUMB_MAX_RATIO: u32 = 2;

/// Shrinks a frame to `width`, keeping the top of a tall board.
pub fn thumbnail(frame: &Rgba8Frame, width: u32) -> Rgba8Frame {
    let rows = frame
        .height
        .min(frame.width.saturating_mul(THUMB_MAX_RATIO));
    let width = width.min(frame.width);
    resize(frame, rows, width, scaled(rows, width, frame.width))
}

/// Fits the frame into `size` on a plain background. A tall board shows its
/// top instead of becoming a thin strip.
pub fn contain(frame: &Rgba8Frame, size: (u32, u32), background: [u8; 3]) -> Rgba8Frame {
    let (width, height) = size;
    let rows = frame.height.min(scaled(3, frame.width, 4));
    let mut inner = (scaled(frame.width, height, rows), height);
    if inner.0 > width {
        inner = (width, scaled(rows, width, frame.width).min(height));
    }
    let content = resize(frame, rows, inner.0, inner.1);
    let [red, green, blue] = background;
    let mut pixels = [red, green, blue, 255].repeat(width as usize * height as usize);
    let left = ((width - inner.0) / 2) as usize;
    let top = ((height - inner.1) / 2) as usize;
    let stride = inner.0 as usize * 4;
    for (row, line) in content.pixels.chunks_exact(stride).enumerate() {
        let start = ((top + row) * width as usize + left) * 4;
        pixels[start..start + stride].copy_from_slice(line);
    }
    Rgba8Frame {
        width,
        height,
        pixels,
    }
}

fn scaled(value: u32, numerator: u32, denominator: u32) -> u32 {
    let result = u64::from(value) * u64::from(numerator) / u64::from(denominator.max(1));
    u32::try_from(result).unwrap_or(u32::MAX).max(1)
}

/// Averages the source pixels below each target pixel, using only the first
/// `rows` rows of the source.
fn resize(frame: &Rgba8Frame, rows: u32, width: u32, height: u32) -> Rgba8Frame {
    let span = |index: u32, target: u32, source: u32| {
        let start = u64::from(index) * u64::from(source) / u64::from(target);
        let end = (u64::from(index) + 1) * u64::from(source) / u64::from(target);
        start as usize..end.max(start + 1) as usize
    };
    let stride = frame.width as usize * 4;
    let mut pixels = Vec::with_capacity(width as usize * height as usize * 4);
    for y in 0..height {
        for x in 0..width {
            let columns = span(x, width, frame.width);
            let mut sum = [0u64; 3];
            let mut count = 0u64;
            for row in span(y, height, rows) {
                let line = &frame.pixels[row * stride..][columns.start * 4..columns.end * 4];
                for pixel in line.chunks_exact(4) {
                    for (total, part) in sum.iter_mut().zip(pixel) {
                        *total += u64::from(*part);
                    }
                    count += 1;
                }
            }
            pixels.extend(sum.map(|total| ((total + count / 2) / count) as u8));
            pixels.push(255);
        }
    }
    Rgba8Frame {
        width,
        height,
        pixels,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn halves(width: u32, height: u32) -> Rgba8Frame {
        let pixels = (0..height)
            .flat_map(|row| {
                let shade = if row < height / 2 { 0 } else { 200 };
                [shade, shade, shade, 255].repeat(width as usize)
            })
            .collect();
        Rgba8Frame {
            width,
            height,
            pixels,
        }
    }

    #[test]
    fn a_thumbnail_keeps_the_shape_of_a_board() {
        let small = thumbnail(&halves(1920, 1080), 640);
        assert_eq!((small.width, small.height), (640, 360));
        assert_eq!(small.pixels[0], 0);
        assert_eq!(small.pixels[small.pixels.len() - 4], 200);
        assert_eq!(small.pixels.len(), 640 * 360 * 4);
    }

    #[test]
    fn a_thumbnail_shows_the_top_of_a_tall_board() {
        let small = thumbnail(&halves(100, 1000), 640);
        assert_eq!((small.width, small.height), (100, 200));
        assert!(small.pixels.chunks_exact(4).all(|pixel| pixel[0] == 0));
    }

    #[test]
    fn the_social_image_is_filled_and_centred() {
        for (width, height) in [(1920, 1080), (300, 9000), (4000, 50), (1, 1)] {
            let social = contain(&halves(width, height), (1200, 630), [10, 20, 30]);
            assert_eq!((social.width, social.height), (1200, 630));
            assert_eq!(social.pixels.len(), 1200 * 630 * 4);
        }
        let social = contain(&halves(1920, 1080), (1200, 630), [10, 20, 30]);
        assert_eq!(&social.pixels[..4], &[10, 20, 30, 255]);
        assert_eq!(social.pixels[600 * 4], 0);
    }
}
