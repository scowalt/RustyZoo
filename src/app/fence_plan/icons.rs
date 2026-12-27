use super::{Action, Camera, Corner, Facing, Framebuffer, Plan, Rect, Zoo, screen};

type Color = [u8; 3];
const GOLD: Color = [255, 211, 70];
const INK: Color = [26, 36, 26];
const WHITE: Color = [255; 3];

fn tint(pixel: &mut [u8; 4], color: Color, coverage: f32) {
    let alpha = coverage.clamp(0.0, 1.0);
    for (dst, src) in pixel.iter_mut().zip(color) {
        *dst = (f32::from(*dst) * (1.0 - alpha) + f32::from(src) * alpha).round() as u8;
    }
}

fn pixels(frame: &mut Framebuffer, bounds: Rect, mut paint: impl FnMut(&mut [u8; 4], i32, i32)) {
    let width = frame.width as i32;
    let pixels = frame.pixels.as_chunks_mut::<4>().0;
    for y in bounds.top.max(0)..bounds.bottom.min(frame.height as i32) {
        for x in bounds.left.max(0)..bounds.right.min(width) {
            paint(&mut pixels[(y * width + x) as usize], x, y);
        }
    }
}

pub(super) fn capsule(frame: &mut Framebuffer, r: Rect, gold: bool) {
    let radius = (r.bottom - r.top) / 2;
    let bounds = Rect {
        left: r.left - 5,
        top: r.top - 2,
        right: r.right + 5,
        bottom: r.bottom + 7,
    };
    pixels(frame, bounds, |pixel, x, y| {
        let dx = x - x.clamp(r.left + radius, r.right - radius);
        let dy = y - r.top - radius;
        let edge = radius as f32 - ((dx * dx + dy * dy) as f32).sqrt();
        if edge < 0.0 {
            let shadow = (edge + 4.0 + dy as f32 / 14.0).max(0.0);
            tint(pixel, [0; 3], shadow * 0.034);
        } else {
            if gold {
                tint(pixel, GOLD, edge + 0.5);
            } else {
                tint(pixel, [22, 35, 25], 0.8 * (edge + 0.5).min(1.0));
            }
            let rim = (1.8 - edge).clamp(0.0, 1.0);
            tint(pixel, WHITE, rim * (0.23 - dy as f32 * 0.003));
        }
    });
}

pub(super) fn post(frame: &mut Framebuffer, (x, y): Corner, first: bool) {
    let bounds = Rect {
        left: x - 15,
        top: y - 15,
        right: x + 16,
        bottom: y + 16,
    };
    pixels(frame, bounds, |pixel, a, b| {
        let radius = ((a - x) as f32).hypot((b - y) as f32);
        tint(pixel, INK, 15.0 - radius);
        tint(
            pixel,
            if first { GOLD } else { WHITE },
            3.3 - (radius - 9.5).abs(),
        );
    });
}

fn stroke(frame: &mut Framebuffer, (x, y): Corner, radius: f32, color: Color, path: &[Corner]) {
    let pad = radius.ceil() as i32;
    for pair in path.windows(2) {
        let (a, b) = pair[0];
        let (c, d) = pair[1];
        let (dx, dy) = ((c - a) as f32, (d - b) as f32);
        let length_sq = dx * dx + dy * dy;
        let bounds = Rect {
            left: x + a.min(c) - pad,
            top: y + b.min(d) - pad,
            right: x + a.max(c) + pad + 1,
            bottom: y + b.max(d) + pad + 1,
        };
        pixels(frame, bounds, |pixel, px, py| {
            let (u, v) = ((px - x - a) as f32, (py - y - b) as f32);
            let t = ((u * dx + v * dy) / length_sq.max(1.0)).clamp(0.0, 1.0);
            let distance = ((u - t * dx).powi(2) + (v - t * dy).powi(2)).sqrt();
            tint(pixel, color, radius + 0.5 - distance);
        });
    }
}

pub(super) fn count(frame: &mut Framebuffer, at: Corner, tiles: bool) {
    let mut line = |path: &[Corner]| stroke(frame, at, 1.3, WHITE, path);
    if tiles {
        line(&[(-14, 0), (0, -8), (14, 0), (0, 8), (-14, 0)]);
    } else {
        for x in [-11, 0, 11] {
            line(&[(x, -10), (x, 10)]);
        }
        for y in [-5, 5] {
            line(&[(-14, y), (14, y)]);
        }
    }
}

pub(super) fn button(frame: &mut Framebuffer, at: Corner, action: Action, active: bool) {
    let color = match (active, action) {
        (false, _) => [133, 148, 134],
        (true, Action::Build) => INK,
        (true, _) => WHITE,
    };
    let mut line = |path: &[Corner]| stroke(frame, at, 1.65, color, path);
    match action {
        Action::Flip(facing) => {
            for sign in [-1, 1] {
                let tip = match facing {
                    Facing::Inward => 5,
                    Facing::Outward => 20,
                };
                line(&[(5 * sign, 0), (20 * sign, 0)]);
                line(&[(12 * sign, -7), (tip * sign, 0), (12 * sign, 7)]);
            }
        }
        Action::Undo => {
            line(&[(-3, -12), (-14, -3), (-3, 6)]);
            line(&[(-14, -3), (0, -3), (6, -2), (10, 1), (12, 5), (13, 11)]);
        }
        Action::Reset => {
            line(&[(-13, -8), (13, -8)]);
            line(&[(-5, -8), (-5, -13), (5, -13), (5, -8)]);
            line(&[(-10, -8), (-8, 13), (8, 13), (10, -8)]);
            for x in [-3, 3] {
                line(&[(x, -2), (x, 7)]);
            }
        }
        Action::Build => stroke(frame, at, 2.1, color, &[(-13, 0), (-4, 9), (13, -10)]),
    }
}

pub(super) fn arrows(frame: &mut Framebuffer, plan: &Plan, camera: &Camera, zoo: &Zoo) {
    let corners: Vec<_> = plan.corners().collect();
    let sign = if plan.facing == Facing::Inward { 1 } else { -1 };
    if !plan.closed() {
        for pair in corners.windows(2).rev().take(2) {
            let (x, y) = screen(camera, zoo, pair[0]);
            let (a, b) = screen(camera, zoo, pair[1]);
            let nx = (pair[0].1 - pair[1].1).signum() * sign;
            let ny = (pair[1].0 - pair[0].0).signum() * sign;
            let (dx, dy) = crate::render::order::project(camera.rotation, 64 * nx, 64 * ny, 0);
            arrow(
                frame,
                ((a + x) / 2, (b + y) / 2 - 34),
                dx.signum(),
                dy.signum(),
            );
        }
        return;
    }
    let Some((i, &back)) = corners
        .iter()
        .enumerate()
        .min_by_key(|&(_, &(x, y))| camera.placed((64 * x, 64 * y, 0)).1)
    else {
        return;
    };
    let (x, y) = screen(camera, zoo, back);
    let n = corners.len();
    for end in [corners[(i + n - 1) % n], corners[(i + 1) % n]] {
        let (a, b) = screen(camera, zoo, end);
        if (a - x).abs() < 38 {
            continue;
        }
        let dx = (x - a).signum() * sign;
        let at = ((a + x) / 2, (b + y) / 2 - 34);
        arrow(frame, at, dx, sign);
    }
}

fn arrow(frame: &mut Framebuffer, at: Corner, dx: i32, sign: i32) {
    let shaft = [(-13 * dx, -7 * sign), (13 * dx, 7 * sign)];
    let head = [(8 * dx, -6 * sign), shaft[1], (0, 11 * sign)];
    for (r, color) in [(5.8, INK), (2.9, GOLD)] {
        stroke(frame, at, r, color, &shaft);
        stroke(frame, at, r, color, &head);
    }
}
