use super::*;

#[test]
fn window_flags_decide_whether_the_loop_blocks() {
    let window = |win_event| Event::Window {
        timestamp: 0,
        window_id: 1,
        win_event,
    };
    let (mut state, mut commands) = (State::default(), Vec::new());
    assert!(asleep(WindowFlags::MINIMIZED));
    assert!(asleep(WindowFlags::HIDDEN | WindowFlags::INPUT_FOCUS));
    assert!(
        !asleep(WindowFlags::MAXIMIZED),
        "a restore may come as Maximized"
    );
    assert!(
        !asleep(WindowFlags::empty()),
        "inactive but visible keeps running"
    );
    assert!(maximised(
        WindowFlags::MAXIMIZED | WindowFlags::RESIZABLE,
        false
    ));
    assert!(!maximised(WindowFlags::RESIZABLE, false), "just resized");
    assert!(
        !maximised(WindowFlags::MAXIMIZED, true),
        "already full screen"
    );
    let full = WindowFlags::FULLSCREEN;
    assert!(
        asleep(full),
        "inactive in full screen blocks like minimised"
    );
    assert!(!asleep(full | WindowFlags::INPUT_FOCUS));
    assert!(focused(WindowFlags::INPUT_FOCUS | WindowFlags::MAXIMIZED));
    assert!(!focused(WindowFlags::empty()) && !focused(WindowFlags::MINIMIZED));
    state.note(window(WindowEvent::FocusLost), &mut commands);
    assert!(!state.exposed && commands.is_empty());
    state.note(window(WindowEvent::Exposed), &mut commands);
    assert!(state.exposed);
    assert!(!state.display_changed);
    state.note(window(WindowEvent::DisplayChanged(2)), &mut commands);
    assert!(state.display_changed);
    for resize in [
        WindowEvent::Resized(5, 5),
        WindowEvent::PixelSizeChanged(0, -1),
    ] {
        state.exposed = false;
        state.note(window(resize), &mut commands);
        assert!(state.exposed, "a resize draws the picture again");
    }
    state.note(window(WindowEvent::CloseRequested), &mut commands);
    state.note(Event::Quit { timestamp: 0 }, &mut commands);
    assert_eq!(commands, [Command::Close, Command::Close]);
}

#[test]
fn a_shift_key_becomes_a_command_only_with_an_interface() {
    let shift = Event::KeyDown {
        timestamp: 0,
        window_id: 1,
        keycode: None,
        scancode: Some(sdl3::keyboard::Scancode::LShift),
        keymod: sdl3::keyboard::Mod::LSHIFTMOD,
        repeat: false,
        which: 0,
        raw: 0,
    };
    let mut state = State::default();
    let mut commands = Vec::new();
    state.note(shift.clone(), &mut commands);
    assert!(commands.is_empty());
    state.interface = true;
    state.note(shift, &mut commands);
    assert_eq!(commands, [Command::Shift(true)]);
    commands.clear();
    let lost = Event::Window {
        timestamp: 0,
        window_id: 1,
        win_event: WindowEvent::FocusLost,
    };
    state.note(lost.clone(), &mut commands);
    assert_eq!(
        commands,
        [Command::Shift(false)],
        "focus lost lets go of Shift"
    );
    commands.clear();
    state.interface = false;
    state.note(lost, &mut commands);
    assert!(commands.is_empty());
}

#[test]
fn with_an_interface_the_mouse_the_keys_and_the_text_become_commands() {
    let press = |mouse_btn, clicks, x, y| Event::MouseButtonDown {
        timestamp: 0,
        window_id: 1,
        which: 0,
        mouse_btn,
        clicks,
        x,
        y,
    };
    let button = |mouse_btn, x, y| press(mouse_btn, 1, x, y);
    let mut state = State::default();
    let mut commands = Vec::new();
    state.note(button(MouseButton::Left, 3.0, 4.0), &mut commands);
    assert!(
        state.mouse.is_empty() && commands.is_empty(),
        "no interface"
    );
    state.interface = true;
    state.note(button(MouseButton::Left, 3.0, 4.0), &mut commands);
    state.note(press(MouseButton::Left, 2, 5.0, 6.0), &mut commands);
    // The right button does nothing when it goes down, and tells where it went up.
    state.note(button(MouseButton::Right, 9.0, 9.0), &mut commands);
    state.note(
        Event::MouseButtonUp {
            timestamp: 0,
            window_id: 1,
            which: 0,
            mouse_btn: MouseButton::Right,
            clicks: 1,
            x: 7.0,
            y: 8.0,
        },
        &mut commands,
    );
    state.note(
        Event::MouseWheel {
            timestamp: 0,
            window_id: 1,
            which: 0,
            x: 0.0,
            y: 1.0,
            direction: sdl3::mouse::MouseWheelDirection::Normal,
            mouse_x: 0.0,
            mouse_y: 0.0,
            integer_x: 0,
            integer_y: -1,
        },
        &mut commands,
    );
    state.note(
        Event::TextInput {
            timestamp: 0,
            window_id: 1,
            text: "A\u{e9}\u{4e2d}".into(),
        },
        &mut commands,
    );
    assert_eq!(
        commands,
        [Command::Char(65), Command::Char(233), Command::Char(63)]
    );
    // The points of the window become pixels of the game when the loop knows where it is.
    let mut commands = Vec::new();
    let place = |(x, y): (f32, f32)| Ok::<_, ()>((x as i32 * 2, y as i32 * 2));
    state.mouse_commands(place, &mut commands).unwrap();
    assert_eq!(
        commands,
        [
            Command::Mouse(Mouse::Move(6, 8)),
            Command::Mouse(Mouse::Down),
            Command::Mouse(Mouse::Move(10, 12)),
            Command::Mouse(Mouse::Double),
            Command::Mouse(Mouse::Move(14, 16)),
            Command::Mouse(Mouse::Right),
            Command::Mouse(Mouse::Wheel(-1)),
        ]
    );
    assert!(state.mouse.is_empty());
}

#[test]
fn fingers_click_and_scroll_and_the_mouse_they_make_is_dropped() {
    let finger = |down: bool, id, x, y, ns| {
        let (timestamp, touch_id, dx, dy, pressure, window_id) = (ns, 1, 0.0, 0.0, 1.0, 1);
        if down {
            Event::FingerDown {
                timestamp,
                touch_id,
                finger_id: id,
                x,
                y,
                dx,
                dy,
                pressure,
                window_id,
            }
        } else {
            Event::FingerUp {
                timestamp,
                touch_id,
                finger_id: id,
                x,
                y,
                dx,
                dy,
                pressure,
                window_id,
            }
        }
    };
    let synthetic = |which| Event::MouseButtonDown {
        timestamp: 0,
        window_id: 1,
        which,
        mouse_btn: MouseButton::Left,
        clicks: 1,
        x: 9.0,
        y: 9.0,
    };
    let mut state = State {
        interface: true,
        points: (200.0, 100.0),
        ..State::default()
    };
    let mut commands = Vec::new();
    // A tap, whose own mouse event comes too, and the mouse of a real device.
    state.note(finger(true, 7, 0.5, 0.5, 1_000_000), &mut commands);
    state.note(synthetic(touch::MOUSE_ID), &mut commands);
    state.note(finger(false, 7, 0.5, 0.5, 50_000_000), &mut commands);
    assert_eq!(
        state.mouse,
        [
            Raw::Move(100.0, 50.0),
            Raw::Move(100.0, 50.0),
            Raw::Down(100.0, 50.0),
            Raw::Up(100.0, 50.0)
        ]
    );
    state.mouse.clear();
    state.note(synthetic(3), &mut commands);
    assert_eq!(state.mouse, [Raw::Down(9.0, 9.0)]);
    state.mouse.clear();
    // A held finger gives the right click when the time comes.
    state.note(finger(true, 8, 0.1, 0.2, 2_000_000_000), &mut commands);
    state.touch_tick(2_400, &mut commands);
    assert_eq!(state.mouse.len(), 1);
    state.touch_tick(2_500, &mut commands);
    assert_eq!(
        state.mouse[1..],
        [Raw::Move(20.0, 20.0), Raw::Right(20.0, 20.0)]
    );
    // Two fingers going 128 points to the right pan 128 pixels to the left.
    state.mouse.clear();
    state.note(finger(false, 8, 0.1, 0.2, 2_600_000_000), &mut commands);
    state.note(finger(true, 1, 0.0, 0.0, 3_000_000_000), &mut commands);
    state.note(finger(true, 2, 0.0, 0.0, 3_000_000_000), &mut commands);
    let moved = |id, x| Event::FingerMotion {
        timestamp: 3_100_000_000,
        touch_id: 1,
        finger_id: id,
        x,
        y: 0.0,
        dx: 0.0,
        dy: 0.0,
        pressure: 1.0,
        window_id: 1,
    };
    state.note(moved(1, 0.64), &mut commands);
    state.note(moved(2, 0.64), &mut commands);
    state
        .pan_command(|| Ok::<_, ()>((1.0, 1.0)), &mut commands)
        .unwrap();
    assert_eq!(commands, [Command::Pan(-128, 0)]);
    // Without an interface fingers do nothing.
    let mut idle = State {
        points: (200.0, 100.0),
        ..State::default()
    };
    idle.note(finger(true, 1, 0.5, 0.5, 0), &mut Vec::new());
    idle.touch_tick(10_000, &mut Vec::new());
    assert!(idle.mouse.is_empty());
}

#[test]
fn a_finger_takes_the_pointer_away_from_the_mouse_until_the_mouse_is_used() {
    let motion = |which| Event::MouseMotion {
        timestamp: 0,
        window_id: 1,
        which,
        mousestate: sdl3::mouse::MouseState::from_sdl_state(0),
        x: 1.0,
        y: 1.0,
        xrel: 1.0,
        yrel: 0.0,
    };
    let button = |which| Event::MouseButtonUp {
        timestamp: 0,
        window_id: 1,
        which,
        mouse_btn: MouseButton::Left,
        clicks: 1,
        x: 1.0,
        y: 1.0,
    };
    // With and without an interface: the view of a bare map scrolls at its edges too.
    for interface in [false, true] {
        let mut state = State {
            interface,
            points: (200.0, 100.0),
            ..State::default()
        };
        let mut commands = Vec::new();
        assert!(!state.no_mouse, "a native run begins with the mouse");
        state.note(motion(0), &mut commands);
        state.note(palm(0, 1, 0.01, 10), &mut commands);
        assert!(state.no_mouse);
        // The mouse that SDL makes of the finger, and the finger that goes.
        for event in [
            motion(touch::MOUSE_ID),
            button(touch::MOUSE_ID),
            palm(1, 1, 0.02, 20),
            palm(2, 1, 0.02, 30),
        ] {
            state.note(event, &mut commands);
            assert!(state.no_mouse);
        }
        state.note(motion(0), &mut commands);
        assert!(!state.no_mouse, "the mouse moves");
        state.note(palm(0, 2, 0.01, 40), &mut commands);
        state.note(button(0), &mut commands);
        assert!(!state.no_mouse, "the mouse clicks");
    }
}

#[test]
fn a_finger_with_no_window_makes_no_mouse_message_or_command() {
    let mut state = State {
        interface: true,
        points: (200.0, 100.0),
        ..State::default()
    };
    let mut commands = Vec::new();
    for (phase, x, ms) in [(0, 0.1, 1u64), (1, 0.9, 20), (2, 0.9, 40)] {
        let (timestamp, touch_id, finger_id, y, dx, dy, pressure, window_id) =
            (ms * 1_000_000, 5, 1, 0.5, 0.0, 0.0, 1.0, 0);
        state.note(
            match phase {
                0 => Event::FingerDown {
                    timestamp,
                    touch_id,
                    finger_id,
                    x,
                    y,
                    dx,
                    dy,
                    pressure,
                    window_id,
                },
                1 => Event::FingerMotion {
                    timestamp,
                    touch_id,
                    finger_id,
                    x,
                    y,
                    dx,
                    dy,
                    pressure,
                    window_id,
                },
                _ => Event::FingerUp {
                    timestamp,
                    touch_id,
                    finger_id,
                    x,
                    y,
                    dx,
                    dy,
                    pressure,
                    window_id,
                },
            },
            &mut commands,
        );
    }
    state.touch_tick(10_000, &mut commands);
    assert!(state.mouse.is_empty() && commands.is_empty());
}

/// The pencil and the fingers of a window of 200 by 100 points, as SDL tells them.
fn pen_state() -> State {
    State {
        interface: true,
        pen: true,
        points: (200.0, 100.0),
        ..State::default()
    }
}

fn pen(kind: u8, x: f32, y: f32, ms: u64) -> Event {
    let (timestamp, which, window) = (ms * 1_000_000, 1, 1);
    match kind {
        0 => Event::PenDown {
            timestamp,
            which,
            window,
            x,
            y,
            eraser: false,
        },
        1 => Event::PenMotion {
            timestamp,
            which,
            window,
            x,
            y,
        },
        _ => Event::PenUp {
            timestamp,
            which,
            window,
            x,
            y,
            eraser: false,
        },
    }
}

fn palm(kind: u8, id: u64, x: f32, ms: u64) -> Event {
    let (timestamp, touch_id, y, dx, dy, pressure, window_id) =
        (ms * 1_000_000, 1, 0.5, 0.0, 0.0, 1.0, 1);
    match kind {
        0 => Event::FingerDown {
            timestamp,
            touch_id,
            finger_id: id,
            x,
            y,
            dx,
            dy,
            pressure,
            window_id,
        },
        1 => Event::FingerMotion {
            timestamp,
            touch_id,
            finger_id: id,
            x,
            y,
            dx,
            dy,
            pressure,
            window_id,
        },
        _ => Event::FingerUp {
            timestamp,
            touch_id,
            finger_id: id,
            x,
            y,
            dx,
            dy,
            pressure,
            window_id,
        },
    }
}

#[test]
fn tap_to_build_switches_the_phone_immediately_and_ipad_on_the_next_press() {
    let mut state = pen_state();
    let mut commands = Vec::new();
    state.tap_to_build(false, true, &mut commands);
    state.tap_to_build(false, false, &mut commands);
    assert_eq!(
        commands,
        [Command::TouchFences(true), Command::TouchFences(false)]
    );
    commands.clear();
    state.tap_to_build(true, true, &mut commands);
    assert!(commands.is_empty());
    state.note(palm(0, 1, 0.5, 10), &mut commands);
    state
        .mouse_commands(|_| Ok::<_, ()>((100, 50)), &mut commands)
        .unwrap();
    assert_eq!(commands[0], Command::TouchFences(true));
    commands.clear();
    state.note(palm(2, 1, 0.5, 40), &mut commands);
    state.note(palm(0, 2, 0.5, 80), &mut commands);
    state.tap_to_build(true, false, &mut commands);
    state
        .mouse_commands(|_| Ok::<_, ()>((100, 50)), &mut commands)
        .unwrap();
    assert_eq!(commands[0], Command::TouchFences(false));
    assert!(!commands.contains(&Command::TouchFences(true)));
}

#[test]
fn ipad_fences_follow_the_press_not_hover_synthetic_mouse_or_palm_events() {
    let mut state = State {
        ipad_fences: Some(false),
        ..pen_state()
    };
    let mut commands = Vec::new();
    let click = |which| Event::MouseButtonDown {
        timestamp: 0,
        window_id: 1,
        which,
        mouse_btn: MouseButton::Left,
        clicks: 1,
        x: 9.0,
        y: 8.0,
    };
    for event in [
        palm(0, 1, 0.5, 10),
        click(touch::MOUSE_ID),
        palm(2, 1, 0.5, 40),
        pen(1, 22.0, 33.0, 50),
        click(2),
        palm(0, 2, 0.7, 800),
        pen(0, 10.0, 15.0, 850),
        palm(0, 3, 0.6, 900),
    ] {
        state.note(event, &mut commands);
    }
    state
        .mouse_commands(|(x, y)| Ok::<_, ()>((x as i32, y as i32)), &mut commands)
        .unwrap();
    assert_eq!(
        commands,
        [
            Command::TouchFences(true),
            Command::Mouse(Mouse::Move(100, 50)),
            Command::Mouse(Mouse::Move(100, 50)),
            Command::Mouse(Mouse::Move(100, 50)),
            Command::Mouse(Mouse::Down),
            Command::Mouse(Mouse::Move(100, 50)),
            Command::Mouse(Mouse::Up),
            Command::Mouse(Mouse::Move(22, 33)),
            Command::TouchFences(false),
            Command::Mouse(Mouse::Move(9, 8)),
            Command::Mouse(Mouse::Down),
            Command::TouchFences(true),
            Command::Mouse(Mouse::Move(140, 50)),
            Command::TouchFences(false),
            Command::Mouse(Mouse::Move(10, 15)),
        ]
    );
}

#[test]
fn the_pencil_taps_holds_and_drags_at_its_point() {
    let mut state = pen_state();
    let mut commands = Vec::new();
    // A tap: the left button, once, at the tip.
    state.note(pen(0, 30.0, 40.0, 10), &mut commands);
    state.note(pen(2, 30.0, 40.0, 60), &mut commands);
    assert_eq!(
        state.mouse,
        [
            Raw::Move(30.0, 40.0),
            Raw::Move(30.0, 40.0),
            Raw::Down(30.0, 40.0),
            Raw::Up(30.0, 40.0)
        ]
    );
    // Held still: the right click, once, and the lift clicks nothing.
    state.mouse.clear();
    state.note(pen(0, 50.0, 20.0, 1_000), &mut commands);
    state.touch_tick(1_499, &mut commands);
    assert_eq!(state.mouse.len(), 1, "not yet");
    state.touch_tick(1_500, &mut commands);
    state.touch_tick(1_600, &mut commands);
    assert_eq!(
        state.mouse[1..],
        [Raw::Move(50.0, 20.0), Raw::Right(50.0, 20.0)]
    );
    state.note(pen(2, 50.0, 20.0, 1_700), &mut commands);
    assert_eq!(state.mouse.len(), 3);
    // Moving: the left button goes down where it began and up where it lifts.
    state.mouse.clear();
    state.note(pen(0, 10.0, 10.0, 2_000), &mut commands);
    state.note(pen(1, 80.0, 10.0, 2_050), &mut commands);
    state.note(pen(2, 90.0, 10.0, 2_100), &mut commands);
    assert_eq!(
        state.mouse[1..4],
        [
            Raw::Move(10.0, 10.0),
            Raw::Down(10.0, 10.0),
            Raw::Move(80.0, 10.0)
        ]
    );
    assert_eq!(state.mouse.last(), Some(&Raw::Up(90.0, 10.0)));
    // A hovering pencil only points, and its eraser does nothing.
    state.mouse.clear();
    state.note(pen(1, 5.0, 5.0, 3_000), &mut commands);
    assert_eq!(std::mem::take(&mut state.mouse), [Raw::Move(5.0, 5.0)]);
    state.note(
        Event::PenDown {
            timestamp: 3_100_000_000,
            which: 1,
            window: 1,
            x: 5.0,
            y: 5.0,
            eraser: true,
        },
        &mut commands,
    );
    assert!(state.mouse.is_empty() && commands.is_empty());
    // Without the pen path (a pen tablet on a computer) the pen events do nothing here.
    let mut mouse = State {
        pen: false,
        ..pen_state()
    };
    mouse.note(pen(0, 30.0, 40.0, 10), &mut commands);
    mouse.note(pen(2, 30.0, 40.0, 60), &mut commands);
    assert!(mouse.mouse.is_empty());
}

#[test]
fn a_hovering_pencil_moves_the_pointer_and_leaving_range_takes_it_off_the_map() {
    let proximity_out = |window| Event::PenProximityOut {
        timestamp: 0,
        which: 1,
        window,
    };
    let mut state = pen_state();
    let mut commands = Vec::new();
    // In range, not touching: each motion is a pointer move, with no click.
    state.note(pen(1, 30.0, 40.0, 10), &mut commands);
    state.note(pen(1, 31.0, 41.0, 20), &mut commands);
    assert_eq!(state.mouse, [Raw::Move(30.0, 40.0), Raw::Move(31.0, 41.0)]);
    // A tap is still one click: the motions while the tip is down are the pencil's drag.
    state.mouse.clear();
    state.note(pen(0, 50.0, 20.0, 100), &mut commands);
    state.note(pen(1, 52.0, 20.0, 110), &mut commands);
    state.note(pen(2, 52.0, 20.0, 120), &mut commands);
    assert_eq!(
        state.mouse.len(),
        4,
        "move, down, move, up: no extra move from the tip down"
    );
    assert_eq!(
        state
            .mouse
            .iter()
            .filter(|r| matches!(r, Raw::Down(..)))
            .count(),
        1
    );
    // Out of range: the pointer leaves, below every element of the interface.
    state.mouse.clear();
    state.note(proximity_out(1), &mut commands);
    state.note(proximity_out(0), &mut commands);
    assert_eq!(state.mouse, [Raw::Leave]);
    let mut out = Vec::new();
    let place = |(x, y): (f32, f32)| Ok::<_, ()>((x as i32, y as i32));
    state.mouse_commands(place, &mut out).unwrap();
    assert_eq!(out, [Command::Mouse(Mouse::Move(-1, -1))]);
    // Without the pen path, or with no interface, nothing moves.
    for mut quiet in [
        State {
            pen: false,
            ..pen_state()
        },
        State {
            interface: false,
            ..pen_state()
        },
    ] {
        quiet.note(pen(1, 30.0, 40.0, 10), &mut commands);
        quiet.note(proximity_out(1), &mut commands);
        assert!(quiet.mouse.is_empty());
    }
}

#[test]
fn a_palm_beside_the_pencil_is_not_a_finger_or_a_scroll() {
    let mut state = pen_state();
    let mut commands = Vec::new();
    // A palm rests, then the pencil lands: the palm is cancelled, a second palm is dropped.
    state.note(palm(0, 7, 0.1, 0), &mut commands);
    state.mouse.clear();
    state.note(pen(0, 100.0, 50.0, 10), &mut commands);
    state.note(palm(0, 8, 0.1, 11), &mut commands);
    state.note(palm(1, 8, 0.9, 12), &mut commands);
    state.note(palm(1, 7, 0.9, 13), &mut commands);
    state.note(pen(2, 100.0, 50.0, 60), &mut commands);
    assert!(commands.is_empty(), "no scroll: {commands:?}");
    assert_eq!(
        state.mouse,
        [
            Raw::Move(100.0, 50.0),
            Raw::Move(100.0, 50.0),
            Raw::Down(100.0, 50.0),
            Raw::Up(100.0, 50.0)
        ],
        "one click, at the pencil"
    );
    // The palm lifts: the next finger touch is a tap again.
    state.mouse.clear();
    state.note(palm(2, 7, 0.9, 100), &mut commands);
    state.note(palm(2, 8, 0.9, 100), &mut commands);
    state.note(palm(0, 9, 0.5, 200), &mut commands);
    state.note(palm(2, 9, 0.5, 250), &mut commands);
    assert_eq!(state.mouse.len(), 4);
    // Fingers alone still scroll, and a pencil never joins them.
    state.mouse.clear();
    state.note(palm(0, 1, 0.0, 300), &mut commands);
    state.note(pen(0, 100.0, 50.0, 310), &mut commands);
    state.note(palm(0, 2, 0.0, 320), &mut commands);
    state.note(palm(1, 2, 0.64, 330), &mut commands);
    state.note(palm(1, 1, 0.64, 340), &mut commands);
    assert!(commands.is_empty(), "{commands:?}");
}

#[test]
fn the_gestures_of_a_tablet_become_the_games_commands() {
    let mut state = State::default();
    let mut commands = Vec::new();
    state.gestures(
        vec![
            Gesture::Scale {
                at: (1.0, 2.0),
                to: 1.5,
            },
            Gesture::Rotate(false),
            Gesture::Double(3.0, 4.0),
            Gesture::Pan(12.5, -3.25),
        ],
        &mut commands,
    );
    state
        .pan_command(|| Ok::<_, ()>((2.0, 2.0)), &mut commands)
        .unwrap();
    assert_eq!(state.scale, Some(((1.0, 2.0), 1.5)));
    assert_eq!(commands, [Command::Rotate(false), Command::Pan(25, -6)]);
    assert_eq!(state.mouse, [Raw::Double(3.0, 4.0)]);
}

#[test]
fn subpixel_touch_pans_carry_across_turns_without_losing_movement() {
    let mut state = State {
        interface: true,
        points: (200.0, 100.0),
        ..State::default()
    };
    state.touch.target = touch::Target::Map;
    let mut commands = Vec::new();
    // Hold a finger down and nudge 0.4 points per turn at 1.0 scale:
    // 0.4 -> 0, 0.8 -> 0, 1.2 -> 1 (0.2 left), 0.6 -> 0, 1.0 -> 1.
    state.gestures(vec![Gesture::Pan(0.4, 0.0)], &mut commands);
    // Keep touch busy so pan_carry persists across turns.
    state.note(
        Event::FingerDown {
            timestamp: 0,
            touch_id: 1,
            finger_id: 1,
            x: 0.5,
            y: 0.5,
            dx: 0.0,
            dy: 0.0,
            pressure: 1.0,
            window_id: 1,
        },
        &mut commands,
    );
    state
        .pan_command(|| Ok::<_, ()>((1.0, 1.0)), &mut commands)
        .unwrap();
    assert!(commands.is_empty());
    state.gestures(vec![Gesture::Pan(0.4, 0.0)], &mut commands);
    state
        .pan_command(|| Ok::<_, ()>((1.0, 1.0)), &mut commands)
        .unwrap();
    assert!(commands.is_empty());
    state.gestures(vec![Gesture::Pan(0.4, 0.0)], &mut commands);
    state
        .pan_command(|| Ok::<_, ()>((1.0, 1.0)), &mut commands)
        .unwrap();
    assert_eq!(commands, [Command::Pan(1, 0)]);
    commands.clear();
    state.gestures(vec![Gesture::Pan(0.8, 0.0)], &mut commands);
    state
        .pan_command(|| Ok::<_, ()>((1.0, 1.0)), &mut commands)
        .unwrap();
    assert_eq!(commands, [Command::Pan(1, 0)]);
}

#[test]
fn once_the_pencil_has_been_used_a_finger_on_a_tool_pans_and_the_pencil_drags() {
    let mut state = pen_state();
    state.touch.target = touch::Target::Tool;
    let mut commands = Vec::new();
    let drag = |state: &mut State, commands: &mut Vec<Command>, id| {
        state.note(palm(0, id, 0.0, 0), commands);
        state.note(palm(1, id, 0.4, 10), commands);
        state.note(palm(2, id, 0.4, 20), commands);
    };
    // Before: the finger drags the tool with the left button.
    drag(&mut state, &mut commands, 1);
    assert!(state.mouse.contains(&Raw::Down(0.0, 50.0)) && commands.is_empty());
    // The Pencil taps once: from now on the finger pans.
    state.mouse.clear();
    state.note(pen(0, 5.0, 5.0, 100), &mut commands);
    state.note(pen(2, 5.0, 5.0, 120), &mut commands);
    state.mouse.clear();
    drag(&mut state, &mut commands, 2);
    state
        .pan_command(|| Ok::<_, ()>((1.0, 1.0)), &mut commands)
        .unwrap();
    assert!(!state.mouse.contains(&Raw::Down(0.0, 50.0)));
    assert_eq!(commands, [Command::Pan(-70, 0)]);
    // And the Pencil still drags.
    state.mouse.clear();
    state.note(pen(0, 10.0, 10.0, 300), &mut commands);
    state.note(pen(1, 80.0, 10.0, 310), &mut commands);
    assert!(state.mouse.contains(&Raw::Down(10.0, 10.0)));
}

#[test]
fn a_scripted_run_ignores_the_real_mouse() {
    let mut state = State {
        interface: true,
        scripted: true,
        ..State::default()
    };
    let mut commands = Vec::new();
    state.mouse.push(Raw::Move(1.0, 2.0));
    state.mouse.push(Raw::Down(1.0, 2.0));
    state
        .mouse_commands(|(x, y)| Ok::<_, ()>((x as i32, y as i32)), &mut commands)
        .unwrap();
    assert!(commands.is_empty() && state.mouse.is_empty());
}

#[test]
fn a_hovering_pencil_does_not_fight_a_finger() {
    let mut state = pen_state();
    let mut commands = Vec::new();
    state.note(pen(1, 30.0, 40.0, 10), &mut commands);
    assert_eq!(std::mem::take(&mut state.mouse), [Raw::Move(30.0, 40.0)]);
    state.note(palm(0, 7, 0.1, 20), &mut commands);
    state.mouse.clear();
    state.note(pen(1, 31.0, 41.0, 30), &mut commands);
    state.note(
        Event::PenProximityOut {
            timestamp: 0,
            which: 1,
            window: 1,
        },
        &mut commands,
    );
    assert!(state.mouse.is_empty(), "{:?}", state.mouse);
}

#[test]
fn a_new_safe_area_scale_or_turn_of_the_display_draws_the_picture_again() {
    use sdl3::sys::events as sys;
    let unknown = |t: sys::SDL_EventType| Event::Unknown {
        timestamp: 0,
        type_: t.into(),
    };
    // The binding has no name for these: they come as unknown events.
    for t in [
        sys::SDL_EVENT_WINDOW_SAFE_AREA_CHANGED,
        sys::SDL_EVENT_WINDOW_DISPLAY_SCALE_CHANGED,
        sys::SDL_EVENT_WINDOW_METAL_VIEW_RESIZED,
    ] {
        let raw = sys::SDL_Event {
            window: sys::SDL_WindowEvent {
                r#type: t,
                ..Default::default()
            },
        };
        assert!(
            matches!(Event::from_ll(raw), Event::Unknown { .. }),
            "{t:?}"
        );
        let (mut state, mut commands) = (State::default(), Vec::new());
        state.note(unknown(t), &mut commands);
        assert!(state.exposed && commands.is_empty(), "{t:?}");
    }
    let turned = Event::from_ll(sys::SDL_Event {
        display: sys::SDL_DisplayEvent {
            r#type: sys::SDL_EVENT_DISPLAY_ORIENTATION,
            ..Default::default()
        },
    });
    assert!(moves_picture(&turned));
    // Other unknown events and window events draw nothing.
    assert!(!moves_picture(&unknown(
        sys::SDL_EVENT_WINDOW_HDR_STATE_CHANGED
    )));
    assert!(!moves_picture(&Event::Unknown {
        timestamp: 0,
        type_: u32::MAX,
    }));
    // The window became active: the same picture again; not when it is left.
    for (win_event, again) in [
        (WindowEvent::FocusGained, true),
        (WindowEvent::Restored, true),
        (WindowEvent::FocusLost, false),
        (WindowEvent::Minimized, false),
    ] {
        let event = Event::Window {
            timestamp: 0,
            window_id: 1,
            win_event,
        };
        assert_eq!(moves_picture(&event), again, "{event:?}");
    }
}

#[test]
fn a_hidden_keyboard_is_noted_until_read() {
    use sdl3::sys::events as sys;
    let event = |type_: sys::SDL_EventType| Event::Unknown {
        timestamp: 0,
        type_: type_.into(),
    };
    let (mut state, mut commands) = (State::default(), Vec::new());
    state.note(event(sys::SDL_EVENT_SCREEN_KEYBOARD_SHOWN), &mut commands);
    assert!(!state.keyboard_hidden);
    state.note(event(sys::SDL_EVENT_SCREEN_KEYBOARD_HIDDEN), &mut commands);
    assert!(state.keyboard_hidden);
}

#[test]
fn the_pan_comes_before_the_scale_and_a_turn_gives_the_last_scale_alone() {
    let mut state = State {
        interface: true,
        ..State::default()
    };
    let mut commands = Vec::new();
    for step in 1..=10 {
        let at = (10.0 + step as f32, 20.0);
        let to = 1.0 + 0.01234 * step as f32;
        state.gestures(
            vec![Gesture::Pan(1.0, 0.0), Gesture::Scale { at, to }],
            &mut commands,
        );
    }
    // The game's picture is twice the window's points, from (5, 7).
    let place = |(x, y): (f32, f32)| Ok::<_, ()>((2 * x as i32 + 5, 2 * y as i32 + 7));
    state
        .pan_command(|| Ok::<_, ()>((2.0, 2.0)), &mut commands)
        .unwrap();
    state.scale_command(place, &mut commands).unwrap();
    assert_eq!(
        commands,
        [Command::Pan(20, 0), Command::Scale(45, 47, 11_234)]
    );
    commands.clear();
    state.scale_command(place, &mut commands).unwrap();
    assert!(commands.is_empty(), "once");
    state.scripted = true;
    state.scale = Some(((1.0, 1.0), 1.5));
    state.scale_command(place, &mut commands).unwrap();
    assert!(commands.is_empty() && state.scale.is_none());
}
