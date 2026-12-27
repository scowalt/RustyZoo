use std::ffi::c_void;
use std::ptr::NonNull;

use sdl3::sys::{properties::SDL_GetPointerProperty, video};

use super::{Command, Screen, State};

unsafe extern "C" {
    fn rz_experiments_new(window: *mut c_void, ipad: *mut bool) -> *mut c_void;
    fn rz_experiments_enabled(overlay: *mut c_void) -> bool;
    fn rz_experiments_show(overlay: *mut c_void, x: i32, y: i32, w: i32, h: i32);
    fn rz_experiments_drop(overlay: *mut c_void);
}

pub(super) struct Experiments {
    overlay: NonNull<c_void>,
    ipad: bool,
    enabled: bool,
    area: Option<(i32, i32, i32, i32)>,
}

impl Experiments {
    pub(super) fn new(screen: &Screen) -> Option<Self> {
        let mut ipad = false;
        let overlay = unsafe {
            let window = SDL_GetPointerProperty(
                video::SDL_GetWindowProperties(screen.canvas.window().raw()),
                video::SDL_PROP_WINDOW_UIKIT_WINDOW_POINTER,
                std::ptr::null_mut(),
            );
            NonNull::new(rz_experiments_new(window, &mut ipad))?
        };
        Some(Self {
            overlay,
            ipad,
            enabled: false,
            area: None,
        })
    }

    pub(super) fn poll(&mut self, state: &mut State, commands: &mut Vec<Command>) {
        let enabled = unsafe { rz_experiments_enabled(self.overlay.as_ptr()) };
        if self.enabled != enabled {
            self.enabled = enabled;
            state.tap_to_build(self.ipad, enabled, commands);
        }
    }

    pub(super) fn show(&mut self, visible: bool, screen: &Screen) {
        let area = if visible {
            let (w, h) = screen.size;
            screen.window_area((0, 0, w as i32, h as i32))
        } else {
            None
        };
        if self.area != area {
            self.area = area;
            let (x, y, w, h) = area.unwrap_or_default();
            unsafe { rz_experiments_show(self.overlay.as_ptr(), x, y, w, h) };
        }
    }
}

impl Drop for Experiments {
    fn drop(&mut self) {
        unsafe { rz_experiments_drop(self.overlay.as_ptr()) };
    }
}
