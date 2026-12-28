use std::ffi::c_void;
use std::ptr::NonNull;

use sdl3::sys::{properties::SDL_GetPointerProperty, video};

use super::{App, Command, Screen, State};

#[repr(C)]
struct Text {
    bytes: *const u8,
    len: usize,
}

impl From<&str> for Text {
    fn from(s: &str) -> Self {
        Self {
            bytes: s.as_ptr(),
            len: s.len(),
        }
    }
}

#[repr(C)]
struct Control {
    id: i32,
    area: [i32; 4],
    identifier: Text,
    label: Text,
    help: Text,
    on: bool,
}

unsafe extern "C" {
    fn rz_experiments_new(window: *mut c_void, ipad: *mut bool) -> *mut c_void;
    fn rz_experiments_show(owner: *mut c_void, controls: *const Control, count: usize);
    fn rz_experiments_take(owner: *mut c_void) -> i32;
    fn rz_experiments_drop(owner: *mut c_void);
    fn rz_experiments_enabled() -> bool;
    fn rz_experiments_save(enabled: bool);
}

pub(super) struct Experiments {
    owner: NonNull<c_void>,
    ipad: bool,
}

impl Experiments {
    pub(super) fn new(screen: &Screen, app: &mut App) -> Option<Self> {
        let mut ipad = false;
        let owner = unsafe {
            let window = SDL_GetPointerProperty(
                video::SDL_GetWindowProperties(screen.canvas.window().raw()),
                video::SDL_PROP_WINDOW_UIKIT_WINDOW_POINTER,
                std::ptr::null_mut(),
            );
            NonNull::new(rz_experiments_new(window, &mut ipad))?
        };
        if ipad {
            app.use_compact_fence_toolbar();
        }
        Some(Self { owner, ipad })
    }

    pub(super) fn show(&self, app: &App, screen: &Screen) {
        let controls: Vec<_> = app
            .experiment_controls()
            .filter_map(|control| {
                let area = screen.window_area(control.area)?;
                let (on, help) = control.toggle.unwrap_or_default();
                Some(Control {
                    id: control.id,
                    area: area.into(),
                    identifier: control.identifier.into(),
                    label: control.label.into(),
                    help: help.into(),
                    on,
                })
            })
            .collect();
        unsafe { rz_experiments_show(self.owner.as_ptr(), controls.as_ptr(), controls.len()) };
    }

    pub(super) fn refresh(&self, app: &App, state: &mut State, commands: &mut Vec<Command>) {
        let pressed = unsafe { rz_experiments_take(self.owner.as_ptr()) };
        if pressed != 0
            && let Some(command) = app.experiment_press(pressed)
        {
            commands.push(command);
        }
        let current = app.tap_to_build();
        if current.is_none() || state.exposed {
            let enabled = unsafe { rz_experiments_enabled() };
            if current != Some(enabled) {
                commands.push(Command::Experiments(enabled));
                state.tap_to_build(self.ipad, enabled, commands);
            }
        }
    }

    pub(super) fn save(&self, app: &mut App, state: &mut State, commands: &mut Vec<Command>) {
        if let Some(enabled) = app.take_tap_to_build_request() {
            unsafe { rz_experiments_save(enabled) };
            state.tap_to_build(self.ipad, enabled, commands);
        }
    }
}

impl Drop for Experiments {
    fn drop(&mut self) {
        unsafe { rz_experiments_drop(self.owner.as_ptr()) };
    }
}
