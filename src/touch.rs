//! Touch input: what fingers on a screen ask of the game, as the mouse would, and pans of the map.
//! The window turns each finger event into a [`Finger`] (positions in points of the window) and
//! reads back [`Gesture`]s. No SDL here.
//!
//! - One finger that lifts before [`HOLD_MS`] without leaving [`SLOP`] is a tap: the pointer goes
//!   there and the left button goes down and up. A second tap within [`DOUBLE_MS`] and
//!   [`DOUBLE_SLOP`] of the first is a double click.
//! - One finger that stays [`HOLD_MS`] without leaving [`SLOP`] is a long press: the right button.
//! - One finger that leaves [`SLOP`] first is a drag. Where a [`Target`] says it drags (off the
//!   map, or with a tool held and no Pencil used) the left button goes down where it began and up
//!   where it lifts, the pointer following (a path or a fence is drawn that way). On the map
//!   otherwise it pans the view: the ground stays under the finger, and glides to a stop after a
//!   flick. A finger that lands on the map while it glides stops it, and makes no click.
//! - Two fingers pan the map as the point between them moves. They rotate the view when the line
//!   between them turns by [`TWIST`], one quarter turn each time. Once their distance has changed by
//!   [`PINCH`] the map also follows it, at any size between zoomed out and zoomed in, about the
//!   point between them, and stays at the size where they leave it; left within [`SETTLE`] of one of
//!   the three zoom levels it glides to that level. The fingers that remain after it do nothing until
//!   all are up.
//!
//! The two fingers report one at a time: after the first of them a pan or a twist seems to change
//! their distance, and the second puts it back. So what cannot be undone (the start of a zoom, a
//! limit that moves the reference) counts only what two moves in a row agree on.
//!
//! The Apple Pencil is one more finger of its own [`Touch`] (tap, long press, drag), so that it
//! never pans and never makes a scroll with a palm; a palm that rests while it is down does
//! nothing (the window cancels the fingers when the pencil lands and drops the ones that come
//! after). Once the Pencil has been used, the fingers do not drag a tool any more.
//!
//! A touch screen also makes mouse events (`which` is [`MOUSE_ID`]) for the same fingers: the
//! window drops them ([`is_touch_mouse`]), so that nothing counts twice.

use std::f32::consts::{PI, TAU};

/// The `which` of the mouse events that a touch screen makes (SDL's `SDL_TOUCH_MOUSEID`).
pub const MOUSE_ID: u32 = u32::MAX;
/// How long a finger must stay still for a long press, in milliseconds.
pub const HOLD_MS: u64 = 500;
/// How far a finger may move and still be a tap or a long press, in points.
pub const SLOP: f32 = 10.0;
/// How far a second tap may be from the first for a double click, in points.
pub const DOUBLE_SLOP: f32 = 24.0;
/// How soon a second tap must begin after the first for a double click, in milliseconds.
pub const DOUBLE_MS: u64 = 400;
/// The change of the distance between two fingers, as a ratio either way of what it was when they
/// landed, past which they zoom the map.
pub const PINCH: f32 = 1.08;
/// How near a zoom level (as a ratio) the fingers must leave the map for it to glide there.
pub const SETTLE: f32 = 1.07;
/// How long that glide takes, in milliseconds.
pub const SETTLE_MS: u64 = 160;
/// The zoom levels: the map zoomed out, at normal size and zoomed in.
const LEVELS: [f32; 3] = [0.5, 1.0, 2.0];
/// The smallest and largest scale of a pinch: just inside the outer levels, so that the map does
/// not switch between two drawings at a limit.
const MIN_SCALE: f32 = 0.5001;
const MAX_SCALE: f32 = 1.9999;
/// How far past a limit, as a ratio, the fingers are before they take their reference with them
/// (more than the rounding of a distance that a pan leaves as it was).
const PAST: f32 = 1.001;
/// How far the view may be from the scale last asked and still have taken it (more than the rounding
/// of a scale on its way to the game and back).
const TAKEN: f32 = 0.001;
/// The turn of the line between two fingers that is one quarter turn of the view, in degrees.
pub const TWIST: f32 = 45.0;
/// The largest pan delta one event may emit on an axis, in points, so a wild position stays
/// bounded.
pub const MAX_PAN: f32 = 4096.0;
/// Window of recent finger positions used to estimate release velocity, in milliseconds.
const SAMPLE_WINDOW_MS: u64 = 80;
/// Maximum pause before lifting for a flick to coast, in milliseconds.
const COAST_STALE_MS: u64 = 60;
/// Minimum span between oldest and newest sample to estimate velocity, in milliseconds.
const COAST_MIN_SPAN_MS: u64 = 10;
/// Minimum release speed (points/s) that starts momentum coasting.
const COAST_MIN_SPEED: f32 = 150.0;
/// Maximum release speed (points/s) allowed for coasting.
const COAST_MAX_SPEED: f32 = 4000.0;
/// Speed (points/s) below which coasting stops.
const COAST_STOP_SPEED: f32 = 20.0;
/// Exponential deceleration time constant for coasting, in seconds.
const COAST_TAU_S: f32 = 0.18;
/// Cap on one coasting tick interval, in milliseconds, so a suspend never jumps.
const COAST_MAX_DT_MS: u64 = 100;

/// Whether a mouse event from the device `which` is made by a touch screen.
pub fn is_touch_mouse(which: u32) -> bool {
    which == MOUSE_ID
}

/// What happened to a finger.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    Down,
    Move,
    Up,
    /// The system took the finger away (a call, a swipe from the edge).
    Cancel,
}

/// One finger event: which finger, where (points of the window) and when (milliseconds).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Finger {
    pub phase: Phase,
    pub id: u64,
    pub at: (f32, f32),
    pub ms: u64,
}

/// What the game is asked to do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Gesture {
    /// The pointer goes here.
    Move(f32, f32),
    /// The left button goes down here.
    Press(f32, f32),
    /// The left button goes up here.
    Release(f32, f32),
    /// The right button is clicked here.
    Right(f32, f32),
    /// The left button goes down here for the second time of a double click.
    Double(f32, f32),
    /// Smooth scroll of the map view in window points (negative of finger displacement).
    Pan(f32, f32),
    /// The map at this scale (1 is normal zoom), the ground under this point staying there.
    Scale { at: (f32, f32), to: f32 },
    /// One quarter turn of the view, clockwise (as the fingers turn) or not.
    Rotate(bool),
}

/// What a finger that drags is over, which decides whether it drags with the left button or pans
/// the view.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Target {
    /// Off the map (a panel, a menu, a dialog, a scroll bar): a left-button drag.
    #[default]
    Panel,
    /// The map, with no tool held: the finger pans.
    Map,
    /// The map, with a tool held: a left-button drag, unless a Pencil has been used.
    Tool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode {
    /// One finger, still within the slop.
    Waiting,
    /// One finger dragging with the left button down.
    Drag,
    /// One finger panning the view.
    Pan,
    /// Two fingers panning, zooming and turning, or the fingers left after a scroll, a long press
    /// or a cancel.
    Scroll,
    Done,
}

/// Active momentum coast after lifting a panning finger: velocity in scroll points/s and the last
/// timestamp it was stepped at.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Coast {
    vel: (f32, f32),
    ms: u64,
}

/// The first two fingers: how far apart they were when they came together and at their last move,
/// and the angle of the line between them then, in radians.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Pair {
    landed: f32,
    dist: f32,
    angle: f32,
}

/// Two fingers that zoom: the scale is `from` when they are `dist` apart and follows their
/// distance, `to` being what was last asked.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pinch {
    from: f32,
    dist: f32,
    to: f32,
}

/// The glide to a zoom level after a pinch, about the point `at`, which began at `ms`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Settle {
    at: (f32, f32),
    from: f32,
    to: f32,
    ms: u64,
}

/// The fingers on the screen and what they are doing.
#[derive(Debug)]
pub struct Touch {
    /// The fingers down, in the order they came, with their position.
    down: Vec<(u64, (f32, f32))>,
    mode: Mode,
    /// Where the first finger came down, and when.
    start: ((f32, f32), u64),
    /// The middle point of the panning finger(s) at the last event.
    middle: (f32, f32),
    /// Recent `(position, ms)` samples during a 1-finger pan, for release velocity.
    samples: Vec<((f32, f32), u64)>,
    /// Active post-release glide, if any.
    coast: Option<Coast>,
    /// The first finger landed while the view was gliding.
    caught: bool,
    /// The first two fingers, and the turn of the line between them since the last quarter turn.
    pair: Pair,
    twist: f32,
    /// Set once the pair zooms.
    pinch: Option<Pinch>,
    /// The glide after a pinch that ended near a level.
    settle: Option<Settle>,
    /// The last tap: where and when it began. A second one near it and soon is a double click.
    tapped: Option<((f32, f32), u64)>,
    /// What a finger that drags is over; the window sets it before each event.
    pub target: Target,
    /// The Pencil has been used: the fingers only navigate.
    pub pencil_used: bool,
    /// The scale of the view (1 is normal zoom); the window sets it after each pass. `None` (no
    /// map) never zooms.
    pub scale: Option<f32>,
}

impl Default for Touch {
    fn default() -> Self {
        Touch {
            down: Vec::new(),
            mode: Mode::Done,
            start: ((0.0, 0.0), 0),
            middle: (0.0, 0.0),
            samples: Vec::new(),
            coast: None,
            caught: false,
            pair: Pair::default(),
            twist: 0.0,
            pinch: None,
            settle: None,
            tapped: None,
            target: Target::Panel,
            pencil_used: false,
            scale: None,
        }
    }
}

/// A position that is a number, else the origin: a NaN or an infinity never reaches the game.
fn clean(at: (f32, f32)) -> (f32, f32) {
    let fix = |n: f32| if n.is_finite() { n } else { 0.0 };
    (fix(at.0), fix(at.1))
}

fn beyond(a: (f32, f32), b: (f32, f32), limit: f32) -> bool {
    (a.0 - b.0).hypot(a.1 - b.1) > limit
}

fn far(a: (f32, f32), b: (f32, f32)) -> bool {
    beyond(a, b, SLOP)
}

fn clamp_pan(n: f32) -> f32 {
    if n.is_finite() {
        n.clamp(-MAX_PAN, MAX_PAN)
    } else {
        0.0
    }
}

impl Touch {
    /// Takes a finger event; the gestures it makes are added to `out`.
    pub fn note(&mut self, finger: Finger, out: &mut Vec<Gesture>) {
        let known = self.down.iter().position(|d| d.0 == finger.id);
        // A cancel carries no position worth trusting (a pen going out of range gives the
        // origin): the finger lets go where it was last seen.
        let at = match (finger.phase, known) {
            (Phase::Cancel, Some(i)) => self.down[i].1,
            _ => clean(finger.at),
        };
        match (finger.phase, known) {
            (Phase::Down, None) => self.begin(finger.id, at, finger.ms, out),
            (Phase::Move, Some(i)) => {
                // Of two or more fingers, only a new position of one of the first two is a move
                // of the pair: anything else would pass for the second move that agrees.
                let still = self.mode == Mode::Scroll && (i >= 2 || self.down[i].1 == at);
                self.down[i].1 = at;
                if !still {
                    self.moved(finger.ms, out);
                }
            }
            (Phase::Up | Phase::Cancel, Some(i)) => {
                self.down.remove(i);
                let up = finger.phase == Phase::Up;
                if self.down.len() < 2 {
                    self.end_pinch(finger.ms, up, out);
                } else if i < 2 {
                    // The pair of the scroll changed: its middle is new, not a move.
                    self.middle = self.middle_of();
                    self.new_pair();
                }
                if !up {
                    self.end_settle(out);
                }
                self.lift(at, finger.ms, up, out);
            }
            // A finger the touch does not know (a second Down, a Move or Up with no Down).
            _ => {}
        }
    }

    /// Whether a finger is down.
    pub fn busy(&self) -> bool {
        !self.down.is_empty()
    }

    /// Whether the view still moves with no finger moving it: it coasts after a flick, or glides
    /// to a zoom level after a pinch. The loop keeps a quick pace meanwhile.
    pub fn coasting(&self) -> bool {
        self.coast.is_some() || self.settle.is_some()
    }

    /// Every finger down is cancelled: a drag lets go of the left button, nothing else clicks. A
    /// pinch, or the glide after one, ends at once.
    pub fn cancel(&mut self, out: &mut Vec<Gesture>) {
        self.coast = None;
        self.samples.clear();
        self.end_settle(out);
        for (id, at) in self.down.clone() {
            self.note(
                Finger {
                    phase: Phase::Cancel,
                    id,
                    at,
                    ms: 0,
                },
                out,
            );
        }
    }

    /// Time passes: a finger that has stayed still long enough makes a long press, an active flick
    /// glides smoothly to a stop, and the map glides to its level after a pinch.
    pub fn tick(&mut self, ms: u64, out: &mut Vec<Gesture>) {
        self.glide(ms, out);
        if self.mode == Mode::Waiting
            && !self.catches()
            && ms.saturating_sub(self.start.1) >= HOLD_MS
        {
            let (x, y) = self.start.0;
            out.extend([Gesture::Move(x, y), Gesture::Right(x, y)]);
            self.mode = Mode::Scroll;
        }
        let Some(mut coast) = self.coast else {
            return;
        };
        if ms <= coast.ms {
            return;
        }
        let dt_ms = ms.saturating_sub(coast.ms).min(COAST_MAX_DT_MS);
        let dt_s = dt_ms as f32 / 1000.0;
        let decay = (-dt_s / COAST_TAU_S).exp();
        let factor = COAST_TAU_S * (1.0 - decay);
        let dx = clamp_pan(coast.vel.0 * factor);
        let dy = clamp_pan(coast.vel.1 * factor);
        if dx != 0.0 || dy != 0.0 {
            out.push(Gesture::Pan(dx, dy));
        }
        coast.vel = (coast.vel.0 * decay, coast.vel.1 * decay);
        coast.ms = ms;
        self.coast = (coast.vel.0.hypot(coast.vel.1) >= COAST_STOP_SPEED).then_some(coast);
    }

    fn begin(&mut self, id: u64, at: (f32, f32), ms: u64, out: &mut Vec<Gesture>) {
        let glided = self.coasting();
        self.coast = None;
        self.samples.clear();
        self.end_settle(out);
        self.down.push((id, at));
        match self.down.len() {
            1 => {
                self.caught = glided;
                self.mode = Mode::Waiting;
                self.start = (at, ms);
                out.push(Gesture::Move(at.0, at.1));
            }
            2 => {
                if self.mode == Mode::Drag {
                    let (x, y) = self.down[0].1;
                    out.push(Gesture::Release(x, y));
                }
                self.mode = Mode::Scroll;
                self.middle = self.middle_of();
                self.new_pair();
                self.twist = 0.0;
                self.tapped = None;
            }
            _ => {}
        }
    }

    /// The middle of the first two fingers, or the only finger.
    fn middle_of(&self) -> (f32, f32) {
        let a = self.down[0].1;
        let b = self.down.get(1).map_or(a, |d| d.1);
        ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0)
    }

    /// The distance and the angle (clockwise on the screen, in radians) from the first of two
    /// fingers to the second.
    fn pair_of(&self) -> (f32, f32) {
        let (a, b) = (self.down[0].1, self.down[1].1);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        (dx.hypot(dy), dy.atan2(dx))
    }

    /// Whether the finger only stops the glide of the map. One on a panel clicks as always; where
    /// it is, the target tells from the pass after it landed.
    fn catches(&self) -> bool {
        self.caught && self.target != Target::Panel
    }

    /// The first two fingers are a new pair: a zoom that goes on counts from where it is.
    fn new_pair(&mut self) {
        let (dist, angle) = self.pair_of();
        self.pair = Pair {
            landed: dist,
            dist,
            angle,
        };
        self.pinch = self.pinch.filter(|_| dist >= 1.0).map(|p| Pinch {
            from: p.to,
            dist,
            ..p
        });
    }

    /// Whether a finger that leaves the slop drags with the left button, else pans.
    fn drags(&self) -> bool {
        match self.target {
            Target::Panel => true,
            Target::Map => false,
            Target::Tool => !self.pencil_used,
        }
    }

    /// A move of one of the first two fingers: a quarter turn or a pan, then the scale about the
    /// new middle point, so that the ground under the old one is under the new one.
    fn scroll(&mut self, ms: u64, out: &mut Vec<Gesture>) {
        let (dist, angle) = self.pair_of();
        let before = std::mem::replace(&mut self.pair.dist, dist);
        // Fingers on one point have no angle and no ratio: wait for them to part.
        let known = |d: f32| d.is_finite() && d >= 1.0;
        let apart = known(dist) && known(before);
        // The drift of the middle during a twist does not nudge the camera as the turn fires.
        if self.turned(angle, apart, out) {
            self.middle = self.middle_of();
        } else {
            self.pan(ms, false, out);
        }
        if apart {
            // Fingers that landed on one point count from where they have parted.
            if !known(self.pair.landed) {
                self.pair.landed = dist;
            }
            self.zoom(dist, before, out);
        }
    }

    /// The view turns when the line between the fingers has turned enough since the last time.
    fn turned(&mut self, angle: f32, apart: bool, out: &mut Vec<Gesture>) -> bool {
        self.twist += (angle - self.pair.angle + PI).rem_euclid(TAU) - PI;
        self.pair.angle = angle;
        let turned = apart && self.twist.abs() >= TWIST.to_radians();
        if turned {
            out.push(Gesture::Rotate(self.twist > 0.0));
            self.twist = 0.0;
        }
        turned
    }

    /// The map follows the fingers' distance, `dist` now and `before` at the move before.
    fn zoom(&mut self, dist: f32, before: f32, out: &mut Vec<Gesture>) {
        let Some(view) = self.scale else {
            return;
        };
        let Some(mut pinch) = self.pinch else {
            let landed = self.pair.landed;
            let (least, most) = (dist.min(before), dist.max(before));
            let spread = (least >= landed * PINCH).then_some(least);
            let pinched = (most * PINCH <= landed).then_some(most);
            self.pinch = spread.or(pinched).map(|dist| Pinch {
                from: view,
                dist,
                to: view,
            });
            return;
        };
        // The game does not take every scale (a limit of its own, an open question): the fingers go
        // on from the one it has.
        if (view - pinch.to).abs() > TAKEN {
            (pinch.from, pinch.dist, pinch.to) = (view, before, view);
        }
        // A view on an outer level has that level as its limit: it keeps its own drawing while
        // the fingers push past it.
        let least = if view <= LEVELS[0] { view } else { MIN_SCALE };
        let most = if view >= LEVELS[2] { view } else { MAX_SCALE };
        // Past a limit the reference goes with the fingers: turning back zooms at once (within one
        // report of a finger).
        let both = [dist, before].map(|d| pinch.from * d / pinch.dist);
        if both.iter().all(|&r| r > most * PAST) {
            (pinch.from, pinch.dist) = (most, dist.min(before));
        } else if both.iter().all(|&r| r * PAST < least) {
            (pinch.from, pinch.dist) = (least, dist.max(before));
        }
        let to = (pinch.from * dist / pinch.dist).clamp(least, most);
        let changed = to != pinch.to;
        self.pinch = Some(Pinch { to, ..pinch });
        if changed {
            self.ask(self.middle, to, out);
        }
    }

    /// Asks for the scale `to` about `at`, which the view then has until the window says else.
    fn ask(&mut self, at: (f32, f32), to: f32, out: &mut Vec<Gesture>) {
        self.scale = self.scale.map(|_| to);
        out.push(Gesture::Scale { at, to });
    }

    /// The pair of a pinch is gone: near a level the map goes there, gliding if the finger was
    /// lifted (`glide`), at once if it was taken away.
    fn end_pinch(&mut self, ms: u64, glide: bool, out: &mut Vec<Gesture>) {
        let Some(Pinch { to, .. }) = self.pinch.take() else {
            return;
        };
        let near = |level: &f32| to.max(*level) <= to.min(*level) * SETTLE;
        let Some(level) = LEVELS.into_iter().find(near).filter(|&level| level != to) else {
            return;
        };
        self.settle = Some(Settle {
            at: self.middle,
            from: to,
            to: level,
            ms,
        });
        if !glide {
            self.end_settle(out);
        }
    }

    /// The glide ends on its level at once.
    fn end_settle(&mut self, out: &mut Vec<Gesture>) {
        if let Some(settle) = self.settle.take() {
            self.ask(settle.at, settle.to, out);
        }
    }

    /// A step of the glide to a level, easing out.
    fn glide(&mut self, ms: u64, out: &mut Vec<Gesture>) {
        let Some(settle) = self.settle.filter(|s| ms > s.ms) else {
            return;
        };
        let left = 1.0 - (ms - settle.ms).min(SETTLE_MS) as f32 / SETTLE_MS as f32;
        if left > 0.0 {
            let to = settle.to + (settle.from - settle.to) * left * left * left;
            self.ask(settle.at, to, out);
        } else {
            self.end_settle(out);
        }
    }

    fn moved(&mut self, ms: u64, out: &mut Vec<Gesture>) {
        match (self.mode, self.down.len()) {
            (Mode::Waiting, 1) => {
                let at = self.down[0].1;
                if far(at, self.start.0) {
                    self.tapped = None;
                    if self.drags() {
                        let (x, y) = self.start.0;
                        out.extend([Gesture::Move(x, y), Gesture::Press(x, y)]);
                        out.push(Gesture::Move(at.0, at.1));
                        self.mode = Mode::Drag;
                    } else {
                        // Start panning smoothly at the slop boundary so crossing SLOP does not
                        // snap the map by 10 points.
                        self.mode = Mode::Pan;
                        let (dx, dy) = (at.0 - self.start.0.0, at.1 - self.start.0.1);
                        let dist = dx.hypot(dy);
                        let k = SLOP / dist;
                        self.middle = (self.start.0.0 + dx * k, self.start.0.1 + dy * k);
                        self.samples.clear();
                        self.samples.push((self.middle, self.start.1));
                        self.pan(ms, true, out);
                    }
                }
            }
            (Mode::Drag, 1) => out.push(Gesture::Move(self.down[0].1.0, self.down[0].1.1)),
            (Mode::Pan, 1) => self.pan(ms, true, out),
            (Mode::Scroll, n) if n >= 2 => self.scroll(ms, out),
            _ => {}
        }
    }

    /// The view follows the middle of the fingers pixel-for-pixel in window points.
    fn pan(&mut self, ms: u64, record: bool, out: &mut Vec<Gesture>) {
        let now = self.middle_of();
        let dx = clamp_pan(-(now.0 - self.middle.0));
        let dy = clamp_pan(-(now.1 - self.middle.1));
        self.middle = now;
        if record {
            let cutoff = ms.saturating_sub(SAMPLE_WINDOW_MS);
            self.samples.retain(|&(_, t)| t >= cutoff && t <= ms);
            self.samples.push((now, ms));
        }
        if dx != 0.0 || dy != 0.0 {
            out.push(Gesture::Pan(dx, dy));
        }
    }

    /// Computes initial coast velocity from recent 1-finger pan samples, if the lift was a flick.
    fn release_coast(&self, ms: u64) -> Option<Coast> {
        let &(last_pos, last_ms) = self.samples.last()?;
        if ms.saturating_sub(last_ms) > COAST_STALE_MS {
            return None;
        }
        let cutoff = last_ms.saturating_sub(SAMPLE_WINDOW_MS);
        let &(first_pos, first_ms) = self.samples.iter().find(|&&(_, t)| t >= cutoff)?;
        let span = last_ms.saturating_sub(first_ms);
        if span < COAST_MIN_SPAN_MS {
            return None;
        }
        let dt_s = span as f32 / 1000.0;
        let (vx, vy) = (
            (first_pos.0 - last_pos.0) / dt_s,
            (first_pos.1 - last_pos.1) / dt_s,
        );
        let speed = vx.hypot(vy);
        if !speed.is_finite() || speed < COAST_MIN_SPEED {
            return None;
        }
        let scale = (COAST_MAX_SPEED / speed).min(1.0);
        Some(Coast {
            vel: (vx * scale, vy * scale),
            ms,
        })
    }

    fn lift(&mut self, at: (f32, f32), ms: u64, up: bool, out: &mut Vec<Gesture>) {
        match self.mode {
            Mode::Waiting if up && self.catches() => self.tapped = None,
            Mode::Waiting if up => {
                let (at, ms) = self.start;
                let double = self.tapped.is_some_and(|(then, when)| {
                    ms.saturating_sub(when) <= DOUBLE_MS && !beyond(at, then, DOUBLE_SLOP)
                });
                self.tapped = if double { None } else { Some(self.start) };
                let (x, y) = at;
                out.extend([
                    Gesture::Move(x, y),
                    if double {
                        Gesture::Double(x, y)
                    } else {
                        Gesture::Press(x, y)
                    },
                    Gesture::Release(x, y),
                ]);
            }
            Mode::Drag => out.push(Gesture::Release(at.0, at.1)),
            Mode::Pan if up && self.down.is_empty() => {
                self.coast = self.release_coast(ms);
            }
            _ => {}
        }
        self.samples.clear();
        if self.mode != Mode::Waiting || !up {
            self.tapped = None;
        }
        // The finger left after two does nothing more.
        self.mode = if self.down.is_empty() {
            Mode::Done
        } else {
            Mode::Scroll
        };
    }
}

#[cfg(test)]
mod pinch_tests;
#[cfg(test)]
mod tests;
