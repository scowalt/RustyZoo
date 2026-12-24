use std::time::Duration;

use sdl3::sys::system::{
    SDL_OnApplicationDidEnterForeground, SDL_OnApplicationWillEnterBackground,
};

use super::super::screen::tests::dummy;
use super::*;

/// The colour in the middle of the window, as the renderer has it.
fn middle(screen: &Screen) -> Vec<u8> {
    let (w, h) = screen.canvas.output_size().unwrap();
    let at = sdl3::rect::Rect::new(w as i32 / 2, h as i32 / 2, 1, 1);
    let pixel = screen.canvas.read_pixels(at).unwrap();
    let pixel = pixel.convert_format(PixelFormat::RGBA32).unwrap();
    pixel.with_lock(|bytes| bytes[..4].to_vec())
}

/// The system makes the app active, from its own thread, in 100 ms.
fn activate_soon() -> std::thread::JoinHandle<()> {
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_millis(100));
        // SAFETY: the call takes nothing, and may come from any thread.
        unsafe { SDL_OnApplicationDidEnterForeground() }
    })
}

const BLACK: [u8; 4] = [0, 0, 0, 255];
const RED: [u8; 4] = [255, 0, 0, 255];

#[test]
fn a_static_screen_is_drawn_again_once_when_the_app_becomes_active_and_never_else() {
    let (_guard, sdl, video) = dummy();
    let size = (64, 48);
    let mut screen = screen::open(&video, &Config::default(), Some(size), None)
        .ok()
        .unwrap();
    let mut pump = sdl.event_pump().unwrap();
    let textures = screen.canvas.texture_creator();
    let mut texture = textures
        .create_texture_streaming(PixelFormat::RGBA32, size.0, size.1)
        .unwrap();
    let (mut lost, mut frame) = (Framebuffer::new(64, 48), Framebuffer::new(64, 48));
    lost.fill(BLACK);
    frame.fill(RED);
    let mut state = State::default();
    // What opening the window queued is over.
    while pump.poll_event().is_some() {}
    // A turn of the loop whose pass paints nothing.
    let turn = |pump: &mut EventPump, state: &mut State, screen: &mut Screen, texture: &mut _| {
        while let Some(event) = pump.poll_event() {
            state.note(event, &mut Vec::new());
        }
        show_pass(
            (&mut *screen, texture),
            &frame,
            (false, take(&mut state.exposed)),
        )
        .ok()
        .unwrap();
        middle(screen)
    };
    // The picture and its texture are lost, and nothing tells.
    intro::show(&mut screen, &mut texture, &lost).ok().unwrap();
    for _ in 0..3 {
        assert_eq!(
            turn(&mut pump, &mut state, &mut screen, &mut texture),
            BLACK
        );
    }
    // Active while the loop waits for its next timer: the wait ends at once.
    let from = Instant::now();
    let system = activate_soon();
    let event = pump.wait_event_timeout_ms(20_000).expect("the loop wakes");
    assert!(from.elapsed() < Duration::from_secs(10));
    state.note(event, &mut Vec::new());
    system.join().unwrap();
    assert_eq!(turn(&mut pump, &mut state, &mut screen, &mut texture), RED);
    // Once: a picture lost later stays so.
    intro::show(&mut screen, &mut texture, &lost).ok().unwrap();
    for _ in 0..3 {
        assert_eq!(
            turn(&mut pump, &mut state, &mut screen, &mut texture),
            BLACK
        );
    }
    // Inactive, the loop sleeps without a limit; active, it wakes and draws.
    // SAFETY: the call takes nothing.
    unsafe { SDL_OnApplicationWillEnterBackground() }
    let flags = |screen: &Screen| screen.canvas.window().window_flags().into();
    assert_eq!(
        turn(&mut pump, &mut state, &mut screen, &mut texture),
        BLACK
    );
    assert!(asleep(flags(&screen)));
    let system = activate_soon();
    state.note(pump.wait_event(), &mut Vec::new());
    system.join().unwrap();
    assert!(!asleep(flags(&screen)));
    assert_eq!(turn(&mut pump, &mut state, &mut screen, &mut texture), RED);
}

#[test]
fn fingers_leave_the_pointer_in_the_middle_of_the_active_window_told_once() {
    let (_guard, sdl, video) = dummy();
    let screen = screen::open(&video, &Config::default(), Some((64, 48)), None)
        .ok()
        .unwrap();
    let pump = sdl.event_pump().unwrap();
    assert!(screen.canvas.window().has_input_focus());
    // From the corner the mouse left it in, and from none, as after a time without the focus.
    for before in [Some((0, 0)), None] {
        let (mut pointer, mut commands) = (before, Vec::new());
        for _ in 0..2 {
            follow_pointer(&screen, &pump, (&mut pointer, false), &mut commands)
                .ok()
                .unwrap();
        }
        let (w, h) = screen.size;
        let middle = (w as i32 / 2, h as i32 / 2);
        assert_eq!(commands, [Command::Pointer(Some(middle))], "{before:?}");
    }
}

/// The loop of a real, paused game: its picture comes back when the app becomes active.
#[test]
#[ignore = "needs the game data: set ZT_DATA_DIR"]
fn a_paused_game_comes_back_when_the_app_becomes_active() {
    let vfs = Vfs::open(std::env::var_os("ZT_DATA_DIR").unwrap().as_ref()).unwrap();
    let maps = vfs.list(Some("maps/*.zoo"));
    let catalogue = Catalogue::load(&vfs).unwrap();
    let map = vfs.read(maps.first().expect("a map")).unwrap();
    let (zoo, money) = Zoo::parse_money_in(&map, &catalogue).unwrap();
    let (_guard, _sdl, _video) = dummy();
    let driver =
        sdl3::hint::set_with_priority("SDL_AUDIO_DRIVER", "dummy", &sdl3::hint::Hint::Override);
    assert!(driver);
    let flags = Flags {
        open: None,
        size: Some((800, 600)),
        log: None,
        passes: None,
        script: vec![(0, Command::Pause)],
        shot: None,
        show: Vec::new(),
        fill: Default::default(),
        bare: true,
        map: true,
        seed: Some(1),
        profile: rustyzoo::profile::Profile::default(),
        ui_scale: UiScale::Auto,
        stats: false,
    };
    let loaded = Some((catalogue, zoo, money));
    let mut game = Game::new(&vfs, loaded, &Config::default(), flags)
        .ok()
        .unwrap();
    let turns = |game: &mut Game, ms: u64| {
        let from = Instant::now();
        while from.elapsed() < Duration::from_millis(ms) {
            assert!(game.frame().ok().unwrap());
        }
    };
    let shown = |game: &Game| {
        let pixels = game.shell.screen.canvas.read_pixels(None).unwrap();
        pixels.with_lock(|bytes| bytes.to_vec())
    };
    let lose = |game: &mut Game| {
        game.shell
            .screen
            .canvas
            .set_draw_color(sdl3::pixels::Color::RGB(9, 9, 9));
        game.shell.screen.canvas.clear();
        game.shell.screen.canvas.present();
    };
    lose(&mut game);
    let lost = shown(&game);
    // The first turns of a map still paint: the picture is the one before a stretch without any.
    let mut before = lost.clone();
    let still = (0..20).any(|_| {
        turns(&mut game, 500);
        before = shown(&game);
        lose(&mut game);
        turns(&mut game, 500);
        shown(&game) == lost
    });
    assert!(still && before != lost, "a paused game paints nothing");
    // SAFETY: the calls take nothing.
    unsafe { SDL_OnApplicationDidEnterForeground() }
    turns(&mut game, 100);
    assert!(shown(&game) == before, "active: the picture is back");
    // Asleep: this turn blocks until the system makes the app active.
    lose(&mut game);
    unsafe { SDL_OnApplicationWillEnterBackground() }
    let system = activate_soon();
    turns(&mut game, 500);
    system.join().unwrap();
    assert!(shown(&game) == before, "awake: the picture is back");
}
