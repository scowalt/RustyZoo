//! The short lines of the launcher: the folder field, the status under it, and Shift at the start.

use std::path::Path;

use rustyzoo::install;

use super::State;
use super::text::{self, language_name};

/// What the folder field shows: the path, or on iOS (`short`) where the path is the long one of
/// the app's container, a line that says the files are in the app.
pub(super) fn folder_line(folder: Option<&Path>, french: bool, short: bool) -> String {
    match (folder, short) {
        (Some(_), true) => text::IN_APP.get(french).into(),
        (Some(dir), false) => dir.display().to_string(),
        (None, _) => String::new(),
    }
}

/// The line under the folder: whether it holds the game, or what to do while it is copied.
pub(super) fn status(state: &State) -> String {
    let fr = state.french;
    if state.copying() {
        return text::KEEP_OPEN.get(fr).into();
    }
    match (state.language, &state.folder) {
        (Some(_), _) if state.data != install::Data::Full => text::TRIAL_FOUND.get(fr).into(),
        (Some(lcid), _) => text::FOUND.fill(fr, &[&language_name(lcid, fr)]),
        (None, Some(_)) => text::NOT_AN_INSTALL.get(fr).into(),
        (None, None) => text::NOT_FOUND.get(fr).into(),
    }
}

/// Whether Shift is held at this moment, asked of the system before any window exists: Windows
/// and macOS tell it; Linux has no way that works on both X11 and Wayland, so `--setup` is the
/// way there.
pub fn shift_held() -> bool {
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn GetAsyncKeyState(key: i32) -> i16;
        }
        // The high bit: down now (VK_SHIFT is 0x10).
        unsafe { GetAsyncKeyState(0x10) < 0 }
    }
    #[cfg(target_os = "macos")]
    {
        #[link(name = "CoreGraphics", kind = "framework")]
        unsafe extern "C" {
            fn CGEventSourceFlagsState(state: i32) -> u64;
        }
        // The combined session state, and the Shift flag of a key event.
        unsafe { CGEventSourceFlagsState(0) & 0x2_0000 != 0 }
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    false
}
