//! Opening a game: from the file the menu or a script read, with its camera, interface and
//! scenario, and the start of a game from the menu.

use super::*;
use crate::profile::Profile;
use crate::status::completed::Completed;
use crate::zoo::Missing;

impl App<'_> {
    /// Opens a game on `zoo`: its stored camera, the first draw, and a simulation whose next step is
    /// the cap, as after the original's blocking load (main loop 3.5). A failure leaves the app
    /// as it was.
    ///
    /// This is a bare map: the start hook of the date hooks does not run (cheats 6.4 point 6).
    pub(super) fn open_game(&mut self, zoo: Zoo, money: Money) -> Result<(), RenderError> {
        self.open_game_as(zoo, money, false)
    }

    /// The zoo of a file before version 99, which stores no date for its show records, with the
    /// date the game held before this load replaces it (zoo format 4.3).
    fn dated(&self, mut zoo: Zoo) -> Zoo {
        if zoo.version < 99 {
            let held = crate::timing::file_time(self.sim.calendar().elapsed_ms());
            zoo.shows.date_old_records(held);
        }
        zoo
    }

    /// Opens a file the game read ([`App::open_game`]). A saved game (`saved`) whose scenario cannot
    /// be read is refused before anything changes: the load fails with a message that names the
    /// file when it is not there, else with the old-version message (research 7.2).
    pub(super) fn open_zoo(&mut self, zoo: Zoo, money: Money, saved: bool) -> Result<(), String> {
        let unread = zoo
            .scenario_file()
            .filter(|_| saved)
            .filter(|file| Scenario::prepare(self.renderer.vfs(), file).is_none());
        if let Some(file) = unread {
            // A file that is not there (an empty one is not either) says so; one that is there and
            // cannot be read keeps the old-version message (research 7.2).
            let vfs = self.renderer.vfs();
            return Err(match vfs.contains(&file) {
                false => {
                    let mods = Missing::mods_of(&zoo, vfs);
                    if !mods.is_empty() {
                        crate::sayln!("rustyzoo: the scenario file {file} is not here");
                        Missing::mod_lines(&mods)
                            .iter()
                            .for_each(|l| crate::sayln!("{l}"));
                    }
                    let fr = crate::bugreport::french(vfs.root());
                    missing::scenario_text(&file, &mods, fr)
                }
                true => crate::zoo::ZooError::TooOld(zoo.version).to_string(),
            });
        }
        self.open_game_as(zoo, money, saved)
            .map_err(|e| e.to_string())
    }

    /// The `[UI] userAttenuation` global term of the sound rules.
    fn global_term(&self) -> i32 {
        self.options.global
    }

    /// The build panel of a game that opens, with the rewards its ini unlocks.
    fn new_build(&self, stored: u32, exhibits: usize) -> Build {
        let (vfs, cat) = (self.renderer.vfs(), self.renderer.catalogue());
        let mut build = Build::new(installed_expansions(vfs))
            .with_selector(expansion_entries(vfs), stored)
            .with_exhibits(exhibits)
            .unlocked(cat, &scenario_ui::reward_ini(&self.menu, vfs));
        if self.options.profile == Profile::Enhanced {
            build.add_mods(cat, cat.brought_by_mods(vfs), stored);
        }
        build
    }

    /// [`App::open_game`] for a saved game when `saved`: the scenario it names builds the research
    /// tree and its research section is read (research 7.2, before the entities' own steps). A
    /// saved game whose scenario block loads runs the start hook after the resume triggers
    /// (cheats 6.3 point 2, 6.4).
    pub(super) fn open_game_as(
        &mut self,
        zoo: Zoo,
        money: Money,
        saved: bool,
    ) -> Result<(), RenderError> {
        let zoo = self.dated(zoo);
        // Every file load stops the loops of the sleigh and the biplane (cheats 6.4, 6.5.1).
        self.cheats.season.loops_stopped();
        let file = zoo.scenario_file().filter(|_| saved);
        let research = saved.then(|| (file.clone(), zoo.research().to_vec()));
        let goals = (zoo.scenario_states(), zoo.version >= 86);
        let names = zoo.carried.goals.clone();
        let stored = zoo.expansion;
        let size = (self.frame.width as i32, self.frame.height as i32);
        let mut camera = Camera::open(&zoo.view, size, self.settings);
        if self.fullscreen {
            camera.set_fullscreen(&zoo, None, true);
        }
        camera.set_inside(&zoo, self.options.in_map);
        camera.set_fixes(self.options.fixes);
        let brush = (zoo.view.brush & 0xff) as usize;
        let language = crate::strings::Language::in_game(self.renderer.vfs());
        let mut world = World::with_language(zoo, |e| self.renderer.shape(e), language);
        world.fixes = self.options.fixes;
        world.profile = self.options.profile;
        let staged = self.renderer.stage(&world.zoo, camera.rotation, false)?;
        self.drawn_at = Some(Look::of(&camera, false));
        self.painted = None;
        self.restart_simulation();
        self.scenario_clean();
        self.sim
            .start_game(world.zoo.tiles.len(), world.zoo.clocks.clone());
        let soundscape = Soundscape::load(self.renderer.vfs(), file.as_deref());
        self.sim.set_soundscape(soundscape);
        world.units.set_period(self.sim.ai.status_period);
        self.set_up_loaded(file.as_deref(), saved, &world.zoo);
        let mut tree = research.and_then(|(file, section)| self.loaded_research(file?, &section));
        // The animals are cut by the types as the file leaves them, the programs lengthen them
        // after (save games 15.5). Their availability follows the scenario's resume.
        let applied = tree
            .as_mut()
            .map(|t| t.apply(self.renderer.catalogue(), &mut world.research));
        let (flags, section_life) = applied.map_or((None, Vec::new()), |(f, l)| (Some(f), l));
        if let Some(ui) = &self.ui {
            world.units.guest_name = ui.string(GUEST_NAME);
            world.units.names = self.type_names(ui);
            world.name_loaded_entities(self.renderer.catalogue());
        }
        let types = crate::terrain::types(self.renderer.vfs());
        let water = place::water(&types);
        let reset = self.sim.ai.animal_reset_interval;
        world.set_install(self.renderer.vfs(), water.clone(), reset);
        // The show numbers come first: the load gives the animals their show lists.
        world.units.show = crate::show::Params::load(self.renderer.vfs());
        self.sim.load(&mut world, self.renderer.catalogue());
        self.sim
            .fences_loaded(&mut world, self.renderer.catalogue());
        self.settle_units(&mut world);
        let exhibits = world.exhibits().list().len();
        // The terrain brush starts at the size the file stores (terrain editing 4.1); a size
        // outside 1 to 5 leaves the default.
        let mut terrain = Tool::new(
            types.clone(),
            crate::terrain::elevation_cost(self.renderer.vfs().ini()),
        );
        terrain.set_size(brush);
        self.ui.iter_mut().for_each(Interface::clear_messages);
        self.game = Some(Game {
            world,
            staged,
            camera,
            paused: false,
            grid: false,
            choice: false,
            money,
            told: None,
            bar: None,
            bars: None,
            finances: Finances::default(),
            funding: Default::default(),
            awards_page: Awards::default(),
            window: Default::default(),
            build: self.new_build(stored, exhibits),
            placing: pending::Placing {
                tints: Tints::load(self.renderer.vfs()),
                ..Default::default()
            },
            water,
            smart: place::smart_fences(self.renderer.vfs().ini()),
            extra: Extra::default(),
            terrain,
            marks: Vec::new(),
            selection: None,
            shown: None,
            pointed: None,
            confirm: place::confirm_sell(self.renderer.vfs().ini()),
            undoable: false,
            dozer: bulldozer::Dozer::default(),
            sweep: None,
            naming: Default::default(),
            panel: Default::default(),
            animal: Default::default(),
            staff: Default::default(),
            recovery: Default::default(),
            guest: Default::default(),
            research: Default::default(),
            building: Default::default(),
            show: Default::default(),
            selected: None,
            carry: None,
            held: None,
            vehicles: Vec::new(),
            global: self.global_term(),
            view: Default::default(),
            minimap: None,
        });
        // The game screen's set-up: running, the pause button shown; the zoom buttons follow the
        // zoom of the file (camera 8.4 point 5, ui layout 7.11 point 4).
        self.pause_to(false);
        self.zoom_check();
        self.view_sync();
        self.used_heard();
        let scenario = file.and_then(|f| Scenario::prepare(self.renderer.vfs(), &f));
        // The scenario resumes first (its triggers, then the goal states), then the research
        // section completes the programs over their availability, then the ini rewards (7.3).
        let mut forced = false;
        if let Some(mut scenario) = scenario {
            let words = self.goal_words(&mut scenario, names, &goals);
            self.sim
                .resume_scenario(scenario, words.as_deref().unwrap_or(&goals.0), goals.1);
            // The section replaces a forced research for the types (7.3), not for the animals.
            if let Some(s) = self.sim.scenario() {
                forced = !s.gui().take_forced().is_empty();
            }
            self.scenario_avail();
            // The start hook follows the resume triggers; a saved game without a scenario block,
            // with an empty or a failed one does not run it (cheats 6.3 point 2, 6.4 points 5 to 7).
            self.game_started();
            self.sim.add_scenario_ambients();
        }
        // The lookup of the recorded rewards follows the open's triggers (entity types 10.4).
        self.look_up_unlocks();
        if let (Some(tree), Some(flags), Some(game)) = (tree, flags, &mut self.game) {
            let ini = scenario_ui::reward_ini(&self.menu, self.renderer.vfs());
            let life = tree.loaded_life(self.renderer.catalogue(), forced, section_life);
            crate::animal::lengthen_loaded(&mut game.world, &life);
            game.build.start_research(self.renderer.catalogue(), &flags);
            // The resumed scenario sets the selector over the file's value if it has a rule for it.
            game.build.set_scenario(tree.off, tree.selection);
            game.world.units.upgrades = research::upgrades(&tree);
            game.build
                .after_triggers(self.renderer.catalogue(), &ini, &[]);
            game.window.completed = Completed::replay(&tree);
            self.sim.set_research(tree);
        }
        if let Some(ui) = &mut self.ui {
            Build::first_tabs(ui);
            zoo_window::reset_tabs(ui);
        }
        self.name_exhibits(saved);
        self.say_definitions_cut();
        Ok(())
    }

    /// The buildings loaded with users are heard from the stored camera, before the first step
    /// (guest buildings 10.2 point 2).
    fn used_heard(&mut self) {
        if let Some(game) = &mut self.game {
            game.world.units.hearing = game.hearing();
            crate::building::use_sound::loaded(&mut game.world, self.renderer.catalogue());
        }
    }

    /// The states for the goals of `scenario`: they go to the goals by name when the file knows the
    /// names and they fit, else by position, as the original does (mods 27 points 3 and 5); a save
    /// before the groups (version 86) has no words for them. The Enhanced version parks the states
    /// no goal takes (27 point 6).
    fn goal_words(
        &self,
        scenario: &mut Scenario,
        names: Option<crate::zoo::Goals>,
        goals: &(Vec<u32>, bool),
    ) -> Option<Vec<u32>> {
        let names = names.filter(|_| goals.1)?;
        match self.options.profile == crate::profile::Profile::Enhanced {
            true => scenario.words_parking(&names, &goals.0),
            false => scenario.words_by_name(&names, &goals.0),
        }
    }

    /// The load sets every exhibit's stored name again (cheats 2.2).
    fn name_exhibits(&mut self, saved: bool) {
        let game = self.game.as_ref().filter(|_| saved);
        for name in game.map(|g| g.world.loaded_names()).unwrap_or_default() {
            self.name_hook(Subject::Exhibit, &name);
        }
    }

    /// Tells the player on the message line when the definition files were too many to read all.
    fn say_definitions_cut(&mut self) {
        if !self.renderer.catalogue().definitions_cut {
            return;
        }
        let words = &crate::entity::DEFINITIONS_CUT;
        let fr = crate::bugreport::french(self.renderer.vfs().root());
        if let Some(ui) = &mut self.ui {
            ui.message_after_pause(&to_cp1252(if fr { words.1 } else { words.0 }), kinds::PLAIN);
        }
    }

    /// What a file just read sets over the defaults. The resume of a scenario sets them up again
    /// (economy, marketing), the game section then restores the price as saved, whatever the range
    /// (zoo status 3.1, 11). The marketing word of the file comes over the set-up's level; a load
    /// with no scenario block and a bare map keep the configuration of the game before
    /// (marketing 3.2, 3.3, 7.2).
    fn set_up_loaded(&mut self, file: Option<&str>, saved: bool, zoo: &Zoo) {
        self.opened = self.opened.wrapping_add(1);
        self.notes.old = None;
        self.notes.lines.clear();
        if saved {
            if let Some(file) = file {
                self.scenario_economy(file);
                self.marketing_set_up(file);
            }
            self.sim.status.price = zoo.clocks.status.price;
        }
        if let Some(word) = zoo.marketing() {
            self.sim.marketing_mut().load(word);
        }
    }

    /// The rating check that ends every load (zoo status 16).
    pub(super) fn loaded_check(&mut self) {
        if let Some(game) = &mut self.game {
            let cat = self.renderer.catalogue();
            self.sim.loaded(&game.world, cat, &mut game.money);
        }
    }

    /// Opens the game that was read, or tells why it was not. Whether it opened.
    pub(super) fn open(&mut self, start: &Start, read: Result<(Zoo, Money), String>) -> bool {
        // What the file lacks is told for a saved game of the player's, and logged for a map or
        // scenario of the game's own files.
        let read = read.map(|(mut zoo, money)| {
            self.bring_back(&mut zoo);
            (zoo, money)
        });
        let lost = read.as_ref().ok();
        let lost = lost.map(|(zoo, _)| Missing::of(zoo, self.renderer.vfs()));
        match self.open_read(start, read) {
            Ok(()) => {
                if let Some(mut lost) = lost {
                    if let Some(game) = &self.game {
                        lost.built(&game.world.zoo);
                    }
                    let file = self.menu.as_ref().and_then(|m| m.file(&start.path));
                    let file = file.unwrap_or_else(|| start.path.clone().into());
                    self.read_without(&file, lost, start.scenario.is_some());
                }
                true
            }
            Err(why) => {
                self.say(&why);
                false
            }
        }
    }

    /// [`App::open`] that leaves telling the failure to the caller.
    fn open_read(
        &mut self,
        start: &Start,
        read: Result<(Zoo, Money), String>,
    ) -> Result<(), String> {
        // A saved game loads its research section; a start ignores it (research 7.4).
        let saved = start.scenario.is_none();
        read.and_then(|(zoo, money)| self.open_zoo(zoo, money, saved))?;
        self.loaded_check();
        self.begin(start);
        Ok(())
    }

    /// The first of the end of the start-up (main menu 3.5 points 1 to 3, 7, 8): the tutorial that
    /// is due is started as its scenario is, and the keys that tell it started are written at
    /// once. A start that fails writes nothing and tries no other tutorial: only a map that opens
    /// but does not load says why. Whether a tutorial started.
    pub(super) fn first_run(&mut self) -> bool {
        let Some(menu) = &mut self.menu else {
            return false;
        };
        let Some((file, keys)) = menu.first_tutorial() else {
            return false;
        };
        menu.start_file(self.renderer.vfs(), file);
        let Some(Request::Open(start)) = menu.take_request() else {
            return false;
        };
        if !self.open_file(&start) {
            return false;
        }
        if let Some(menu) = &mut self.menu {
            for key in keys {
                menu.write_back("UI", key, "1");
            }
        }
        true
    }

    /// Opens the plain file of `start` as a saved game, as the end of the start-up does: a path
    /// that does not open says nothing, a file that does not load says why. Whether the game opened.
    pub(super) fn open_file(&mut self, start: &Start) -> bool {
        if !self.menu.as_ref().is_some_and(|m| m.has_file(&start.path)) {
            return false;
        }
        self.start_busy();
        let Some(menu) = &self.menu else {
            return false;
        };
        let read = menu.load(&start.path, self.renderer.catalogue());
        self.open(start, read)
    }

    /// `load FILE` of a script: a saved game opens as a Continue does. Whether it opened.
    pub(super) fn load_saved(&mut self, file: &str) -> bool {
        self.start_busy();
        let catalogue = self.renderer.catalogue();
        let read = std::fs::read(file).map_err(|e| format!("{file}: {e}"));
        let read = read.and_then(|bytes| {
            Zoo::parse_money_in(&bytes, catalogue).map_err(|e| format!("{file}: {e}"))
        });
        self.open(&Start::load(file), read)
    }

    /// The file a run starts on, opened as Continue does (research, scenario resume, the load's
    /// checks), with the menu `music` fading as the game starts. The window and the headless run
    /// share it. A file that does not load (its scenario is not installed) is a warning: the map
    /// as read stays, with its own money.
    pub fn continue_game(&mut self, mut zoo: Zoo, money: Money, music: Option<Music>) -> bool {
        self.bring_back(&mut zoo);
        // Nothing is looked at for a zoo that holds and did nothing with kept records.
        let c = &zoo.carried;
        let lost = (!c.keep.is_empty() || c.lost || c.back != Default::default())
            .then(|| Missing::of(&zoo, self.renderer.vfs()));
        // A process that has played nothing holds the AI clock at 0 (zoo format 6.4).
        let ticks = self.sim.forget_ticks();
        self.music = music;
        let opened = self.open_read(&Start::load(""), Ok((zoo, money.clone())));
        if let Some(mut lost) = lost {
            if let (Ok(()), Some(game)) = (&opened, &self.game) {
                lost.built(&game.world.zoo);
            }
            if let Some(line) = lost.keep_line("zoo") {
                crate::sayln!("{line}");
            }
        }
        if let Err(why) = &opened {
            crate::logln!("rustyzoo: warning: {why}; the file opens as a map");
            self.sim.set_ticks(ticks);
            self.set_money(money);
            let music = self.music.take();
            self.start_game(music);
        }
        opened.is_ok()
    }

    /// The file a run starts on: [`App::continue_game`], or with `as_map` the map as read, with no
    /// research and no scenario resume.
    pub fn start_run(&mut self, zoo: Zoo, money: Money, music: Option<Music>, as_map: bool) {
        if as_map {
            self.set_money(money);
            self.start_game(music);
        } else {
            self.continue_game(zoo, money, music);
        }
    }

    /// `scenario FILE` of a script: the menu starts the scenario as its Play button does. Without a
    /// menu (a run of a map) there is nothing to start it from.
    pub(super) fn play_scenario(&mut self, file: &str) {
        let Some(menu) = &mut self.menu else { return };
        menu.start_file(self.renderer.vfs(), file);
        self.requested();
    }

    /// The economy file the scenario `file` names under `[start] economy` comes over the settings
    /// (zoo status 3.1); a file that cannot be read is a warning.
    pub(super) fn scenario_economy(&mut self, file: &str) {
        let vfs = self.renderer.vfs();
        let name = Config::parse(&vfs.read(file).unwrap_or_default())
            .ok()
            .and_then(|c| {
                let name = c.section("start")?.get("economy")?;
                Some(String::from_utf8_lossy(name).into_owned())
            });
        let Some(name) = name else { return };
        match vfs.read(&name) {
            Ok(economy) => self.sim.scenario_economy(&economy),
            Err(why) => {
                crate::logln!("rustyzoo: warning: {name}: {why}; the economy settings are kept")
            }
        }
    }

    /// A game was opened from the menu: the menu layouts are hidden, the main panel and the map
    /// view show, the menu music starts to fade and the simulation runs from the next pass (main
    /// menu 8.1). A freeform start also updates the music once with 2000 ms, which counts as one of
    /// the updates the first fade waits and moves no later one (8.3).
    pub(super) fn begin(&mut self, start: &Start) {
        if let (Some(ui), Some(menu)) = (&mut self.ui, &mut self.menu) {
            menu.hide(ui, start.forget_last);
        }
        // The file of a run is no start the menu or a script asked for: it has no path.
        if !start.path.is_empty() {
            self.menu_events
                .push(format!("game start {} {}", start.label, start.path));
        }
        if start.forget_last {
            self.sim.restart_calendar();
        }
        if let Some(file) = &start.scenario {
            self.scenario_economy(file);
            let soundscape = Soundscape::load(self.renderer.vfs(), Some(file.as_str()));
            self.sim.set_soundscape(soundscape);
            self.marketing_set_up(file);
            // The research tree and its picks come before the fence repairs of the start (7.4).
            let rng = &mut self.sim.rng;
            if let Some(mut tree) =
                crate::research::Tree::of_scenario(self.renderer.vfs(), file, &mut || rng.rand())
            {
                if let Some(game) = &mut self.game {
                    let cat = self.renderer.catalogue();
                    let (flags, life) = tree.apply(cat, &mut game.world.research);
                    // A free program changes the animals the map placed (7.4).
                    crate::animal::lengthen(&mut game.world, &life);
                    game.build.start_research(cat, &flags);
                    // A start sets the raw expansion first, then the scenario's rules (research 3.5).
                    let value = tree.selection.unwrap_or(tree.expansion);
                    game.build.set_scenario(tree.off, Some(value));
                    game.world.units.upgrades = research::upgrades(&tree);
                    game.window.completed = Completed::replay(&tree);
                }
                self.sim.set_research(tree);
            } else if let Some(game) = &mut self.game {
                game.build.set_scenario([false; 4], Some(0));
            }
        }
        if let Some(game) = &mut self.game {
            game.money.start(start.cash, start.reset);
            if start.reset {
                crate::guest::arrive_all(&mut game.world, self.sim.calendar().date());
                let now = self.sim.calendar().elapsed_ms();
                game.world.reset_filters(now);
                for id in crate::building::reset_all(&mut game.world, now) {
                    self.sim.remove(id);
                }
                let cat = self.renderer.catalogue();
                self.sim.draw_use_all(&mut game.world, cat);
            }
            if start.forget_last {
                // A scenario or freeform map is a new game: the set-up rating check.
                let cat = self.renderer.catalogue();
                self.sim
                    .new_game(&mut game.world, cat, &mut game.money, start.reset_fences);
            }
            for (name, amount) in [("set", start.cash.set), ("add", start.cash.add)] {
                if let Some(amount) = amount {
                    self.money_events.push(format!("{name} {amount}"));
                }
            }
        }
        if let Some(file) = &start.scenario
            && let Some(scenario) = Scenario::prepare(self.renderer.vfs(), file)
        {
            self.sim.start_scenario(scenario);
        }
        if start.scenario.is_some() {
            // The triggers set the availability over the tree, the ini rewards come last (7.4).
            self.scenario_avail();
            // The start hook follows the start triggers and the research tree (cheats 6.3 point 2);
            // the ini rewards come after it.
            self.game_started();
            self.sim.add_scenario_ambients();
            self.scenario_rewards();
            self.look_up_unlocks();
        }
        let music = self.music.take();
        self.start_game(music);
        if start.freeform
            && let Some(music) = &mut self.music
        {
            music.update(2000);
        }
    }

    /// The animals of an open game are created again, so that their draws follow the new seeding
    /// as they do when the seed is known from the start.
    pub(super) fn load_units(&mut self) {
        if let Some(mut game) = self.game.take() {
            self.sim.load(&mut game.world, self.renderer.catalogue());
            self.settle_units(&mut game.world);
            self.game = Some(game);
        }
    }

    /// The tank settings, then the idle animation of the units just loaded (behaviours 5.10.1
    /// point 3: the tank check needs the settings).
    fn settle_units(&self, world: &mut World) {
        world.set_tank_config(crate::exhibit::TankConfig::load(self.renderer.vfs()));
        let data = crate::behaviour::Library {
            catalogue: self.renderer.catalogue(),
            vfs: self.renderer.vfs(),
            timings: &self.timings,
        };
        crate::unit::resume::settle(world, &data);
    }
}

/// The file `source` of the install `vfs` opened as Continue does, with the interface the
/// window builds, and saved before any step.
#[cfg(test)]
pub(crate) fn continued_save(
    vfs: &crate::vfs::Vfs,
    cat: &crate::entity::Catalogue,
    source: &[u8],
) -> Result<Vec<u8>, String> {
    let size = (800, 600);
    let (zoo, money) = Zoo::parse_money_in(source, cat).map_err(|e| e.to_string())?;
    let renderer = crate::render::MapRenderer::new(vfs, cat);
    let ini = Config::parse(vfs.ini()).unwrap_or_default();
    let mut app = App::new(
        renderer,
        zoo.clone(),
        Settings::from_config(&ini),
        Timers::from_config(&ini),
        size,
    )
    .map_err(|e| e.to_string())?;
    // The window's interface, as `load_interface` of the program builds it (none when the install has none).
    if let Ok(tables) = crate::strings::StringTables::of(vfs) {
        let mut tree =
            crate::ui::layout::Tree::load(vfs, "ui/gamescrn.lyt", installed_expansions(vfs));
        let mut fonts = crate::text::Fonts::default();
        tree.resolve(size.0 as i32, size.1 as i32, |font| {
            let (face, points) = font.map_or(("Arial", "8"), |(face, points)| {
                let string = |n: i32| u32::try_from(n).map_or("", |n| tables.string(n));
                (string(face), string(points))
            });
            fonts.get(face, points).line_height()
        });
        if tree.failure.is_none() {
            app.set_interface(Interface::new(tree, Box::new(tables)));
        }
    }
    if !app.continue_game(zoo, money, None) {
        return Err("the file did not open".to_string());
    }
    app.saved_bytes()
}
