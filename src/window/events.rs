//! What the window tells through its events, and whether it is asleep.

use rustyzoo::app::{Command, Mouse};
use rustyzoo::text::to_cp1252;
use rustyzoo::touch::{self, Finger, Gesture, Phase, Touch};
use sdl3::event::{Event, WindowEvent};
use sdl3::mouse::MouseButton;
use sdl3::video::WindowFlags;

use crate::input;

/// Whether the window is hidden or minimised, or full screen without the focus (main loop 3.2),
/// from its flags. The flags are read, not followed
/// through the events: a restore that comes as another event cannot leave the loop asleep.
pub fn asleep(flags: WindowFlags) -> bool {
    flags.intersects(WindowFlags::HIDDEN | WindowFlags::MINIMIZED)
        || (flags.contains(WindowFlags::FULLSCREEN) && !focused(flags))
}

/// Whether the window has the input focus, from its flags (read, like [`asleep`]). A hidden or
/// minimised window has none.
pub fn focused(flags: WindowFlags) -> bool {
    flags.contains(WindowFlags::INPUT_FOCUS)
}

/// Whether the picture is drawn again after `event`, even if it is the same: the window was exposed
/// or resized, its safe area, pixel density or display scale changed, the display was turned or
/// changed its mode, or the window became active (what was drawn before may be lost). The binding does not name the safe area, display scale and Metal
/// view events: they come as unknown events.
pub fn moves_picture(event: &Event) -> bool {
    use sdl3::sys::events as sys;
    match event {
        Event::Window { win_event, .. } => matches!(
            win_event,
            WindowEvent::Exposed
                | WindowEvent::FocusGained
                | WindowEvent::Restored
                | WindowEvent::Resized(..)
                | WindowEvent::PixelSizeChanged(..)
                | WindowEvent::DisplayChanged(..)
        ),
        Event::Display { .. } => true,
        Event::Unknown { type_, .. } => [
            sys::SDL_EVENT_WINDOW_SAFE_AREA_CHANGED,
            sys::SDL_EVENT_WINDOW_DISPLAY_SCALE_CHANGED,
            sys::SDL_EVENT_WINDOW_METAL_VIEW_RESIZED,
        ]
        .iter()
        .any(|t| u32::from(*t) == *type_),
        _ => false,
    }
}

/// Whether `event` tells that the on-screen keyboard was hidden. The binding does not name it.
pub fn keyboard_hidden(event: &Event) -> bool {
    matches!(event, Event::Unknown { type_, .. }
        if *type_ == u32::from(sdl3::sys::events::SDL_EVENT_SCREEN_KEYBOARD_HIDDEN))
}

/// Whether the maximise button of the title bar was pressed on a windowed game, from the flags
/// of the window (read, like [`asleep`]): the game then goes to full screen (input 3.4).
pub fn maximised(flags: WindowFlags, fullscreen: bool) -> bool {
    !fullscreen && flags.contains(WindowFlags::MAXIMIZED)
}

/// A mouse message in points of the window, kept until the loop knows where the picture is.
#[derive(Debug, PartialEq)]
pub enum Raw {
    TouchFences(bool),
    Move(f32, f32),
    Down(f32, f32),
    /// The second press of a double click.
    Double(f32, f32),
    Up(f32, f32),
    /// The right button went up.
    Right(f32, f32),
    Wheel(i32),
    /// The pointer is gone from the map: the Pencil left its range.
    Leave,
}

/// What the window tells through its events.
#[derive(Default)]
pub struct State {
    /// The system asks to draw the window again.
    pub exposed: bool,
    /// Alt+Enter was released.
    pub toggle: bool,
    /// The window went to another display.
    pub display_changed: bool,
    /// The alternate cursors are on (Ctrl+C switches them, input 3.2).
    pub alternate: bool,
    /// The game has an interface: the mouse, the keys it reads and the typed characters become
    /// commands.
    pub interface: bool,
    /// The mouse messages of the left button, the right button's release, the pointer and the wheel, in order.
    pub mouse: Vec<Raw>,
    /// Accumulated touch pan delta in window points for the current turn.
    pub pan: (f32, f32),
    /// Sub-pixel game-pixel remainder carried across turns while panning or coasting.
    pub pan_carry: (f32, f32),
    /// The last scale the fingers asked for in the current turn, and the window point that keeps
    /// its ground. A scale is absolute, so the last one is all that counts.
    pub scale: Option<((f32, f32), f32)>,
    /// A script drives the run: the real mouse is ignored, as a headless run has none (its
    /// moves and clicks would land between the script's `mouse` and `down`).
    pub scripted: bool,
    /// The pointer is not a mouse's: a finger has landed since a real mouse moved or clicked (or,
    /// in the browser, none has yet). The mouse that SDL makes of a finger stays where the finger
    /// was, so the view does not scroll under it at the edge of the screen.
    pub no_mouse: bool,
    pub ipad_fences: Option<bool>,
    /// The gamepads of the enhanced profile, which add to the mouse messages and the commands.
    pub pad: Option<super::pad::Pad>,
    /// The fingers on a touch screen.
    pub touch: Touch,
    /// The Apple Pencil, as one finger of its own. It reads the pen events when `pen` is set.
    pub pencil: Touch,
    /// The pen events are the pencil: SDL makes no mouse or touch events for it ([`own_pen`]).
    pub pen: bool,
    /// The size of the window in points, which the finger positions (0 to 1) are scaled by.
    pub points: (f32, f32),
    /// The on-screen keyboard was hidden (with its own hide key, or by the game), until the game
    /// reads it.
    pub keyboard_hidden: bool,
    /// The keys of the viewers ([`input::viewer_keys`]) pressed since the last pass.
    pub viewer_keys: (bool, bool),
}

/// A finger event as a [`Finger`], its position in points of a window of size `points`. A finger
/// with no window (a trackpad's) is no touch: it gives none.
fn finger(event: &Event, points: (f32, f32)) -> Option<Finger> {
    let (phase, id, x, y, timestamp) = match *event {
        Event::FingerDown {
            finger_id,
            x,
            y,
            timestamp,
            window_id: 1..,
            ..
        } => (Phase::Down, finger_id, x, y, timestamp),
        Event::FingerMotion {
            finger_id,
            x,
            y,
            timestamp,
            window_id: 1..,
            ..
        } => (Phase::Move, finger_id, x, y, timestamp),
        Event::FingerUp {
            finger_id,
            x,
            y,
            timestamp,
            window_id: 1..,
            ..
        } => (Phase::Up, finger_id, x, y, timestamp),
        Event::FingerCanceled {
            finger_id,
            x,
            y,
            timestamp,
            window_id: 1..,
            ..
        } => (Phase::Cancel, finger_id, x, y, timestamp),
        _ => return None,
    };
    let ms = timestamp / 1_000_000;
    Some(Finger {
        phase,
        id,
        at: (x * points.0, y * points.1),
        ms,
    })
}

/// On iOS the Apple Pencil is read from the pen events alone: SDL's mouse and touch events for the
/// pen (one click each, the touch one beside the fingers) are turned off. Elsewhere a pen tablet
/// stays a mouse. Tells whether the pen events are the pencil.
pub fn own_pen() -> bool {
    use sdl3::hint::{Hint, set_with_priority};
    cfg!(target_os = "ios")
        && ["SDL_PEN_MOUSE_EVENTS", "SDL_PEN_TOUCH_EVENTS"]
            .iter()
            .all(|name| set_with_priority(name, "0", &Hint::Override))
}

/// A pen event as a [`Finger`] (its position is in points already): the tip down, moving, up, or
/// out of range (a cancel). The eraser end and a pen with no window give none.
fn pencil(event: &Event) -> Option<Finger> {
    let (phase, which, x, y, timestamp) = match *event {
        Event::PenDown {
            which,
            x,
            y,
            timestamp,
            window: 1..,
            eraser: false,
        } => (Phase::Down, which, x, y, timestamp),
        Event::PenMotion {
            which,
            x,
            y,
            timestamp,
            window: 1..,
        } => (Phase::Move, which, x, y, timestamp),
        Event::PenUp {
            which,
            x,
            y,
            timestamp,
            window: 1..,
            eraser: false,
        } => (Phase::Up, which, x, y, timestamp),
        Event::PenProximityOut {
            which,
            timestamp,
            window: 1..,
        } => (Phase::Cancel, which, 0.0, 0.0, timestamp),
        _ => return None,
    };
    Some(Finger {
        phase,
        id: u64::from(which),
        at: (x, y),
        ms: timestamp / 1_000_000,
    })
}

/// Whether the event is a mouse event that a touch screen makes for a finger, which the finger
/// events already told.
fn from_touch(event: &Event) -> bool {
    match *event {
        Event::MouseMotion { which, .. }
        | Event::MouseButtonDown { which, .. }
        | Event::MouseButtonUp { which, .. }
        | Event::MouseWheel { which, .. } => touch::is_touch_mouse(which),
        _ => false,
    }
}

impl State {
    #[cfg(any(target_os = "ios", test))]
    pub fn tap_to_build(&mut self, ipad: bool, enabled: bool, commands: &mut Vec<Command>) {
        if !ipad || self.ipad_fences == Some(true) {
            commands.push(Command::TouchFences(enabled));
        }
        self.ipad_fences = (ipad && enabled).then_some(false);
    }

    /// Turns an event into a command or a change of state.
    pub fn note(&mut self, event: Event, commands: &mut Vec<Command>) {
        let _ = crate::opened::note(&event);
        if let Some(command) = input::command(&event) {
            commands.push(command);
        }
        if let Some(on) = input::shift(&event).filter(|_| self.interface) {
            commands.push(Command::Shift(on));
        }
        self.keyboard_hidden |= keyboard_hidden(&event);
        match event {
            Event::FingerDown { window_id: 1.., .. } => self.no_mouse = true,
            Event::MouseMotion { .. }
            | Event::MouseButtonDown { .. }
            | Event::MouseButtonUp { .. }
                if !from_touch(&event) =>
            {
                self.no_mouse = false;
            }
            _ => {}
        }
        self.toggle |= input::alt_enter(&event);
        self.alternate ^= input::ctrl_c(&event);
        let (vote, suspend) = input::viewer_keys(&event);
        self.viewer_keys.0 |= vote;
        self.viewer_keys.1 |= suspend;
        if self.interface {
            if let Some(pad) = &mut self.pad {
                if self.ipad_fences.is_some()
                    && matches!(event, Event::GamepadButtonDown { button, .. } if super::pad::press(button) == Some(super::pad::Press::Left))
                {
                    self.mouse.push(Raw::TouchFences(false));
                }
                pad.note(&event, sdl3::timer::ticks(), &mut self.mouse, commands);
            }
            commands.extend(input::interface_command(&event));
            let mut gestures = Vec::new();
            if let Some(pen) = self.pen.then_some(&event).and_then(pencil) {
                // The pencil lands: the palm that rests beside it is not a finger.
                if pen.phase == Phase::Down {
                    self.touch.pencil_used = true;
                    self.touch.cancel(&mut gestures);
                    if self.ipad_fences.is_some() {
                        self.mouse.push(Raw::TouchFences(false));
                    }
                }
                self.pencil.note(pen, &mut gestures);
            }
            if let Some(finger) = finger(&event, self.points) {
                // A finger that comes down while the pencil is down is a palm.
                if finger.phase != Phase::Down || !self.pencil.busy() {
                    if finger.phase == Phase::Down && self.ipad_fences.is_some() {
                        self.mouse.push(Raw::TouchFences(true));
                    }
                    self.touch.note(finger, &mut gestures);
                }
            }
            self.gestures(gestures, commands);
            // A Pencil in range but not touching points like a mouse; out of range it points at
            // nothing. A finger or the Pencil's tip down keeps the pointer.
            if self.pen && !self.pencil.busy() && !self.touch.busy() {
                match event {
                    Event::PenMotion {
                        x, y, window: 1.., ..
                    } => self.mouse.push(Raw::Move(x, y)),
                    Event::PenProximityOut { window: 1.., .. } => self.mouse.push(Raw::Leave),
                    _ => {}
                }
            }
            match event {
                _ if from_touch(&event) => {}
                Event::MouseMotion { x, y, .. } => self.mouse.push(Raw::Move(x, y)),
                Event::MouseButtonDown {
                    mouse_btn: MouseButton::Left,
                    clicks,
                    x,
                    y,
                    ..
                } => {
                    if self.ipad_fences.is_some() {
                        self.mouse.push(Raw::TouchFences(false));
                    }
                    self.mouse.push(match clicks {
                        2 => Raw::Double(x, y),
                        _ => Raw::Down(x, y),
                    });
                }
                Event::MouseButtonUp {
                    mouse_btn: MouseButton::Left,
                    x,
                    y,
                    ..
                } => self.mouse.push(Raw::Up(x, y)),
                Event::MouseButtonUp {
                    mouse_btn: MouseButton::Right,
                    x,
                    y,
                    ..
                } => self.mouse.push(Raw::Right(x, y)),
                Event::MouseWheel { integer_y, .. } if integer_y != 0 => {
                    self.mouse.push(Raw::Wheel(integer_y))
                }
                Event::TextInput { ref text, .. } => {
                    commands.extend(to_cp1252(text).into_iter().map(Command::Char))
                }
                _ => {}
            }
        }
        // Draw the picture again, even if the game paints nothing.
        self.exposed |= moves_picture(&event);
        match event {
            Event::Quit { .. }
            | Event::Window {
                win_event: WindowEvent::CloseRequested,
                ..
            } => commands.push(Command::Close),
            Event::Window {
                win_event: WindowEvent::DisplayChanged(..),
                ..
            } => self.display_changed = true,
            // The release of a Shift key may go to another window: let go of it.
            Event::Window {
                win_event: WindowEvent::FocusLost,
                ..
            } if self.interface => commands.push(Command::Shift(false)),
            _ => {}
        }
    }
}

impl State {
    /// Time `ms` has come: a finger or the pencil held still makes its long press.
    pub fn touch_tick(&mut self, ms: u64, commands: &mut Vec<Command>) {
        if self.interface {
            let mut gestures = Vec::new();
            self.touch.tick(ms, &mut gestures);
            self.pencil.tick(ms, &mut gestures);
            self.gestures(gestures, commands);
        }
    }

    /// What the fingers ask: the mouse messages, the rotate commands, the pan and the scale.
    fn gestures(&mut self, gestures: Vec<Gesture>, commands: &mut Vec<Command>) {
        for gesture in gestures {
            match gesture {
                Gesture::Move(x, y) => self.mouse.push(Raw::Move(x, y)),
                Gesture::Press(x, y) => self.mouse.push(Raw::Down(x, y)),
                Gesture::Release(x, y) => self.mouse.push(Raw::Up(x, y)),
                Gesture::Right(x, y) => self.mouse.push(Raw::Right(x, y)),
                Gesture::Double(x, y) => self.mouse.push(Raw::Double(x, y)),
                Gesture::Scale { at, to } => self.scale = Some((at, to)),
                Gesture::Rotate(clockwise) => commands.push(Command::Rotate(clockwise)),
                Gesture::Pan(dx, dy) => {
                    self.pan.0 += dx;
                    self.pan.1 += dy;
                }
            }
        }
    }

    /// Turns the movement of the fingers in this turn into one `Command::Pan`. `scale` gives
    /// the game pixels per window point; the part of a pixel left over waits for the next turn,
    /// while a finger is down or the view coasts. A scripted run drops it.
    pub fn pan_command<E>(
        &mut self,
        scale: impl FnOnce() -> Result<(f32, f32), E>,
        commands: &mut Vec<Command>,
    ) -> Result<(), E> {
        let (px, py) = std::mem::take(&mut self.pan);
        if self.scripted {
            self.pan_carry = (0.0, 0.0);
            return Ok(());
        }
        if px != 0.0 || py != 0.0 {
            let scale = scale()?;
            let x = self.pan_carry.0 + px * scale.0;
            let y = self.pan_carry.1 + py * scale.1;
            self.pan_carry = (x.fract(), y.fract());
            let (dx, dy) = (x as i32, y as i32);
            if dx != 0 || dy != 0 {
                commands.push(Command::Pan(dx, dy));
            }
        }
        if !self.touch.busy() && !self.touch.coasting() {
            self.pan_carry = (0.0, 0.0);
        }
        Ok(())
    }

    /// Turns the last scale of this turn into a `Command::Scale` about the pixel of the game that
    /// `place` finds under its window point. Call it after [`State::pan_command`]: the map moves
    /// with the fingers first. A scripted run drops it.
    pub fn scale_command<E>(
        &mut self,
        place: impl FnOnce((f32, f32)) -> Result<(i32, i32), E>,
        commands: &mut Vec<Command>,
    ) -> Result<(), E> {
        if let Some((at, to)) = self.scale.take().filter(|_| !self.scripted) {
            let (x, y) = place(at)?;
            commands.push(Command::Scale(x, y, (to * 10_000.0).round() as u32));
        }
        Ok(())
    }

    /// Turns the mouse messages noted so far into commands. `place` gives the pixel of the game
    /// under a point of the window. A button message first moves the pointer to its position. A
    /// scripted run drops them.
    pub fn mouse_commands<E>(
        &mut self,
        mut place: impl FnMut((f32, f32)) -> Result<(i32, i32), E>,
        commands: &mut Vec<Command>,
    ) -> Result<(), E> {
        for raw in std::mem::take(&mut self.mouse) {
            if self.scripted {
                continue;
            }
            match raw {
                Raw::TouchFences(on) => {
                    if let Some(current) = &mut self.ipad_fences
                        && *current != on
                    {
                        *current = on;
                        commands.push(if on {
                            Command::IpadFences
                        } else {
                            Command::TouchFences(false)
                        });
                    }
                }
                Raw::Move(x, y) => {
                    let (px, py) = place((x, y))?;
                    commands.push(Command::Mouse(Mouse::Move(px, py)));
                }
                Raw::Down(x, y) | Raw::Double(x, y) | Raw::Up(x, y) | Raw::Right(x, y) => {
                    let (px, py) = place((x, y))?;
                    commands.push(Command::Mouse(Mouse::Move(px, py)));
                    commands.push(Command::Mouse(match raw {
                        Raw::Down(..) => Mouse::Down,
                        Raw::Double(..) => Mouse::Double,
                        Raw::Right(..) => Mouse::Right,
                        _ => Mouse::Up,
                    }));
                }
                Raw::Wheel(n) => commands.push(Command::Mouse(Mouse::Wheel(n))),
                // Off the interface, so that no tool ghost or hover stays.
                Raw::Leave => commands.push(Command::Mouse(Mouse::Move(-1, -1))),
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
