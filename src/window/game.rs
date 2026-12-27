//! The windowed run, a turn of the loop at a time: [`Game::frame`] is the body of the loop and
//! says whether to go on. A native run loops around it and blocks in it (for the next event or
//! timer); the web build hands it to the browser's timer (`web`), which cannot be blocked.
//!
//! The run has parts: the intro movies, the start-up (the game data loaded behind the start-up
//! picture, one long turn), then the game.

use std::cell::{Cell, RefCell};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::mem::take;
use std::rc::Rc;
use std::time::Instant;

use rustyzoo::Framebuffer;
use rustyzoo::app::{App, Command};
use rustyzoo::config::Config;
use rustyzoo::entity::Catalogue;
use rustyzoo::money::Money;
use rustyzoo::music::Music;
use rustyzoo::vfs::Vfs;
use rustyzoo::zoo::Zoo;
use sdl3::EventPump;
use sdl3::pixels::PixelFormat;
use sdl3::render::{ScaleMode, Texture, TextureCreator};
use sdl3::video::WindowContext;

use super::cursor::Cursors;
use super::events::{State, asleep, focused, own_pen};
use super::intro::{self, Movies, Step};
use super::pad::Pad;
use super::screen::{self, Screen};
use super::size::UiScale;
use super::sound::Sound;
use super::typing::Typing;
use super::wait::Wait;
use super::{
    Flags, LOADING_FRAME, Script, busy_number, drop_start_input, follow_mode, follow_pointer,
    follows, make_app, open_log, open_pad, options, present, run_script, shot, show_busy,
    sound_and_log, take_events,
};
use crate::CliError;
use crate::boot::{Boot, Booted};

#[cfg(target_os = "ios")]
mod experiments;

/// Whether a turn may block, for the next event or timer. The browser's turns may not.
const BLOCKS: bool = !cfg!(target_os = "emscripten");

/// Shows the start-up picture, at most once per `LOADING_FRAME` since `last`.
fn present_start(
    screen: &mut Screen,
    texture: &mut Texture,
    last: &mut Option<Instant>,
    frame: &Framebuffer,
) -> Result<(), CliError> {
    if last.is_some_and(|at| at.elapsed() < LOADING_FRAME) {
        return Ok(());
    }
    *last = Some(Instant::now());
    intro::show(screen, texture, frame)
}

/// What the intro and the start-up need of the window, by field so that the others stay free.
macro_rules! stage {
    ($shell:expr) => {
        intro::Stage {
            sdl: &$shell.sdl,
            screen: &mut $shell.screen,
            texture: &mut $shell.texture,
            pump: &mut $shell.pump,
            sound: &mut $shell.sound,
            pad: $shell.pad.as_mut(),
        }
    };
}

/// Plays the map `loaded` (its types and the zoo), or, without one, starts up to the main menu.
/// The web build returns at once: the browser's timer runs the turns, and `vfs` must then be
/// kept for the life of the page (the program leaks it).
pub fn run(
    vfs: &Vfs,
    loaded: Option<(Catalogue, Zoo, Money)>,
    ini: &Config,
    flags: Flags,
) -> Result<(), CliError> {
    #[cfg_attr(target_os = "emscripten", allow(unused_mut))]
    let mut game = Game::new(vfs, loaded, ini, flags)?;
    #[cfg(not(target_os = "emscripten"))]
    {
        while game.frame()? {}
        game.finish()
    }
    #[cfg(target_os = "emscripten")]
    {
        super::web::start(game);
        Ok(())
    }
}

/// The wait, in the browser, between two stretches of the start-up, in milliseconds.
const START_PAUSE_MS: u64 = 8;

/// The game of the window.
pub struct Game<'v> {
    phase: Phase<'v>,
    shell: Shell<'v>,
    /// Where the browser's timer is to call the next turn, in milliseconds.
    pub next: u64,
}

enum Phase<'v> {
    Intro(Box<Movies>),
    /// The start-up is next; the map of the run, if it has one.
    Setup(Option<Box<(Catalogue, Zoo, Money)>>),
    /// The game data is loaded, a stretch at a time, behind the start-up picture.
    Start(Box<Starting<'v>>),
    Play(Box<Play<'v>>),
    /// The run ended in the intro.
    Over,
}

/// The start-up that goes on.
struct Starting<'v> {
    boot: Boot<'v>,
    /// When the picture was last shown: the bar moves at nearly every one of the 1,000 steps, and a
    /// present waits for the display, so the picture is shown at most once per `LOADING_FRAME`.
    last: Option<Instant>,
    /// The menu music, started in the middle of the start-up.
    menu: Option<Music>,
}

/// What the parts of the run share. The window and what it draws are the last to go.
struct Shell<'v> {
    vfs: &'v Vfs,
    ini: Config,
    flags: Flags,
    ui: Option<UiScale>,
    scripted: bool,
    alternate: bool,
    cursors: Rc<RefCell<Cursors<'v>>>,
    script: Script,
    commands: Vec<Command>,
    log: Option<BufWriter<File>>,
    /// The stream API and the Twitch chat of the enhanced profile, when the settings turn one on
    /// (not on the web page).
    #[cfg(not(target_os = "emscripten"))]
    stream: Option<rustyzoo::stream::Stream>,
    /// What to tell the player on the message line once a zoo is open: the port cannot be opened.
    #[cfg(not(target_os = "emscripten"))]
    notice: Option<String>,
    pass: u64,
    pad: Option<Pad>,
    sound: Sound,
    pump: EventPump,
    texture: Texture<'static>,
    /// Leaked to lend it to the textures, and taken back by `drop`.
    textures: &'static TextureCreator<WindowContext>,
    /// The types of the game, leaked by `setup` to lend them to the game, and taken back by `drop`.
    catalogue: Option<*mut Option<Catalogue>>,
    size: (u32, u32),
    /// The size the game last asked of the output it follows.
    asked: (u32, u32),
    screen: Screen,
    video: sdl3::VideoSubsystem,
    sdl: sdl3::Sdl,
}

/// The game itself.
struct Play<'v> {
    app: App<'v>,
    state: State,
    typing: Typing,
    #[cfg(target_os = "ios")]
    experiments: Option<experiments::Experiments>,
    seen_alternate: Rc<Cell<bool>>,
    start: u64,
    shown: bool,
    pointer: Option<(i32, i32)>,
    has_pointer: bool,
    wait: Wait,
    seen: bool,
    #[cfg(target_os = "emscripten")]
    form: Option<(crate::report_form::Open, u64)>,
    /// The page's number of changes of the saved games, as last seen.
    #[cfg(target_os = "emscripten")]
    saves: i32,
}

impl<'v> Game<'v> {
    /// Opens the window and the sound, and begins the run of the map `loaded`, or, without one,
    /// the start-up to the main menu.
    pub fn new(
        vfs: &'v Vfs,
        loaded: Option<(Catalogue, Zoo, Money)>,
        ini: &Config,
        mut flags: Flags,
    ) -> Result<Game<'v>, CliError> {
        let sdl = sdl3::init()?;
        let video = sdl.video()?;
        let ui = follows(flags.profile).then_some(flags.ui_scale);
        let mut screen = screen::open(&video, ini, flags.size, ui)?;
        let size = screen.size;
        // Kept for the whole run: the texture is of the window, which goes last (`Shell`'s `drop`).
        let textures: &'static _ = Box::leak(Box::new(screen.canvas.texture_creator()));
        let mut texture = textures.create_texture_streaming(PixelFormat::RGBA32, size.0, size.1)?;
        texture.set_scale_mode(ScaleMode::Nearest);
        // The busy cursor shows from the start-up until the first pass.
        let cursors = Rc::new(RefCell::new(Cursors::new(vfs.root())));
        let alternate = rustyzoo::cursor::alternate(ini);
        cursors.borrow_mut().show(busy_number(alternate));
        let sound = Sound::open(&sdl, ini);
        let pump = sdl.event_pump()?;
        let scripted = !flags.script.is_empty();
        let script = take(&mut flags.script).into_iter().peekable();
        let mut commands = Vec::new();
        // The ini file starts the game in full screen; the camera is told before the first pass, so
        // it applies the zoom limit of a full screen to the stored zoom (camera 4.2, 8.3). The mode
        // is not written back: it is what the settings already say.
        if screen.start(ini) {
            commands.push(Command::Fullscreen(true));
        }
        let log = open_log(flags.log.as_deref(), size, flags.profile, vfs)?;
        // The gamepads are opened before the intro movies, which they can skip.
        let pad = open_pad(&sdl, ini, &screen, flags.profile, scripted);
        #[cfg(not(target_os = "emscripten"))]
        let (stream, notice) = rustyzoo::stream::open(
            flags.profile,
            rustyzoo::userdir::dir().as_deref(),
            rustyzoo::bugreport::french(vfs.root()),
            !scripted && flags.seed.is_none(),
        );
        let mut shell = Shell {
            vfs,
            ini: ini.clone(),
            flags,
            ui,
            scripted,
            alternate,
            cursors,
            script,
            commands,
            log,
            #[cfg(not(target_os = "emscripten"))]
            stream,
            #[cfg(not(target_os = "emscripten"))]
            notice,
            pass: 0,
            pad,
            sound,
            pump,
            texture,
            textures,
            catalogue: None,
            size,
            asked: size,
            screen,
            video,
            sdl,
        };
        let phase = match loaded {
            Some(loaded) => Phase::Setup(Some(Box::new(loaded))),
            None => match Movies::new(&mut stage!(shell), vfs, ini)? {
                Some(movies) => Phase::Intro(Box::new(movies)),
                None => Phase::Setup(None),
            },
        };
        Ok(Game {
            phase,
            shell,
            next: 0,
        })
    }

    /// One turn of the loop: false when the run is over.
    pub fn frame(&mut self) -> Result<bool, CliError> {
        let shell = &mut self.shell;
        self.next = 0;
        match &mut self.phase {
            Phase::Intro(movies) => {
                let limit = shell.flags.passes;
                let step = movies.step(
                    &mut stage!(shell),
                    (&mut shell.log, &mut shell.script),
                    (&mut shell.pass, limit),
                    BLOCKS,
                )?;
                match step {
                    Step::Again => {}
                    Step::Wait(ms) => self.next = ms,
                    Step::Over(quit) => {
                        movies.end(&mut stage!(shell));
                        self.phase = if quit {
                            Phase::Over
                        } else {
                            Phase::Setup(None)
                        };
                        return Ok(!quit);
                    }
                }
                Ok(true)
            }
            Phase::Setup(None) => {
                let mut last = None;
                let boot = Boot::new(
                    shell.vfs,
                    &shell.ini,
                    shell.size,
                    &shell.flags.show,
                    &mut |frame| {
                        present_start(&mut shell.screen, &mut shell.texture, &mut last, frame)
                    },
                )?;
                self.phase = Phase::Start(Box::new(Starting {
                    boot,
                    last,
                    menu: None,
                }));
                Ok(true)
            }
            Phase::Setup(loaded) => {
                let play = shell.setup(loaded.take().map(|loaded| *loaded), None)?;
                self.phase = Phase::Play(Box::new(play));
                #[cfg(target_os = "emscripten")]
                super::web::started();
                Ok(true)
            }
            Phase::Start(starting) => {
                let Starting { boot, last, menu } = &mut **starting;
                let (vfs, ini) = (shell.vfs, &shell.ini);
                let (screen, texture, sound) =
                    (&mut shell.screen, &mut shell.texture, &mut shell.sound);
                let mut present = |frame: &Framebuffer| present_start(screen, texture, last, frame);
                let mut music = || *menu = sound.start_music(vfs, ini);
                if let Some(made) = boot.step(&mut present, &mut music)? {
                    let menu = menu.take();
                    let play = shell.setup(None, Some((made, menu)))?;
                    self.phase = Phase::Play(Box::new(play));
                    #[cfg(target_os = "emscripten")]
                    super::web::started();
                }
                // The page gets time between two stretches, to move its bar and answer.
                self.next = START_PAUSE_MS;
                Ok(true)
            }
            Phase::Play(play) => {
                let (go, next) = play.turn(shell)?;
                self.next = next;
                Ok(go)
            }
            Phase::Over => Ok(false),
        }
    }

    /// The end of the run: the log is written, and the picture of `--shot`.
    pub fn finish(self) -> Result<(), CliError> {
        let Game {
            phase, mut shell, ..
        } = self;
        if let Some(mut log) = shell.log.take() {
            log.flush()?;
        }
        if let Phase::Play(mut play) = phase {
            play.app.end_run();
            // A scripted run never shows the launcher.
            if play.app.take_settings_request() && !shell.scripted {
                crate::launcher::reopen();
            }
            shell.sound.summary(&play.app);
            if let Some(file) = &shell.flags.shot {
                shot(&mut shell.screen, &shell.texture, file)?;
            }
        }
        Ok(())
    }
}

impl<'v> Shell<'v> {
    /// The game that follows the start-up: the map `loaded`, or the main menu that the start-up
    /// `booted` made, with the menu music.
    fn setup(
        &mut self,
        loaded: Option<(Catalogue, Zoo, Money)>,
        started: Option<(Booted, Option<Music>)>,
    ) -> Result<Play<'v>, CliError> {
        let (vfs, size) = (self.vfs, self.size);
        let (menu, booted) = match started {
            Some((made, music)) => (music, Some(made)),
            None => (self.sound.start_music(vfs, &self.ini), None),
        };
        let start_lines = booted.as_ref().map_or(vec![], |made| made.lines.clone());
        // The types of the game live as long as the game does.
        let catalogue = *self
            .catalogue
            .get_or_insert_with(|| Box::into_raw(Box::new(None)));
        // SAFETY: the box is only freed by `drop`, after the game that borrows it.
        let catalogue: &'v mut Option<Catalogue> = unsafe { &mut *catalogue };
        let mut app = make_app(
            catalogue,
            vfs,
            &self.ini,
            (loaded, booted),
            (size, menu),
            &self.flags,
        )?;
        let state = State {
            interface: app.interface().is_some(),
            alternate: self.alternate,
            scripted: self.scripted,
            pad: self.pad.take(),
            pen: own_pen(),
            // The browser tells no position before the first event of a mouse.
            no_mouse: cfg!(target_os = "emscripten"),
            ..State::default()
        };
        let seen_alternate = show_busy(&mut app, &self.cursors, self.alternate);
        // The window gets typed characters as text input events.
        let typing = Typing::new(
            self.screen.canvas.window(),
            state.interface,
            self.flags.profile,
        );
        if let Some(log) = &mut self.log {
            for line in &start_lines {
                writeln!(log, "startup {line}")?;
            }
        }
        let mut play = Play {
            app,
            state,
            typing,
            #[cfg(target_os = "ios")]
            experiments: if self.scripted {
                None
            } else {
                experiments::Experiments::new(&self.screen)
            },
            seen_alternate,
            start: 0,
            shown: false,
            pointer: None,
            // The dummy driver has no pointer and reports one in the corner, which would scroll
            // the view; a script moves its own pointer, and a real one at the edge would scroll
            // the view under it. iOS has none either: the last touch would stay at an edge and
            // scroll the view. Elsewhere a finger takes it until a mouse is used (`State::no_mouse`).
            has_pointer: !self.scripted
                && self.video.current_video_driver() != "dummy"
                && !cfg!(target_os = "ios"),
            wait: Wait::default(),
            seen: false,
            #[cfg(target_os = "emscripten")]
            form: None,
            #[cfg(target_os = "emscripten")]
            saves: super::web::saves_generation(),
        };
        drop_start_input(&mut self.pump, &mut play.state, &mut self.commands);
        play.start = sdl3::timer::ticks();
        Ok(play)
    }
}

/// The run gives back what it leaked: the window and its renderer go with the last owner of the
/// texture creator, and an iOS game is followed by the launcher in the same process.
impl Drop for Shell<'_> {
    fn drop(&mut self) {
        // SAFETY: both were leaked by this shell, and the phase that borrowed them goes before it
        // (the field order of `Game`, and the scopes of `finish`); `texture`, which goes after,
        // only needs the renderer, which `screen` keeps.
        unsafe {
            if let Some(catalogue) = self.catalogue {
                drop(Box::from_raw(catalogue));
            }
            drop(Box::from_raw(std::ptr::from_ref(self.textures).cast_mut()));
        }
    }
}

impl Play<'_> {
    /// One turn of the game loop; whether the game goes on, and when the browser is to call the
    /// next turn.
    fn turn(&mut self, shell: &mut Shell) -> Result<(bool, u64), CliError> {
        let Shell {
            vfs,
            flags,
            ui,
            scripted,
            commands,
            script,
            log,
            #[cfg(not(target_os = "emscripten"))]
            stream,
            #[cfg(not(target_os = "emscripten"))]
            notice,
            pass,
            sound,
            pump,
            texture,
            textures,
            size,
            asked,
            screen,
            video,
            sdl,
            cursors,
            ..
        } = shell;
        let (vfs, scripted, video, sdl) = (*vfs, *scripted, &*video, &*sdl);
        #[cfg(target_os = "emscripten")]
        if let Some(waited) = self.form_turn(video, pump, screen) {
            return Ok((true, waited));
        }
        let state = &mut self.state;
        take_events(pump, state, (screen, sdl), commands);
        #[cfg(target_os = "ios")]
        if let Some(experiments) = &self.experiments {
            experiments.refresh(&self.app, state, commands);
        }
        // A saved game that the system asks to open (the intro or the launcher may have noted it).
        if let Some(path) = crate::opened::take().filter(|_| !scripted) {
            commands.push(Command::Open(Box::leak(path.into_boxed_str())));
        }
        state.mouse_commands(|at| screen.pointer(at), commands)?;
        state.pan_command(|| screen.pan_scale(), commands)?;
        state.scale_command(|at| screen.pointer(at), commands)?;
        // Without the focus the sound is silent, the voices running on.
        sound.focus(focused(screen.canvas.window().window_flags().into()));
        // Minimised or hidden: nothing runs until something happens (a close request still
        // does). The music runs on silently, the output being muted with the focus, and is heard
        // where it has got to at the restore.
        if asleep(screen.canvas.window().window_flags().into())
            && !commands
                .iter()
                .any(|c| matches!(c, Command::Quit | Command::Close))
        {
            let event = if BLOCKS {
                Some(pump.wait_event())
            } else {
                pump.poll_event()
            };
            if let Some(event) = event {
                state.note(event, commands);
            }
            return Ok((true, 100));
        }
        #[cfg(target_os = "emscripten")]
        if self.saves != super::web::saves_generation() {
            // The page changed the saved games: the list on the screen shows them again.
            self.saves = super::web::saves_generation();
            if let Some(n) = self.app.refresh_list() {
                println!("saved games list refreshed {n}");
            }
        }
        follow_mode(screen, state, commands, &mut self.seen);
        options(
            &mut self.app,
            (screen, state),
            commands,
            (video, textures),
            (texture, size),
            ui.is_some().then_some(asked),
        );
        run_script(script, *pass, screen, state, commands);
        if self.has_pointer {
            follow_pointer(screen, pump, !state.no_mouse, &mut self.pointer, commands)?;
        }
        // Ctrl+C switched the cursors; the game keeps the choice and writes it.
        if state.alternate != self.app.alternate_cursors() {
            self.app.set_alternate_cursors(state.alternate);
        }
        self.seen_alternate.set(state.alternate);
        #[cfg(not(target_os = "emscripten"))]
        if let Some(stream) = stream {
            let (vote, suspend) = take(&mut state.viewer_keys);
            stream.press(vote, suspend);
            commands.splice(0..0, stream.commands(&self.app));
        }
        #[cfg(not(target_os = "emscripten"))]
        if notice
            .as_deref()
            .is_some_and(|text| self.app.say_outside(text))
        {
            *notice = None;
        }
        let now = sdl3::timer::ticks() - self.start;
        // Fingers move and scale the view between two draws too; all else waits for the draw timer.
        let moved = (commands.iter()).any(|c| matches!(c, Command::Pan(..) | Command::Scale(..)));
        let painted =
            self.app.pass(now, commands).is_some() || (moved && self.app.repaint_scroll());
        if painted {
            texture.update(None, &self.app.frame().pixels, size.0 as usize * 4)?;
        }
        commands.clear();
        #[cfg(target_os = "ios")]
        if let Some(experiments) = &self.experiments {
            experiments.save(&mut self.app, state, commands);
            experiments.show(&self.app, screen);
        }
        self.typing
            .follow(screen, &mut self.app, take(&mut state.keyboard_hidden));
        #[cfg(not(target_os = "emscripten"))]
        {
            self.start += super::bug_form(
                &mut self.app,
                (video, pump),
                (screen, texture),
                (vfs, scripted),
            );
        }
        #[cfg(target_os = "emscripten")]
        if !scripted && self.form.is_none() && self.app.take_report_request() {
            self.open_form(video, screen, vfs);
        }
        let state = &mut self.state;
        // A button of the options window may have switched them too.
        state.alternate = self.app.alternate_cursors();
        state.touch.target = self.app.finger_target();
        state.touch.scale = self.app.scale();
        self.shown |= painted;
        let exposed = self.shown && take(&mut state.exposed);
        show_pass((screen, texture), self.app.frame(), (painted, exposed))?;
        (cursors.borrow_mut()).show_at(self.app.cursor(), state.alternate, screen.draw_scale());
        sound_and_log(sound, vfs, &self.app, log, (*pass, now))?;
        #[cfg(not(target_os = "emscripten"))]
        if let Some(stream) = stream {
            stream.passed(&mut self.app);
            if stream.watched() {
                let lines = self.app.log_lines_with(*pass, now, |_| String::new());
                stream.publish(&lines);
                stream.show(&self.app, &lines);
            }
        }
        *pass += 1;
        if self.app.quit() || flags.passes.is_some_and(|n| *pass >= n) {
            return Ok((false, 0));
        }
        Ok((true, self.rest(pump, commands, now)))
    }

    /// Waits for the next turn where a turn may block; when the browser is to call it.
    fn rest(&mut self, pump: &mut EventPump, commands: &mut Vec<Command>, now: u64) -> u64 {
        let state = &mut self.state;
        if BLOCKS {
            self.wait
                .next(pump, &self.app, self.start, state, commands, now);
            return 0;
        }
        let now = sdl3::timer::ticks() - self.start;
        if state.touch.coasting() {
            self.app.next_due(now).min(super::wait::COAST_WAIT_MS)
        } else {
            self.app.next_due(now)
        }
    }
}

/// Shows the picture `frame` of a pass that `painted` it, whose texture is up to date, or of one that
/// did not when the window was `exposed`: the texture is then filled again, since the system may have
/// dropped it with the picture.
fn show_pass(
    (screen, texture): (&mut Screen, &mut Texture),
    frame: &Framebuffer,
    (painted, exposed): (bool, bool),
) -> Result<(), CliError> {
    match (painted, exposed) {
        (true, _) => present(screen, texture),
        (false, true) => intro::show(screen, texture, frame),
        (false, false) => Ok(()),
    }
}

/// The bug report form on the web page's one canvas, in the turns of the game: while it is open
/// the game does not run, and its clock does not count the time.
#[cfg(target_os = "emscripten")]
impl Play<'_> {
    fn open_form(&mut self, video: &sdl3::VideoSubsystem, screen: &mut Screen, vfs: &Vfs) {
        match crate::report_form::Open::new(video, &mut screen.canvas, vfs.root()) {
            Ok(form) => self.form = Some((form, sdl3::timer::ticks())),
            Err(e) => rustyzoo::logln!("rustyzoo: warning: no bug report form: {e}"),
        }
    }

    /// A turn of the form, if it is open: when the browser is to call the next one.
    fn form_turn(
        &mut self,
        video: &sdl3::VideoSubsystem,
        pump: &mut EventPump,
        screen: &mut Screen,
    ) -> Option<u64> {
        let (form, from) = self.form.as_mut()?;
        let mut save = || {
            (self.app.report_save())
                .map_err(|e| rustyzoo::logln!("rustyzoo: warning: no save for the bug report: {e}"))
                .ok()
        };
        let Some(quit) = form.turn(video, pump, &mut screen.canvas, &mut save) else {
            return Some(30);
        };
        self.start += sdl3::timer::ticks() - *from;
        self.form = None;
        // The game is drawn again, and a quit request that came meanwhile is its quit.
        self.state.exposed = true;
        if quit {
            self.app.quit_now();
        }
        Some(0)
    }
}

// SDL video needs the main thread on macOS.
#[cfg(all(test, not(target_os = "macos")))]
mod tests;
