//! The map view's camera: position, rotation, zoom, the scroll range and the scroll arithmetic of
//! the original (camera spec). No window and no input events: the caller says which key or
//! pointer position it saw. The checks of 6.2 (inactive window, modal dialog, terraform drag,
//! following an entity) are the caller's too.
//!
//! A pinch leaves the map at any size between the levels: the camera then holds a [`Lens`], and
//! all that asks it about a window pixel answers for what that pixel shows.
//!
//! Full screen (C1) changes two rules: the edge band is 2 pixels, not 7, and the view of 800
//! pixels in width cannot zoom in.

use crate::config::Config;
use crate::render::order::{ground_height, project};
use crate::timing::ini_whole;
use crate::zoo::{View, Zoo};
use crate::zoom::{Scale, Zoom};

/// 1 in the fixed-point positions of a lens: 1/65536 of a pixel.
pub(crate) const ONE: i64 = 1 << 16;

/// A scale between two levels, left by a pinch. The map is drawn at normal zoom and resampled to
/// the window: the camera's `zoom` is 0, its `scroll` the whole pixels of the window's top left
/// corner in that drawing and `part` the rest, in 1/65536.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Lens {
    pub scale: Scale,
    pub part: (i64, i64),
}

/// The scroll settings of the `[UI]` section.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    /// `keyScrollX`, `keyScrollY`: the step of a key, in view pixels.
    pub key: (i32, i32),
    /// `mouseScrollX`: the edge step on both axes (the original overwrites `mouseScrollY` with
    /// it, 9.2).
    pub mouse: i32,
    /// `mouseScrollY`: the vertical edge step, used only by the enhanced profile (9.2).
    pub mouse_y: i32,
    /// `mouseScrollThreshold`: the width of the edge band, used only by the enhanced profile (9.2),
    /// which never makes the band narrower than the original's right and bottom one.
    pub threshold: i32,
    /// `mouseScrollDelay`: the minimum time between two edge steps, in ms.
    pub delay: i32,
}

impl Default for Settings {
    /// The shipped values, also used for a missing key (open point C2).
    fn default() -> Self {
        Settings {
            key: (64, 64),
            mouse: 32,
            mouse_y: 32,
            threshold: 1,
            delay: 1,
        }
    }
}

impl Settings {
    pub fn from_config(config: &Config) -> Self {
        let get = |key: &str, default: i32| ini_whole(config, "UI", key).unwrap_or(default);
        let d = Settings::default();
        Settings {
            key: (get("keyScrollX", d.key.0), get("keyScrollY", d.key.1)),
            mouse: get("mouseScrollX", d.mouse),
            mouse_y: get("mouseScrollY", d.mouse_y),
            threshold: get("mouseScrollThreshold", d.threshold),
            delay: get("mouseScrollDelay", d.delay),
        }
    }
}

/// The width of the edge band in a window (9.2): `0..=BAND` on the left and top, the last `BAND`
/// pixels on the right and bottom. In full screen it is [`FULL_BAND`].
const BAND: i32 = 7;

/// The width of the edge band in full screen (9.2).
const FULL_BAND: i32 = 2;

/// The width of the view at which full screen does not offer zoom 2 (8.3).
const NARROW: i32 = 800;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Camera {
    /// -2, 0 or 2 from the interface; a file may store anything.
    pub zoom: i32,
    /// Set while the scale is between two levels; `zoom` is 0 then.
    pub lens: Option<Lens>,
    /// 0 to 3.
    pub rotation: u8,
    /// The view-space position of the window's top-left pixel.
    pub scroll: (i32, i32),
    /// The size of the map view, the window's client size.
    pub size: (i32, i32),
    pub settings: Settings,
    /// The window is full screen: the band and the zoom limit differ.
    fullscreen: bool,
    /// The terraform brush size, 1 to 5, also the size of the selection.
    brush: i32,
    /// The first corner of the map selection, a square of `brush` tiles.
    selection: (i32, i32),
    /// The earliest time of the next edge step, ms.
    next_edge: i64,
    /// The zoom or the rotation changed since the last [`Camera::take_viewed`].
    viewed: bool,
    /// The enhanced profile's `view_in_map`: the view stays inside the map's box on the screen.
    inside: bool,
    /// The enhanced profile's `fix_original_bugs`: the edge scroll uses `mouseScrollY` and a
    /// symmetric band of `mouseScrollThreshold` pixels (9.2).
    fixes: bool,
    /// The highest ground of the map's edge, in world units (0 or more): the box of `inside`
    /// reaches that much higher on the screen.
    lift: i32,
    /// The `World::heights` count `lift` was taken at; `None` before the first terrain check.
    lift_at: Option<u64>,
}

/// A view-space position at normal zoom, with the zoom of 2.4 applied: the zoom value is the
/// factor, `trunc(p / -z)` below -1 and `p * z` above 1.
pub(crate) fn zoom_view(zoom: i32, (px, py): (i32, i32)) -> (i64, i64) {
    let (px, py) = (i64::from(px), i64::from(py));
    let z = i64::from(zoom);
    match zoom {
        ..=-2 => (px / -z, py / -z),
        2.. => (px * z, py * z),
        _ => (px, py),
    }
}

/// A world point in the view space of a zoom value, or under a lens of the scale `lens` in the
/// pixels of the screen: the distance of two points is their distance on the screen.
pub(crate) fn scaled_view(
    rotation: u8,
    zoom: i32,
    lens: Option<Scale>,
    (x, y, z): (i32, i32, i32),
) -> (i64, i64) {
    let at = project(rotation, x, y, z);
    let Some(scale) = lens else {
        return zoom_view(zoom, at);
    };
    let axis =
        |n: i32| (i64::from(n) * i64::from(scale.get())).div_euclid(i64::from(Scale::NORMAL.get()));
    (axis(at.0), axis(at.1))
}

/// The projection of 2.2 with the zoom of 2.4, in view space.
fn project_zoomed(rotation: u8, zoom: i32, wx: i32, wy: i32, wz: i32) -> (i64, i64) {
    zoom_view(zoom, project(rotation, wx, wy, wz))
}

/// The highest ground of the map's edge tiles, at their corners: 0 or more.
fn edge_height(map: &Zoo) -> i32 {
    let (w, h) = (map.width, map.height);
    (0..h)
        .flat_map(|y| {
            let step = if y == 0 || y + 1 == h {
                1
            } else {
                w.saturating_sub(1).max(1)
            };
            (0..w).step_by(step as usize).map(move |x| (x, y))
        })
        .filter_map(|(x, y)| map.tile(x, y))
        .flat_map(|t| [(0, 0), (64, 0), (0, 64), (64, 64)].map(|(lx, ly)| ground_height(t, lx, ly)))
        .fold(0, i32::max)
}

fn to_i32(n: i64) -> i32 {
    n.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

impl Camera {
    /// The camera of a freshly opened map: the stored values as they are, no recentring and no
    /// range check (4.2). A rotation outside 0 to 3 is ignored.
    pub(crate) fn open(view: &View, size: (i32, i32), settings: Settings) -> Self {
        Camera {
            zoom: view.zoom,
            lens: None,
            rotation: u8::try_from(view.rotation)
                .ok()
                .filter(|&r| r < 4)
                .unwrap_or(0),
            scroll: view.scroll,
            size,
            settings,
            fullscreen: false,
            brush: ((view.brush & 0xff) as i32).clamp(1, 5),
            selection: (0, 0),
            next_edge: 0,
            viewed: false,
            inside: false,
            fixes: false,
            lift: 0,
            lift_at: None,
        }
    }

    /// Turns the `fix_original_bugs` edge scrolling on or off (9.2).
    pub(crate) fn set_fixes(&mut self, on: bool) {
        self.fixes = on;
    }

    /// Turns the `view_in_map` rule on or off (see [`Camera::keep_inside`]) and applies it.
    pub(crate) fn set_inside(&mut self, map: &Zoo, on: bool) {
        self.inside = on;
        self.lift = if on { edge_height(map) } else { 0 };
        self.lift_at = None;
        self.keep_inside(map);
    }

    /// The terrain may have changed: `heights` is the world's count of ground height changes.
    /// The edge height is taken again only when it moved since the last call (`view_in_map` only).
    pub(crate) fn follow_terrain(&mut self, map: &Zoo, heights: u64) {
        if !self.inside || self.lift_at == Some(heights) {
            return;
        }
        self.lift_at = Some(heights);
        self.lift = edge_height(map);
        self.keep_inside(map);
    }

    /// The view of a new size, the scroll kept but for the `view_in_map` rule.
    pub(crate) fn resize(&mut self, map: &Zoo, size: (i32, i32)) {
        self.size = size;
        self.keep_inside(map);
    }

    /// The view as a file stores it. A file knows the levels alone: under a lens it is the
    /// nearest level, with the same middle of the window.
    pub(crate) fn view(&self) -> View {
        let (mut zoom, mut scroll) = (self.zoom, self.scroll);
        if let Some(lens) = self.lens {
            let mut level = self.clone();
            let middle = (self.size.0.into(), self.size.1.into());
            level.set_scale(middle, Zoom::from_value(lens.scale.nearest()).scale());
            (zoom, scroll) = (level.zoom, level.scroll);
        }
        View {
            zoom,
            rotation: i32::from(self.rotation),
            scroll,
            brush: self.brush as u32,
        }
    }

    /// The size of the map on the screen.
    pub(crate) fn scale(&self) -> Scale {
        self.lens
            .map_or_else(|| Zoom::from_value(self.zoom).scale(), |l| l.scale)
    }

    /// The pixels of the view space of `zoom` under one pixel of the window, in 1/65536: one, but
    /// under a lens.
    pub(crate) fn step(&self) -> i64 {
        self.lens.map_or(ONE, |l| l.scale.step())
    }

    /// The top left corner of the window in the view space of `zoom`, in 1/65536.
    pub(crate) fn corner(&self) -> (i64, i64) {
        let part = self.lens.map_or((0, 0), |l| l.part);
        (
            i64::from(self.scroll.0) * ONE + part.0,
            i64::from(self.scroll.1) * ONE + part.1,
        )
    }

    /// Puts the corner there; without a lens it goes to a whole pixel.
    fn set_corner(&mut self, (x, y): (i64, i64)) {
        self.scroll = (to_i32(x.div_euclid(ONE)), to_i32(y.div_euclid(ONE)));
        if let Some(lens) = &mut self.lens {
            lens.part = (x.rem_euclid(ONE), y.rem_euclid(ONE));
        }
    }

    /// The size of the part of the view space of `zoom` that the window shows.
    pub(crate) fn seen(&self) -> (i32, i32) {
        let step = self.step();
        let side = |n: i32| to_i32(i64::from(n) * step / ONE);
        (side(self.size.0), side(self.size.1))
    }

    /// The box `[left, top, right, bottom)` at normal zoom of every pixel that resampling the
    /// window under a lens reads (see [`crate::render::resample`]).
    pub(crate) fn need(&self) -> [i32; 4] {
        let step = self.step();
        let (x, y) = self.corner();
        let axis = |corner: i64, size: i32| {
            let first = |i: i64| (corner + i * step + step / 2 - ONE / 2) >> 16;
            let last = first(i64::from(size.max(1)) - 1);
            (to_i32(first(0)), to_i32(last + 2))
        };
        let ((left, right), (top, bottom)) = (axis(x, self.size.0), axis(y, self.size.1));
        [left, top, right, bottom]
    }

    /// The point of the view space of `zoom` under the middle of a window pixel.
    fn level_point(&self, (x, y): (i32, i32)) -> (i64, i64) {
        let step = self.step();
        let corner = self.corner();
        let axis = |corner: i64, at: i32| (corner + i64::from(at) * step + step / 2) >> 16;
        (axis(corner.0, x), axis(corner.1, y))
    }

    /// The row of the view space of `zoom` under a window point.
    pub(crate) fn row(&self, at: (i32, i32)) -> i64 {
        self.level_point(at).1
    }

    /// The rows of the window under one elevation step of the ground.
    pub(crate) fn step_rows(&self) -> i64 {
        match self.lens {
            None => Zoom::from_value(self.zoom).rows(),
            Some(lens) => {
                let normal = i64::from(Scale::NORMAL.get());
                (Zoom::Normal.rows() * i64::from(lens.scale.get()) / normal).max(1)
            }
        }
    }

    /// A world point where a sound of it is heard from (see [`scaled_view`]).
    pub(crate) fn placed(&self, at: (i32, i32, i32)) -> (i64, i64) {
        scaled_view(self.rotation, self.zoom, self.lens.map(|l| l.scale), at)
    }

    /// The middle of the window in the space of [`Camera::placed`].
    pub(crate) fn centre(&self) -> (i64, i64) {
        let step = self.step();
        let (x, y) = self.corner();
        (
            x.div_euclid(step) + i64::from(self.size.0) / 2,
            y.div_euclid(step) + i64::from(self.size.1) / 2,
        )
    }

    /// The world point on the ground under the centre of the view (5), including its quirks.
    pub(crate) fn centre_point(&self, map: &Zoo) -> (i64, i64, i32) {
        self.pick(map, (self.size.0 / 2, self.size.1 / 2))
    }

    /// The tile under a window point, if it is on the map.
    pub(crate) fn tile_under(&self, map: &Zoo, at: (i32, i32)) -> Option<(u32, u32)> {
        let (wx, wy, _) = self.pick(map, at);
        let tile = |w: i64| u32::try_from(w.div_euclid(64)).ok();
        let (x, y) = (tile(wx)?, tile(wy)?);
        map.tile(x, y).map(|_| (x, y))
    }

    /// The view-space point at normal zoom of a window point: the scroll plus the point, with
    /// the zoom undone (map drawing 2.5, step 1; camera 5); under a lens, what the middle of the
    /// pixel shows. Saturating.
    pub(crate) fn view_point(&self, at: (i32, i32)) -> (i64, i64) {
        let (px, py) = self.level_point(at);
        let z = i64::from(self.zoom);
        match self.zoom {
            ..=-2 => (px.saturating_mul(-z), py.saturating_mul(-z)),
            2.. => (px / z, py / z),
            _ => (px, py),
        }
    }

    /// The world point on the ground under a window point (map drawing 2.5): the trial heights
    /// from +192 down to -192 in steps of 4 are undone through the projection, and the one whose
    /// height is nearest to the ground at the point it gives wins.
    pub(crate) fn pick(&self, map: &Zoo, at: (i32, i32)) -> (i64, i64, i32) {
        let bound = 1 << 40;
        let (px, py) = self.view_point(at);
        let (px, py) = (px.clamp(-bound, bound), py.clamp(-bound, bound));
        let (c, s) = [(1, 0), (0, -1), (-1, 0), (0, 1)][usize::from(self.rotation)];
        let at = |h: i64| {
            let (f1, f2) = (px - 2 * (py + h), px + 2 * (py + h));
            (c * f1 - s * f2, s * f1 + c * f2)
        };
        let (mut best, mut wz, mut diff) = (at(0), 0, i64::MAX);
        for h in (-192..=192).rev().step_by(4) {
            let (wx, wy) = at(h);
            let Some(tile) = tile_at(map, wx, wy) else {
                continue;
            };
            let ground = ground_height(tile, (wx % 64) as i32, (wy % 64) as i32);
            let d = (i64::from(ground) - h).abs();
            if d < diff {
                // The height comes from this tile at the offset of the previous answer.
                wz = ground_height(tile, (best.0 % 64) as i32, (best.1 % 64) as i32);
                (best, diff) = ((wx, wy), d);
                if d <= 4 {
                    break;
                }
            }
        }
        (best.0, best.1, wz)
    }

    /// The range check (6.1): the centre point stays `k` tiles inside the map.
    pub(crate) fn check_range(&mut self, map: &Zoo) {
        let (wx, wy, wz) = self.centre_point(map);
        let k = match self.zoom {
            ..=-2 => 4,
            2.. => 1,
            _ => 2,
        };
        // Between the levels the margin moves with the scale: 64 * k at each of them.
        let margin = match self.lens {
            Some(_) => 128 * self.step() / ONE,
            None => 64 * k,
        };
        let limit = |w: i64, tiles: u32| w.max(margin).min(64 * i64::from(tiles) - margin - 1);
        let (cx, cy) = (limit(wx, map.width), limit(wy, map.height));
        if (cx, cy) != (wx, wy) {
            let (px, py) = project_zoomed(self.rotation, self.zoom, to_i32(cx), to_i32(cy), wz);
            self.centre_view(px, py);
        }
        self.keep_inside(map);
    }

    /// The enhanced profile's `view_in_map`: the view rectangle stays inside the box that the
    /// map's four corners span on the screen, at the current rotation and zoom, the top reaching
    /// as high as the highest ground of the map's edge (`lift`); on an axis where the view is
    /// larger than the box, it is centred on it. The black corners outside the diamond stay.
    /// Nothing in the faithful profile.
    fn keep_inside(&mut self, map: &Zoo) {
        if !self.inside {
            return;
        }
        let (w, h) = (i64::from(map.width) * 64, i64::from(map.height) * 64);
        let corners = |z| {
            [(0, 0), (w, 0), (0, h), (w, h)]
                .map(|(x, y)| project_zoomed(self.rotation, self.zoom, to_i32(x), to_i32(y), z))
        };
        let (flat, raised) = (corners(0), corners(self.lift));
        // Under a lens the view is `size` steps wide and its corner lies between pixels.
        let (unit, step, (at_x, at_y)) = match self.lens {
            Some(lens) => (ONE, lens.scale.step(), self.corner()),
            None => (1, 1, (self.scroll.0.into(), self.scroll.1.into())),
        };
        let fit = |side: i32, lo: i64, hi: i64, at: i64| {
            let (side, lo, hi) = (i64::from(side) * step, lo * unit, hi * unit);
            if side >= hi - lo {
                (lo + hi - side) / 2
            } else {
                at.clamp(lo, hi - side)
            }
        };
        let range = |c: &[(i64, i64); 4], pick: fn(&(i64, i64)) -> i64| {
            let all = c.iter().map(pick);
            (all.clone().min().unwrap_or(0), all.max().unwrap_or(0))
        };
        let ((x0, x1), (y0, _), (_, y1)) = (
            range(&flat, |c| c.0),
            range(&raised, |c| c.1),
            range(&flat, |c| c.1),
        );
        let (x, y) = (
            fit(self.size.0, x0, x1, at_x),
            fit(self.size.1, y0, y1, at_y),
        );
        match self.lens {
            Some(_) => self.set_corner((x, y)),
            None => self.scroll = (to_i32(x), to_i32(y)),
        }
    }

    /// The scroll that puts the view-space point at the centre of the view.
    fn scroll_for(&self, px: i64, py: i64) -> (i32, i32) {
        (
            (px - i64::from(self.size.0 / 2)) as i32,
            (py - i64::from(self.size.1 / 2)) as i32,
        )
    }

    /// Puts the point of the view space of `zoom` at the middle of the window.
    fn centre_view(&mut self, px: i64, py: i64) {
        let Some(lens) = self.lens else {
            self.scroll = self.scroll_for(px, py);
            return;
        };
        let step = lens.scale.step();
        let corner = |p: i64, size: i32| p * ONE - i64::from(size / 2) * step;
        self.set_corner((corner(px, self.size.0), corner(py, self.size.1)));
    }

    /// Centres the view on the middle of tile `(tx, ty)` (10.1): no range check. A tile off the
    /// map is the height 0.
    pub(crate) fn centre_on(&mut self, map: &Zoo, tx: u32, ty: u32) {
        let z = map.tile(tx, ty).map_or(0, |t| ground_height(t, 32, 32));
        let (wx, wy) = (64 * i64::from(tx) + 32, 64 * i64::from(ty) + 32);
        let (px, py) = project_zoomed(self.rotation, self.zoom, to_i32(wx), to_i32(wy), z);
        self.centre_view(px, py);
        self.keep_inside(map);
    }

    /// Centres the view on the world point `(x, y, z)`, with no range check (but `view_in_map`): the view follows an
    /// entity (10.3).
    pub(crate) fn centre_on_point(&mut self, map: &Zoo, (x, y, z): (i32, i32, i32)) {
        let (px, py) = project_zoomed(self.rotation, self.zoom, x, y, z);
        self.centre_view(px, py);
        self.keep_inside(map);
    }

    /// A scroll by (0, 0) does nothing, not even the range check (6.1).
    pub(crate) fn scroll_by(&mut self, map: &Zoo, dx: i32, dy: i32) {
        if (dx, dy) == (0, 0) {
            return;
        }
        self.scroll = (
            self.scroll.0.wrapping_add(dx),
            self.scroll.1.wrapping_add(dy),
        );
        self.check_range(map);
    }

    /// A finger drag by `(dx, dy)` pixels of the window: the ground under it goes with it. As
    /// [`Camera::scroll_by`], but under a lens a pixel of the window is a step of the drawing.
    pub(crate) fn pan_by(&mut self, map: &Zoo, dx: i32, dy: i32) {
        if self.lens.is_none() {
            return self.scroll_by(map, dx, dy);
        }
        if (dx, dy) == (0, 0) {
            return;
        }
        let step = self.step();
        let (x, y) = self.corner();
        self.set_corner((x + i64::from(dx) * step, y + i64::from(dy) * step));
        self.check_range(map);
    }

    /// A pinch: shows the map at the scale `to`, the ground under the middle of the window pixel
    /// `at` staying there. The full screen limit of the zoom button (8.3) does not bind it: the
    /// original has no pinch, and a phone's screen is always full.
    pub(crate) fn rescale(&mut self, map: &Zoo, at: (i32, i32), to: Scale) {
        if to == self.scale() {
            return;
        }
        let zoom = self.zoom;
        let twice = |n: i32| 2 * i64::from(n) + 1;
        self.set_scale((twice(at.0), twice(at.1)), to);
        self.viewed |= self.zoom != zoom;
        self.check_range(map);
    }

    /// Shows the map at `to`, the ground at `twice` (in half pixels of the window from its
    /// corner) staying under it. No range check.
    fn set_scale(&mut self, twice: (i64, i64), to: Scale) {
        // The corner at normal zoom, in 1/65536. A file may store any zoom value.
        let (x, y) = match self.lens {
            Some(_) => self.corner(),
            None => {
                let undone = |s: i32| match self.zoom {
                    ..=-2 => i64::from(to_i32(i64::from(s) * -i64::from(self.zoom))) * ONE,
                    2.. => i64::from(s) * ONE / i64::from(self.zoom),
                    _ => i64::from(s) * ONE,
                };
                (undone(self.scroll.0), undone(self.scroll.1))
            }
        };
        let shift = self.scale().step() - to.step();
        let (x, y) = (x + twice.0 * shift / 2, y + twice.1 * shift / 2);
        let Some(level) = to.level() else {
            (self.zoom, self.lens) = (
                0,
                Some(Lens {
                    scale: to,
                    part: (0, 0),
                }),
            );
            self.set_corner((x, y));
            return;
        };
        // The nearest pixel of the level's view space.
        let pixel = |c: i64| {
            let step = to.step();
            to_i32((c + step / 2).div_euclid(step))
        };
        (self.zoom, self.lens) = (level, None);
        self.scroll = (pixel(x), pixel(y));
    }

    /// One key-down message (9.1); `dir` is -1, 0 or 1 on each axis.
    pub(crate) fn key_scroll(&mut self, map: &Zoo, dir: (i32, i32)) {
        let (kx, ky) = self.settings.key;
        self.scroll_by(map, dir.0.wrapping_mul(kx), dir.1.wrapping_mul(ky));
    }

    /// One interface pass at time `now` (ms) with the pointer at `pointer` in the window, if it
    /// is inside it (9.2). Call it on every interface pass, with `None` while a terraform drag,
    /// the follow mode or an inactive window forbid scrolling (6.2): the edge timer advances
    /// then too. Only an open modal dialog stops the pass before the timer, so skip the call
    /// for that.
    pub(crate) fn edge_scroll(&mut self, map: &Zoo, now: u64, pointer: Option<(i32, i32)>) {
        let now = i64::try_from(now).unwrap_or(i64::MAX);
        if now < self.next_edge {
            return;
        }
        self.next_edge = now.saturating_add(i64::from(self.settings.delay));
        let Some((x, y)) = pointer else { return };
        let (w, h) = self.size;
        if x < 0 || y < 0 || x >= w || y >= h {
            return;
        }
        if self.fixes {
            // Symmetric band of `threshold` pixels, never narrower than the original's right and
            // bottom band, a step per axis.
            let t = self
                .settings
                .threshold
                .max(if self.fullscreen { FULL_BAND } else { BAND });
            let axis = |p: i32, len: i32, step: i32| match p {
                _ if p < t => -step,
                _ if p >= len.saturating_sub(t.max(0)) => step,
                _ => 0,
            };
            let (dx, dy) = (
                axis(x, w, self.settings.mouse),
                axis(y, h, self.settings.mouse_y),
            );
            self.scroll_by(map, dx, dy);
            return;
        }
        let step = self.settings.mouse;
        let band = if self.fullscreen { FULL_BAND } else { BAND };
        let axis = |p: i32, len: i32| match p {
            _ if p <= band => -step,
            _ if p >= len - band => step,
            _ => 0,
        };
        let (dx, dy) = (axis(x, w), axis(y, h));
        self.scroll_by(map, dx, dy);
    }

    /// A quarter turn: clockwise is rotation + 1 (8.2). `selected` is the world position
    /// `(x, y)` of the selected animal, guest or staff member, if any.
    pub(crate) fn rotate(&mut self, map: &Zoo, selected: Option<(i32, i32)>, clockwise: bool) {
        let turn = if clockwise { 1 } else { 3 };
        self.change(map, selected, |c| c.rotation = (c.rotation + turn) % 4);
    }

    /// Zoom in (+2) or out (-2); nothing at the limit, as the disabled button (8.3). Full screen
    /// at a width of 800 also refuses zoom in from normal size and above. Under a lens it is the
    /// next level that way.
    pub(crate) fn zoom(&mut self, map: &Zoo, selected: Option<(i32, i32)>, zoom_in: bool) {
        if let Some(lens) = self.lens {
            if zoom_in && self.narrow() && lens.scale > Scale::NORMAL {
                return;
            }
            let level = match (zoom_in, lens.scale > Scale::NORMAL) {
                (true, true) => 2,
                (false, false) => -2,
                _ => 0,
            };
            return self.change(map, selected, |c| (c.zoom, c.lens) = (level, None));
        }
        let (limit, step) = if zoom_in { (2, 2) } else { (-2, -2) };
        let refused = self.zoom == limit || (zoom_in && self.zoom == 0 && self.narrow());
        if !refused {
            self.change(map, selected, |c| c.zoom += step);
        }
    }

    /// Whether the zoom or the rotation changed since the last call (the objects are validated
    /// again, guest buildings 11.1.1).
    pub(crate) fn take_viewed(&mut self) -> bool {
        std::mem::take(&mut self.viewed)
    }

    /// Full screen with a view of 800 pixels in width (8.3): its zoom button does not go past
    /// normal size. A pinch does ([`Camera::rescale`]).
    pub(crate) fn narrow(&self) -> bool {
        self.fullscreen && self.size.0 == NARROW
    }

    /// The window goes to full screen or back. A view at zoom 2 or more that full screen does not
    /// offer is zoomed out to 0 with the steps of 8.1, `selected` as for `zoom` (8.3, 8.4 point 5).
    pub(crate) fn set_fullscreen(
        &mut self,
        map: &Zoo,
        selected: Option<(i32, i32)>,
        fullscreen: bool,
    ) {
        self.fullscreen = fullscreen;
        if self.narrow() && self.scale() > Scale::NORMAL {
            self.change(map, selected, |c| (c.zoom, c.lens) = (0, None));
        }
    }

    /// The steps of 8.1.
    fn change(&mut self, map: &Zoo, selected: Option<(i32, i32)>, apply: impl FnOnce(&mut Self)) {
        // 1. Remember the tile.
        let (rx, ry) = match selected {
            Some((x, y)) => (i64::from(x), i64::from(y)),
            None => {
                let p = self.centre_point(map);
                (p.0, p.1)
            }
        };
        let (tx, ty) = (rx / 64, ry / 64);
        let n = self.brush;
        let offset = n / 2 - i32::from(n % 2 == 0);
        let on_map =
            (0..i64::from(map.width)).contains(&tx) && (0..i64::from(map.height)).contains(&ty);
        if on_map
            && (tx, ty)
                != (
                    i64::from(self.selection.0 + offset),
                    i64::from(self.selection.1 + offset),
                )
        {
            let first =
                |t: i64, tiles: u32| to_i32(t - i64::from(offset)).min(tiles as i32 - n).max(0);
            self.selection = (first(tx, map.width), first(ty, map.height));
        }
        // 2. Change.
        let view = (self.zoom, self.rotation);
        let lensed = self.lens.is_some();
        apply(self);
        self.viewed |= (self.zoom, self.rotation) != view;
        // 3. Locate the tile.
        let (tx, ty) = (self.selection.0 + offset, self.selection.1 + offset);
        let z = u32::try_from(tx)
            .ok()
            .zip(u32::try_from(ty).ok())
            .and_then(|(x, y)| map.tile(x, y))
            .map_or(0, |t| ground_height(t, 32, 32));
        let (px, py) = project_zoomed(self.rotation, self.zoom, 64 * tx + 32, 64 * ty + 32, z);
        let (lx, ly) = (px - i64::from(self.scroll.0), py - i64::from(self.scroll.1));
        // 4. Keep or centre. The scrolls of two scales have nothing in common.
        let (w, h) = self.seen();
        let (w, h) = (i64::from(w), i64::from(h));
        let same_scale = lensed == self.lens.is_some();
        if same_scale && (0..=w).contains(&lx) && (0..=h).contains(&ly) {
            let dx = if lx < 64 {
                -64
            } else if lx > w - 64 {
                64
            } else {
                0
            };
            let dy = if ly < 32 {
                -32
            } else if ly > h - 32 {
                32
            } else {
                0
            };
            self.scroll = (
                self.scroll.0.wrapping_add(dx),
                self.scroll.1.wrapping_add(dy),
            );
        } else {
            self.centre_view(px, py);
        }
        // 5. Range check.
        self.check_range(map);
    }
}

/// The tile under a world position; a coordinate from -63 to -1 counts as tile 0 (5).
fn tile_at(map: &Zoo, wx: i64, wy: i64) -> Option<&crate::zoo::Tile> {
    let (tx, ty) = (wx / 64, wy / 64);
    if tx < 0 || ty < 0 {
        return None;
    }
    map.tile(u32::try_from(tx).ok()?, u32::try_from(ty).ok()?)
}

#[cfg(test)]
mod tests;
