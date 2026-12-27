//! The "RustyZoo settings" entry of the main menu and of the options window, on the made-up
//! interface of the start tests.

use super::start_tests::{key, started, with_menu};
use super::*;

/// The words of the entry in the interface, in the game's language.
fn label(app: &mut App, id: i32) -> Option<String> {
    let text = app.interface().unwrap().text(id)?;
    String::from_utf8(text).ok()
}

fn words(label: &str) -> bool {
    use super::settings_entry::{GAME_TEXT, TEXT};
    [TEXT.0, TEXT.1, GAME_TEXT.0, GAME_TEXT.1].contains(&label)
}

#[test]
fn the_main_menu_has_an_entry_that_asks_for_the_settings() {
    with_menu("settings-menu", "", |app, _| {
        app.pass(0, &[]);
        assert!(!app.game_options_visible());
        let text = label(app, SETTINGS_MENU_BUTTON).expect("the entry is there");
        assert!(words(&text), "{text}");
        let ui = app.interface().unwrap();
        let key = ui.tree.elements[ui.tree.find(SETTINGS_MENU_BUTTON).unwrap()].help_id[0];
        assert!(ui.string(key).contains("Game folder") || ui.string(key).contains("Dossier"));
        // Only one, whatever the passes.
        app.pass(66, &[]);
        assert!(!app.take_settings_request());
        app.pass(132, &[Command::Press(SETTINGS_MENU_BUTTON)]);
        assert!(app.quit(), "the menu has no game to save: it ends at once");
        assert!(app.take_settings_request());
        assert!(!app.take_settings_request(), "once");
    });
}

#[test]
fn the_options_window_entry_asks_first_whether_to_save() {
    with_menu("settings-game", "[user]\nlastfile=saved.zoo\n", |app, _| {
        let mut now = started(app);
        app.interface().unwrap().show(5);
        now += 66;
        app.pass(now, &[]);
        assert!(app.game_options_visible());
        assert!(words(
            &label(app, SETTINGS_GAME_BUTTON).expect("in the options window")
        ));
        // The menu's entry is not pressed in a game.
        now += 66;
        app.pass(now, &[Command::Press(SETTINGS_MENU_BUTTON)]);
        assert!(!app.quit() && !app.take_settings_request());
        // Cancel stays in the game.
        now += 66;
        app.pass(now, &[Command::Press(SETTINGS_GAME_BUTTON)]);
        assert!(app.interface().unwrap().modal_open() && !app.quit());
        assert!(!app.game_options_visible());
        now += 66;
        app.pass(now, &key(Key::Escape));
        assert!(app.game_options_visible());
        assert!(!app.quit() && !app.take_settings_request());
        // No leaves without saving: the game ends and the launcher is asked for.
        now += 66;
        app.pass(now, &[Command::Press(SETTINGS_GAME_BUTTON)]);
        now += 66;
        app.pass(now, &key(Key::N));
        assert!(app.quit() && app.take_settings_request());
    });
}

/// The main menu of an 800 x 600 window with Exit where the original has it (282, 525, 236 x 23).
fn with_full_menu(name: &str, exit_width: i32, body: impl FnOnce(&mut App, &std::path::Path)) {
    use crate::fixtures::Install;
    use crate::ui::interface::Interface;
    let root = "[LayoutInfo]\nid=1\nx=0\ny=0\ndx=whole\ndy=whole\n\
        [a]\ntype=ZTMapView\nid=7000\ndx=whole\ndy=whole\n\
        [b]\ntype=UILayout\nlayout=ui/startup.lyt\n";
    let menu = &format!(
        "[LayoutInfo]\nid=26\nlayer=1\nx=0\ny=0\ndx=whole\ndy=whole\nstate=1\n\
        [y]\ntype=UIButton\nid=7116\nx=282\ny=525\ndx={exit_width}\ndy=23\ncolorasicon=1\n"
    );
    let files = Install::new(
        &format!("app-settings-{name}"),
        &[
            ("ui/root.lyt", root.as_bytes().to_vec()),
            ("ui/startup.lyt", menu.as_bytes().to_vec()),
        ],
    );
    let mut tree =
        crate::ui::layout::Tree::load(&crate::vfs::Vfs::open(&files.0).unwrap(), "ui/root.lyt", 0);
    tree.resolve(800, 600, |_| 12);
    let ui = Interface::new(tree, Box::new(super::tests::NoTexts));
    let menu = crate::menu::Menu::new(Default::default(), &files.0, None, None, 0);
    let install = crate::render::tests::cache_install(
        &format!("app-settings-game-{name}"),
        crate::render::tests::frame_file(),
    );
    let vfs = crate::vfs::Vfs::open(&install.0).unwrap();
    let catalogue = crate::entity::Catalogue::load(&vfs).unwrap();
    let mut app = App::menu(
        crate::render::MapRenderer::new(&vfs, &catalogue),
        crate::camera::Settings::default(),
        crate::timing::Timers::new(66, 16, 200),
        (800, 600),
        ui,
        menu,
        None,
    )
    .unwrap();
    body(&mut app, &files.0);
}

/// The entry and the recovery button of the enhanced profile both fit in an 800 x 600 menu, under
/// Exit and without overlapping it or each other.
#[test]
fn the_entry_and_the_recovery_button_both_fit_the_bottom_of_the_menu() {
    with_full_menu("fit", 236, |app, dir| {
        let rect = |app: &mut App, id| {
            let ui = app.interface().unwrap();
            ui.tree.rect(ui.tree.find(id).unwrap())
        };
        let exit = rect(app, menu::EXIT);
        let alone = rect(app, SETTINGS_MENU_BUTTON);
        assert!(
            alone.1 >= exit.1 + exit.3 && alone.1 + alone.3 <= 600,
            "{alone:?}"
        );
        // A run that ended badly left a marker and an autosave.
        let (user, saved) = (dir.join("user"), dir.join("saved"));
        std::fs::create_dir_all(saved.join("Autosave")).unwrap();
        std::fs::write(saved.join("Autosave/Zoo 2026-01-01 00.00.zoo"), b"x").unwrap();
        std::fs::create_dir_all(&user).unwrap();
        std::fs::write(user.join("playing"), b"").unwrap();
        let clock = || Some("2026-01-01 00.00".to_string());
        app.enable_autosave(
            crate::profile::Profile::Enhanced,
            (Some(user), Some(saved)),
            clock,
        );
        app.pass(0, &[]);
        let entry = rect(app, SETTINGS_MENU_BUTTON);
        let resume = rect(app, RESUME_BUTTON);
        assert!(resume.3 > 0, "the recovery button is there");
        for r in [entry, resume] {
            assert!(r.1 >= exit.1 + exit.3 && r.1 + r.3 <= 600, "{r:?} {exit:?}");
        }
        assert!(entry.1 + entry.3 <= resume.1, "{entry:?} {resume:?}");
    });
}

/// A button too narrow for the label is widened to hold it, about its middle; the original button
/// stays as it is.
#[test]
fn the_entry_is_as_wide_as_its_label() {
    for exit_width in [40, 119, 236] {
        with_full_menu(&format!("wide{exit_width}"), exit_width, |app, _| {
            let ui = app.interface().unwrap();
            let rect = |ui: &mut Interface, id| ui.tree.rect(ui.tree.find(id).unwrap());
            let exit = rect(ui, menu::EXIT);
            let entry = rect(ui, SETTINGS_MENU_BUTTON);
            assert_eq!(exit, (282, 525, exit_width, 23));
            let text = ui.text(SETTINGS_MENU_BUTTON).unwrap();
            let i = ui.tree.find(SETTINGS_MENU_BUTTON).unwrap();
            let e = ui.tree.elements[i].clone();
            let need = ui.text_width(&e, &text) + 2 * e.x_border;
            assert!(need > 0 && entry.2 >= need, "{entry:?} needs {need}");
            // Centred on Exit, at most a pixel off.
            let (a, b) = (exit.0 + exit.2 / 2, entry.0 + entry.2 / 2);
            assert!((a - b).abs() <= 1, "{exit:?} {entry:?}");
        });
    }
}
