//! Touch input: what fingers on a screen ask of the game, as the mouse and the scroll keys would.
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
//!   otherwise it pans the view smoothly pixel-for-pixel, and coasts to a gentle stop after a
//!   brisk flick.
//! - Two fingers pan the map smoothly as their midpoint moves. They also zoom (the distance
//!   between them changes by [`PINCH`]) and rotate (the line between them turns by [`TWIST`]), one
//!   step each time. The fingers that remain after it do nothing until all are up.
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
/// The change of the distance between two fingers that is one zoom step: a spread or a pinch to
/// this ratio of the distance at the last step.
pub const PINCH: f32 = 1.5;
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
    /// One zoom step, in (spread) or out (pinch).
    Zoom(bool),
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
    /// The distance and the angle (radians) of the first two fingers at the last zoom step and
    /// at the last move, and the turn since the last quarter turn.
    pair: (f32, f32),
    twist: f32,
    /// The last tap: where and when it began. A second one near it and soon is a double click.
    tapped: Option<((f32, f32), u64)>,
    /// What a finger that drags is over; the window sets it before each event.
    pub target: Target,
    /// The Pencil has been used: the fingers only navigate.
    pub pencil_used: bool,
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
            pair: (0.0, 0.0),
            twist: 0.0,
            tapped: None,
            target: Target::Panel,
            pencil_used: false,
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
                self.down[i].1 = at;
                self.moved(finger.ms, out);
            }
            (Phase::Up | Phase::Cancel, Some(i)) => {
                self.down.remove(i);
                // The pair of the scroll changed: its middle is new, not a move.
                if i < 2 && self.down.len() >= 2 {
                    self.middle = self.middle_of();
                    self.pair = self.pair_of();
                }
                self.lift(at, finger.ms, finger.phase == Phase::Up, out);
            }
            // A finger the touch does not know (a second Down, a Move or Up with no Down).
            _ => {}
        }
    }

    /// Whether a finger is down.
    pub fn busy(&self) -> bool {
        !self.down.is_empty()
    }

    /// Whether the view is coasting after a flick.
    pub fn coasting(&self) -> bool {
        self.coast.is_some()
    }

    /// Every finger down is cancelled: a drag lets go of the left button, nothing else clicks.
    pub fn cancel(&mut self, out: &mut Vec<Gesture>) {
        self.coast = None;
        self.samples.clear();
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

    /// Time passes: a finger that has stayed still long enough makes a long press, and an active
    /// flick glides smoothly to a stop.
    pub fn tick(&mut self, ms: u64, out: &mut Vec<Gesture>) {
        if self.mode == Mode::Waiting && ms.saturating_sub(self.start.1) >= HOLD_MS {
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
        self.coast = None;
        self.samples.clear();
        self.down.push((id, at));
        match self.down.len() {
            1 => {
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
                self.pair = self.pair_of();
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

    /// Whether a finger that leaves the slop drags with the left button, else pans.
    fn drags(&self) -> bool {
        match self.target {
            Target::Panel => true,
            Target::Map => false,
            Target::Tool => !self.pencil_used,
        }
    }

    /// The pair of fingers zooms or turns the view when it has changed enough since the last time.
    /// Returns whether a zoom or rotation fired.
    fn pinch(&mut self, out: &mut Vec<Gesture>) -> bool {
        let made = out.len();
        let (dist, angle) = self.pair_of();
        let (last, before) = self.pair;
        self.twist += (angle - before + PI).rem_euclid(TAU) - PI;
        self.pair.1 = angle;
        // Fingers on one point have no angle: wait for them to part.
        if dist < 1.0 || last < 1.0 {
            self.pair.0 = dist;
            return false;
        }
        let zoom = if dist >= last * PINCH {
            Some(true)
        } else if dist * PINCH <= last {
            Some(false)
        } else {
            None
        };
        if let Some(zoom_in) = zoom {
            out.push(Gesture::Zoom(zoom_in));
            self.pair.0 = dist;
        }
        let turn = TWIST.to_radians();
        if self.twist.abs() >= turn {
            out.push(Gesture::Rotate(self.twist > 0.0));
            self.twist = 0.0;
        }
        out.len() > made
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
            (Mode::Scroll, n) if n >= 2 => {
                // Check zoom/rotate first so the midpoint drift during a pinch or twist does not
                // nudge the camera on the frame it fires.
                if self.pinch(out) {
                    self.middle = self.middle_of();
                } else {
                    self.pan(ms, false, out);
                }
            }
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
mod tests;
