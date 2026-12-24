//! A pinch: the map at any size between the zoom levels, the picture kept and mended for it, and
//! what a `scale` or a `pan` command does to the game.

use super::scenario_tests::play;
use super::start_tests::{click, started, with_game};
use super::*;
use crate::entity::Catalogue;
use crate::render::resample::resample;
use crate::render::tests::{
    cache_install_with, flat_map, grid_members, palette_file, patterned_frame, tile_with,
};
use crate::sprite::tests::{sized, sprite_file};
use crate::ui::layout::{DISABLED, FOCUSED, Tree};
use crate::vfs::Vfs;
use crate::zoom::Scale;

/// The window of these tests.
const SIZE: (u32, u32) = (160, 120);
/// The milliseconds between two passes: a draw timer fires at some, the rest are between two
/// draws, where a window repaints.
const TICK: u64 = 5;

struct NoTexts;

impl crate::ui::draw::Strings for NoTexts {
    fn string(&self, _: i32) -> String {
        String::new()
    }
    fn text_entry(&self, _: &[u8]) -> Vec<u8> {
        vec![]
    }
}

/// The members of an install with a patterned ground, grid lines, and a guest and a tree of 12 by
/// 20 pixels; the tree's idle animation has three frames.
fn members() -> Vec<(&'static str, Vec<u8>)> {
    let mut frame = Vec::new();
    for field in [20u16, 12, 18, 6, 0] {
        frame.extend(field.to_le_bytes());
    }
    for row in 0..20u32 {
        frame.extend([1, 0, 12]);
        frame.extend((0..12u32).map(|x| u8::from((x + row) % 3 != 0)));
    }
    let mut members = grid_members();
    members.extend([
        ("guests.cfg", b"[guests]\nman = man.ai\n".to_vec()),
        ("man.ai", b"[Animations]\nidle = idle\n".to_vec()),
        (
            "guests/man/idle/idle.ani",
            b"[animation]\ndir0 = a\ndir1 = idle\nanimation = N\n".to_vec(),
        ),
        ("a/idle/N", sprite_file(None, 1, &[sized(&frame)])),
        (
            "animals/Lion/lion.pal",
            palette_file(&[[255, 0, 255], [30, 200, 240]]),
        ),
        (
            "scenery.cfg",
            b"[objects]\nfoliage\n[foliage]\noak = oak.ai\n".to_vec(),
        ),
        (
            "oak.ai",
            b"[Animations]\nidle = objects/oak/idle/idle.ani\n".to_vec(),
        ),
        (
            "objects/oak/idle/idle.ani",
            b"[animation]\ndir0 = a\ndir1 = oak\nanimation = N\n".to_vec(),
        ),
        (
            "a/oak/N",
            sprite_file(None, 3, &[sized(&frame), sized(&frame), sized(&frame)]),
        ),
    ]);
    members
}

/// A map of 40 by 40 tiles with hills and twelve guests, seen at its middle.
fn field() -> Zoo {
    let mut zoo = tile_with(&[("guests", "man", "")]);
    (zoo.width, zoo.height, zoo.tiles) = (40, 40, flat_map(40, 40));
    for (n, tile) in zoo.tiles.iter_mut().enumerate() {
        tile.elevation = (n / 7 % 3) as i32;
    }
    let guest = zoo.entities.remove(0);
    zoo.entities = (0..12)
        .map(|n| {
            let mut one = guest.clone();
            let c = one.common.as_mut().unwrap();
            (c.x, c.y, c.id) = (64 * (17 + n % 4 * 2), 64 * (17 + n / 4 * 2), n as u32 + 1);
            one
        })
        .collect();
    zoo.id_counter = 100;
    let (px, py) = crate::render::order::project(0, 20 * 64, 20 * 64, 0);
    zoo.view.scroll = (px - SIZE.0 as i32 / 2, py - SIZE.1 as i32 / 2);
    zoo
}

/// An interface of a map view over the whole window and, hidden, a guest panel with its follow
/// button.
fn interface() -> Interface {
    let root = "[LayoutInfo]\nid=1\nx=0\ny=0\ndx=whole\ndy=whole\n\
        [a]\ntype=ZTMapView\nid=7000\ndx=whole\ndy=whole\ntransparent=0\n\
        [b]\ntype=UILayout\nlayout=ui/follow.lyt\n";
    let panel = format!(
        "[LayoutInfo]\nid={}\nlayer=1\nx=0\ny=0\ndx=8\ndy=8\nstate=1\n\
         [f]\ntype=UIButton\nid={}\ndx=8\ndy=8\ncolorasicon=1\n",
        guest::LAYOUT,
        guest::FOLLOW
    );
    let files = crate::fixtures::Install::new(
        "pinch-ui",
        &[
            ("ui/root.lyt", root.as_bytes().to_vec()),
            ("ui/follow.lyt", panel.into_bytes()),
        ],
    );
    let mut tree = Tree::load(&Vfs::open(&files.0).unwrap(), "ui/root.lyt", 0);
    assert_eq!(tree.failure, None);
    tree.resolve(SIZE.0 as i32, SIZE.1 as i32, |_| 12);
    Interface::new(tree, Box::new(NoTexts))
}

/// Runs `body` with a game on `zoo` and a second renderer of the same install.
fn with_zoo(name: &str, zoo: Zoo, shown: bool, body: impl FnOnce(&mut App, &mut MapRenderer<'_>)) {
    let install = cache_install_with(name, patterned_frame(), &members());
    let vfs = Vfs::open(&install.0).unwrap();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let mut app = App::new(
        MapRenderer::new(&vfs, &catalogue),
        zoo,
        Settings::default(),
        Timers::new(66, 16, 200),
        SIZE,
    )
    .unwrap();
    if shown {
        app.set_interface(interface());
    }
    body(&mut app, &mut MapRenderer::new(&vfs, &catalogue));
}

/// As [`with_zoo`], with a paused game on [`field`].
fn with_field(name: &str, shown: bool, body: impl FnOnce(&mut App, &mut MapRenderer<'_>)) {
    with_zoo(name, field(), shown, |app, renderer| {
        app.pass(0, &[Command::Pause]);
        body(app, renderer);
    });
}

/// What the window should show: a fresh staging of the world drawn and, under a lens, resampled.
fn fresh(app: &App, renderer: &mut MapRenderer<'_>) -> Framebuffer {
    let game = app.game.as_ref().unwrap();
    let camera = &game.camera;
    let staged = renderer
        .stage_with(&game.world.zoo, camera.rotation, false, &game.extra)
        .unwrap();
    let mut want = Framebuffer::new(SIZE.0, SIZE.1);
    if camera.lens.is_none() {
        let (x, y) = camera.scroll;
        staged.draw(&mut want, x, y, camera.zoom, game.grid);
        return want;
    }
    let [left, top, right, bottom] = camera.need();
    let mut held = Framebuffer::new((right - left) as u32, (bottom - top) as u32);
    staged.draw(&mut held, left, top, 0, game.grid);
    let (x, y) = camera.corner();
    let corner = (
        x - i64::from(left) * crate::camera::ONE,
        y - i64::from(top) * crate::camera::ONE,
    );
    let whole = (0, 0, SIZE.0 as i32, SIZE.1 as i32);
    resample(&mut want, whole, &held, corner, camera.step());
    want
}

#[derive(Clone, Copy)]
enum Edit {
    /// A tile at this elevation.
    Tile(i32, i32, i32),
    /// The unit of this id at this place.
    Unit(u32, i32, i32),
    /// The grid on or off.
    Grid,
    /// Something in the interface, if there is one.
    Interface,
}

/// What happens at one pass: the edits before it, then its commands.
struct Turn {
    edit: Option<Edit>,
    commands: Vec<Command>,
}

/// Numbers from 0 to below the one asked, the same on every run.
fn dice(mut state: u64) -> impl FnMut(u64) -> i64 {
    move |below| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        ((state >> 33) % below) as i64
    }
}

/// A hand that trembles: small pans and pinches that the next pass takes back, seldom one that
/// stays, while the interface changes and once in a while the ground.
fn trembling(turns: usize) -> Vec<Turn> {
    let mut roll = dice(5);
    let (mut scale, mut back) = (8_000, None);
    (0..turns)
        .map(|_| {
            let commands = match (back.take(), roll(3)) {
                (Some(command), _) => vec![command],
                (None, 0) => {
                    let x = roll(3) as i32 - 1;
                    back = (roll(10) > 0).then_some(Command::Pan(-x, 1));
                    vec![Command::Pan(x, -1)]
                }
                (None, 1) => {
                    let (x, y) = (roll(160) as i32, roll(120) as i32);
                    let to = scale + 40;
                    if roll(10) > 0 {
                        back = Some(Command::Scale(x, y, scale));
                    } else {
                        scale = to;
                    }
                    vec![Command::Scale(x, y, to)]
                }
                _ => vec![],
            };
            let edit = match roll(40) {
                0..3 => Some(Edit::Interface),
                3 => Some(Edit::Tile(14 + roll(12) as i32, 20, roll(4) as i32)),
                _ => None,
            };
            Turn { edit, commands }
        })
        .collect()
}

/// A long hand on the screen: pinches in small steps with drags, now and then a jump to another
/// size or level, a quarter turn or a button, while the ground and the guests change.
fn session(turns: usize) -> Vec<Turn> {
    let mut roll = dice(17);
    let mut scale = 10_000i64;
    (0..turns)
        .map(|_| {
            let mut commands = Vec::new();
            if roll(2) == 0 {
                scale = match roll(30) {
                    0 => [5_000, 10_000, 20_000][roll(3) as usize],
                    1 => 5_000 + roll(15_001),
                    _ => (scale * (950 + roll(101)) / 1_000).clamp(5_000, 20_000),
                };
                let (x, y) = (roll(160) as i32, roll(120) as i32);
                commands.push(Command::Scale(x, y, scale as u32));
            }
            if roll(3) == 0 {
                commands.push(Command::Pan(roll(41) as i32 - 20, roll(31) as i32 - 15));
            }
            match roll(150) {
                0 => commands.push(Command::Rotate(true)),
                1 => commands.push(Command::Zoom(roll(2) == 0)),
                _ => {}
            }
            let edit = match roll(40) {
                0..4 => Some(Edit::Tile(
                    14 + roll(12) as i32,
                    14 + roll(12) as i32,
                    roll(4) as i32,
                )),
                4..10 => Some(Edit::Unit(
                    1 + roll(12) as u32,
                    64 * (15 + roll(10) as i32),
                    64 * (15 + roll(10) as i32),
                )),
                10 => Some(Edit::Grid),
                _ => None,
            };
            Turn { edit, commands }
        })
        .collect()
}

/// Plays a session, as a window does or headless: a window repaints between two draws, and the
/// frame of each of its draws is checked against a fresh picture. The log of each pass and how
/// often a lens was drawn and repainted.
fn run(
    app: &mut App,
    renderer: &mut MapRenderer<'_>,
    turns: &[Turn],
    window: bool,
) -> (Vec<Vec<String>>, usize, usize) {
    let (mut lines, mut draws, mut repaints) = (Vec::new(), 0, 0);
    for (n, turn) in turns.iter().enumerate() {
        let pass = n as u64 + 1;
        if let (Some(Edit::Interface), Some(ui)) = (turn.edit, app.interface()) {
            ui.touch();
        }
        let game = app.game.as_mut().unwrap();
        match turn.edit {
            Some(Edit::Tile(x, y, elevation)) => {
                game.world.set_tile(x, y, elevation, 0, 0);
            }
            Some(Edit::Unit(id, x, y)) => {
                if let Some(at) = game.world.find(id) {
                    game.world.place_unit(at, (x, y, 0), 0);
                }
            }
            Some(Edit::Grid) => game.grid = !game.grid,
            Some(Edit::Interface) | None => {}
        }
        app.pass(pass * TICK, &turn.commands);
        lines.push(app.log_lines(pass, pass * TICK));
        let lensed = app.camera().unwrap().lens.is_some();
        if window && app.fired().draw {
            let want = fresh(app, renderer);
            assert!(
                app.frame.pixels == want.pixels,
                "pass {pass}: {:?} is not a fresh picture",
                app.camera().unwrap()
            );
            draws += usize::from(lensed);
        } else if window && app.repaint_scroll() {
            repaints += usize::from(lensed);
        }
    }
    (lines, draws, repaints)
}

#[test]
fn the_picture_under_a_lens_is_a_fresh_one_whatever_was_painted_before() {
    for (turns, shown) in [
        (session(600), true),
        (session(600), false),
        (trembling(500), true),
        (trembling(500), false),
    ] {
        let mut window = Vec::new();
        with_field("pinch-window", shown, |app, renderer| {
            let (lines, draws, repaints) = run(app, renderer, &turns, true);
            assert!(draws > 60 && repaints > 120, "{draws} and {repaints}");
            window = lines;
        });
        // The log of the window replays without its repaints with the same frames.
        with_field("pinch-headless", shown, |app, renderer| {
            let (headless, ..) = run(app, renderer, &turns, false);
            for (pass, (window, headless)) in window.iter().zip(&headless).enumerate() {
                assert_eq!(window, headless, "pass {} shown {shown}", pass + 1);
            }
        });
    }
}

#[test]
fn whether_a_draw_at_rest_paints_does_not_depend_on_what_was_drawn_between_draws() {
    // A tree that sways right of the window, where only a repaint of a pinch further out has
    // drawn.
    let mut zoo = tile_with(&[("objects", "foliage", "oak")]);
    (zoo.width, zoo.height, zoo.tiles) = (40, 40, flat_map(40, 40));
    let c = zoo.entities[0].common.as_mut().unwrap();
    (c.x, c.y) = (1368, 1368);
    zoo.view.scroll = (1200, -60);
    let play = |window: bool, back_at_the_draw: bool| {
        let (mut lines, mut frames) = (Vec::new(), Vec::new());
        with_zoo("pinch-rest", zoo.clone(), true, |app, _| {
            app.pass(0, &[]);
            // The first step has started the tree's clock: the next staging shows its frames.
            app.game.as_mut().unwrap().world.touch();
            app.pass(100, &[Command::Scale(80, 60, 12_000)]);
            for tick in 1..20 {
                let now = 100 + 200 * tick;
                // Out and back right after the first draw of the lens.
                let between = match (tick, back_at_the_draw) {
                    (1, false) => vec![(101, 8_000), (102, 12_000)],
                    (1, true) => vec![(101, 8_000)],
                    _ => vec![],
                };
                for (at, scale) in between {
                    app.pass(at, &[Command::Scale(80, 60, scale)]);
                    assert!(!app.fired().draw);
                    if window {
                        assert!(app.repaint_scroll());
                    }
                }
                app.pass(now, &[Command::Scale(80, 60, 12_000)]);
                assert!(app.fired().draw);
                let draws = app.log_lines(tick, now);
                lines.extend(draws.into_iter().filter(|l| l.contains(" draw ")));
                frames.push(app.game.as_ref().unwrap().extra.idle.0.clone());
            }
        });
        frames.dedup();
        assert!(frames.len() > 2, "the tree sways: {frames:?}");
        lines
    };
    for back_at_the_draw in [false, true] {
        let (window, replay) = (play(true, back_at_the_draw), play(false, back_at_the_draw));
        assert_eq!(window, replay, "back at the draw: {back_at_the_draw}");
    }
}

#[test]
fn a_turn_and_back_between_two_draws_leaves_nothing_of_the_old_picture_under_a_lens() {
    with_field("pinch-turn", true, |app, renderer| {
        app.pass(100, &[]);
        let game = app.game.as_mut().unwrap();
        let at = game.world.find(6).unwrap();
        game.world.place_unit(at, (64 * 22, 64 * 22, 0), 0);
        app.pass(
            101,
            &[
                Command::Rotate(true),
                Command::Rotate(false),
                Command::Scale(80, 60, 9_000),
            ],
        );
        app.pass(200, &[]);
        assert!(app.fired().draw);
        assert!(app.frame.pixels == fresh(app, renderer).pixels);
    });
}

#[test]
fn a_pinch_and_a_drag_between_two_draws_are_painted_at_once_and_a_button_is_not() {
    with_field("pinch-repaint", true, |app, _| {
        app.pass(100, &[]);
        let mut now = 100;
        // A pass before the next draw is due, and what a window then repaints.
        let mut between = |app: &mut App, command: Command| {
            now += 1;
            app.pass(now, &[command]);
            assert!(!app.fired().draw);
            app.repaint_scroll()
        };
        assert!(between(app, Command::Scale(80, 60, 12_000)), "into a lens");
        assert!(!app.repaint_scroll(), "nothing moved since");
        assert!(
            between(app, Command::Scale(80, 60, 12_100)),
            "another scale"
        );
        assert!(between(app, Command::Pan(3, 0)), "a drag");
        assert!(between(app, Command::Scale(80, 60, 20_000)), "onto a level");
        assert!(!between(app, Command::Zoom(false)), "the button waits");
    });
}

#[test]
fn only_a_draw_under_a_lens_says_its_scale() {
    with_field("pinch-log", false, |app, _| {
        let mut now = 0;
        let mut draw = |app: &mut App, commands: &[Command]| {
            now += 100;
            app.pass(now, commands);
            let lines = app.log_lines(now / 100, now);
            lines.into_iter().find(|l| l.contains(" draw ")).unwrap()
        };
        for command in [
            Command::Zoom(true),
            Command::Zoom(false),
            Command::Zoom(false),
        ] {
            let line = draw(app, &[command]);
            assert!(!line.contains("scale="), "{line}");
        }
        let line = draw(app, &[Command::Scale(80, 60, 7_300)]);
        assert!(line.ends_with(" zoom=0 scale=7300"), "{line}");
        let line = draw(app, &[Command::Scale(80, 60, 25_000)]);
        assert!(line.ends_with(" zoom=2"), "{line}");
        assert_eq!(app.scale(), Some(2.0));
    });
}

/// The next pass of a game started from the menu.
fn next(app: &mut App, now: &mut u64, commands: &[Command]) {
    *now += 66;
    app.pass(*now, commands);
}

/// The camera's scroll and scale.
fn view(app: &App) -> ((i32, i32), u32) {
    let camera = app.camera().unwrap();
    (camera.scroll, camera.scale().get())
}

/// Whether a finger drag and a pinch both move the view.
fn fingers_act(app: &mut App, now: &mut u64) -> bool {
    let before = view(app);
    next(app, now, &[Command::Pan(6, 4)]);
    let dragged = view(app);
    let to = if dragged.1 == 8_000 { 9_000 } else { 8_000 };
    next(app, now, &[Command::Scale(32, 24, to)]);
    let pinched = view(app);
    assert_eq!(
        dragged.0 != before.0,
        pinched.1 == to,
        "one without the other"
    );
    pinched.1 == to
}

#[test]
fn fingers_on_the_map_act_while_a_list_or_a_field_has_the_focus_but_not_under_a_question() {
    let ini = "[user]\nlastfile=saved.zoo\n";
    with_game("pinch-focus", ini, &[], None, |app, files| {
        let mut now = started(app);
        app.open_game(field(), Money::default()).unwrap();
        assert!(fingers_act(app, &mut now), "with nothing in the way");
        // A tap on a list box gives it the keyboard.
        app.interface().unwrap().show(39);
        next(app, &mut now, &click(5, 30));
        assert!(!app.interface().unwrap().map_view_has_the_keys());
        let keys = view(app);
        next(app, &mut now, &[Command::Zoom(true), Command::Scroll(1, 0)]);
        assert_eq!(view(app), keys, "the keys wait");
        assert!(fingers_act(app, &mut now), "a list has the focus");
        app.interface().unwrap().set_hidden(39, true);
        // A tap on the map gives the keys back to it.
        next(app, &mut now, &click(60, 5));
        assert!(app.interface().unwrap().map_view_has_the_keys());
        // A text field has it.
        app.interface().unwrap().show(45300);
        let ui = app.interface().unwrap();
        let field = ui.tree.find(45308).unwrap();
        ui.tree.elements[field].state |= FOCUSED;
        assert!(fingers_act(app, &mut now), "a field has the focus");
        let ui = app.interface().unwrap();
        ui.tree.elements[field].state &= !FOCUSED;
        ui.set_hidden(45300, true);
        // A question is open.
        next(app, &mut now, &[Command::Key(Key::Escape, false, false)]);
        assert!(app.interface().unwrap().modal_open());
        assert!(!fingers_act(app, &mut now), "a question is open");
        next(app, &mut now, &[Command::Key(Key::Escape, false, false)]);
        assert!(!app.interface().unwrap().modal_open());
        // The list of saved games is shown.
        std::fs::write(files.0.join("A.ZOO"), super::start_tests::map()).unwrap();
        next(app, &mut now, &[Command::Key(Key::L, true, false)]);
        next(app, &mut now, &[Command::Key(Key::N, false, false)]);
        assert!(app.listing_open() && !app.question_open());
        assert!(!fingers_act(app, &mut now), "the saved games are listed");
    });
}

fn disabled(app: &mut App, id: i32) -> bool {
    let ui = app.interface().unwrap();
    ui.tree.elements[ui.tree.find(id).unwrap()].state & DISABLED != 0
}

#[test]
fn the_zoom_buttons_are_as_the_scale_of_a_pinch_leaves_them() {
    let ini = "[user]\nlastfile=saved.zoo\n";
    with_game("pinch-buttons", ini, &[], None, |app, _| {
        let mut now = started(app);
        for (scale, no_in, no_out) in [
            (8_000, false, false),
            (20_000, true, false),
            (19_999, false, false),
            (5_000, false, true),
            (5_001, false, false),
        ] {
            next(app, &mut now, &[Command::Scale(32, 24, scale)]);
            let is = (disabled(app, 1007), disabled(app, 1023));
            assert_eq!(is, (no_in, no_out), "{scale}");
        }
        // A button from between the levels goes to the next one that way.
        next(app, &mut now, &[Command::Scale(32, 24, 15_000)]);
        next(app, &mut now, &[Command::Press(1023)]);
        assert_eq!(app.camera().unwrap().scale(), Scale::NORMAL);
    });
}

/// An interface for a window of 800 by 600 pixels: the map view and, in the layout 2, the two
/// zoom buttons.
fn zoom_buttons_interface() -> Interface {
    let root = "[LayoutInfo]\nid=1\nx=0\ny=0\ndx=whole\ndy=whole\n\
        [a]\ntype=ZTMapView\nid=7000\ndx=whole\ndy=whole\ntransparent=0\n\
        [b]\ntype=UILayout\nlayout=ui/zoom.lyt\n";
    let buttons = "[LayoutInfo]\nid=2\nlayer=1\nx=0\ny=0\ndx=20\ndy=8\nstate=1\n\
        [i]\ntype=UIButton\nid=1007\nx=0\ny=0\ndx=8\ndy=8\ncolorasicon=1\n\
        [o]\ntype=UIButton\nid=1023\nx=10\ny=0\ndx=8\ndy=8\ncolorasicon=1\n";
    let files = crate::fixtures::Install::new(
        "pinch-zoom-ui",
        &[
            ("ui/root.lyt", root.as_bytes().to_vec()),
            ("ui/zoom.lyt", buttons.as_bytes().to_vec()),
        ],
    );
    let mut tree = Tree::load(&Vfs::open(&files.0).unwrap(), "ui/root.lyt", 0);
    assert_eq!(tree.failure, None);
    tree.resolve(800, 600, |_| 12);
    Interface::new(tree, Box::new(NoTexts))
}

#[test]
fn a_pinch_in_full_screen_at_800_wide_passes_normal_size_and_stays_there() {
    let install = cache_install_with("pinch-narrow", patterned_frame(), &members());
    let vfs = Vfs::open(&install.0).unwrap();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let mut app = App::new(
        MapRenderer::new(&vfs, &catalogue),
        field(),
        Settings::default(),
        Timers::new(66, 16, 200),
        (800, 600),
    )
    .unwrap();
    app.set_interface(zoom_buttons_interface());
    app.interface().unwrap().show(2);
    let greyed = |app: &mut App| (disabled(app, 1007), disabled(app, 1023));
    let mut now = 0;
    let mut pass = |app: &mut App, command: Option<Command>| {
        now += 100;
        app.pass(now, command.as_slice());
        app.camera().unwrap().scale().get()
    };
    pass(&mut app, Some(Command::Fullscreen(true)));
    assert_eq!(greyed(&mut app), (true, false), "at normal size");
    assert_eq!(
        pass(&mut app, Some(Command::Scale(400, 300, 15_000))),
        15_000
    );
    assert_eq!(
        pass(&mut app, Some(Command::Scale(400, 300, 20_000))),
        20_000
    );
    for _ in 0..10 {
        assert_eq!(pass(&mut app, None), 20_000);
    }
    assert_eq!(app.camera().unwrap().zoom, 2);
    assert_eq!(greyed(&mut app), (true, false), "zoomed in by a pinch");
    assert_eq!(pass(&mut app, Some(Command::Zoom(true))), 20_000);
    assert_eq!(pass(&mut app, Some(Command::Press(1023))), 10_000);
    assert_eq!(greyed(&mut app), (true, false), "out from there");
    assert_eq!(pass(&mut app, Some(Command::Zoom(true))), 10_000);
    // A switch to full screen and a change of size take it back to normal size, as ever.
    pass(&mut app, Some(Command::Scale(400, 300, 15_000)));
    assert_eq!(pass(&mut app, Some(Command::Fullscreen(true))), 10_000);
    app.resized((1024, 768), true);
    assert_eq!(
        pass(&mut app, Some(Command::Scale(400, 300, 20_000))),
        20_000
    );
    app.resized((800, 600), true);
    assert_eq!(app.camera().unwrap().scale().get(), 10_000);
    assert_eq!(greyed(&mut app), (true, false), "after the size");
}

#[test]
fn a_view_that_follows_a_unit_scales_about_its_middle() {
    with_field("pinch-follow", true, |app, _| {
        // Selected, the unit gets its panel; the panel's follow button goes down.
        app.game.as_mut().unwrap().selected = Some(6);
        app.pass(500, &[]);
        app.interface().unwrap().set_down(guest::FOLLOW, true);
        app.pass(1_000, &[]);
        assert!(app.following());
        let at = |app: &App| {
            let game = app.game.as_ref().unwrap();
            let c = game.world.zoo.entities[game.world.find(6).unwrap()]
                .common
                .as_ref()
                .unwrap();
            let (at, middle) = (game.camera.placed((c.x, c.y, c.z)), game.camera.centre());
            (at.0 - middle.0, at.1 - middle.1)
        };
        for (n, scale) in [6_000, 13_000, 20_000].into_iter().enumerate() {
            // The corner of the window: without the follow the unit would be far from the middle.
            app.pass(
                1_001 + n as u64,
                &[Command::Scale(0, 0, scale), Command::Pan(9, 9)],
            );
            let off = at(app);
            assert!(off.0.abs() <= 2 && off.1.abs() <= 2, "{scale}: {off:?}");
        }
    });
}

#[test]
fn a_pinch_reaches_the_goal_that_asks_for_a_press_of_a_zoom_button() {
    // A goal on the zoom-in button, asked about for a pass before the pinch (8.2): the pinch
    // past the middle between two levels is seen at the next scenario pass as a press.
    let scn = b"[start]\ntriggers=t\n[t]\ntrulea=2\n[goals]\ngoal=z\n\
        [z]\nrulea=10\nruleb=1\narga=1007\nvalue=1\ntrulea=2\ntruleb=0\ntarga=8\n\
        [8]\nlayout=45000\nshortText1=151\nmodal=1\n";
    let files = [("s/zoom.scn", scn.to_vec())];
    with_game("pinch-goal", "", &files, None, |app, _| {
        let mut now = play(app, "s/zoom.scn");
        for _ in 0..30 {
            next(app, &mut now, &[]);
        }
        // The map is stored zoomed out: 6000 is still nearest to that level.
        next(app, &mut now, &[Command::Scale(32, 24, 6_000)]);
        for _ in 0..30 {
            next(app, &mut now, &[]);
        }
        assert!(!app.interface().unwrap().modal_open(), "no press yet");
        next(app, &mut now, &[Command::Scale(32, 24, 8_000)]);
        for _ in 0..60 {
            next(app, &mut now, &[]);
        }
        assert!(app.interface().unwrap().modal_open(), "the goal is met");
    });
}

#[test]
fn a_pinch_does_not_end_the_lesson_of_a_zoom_button_that_the_tutorial_still_locks() {
    // The goal of the test above, with the button locked from the start (trigger 12).
    let scn = b"[start]\ntriggers=t\ntriggers=lock\n[t]\ntrulea=2\n\
        [lock]\ntrulea=2\ntruleb=12\ntarga=9\n[9]\nid=1007\n[goals]\ngoal=z\n\
        [z]\nrulea=10\nruleb=1\narga=1007\nvalue=1\ntrulea=2\ntruleb=0\ntarga=8\n\
        [8]\nlayout=45000\nshortText1=151\nmodal=1\n";
    let files = [("s/lock.scn", scn.to_vec())];
    with_game("pinch-lock", "", &files, None, |app, _| {
        let mut now = play(app, "s/lock.scn");
        // The goal asks about the button before the first pinch.
        for _ in 0..30 {
            next(app, &mut now, &[]);
        }
        let mut pinch = |app: &mut App, to| {
            next(app, &mut now, &[Command::Scale(32, 24, to)]);
            for _ in 0..60 {
                next(app, &mut now, &[]);
            }
            assert_eq!(view(app).1, to, "the map follows the fingers all the same");
        };
        pinch(app, 8_000);
        assert!(disabled(app, 1007), "still locked");
        assert!(!app.interface().unwrap().modal_open(), "no press of it");
        // The lesson begins: the tutorial gives the button.
        app.interface().unwrap().unlock(1007, false);
        pinch(app, 5_000);
        assert!(!app.interface().unwrap().modal_open(), "out is not in");
        pinch(app, 9_000);
        assert!(app.interface().unwrap().modal_open(), "the goal is met");
    });
}

#[test]
fn a_snapshot_of_the_map_under_a_lens_is_the_view_as_it_is_seen() {
    with_field("pinch-snapshot", true, |app, renderer| {
        app.pass(100, &[Command::Scale(20, 30, 6_400)]);
        app.draw_map_alone();
        assert_eq!((app.map.width, app.map.height), SIZE);
        assert!(app.map.pixels == fresh(app, renderer).pixels);
        // The next paint draws the map anew for the lens.
        app.interface().unwrap().touch();
        app.pass(200, &[]);
        assert!(app.frame.pixels == fresh(app, renderer).pixels);
    });
}
