//! Full screen (input 3.4, camera 8.3): how the game picture sits on a display, or on a window
//! the player has resized, that is larger than the game.
//!
//! The game keeps its size. The picture is scaled to the largest rectangle of the game's aspect
//! ratio that fits, centred, with black on the two sides (or above and below) that are left: a
//! 1280x1024 game fills the height of a 3440x1440 display. The pixels stay sharp: the picture is
//! first enlarged by the largest whole factor (nearest pixel), and only the rest is smoothed
//! ([`Screen::copy`](super::screen::Screen::copy)). The cursor is mapped back, and a cursor over
//! the black is taken for the nearest edge pixel, so the scroll band is reached at the edge of the
//! display.

/// The largest whole factor by which `game` pixels fit in `out` pixels (0 when they do not fit).
/// It is counted in pixels of the output, not in points, so a high-density or fractional display
/// gets the factor its pixels allow. It is the factor of the sharp enlargement that comes before
/// the smooth one to the rectangle of [`fit`].
pub fn whole(out: (u32, u32), game: (u32, u32)) -> u32 {
    (out.0 / game.0.max(1)).min(out.1 / game.1.max(1))
}

/// Where the picture of `game` pixels goes on an output of `out` pixels: `(x, y, width, height)`.
/// The largest rectangle of the game's aspect ratio that fits, whole pixels, centred: it fills
/// the height or the width of the output (a smaller output scales the picture down). An output
/// within 2 pixels of a whole factor of the game (a window at a fractional display scale) keeps
/// the exact factor, centred, with a thin border: nothing is stretched by a pixel.
pub fn fit(out: (u32, u32), game: (u32, u32)) -> (f32, f32, f32, f32) {
    let (gw, gh) = (u64::from(game.0.max(1)), u64::from(game.1.max(1)));
    let (ow, oh) = (u64::from(out.0), u64::from(out.1));
    let k = u64::from(whole(out, game));
    let (w, h) = if k > 0 && ow <= k * gw + 2 && oh <= k * gh + 2 {
        (k * gw, k * gh)
    } else if ow * gh <= oh * gw {
        (ow, gh * ow / gw)
    } else {
        (gw * oh / gh, oh)
    };
    (
        ((ow - w) / 2) as f32,
        ((oh - h) / 2) as f32,
        w as f32,
        h as f32,
    )
}

/// Where the picture of `game` pixels goes on `out` pixels at the interface scale `scale` (the
/// enhanced profile): `game` times the factor, centred on whole pixels. `None` when it does not
/// fit (the output is smaller than 800x600 times the factor), where [`fit`] scales it down.
pub fn scaled(out: (u32, u32), game: (u32, u32), scale: f32) -> Option<(f32, f32, f32, f32)> {
    let (w, h) = (game.0 as f32 * scale, game.1 as f32 * scale);
    // The factor times the game may come out a rounding above the output.
    let fits = |n: f32, out: u32| n <= out as f32 + 0.01;
    let centre = |n: f32, out: u32| ((out as f32 - n) / 2.0).floor().max(0.0);
    (fits(w, out.0) && fits(h, out.1)).then(|| (centre(w, out.0), centre(h, out.1), w, h))
}

/// The safe area of a window, in output pixels: `(x, y, width, height)`. The system gives `safe`
/// in points of the window, which has `points` of them across and `out` pixels (a notch, rounded
/// corners and the home bar are outside it). An area with no size, or one that does not touch the
/// output, is no information: the whole output is used. So is a window whose shape is not the
/// output's by more than a few pixels: the two were read at different moments of a turn or of a
/// fold of the device, and the points no longer tell where the pixels are. The left and right
/// margins are both the larger of the two: a camera on one side only (a foldable) leaves the
/// picture centred, and it stays where it is when the device is turned the other way round.
pub fn safe_pixels(
    safe: (i32, i32, i32, i32),
    points: (u32, u32),
    out: (u32, u32),
) -> (u32, u32, u32, u32) {
    // The same shape within 2% (the points are rounded); nothing to compare with a side of 0.
    let same_shape = {
        let (p0, p1) = (f64::from(points.0), f64::from(points.1));
        let (o0, o1) = (f64::from(out.0), f64::from(out.1));
        p0 * p1 * o0 * o1 == 0.0 || (p0 * o1 / (p1 * o0) - 1.0).abs() <= 0.02
    };
    if !same_shape {
        return (0, 0, out.0, out.1);
    }
    let axis = |from: i32, len: i32, points: u32, out: u32| {
        let k = f64::from(out) / f64::from(points.max(1));
        let end = f64::from(out);
        let a = (f64::from(from) * k).round().clamp(0.0, end);
        let b = ((f64::from(from) + f64::from(len)) * k)
            .round()
            .clamp(a, end);
        (a as u32, (b - a) as u32)
    };
    let (x, w) = axis(safe.0, safe.2, points.0, out.0);
    let x = x.max(out.0 - x - w);
    let w = out.0.saturating_sub(x).saturating_sub(x);
    let (y, h) = axis(safe.1, safe.3, points.1, out.1);
    if w == 0 || h == 0 {
        return (0, 0, out.0, out.1);
    }
    (x, y, w, h)
}

/// The pixel of the game under the cursor at `at` (points of the window, whose size is `points`)
/// when the picture is placed by `rect` (from [`fit`] or [`scaled`]) on `out` pixels: always
/// inside the game.
pub fn pointer(
    at: (f32, f32),
    points: (u32, u32),
    out: (u32, u32),
    rect: (f32, f32, f32, f32),
    game: (u32, u32),
) -> (i32, i32) {
    let (x, y, w, h) = rect;
    let axis = |p: f32, points: u32, out: u32, from: f32, len: f32, game: u32| {
        let pixel = p * out as f32 / points.max(1) as f32;
        let g = ((pixel - from) * game as f32 / len.max(1.0)).floor();
        g.clamp(0.0, game.saturating_sub(1) as f32) as i32
    };
    (
        axis(at.0, points.0, out.0, x, w, game.0),
        axis(at.1, points.1, out.1, y, h, game.1),
    )
}

/// Game pixels per window point along each axis, matching [`pointer`]: multiplying a finger
/// displacement in window points by this ratio moves the map 1:1 under the finger.
pub fn pan_scale(
    points: (u32, u32),
    out: (u32, u32),
    rect: (f32, f32, f32, f32),
    game: (u32, u32),
) -> (f32, f32) {
    let axis = |points: u32, out: u32, len: f32, game: u32| {
        (out as f32 / points.max(1) as f32) * (game as f32 / len.max(1.0))
    };
    (
        axis(points.0, out.0, rect.2, game.0),
        axis(points.1, out.1, rect.3, game.1),
    )
}

/// The rectangle `game` (left, top, width, height in pixels of the game) in points of the window
/// (`points`), the inverse of [`pointer`]: the smallest whole-point rectangle that holds it, cut at
/// the window. `None` when nothing of it is in the window.
pub fn window_rect(
    game: (i32, i32, i32, i32),
    points: (u32, u32),
    out: (u32, u32),
    rect: (f32, f32, f32, f32),
    size: (u32, u32),
) -> Option<(i32, i32, i32, i32)> {
    let (x, y, w, h) = rect;
    let axis = |from: i32, len: i32, points: u32, out: u32, at: f32, span: f32, size: u32| {
        let point =
            |g: f32| (at + g * span / size.max(1) as f32) * points as f32 / out.max(1) as f32;
        let a = point(from as f32).floor().clamp(0.0, points as f32);
        let b = point(from as f32 + len as f32)
            .ceil()
            .clamp(a, points as f32);
        (a as i32, (b - a) as i32)
    };
    let (left, width) = axis(game.0, game.2, points.0, out.0, x, w, size.0);
    let (top, height) = axis(game.1, game.3, points.1, out.1, y, h, size.1);
    (width > 0 && height > 0).then_some((left, top, width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_fills_the_height_or_the_width_and_is_centred() {
        assert_eq!(fit((1920, 1080), (800, 600)), (240.0, 0.0, 1440.0, 1080.0));
        assert_eq!(fit((3840, 2160), (800, 600)), (480.0, 0.0, 2880.0, 2160.0));
        assert_eq!(fit((800, 600), (800, 600)), (0.0, 0.0, 800.0, 600.0));
        assert_eq!(fit((1600, 1200), (800, 600)), (0.0, 0.0, 1600.0, 1200.0));
        // A 1280x1024 game on an ultra-wide display: bars at the sides only.
        assert_eq!(
            fit((3440, 1440), (1280, 1024)),
            (820.0, 0.0, 1800.0, 1440.0)
        );
        // A tall output: bars above and below.
        assert_eq!(fit((800, 1000), (800, 600)), (0.0, 200.0, 800.0, 600.0));
        // A display smaller than the game: scaled down to fit, never to 0.
        assert_eq!(
            pan_scale(
                (1024, 768),
                (1024, 768),
                (0.0, 0.0, 1024.0, 768.0),
                (1024, 768)
            ),
            (1.0, 1.0)
        );
        // iPad Pro 2x Retina with 2x UI scale: 1 window point == 1 game pixel.
        assert_eq!(
            pan_scale(
                (1194, 834),
                (2388, 1668),
                (0.0, 0.0, 2388.0, 1668.0),
                (1194, 834)
            ),
            (1.0, 1.0)
        );
        // iPhone 3x Retina with 1.5x UI scale: 1 window point == 2 game pixels.
        assert_eq!(
            pan_scale(
                (800, 400),
                (2400, 1200),
                (0.0, 0.0, 2400.0, 1200.0),
                (1600, 800)
            ),
            (2.0, 2.0)
        );
        assert_eq!(fit((640, 480), (1280, 960)), (0.0, 0.0, 640.0, 480.0));
        assert_eq!(fit((0, 0), (800, 600)).2, 0.0);
        assert_eq!(fit((100, 100), (0, 0)).2, 100.0, "no division by 0");
        let max = fit((u32::MAX, u32::MAX), (1, 1));
        assert_eq!((max.2, max.3), (u32::MAX as f32, u32::MAX as f32));
    }

    #[test]
    fn a_window_within_two_pixels_of_a_whole_factor_keeps_the_factor() {
        // A fractional display scale: the window has an odd pixel or two more than k times.
        assert_eq!(fit((1601, 1201), (800, 600)), (0.0, 0.0, 1600.0, 1200.0));
        assert_eq!(fit((1602, 1202), (800, 600)), (1.0, 1.0, 1600.0, 1200.0));
        assert_eq!(fit((801, 600), (800, 600)), (0.0, 0.0, 800.0, 600.0));
        // Three pixels more: the picture fills the height, enlarged by smoothing.
        assert_eq!(fit((1603, 1203), (800, 600)), (0.0, 0.0, 1603.0, 1202.0));
        // Only one axis close: not a whole factor.
        assert_eq!(fit((1601, 1300), (800, 600)).2, 1601.0);
    }

    #[test]
    fn full_screen_counts_the_factor_in_pixels_of_the_display() {
        // A 3456x2234 Retina panel is 1728x1117 points: a 1152x744 game fits once in points but
        // three times in pixels, and fills the width with a row of black above and below.
        assert_eq!(whole((3456, 2234), (1152, 744)), 3);
        assert_eq!(fit((3456, 2234), (1152, 744)), (0.0, 1.0, 3456.0, 2232.0));
        // Not a whole factor: the height is filled, the factor 2 is enlarged to it.
        assert_eq!(whole((3456, 2234), (1024, 768)), 2);
        assert_eq!(fit((3456, 2234), (1024, 768)), (239.0, 0.0, 2978.0, 2234.0));
        assert_eq!(whole((1920, 1080), (640, 360)), 3);
        assert_eq!(whole((2560, 1600), (1280, 800)), 2);
        assert_eq!(whole((0, 0), (800, 600)), 0);
        assert_eq!(whole((800, 600), (0, 0)), 600);
        assert_eq!(whole((u32::MAX, u32::MAX), (1, 1)), u32::MAX);
    }

    #[test]
    fn the_safe_area_is_scaled_to_pixels_and_kept_inside_the_output() {
        let out = (2360, 1640); // 1180x820 points at density 2
        let points = (1180, 820);
        assert_eq!(
            safe_pixels((0, 0, 1180, 820), points, out),
            (0, 0, 2360, 1640)
        );
        // A home bar below and a camera bar above: 24 points and 20 points.
        assert_eq!(
            safe_pixels((0, 24, 1180, 776), points, out),
            (0, 48, 2360, 1552)
        );
        assert_eq!(
            safe_pixels((60, 0, 1060, 820), (1180, 820), out),
            (120, 0, 2120, 1640)
        );
        // No size, a negative size or an area outside the window: the whole output.
        for bad in [
            (0, 0, 0, 0),
            (5, 5, -10, 20),
            (2000, 0, 100, 100),
            (0, 900, 100, 50),
        ] {
            assert_eq!(safe_pixels(bad, points, out), (0, 0, 2360, 1640), "{bad:?}");
        }
        // An area that sticks out is cut at the output; a window of no points or a huge area
        // never panic or overflow.
        assert_eq!(
            safe_pixels((-100, -100, 1380, 1020), points, out),
            (0, 0, 2360, 1640)
        );
        assert_eq!(safe_pixels((0, 0, 10, 10), (0, 0), (0, 0)), (0, 0, 0, 0));
        assert_eq!(
            safe_pixels((i32::MIN, 0, i32::MAX, 100), points, out).2,
            2360
        );
        assert_eq!(
            safe_pixels((10, 10, 100, 100), points, (0, 0)),
            (0, 0, 0, 0)
        );
    }

    #[test]
    fn a_camera_on_one_side_keeps_the_picture_centred_whichever_way_the_device_is_turned() {
        // 678x466 points at 3 pixels each, a camera 59 points wide on the left, the home bar below.
        let (points, out) = ((678, 466), (2034, 1398));
        let left = safe_pixels((59, 0, 619, 445), points, out);
        assert_eq!(left, (177, 0, 1680, 1335));
        // Turned over: the camera is on the right, the area does not move.
        assert_eq!(safe_pixels((0, 0, 619, 445), points, out), left);
        // A margin on both sides already: the larger one on each.
        assert_eq!(
            safe_pixels((10, 0, 600, 445), points, out),
            (204, 0, 1626, 1335)
        );
        // Above and below are left as they are (the home bar is always below).
        assert_eq!(safe_pixels((0, 20, 678, 400), points, out).1, 60);
        // A margin of half the width or more leaves nothing: the whole output.
        assert_eq!(
            safe_pixels((339, 0, 339, 466), points, out),
            (0, 0, 2034, 1398)
        );
        assert_eq!(safe_pixels((0, 0, 1, 466), points, out), (0, 0, 2034, 1398));
        let huge = (u32::MAX, u32::MAX);
        let (x, _, w, _) = safe_pixels((1, 0, 50, 100), (100, 100), huge);
        assert_eq!(u64::from(x) * 2 + u64::from(w), u64::from(u32::MAX));
        assert!(x > u32::MAX / 3);
    }

    #[test]
    fn a_window_that_is_not_the_shape_of_the_output_has_no_safe_area() {
        // Read in the middle of a turn: 402x874 points against a 2622x1206 output.
        assert_eq!(
            safe_pixels((0, 0, 402, 800), (402, 874), (2622, 1206)),
            (0, 0, 2622, 1206)
        );
        // A fold: the window is the new size and the output still the old one, or the reverse.
        assert_eq!(
            safe_pixels((20, 0, 700, 300), (800, 400), (1200, 1200)),
            (0, 0, 1200, 1200)
        );
        // A rounded point is the same shape: 874x402 points for 2622x1206 pixels, or 2621.
        assert_eq!(
            safe_pixels((62, 0, 750, 381), (874, 402), (2622, 1206)),
            (186, 0, 2250, 1143)
        );
        assert!(
            (2249..=2250).contains(&safe_pixels((62, 0, 750, 381), (874, 402), (2621, 1206)).2)
        );
    }

    #[test]
    fn the_cursor_is_mapped_into_the_game_and_the_black_counts_as_the_edge() {
        let (out, game) = ((1920, 1080), (800, 600));
        let at = |x, y| pointer((x, y), (1920, 1080), out, fit(out, game), game);
        assert_eq!(at(240.0, 0.0), (0, 0));
        assert_eq!(at(960.0, 540.0), (400, 300));
        assert_eq!(at(1679.0, 1079.0), (799, 599));
        assert_eq!(at(0.0, 0.0), (0, 0), "the corner of the display");
        assert_eq!(at(1919.0, 1079.0), (799, 599));
        assert_eq!(at(100.0, 540.0), (0, 300), "the left bar");
        assert_eq!(at(1800.0, 540.0), (799, 300), "the right bar");
        // Points of the window are not pixels of the output (a high-density display).
        assert_eq!(
            pointer(
                (480.0, 270.0),
                (960, 540),
                (1920, 1080),
                fit((1920, 1080), game),
                game
            ),
            (400, 300)
        );
        // Nonsense never panics.
        assert_eq!(
            pointer((f32::NAN, 5.0), (0, 0), (0, 0), fit((0, 0), (0, 0)), (0, 0)).1,
            0
        );
    }

    /// At a fractional interface scale the picture is the game times the factor, and the cursor
    /// is mapped back through the same factor and offset.
    #[test]
    fn the_cursor_is_mapped_back_through_the_interface_scale() {
        // 3440x1440 at 1.75: the game is 1965x822, the picture 3438.75x1438.5 from the corner.
        let (out, game) = ((3440, 1440), (1965, 822));
        let rect = scaled(out, game, 1.75).unwrap();
        assert_eq!(rect, (0.0, 0.0, 3438.75, 1438.5));
        let at = |x: f32, y: f32| pointer((x, y), out, out, rect, game);
        assert_eq!(at(0.0, 0.0), (0, 0));
        assert_eq!(at(1.74, 1.74), (0, 0));
        assert_eq!(at(1.75, 3.5), (1, 2));
        assert_eq!(at(1750.0, 700.0), (1000, 400));
        assert_eq!(at(3438.0, 1438.0), (1964, 821));
        assert_eq!(
            at(3439.0, 1439.0),
            (1964, 821),
            "the border counts as the edge"
        );
        // Every game pixel is hit by the pixel at its own factor, and no other.
        for g in [0, 1, 7, 500, 1964] {
            let p = g as f32 * 1.75 + 0.5;
            assert_eq!(at(p, 0.0).0, g);
        }
        // A whole factor with an offset (2405x1805 at 3: 801x601, 1 pixel each side).
        let (out, game) = ((2405, 1805), (801, 601));
        let rect = scaled(out, game, 3.0).unwrap();
        assert_eq!(rect, (1.0, 1.0, 2403.0, 1803.0));
        assert_eq!(pointer((1.0, 1.0), out, out, rect, game), (0, 0));
        assert_eq!(pointer((0.0, 0.0), out, out, rect, game), (0, 0));
        assert_eq!(pointer((3.99, 6.0), out, out, rect, game), (0, 1));
        assert_eq!(pointer((4.0, 4.0), out, out, rect, game), (1, 1));
        // A fractional factor with an offset, and window points that are not pixels.
        let (out, game) = ((2213, 1651), (804, 600));
        let rect = scaled(out, game, 2.75).unwrap();
        assert_eq!(rect, (1.0, 0.0, 2211.0, 1650.0));
        assert_eq!(
            pointer((1.0 + 2.75 * 10.0, 2.75 * 5.0), out, out, rect, game),
            (10, 5)
        );
        let half = (1106, 825);
        assert_eq!(
            pointer((0.5 + 1.375 * 10.0, 1.375 * 5.0), half, out, rect, game),
            (10, 5)
        );
        // An output too small for the factor, or nonsense: no rectangle.
        assert_eq!(scaled((799, 599), (800, 600), 1.0), None);
        assert_eq!(scaled((0, 0), (800, 600), 1.75), None);
        assert!(scaled((1600, 1200), (800, 600), 2.0).is_some());
    }

    #[test]
    fn a_rectangle_of_the_game_goes_to_points_of_the_window() {
        // A 1024x768 game on a 1194x834 point window of density 2: the picture is scaled to the
        // height and centred.
        let (points, out, size) = ((1194, 834), (2388, 1668), (1024, 768));
        let rect = fit(out, size);
        let back = |g: (i32, i32, i32, i32)| window_rect(g, points, out, rect, size);
        let all = back((0, 0, 1024, 768)).unwrap();
        assert_eq!((all.1, all.3), (0, 834));
        assert!(all.0 > 0 && all.0 + all.2 < 1194);
        // The corners of a rectangle come back through `pointer` to the same game pixels.
        let g = (300, 500, 200, 100);
        let (l, t, w, h) = back(g).unwrap();
        let first = pointer((l as f32 + 0.5, t as f32 + 0.5), points, out, rect, size);
        let last = pointer(
            ((l + w) as f32 - 0.5, (t + h) as f32 - 0.5),
            points,
            out,
            rect,
            size,
        );
        assert!(
            (first.0 - g.0).abs() <= 2 && (first.1 - g.1).abs() <= 2,
            "{first:?}"
        );
        assert!(
            (last.0 - g.0 - g.2).abs() <= 2 && (last.1 - g.1 - g.3).abs() <= 2,
            "{last:?}"
        );
        // Cut at the window; nothing inside, empty or negative: no rectangle, and no panic.
        assert_eq!(back((-500, -500, 100, 100)), None);
        assert_eq!(back((0, 0, 0, 10)), None);
        assert_eq!(back((0, 0, -5, 10)), None);
        assert_eq!(back((0, 5000, 10, 10)), None);
        let huge = back((i32::MIN / 2, i32::MIN / 2, i32::MAX, i32::MAX)).unwrap();
        assert_eq!((huge.0, huge.1), (0, 0));
        assert_eq!(
            window_rect((0, 0, 9, 9), (0, 0), (0, 0), rect, (0, 0)),
            None
        );
    }
}
