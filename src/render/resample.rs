//! A drawing of the map at normal zoom shown at another size, for the scales between the zoom
//! levels that a pinch leaves. Integer arithmetic only, so a replay gives the same pixels on every
//! system.

use crate::Framebuffer;
use crate::camera::ONE;

/// Fills the rectangle (left, top, width, height) of `to` with `from` seen at another scale: the
/// middle of pixel (x, y) of `to` shows the point `corner + (x, y) * step + step / 2` of `from`,
/// in 1/65536 of a pixel from its top left corner. Bilinear, clipped to `to`; past an edge of
/// `from` its edge pixels go on.
pub(crate) fn resample(
    to: &mut Framebuffer,
    (left, top, width, height): (i32, i32, i32, i32),
    from: &Framebuffer,
    corner: (i64, i64),
    step: i64,
) {
    let clip = |start: i32, size: i32, of: u32| {
        let lo = i64::from(start).clamp(0, i64::from(of));
        let hi = (i64::from(start) + i64::from(size)).clamp(lo, i64::from(of));
        (lo as usize, hi as usize)
    };
    let (x0, x1) = clip(left, width, to.width);
    let (y0, y1) = clip(top, height, to.height);
    let (w, h) = (from.width as usize, from.height as usize);
    if x0 == x1 || y0 == y1 || w == 0 || h == 0 {
        return;
    }
    let step = step.max(1);
    // The two pixels of `from` that pixel `i` of `to` lies between, and the share of the second.
    let taps = |corner: i64, i: usize, len: usize| {
        let point = (i as i64)
            .saturating_mul(step)
            .saturating_add(corner)
            .saturating_add(step / 2);
        let (first, share) = split(point, step);
        let last = len as i64 - 1;
        let inside = |n: i64| n.clamp(0, last) as usize;
        (inside(first), inside(first.saturating_add(1)), share)
    };
    let columns: Vec<(usize, usize, u32)> = (x0..x1).map(|x| taps(corner.0, x, w)).collect();
    let source = from.pixels.as_chunks::<4>().0;
    let across = |row: usize, out: &mut Vec<u32>| {
        let row = &source[row * w..][..w];
        out.clear();
        out.extend(columns.iter().map(|&(a, b, share)| {
            blend(
                u32::from_ne_bytes(row[a]),
                u32::from_ne_bytes(row[b]),
                share,
            )
        }));
    };
    // The last two rows of `from` resampled across: enlarged, one serves several rows of `to`.
    let mut rows: [(usize, Vec<u32>); 2] = [(usize::MAX, Vec::new()), (usize::MAX, Vec::new())];
    let stride = to.width as usize;
    let target = to.pixels.as_chunks_mut::<4>().0;
    for y in y0..y1 {
        let (a, b, share) = taps(corner.1, y, h);
        if rows[0].0 != a {
            if rows[1].0 == a {
                rows.swap(0, 1);
            } else {
                rows[0].0 = a;
                across(a, &mut rows[0].1);
            }
        }
        if rows[1].0 != b {
            rows[1].0 = b;
            across(b, &mut rows[1].1);
        }
        let out = &mut target[y * stride + x0..y * stride + x1];
        for ((pixel, &upper), &lower) in out.iter_mut().zip(&rows[0].1).zip(&rows[1].1) {
            *pixel = blend(upper, lower, share).to_ne_bytes();
        }
    }
}

/// The pixel whose middle is at or before the point, and how much of the next one shows (0 to 256).
fn split(point: i64, step: i64) -> (i64, u32) {
    let p = point.saturating_sub(ONE / 2);
    let part = p & (ONE - 1);
    // Enlarged, the change from one pixel to the next is as wide as a pixel of the screen: the
    // pixels stay sharp, and at twice the size they are the doubled ones of the zoomed-in level.
    let part = if step < ONE {
        ((part - ONE / 2) * ONE / step + ONE / 2).clamp(0, ONE)
    } else {
        part
    };
    (p >> 16, ((part + 128) >> 8) as u32)
}

/// `a` with `f` parts in 256 of `b` in place of its own, rounded, each of the four channels alone
/// (two at a time, each in 16 bits).
fn blend(a: u32, b: u32, f: u32) -> u32 {
    const M: u32 = 0x00ff_00ff;
    const HALF: u32 = 0x0080_0080;
    let g = 256 - f;
    let low = ((a & M) * g + (b & M) * f + HALF) >> 8 & M;
    let high = (((a >> 8) & M) * g + ((b >> 8) & M) * f + HALF) & !M;
    low | high
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture whose pixels differ strongly from their neighbours.
    fn noise(width: u32, height: u32) -> Framebuffer {
        let mut picture = Framebuffer::new(width, height);
        let mut state = 11u32;
        for byte in &mut picture.pixels {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            *byte = if state >> 20 & 1 == 0 {
                (state >> 8) as u8
            } else {
                255 * (state >> 21 & 1) as u8
            };
        }
        picture
    }

    fn all(picture: &Framebuffer) -> (i32, i32, i32, i32) {
        (0, 0, picture.width as i32, picture.height as i32)
    }

    fn pixel(picture: &Framebuffer, x: usize, y: usize) -> [u8; 4] {
        picture.pixels.as_chunks::<4>().0[y * picture.width as usize + x]
    }

    #[test]
    fn at_the_same_size_it_is_a_copy() {
        let from = noise(17, 11);
        let mut to = Framebuffer::new(9, 7);
        resample(&mut to, (0, 0, 9, 7), &from, (3 * ONE, 2 * ONE), ONE);
        for (x, y) in (0..7).flat_map(|y| (0..9).map(move |x| (x, y))) {
            assert_eq!(pixel(&to, x, y), pixel(&from, x + 3, y + 2), "{x},{y}");
        }
    }

    #[test]
    fn at_twice_the_size_every_pixel_is_doubled() {
        let from = noise(13, 9);
        let mut to = Framebuffer::new(26, 18);
        let rect = all(&to);
        resample(&mut to, rect, &from, (0, 0), ONE / 2);
        for (x, y) in (0..18).flat_map(|y| (0..26).map(move |x| (x, y))) {
            assert_eq!(pixel(&to, x, y), pixel(&from, x / 2, y / 2), "{x},{y}");
        }
    }

    #[test]
    fn one_colour_stays_that_colour_at_any_size() {
        let mut from = Framebuffer::new(40, 40);
        from.fill([200, 17, 255, 255]);
        for step in [ONE / 2, 40_000, ONE - 1, ONE, ONE + 1, 99_999, 2 * ONE] {
            let mut to = Framebuffer::new(33, 21);
            let rect = all(&to);
            resample(&mut to, rect, &from, (12_345, 54_321), step);
            assert!(
                to.pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .all(|&p| p == [200, 17, 255, 255]),
                "{step}"
            );
        }
    }

    /// The same sampling in floating point, without any rounding before the end.
    fn slowly(
        from: &Framebuffer,
        (x, y): (usize, usize),
        corner: (i64, i64),
        step: i64,
    ) -> [f64; 4] {
        let one = ONE as f64;
        let tap = |corner: i64, i: usize, len: u32| {
            let step = step as f64 / one;
            let p = corner as f64 / one + i as f64 * step + step / 2.0 - 0.5;
            let mut part = p - p.floor();
            if step < 1.0 {
                part = ((part - 0.5) / step + 0.5).clamp(0.0, 1.0);
            }
            let inside = |n: f64| n.clamp(0.0, f64::from(len - 1)) as usize;
            (inside(p.floor()), inside(p.floor() + 1.0), part)
        };
        let (x0, x1, fx) = tap(corner.0, x, from.width);
        let (y0, y1, fy) = tap(corner.1, y, from.height);
        std::array::from_fn(|c| {
            let at = |x, y| f64::from(pixel(from, x, y)[c]);
            let row = |y| at(x0, y) * (1.0 - fx) + at(x1, y) * fx;
            row(y0) * (1.0 - fy) + row(y1) * fy
        })
    }

    #[test]
    fn any_size_is_within_2_of_255_of_the_sampling_done_in_floating_point() {
        let from = noise(64, 48);
        let mut worst: f64 = 0.0;
        for (n, step) in [
            ONE / 2,
            33_333,
            43_690,
            65_535,
            ONE,
            65_537,
            87_654,
            2 * ONE,
        ]
        .into_iter()
        .enumerate()
        {
            let corner = (n as i64 * 40_503 - 3 * ONE, n as i64 * 52_711);
            let mut to = Framebuffer::new(40, 30);
            let rect = all(&to);
            resample(&mut to, rect, &from, corner, step);
            for (x, y) in (0..30).flat_map(|y| (0..40).map(move |x| (x, y))) {
                let (got, want) = (pixel(&to, x, y), slowly(&from, (x, y), corner, step));
                for c in 0..4 {
                    worst = worst.max((f64::from(got[c]) - want[c]).abs());
                }
            }
        }
        assert!(worst <= 2.0, "{worst}");
    }

    #[test]
    fn only_the_rectangle_is_filled_and_wild_arguments_never_panic() {
        let from = noise(8, 8);
        let mut to = Framebuffer::new(12, 10);
        resample(&mut to, (3, 2, 4, 5), &from, (0, 0), ONE);
        for (x, y) in (0..10).flat_map(|y| (0..12).map(move |x| (x, y))) {
            let inside = (3..7).contains(&x) && (2..7).contains(&y);
            assert_eq!(pixel(&to, x, y) == [0; 4], !inside, "{x},{y}");
        }
        let before = to.pixels.clone();
        for rect in [
            (12, 0, 5, 5),
            (0, 10, 5, 5),
            (-9, 0, 9, 9),
            (0, 0, -1, 4),
            (i32::MAX, i32::MAX, i32::MAX, i32::MAX),
            (i32::MIN, i32::MIN, i32::MAX, i32::MAX),
        ] {
            resample(&mut to, rect, &from, (0, 0), ONE);
        }
        resample(
            &mut to,
            (0, 0, 12, 10),
            &Framebuffer::new(0, 0),
            (0, 0),
            ONE,
        );
        resample(
            &mut to,
            (0, 0, 12, 10),
            &Framebuffer::new(5, 0),
            (0, 0),
            ONE,
        );
        assert!(to.pixels == before, "nothing was drawn");
        for corner in [i64::MIN, -ONE, i64::MAX] {
            for step in [i64::MIN, -1, 0, 1, ONE, i64::MAX] {
                resample(&mut to, (-2, -2, 40, 40), &from, (corner, corner), step);
            }
        }
    }
}
