//! `rustyzoo run`: the map view's game. With `--headless` it is driven by a scripted clock and a
//! script of commands, or by the log of an earlier run, without a window: it prints the size of
//! the window, the rules profile and the lines of [`App::log_lines`]. Without it the game opens a window (see
//! `window/`) and `--log` writes the same lines to a file, so a log replayed here gives the
//! same frame hashes.

use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};

use rustyzoo::Framebuffer;
use rustyzoo::app::{App, Command, Mouse, frame_hash};
use rustyzoo::camera::Settings;
use rustyzoo::config::Config;
use rustyzoo::entity::Catalogue;
use rustyzoo::framelog::Flushed;
use rustyzoo::intro::{self, Player};
use rustyzoo::music::Music;
use rustyzoo::profile::{self, Profile};
use rustyzoo::render::MapRenderer;
use rustyzoo::sprite::write_png;
use rustyzoo::timing::Timers;
use rustyzoo::ui::interface::Buttons;
use rustyzoo::userdir;
use rustyzoo::vfs::Vfs;
use rustyzoo::zoo::Zoo;

use super::boot::boot;
use crate::cli::{CliError, Report};

pub(crate) mod gamefiles;

/// The most rows `--rows` makes.
const MAX_ROWS: usize = 100_000;

/// The window of a run without `--size`.
const DEFAULT_SIZE: (u32, u32) = (1024, 768);

/// The words after `run <map>`.
#[derive(Debug, Default, PartialEq)]
struct Flags {
    headless: bool,
    /// Where a windowed run writes its log.
    log: Option<String>,
    /// `--shot`: where a windowed run writes the pixels the renderer presents.
    shot: Option<String>,
    /// The passes to run; a windowed run without it ends when the player closes the window.
    passes: Option<u64>,
    /// Milliseconds the scripted clock advances per pass.
    clock: u64,
    script: Option<String>,
    png_every: Option<u64>,
    size: Option<(u32, u32)>,
    out: Option<String>,
    /// A log to run again instead of `passes` and `clock`.
    replay: Option<String>,
    /// `--show`: layouts of the interface to show at the start.
    show: Vec<i32>,
    /// `--rows` and `--text`: what to put into the interface at the start.
    fill: crate::layout::Fill,
    /// `--bare`: the game shows the map view alone, without the main panel.
    bare: bool,
    /// `--map`: the file opens as a bare map, with no research and no scenario resume.
    map: bool,
    /// `--cash`: the cash the game starts with, instead of the one the map stores.
    cash: Option<f32>,
    /// `--seed`: a test run, the generator seeded from this number (main loop 12).
    seed: Option<u32>,
    /// `--profile`: the rules profile, instead of the setting of the user folder.
    profile: Option<Profile>,
    /// `--ui-scale`: the interface scale of the enhanced profile, instead of the setting.
    ui_scale: Option<crate::window::UiScale>,
}

impl Flags {
    /// A player's plain window: no headless run, log, picture, script or seed, which keep the
    /// embedded font so that they draw and replay the same on every system.
    fn interactive(&self) -> bool {
        !self.headless
            && self.log.is_none()
            && self.shot.is_none()
            && self.script.is_none()
            && self.seed.is_none()
    }
}

#[cfg(test)]
fn flags(words: &[&str]) -> Result<Flags, CliError> {
    parse_flags(words, false)
}

/// [`flags`], where `loose` ignores the words that are not flags (the other files a file
/// association passes after the saved game, main menu 3.5 point 4).
fn parse_flags(mut words: &[&str], loose: bool) -> Result<Flags, CliError> {
    let mut flags = Flags::default();
    let (mut passes, mut clock) = (false, false);
    let mut size = false;
    let number = |w: &str| w.parse::<u64>().map_err(|_| CliError::Usage);
    while let [word, rest @ ..] = words {
        words = match (*word, rest) {
            ("--headless", rest) => {
                flags.headless = true;
                rest
            }
            ("--bare", rest) => {
                flags.bare = true;
                rest
            }
            ("--map", rest) => {
                flags.map = true;
                rest
            }
            ("--log", [file, rest @ ..]) => {
                flags.log = Some(file.to_string());
                rest
            }
            ("--shot", [file, rest @ ..]) => {
                flags.shot = Some(file.to_string());
                rest
            }
            ("--passes", [n, rest @ ..]) => {
                if number(n)? == 0 {
                    return Err("--passes: at least one pass".into());
                }
                (flags.passes, passes) = (Some(number(n)?), true);
                rest
            }
            ("--clock", [n, rest @ ..]) => {
                (flags.clock, clock) = (number(n)?, true);
                rest
            }
            ("--script", [file, rest @ ..]) => {
                flags.script = Some(file.to_string());
                rest
            }
            ("--png-every", [n, rest @ ..]) => {
                flags.png_every = Some(number(n)?).filter(|&k| k > 0);
                if flags.png_every.is_none() {
                    return Err(CliError::Usage);
                }
                rest
            }
            ("--size", [text, rest @ ..]) => {
                let (w, h) = text.split_once('x').ok_or(CliError::Usage)?;
                let side = |s: &str| s.parse::<u32>().map_err(|_| CliError::Usage);
                let (w, h) = (side(w)?, side(h)?);
                if w == 0 || h == 0 {
                    return Err("--size: the window needs at least one pixel".into());
                }
                (flags.size, size) = (Some((w, h)), true);
                rest
            }
            ("--replay", [file, rest @ ..]) => {
                flags.replay = Some(file.to_string());
                rest
            }
            ("--show", [id, rest @ ..]) => {
                flags.show.push(id.parse().map_err(|_| CliError::Usage)?);
                rest
            }
            ("--rows", [id, count, rest @ ..]) => {
                let count = count.parse::<usize>().map_err(|_| CliError::Usage)?;
                if count > MAX_ROWS {
                    return Err(format!("--rows: at most {MAX_ROWS} rows").into());
                }
                let id = id.parse().map_err(|_| CliError::Usage)?;
                flags.fill.rows.push((id, count));
                rest
            }
            ("--text", [id, text, rest @ ..]) => {
                let id = id.parse().map_err(|_| CliError::Usage)?;
                flags.fill.texts.push((id, text.to_string()));
                rest
            }
            ("--ask", [id, buttons, rest @ ..]) => {
                let id = id.parse().map_err(|_| CliError::Usage)?;
                let mut shown = Buttons::default();
                for name in buttons.split(',') {
                    match name {
                        "yes" => shown.yes = true,
                        "no" => shown.no = true,
                        "ok" => shown.ok = true,
                        "cancel" => shown.cancel = true,
                        _ => return Err(CliError::Usage),
                    }
                }
                flags.fill.ask = Some((id, shown));
                rest
            }
            ("--cash", [n, rest @ ..]) => {
                let cash = n.parse::<f32>().ok().filter(|c| c.is_finite());
                flags.cash = Some(cash.ok_or("--cash: not a number the cash can hold")?);
                rest
            }
            ("--seed", [n, rest @ ..]) => {
                flags.seed = Some(
                    n.parse()
                        .map_err(|_| "--seed: not a whole number from 0 to 4294967295")?,
                );
                rest
            }
            ("--profile", [name, rest @ ..]) => {
                flags.profile = Some(name.parse().map_err(|e| format!("--profile: {e}"))?);
                rest
            }
            ("--ui-scale", [scale, rest @ ..]) => {
                flags.ui_scale = Some(scale.parse().map_err(|e| format!("--ui-scale: {e}"))?);
                rest
            }
            ("--out", [dir, rest @ ..]) => {
                flags.out = Some(dir.to_string());
                rest
            }
            (word, rest) if loose && !word.starts_with("--") => rest,
            _ => return Err(CliError::Usage),
        };
    }
    // A replay brings its own passes, clock, commands and size. A window runs on the real clock
    // and writes a log instead of printing it.
    let scripted = passes && clock;
    let replayed = flags.replay.is_some()
        && !(passes
            || clock
            || size
            || flags.script.is_some()
            || flags.profile.is_some()
            || flags.ui_scale.is_some());
    let ok = match flags.headless {
        true => {
            flags.log.is_none()
                && flags.shot.is_none()
                && (scripted != flags.replay.is_some())
                && (scripted || replayed)
        }
        false => {
            !clock && flags.replay.is_none() && flags.png_every.is_none() && flags.out.is_none()
        }
    };
    match ok {
        true => Ok(flags),
        false => Err(CliError::Usage),
    }
}

/// The lines `<pass index> <command>` of a script, in file order; blank lines and lines that
/// start with `#` are skipped.
pub fn script(text: &str) -> Result<Vec<(u64, Command)>, String> {
    let mut commands = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let at = |why: String| format!("script line {}: {why}", n + 1);
        let (pass, command) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let pass = pass
            .parse()
            .map_err(|_| at(format!("not a pass: {pass:?}")))?;
        commands.push((pass, command.parse().map_err(at)?));
    }
    // Stable: the commands of one pass keep their order.
    commands.sort_by_key(|&(pass, _)| pass);
    Ok(commands)
}

/// One pass of a log: its index, its clock and the commands it applied.
type Logged = (u64, u64, Vec<Command>);

/// The passes of a log and the seconds of the generator's seedings it tells.
type Replay = (Vec<Logged>, Vec<u32>, Profile);

/// The size, the passes and the seconds of the generator's seedings of a log, as [`App::log_header`]
/// and [`App::log_lines`] print them. A pass is a run of lines with the same index and clock; the
/// lines of the timers only say that the pass ran, and the commands are read back.
fn replay(text: &str) -> Result<((u32, u32), Replay), String> {
    let mut lines = text
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty());
    let (_, header) = lines.next().ok_or("the log is empty")?;
    let size = header
        .strip_prefix("size ")
        .and_then(|s| s.split_once('x'))
        .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
        .ok_or("the log does not start with its size")?;
    let mut passes: Vec<Logged> = Vec::new();
    let mut seeds = Vec::new();
    let mut profile = Profile::default();
    for (n, line) in lines {
        if line.starts_with("startup ") {
            continue;
        }
        let at = |why: String| format!("log line {}: {why}", n + 1);
        // A log without the line is one of the faithful profile, the only one before it.
        if let Some(name) = line.strip_prefix("profile ") {
            profile = name.parse().map_err(at)?;
            continue;
        }
        let mut words = line.splitn(4, ' ');
        let (Some("pass"), Some(pass), Some(clock), rest) =
            (words.next(), words.next(), words.next(), words.next())
        else {
            return Err(at(format!("not a log line: {line:?}")));
        };
        let number = |w: &str, prefix: &str| {
            w.strip_prefix(prefix)
                .and_then(|n| n.parse::<u64>().ok())
                .ok_or_else(|| at(format!("not a pass: {line:?}")))
        };
        let key = (number(pass, "")?, number(clock, "t=")?);
        if passes.last().is_none_or(|p| (p.0, p.1) != key) {
            passes.push((key.0, key.1, Vec::new()));
        }
        let rest = rest.unwrap_or("");
        if let Some(seed) = rest.strip_prefix("sim seed ") {
            seeds.push(
                seed.parse()
                    .map_err(|_| at(format!("not a seed: {line:?}")))?,
            );
        }
        if ![
            "animal ",
            "awards ",
            "building ",
            "dev ",
            "draw ",
            "exhibit ",
            "guest ",
            "interface ",
            "menu ",
            "money ",
            "movie ",
            "music ",
            "sim ",
            "staff ",
            "step ",
            "terrain ",
            "tool ",
            "ui ",
            "unit ",
            "world ",
        ]
        .iter()
        .any(|k| rest.starts_with(k))
        {
            let last = passes.last_mut().expect("just pushed");
            last.2.push(rest.parse().map_err(at)?);
        }
    }
    Ok((size, (passes, seeds, profile)))
}

/// The passes of a headless run: those of a log, or one per step of the scripted clock with the
/// commands of the script that are due.
enum Passes {
    Logged(std::vec::IntoIter<Logged>),
    Scripted {
        next: u64,
        end: u64,
        clock: u64,
        commands: std::iter::Peekable<std::vec::IntoIter<(u64, Command)>>,
    },
}

impl Iterator for Passes {
    type Item = Logged;

    fn next(&mut self) -> Option<Logged> {
        match self {
            Passes::Logged(passes) => passes.next(),
            Passes::Scripted {
                next,
                end,
                clock,
                commands,
            } => {
                if *next >= *end {
                    return None;
                }
                let pass = *next;
                *next += 1;
                let mut due = Vec::new();
                while let Some((_, command)) = commands.next_if(|&(at, _)| at <= pass) {
                    due.push(command);
                }
                Some((pass, pass.saturating_mul(*clock), due))
            }
        }
    }
}

/// Creates the folder that `--png-every` writes its pictures into, when it does not exist yet.
fn create_out_dir(out: &Path) -> Result<(), CliError> {
    std::fs::create_dir_all(out).map_err(|e| format!("cannot create {}: {e}", out.display()).into())
}

/// Loads the map `member` and the types it needs, with `cash` instead of its own if given.
fn load_game(
    vfs: &Vfs,
    member: &str,
    cash: Option<f32>,
) -> Result<(Catalogue, Zoo, rustyzoo::money::Money), CliError> {
    let catalogue = Catalogue::load(vfs)?;
    let (zoo, mut money) = Zoo::parse_money_in(&vfs.read(member)?, &catalogue)
        .map_err(|e| format!("{member}: {e}"))?;
    if let Some(cash) = cash {
        money.set_cash(cash);
    }
    Ok((catalogue, zoo, money))
}

/// What a windowed run takes of the flags, with the commands of the script. The interface scale is
/// the flag, else the setting of the user folder (the tests' machine's is not read), else `auto`.
fn window_flags(
    flags: &mut Flags,
    profile: Profile,
    open: Option<&str>,
    script: Vec<(u64, Command)>,
) -> crate::window::Flags {
    let setting = userdir::dir()
        .filter(|_| !cfg!(test))
        .and_then(|d| userdir::setting(&d, profile::SECTION, crate::window::UI_SCALE_KEY));
    crate::window::Flags {
        open: open.map(str::to_string),
        size: flags.size,
        log: flags.log.clone(),
        passes: flags.passes,
        script,
        shot: flags.shot.clone(),
        show: flags.show.clone(),
        fill: std::mem::take(&mut flags.fill),
        bare: flags.bare,
        map: flags.map,
        seed: flags.seed,
        profile,
        ui_scale: crate::window::resolve_ui_scale(flags.ui_scale, setting.as_deref()),
        stats: flags.interactive() && !cfg!(test),
    }
}

/// The switches of the profile reach a headless game. The enhanced one follows a window that is
/// not there, so the resolution buttons choose the interface scale of the flag, else `auto`
/// (never the setting, so that a replay does not depend on the machine).
fn apply_profile(app: &mut App, profile: Profile, flag: Option<crate::window::UiScale>) {
    if crate::window::follows(profile) {
        app.follow_window(&flag.unwrap_or(crate::window::UiScale::Auto).to_string());
    }
    app.view_in_map(profile.on("view_in_map") == Some(true));
    app.fix_original_bugs(profile.on("fix_original_bugs") == Some(true));
    app.external_commands(profile.on("external_commands") == Some(true));
}

/// Plays the intro movies on the passes of the clock, until the end of each or a command that
/// skips it. Gives true when the run ended (the passes ran out or a command closed the game).
fn play_intros(
    intros: &[intro::Intro],
    size: (u32, u32),
    passes: &mut Passes,
    report: &mut Report,
    png: &impl Fn(u64, &Framebuffer) -> Result<(), CliError>,
) -> Result<bool, CliError> {
    let mut window = Framebuffer::new(size.0, size.1);
    for intro in intros {
        let movie = &intro.movie;
        let (w, h) = movie.size();
        report.line(format_args!(
            "startup movie {} {} frames {} ms {w}x{h}",
            intro.file,
            movie.frame_count(),
            movie.duration_ms()
        ));
        let mut player = Player::new(movie);
        let mut started = None;
        loop {
            let Some((pass, now, due)) = passes.next() else {
                return Ok(true);
            };
            let lead = format!("pass {pass} t={now}");
            for command in &due {
                report.line(format_args!("{lead} {command}"));
            }
            if due
                .iter()
                .any(|c| matches!(c, Command::Quit | Command::Close))
            {
                return Ok(true);
            }
            if due.iter().any(|c| {
                matches!(
                    c,
                    Command::Skip | Command::Key(..) | Command::Mouse(Mouse::Down)
                )
            }) {
                report.line(format_args!("{lead} movie {} skipped", intro.file));
                break;
            }
            let ms = now.saturating_sub(*started.get_or_insert(now));
            if let Some((n, picture)) = player.at(ms) {
                intro::compose(&mut window, &picture);
                report.line(format_args!(
                    "{lead} movie {} frame {n} {:016x}",
                    intro.file,
                    frame_hash(&window)
                ));
                png(pass, &window)?;
            }
            if player.done(ms) {
                report.line(format_args!("{lead} movie {} end", intro.file));
                break;
            }
        }
    }
    Ok(false)
}

/// Arms the crash report of a player's window (see `rustyzoo::crash`). The start statistics go
/// out once the game has loaded (see `rustyzoo::stats`).
fn offer_crash_reports(vfs: &Vfs) {
    let dsn = rustyzoo::crash::DSN;
    rustyzoo::crash::install(dsn, userdir::dir(), vfs.root(), crate::ask_crash_report);
}

/// Off in every normal build: a build for the end-to-end check of the report.
#[cfg(feature = "crash-test")]
fn crash_test() {
    if std::env::var_os("RUSTYZOO_CRASH_TEST").is_some() {
        panic!("crash report test");
    }
}

/// Plays `member`, or, without one, starts up to the main menu, where `open` is the saved game of
/// the command line (main menu 3.5 point 4).
pub fn run(
    vfs: &Vfs,
    member: Option<&str>,
    open: Option<&str>,
    words: &[&str],
) -> Result<(), CliError> {
    let mut flags = parse_flags(words, open.is_some())?;
    if flags.interactive() && !cfg!(test) {
        offer_crash_reports(vfs);
    }
    // Only a game that opens with the run has a main panel to leave out.
    if flags.bare && member.is_none() {
        return Err(CliError::Usage);
    }
    let read = |file: &str| std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"));
    let mut made_with = None;
    let (logged, size, seeds, logged_profile) = match &flags.replay {
        Some(file) => {
            let log = read(file)?;
            let (size, (passes, seeds, profile)) =
                replay(&log).map_err(|e| format!("{file}: {e}"))?;
            made_with = gamefiles::told(&log).map(str::to_string);
            (Some(passes), Some(size), seeds, Some(profile))
        }
        None => (None, flags.size, Vec::new(), None),
    };
    // A replay repeats the profile of its log. The setting of the tests' machine is not read.
    let setting = userdir::dir()
        .filter(|_| !cfg!(test))
        .and_then(|d| userdir::setting(&d, profile::SECTION, profile::KEY));
    let profile =
        logged_profile.unwrap_or_else(|| profile::resolve(flags.profile, setting.as_deref()));
    let commands = match &flags.script {
        Some(file) => script(&read(file)?)?,
        None => Vec::new(),
    }
    .into_iter()
    .peekable();
    let ini = Config::parse(vfs.ini())?;
    let loaded = match member {
        Some(member) => Some(load_game(vfs, member, flags.cash)?),
        None => None,
    };
    rustyzoo::text::use_system_fonts(flags.interactive());
    if !flags.headless {
        let flags = window_flags(&mut flags, profile, open, commands.collect());
        return rustyzoo::crash::guard(|| {
            #[cfg(feature = "crash-test")]
            crash_test();
            crate::window::run(vfs, loaded, &ini, flags)
        });
    }
    let size = size.unwrap_or(DEFAULT_SIZE);
    let out = PathBuf::from(flags.out.as_deref().unwrap_or("."));
    if flags.png_every.is_some() {
        create_out_dir(&out)?;
    }
    let png = |pass: u64, frame: &Framebuffer| -> Result<(), CliError> {
        if flags.png_every.is_some_and(|k| pass.is_multiple_of(k)) {
            let file = out.join(format!("frame-{pass:06}.png"));
            let png = File::create(&file).map_err(|e| format!("{}: {e}", file.display()))?;
            write_png(frame, BufWriter::new(png))
                .map_err(|e| format!("{}: {e}", file.display()))?;
        }
        Ok(())
    };
    // Every pass of the scripted clock, or only the logged ones: a pass in which nothing fires
    // and no command comes changes nothing.
    let mut passes = match logged {
        Some(passes) => Passes::Logged(passes.into_iter()),
        None => Passes::Scripted {
            next: 0,
            end: flags.passes.unwrap_or(0),
            clock: flags.clock,
            commands,
        },
    };
    let menu_catalogue;
    let mut report = Report::new();
    report.line(format_args!("size {}x{}", size.0, size.1));
    report.line(format_args!("profile {profile}"));
    let files = gamefiles::line(vfs);
    report.line(format_args!("{files}"));
    if made_with.is_some_and(|told| told != files) {
        eprintln!(
            "rustyzoo: warning: the log was made with other game files (add-ons, mods or another \
             edition): the replay can differ from it"
        );
    }
    let mut app = match loaded {
        Some((catalogue, zoo, money)) => {
            menu_catalogue = catalogue;
            let mut app = App::new(
                MapRenderer::new(vfs, &menu_catalogue),
                zoo.clone(),
                Settings::from_config(&ini),
                Timers::from_config(&ini),
                size,
            )?;
            app.set_user_folder(userdir::dir());
            if let Some(ui) = crate::layout::load_interface(vfs, size, &flags.show, &flags.fill)? {
                app.set_interface(ui);
            }
            // The game starts with the run: the menu music, which only the log tells of here,
            // fades.
            if flags.bare {
                app.bare();
            }
            if let Some(seed) = flags.seed {
                app.set_seed(seed);
            }
            if !seeds.is_empty() {
                app.set_seeds(seeds);
            }
            app.start_run(zoo, money, Music::from_config(&ini), flags.map);
            app
        }
        None => {
            // The intro movies come first, on the passes of the same clock.
            let (intros, skipped) = intro::list(vfs, &ini);
            for why in skipped {
                eprintln!("rustyzoo: warning: {why}");
            }
            if play_intros(&intros, size, &mut passes, &mut report, &png)? {
                return report.finish();
            }
            let booted = boot(vfs, &ini, size, &flags.show, &mut |_| Ok(()), &mut || {})?;
            menu_catalogue = booted.catalogue;
            for line in booted.lines {
                report.line(format_args!("startup {line}"));
            }
            // A saved game on the command line opens before the menu is shown.
            let menu_app = match open.is_some_and(|p| !p.is_empty()) {
                true => App::held_menu,
                false => App::menu,
            };
            let mut app = menu_app(
                MapRenderer::new(vfs, &menu_catalogue),
                Settings::from_config(&ini),
                Timers::from_config(&ini),
                size,
                booted.interface,
                booted.menu,
                Music::from_config(&ini),
            )?;
            if let Some(seed) = flags.seed {
                app.set_seed(seed);
            }
            if !seeds.is_empty() {
                app.set_seeds(seeds);
            }
            app.start_up(open);
            app
        }
    };
    apply_profile(&mut app, profile, flags.ui_scale);
    let mut lines = Flushed::new(|l: &str| report.line(format_args!("{l}")));
    // A button of the options window asked for the other mode: the switch is made at the next pass.
    let mut asked = None;
    for (pass, now, mut due) in passes {
        due.splice(0..0, asked.take());
        if let Some(frame) = app.pass(now, &due) {
            png(pass, frame)?;
        }
        asked = app.take_mode_request().map(Command::Fullscreen);
        // The pass is logged at the size it drew at, as in a window, which resizes after it.
        lines.pass(&app, pass, now)?;
        // No window to resize: the new size is always taken.
        if let Some(size) = app.take_size_request() {
            app.resized(size, true);
        }
        if app.quit() {
            break;
        }
    }
    lines.finish()?;
    report.finish()
}

#[cfg(test)]
mod tests;
