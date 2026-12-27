//! `rustyzoo run <map>` without `--headless`: the map view in an SDL3 window, driven by the
//! loop of the original (main loop 3.1, 3.2): take the waiting events, block while the window
//! is minimised or hidden, run one [`App::pass`], present a frame only when the pass painted
//! one, then sleep until the next timer is due instead of spinning.
//!
//! The frame is the game size (the ini file's or `--size`). It goes to a streaming texture that
//! SDL scales to the window with the nearest pixel, by a whole factor `k` of the display scale,
//! so the window has the size of the original's on every system and the picture stays sharp:
//! see [`size::plan`]. Only the program uses this module: the core crate does not link to SDL.
//! The keys become commands in `input`; the loop reads the cursor.
//!
//! The parts: `size` (game and window size), `screen` (the window), `events`, `sound` (the
//! menu music), `wait` (the pacing), `pad` (the gamepads of the enhanced profile),
//! `typing` (the typed characters and the on-screen keyboard).

mod cursor;
mod display;
mod events;
mod fullscreen;
mod game;
mod intro;
pub(crate) mod pad;
mod screen;
mod size;
mod sound;
mod typing;
mod wait;
#[cfg(target_os = "emscripten")]
mod web;

pub use game::run;

use std::cell::{Cell, RefCell};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::mem::take;
use std::rc::Rc;
use std::time::Duration;

use rustyzoo::app::{App, Command};
use rustyzoo::camera::Settings;
use rustyzoo::config::Config;
use rustyzoo::entity::Catalogue;
use rustyzoo::money::Money;
use rustyzoo::music::Music;
use rustyzoo::render::MapRenderer;
use rustyzoo::timing::Timers;
use rustyzoo::userdir;
use rustyzoo::vfs::Vfs;
use rustyzoo::zoo::Zoo;
use sdl3::EventPump;
use sdl3::pixels::PixelFormat;
use sdl3::render::{ScaleMode, Texture, TextureCreator};
use sdl3::video::{WindowContext, WindowFlags};

use crate::CliError;
use crate::boot::Booted;
use crate::probe;
use cursor::Cursors;
pub(crate) use display::{Saved, landscape_only, pick as pick_display, place};
pub(crate) use events::keyboard_hidden;
use events::{State, focused, maximised};
use screen::Screen;
pub(crate) use screen::{area_of, icon_pixels, set_icon, watch_app};
use size::follow;
pub(crate) use size::follows;
pub(crate) use size::{UI_SCALE_KEY, UiScale, dialog_size_on, resolve as resolve_ui_scale};
use sound::Sound;
pub(crate) use typing::{field_input, start_text_input};

/// What the command line asks of a windowed run.
pub struct Flags {
    /// The saved game of the command line, opened in place of the main menu.
    pub open: Option<String>,
    /// `--size`: the game size, instead of the ini file's, and not clamped.
    pub size: Option<(u32, u32)>,
    /// `--log`: where to write the lines a headless run prints.
    pub log: Option<String>,
    /// `--passes`: stop after this many passes; else the player closes the window.
    pub passes: Option<u64>,
    /// `--script`: the commands to apply before the pass of their index.
    pub script: Vec<(u64, Command)>,
    /// `--shot`: write the pixels of the last frame, as the renderer has them, to this PNG.
    pub shot: Option<String>,
    /// `--show`: layouts of the interface to show at the start.
    pub show: Vec<i32>,
    /// `--rows` and `--text`: what to put into the interface at the start.
    pub fill: crate::layout::Fill,
    /// `--bare`: the game shows the map view alone.
    pub bare: bool,
    /// `--map`: the file opens as a bare map, with no research and no scenario resume.
    pub map: bool,
    /// `--seed`: a test run, the generator seeded from this number.
    pub seed: Option<u32>,
    /// The rules profile, written under the size at the start of the log.
    pub profile: rustyzoo::profile::Profile,
    /// The interface scale, read by the enhanced profile.
    pub ui_scale: UiScale,
    /// Send the start statistics once the game has loaded (a player's window only).
    pub stats: bool,
}

/// Makes the game full screen or windowed, after asking the window to do it if `ask`; the game is
/// told with a command, and the picture is drawn again whether or not the game paints.
fn switch(
    screen: &mut Screen,
    state: &mut State,
    commands: &mut Vec<Command>,
    on: bool,
    ask: bool,
) {
    if on != screen.fullscreen && (!ask || screen.request(on)) {
        screen.fullscreen = on;
        if !ask {
            screen.grab(on); // a switch the window made: no request grabbed
        }
        state.exposed = true;
        commands.push(Command::Fullscreen(on));
        remember(on);
    }
}

/// A resolution button or a `size` command asked for the size `want`: the texture of that size when
/// the window took it. `follow` says the size comes from the window itself (the game follows the
/// output): the window is already that size, it is not fitted.
fn resize<'t>(
    screen: &mut Screen,
    video: &sdl3::VideoSubsystem,
    textures: &'t sdl3::render::TextureCreator<sdl3::video::WindowContext>,
    (want, follow): ((u32, u32), bool),
) -> Option<Texture<'t>> {
    let mut texture = match textures.create_texture_streaming(PixelFormat::RGBA32, want.0, want.1) {
        Ok(texture) => texture,
        Err(e) => {
            rustyzoo::logln!("rustyzoo: cannot resize to {}x{}: {e}", want.0, want.1);
            return None;
        }
    };
    texture.set_scale_mode(ScaleMode::Nearest);
    let done = if follow {
        screen.size = want;
        true
    } else {
        screen.resize(video, want)
    };
    done.then_some(texture)
}

/// What a button of the options window asked for: the other mode, and a size, for which the
/// texture and the size are changed when the window took it (the game is told whether it did). The
/// window is then fitted and the display told to the game. In the enhanced profile `asked` is the
/// size the game last asked of the output it follows, which the window already has; a new output
/// asks again.
fn options<'t>(
    app: &mut App,
    (screen, state): (&mut Screen, &mut State),
    commands: &mut Vec<Command>,
    (video, textures): (&sdl3::VideoSubsystem, &'t TextureCreator<WindowContext>),
    (texture, size): (&mut Texture<'t>, &mut (u32, u32)),
    asked: Option<&mut (u32, u32)>,
) {
    if let Some(on) = app.take_mode_request() {
        switch(screen, state, commands, on, true);
    }
    if let Some(scale) = app.take_ui_scale_request() {
        screen.ui = scale.parse().ok().or(screen.ui);
    }
    if let Some(want) = app.take_size_request() {
        let made = resize(
            screen,
            video,
            textures,
            (want, asked.as_deref() == Some(&want)),
        );
        let ok = made.is_some();
        if let Some(new) = made {
            (*texture, *size) = (new, want);
            state.exposed = true;
        }
        app.resized(want, ok);
    }
    app.touch_pointer(state.no_mouse);
    screen.refit(video);
    if take(&mut state.display_changed) {
        screen.remember_display();
    }
    app.set_display(screen::desktop(screen, video));
    // A resize of the window, a switch of full screen, another display or another density changes
    // the output: the game takes its size by the logged `size W H`.
    // On a device with a safe area, the game takes the size of that part of the output.
    if let (Some(asked), Ok(out)) = (asked, screen.canvas.output_size()) {
        let area = screen.area(out).size();
        if let Some(ui) = screen.ui_scale(area) {
            commands.extend(follow(area, ui, asked));
        }
    }
    state.exposed |= screen.area_moved();
}

/// Writes the mode into the settings of the user folder (`[user] fullscreen`), which the next
/// start reads over the game's ini file. A failure only warns.
fn remember(on: bool) {
    let Some(dir) = userdir::dir() else {
        rustyzoo::logln!("rustyzoo: warning: no user folder, the screen mode is not remembered");
        return;
    };
    if let Err(e) = userdir::save(&dir, "user", "fullscreen", if on { "1" } else { "0" }) {
        rustyzoo::logln!("rustyzoo: warning: {e}");
    }
}

/// The local date and time as `YYYY-MM-DD HH.MM` (the name of an autosave), or `None` when the
/// system does not say.
fn local_time() -> Option<String> {
    use sdl3::sys::time::{SDL_DateTime, SDL_GetCurrentTime, SDL_TimeToDateTime};
    let (mut ticks, mut dt) = (0, SDL_DateTime::default());
    // SAFETY: both calls only write the values they are given.
    let read =
        unsafe { SDL_GetCurrentTime(&mut ticks) && SDL_TimeToDateTime(ticks, &mut dt, true) };
    read.then(|| {
        let (y, mo, d, h, mi) = (dt.year, dt.month, dt.day, dt.hour, dt.minute);
        format!("{y:04}-{mo:02}-{d:02} {h:02}.{mi:02}")
    })
}

/// Whether a player's window runs: a script, log, picture or seed run replays the same everywhere.
fn player(flags: &Flags) -> bool {
    flags.script.is_empty() && flags.log.is_none() && flags.shot.is_none() && flags.seed.is_none()
}

/// The shortest time between two pictures of the start-up: about one refresh of a 60 Hz display.
const LOADING_FRAME: Duration = Duration::from_millis(16);

/// The commands of a script, in the order of their pass.
type Script = std::iter::Peekable<std::vec::IntoIter<(u64, Command)>>;

/// [`build_app`], then the start of the game is counted (if `flags.stats`): its first screen has
/// loaded.
fn make_app<'c>(
    catalogue: &'c mut Option<Catalogue>,
    vfs: &'c Vfs,
    ini: &Config,
    start: (Option<(Catalogue, Zoo, Money)>, Option<Booted>),
    shown: ((u32, u32), Option<Music>),
    flags: &Flags,
) -> Result<App<'c>, CliError> {
    let made = build_app(catalogue, vfs, ini, start, shown, flags).map(|mut app| {
        if follows(flags.profile) {
            app.follow_window(&flags.ui_scale.to_string());
        }
        app.profile(flags.profile);
        app.view_in_map(flags.profile.on("view_in_map") == Some(true));
        app.fix_original_bugs(flags.profile.on("fix_original_bugs") == Some(true));
        app.external_commands(flags.profile.on("external_commands") == Some(true));
        app.game_speed(flags.profile.on("game_speed") == Some(true));
        if player(flags) {
            app.step_budget(Some(rustyzoo::app::STEP_BUDGET));
            app.slide_speed_plate();
            let folders = (userdir::dir(), userdir::saved_games());
            app.enable_autosave(flags.profile, folders, local_time);
        }
        app
    });
    let dir = userdir::dir();
    rustyzoo::stats::after_start(
        made,
        (flags.stats, flags.profile),
        (dir.as_deref(), rustyzoo::bugreport::french(vfs.root())),
        crate::ask_statistics,
    )
}

/// The game: the map `loaded` (its types are kept in `catalogue`) with the menu music `menu`
/// playing, or the main menu that the start-up `booted` made.
fn build_app<'c>(
    catalogue: &'c mut Option<Catalogue>,
    vfs: &'c Vfs,
    ini: &Config,
    start: (Option<(Catalogue, Zoo, Money)>, Option<Booted>),
    (size, menu): ((u32, u32), Option<Music>),
    flags: &Flags,
) -> Result<App<'c>, CliError> {
    let timers = Timers::from_config(ini);
    Ok(match start {
        (Some((owned, zoo, money)), _) => {
            let catalogue = catalogue.insert(owned);
            let mut app = App::new(
                MapRenderer::new(vfs, catalogue),
                zoo.clone(),
                Settings::from_config(ini),
                timers,
                size,
            )?;
            app.set_user_folder(userdir::dir());
            if let Some(ui) = crate::layout::load_interface(vfs, size, &flags.show, &flags.fill)? {
                app.set_interface(ui);
            }
            // The game starts with the run: the menu music fades out.
            if flags.bare {
                app.bare();
            }
            if let Some(seed) = flags.seed {
                app.set_seed(seed);
            }
            app.start_run(zoo, money, menu, flags.map);
            app
        }
        (None, Some(booted)) => {
            let catalogue = catalogue.insert(booted.catalogue);
            // A saved game on the command line opens before the menu is shown.
            let menu_app = match flags.open.as_deref().is_some_and(|p| !p.is_empty()) {
                true => App::held_menu,
                false => App::menu,
            };
            let mut app = menu_app(
                MapRenderer::new(vfs, catalogue),
                Settings::from_config(ini),
                timers,
                size,
                booted.interface,
                booted.menu,
                menu,
            )?;
            if let Some(seed) = flags.seed {
                app.set_seed(seed);
            }
            // The warning over the menu reads the switch, so it comes first.
            app.fix_original_bugs(flags.profile.on("fix_original_bugs") == Some(true));
            // A saved game of the command line opens now: a player is told what it lacks.
            if player(flags) {
                app.tell_missing(local_time);
            }
            app.start_up(flags.open.as_deref());
            app
        }
        (None, None) => unreachable!("a run without a map boots"),
    })
}

/// The changes of the window mode that the window makes or asks for: Alt+Enter and a script ask
/// for the switch and the window makes it; a switch that the window makes on its own (a key of
/// the window manager) is followed, and `seen` is the mode it was last seen in. The game is told.
fn follow_mode(
    screen: &mut Screen,
    state: &mut State,
    commands: &mut Vec<Command>,
    seen: &mut bool,
) {
    let window_flags: WindowFlags = screen.canvas.window().window_flags().into();
    if take(&mut state.toggle) && focused(window_flags) {
        let on = !screen.fullscreen;
        switch(screen, state, commands, on, true);
    }
    // The maximise button of the title bar goes to full screen (input 3.4). The window is
    // restored first, so that leaving full screen gives a normal window, not a maximised one.
    if maximised(window_flags, screen.fullscreen) {
        let window = screen.canvas.window_mut();
        window.restore();
        window.sync();
        switch(screen, state, commands, true, true);
    }
    let full = window_flags.contains(WindowFlags::FULLSCREEN);
    if full != *seen {
        *seen = full;
        switch(screen, state, commands, full, false);
    }
}

/// The commands of the script that are due at `pass`; a full screen switch goes to the window.
fn run_script(
    script: &mut Script,
    pass: u64,
    screen: &mut Screen,
    state: &mut State,
    commands: &mut Vec<Command>,
) {
    while let Some((_, command)) = script.next_if(|&(at, _)| at <= pass) {
        match command {
            Command::Fullscreen(on) => switch(screen, state, commands, on, true),
            command => commands.push(command),
        }
    }
}

/// The edge scroll reads the cursor at its pass, not from motion events: a window that is not
/// active gets none, one that gets the focus back under the pointer does. Without a `mouse` the
/// pointer rests in the middle, where nothing scrolls: with none the game would take its window for
/// an inactive one and keep what the mouse pointed at last highlighted. The game is told when the
/// pointer moved from `pointer`.
fn follow_pointer(
    screen: &Screen,
    pump: &EventPump,
    mouse: bool,
    pointer: &mut Option<(i32, i32)>,
    commands: &mut Vec<Command>,
) -> Result<(), CliError> {
    let window = screen.canvas.window();
    let (w, h) = screen.size;
    let at = match (window.has_input_focus(), mouse) {
        (true, false) => Some((w as i32 / 2, h as i32 / 2)),
        (true, true) if window.has_mouse_focus() => {
            let m = pump.mouse_state();
            Some(screen.pointer((m.x(), m.y()))?)
        }
        _ => None,
    };
    if at != *pointer {
        *pointer = at;
        commands.push(Command::Pointer(at));
    }
    Ok(())
}

/// What the pass left to hear and to log: the sound of the units (printed, not logged: the log is
/// replayed headless, where nothing is heard), the log lines, the music and the clicks.
fn sound_and_log(
    sound: &mut Sound,
    vfs: &Vfs,
    app: &App,
    log: &mut Option<BufWriter<File>>,
    (pass, now): (u64, u64),
) -> Result<(), CliError> {
    sound.pause(app.paused());
    sound.global(app.user_term());
    sound.sweep(app, now);
    for line in sound.units(vfs, app) {
        println!("pass {pass} t={now} {line}");
    }
    if let Some(log) = log {
        for line in app.log_lines(pass, now) {
            writeln!(log, "{line}")?;
        }
    }
    sound.fade(app);
    sound.restart(vfs, app);
    sound.clicks(vfs, app);
    sound.loops(vfs, app);
    sound.scene(vfs, app);
    Ok(())
}

/// Opens the log of `--log`, which starts with the game size, the profile and the game files.
fn open_log(
    file: Option<&str>,
    size: (u32, u32),
    profile: rustyzoo::profile::Profile,
    vfs: &Vfs,
) -> Result<Option<BufWriter<File>>, CliError> {
    let Some(file) = file else {
        return Ok(None);
    };
    let out = File::create(file).map_err(|e| format!("{file}: {e}"))?;
    let mut log = BufWriter::new(out);
    writeln!(log, "size {}x{}", size.0, size.1)?;
    writeln!(log, "profile {profile}")?;
    writeln!(log, "{}", crate::run::gamefiles::line(vfs))?;
    if let Some(mods) = crate::run::gamefiles::mods_line(vfs) {
        writeln!(log, "{mods}")?;
    }
    Ok(Some(log))
}

/// Shows the bug report form when F8 asked for it, except in a scripted run: the game waits. The
/// save of the game is built only if the player sends it. Gives the milliseconds it took, which
/// the game's clock must not count, and quits the game when a quit request came while the form was open.
/// A full screen game is a window while the form is open (a full screen window can cover its
/// child, the way each system treats it), and is full screen again after it. The game is drawn
/// again meanwhile, and its events are pumped by the form's loop. The web page has one canvas, which
/// the form draws on in the turns of the game (see `game`).
#[cfg(not(target_os = "emscripten"))]
fn bug_form(
    app: &mut App,
    (video, pump): (&sdl3::VideoSubsystem, &mut EventPump),
    (screen, texture): (&mut Screen, &Texture),
    (vfs, scripted): (&Vfs, bool),
) -> u64 {
    if scripted || !app.take_report_request() {
        return 0;
    }
    let mut save = || {
        (app.report_save())
            .map_err(|e| rustyzoo::logln!("rustyzoo: warning: no save for the bug report: {e}"))
            .ok()
    };
    let from = sdl3::timer::ticks();
    let full = screen.fullscreen && screen.request(false);
    if full {
        screen.canvas.window().sync();
    }
    // SAFETY: the clone shares the window's context and is dropped before the screen.
    let parent = unsafe { sdl3::video::Window::from_ref(screen.canvas.window().context()) };
    let mut warned = false;
    let mut redraw = || {
        if present(screen, texture).is_err() && !std::mem::replace(&mut warned, true) {
            rustyzoo::logln!("rustyzoo: warning: the game is not drawn under the form");
        }
    };
    let quit = crate::report_form::show(
        video,
        pump,
        &parent,
        &mut redraw,
        Some(&mut save),
        vfs.root(),
    );
    drop(parent);
    if full {
        screen.request(true);
        screen.canvas.window().sync();
    }
    if quit {
        app.quit_now();
    }
    sdl3::timer::ticks() - from
}

/// The gamepads, in a game of the enhanced profile that the player drives (not a script). The
/// pointer starts in the middle of the window.
fn open_pad(
    sdl: &sdl3::Sdl,
    ini: &Config,
    screen: &Screen,
    profile: rustyzoo::profile::Profile,
    scripted: bool,
) -> Option<pad::Pad> {
    if scripted || profile != rustyzoo::profile::Profile::Enhanced {
        return None;
    }
    let mut pad = pad::Pad::open(sdl, pad::Settings::read(ini))?;
    let (w, h) = screen.canvas.window().size();
    pad.at = (w as f32 / 2.0, h as f32 / 2.0);
    Some(pad)
}

/// The waiting events, then the sticks of the gamepads since the last pass; the system cursor
/// follows the pointer.
fn take_events(
    pump: &mut EventPump,
    state: &mut State,
    (screen, sdl): (&Screen, &sdl3::Sdl),
    commands: &mut Vec<Command>,
) {
    let (w, h) = screen.canvas.window().size();
    state.points = (w as f32, h as f32);
    while let Some(event) = pump.poll_event() {
        state.note(event, commands);
    }
    let now = sdl3::timer::ticks();
    state.touch_tick(now, commands);
    let Some(pad) = state.pad.as_mut().filter(|_| state.interface) else {
        return;
    };
    if let Some((x, y)) = pad.tick(now, (w as f32, h as f32), &mut state.mouse, commands) {
        sdl.mouse()
            .warp_mouse_in_window(screen.canvas.window(), x, y);
    }
}

fn busy_number(alternate: bool) -> u32 {
    rustyzoo::cursor::number(rustyzoo::cursor::BUSY, alternate)
}

/// A long operation of the game shows the busy cursor before it begins: the pass that ends it
/// shows the cursor of the pointer again. Gives the cell where the loop puts the cursor set in use.
fn show_busy<'a, 'v: 'a>(
    app: &mut App<'a>,
    cursors: &Rc<RefCell<Cursors<'v>>>,
    alternate: bool,
) -> Rc<Cell<bool>> {
    let seen_alternate = Rc::new(Cell::new(alternate));
    app.on_busy({
        let (cursors, alternate) = (Rc::clone(cursors), Rc::clone(&seen_alternate));
        move || cursors.borrow_mut().show(busy_number(alternate.get()))
    });
    seen_alternate
}

/// What the player did during the start-up is dropped, but not closing the window.
fn drop_start_input(pump: &mut EventPump, state: &mut State, commands: &mut Vec<Command>) {
    while let Some(event) = pump.poll_event() {
        state.note(event, commands);
    }
    state.mouse.clear();
    state.pan = (0.0, 0.0);
    state.pan_carry = (0.0, 0.0);
    state.scale = None;
    commands.retain(|c| {
        matches!(
            c,
            Command::Quit | Command::Close | Command::Fullscreen(_) | Command::TouchFences(_)
        )
    });
}

/// Shows the texture in the window.
fn present(screen: &mut Screen, texture: &Texture) -> Result<(), CliError> {
    screen.copy(texture)?;
    if !screen.canvas.present() {
        return Err(sdl3::get_error().into());
    }
    Ok(())
}

/// Writes the pixels of the last frame, as the renderer has them, to the PNG `file` (`--shot`).
fn shot(screen: &mut Screen, texture: &Texture, file: &str) -> Result<(), CliError> {
    // The texture goes to the renderer again, and its pixels are read before the present.
    screen.copy(texture)?;
    probe::shot(&screen.canvas, file)?;
    screen.canvas.present();
    Ok(())
}

#[cfg(test)]
#[test]
fn the_local_time_has_the_shape_of_an_autosave_name() {
    let time = local_time().unwrap();
    let shape = time.bytes().enumerate().all(|(i, b)| match i {
        4 | 7 => b == b'-',
        10 => b == b' ',
        13 => b == b'.',
        _ => b.is_ascii_digit(),
    });
    assert!(time.len() == 16 && shape, "{time}");
}
