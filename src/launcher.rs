//! The launcher: a small RustyZoo window shown by a start without arguments, unless the "Show this
//! window at start" box was cleared (`showLauncher=0`) and nothing is missing: no game folder
//! found, or a start question (statistics, crash reports) without an answer. It shows the game
//! folder with a Browse button and the questions this build would ask (none without a server or
//! with reports turned off); Play keeps the folder and the answers in the user settings and starts
//! the game, Quit or closing the window ends the run. A "Game version" choice, Original or
//! Enhanced (the rules profile, `[RustyZoo] profile`), sits above the questions. It draws with the embedded fonts and loads
//! nothing from the game. The picture keeps its proportions in any window, inside the safe area (see
//! [`layout`]); on iOS there is no Quit, the folder is a short line and a line says whether iCloud
//! is on ([`cloud`]). While it is, a "Sync saves with iCloud" box beside the line under the folder
//! switches the sync of the saves, kept at once in the user settings (`[RustyZoo] icloudSync`).
//! The Apple store builds add a "Game Center" box left of the privacy link ([`gamecenter`]).
//!
//! `rustyzoo --setup`, or Shift held at the start, shows it again whatever the answers, with the
//! kept answers, the box and the folder in place; Play keeps the changes, closing it keeps nothing.
//!
//! An official build (see [`update`]) also shows a "Check for updates" box, and opens first on a
//! page that offers a newer version, with the notes of every version newer than this one (in
//! French when the game is, else English): Install, Later, or Skip this version. A Changelog button
//! opens the notes of every version, and a Settings button the page of the settings that the game
//! reads from the user folder (see [`settings`]).
//!
//! A "Report a bug" button in the header (only in a build that sends reports) opens the bug report
//! form over the window, with no save to attach.
//!
//! The launcher's own words (see [`text`]) are in French when the game is, or without a game when
//! the system is, like the notes, else English. A button under the pointer is lit, one held down is
//! drawn pressed, and a click keeps it so for a moment before it acts (see [`press`]). A gamepad
//! works it alone: the D-pad or the left stick moves a focus ring, A acts, B goes back, Start plays;
//! so does a keyboard, with the arrows, Return and Escape (see [`focus`]).

use std::error::Error;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use rustyzoo::profile::{self, Profile};
use std::time::Instant;

use rustyzoo::text::{Font, Justify, to_cp1252};
use rustyzoo::{Framebuffer, changelog, crash, install, stats, streamer, strings, update, userdir};
use sdl3::EventPump;
use sdl3::event::{Event, WindowEvent};
use sdl3::pixels::PixelFormat;
use sdl3::render::ScaleMode;

mod actions;
mod cloud;
mod draw;
mod focus;
mod gamecenter;
pub(crate) mod layout;
mod lines;
mod notes;
mod panels;
pub(crate) mod pick;
mod places;
mod press;
mod questions;
mod settings;
pub(crate) mod text;
mod touch;
mod trial;
use actions::{browse, copy, open_policy, open_window, report, start_install};
pub use actions::{reopen, take_reopen};
#[cfg(test)]
pub(crate) use draw::picture_size;
pub(crate) use draw::{Face, Fonts, Look, bevel, button, checkbox, disc, fit, icon, line, write};
pub use lines::shift_held;
use lines::{folder_line, status};
use panels::{paint_edition, paint_log, paint_questions, paint_update};
use places::{Shown, height, page_hit, place, spots, update_places};
#[cfg(test)]
use places::{hit, log_hit, update_hit};
use press::mouse;
use questions::{answers, kept_profile, needed, shown_at_start, unanswered, wanted};
#[cfg(test)]
use text::language_name;
use touch::finger;

/// The size of the drawing, in a window twice as large; the height is for two questions.
pub(crate) const W: i32 = 480;
const H: i32 = 340;
pub(crate) const SCALE: u32 = 2;
/// The height of one question.
const ROW: i32 = 64;
/// The height of the "Game version" choice, which sits between the game folder and the questions.
const PROFILE_ROW: i32 = 48;

pub(crate) type Rgb = [u8; 3];
pub(crate) const WOOD: [Rgb; 3] = [[122, 84, 46], [168, 124, 74], [70, 46, 24]];
pub(crate) const SAND: [Rgb; 3] = [[226, 208, 160], [246, 234, 198], [170, 148, 98]];
pub(crate) const LEAF: [Rgb; 3] = [[70, 132, 52], [122, 182, 88], [36, 82, 28]];
pub(crate) const GREY: [Rgb; 3] = [[150, 150, 130], [180, 180, 160], [110, 110, 95]];
pub(crate) const GRAIN: Rgb = [112, 76, 41];
pub(crate) const FIELD: Rgb = [250, 244, 224];
pub(crate) const INK: Rgb = [52, 36, 20];
pub(crate) const NOTE: Rgb = [70, 50, 28];
pub(crate) const CREAM: Rgb = [255, 248, 220];
pub(crate) const LINK: Rgb = [20, 56, 140];
pub(crate) const RED: Rgb = [150, 30, 20];
/// The disc and the words of a folder that plays but is limited: a free trial.
const AMBER: [Rgb; 2] = [[214, 140, 18], [128, 76, 0]];
pub(crate) const WHITE: Rgb = [255, 255, 255];

/// The settings keys of the two questions, in the order they are shown.
const KEYS: [&str; 2] = [stats::KEY, crash::KEY];
const QUESTIONS: [(&text::Tr, &text::Tr); 2] = [
    (&text::STATS_Q, &text::STATS_NOTE),
    (&text::CRASH_Q, &text::CRASH_NOTE),
];

/// What a click lands on.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Hit {
    Browse,
    /// The answer to the question in a slot (in `PLACES`), or to the question 0 or 1 (in a hit).
    Answer(usize, bool),
    Privacy,
    Quit,
    Play,
    /// The "Check for updates" box.
    Updates,
    /// The "Show this window at start" box.
    Show,
    /// The Original (faithful) or Enhanced radio button.
    Edition(Profile),
    Install,
    Later,
    Skip,
    /// The Changelog button, and the way back from its page.
    Changelog,
    /// The "Report a bug" button: opens the bug report form.
    Report,
    Back,
    /// The button of a free trial, in the order of the trials.
    Trial(usize),
    /// The buttons of the license page.
    Accept,
    Decline,
    /// The "Sync saves with iCloud" box.
    Icloud,
    /// The "Game Center" box.
    GameCenter,
    /// The "Streamer mode" box.
    Streamer,
    /// The Settings button, then what is on its page (see [`settings`]).
    Settings,
    Tab(settings::Tab),
    /// The + (or -) of a value.
    Step(settings::Set, bool),
    Flip(settings::Set),
    Copy(settings::Copied),
    /// The text field of the page: the Twitch channel, or a word to block.
    Field,
    /// Opens the page of the blocked words, then its buttons: a word is named by its number.
    Words,
    Add,
    Remove(usize),
}

/// Where each clickable thing is: left, top, right, bottom, inclusive.
const PLACES: [(Hit, [i32; 4]); 20] = [
    (Hit::Changelog, [W - 110, 18, W - 24, 42]),
    (Hit::Settings, [W - 190, 18, W - 117, 42]),
    (Hit::Report, [W - 306, 18, W - 197, 42]),
    (Hit::Trial(0), [24, 130, 236, 152]),
    (Hit::Trial(1), [244, 130, 456, 152]),
    (Hit::Browse, [380, 86, 456, 108]),
    (Hit::Icloud, [296, 114, 456, 126]),
    (Hit::Edition(Profile::Faithful), [140, 148, 230, 160]),
    (Hit::Edition(Profile::Enhanced), [250, 148, 340, 160]),
    (Hit::Answer(0, true), [24, 182, 74, 194]),
    (Hit::Answer(0, false), [84, 182, 134, 194]),
    (Hit::Answer(1, true), [24, 246, 74, 258]),
    (Hit::Answer(1, false), [84, 246, 134, 258]),
    (Hit::Privacy, [W - 100, 268, W - 25, 285]),
    (Hit::GameCenter, [24, 271, 316, 283]),
    (Hit::Quit, [24, 302, 124, 328]),
    (Hit::Show, [150, 294, 330, 306]),
    (Hit::Streamer, [150, 308, 330, 320]),
    (Hit::Updates, [150, 322, 330, 334]),
    (Hit::Play, [W - 145, 300, W - 25, 330]),
];

/// The WCAG contrast ratio of two colours.
#[cfg(test)]
pub(crate) fn contrast(a: Rgb, b: Rgb) -> f64 {
    let light = |c: Rgb| {
        let [r, g, b] = c.map(|v| match f64::from(v) / 255.0 {
            v if v <= 0.03928 => v / 12.92,
            v => ((v + 0.055) / 1.055).powf(2.4),
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    };
    let (a, b) = (light(a), light(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// How many colours a picture holds in the rectangle `[l, t, r, b]` of launcher pixels: two for
/// text drawn without smoothing on a flat ground, many when it is smoothed.
#[cfg(test)]
pub(crate) fn colours(fb: &Framebuffer, [l, t, r, b]: [i32; 4]) -> usize {
    let mut seen = std::collections::HashSet::new();
    for y in draw::px(fb, t)..draw::px(fb, b) {
        for x in draw::px(fb, l)..draw::px(fb, r) {
            let at = (y as usize * fb.width as usize + x as usize) * 4;
            seen.insert(fb.pixels[at..at + 3].to_vec());
        }
    }
    seen.len()
}

/// What the launcher shows and the player chose.
struct State {
    folder: Option<PathBuf>,
    /// The language number of the install in `folder`, when the engine can open it.
    language: Option<u32>,
    /// Whether the files in `folder` are the full game or a free trial.
    data: install::Data,
    /// Whether the launcher and its notes are in French: the game is, or (no game found) the system is.
    french: bool,
    /// What the mouse does to the buttons.
    pointer: press::Pointer,
    answers: [Option<bool>; 2],
    /// The rules profile chosen, Original (faithful) or Enhanced.
    profile: Profile,
    /// The questions this build asks.
    asks: [bool; 2],
    /// The "Check for updates" box: `None` when this build does not update.
    updates: Option<bool>,
    /// The "Show this window at start" box.
    at_start: bool,
    /// The "Streamer mode" box: the paths are left out of what the launcher and the game show.
    streamer: bool,
    /// The "Sync saves with iCloud" box, shown while iCloud is on.
    icloud: bool,
    /// The "Game Center" box, shown by the Apple store builds.
    game_center: bool,
    /// The newer version offered, while its page is shown.
    offer: Option<update::Offer>,
    /// The notes of the versions newer than this one, wrapped, on the update page.
    notes: Option<notes::Page>,
    /// The notes of the update feed, for the Changelog page.
    feed_notes: Vec<changelog::Entry>,
    /// The Changelog page, while it is shown.
    log: Option<notes::Page>,
    /// The Settings page, while it is shown.
    settings: Option<settings::Page>,
    /// A line on the update page: why the last install failed.
    note: Option<String>,
    /// An install is running: the window cannot be closed.
    busy: bool,
    /// The free trials, offered in a row of their own while no usable folder was found.
    trials: trial::Flow,
    row: bool,
    /// Where the pick of a folder is.
    pick: pick::Pick,
    /// The "Report a bug" button shows: this build sends reports.
    report: bool,
    /// What the gamepad's focus is on, once a gamepad was used and until the mouse moves.
    focus: Option<Hit>,
    stick: focus::Stick,
    /// Opened from the game (see [`start`]).
    back: bool,
}

impl State {
    fn new(folder: Option<PathBuf>, answers: [Option<bool>; 2], asks: [bool; 2]) -> State {
        let mut state = State {
            folder: None,
            language: None,
            data: install::Data::Full,
            french: false,
            pointer: press::Pointer::default(),
            answers,
            profile: Profile::default(),
            asks,
            updates: None,
            at_start: true,
            streamer: false,
            icloud: true,
            game_center: false,
            offer: None,
            notes: None,
            feed_notes: Vec::new(),
            log: None,
            settings: None,
            note: None,
            busy: false,
            trials: trial::Flow::new(trial::REAL, None),
            row: false,
            pick: pick::Pick::default(),
            report: rustyzoo::bugreport::unavailable().is_none(),
            focus: None,
            stick: focus::Stick::default(),
            back: false,
        };
        state.set_folder(folder);
        state.row = state.language.is_none();
        state
    }

    /// The answer of the folder picker: a folder picked is the game's, a failed pick is said on the
    /// line of the trial row, a closed picker changes nothing.
    fn pick_done(&mut self, answer: Result<Option<PathBuf>, String>) {
        match answer {
            Ok(Some(folder)) => self.set_folder(Some(folder)),
            Ok(None) => {}
            Err(e) => self.trials.note = Some(text::NOT_IMPORTED.fill(self.french, &[&e])),
        }
    }

    fn set_folder(&mut self, folder: Option<PathBuf>) {
        self.language = folder
            .as_deref()
            .filter(|dir| install::usable(dir))
            .map(|dir| strings::Language::of(dir).number);
        self.data = match self.language {
            Some(_) => folder
                .as_deref()
                .map_or(install::Data::Full, install::Data::of),
            None => install::Data::Full,
        };
        self.folder = folder;
        self.french = changelog::french(self.language, changelog::system_locale().as_deref());
    }

    /// `text` as the launcher shows it: without any path in streamer mode.
    fn shown<'a>(&self, text: &'a str) -> std::borrow::Cow<'a, str> {
        let install = self.folder.as_deref().unwrap_or(Path::new(""));
        streamer::hide_if(self.streamer, text, install)
    }

    /// What the folder field shows: the path, or the neutral text in streamer mode.
    fn folder_text(&self) -> String {
        match (&self.folder, self.streamer) {
            (Some(_), true) => streamer::hidden(self.french).into(),
            (folder, _) => folder_line(folder.as_deref(), self.french, cfg!(target_os = "ios")),
        }
    }

    /// Wraps the notes of the update page once, when the offer has just arrived.
    fn build_notes(&mut self, body: &Font, (n, extra): (usize, i32)) {
        if let (Some(offer), None) = (&self.offer, &self.notes) {
            let area = notes::update_area(n, extra);
            let news = changelog::newer_than(&offer.changelog, env!("CARGO_PKG_VERSION"));
            let french = self.french;
            let page = notes::Page::new(&news, french, area[2] - area[0] - 14, |t| body.width(t));
            self.notes = Some(page);
        }
    }

    /// Opens the Changelog page: every version of this build and of the feed.
    fn open_log(&mut self, body: &Font, (n, extra): (usize, i32)) {
        let area = notes::log_area(n, extra);
        let all = changelog::merge(changelog::embedded(), &self.feed_notes);
        let french = self.french;
        let page = notes::Page::new(&all, french, area[2] - area[0] - 14, |t| body.width(t));
        self.log = Some(page);
    }

    /// The mouse wheel: `by` lines down on the page shown (the notes, the Changelog or the license).
    fn scroll(&mut self, by: i32, fonts: &Fonts, (n, extra): (usize, i32)) {
        if self.offer.is_some() {
            let rows = notes::visible(fonts, notes::update_area(n, extra));
            self.notes.iter_mut().for_each(|p| p.scroll(by, rows));
        } else if self.log.is_some() {
            let rows = notes::visible(fonts, notes::log_area(n, extra));
            self.log.iter_mut().for_each(|p| p.scroll(by, rows));
        } else if let Some(page) = &mut self.settings {
            page.scroll(by, n, extra);
        } else {
            self.trials
                .scroll(by, trial::visible(&fonts.body, n, extra));
        }
    }

    /// The extra height of the window: the row of trial buttons, reserved for the whole run.
    fn extra(&self) -> i32 {
        if self.row { trial::ROW } else { 0 }
    }

    /// The numbers of the questions shown, in order.
    fn asked(&self) -> Shown {
        let asked = (0..2).filter(|&q| self.asks[q]).collect();
        let icloud = matches!(crate::icloud::status(), crate::icloud::Icloud::Ready(_));
        Shown::new(
            asked,
            self.updates.is_some(),
            self.language.is_none(),
            self.report,
        )
        .with_icloud(icloud)
        .with_game_center(crate::gamecenter::BUILT)
        .with_copying(self.copying())
        .with_back(self.back)
    }

    /// Whether the launcher is needed whatever the box says, see [`needed`].
    fn missing(&self) -> bool {
        needed(self.folder.as_deref(), self.answers, self.asks)
    }

    /// Play needs a folder the engine opens, not one a copy is about to replace, and an answer to
    /// each question asked.
    fn playable(&self) -> bool {
        self.language.is_some() && !self.copying() && !unanswered(self.answers, self.asks)
    }

    /// Keeps the folder and the answers in the settings folder `user`.
    fn save(&self, user: &Path) -> Result<(), String> {
        if let Some(dir) = &self.folder {
            install::keep(user, dir)?;
        }
        for ((key, answer), asked) in KEYS.iter().zip(self.answers).zip(self.asks) {
            if let (true, Some(answer)) = (asked, answer) {
                crash::keep(user, key, answer)?;
            }
        }
        userdir::save(
            user,
            profile::SECTION,
            profile::KEY,
            &self.profile.to_string(),
        )?;
        // Only a change: a start that never touched the box leaves the default unwritten.
        if let Some(on) = self.updates.filter(|&on| on != update::enabled(Some(user))) {
            update::set_enabled(user, on)?;
        }
        if self.at_start != shown_at_start(Some(user)) {
            crash::keep(user, SHOW, self.at_start)?;
        }
        if self.streamer != streamer::enabled(Some(user)) {
            streamer::keep(user, self.streamer)?;
        }
        Ok(())
    }
}

/// The arguments a start without arguments goes on with: none when the launcher is switched off
/// and not needed, or cannot be shown (a warning), `--data <folder>` after Play; `None` after Quit or an update.
/// With `setup` (`--setup`, or Shift at the start) the launcher always shows, with the answers
/// and the folder already kept, even with `ZT_DATA_DIR` set. With `back` (the settings entry of the
/// game) it also offers the trial buttons beside the folder found, Cancel in place of Quit and
/// Restart in place of Play, and no update page.
pub fn start(setup: bool, back: bool) -> Option<Vec<OsString>> {
    let env = std::env::var_os("ZT_DATA_DIR").is_some_and(|dir| !dir.is_empty());
    if !setup && env {
        return Some(Vec::new());
    }
    update::tidy();
    let user = userdir::dir();
    let asks = [stats::asks(), crash::asks()];
    let mut state = State::new(install::find(), answers(user.as_deref()), asks);
    state.trials = trial::Flow::new(trial::REAL, rustyzoo::trials::fetch::folder());
    state.updates = update::asked().then(|| update::enabled(user.as_deref()));
    state.at_start = shown_at_start(user.as_deref());
    state.streamer = streamer::enabled(user.as_deref());
    state.icloud = crate::icloud::enabled(user.as_deref());
    state.game_center = crate::gamecenter::enabled(user.as_deref());
    state.profile = kept_profile(user.as_deref());
    state.back = back;
    state.row |= back;
    // The page of a new version belongs to a start, not to the settings of a game.
    state.offer = update::pending(user.as_deref()).filter(|_| !back);
    state.feed_notes = state
        .offer
        .iter()
        .flat_map(|o| o.changelog.clone())
        .collect();
    let main = wanted(setup, env, state.at_start, state.missing());
    if !main && state.offer.is_none() {
        return Some(Vec::new());
    }
    let shown = show(&mut state, user.as_deref(), setup);
    finish(shown, main, state, user.as_deref())
}

/// What `start` returns once the window is gone: `None` on Quit or an update, nothing saved; after
/// Play the choices are kept in `user`.
fn finish(
    shown: Result<bool, Box<dyn Error>>,
    main: bool,
    state: State,
    user: Option<&Path>,
) -> Option<Vec<OsString>> {
    match shown {
        Ok(true) if !main => return Some(Vec::new()),
        Ok(true) => {}
        Ok(false) => return None,
        Err(e) => {
            eprintln!("rustyzoo: warning: no launcher: {e}");
            return Some(Vec::new());
        }
    }
    let saved = user.ok_or_else(|| "the system gives no user folder".to_string());
    if let Err(e) = saved.and_then(|user| state.save(user)) {
        eprintln!("rustyzoo: warning: the launcher choices are not kept: {e}");
    }
    let folder = state
        .folder
        .map(PathBuf::into_os_string)
        .unwrap_or_default();
    Some(vec!["--data".into(), folder])
}

/// Flips the update box, and keeps the choice at once unless it is a reopened launcher (`setup`)
/// outside the update page.
fn toggle_updates(state: &mut State, user: Option<&Path>, setup: bool) {
    let on = !state.updates.unwrap_or(true);
    state.updates = Some(on);
    let now = !setup || state.offer.is_some();
    if let Some(Err(e)) = user.filter(|_| now).map(|dir| update::set_enabled(dir, on)) {
        eprintln!("rustyzoo: warning: the update choice is not kept: {e}");
    }
}

/// Shows the window until Play (`true`) or Quit (`false`). The update page comes first when there
/// is an offer: Later and Skip go on to the launcher, or to Play when it is not needed;
/// Install ends with Quit once the new version has started. The update choices are kept in the
/// settings folder `user` at once, except the box of a reopened launcher (`setup`) outside the
/// update page: Play keeps it, Quit leaves it as it was.
fn show(state: &mut State, user: Option<&Path>, setup: bool) -> Result<bool, Box<dyn Error>> {
    let (n, extra) = (state.asked().len(), state.extra());
    let (h, sdl) = (height(n, extra), sdl3::init()?);
    let video = sdl.video()?;
    crate::window::watch_app();
    let mut canvas = sdl3::render::create_renderer(open_window(&video, user, h)?, None)?;
    let textures = canvas.texture_creator();
    let mut texture = textures.create_texture_streaming(PixelFormat::RGBA32, 1, 1)?;
    let mut pump = sdl.event_pump()?;
    let mut pads = watch_pads(&sdl);
    let (mut fonts, mut picture) = (Fonts::new(), Framebuffer::new(1, 1));
    let picked = pick::Inbox::default();
    let mut field = None;
    let installed: Arc<Mutex<Option<Result<(), update::Failed>>>> = Arc::new(Mutex::new(None));
    loop {
        if let Some(done) = installed.lock().ok().and_then(|mut slot| slot.take()) {
            state.busy = false;
            match done {
                Ok(()) => return Ok(false),
                Err(failed) => state.note = Some(not_installed(&failed, state.french)),
            }
        }
        if let Some(dir) = state.trials.poll() {
            state.set_folder(Some(dir));
        }
        state.trials.french = state.french;
        let body = &fonts.body;
        state.build_notes(body, (n, extra));
        state.trials.wrap(
            trial::area(n, extra)[2] - trial::area(n, extra)[0] - 14,
            |t| body.width(t),
        );
        if let Some(told) = picked.lock().ok().and_then(|mut slot| slot.take()) {
            state.told(told, Instant::now());
        }
        // Drawn in the safe area of the window, at one scale, again after a move to a screen of
        // another density or a turn of the device.
        let out = canvas.output_size()?;
        let area = crate::window::area_of(canvas.window(), out);
        let layout = layout::layout((area.0, area.1, area.2, area.3), h);
        let (pw, ph) = layout.picture;
        if (picture.width, picture.height) != (pw, ph) {
            picture = Framebuffer::new(pw, ph);
            texture = textures.create_texture_streaming(PixelFormat::RGBA32, pw, ph)?;
            texture.set_scale_mode(ScaleMode::Nearest);
        }
        focus::keep(state, &spots(state, &state.asked(), extra));
        paint(&mut picture, &mut fonts, state);
        texture.update(None, &picture.pixels, pw as usize * 4)?;
        layout::present(&mut canvas, &texture, &layout)?;
        let sizes = (canvas.window().size(), out);
        // Not between a press and its release: the on-screen keyboard may move the picture.
        if !state.pointer.held() {
            let want = settings::typed_at(state).map(|at| layout.area(at, sizes, h));
            crate::window::field_input(canvas.window(), &mut field, want);
        }
        let now = Instant::now();
        let wait = state
            .pointer
            .wait(now)
            .map_or(100, |d| d.as_millis().clamp(1, 100) as u32);
        let events = next_events(&mut pump, wait);
        let now = Instant::now();
        let target = |state: &State, x: f32, y: f32| {
            let (x, y) = layout.point((x, y), sizes, h);
            page_hit(state, x, y, extra)
        };
        for event in events {
            (pads.iter_mut().zip(event.as_ref())).for_each(|(pad, e)| pad.watch(e));
            let paste = || video.clipboard().clipboard_text().ok();
            let ours = settings::typed(state, event.as_ref(), user, target, paste);
            let event = if ours { None } else { event };
            match event {
                Some(Event::Quit { .. })
                | Some(Event::Window {
                    win_event: WindowEvent::CloseRequested,
                    ..
                }) if !state.busy => return Ok(false),
                Some(Event::MouseWheel { integer_y, .. }) => {
                    state.scroll(integer_y.saturating_mul(-3), &fonts, (n, extra));
                }
                _ => {}
            }
            let asked = event.as_ref().is_some_and(crate::opened::note);
            if asked && state.offer.is_none() && !state.busy && state.playable() {
                return Ok(true);
            }
            let row = fonts.body.line_height();
            let at = |x: f32, y: f32| layout.point((x, y), sizes, h).1;
            let (rows, dragged) = finger(state, event.as_ref(), at, row, now);
            state.scroll(rows, &fonts, (n, extra));
            // A drag is no click: its release lands nowhere.
            let event = if dragged { None } else { event };
            let places = spots(state, &state.asked(), extra);
            let clicked = mouse(state, event.as_ref(), now, target)
                .or_else(|| focus::pad(state, event.as_ref(), now, &places));
            let clicked = clicked.or_else(|| state.pointer.take_due(now));
            match clicked {
                Some(Hit::Changelog) => state.open_log(&fonts.body, (n, extra)),
                Some(Hit::Back) if state.settings.iter_mut().any(|p| p.close_words()) => {}
                Some(Hit::Back) => (state.log, state.settings) = (None, None),
                Some(Hit::Settings) => state.settings = Some(settings::Page::open(user)),
                Some(Hit::Report) => {
                    let form = (&video, &mut pump, state.folder.as_deref());
                    if report(form, (&mut canvas, &texture, &layout)) {
                        return Ok(false);
                    }
                }
                Some(Hit::Trial(i)) if state.language.is_none() || state.back => {
                    if let Some(dir) = state.trials.click(i) {
                        state.set_folder(Some(dir));
                    }
                }
                Some(Hit::Accept) => state.trials.accept(),
                Some(Hit::Decline) => state.trials.decline(),
                Some(Hit::Updates) if state.updates.is_some() => toggle_updates(state, user, setup),
                Some(Hit::Show) => state.at_start = !state.at_start,
                Some(Hit::Streamer) => state.streamer = !state.streamer,
                Some(Hit::Icloud) => cloud::toggle(state, user),
                Some(Hit::GameCenter) => gamecenter::toggle(state, user),
                Some(Hit::Edition(profile)) => state.profile = profile,
                Some(Hit::Install) if !state.busy => start_install(state, &installed),
                Some(Hit::Skip | Hit::Later) if !state.busy => {
                    if let (Some(Hit::Skip), Some(offer), Some(dir)) = (clicked, &state.offer, user)
                        && let Err(e) = update::skip(dir, &offer.version)
                    {
                        eprintln!("rustyzoo: warning: the skipped version is not kept: {e}");
                    }
                    state.offer = None;
                    if !wanted(setup, false, state.at_start, state.missing()) {
                        return Ok(true);
                    }
                }
                Some(Hit::Browse) if state.pick == pick::Pick::Idle => {
                    state.pick = pick::Pick::Open;
                    browse(
                        state.folder.as_deref(),
                        canvas.window(),
                        Arc::downgrade(&picked),
                    );
                }
                Some(Hit::Answer(question, yes)) => state.answers[question] = Some(yes),
                Some(Hit::Privacy) => open_policy(),
                Some(Hit::Quit) => return Ok(false),
                Some(Hit::Play) if state.playable() => return Ok(true),
                Some(hit) => {
                    let page = state.settings.iter_mut();
                    page.for_each(|page| page.act(hit, user, |t| copy(&video, t)));
                }
                None => {}
            }
        }
    }
}

/// What the update page says of an install that failed.
fn not_installed(failed: &update::Failed, french: bool) -> String {
    match failed {
        update::Failed::Untouched(e) => text::NOT_UPDATED.fill(french, &[&e.to_string()]),
        update::Failed::NotStarted(e) => text::NOT_STARTED.fill(french, &[&e.to_string()]),
    }
}

/// The gamepads, only to receive their events, plugged in at any time.
fn watch_pads(sdl: &sdl3::Sdl) -> Option<crate::window::pad::Pad> {
    let settings = crate::window::pad::Settings {
        speed: 100,
        invert_y: false,
    };
    crate::window::pad::Pad::open(sdl, settings)
}

/// The events of one frame: the first within `wait` milliseconds (`None` on a timeout), then all
/// that are already queued. Handled one per frame, a stream of mouse moves would hold a click back.
fn next_events(pump: &mut EventPump, wait: u32) -> Vec<Option<Event>> {
    let mut events = vec![pump.wait_event_timeout_ms(wait)];
    events.extend(pump.poll_iter().map(Some));
    events
}

fn paint(fb: &mut Framebuffer, fonts: &mut Fonts, state: &State) {
    page(fb, fonts, state);
    let places = spots(state, &state.asked(), state.extra());
    let at = state.focus.and_then(|f| places.iter().find(|p| p.0 == f));
    if let Some(&(_, at)) = at {
        focus::ring(fb, at);
    }
}

fn page(fb: &mut Framebuffer, fonts: &mut Fonts, state: &State) {
    let asked = state.asked();
    let (n, extra) = (asked.len(), state.extra());
    let h = height(n, extra);
    bevel(fb, [0, 0, W - 1, h - 1], WOOD, 3);
    for y in (6..h - 6).step_by(7) {
        line(fb, (4, y), (W - 5, y + 2), GRAIN);
    }
    bevel(fb, [10, 8, W - 11, 50], LEAF, 2);
    icon(fb, 18, 13);
    let title = (&mut fonts.title, 58, W, 29);
    write(fb, title, b"RustyZoo", CREAM, Justify::Left);

    bevel(fb, [10, 58, W - 11, h - 50], SAND, 2);
    if let Some(offer) = &state.offer {
        paint_update(fb, fonts, state, offer);
        return;
    }
    if let Some(page) = &state.log {
        paint_log(fb, fonts, state, page);
        return;
    }
    if let Some(page) = &state.settings {
        settings::paint(fb, fonts, state, page);
        return;
    }
    if let Some(license) = &state.trials.license {
        trial::paint_license(
            fb,
            fonts,
            (license, &state.pointer, state.french),
            (n, extra),
        );
        return;
    }
    let fr = state.french;
    let look = |hit| state.pointer.look(hit);
    if state.report {
        let at = place(Hit::Report, n, extra);
        let label = to_cp1252(text::FORM_TITLE.get(fr));
        let report = look(Hit::Report);
        button(fb, &mut fonts.bold, at, &label, SAND, INK, report);
    }
    for (hit, label) in [
        (Hit::Settings, text::SETTINGS),
        (Hit::Changelog, text::CHANGELOG),
    ] {
        let (at, label) = (place(hit, n, extra), to_cp1252(label.get(fr)));
        button(fb, &mut fonts.bold, at, &label, SAND, INK, look(hit));
    }
    let folder_title = to_cp1252(text::GAME_FOLDER.get(fr));
    write(
        fb,
        (&mut fonts.bold, 24, W, 74),
        &folder_title,
        INK,
        Justify::Left,
    );
    cloud::paint(fb, fonts, state, &asked);
    pick::paint(fb, fonts, state, &asked);
    let trial = state.language.is_some() && state.data != install::Data::Full;
    let (colour, ink) = match (state.language.is_some(), trial) {
        _ if state.copying() => (NOTE, INK),
        (true, true) => (AMBER[0], AMBER[1]),
        (true, false) => (LEAF[0], LEAF[2]),
        _ => (RED, RED),
    };
    disc(fb, 24, 114, 13, colour, colour);
    if state.copying() {
        // Three dots.
        for x in [27, 30, 33] {
            line(fb, (x, 120), (x, 121), WHITE);
        }
    } else if trial {
        // An exclamation mark.
        for x in [30, 31] {
            line(fb, (x, 117), (x, 121), WHITE);
            line(fb, (x, 123), (x, 124), WHITE);
        }
    } else if state.language.is_some() {
        line(fb, (27, 120), (29, 123), WHITE);
        line(fb, (29, 123), (33, 116), WHITE);
        line(fb, (28, 120), (30, 123), WHITE);
        line(fb, (30, 123), (34, 116), WHITE);
    } else {
        line(fb, (27, 117), (33, 123), WHITE);
        line(fb, (33, 117), (27, 123), WHITE);
    }
    let line_text = to_cp1252(&status(state));
    write(
        fb,
        (&mut fonts.body, 42, W, 120),
        &line_text,
        ink,
        Justify::Left,
    );
    if asked.shows(Hit::Trial(0), extra) {
        let note = state.trials.note.as_deref().map(|n| state.shown(n));
        trial::paint_row(
            fb,
            fonts,
            (&state.trials, &state.pointer),
            (n, note.as_deref()),
        );
    }
    paint_edition(fb, fonts, state);
    if n > 0 {
        let y = 138 + extra + PROFILE_ROW;
        line(fb, (24, y), (W - 25, y), SAND[2]);
        line(fb, (24, y + 1), (W - 25, y + 1), SAND[1]);
    }

    paint_questions(fb, fonts, state);
    gamecenter::paint(fb, fonts, state, &asked);

    if asked.shows(Hit::Quit, extra) {
        let quit = to_cp1252(if state.back { text::CANCEL } else { text::QUIT }.get(fr));
        let at = place(Hit::Quit, n, extra);
        button(fb, &mut fonts.bold, at, &quit, SAND, INK, look(Hit::Quit));
    }
    if let Some(on) = state.updates.filter(|_| asked.shows(Hit::Updates, extra)) {
        let label = to_cp1252(text::UPDATES.get(fr));
        let at = place(Hit::Updates, n, extra);
        checkbox(fb, fonts, at, (&label, on, CREAM));
    }
    let label = to_cp1252(text::SHOW.get(fr));
    let at = place(Hit::Show, n, extra);
    checkbox(fb, fonts, at, (&label, state.at_start, CREAM));
    let label = to_cp1252(text::STREAMER.get(fr));
    let at = place(Hit::Streamer, n, extra);
    checkbox(fb, fonts, at, (&label, state.streamer, CREAM));
    let (colours, ink, play) = if state.playable() {
        (LEAF, CREAM, look(Hit::Play))
    } else {
        (GREY, [210, 210, 195], Look::Rest)
    };
    let go = if state.back {
        text::RESTART
    } else {
        text::PLAY
    };
    let (label, at) = (to_cp1252(go.get(fr)), place(Hit::Play, n, extra));
    button(fb, &mut fonts.play, at, &label, colours, ink, play);
}

/// A state for the tests of the focus: a game found and every question answered, or neither.
#[cfg(test)]
fn tests_state(playable: bool, asks: [bool; 2]) -> State {
    let answers = if playable { [Some(true); 2] } else { [None; 2] };
    let mut state = State::new(None, answers, asks);
    state.language = playable.then_some(0x09);
    state.row = !playable;
    state
}

/// The settings key of that box, `[RustyZoo] showLauncher`.
const SHOW: &str = "showLauncher";

#[cfg(test)]
mod tests;
