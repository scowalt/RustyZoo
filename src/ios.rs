//! The iOS shell (docs/ios.md): the entry through SDL, which owns the application's run loop, and
//! the pick of the game folder, whose files are copied once into the app's own storage.

use std::ffi::{CStr, CString, c_char, c_int};
use std::ops::ControlFlow;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use rustyzoo::install::{self, Progress};
use rustyzoo::userdir;
use sdl3::sys::main::SDL_RunApp;

use crate::launcher::pick::{Slot, Told, tell};

/// Where the launcher waits for the folder.
static WAITING: Mutex<Option<Slot>> = Mutex::new(None);

/// Held by the copy that runs: they all write to one folder. One that was stopped ends with the
/// file it is at, and the next waits for that.
static COPY: Mutex<()> = Mutex::new(());

unsafe extern "C" {
    /// `ios/picker.m`: shows the picker, which ends in [`rustyzoo_ios_picked`].
    fn rustyzoo_ios_pick_folder();
    /// `ios/picker.m`: keeps the folder out of the backups.
    fn rustyzoo_ios_exclude_from_backup(path: *const c_char);
    /// `ios/picker.m`: starts the security scope of a file that Files opens in place.
    fn rustyzoo_ios_open_scope(path: *const c_char);
}

/// Asks for the access that Files gives to the file it opens in place, which SDL does not start
/// (best effort: a file in the app's own folder needs none).
pub fn open_scope(path: &str) {
    if let Ok(path) = CString::new(path) {
        // SAFETY: the string is NUL-terminated and lives for the call.
        unsafe { rustyzoo_ios_open_scope(path.as_ptr()) }
    }
}

/// Keeps the folder out of the backups (a warning only, from the shim).
fn exclude_from_backup(dir: &Path) {
    if let Ok(path) = CString::new(dir.as_os_str().as_bytes()) {
        // SAFETY: the string is NUL-terminated and lives for the call.
        unsafe { rustyzoo_ios_exclude_from_backup(path.as_ptr()) }
    }
}

/// Runs the program under SDL's application delegate, which calls [`super::start`] once the system
/// has started the application, and gives its exit code.
pub fn run_app() -> u8 {
    // A copy made before the exclusion existed: the mark is the same each start.
    let copy = userdir::dir().map(|user| user.join(install::IMPORTED));
    if let Some(copy) = copy.filter(|copy| copy.is_dir()) {
        exclude_from_backup(&copy);
    }
    let args: Vec<CString> = std::env::args_os()
        .filter_map(|arg| CString::new(arg.into_vec()).ok())
        .collect();
    let mut argv: Vec<*mut c_char> = args
        .iter()
        .map(|arg| arg.as_ptr().cast_mut())
        .chain([std::ptr::null_mut()])
        .collect();
    // SAFETY: `argv` holds NUL-terminated strings and a closing NULL that outlive the call, which
    // returns when the application ends.
    let code = unsafe {
        SDL_RunApp(
            args.len() as c_int,
            argv.as_mut_ptr(),
            Some(entry),
            std::ptr::null_mut(),
        )
    };
    u8::try_from(code).unwrap_or(1)
}

extern "C" fn entry(_argc: c_int, _argv: *mut *mut c_char) -> c_int {
    super::icloud::start();
    rustyzoo::savesync::on_save(super::icloud::sync);
    c_int::from(super::start())
}

/// Shows the folder picker; how far the copy into the app's storage is, then the copy's folder (or
/// why there is none) lands in `slot`.
pub fn pick_folder(slot: Slot) {
    if let Ok(mut waiting) = WAITING.lock() {
        *waiting = Some(slot);
    }
    // SAFETY: the function takes no argument; the picker runs on the main queue.
    unsafe { rustyzoo_ios_pick_folder() }
}

/// The answer of the picker, on the main thread: the path the player picked, or NULL.
#[unsafe(no_mangle)]
pub extern "C" fn rustyzoo_ios_picked(path: *const c_char) {
    let slot = WAITING.lock().ok().and_then(|mut waiting| waiting.take());
    let Some(slot) = slot else { return };
    // SAFETY: the picker passes a NUL-terminated string that lives for the call.
    let from = (!path.is_null()).then(|| {
        PathBuf::from(std::ffi::OsStr::from_bytes(
            unsafe { CStr::from_ptr(path) }.to_bytes(),
        ))
    });
    // The copy takes a while: the main thread goes on serving the window, which shows how far it is.
    std::thread::spawn(move || {
        let copying = |progress| tell(&slot, Told::Copying(progress));
        let imported = from.map(|from| {
            // Listing a folder that is not on the device yet takes a while too.
            let _ = copying(Progress::default());
            let _one = COPY.lock().unwrap_or_else(PoisonError::into_inner);
            import(&from, copying)
        });
        let _ = tell(&slot, Told::Answer(imported.transpose()));
    });
}

/// Copies the files of the game folder `from` into the user folder, telling how far it is until it
/// is stopped; the copy's path, or why not (also a warning, and the launcher shows it).
fn import(from: &Path, tell: impl FnMut(Progress) -> ControlFlow<()>) -> Result<PathBuf, String> {
    let to = userdir::dir()
        .ok_or("the system gives no user folder")?
        .join(install::IMPORTED);
    let bytes = install::import(from, &to, tell).inspect_err(|e| {
        eprintln!("rustyzoo: warning: the game folder is not imported: {e}");
    })?;
    exclude_from_backup(&to);
    eprintln!("rustyzoo: imported {bytes} bytes of the game folder");
    Ok(to)
}
