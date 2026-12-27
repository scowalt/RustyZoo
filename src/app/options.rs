//! The game options window (ui layout 16.1 to 16.6): its start-up values, what each control does
//! and writes, the video check, and the notice that asks for a restart. The window is layout 5.
//!
//! The settings are read from `Options::ini`, a copy of the ini file the changes are written to
//! as well as to the settings of the user folder, so "the value in the ini" is always the latest.

mod experiments;
pub use experiments::ExperimentControl;

use super::*;
use crate::timing::ini_whole;
use crate::ui::layout::DISABLED;

/// The button of the main bar that opens the game options window (its File tab saves, loads and
/// quits).
pub const OPTIONS_BUTTON: i32 = 1004;
const HELP_BUTTON: i32 = 1509;
/// How far below Exit Game the button of the enhanced profile sits (the distance between the four
/// buttons of the page).
pub(super) const FILE_STEP: i32 = 31;
pub(super) const FILE_TAB: i32 = 1506;
const SHORT: i32 = 1520;
const LONG: i32 = 1521;
const DELAY: i32 = 1523;
const DURATION: i32 = 1525;
const SCROLL: i32 = 1515;
const MUSIC: i32 = 1513;
const VOLUME: i32 = 1511;
/// The resolution buttons and the sizes they ask for.
const RESOLUTIONS: [(i32, (i32, i32)); 3] = [
    (1517, (800, 600)),
    (1518, (1024, 768)),
    (1519, (1280, 1024)),
];
/// The resolution buttons of the enhanced profile: each sets the interface scale `[RustyZoo]
/// uiScale` instead of a game size, and shows its own label.
const SCALES: [(i32, &str, &str); 3] = [
    (1517, "1", "Small"),
    (1518, "auto", "Auto"),
    (1519, "max", "Large"),
];
/// The largest side of a game size, in pixels.
const MAX_SIDE: i64 = 8192;

/// The size when it is one the game can take: at least 800x600, no side above [`MAX_SIDE`].
fn game_size(w: i64, h: i64) -> Option<(u32, u32)> {
    let ok = (800..=MAX_SIDE).contains(&w) && (600..=MAX_SIDE).contains(&h);
    ok.then_some((w as u32, h as u32))
}

/// The game size that follows an output of `out` pixels (the enhanced profile's `fit_screen`): the
/// output itself, at least 800x600 and at most [`MAX_SIDE`] a side. A smaller output keeps 800x600
/// and the picture is letterboxed in it.
pub fn fitted_size(out: (u32, u32)) -> (u32, u32) {
    let side = |n: u32, min: i64| i64::from(n).clamp(min, MAX_SIDE) as u32;
    (side(out.0, 800), side(out.1, 600))
}
const WINDOW_MODE: i32 = 1587;
const FULL_SCREEN: i32 = 1588;
/// The terrain blending buttons, the first being level 0.
const TERRAIN: i32 = 1590;
const HIGH: i32 = 1539;
const LOW: i32 = 1546;
pub(super) const BIT16: i32 = 1551;
const BIT8: i32 = 1552;
const COLORED: i32 = 1555;
const MONO: i32 = 1556;
/// The strings: the restart notice, and the refusals to leave full screen.
const RESTART: i32 = 11700;
const TOO_SMALL: i32 = 22007;
const TOO_SHALLOW: i32 = 22008;
/// The panels that showing the window hides (16.1 point 3.1), besides the tool panels
/// ([`Build::hide_panels`]): the zoo status, show, research, hiring and developer panels, the
/// plaques, and the exhibit, animal, guest and staff panels.
const HIDDEN_PANELS: [i32; 12] = [
    14,
    803,
    10,
    34,
    27,
    28,
    show::LAYOUT,
    research_panel::LAYOUT,
    exhibit::LAYOUT,
    animal::LAYOUT,
    guest::LAYOUT,
    staff::LAYOUT,
];

/// The desktop of the display: width, height and bits per pixel.
pub type Display = (i32, i32, i32);

/// What the options window keeps between two looks.
pub(crate) struct Options {
    /// The ini file with the changes made since the start.
    ini: Config,
    started: bool,
    shown: bool,
    experiments: Option<experiments::Experiments>,
    /// `loadHalfAnims` and `use8BitSound` when the window was shown (16.1 point 3.5).
    remembered: (i32, i32),
    /// `menuMusicMaxAttenuation`, read once (16.2 point 1).
    max_attenuation: i32,
    /// The global term of the sound rules (sound 4.3).
    pub(super) global: i32,
    alternate: bool,
    display: Option<Display>,
    /// The mode and display the video check last looked at.
    checked: Option<(bool, Option<Display>)>,
    /// The mode the player asked the window for with a button, until the shell takes it.
    request: Option<bool>,
    /// The size a resolution button asked for, until the shell takes it (16.9 point 1).
    size: Option<(u32, u32)>,
    /// The game size follows the window (the enhanced profile): a resize is not remembered in the
    /// settings, which keep the size of the player's choice.
    follows: bool,
    /// The view stays inside the map (the enhanced profile's `view_in_map`).
    pub(super) in_map: bool,
    /// The original's bugs are fixed (the enhanced profile's `fix_original_bugs`).
    pub(super) fixes: bool,
    /// The rules profile (see [`World::profile`]).
    pub(super) profile: crate::profile::Profile,
    /// Outside events are applied (the enhanced profile's `external_commands`).
    pub(super) external: bool,
    /// The speed button and its key are there (the enhanced profile's `game_speed`).
    pub(super) speeds: bool,
    /// Which game data the install holds, read once (for [`App::trial_whys`]).
    pub(super) data: Option<crate::install::Data>,
    /// The `mouseScrollY` the ini had at the start, before the faithful start copies the
    /// horizontal step over it.
    scroll_y: i32,
    /// The interface scale of the game that follows the window, as the setting says it.
    scale: String,
    /// The scale a resolution button chose, until the shell takes it.
    scale_request: Option<String>,
}

impl Options {
    pub(super) fn new(ini: &[u8]) -> Options {
        let ini = Config::parse(ini).unwrap_or_default();
        Options {
            started: false,
            shown: false,
            experiments: None,
            remembered: (0, 0),
            max_attenuation: -1000,
            global: crate::music::global_term(&ini),
            alternate: crate::cursor::alternate(&ini),
            display: None,
            checked: None,
            request: None,
            size: None,
            follows: false,
            in_map: false,
            fixes: false,
            profile: crate::profile::Profile::Faithful,
            external: false,
            speeds: false,
            data: None,
            scroll_y: 32,
            scale: String::new(),
            scale_request: None,
            ini,
        }
    }

    fn get(&self, section: &str, key: &str, default: i32) -> i32 {
        ini_whole(&self.ini, section, key).unwrap_or(default)
    }

    /// `[advanced] loadHalfAnims` and `use8BitSound`.
    fn restart_keys(&self) -> (i32, i32) {
        (
            self.get("advanced", "loadHalfAnims", 0),
            self.get("advanced", "use8BitSound", 0),
        )
    }
}

/// The slider position of the map scroll speed `v` (16.2).
pub(super) fn scroll_position(v: i32, fixes: bool) -> i64 {
    if fixes {
        // The inverse of `scroll_step` (O18): the thumb does not drift at each start.
        return (0..=100)
            .find(|&p| scroll_step(p) >= v)
            .unwrap_or(100)
            .into();
    }
    (f64::from(v) * 0.008333333333333333 * 100.0) as i64
}

/// The scroll step of the slider position `s` (16.4 point 4).
pub(super) fn scroll_step(s: i32) -> i32 {
    8 - (f64::from(s) * 0.01 * -120.0) as i32
}

/// The terrain preset of a level (16.5): blending, then `normal`, `click` and `drag`.
fn preset(level: i32) -> (bool, i32, i32, i32) {
    match level {
        0 => (false, 0, 0, 0),
        1 => (true, 3, 4, 4),
        2 => (true, 2, 1, 3),
        _ => (true, 0, 0, 0),
    }
}

impl App<'_> {
    /// Writes `key` of `section` to the settings, to the copy of the ini file and to the user
    /// folder; with a `default`, a value the ini already has (or, with no key, the default) is
    /// left alone.
    fn put(&mut self, section: &str, key: &str, value: i32, default: Option<i32>) {
        if default.is_some_and(|d| self.options.get(section, key, d) == value) {
            return;
        }
        self.put_text(section, key, &value.to_string());
    }

    fn put_text(&mut self, section: &str, key: &str, text: &str) {
        self.options.ini.set(section, key, text);
        match (&mut self.menu, &self.user) {
            (Some(menu), _) => menu.write_back(section, key, text),
            (None, Some(dir)) => {
                if let Err(e) = crate::userdir::save(dir, section, key, text) {
                    crate::logln!("rustyzoo: warning: {e}");
                }
            }
            _ => {}
        }
    }

    /// The controls take the values of the ini file, once, at the interface build (16.2): each is
    /// set without running its action, then what the value asks for is applied. The map view
    /// exists then (point 6), so the whole table is applied before any game.
    pub(super) fn options_start(&mut self) {
        if self.ui.is_none() || std::mem::replace(&mut self.options.started, true) {
            return;
        }
        let o = &self.options;
        let get = |section, key, default| o.get(section, key, default);
        let (help, delay) = (get("UI", "helpType", 0), get("UI", "tooltipDelay", 1));
        let duration = get("UI", "tooltipDuration", 5000);
        let scroll = get("UI", "mouseScrollX", 32);
        let scroll_y = get("UI", "mouseScrollY", 32);
        let (max, music) = (
            get("UI", "menuMusicMaxAttenuation", -1000),
            get("UI", "menuMusicAttenuation", -1000),
        );
        let volume = get("UI", "userAttenuation", 0);
        let level = get("advanced", "level", 2);
        let (half, eight) = o.restart_keys();
        let colored = get("UI", "useAlternateCursors", 0);
        self.options.max_attenuation = max;
        if let Some(ui) = &mut self.ui {
            ui.pick(if help == 0 { SHORT } else { LONG });
            ui.set_slider(DELAY, (i64::from(delay) - 1) / 10);
            ui.set_slider(DURATION, (i64::from(duration) - 500) / 100);
            ui.set_slider(MUSIC, 100 - (i64::from(music) - i64::from(max)) / 50);
            ui.set_slider(VOLUME, (100 - i64::from(volume) / 15).clamp(0, 100));
            ui.pick(if half == 0 { HIGH } else { LOW });
            ui.pick(if eight == 0 { BIT16 } else { BIT8 });
            ui.pick(if colored == 0 { COLORED } else { MONO });
            if (0..4).contains(&level) {
                ui.pick(TERRAIN + level);
            }
        }
        self.tooltip_delay((i64::from(delay) - 1) / 10);
        self.tooltip_duration((i64::from(duration) - 500) / 100);
        self.help_build();
        self.options.scroll_y = scroll_y;
        self.put("UI", "mouseScrollX", scroll, Some(32));
        self.scroll_rows();
        self.options.global = crate::music::user_term(volume);
        if (0..4).contains(&level) {
            self.terrain_level(level, true);
        }
    }

    /// The scroll slider and steps from the ini (camera 9.2): the original sets the vertical step
    /// to the horizontal one; with the fixes `mouseScrollY` is kept and the thumb does not drift.
    fn scroll_rows(&mut self) {
        let scroll = self.options.get("UI", "mouseScrollX", 32);
        let fixes = self.options.fixes;
        let y = if fixes { self.options.scroll_y } else { scroll };
        if let Some(ui) = &mut self.ui {
            ui.set_slider(SCROLL, scroll_position(scroll, fixes));
        }
        self.set_scroll(scroll, y);
        self.put("UI", "mouseScrollY", y, Some(32));
    }

    /// The tooltip's delay for the slider position `s` (16.2): `10 s + 1` ms.
    fn tooltip_delay(&mut self, s: i64) {
        let Some(ui) = &mut self.ui else { return };
        let mut settings = ui.settings();
        settings.tooltip_delay = u32::try_from((10 * s + 1).max(0)).unwrap_or(u32::MAX);
        ui.set_settings(settings);
    }

    /// The tooltip's duration for the slider position `s`: `100 s + 500` ms.
    fn tooltip_duration(&mut self, s: i64) {
        if let Some(ui) = &mut self.ui {
            ui.set_tooltip_duration(i32::try_from(100 * s + 500).unwrap_or(i32::MAX));
        }
    }

    /// The scroll steps of the camera become `x` and `y`, now and for the games that open later
    /// (the faithful camera reads only `x`).
    fn set_scroll(&mut self, x: i32, y: i32) {
        self.settings.mouse = x;
        self.settings.mouse_y = y;
        if let Some(game) = &mut self.game {
            game.camera.settings.mouse = x;
            game.camera.settings.mouse_y = y;
        }
    }

    /// The terrain preset of `level` (16.5): the renderer blends or not, the map is drawn again
    /// at once, and the four keys are written.
    fn terrain_level(&mut self, level: i32, start: bool) {
        let (blend, normal, click, drag) = preset(level);
        if self.renderer.set_blending(blend)
            && let Some(game) = &mut self.game
        {
            game.world.touch();
        }
        let keys = [
            ("level", level, 2),
            ("drag", drag, 3),
            ("click", click, 1),
            ("normal", normal, 2),
        ];
        for (key, value, default) in keys {
            self.put("advanced", key, value, start.then_some(default));
        }
    }

    pub fn game_options_visible(&self) -> bool {
        self.game.is_some()
            && self.options.shown
            && !self.modal()
            && !self.help_shown()
            && !self.report_wanted
            && !self.quit
    }

    /// The window shown or hidden since the last look (16.1), and a change of mode or display.
    pub(super) fn options_pass(&mut self) {
        self.options_start();
        if self.game.is_some() && self.options.follows {
            self.report_button();
        }
        if self.options.follows {
            self.trial_whys();
        }
        self.settings_entry();
        self.experiments_pass();
        if self.game.is_none() {
            return;
        }
        let Some(ui) = self.ui.as_mut() else { return };
        let shown = ui.shown(OPTIONS_PANEL);
        if shown && !self.options.shown {
            ui.set_button(BULLDOZER, false, true);
            Build::hide_panels(ui);
            for id in HIDDEN_PANELS {
                ui.set_hidden(id, true);
            }
            let enabled = ui
                .tree
                .find(FILE_TAB)
                .is_some_and(|i| ui.tree.elements[i].state & DISABLED == 0);
            if enabled {
                ui.select_member(FILE_TAB);
            }
            if self.options.follows {
                // A scale that no button gives (a number) selects none.
                for (id, scale, label) in SCALES {
                    ui.set_text(id, label.as_bytes());
                    ui.set_button(id, scale == self.options.scale, true);
                }
            } else {
                let width = i32::try_from(self.frame.width).unwrap_or(0);
                if let Some((id, _)) = RESOLUTIONS.iter().find(|(_, (w, _))| *w == width) {
                    ui.pick(*id);
                }
            }
            self.options.checked = None;
            self.options.remembered = self.options.restart_keys();
        } else if !shown && self.options.shown {
            // The button is deselected after the notice, once OK answers it (16.6 point 4).
            let restart = self.options.restart_keys() != self.options.remembered;
            if restart && self.notice(RESTART) {
                self.asked = Some(Asked::Restart);
                if let Some(ui) = &mut self.ui {
                    ui.set_button(OPTIONS_BUTTON, true, true);
                }
            } else if let Some(ui) = &mut self.ui {
                ui.set_button(OPTIONS_BUTTON, false, true);
            }
        }
        self.options.shown = shown;
        let look = (self.fullscreen, self.options.display);
        if self.options.checked != Some(look) {
            self.options.checked = Some(look);
            self.video_check();
        }
    }

    /// The enhanced profile's "Report a bug" button under Exit Game (once): it opens the form of
    /// F8 for a player without that key.
    fn report_button(&mut self) {
        if self
            .ui
            .as_ref()
            .is_none_or(|ui| ui.text(REPORT_BUTTON).is_some())
        {
            return;
        }
        let fr = crate::bugreport::french(self.renderer.vfs().root());
        let label = crate::bugreport::BUTTON;
        let tip = crate::bugreport::BUTTON_TIP;
        let tip = (if fr { tip.1 } else { tip.0 }).to_string();
        let text = to_cp1252(if fr { label.1 } else { label.0 });
        let size = (self.frame.width as i32, self.frame.height as i32);
        if let Some(ui) = &mut self.ui
            && ui.add_button_below(EXIT_BUTTON, REPORT_BUTTON, &text, FILE_STEP)
        {
            ui.set_tip(REPORT_BUTTON, tip);
            ui.resize(size.0, size.1);
        }
    }

    /// A question box with an OK button and the exclamation picture. Whether it is open.
    fn notice(&mut self, string: i32) -> bool {
        let Some(ui) = &mut self.ui else { return false };
        let text = to_cp1252(&ui.string(string));
        self.menu_events
            .push(format!("options notice {}", ui.string(string)));
        let open = ui.ask(QUESTION, &text, Buttons::OK);
        if open {
            research::exclaim(ui, self.renderer.vfs());
        }
        open
    }

    /// The main bar's Options button goes up, when the window is hidden and its notice answered.
    pub(super) fn restart_answered(&mut self) {
        if let Some(ui) = &mut self.ui {
            ui.deselect_button(OPTIONS_BUTTON);
        }
    }

    /// Which resolutions and which of the two mode buttons the display allows (16.3 point 3).
    fn video_check(&mut self) {
        let (w, h) = (self.frame.width as i32, self.frame.height as i32);
        let (dw, dh, db) = self.options.display.unwrap_or((i32::MAX, i32::MAX, 32));
        let (full, follows) = (self.fullscreen, self.options.follows);
        let Some(ui) = &mut self.ui else { return };
        for (id, (rw, rh)) in RESOLUTIONS {
            // In full screen the game scales its picture to any display that is large enough. The
            // buttons of a game that follows the window are scales, which any display takes.
            let fits = follows
                || match full {
                    true => dw >= rw && dh >= rh,
                    false => dw > rw && dh > rh,
                };
            ui.set_enabled(id, fits);
        }
        if full {
            ui.set_enabled(WINDOW_MODE, w < dw && h < dh && db > 8);
        }
        ui.reveal(WINDOW_MODE, full);
        ui.reveal(FULL_SCREEN, !full);
    }

    /// One pass (see `run_pass`). A pass that ends the program saves the main volume as
    /// `[UI] userAttenuation` (sound 4.3).
    pub fn pass(&mut self, now: u64, commands: &[Command]) -> Option<&Framebuffer> {
        let drew = self.run_pass(now, commands).is_some();
        if self.quit {
            self.put("UI", "userAttenuation", self.options.global, Some(0));
        }
        drew.then_some(&self.frame)
    }

    /// The whole picture as the last pass that painted left it.
    pub fn frame(&self) -> &Framebuffer {
        &self.frame
    }

    /// The window run ended normally (a quit, or the end of `--passes`): the marker of the
    /// autosaves goes, so that only a crash leaves a recovery to offer.
    pub fn end_run(&mut self) {
        if let Some(autosave) = &mut self.autosave {
            autosave.playing(false);
        }
    }

    /// The desktop of the display, as the shell sees it (16.3).
    pub fn set_display(&mut self, display: Option<Display>) {
        self.options.display = display;
    }

    /// The game size follows the window or display at the interface scale `scale` (the text of
    /// the setting): its resizes write no `screenwidth` and `screenheight`, and the resolution
    /// buttons choose the scale.
    pub fn follow_window(&mut self, scale: &str) {
        self.options.follows = true;
        self.options.scale = scale.to_string();
    }

    /// The rules profile of the game, in the open game and in the next ones; its switches are
    /// set one by one.
    pub fn profile(&mut self, profile: crate::profile::Profile) {
        self.options.profile = profile;
        if let Some(game) = &mut self.game {
            game.world.profile = profile;
            // A run opens its game before it says its profile.
            if profile == crate::profile::Profile::Enhanced {
                let (vfs, cat) = (self.renderer.vfs(), self.renderer.catalogue());
                let stored = game.world.zoo.expansion;
                (game.build).add_mods(cat, cat.brought_by_mods(vfs), stored);
            }
        }
    }

    /// The `view_in_map` switch: the camera keeps the view inside the map's box on the screen, in
    /// the open game and in the next ones.
    pub fn view_in_map(&mut self, on: bool) {
        self.options.in_map = on;
        if let Some(game) = &mut self.game {
            game.camera.set_inside(&game.world.zoo, on);
        }
    }

    /// The `external_commands` switch: the commands of the outside world are applied, else
    /// refused with a warning and left out of the log.
    pub fn external_commands(&mut self, on: bool) {
        self.options.external = on;
    }

    /// The `game_speed` switch: the game speed button and its key, else neither exists.
    pub fn game_speed(&mut self, on: bool) {
        self.options.speeds = on;
    }

    /// The speed plate slides out of the bar and back (a player's window; a scripted run shows
    /// or hides it at once).
    pub fn slide_speed_plate(&mut self) {
        self.drawer.slides = true;
    }

    /// The pointer is a finger's (or not): it is no hover, and only a tap brings the plate out.
    pub fn touch_pointer(&mut self, touch: bool) {
        self.drawer.touch = touch;
    }

    /// The most time a pass may spend on the steps of a game speed above x1 (a window only: a
    /// headless run has none, so that its log never depends on the machine).
    pub fn step_budget(&mut self, budget: Option<std::time::Duration>) {
        self.step_budget = budget;
    }

    /// The `fix_original_bugs` switch (see [`World::fixes`]), in the open game and in the next ones.
    pub fn fix_original_bugs(&mut self, on: bool) {
        let flipped = self.options.fixes != on;
        self.options.fixes = on;
        if let Some(ui) = &mut self.ui {
            ui.fixes = on;
        }
        // The start rows ran at the interface build, before the switch: redo the scroll ones.
        if flipped && self.options.started {
            self.scroll_rows();
        }
        self.renderer.set_fixes(on);
        if let Some(game) = &mut self.game {
            game.world.fixes = on;
            game.camera.set_fixes(on);
        }
        self.cannot_open();
        self.unopened = false;
    }

    /// Whether the original's bugs are fixed: the interface and the sound read it.
    pub fn fixes(&self) -> bool {
        self.options.fixes
    }

    /// The interface scale a resolution button chose, once: the shell takes it, as the text of the
    /// setting.
    pub fn take_ui_scale_request(&mut self) -> Option<String> {
        self.options.scale_request.take()
    }

    /// The mode a button of the window asked for, once: the shell switches and tells the game.
    pub fn take_mode_request(&mut self) -> Option<bool> {
        self.options.request.take()
    }

    /// The global term of the sound rules, from the main volume (sound 4.3).
    pub fn user_term(&self) -> i32 {
        self.options.global
    }

    /// Whether the alternate cursors are on.
    pub fn alternate_cursors(&self) -> bool {
        self.options.alternate
    }

    /// Switches the alternate cursors (Ctrl+C, the buttons): the ini is written and the matching
    /// button selected (16.6 point 3). The shell builds the cursors again.
    pub fn set_alternate_cursors(&mut self, on: bool) {
        if std::mem::replace(&mut self.options.alternate, on) == on {
            return;
        }
        self.put("UI", "useAlternateCursors", i32::from(on), None);
        if let Some(ui) = &mut self.ui {
            ui.pick(if on { MONO } else { COLORED });
        }
    }

    /// What the player did in the unit lists and the options window since the last look.
    pub(super) fn windows_acted(&mut self) {
        self.lists_acted();
        self.options_acted();
    }

    /// The buttons and sliders of the window that the player used since the last look.
    pub(super) fn options_acted(&mut self) {
        let Some(ui) = &mut self.ui else { return };
        let buttons = [
            SHORT,
            LONG,
            HIGH,
            LOW,
            BIT16,
            BIT8,
            COLORED,
            MONO,
            WINDOW_MODE,
            FULL_SCREEN,
        ];
        let ids: Vec<i32> = (buttons.into_iter())
            .chain([HELP_BUTTON])
            .chain(RESOLUTIONS.map(|r| r.0))
            .chain(TERRAIN..TERRAIN + 4)
            .collect();
        let pressed = ui.take_selected_of(&ids);
        let moved: Vec<(i32, i32)> = (self.ui_actions[self.acted..].iter())
            .filter_map(|a| match *a {
                Action::Scroll(id, s) => Some((id, s)),
                _ => None,
            })
            .collect();
        let rows: Vec<i32> = (self.ui_actions[self.acted..].iter())
            .filter_map(|a| match *a {
                Action::Row(help::LIST, row) => Some(row),
                _ => None,
            })
            .collect();
        for id in pressed {
            self.option_pressed(id);
        }
        // A row of the help window's list: its topic.
        for row in rows {
            if self.game.is_some() {
                self.help_show(usize::try_from(row).unwrap_or(usize::MAX));
            }
        }
        for (id, s) in moved {
            self.option_moved(id, s);
        }
    }

    fn option_pressed(&mut self, id: i32) {
        let restart = |this: &mut Self, key: &str, value: i32| {
            if this.options.get("advanced", key, 0) != value {
                this.put("advanced", key, value, None);
            }
        };
        match id {
            SHORT | LONG => {
                self.put("UI", "helpType", i32::from(id == LONG), None);
                if let Some(ui) = &mut self.ui {
                    let mut settings = ui.settings();
                    settings.long_help = id == LONG;
                    ui.set_settings(settings);
                }
            }
            HIGH | LOW => restart(self, "loadHalfAnims", i32::from(id == LOW)),
            BIT16 | BIT8 => restart(self, "use8BitSound", i32::from(id == BIT8)),
            COLORED | MONO => self.set_alternate_cursors(id == MONO),
            WINDOW_MODE | FULL_SCREEN => self.mode_pressed(id == FULL_SCREEN),
            HELP_BUTTON if self.game.is_some() => self.help_open(true),
            t if (TERRAIN..TERRAIN + 4).contains(&t) => self.terrain_level(t - TERRAIN, false),
            _ => {
                // The size asked equals the current one: nothing is written or changed (16.9
                // point 5).
                if self.options.follows {
                    return self.scale_pressed(id);
                }
                let Some((_, (w, h))) = RESOLUTIONS.into_iter().find(|r| r.0 == id) else {
                    return;
                };
                let now = (self.frame.width, self.frame.height);
                let want = (w.unsigned_abs(), h.unsigned_abs());
                self.options.size = (want != now).then_some(want);
            }
        }
    }

    /// A resolution button of a game that follows the window: the interface scale is kept in the
    /// settings and asked of the shell, unless it is the current one.
    fn scale_pressed(&mut self, id: i32) {
        let Some((_, scale, _)) = SCALES.into_iter().find(|s| s.0 == id) else {
            return;
        };
        if scale != self.options.scale {
            self.options.scale = scale.to_string();
            self.put_text(crate::profile::SECTION, crate::profile::UI_SCALE_KEY, scale);
            self.options.scale_request = Some(scale.to_string());
        }
    }

    /// The size a resolution button asked for, once: the shell resizes and tells the game with
    /// [`App::resized`].
    pub fn take_size_request(&mut self) -> Option<(u32, u32)> {
        self.options.size.take()
    }

    /// A `size W H` command: the size is asked of the shell as a resolution button does, unless
    /// it is the current one. A side below 800x600 or above [`MAX_SIDE`] is refused with a log
    /// line (not in the original, which has the three buttons only).
    pub(super) fn size_asked(&mut self, w: i32, h: i32) {
        let Some(want) = game_size(i64::from(w), i64::from(h)) else {
            self.menu_events.push(format!("size refused {w} {h}"));
            return;
        };
        if want != (self.frame.width, self.frame.height) {
            self.options.size = Some(want);
        }
    }

    /// The shell resized to `size`, or `ok` is false because it could not (16.9 points 3 and 4).
    /// On success the keys are written; then, either way, the interface is resolved again and
    /// the video and zoom checks run. The scroll, zoom and rotation are not touched. Any size
    /// from 800x600 is taken, not only those of the buttons (a size outside is ignored).
    pub fn resized(&mut self, size: (u32, u32), ok: bool) {
        if game_size(size.0.into(), size.1.into()).is_none() {
            return;
        }
        if !ok {
            let button = (RESOLUTIONS.iter()).find(|r| (r.1.0 as u32, r.1.1 as u32) == size);
            if let (Some((id, _)), Some(ui)) = (button, &mut self.ui) {
                ui.set_enabled(*id, false);
            }
            return self.video_check();
        }
        if !self.options.follows {
            self.put("user", "screenwidth", size.0 as i32, None);
            self.put("user", "screenheight", size.1 as i32, None);
        }
        // The surface is made again at the new size, cleared (inferred), and the whole screen is
        // drawn again at the next pass (inferred).
        (self.frame, self.painted, self.stale) = (Framebuffer::new(size.0, size.1), None, None);
        if self.ui.is_some() {
            self.map = Framebuffer::new(size.0, size.1);
        }
        // The map view is the whole window: its size follows, the scroll stays (inferred).
        let view = (size.0 as i32, size.1 as i32);
        if let Some(game) = &mut self.game {
            game.camera.resize(&game.world.zoo, view);
        }
        if let Some(ui) = &mut self.ui {
            ui.resize(view.0, view.1);
        }
        self.video_check();
        self.zoom_check();
    }

    /// Window Mode or Full Screen: the switch is asked of the shell, only if the display is in
    /// the other state; to a window it is refused when the desktop is not larger than the game
    /// or has 8 bits per pixel (16.3 point 5).
    pub(super) fn mode_pressed(&mut self, full: bool) {
        if full == self.fullscreen {
            return;
        }
        self.start_busy();
        let (w, h) = (self.frame.width as i32, self.frame.height as i32);
        if let (false, Some((dw, dh, db))) = (full, self.options.display) {
            if db < 9 {
                {
                    self.notice(TOO_SHALLOW);
                    return;
                }
            }
            if dw <= w || dh <= h {
                {
                    self.notice(TOO_SMALL);
                    return;
                }
            }
        }
        self.options.request = Some(full);
    }

    fn option_moved(&mut self, id: i32, s: i32) {
        match id {
            VOLUME => {
                self.options.global = match s {
                    0 => 5000,
                    s => (100 - s).saturating_mul(15),
                };
                if let Some(game) = &mut self.game {
                    game.global = self.options.global;
                }
                if let Some(music) = &mut self.music {
                    music.set_global(self.options.global);
                    self.music_changed = true;
                }
            }
            MUSIC => {
                let value = self
                    .options
                    .max_attenuation
                    .saturating_add((100 - s).saturating_mul(50));
                self.put("UI", "menuMusicAttenuation", value, None);
            }
            DELAY => {
                self.tooltip_delay(s.into());
                if self.options.fixes {
                    let ms = s.saturating_mul(10).saturating_add(1);
                    self.put("UI", "tooltipDelay", ms, None);
                }
            }
            DURATION => {
                self.tooltip_duration(s.into());
                if self.options.fixes {
                    let ms = s.saturating_mul(100).saturating_add(500);
                    self.put("UI", "tooltipDuration", ms, None);
                }
            }
            SCROLL => {
                let step = scroll_step(s);
                self.set_scroll(step, step);
                self.put("UI", "mouseScrollX", step, None);
                self.put("UI", "mouseScrollY", step, None);
            }
            _ => {}
        }
    }
}
