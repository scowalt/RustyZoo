use super::*;
use crate::app::ids::*;

fn tap(t: &mut T, x: i32, y: i32) {
    t.pass(&[
        Command::Mouse(Mouse::Move(x, y)),
        Command::Mouse(Mouse::Down),
        Command::Mouse(Mouse::Up),
    ]);
}

fn rect(t: &mut T, id: i32) -> (i32, i32, i32, i32) {
    let ui = t.ui();
    ui.tree.rect(ui.tree.find(id).unwrap())
}

#[test]
fn the_menu_needs_a_device_preference_not_a_touch_pointer() {
    with_options("experiments-device", "", |t, _| {
        t.pass(&[Command::TouchFences(true)]);
        t.open(1506);
        assert!(t.ui().text(EXPERIMENTS_BUTTON).is_none());
        let load = rect(t, LOAD_BUTTON);
        t.pass(&[Command::Experiments(false)]);
        assert!(t.ui().shown(EXPERIMENTS_BUTTON));
        assert_eq!(rect(t, LOAD_BUTTON), load);
        let step = rect(t, SAVE_BUTTON).1 - load.1;
        assert_eq!(
            rect(t, EXPERIMENTS_BUTTON),
            (load.0, load.1 - step, load.2, load.3)
        );
        assert!(!t.ui().shown(TAP_TO_BUILD));
        tap(t, 90, 235);
        assert_eq!(t.ui().text(EXPERIMENTS_TITLE).unwrap(), b"Experiments");
        assert_eq!(
            t.ui().text(TAP_TO_BUILD_LABEL).unwrap(),
            b"Tap to Build Exhibit Fences"
        );
        assert!(!t.down(TAP_TO_BUILD));
        assert_eq!(t.app.take_tap_to_build_request(), None);
        tap(t, 110, 150);
        assert!(t.down(TAP_TO_BUILD));
        assert_eq!(t.app.take_tap_to_build_request(), Some(true));
        assert_eq!(t.app.take_tap_to_build_request(), None);
        t.pass(&[Command::TouchFences(false), Command::Size(1280, 720)]);
        t.resize(1280, 720);
        assert!(t.down(TAP_TO_BUILD) && t.ui().shown(TAP_TO_BUILD));
        tap(t, 45, 150);
        assert!(!t.down(TAP_TO_BUILD));
        assert_eq!(t.app.take_tap_to_build_request(), Some(false));
        t.pass(&[Command::Experiments(true)]);
        assert!(t.down(TAP_TO_BUILD));
        assert_eq!(t.app.take_tap_to_build_request(), None);
    });
}

#[test]
fn accessible_controls_follow_the_page_and_press_the_recorded_buttons() {
    with_options("experiments-access", "", |t, _| {
        t.open(1506);
        assert_eq!(t.app.experiment_controls().count(), 0);
        t.pass(&[Command::Experiments(false)]);
        let controls: Vec<_> = t.app.experiment_controls().collect();
        assert_eq!(controls.len(), 1);
        let entry = &controls[0];
        assert_eq!(
            (entry.identifier, entry.label),
            ("rz.experiments.open", "Experiments")
        );
        t.pass(&[t.app.experiment_press(entry.id).unwrap()]);
        assert_eq!(t.app.experiment_press(EXPERIMENTS_BUTTON), None);
        let controls: Vec<_> = t.app.experiment_controls().collect();
        assert_eq!(controls.len(), 2);
        let (fences, back) = (&controls[0], &controls[1]);
        assert_eq!(fences.identifier, "rz.experiments.fences");
        assert_eq!(fences.label, "Tap to Build Exhibit Fences");
        assert_eq!(fences.area, (32, 128, 119, 48));
        assert_eq!(
            fences.toggle,
            Some((false, "Tap each corner. Check the price before you build."))
        );
        assert_eq!(
            (back.identifier, back.label),
            ("rz.experiments.back", "Back")
        );
        let (toggle, back) = (fences.id, back.id);
        t.pass(&[t.app.experiment_press(toggle).unwrap()]);
        assert_eq!(t.app.take_tap_to_build_request(), Some(true));
        let fences = t.app.experiment_controls().next().unwrap();
        assert!(matches!(fences.toggle, Some((true, _))));
        let press = format!("pass {} t={} press {toggle}", t.now / 20, t.now);
        assert!(t.lines.contains(&press));
        t.ui()
            .ask(QUESTION, b"sure?", crate::ui::interface::Buttons::OK);
        assert_eq!(t.app.experiment_controls().count(), 0);
        assert_eq!(t.app.experiment_press(toggle), None);
        t.pass(&[Command::Key(Key::Enter, false, false)]);
        t.ui().lock(TAP_TO_BUILD);
        assert_eq!(t.app.experiment_press(toggle), None);
        t.pass(&[t.app.experiment_press(back).unwrap()]);
        assert_eq!(t.app.experiment_press(back), None);
        assert!(t.ui().shown(LOAD_BUTTON));
        t.press(1507);
        assert_eq!(t.app.experiment_controls().count(), 0);
    });
}

#[test]
fn back_tabs_and_reopening_return_to_the_original_file_controls() {
    with_options("experiments-back", "", |t, _| {
        t.app.follow_window("auto");
        t.pass(&[Command::Experiments(true), Command::Pause]);
        t.open(1506);
        t.ui().lock(EXIT_BUTTON);
        let files = [
            LOAD_BUTTON,
            SAVE_BUTTON,
            MAIN_MENU_BUTTON,
            EXIT_BUTTON,
            REPORT_BUTTON,
            SETTINGS_GAME_BUTTON,
            EXPERIMENTS_BUTTON,
        ];
        let positions = files.map(|id| rect(t, id));
        for leave in [EXPERIMENTS_BACK, 1506, 1507, 1004] {
            t.press(EXPERIMENTS_BUTTON);
            assert!(t.ui().shown(EXPERIMENTS_BACK) && t.down(TAP_TO_BUILD));
            assert!(files.iter().all(|&id| !t.ui().shown(id)));
            tap(t, 85, 265);
            assert!(!t.ui().modal_open());
            match leave {
                EXPERIMENTS_BACK => tap(t, 90, 390),
                1507 => {
                    t.press(1507);
                    assert!(t.ui().shown(901) && !t.ui().shown(TAP_TO_BUILD));
                    t.press(1506);
                }
                1004 => {
                    t.press(1004);
                    assert!(!t.app.game_options_visible());
                    t.press(1004);
                }
                _ => t.press(leave),
            }
            assert!(t.down(1506) && !t.ui().shown(EXPERIMENTS_BACK));
            assert!(files.iter().all(|&id| t.ui().shown(id)));
            assert_eq!(files.map(|id| rect(t, id)), positions);
            assert!(t.ui().locked(EXIT_BUTTON));
            assert!(t.app.paused());
        }
        assert_eq!(t.app.take_tap_to_build_request(), None);
        tap(t, 85, 265);
        assert!(t.ui().modal_open());
    });
}

#[test]
fn a_question_or_help_takes_priority_over_the_checkbox() {
    with_options("experiments-modal", "", |t, _| {
        t.pass(&[Command::Experiments(true)]);
        t.open(1506);
        t.press(EXPERIMENTS_BUTTON);
        assert!(!t.app.paused());
        t.ui()
            .ask(QUESTION, b"sure?", crate::ui::interface::Buttons::OK);
        tap(t, 45, 150);
        assert!(t.ui().modal_open() && t.down(TAP_TO_BUILD));
        t.pass(&[Command::Key(Key::Enter, false, false)]);
        t.press(1509);
        assert!(t.app.paused());
        tap(t, 110, 150);
        assert_eq!(t.app.take_tap_to_build_request(), None);
        t.press(28007);
        assert!(!t.app.paused() && t.down(TAP_TO_BUILD));
        t.pass(&[
            Command::Mouse(Mouse::Move(110, 150)),
            Command::Mouse(Mouse::Down),
        ]);
        t.pass(&[
            Command::Mouse(Mouse::Move(90, 225)),
            Command::Mouse(Mouse::Up),
        ]);
        assert_eq!(t.app.take_tap_to_build_request(), None);
    });
}
