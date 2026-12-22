use super::*;

fn at(phase: Phase, id: u64, x: f32, y: f32, ms: u64) -> Finger {
    Finger {
        phase,
        id,
        at: (x, y),
        ms,
    }
}

fn run(touch: &mut Touch, events: &[Finger]) -> Vec<Gesture> {
    let mut out = Vec::new();
    for e in events {
        touch.note(*e, &mut out);
    }
    out
}

use Gesture::*;
const DOWN: Phase = Phase::Down;
const MOVE: Phase = Phase::Move;
const UP: Phase = Phase::Up;
const CANCEL: Phase = Phase::Cancel;

#[test]
fn a_short_still_touch_is_a_tap() {
    let mut t = Touch::default();
    let out = run(
        &mut t,
        &[
            at(DOWN, 1, 100.0, 50.0, 0),
            at(MOVE, 1, 104.0, 53.0, 20),
            at(UP, 1, 104.0, 53.0, 90),
        ],
    );
    assert_eq!(
        out,
        [
            Move(100.0, 50.0),
            Move(100.0, 50.0),
            Press(100.0, 50.0),
            Release(100.0, 50.0)
        ]
    );
    // The finger that came down is forgotten: the next touch is a tap again.
    let out = run(
        &mut t,
        &[at(DOWN, 2, 5.0, 6.0, 1000), at(UP, 2, 5.0, 6.0, 1050)],
    );
    assert_eq!(out.len(), 4);
}

#[test]
fn a_long_still_touch_is_a_right_click_and_nothing_after() {
    let mut t = Touch::default();
    let mut out = run(&mut t, &[at(DOWN, 1, 30.0, 40.0, 100)]);
    t.tick(100 + HOLD_MS - 1, &mut out);
    assert_eq!(out, [Move(30.0, 40.0)], "not yet");
    t.tick(100 + HOLD_MS, &mut out);
    t.tick(100 + HOLD_MS + 50, &mut out);
    assert_eq!(out[1..], [Move(30.0, 40.0), Right(30.0, 40.0)], "once");
    let out = run(
        &mut t,
        &[at(MOVE, 1, 200.0, 200.0, 900), at(UP, 1, 200.0, 200.0, 950)],
    );
    assert!(out.is_empty(), "the lift does not click");
}

#[test]
fn a_finger_that_leaves_the_slop_drags_with_the_left_button() {
    let mut t = Touch::default();
    let out = run(
        &mut t,
        &[
            at(DOWN, 1, 0.0, 0.0, 0),
            at(MOVE, 1, 6.0, 8.0, 10),
            at(MOVE, 1, 6.0, 8.0, 20),
        ],
    );
    assert_eq!(
        out,
        [Move(0.0, 0.0)],
        "10 points exactly is still within the slop"
    );
    let out = run(
        &mut t,
        &[at(MOVE, 1, 30.0, 0.0, 30), at(UP, 1, 40.0, 5.0, 40)],
    );
    assert_eq!(
        out,
        [
            Move(0.0, 0.0),
            Press(0.0, 0.0),
            Move(30.0, 0.0),
            Release(40.0, 5.0)
        ]
    );
    // Held still afterwards, a drag is never a long press.
    let mut out = run(
        &mut t,
        &[at(DOWN, 2, 0.0, 0.0, 100), at(MOVE, 2, 50.0, 0.0, 110)],
    );
    t.tick(5000, &mut out);
    assert!(!out.contains(&Right(0.0, 0.0)));
}

#[test]
fn two_fingers_pan_pixel_for_pixel_and_the_view_follows_them() {
    let mut t = Touch::default();
    run(
        &mut t,
        &[at(DOWN, 1, 100.0, 100.0, 0), at(DOWN, 2, 400.0, 100.0, 5)],
    );
    // Both fingers 5 points to the right: immediate 5-point pan, no 64-point wait.
    let out = run(
        &mut t,
        &[at(MOVE, 1, 105.0, 100.0, 10), at(MOVE, 2, 405.0, 100.0, 10)],
    );
    assert_eq!(out, [Pan(-2.5, 0.0), Pan(-2.5, 0.0)]);
    // Down by 12 each.
    let out = run(
        &mut t,
        &[at(MOVE, 1, 105.0, 112.0, 20), at(MOVE, 2, 405.0, 112.0, 20)],
    );
    assert_eq!(out, [Pan(0.0, -6.0), Pan(0.0, -6.0)]);
    // Back to the left by 10 each.
    let out = run(
        &mut t,
        &[at(MOVE, 1, 95.0, 112.0, 30), at(MOVE, 2, 395.0, 112.0, 30)],
    );
    assert_eq!(out, [Pan(5.0, 0.0), Pan(5.0, 0.0)]);
}

#[test]
fn a_diagonal_pan_moves_on_both_axes() {
    let mut t = Touch::default();
    run(
        &mut t,
        &[at(DOWN, 1, 0.0, 0.0, 0), at(DOWN, 2, 0.0, 0.0, 0)],
    );
    let out = run(
        &mut t,
        &[at(MOVE, 1, 20.0, 10.0, 5), at(MOVE, 2, 20.0, 10.0, 5)],
    );
    assert_eq!(out, [Pan(-10.0, -5.0), Pan(-10.0, -5.0)]);
}

#[test]
fn a_second_finger_ends_a_drag_and_the_fingers_left_do_nothing() {
    let mut t = Touch::default();
    let out = run(
        &mut t,
        &[
            at(DOWN, 1, 0.0, 0.0, 0),
            at(MOVE, 1, 40.0, 0.0, 10),
            at(DOWN, 2, 90.0, 0.0, 20),
        ],
    );
    assert_eq!(out.last(), Some(&Release(40.0, 0.0)));
    let out = run(
        &mut t,
        &[
            at(UP, 2, 90.0, 0.0, 30),
            at(MOVE, 1, 300.0, 0.0, 40),
            at(UP, 1, 300.0, 0.0, 50),
        ],
    );
    assert!(out.is_empty());
    let out = run(
        &mut t,
        &[at(DOWN, 3, 1.0, 1.0, 60), at(UP, 3, 1.0, 1.0, 70)],
    );
    assert!(
        out.contains(&Press(1.0, 1.0)),
        "all fingers up: taps work again"
    );
}

#[test]
fn lifting_one_of_three_fingers_gives_no_stray_scroll() {
    let mut t = Touch::default();
    run(
        &mut t,
        &[
            at(DOWN, 1, 0.0, 0.0, 0),
            at(DOWN, 2, 0.0, 0.0, 0),
            at(DOWN, 3, 400.0, 0.0, 0),
        ],
    );
    // Finger 1 goes, finger 3 takes its place in the pair: the middle jumps, no step.
    run(&mut t, &[at(UP, 1, 0.0, 0.0, 5)]);
    let out = run(&mut t, &[at(MOVE, 2, 0.0, 0.0, 10)]);
    assert!(out.is_empty(), "{out:?}");
    let out = run(&mut t, &[at(MOVE, 3, 528.0, 0.0, 15)]);
    assert_eq!(out, [Pan(-64.0, 0.0)], "64 points of the new pair's middle");
}

#[test]
fn a_cancel_does_not_click() {
    let mut t = Touch::default();
    let out = run(
        &mut t,
        &[at(DOWN, 1, 1.0, 2.0, 0), at(CANCEL, 1, 1.0, 2.0, 10)],
    );
    assert_eq!(out, [Move(1.0, 2.0)]);
    let mut out = Vec::new();
    t.tick(10_000, &mut out);
    assert!(out.is_empty(), "no long press for a finger that is gone");
}

#[test]
fn odd_events_change_nothing() {
    let mut t = Touch::default();
    // A move or a lift with no touch, a finger that comes down twice, a third finger.
    let out = run(
        &mut t,
        &[
            at(MOVE, 9, 1.0, 1.0, 0),
            at(UP, 9, 1.0, 1.0, 1),
            at(DOWN, 1, 0.0, 0.0, 2),
            at(DOWN, 1, 5.0, 5.0, 3),
        ],
    );
    assert_eq!(out, [Move(0.0, 0.0)]);
    run(
        &mut t,
        &[at(DOWN, 2, 0.0, 0.0, 4), at(DOWN, 3, 0.0, 0.0, 5)],
    );
    let out = run(&mut t, &[at(MOVE, 3, 64.0, 0.0, 6)]);
    assert!(
        out.len() <= 1,
        "a third finger moves the middle of the first two only"
    );
}

#[test]
fn a_position_that_is_not_a_number_or_is_huge_stays_in_bounds() {
    let mut t = Touch::default();
    let out = run(
        &mut t,
        &[
            at(DOWN, 1, f32::NAN, f32::INFINITY, 0),
            at(UP, 1, f32::NEG_INFINITY, 0.0, 1),
        ],
    );
    assert_eq!(out[0], Move(0.0, 0.0));
    let mut t = Touch::default();
    run(
        &mut t,
        &[at(DOWN, 1, 0.0, 0.0, 0), at(DOWN, 2, 0.0, 0.0, 0)],
    );
    let out = run(
        &mut t,
        &[at(MOVE, 1, 1e30, -1e30, 1), at(MOVE, 2, 1e30, -1e30, 1)],
    );
    assert_eq!(out.len(), 2);
    assert!(out.iter().all(|g| matches!(
        *g,
        Pan(x, y) if x.is_finite() && y.is_finite() && x.abs() <= MAX_PAN && y.abs() <= MAX_PAN
    )));
    // Time that goes backwards, or a zero time, makes no long press early.
    let mut t = Touch::default();
    let mut out = run(&mut t, &[at(DOWN, 1, 0.0, 0.0, 1000)]);
    t.tick(0, &mut out);
    assert_eq!(out.len(), 1);
}

#[test]
fn cancel_lets_go_of_a_drag_and_clicks_nothing() {
    let mut t = Touch::default();
    let mut out = run(
        &mut t,
        &[at(DOWN, 1, 0.0, 0.0, 0), at(DOWN, 2, 5.0, 5.0, 1)],
    );
    t.cancel(&mut out);
    assert!(!t.busy());
    let mut t = Touch::default();
    let mut out = run(
        &mut t,
        &[at(DOWN, 1, 0.0, 0.0, 0), at(MOVE, 1, 50.0, 0.0, 5)],
    );
    out.clear();
    t.cancel(&mut out);
    assert_eq!(out, [Release(50.0, 0.0)]);
    let mut t = Touch::default();
    let out = run(&mut t, &[at(DOWN, 1, 0.0, 0.0, 0)]);
    let mut out = out;
    out.clear();
    t.cancel(&mut out);
    assert!(
        out.is_empty() && !t.busy(),
        "a waiting finger does not click"
    );
}

fn on(target: Target, pencil_used: bool) -> Touch {
    Touch {
        target,
        pencil_used,
        ..Touch::default()
    }
}

#[test]
fn a_finger_pans_the_map_when_no_tool_is_held() {
    let mut t = on(Target::Map, false);
    // Crossing SLOP (10) to +15 pans smoothly by 5 points (no 10-point jump).
    let out = run(
        &mut t,
        &[at(DOWN, 1, 100.0, 100.0, 0), at(MOVE, 1, 115.0, 100.0, 10)],
    );
    assert_eq!(out, [Move(100.0, 100.0), Pan(-5.0, 0.0)]);
    // Small moves pan immediately pixel-for-pixel.
    let out = run(&mut t, &[at(MOVE, 1, 122.0, 100.0, 20)]);
    assert_eq!(out, [Pan(-7.0, 0.0)]);
    let out = run(
        &mut t,
        &[at(MOVE, 1, 122.0, 110.0, 30), at(UP, 1, 122.0, 110.0, 40)],
    );
    assert_eq!(out, [Pan(0.0, -10.0)], "no button, no click");
    // Held still afterwards, a pan is never a long press.
    let mut out = run(
        &mut t,
        &[at(DOWN, 2, 0.0, 0.0, 100), at(MOVE, 2, 50.0, 0.0, 110)],
    );
    t.tick(5000, &mut out);
    assert!(!out.contains(&Right(0.0, 0.0)));
    // A tap on the map still clicks.
    let mut t = on(Target::Map, false);
    let out = run(&mut t, &[at(DOWN, 1, 7.0, 8.0, 0), at(UP, 1, 7.0, 8.0, 50)]);
    assert_eq!(
        out,
        [
            Move(7.0, 8.0),
            Move(7.0, 8.0),
            Press(7.0, 8.0),
            Release(7.0, 8.0)
        ]
    );
}

#[test]
fn a_fast_flick_coasts_smoothly_and_a_slow_drag_or_tap_stops_immediately() {
    // Fast flick to the right (~1000 pt/s): glides on subsequent ticks and comes to rest.
    let mut t = on(Target::Map, false);
    run(
        &mut t,
        &[
            at(DOWN, 1, 100.0, 100.0, 0),
            at(MOVE, 1, 120.0, 100.0, 16),
            at(MOVE, 1, 140.0, 100.0, 32),
            at(MOVE, 1, 160.0, 100.0, 48),
            at(UP, 1, 160.0, 100.0, 56),
        ],
    );
    assert!(t.coasting());
    let mut total = 0.0f32;
    let mut ms = 56;
    while t.coasting() && ms < 2000 {
        ms += 16;
        let mut out = Vec::new();
        t.tick(ms, &mut out);
        for g in out {
            if let Pan(dx, dy) = g {
                assert!(
                    dx < 0.0 && dy == 0.0,
                    "glides in scroll direction: {dx}, {dy}"
                );
                total += dx;
            }
        }
    }
    assert!(!t.coasting(), "coast came to rest");
    assert!(total < -100.0, "glided meaningfully: {total}");

    // Touching down during a coast stops it immediately.
    let mut t = on(Target::Map, false);
    run(
        &mut t,
        &[
            at(DOWN, 1, 100.0, 100.0, 0),
            at(MOVE, 1, 130.0, 100.0, 16),
            at(MOVE, 1, 160.0, 100.0, 32),
            at(UP, 1, 160.0, 100.0, 40),
        ],
    );
    assert!(t.coasting());
    run(&mut t, &[at(DOWN, 2, 160.0, 100.0, 50)]);
    assert!(!t.coasting());

    // Pausing before lifting stops dead with no coast.
    let mut t = on(Target::Map, false);
    run(
        &mut t,
        &[
            at(DOWN, 1, 100.0, 100.0, 0),
            at(MOVE, 1, 160.0, 100.0, 32),
            at(UP, 1, 160.0, 100.0, 200),
        ],
    );
    assert!(!t.coasting());
}

#[test]
fn a_finger_drags_the_held_tool_until_the_pencil_has_been_used() {
    let drag = |t: &mut Touch| {
        run(
            t,
            &[
                at(DOWN, 1, 0.0, 0.0, 0),
                at(MOVE, 1, 100.0, 0.0, 10),
                at(UP, 1, 100.0, 0.0, 20),
            ],
        )
    };
    let out = drag(&mut on(Target::Tool, false));
    assert!(out.contains(&Press(0.0, 0.0)) && out.contains(&Release(100.0, 0.0)));
    assert!(!out.iter().any(|g| matches!(g, Pan(..))));
    // Once the Pencil has been used the finger pans.
    let out = drag(&mut on(Target::Tool, true));
    assert_eq!(out, [Move(0.0, 0.0), Pan(-90.0, 0.0)]);
    // Off the map a finger always drags with the left button: a scroll bar still works.
    for used in [false, true] {
        let out = drag(&mut on(Target::Panel, used));
        assert!(out.contains(&Press(0.0, 0.0)), "pencil used: {used}");
    }
    // The Pencil's own touch never pans, whatever was used.
    let out = drag(&mut Touch::default());
    assert!(out.contains(&Press(0.0, 0.0)));
}

/// Two fingers `gap` points apart at `degrees` (clockwise on the screen) round (500, 500).
fn pair(t: &mut Touch, gap: f32, degrees: f32, ms: u64) -> Vec<Gesture> {
    let (s, c) = degrees.to_radians().sin_cos();
    let (dx, dy) = (c * gap / 2.0, s * gap / 2.0);
    // The pan that the middle of the fingers makes on the way is not what is looked at.
    run(
        t,
        &[
            at(MOVE, 1, 500.0 - dx, 500.0 - dy, ms),
            at(MOVE, 2, 500.0 + dx, 500.0 + dy, ms),
        ],
    )
    .into_iter()
    .filter(|g| !matches!(g, Pan(..)))
    .collect()
}

fn two(t: &mut Touch, gap: f32) {
    run(
        t,
        &[
            at(DOWN, 1, 500.0 - gap / 2.0, 500.0, 0),
            at(DOWN, 2, 500.0 + gap / 2.0, 500.0, 0),
        ],
    );
}

#[test]
fn a_pinch_zooms_one_step_past_the_threshold_and_a_small_one_does_nothing() {
    let mut t = Touch::default();
    two(&mut t, 200.0);
    // Small moves in and out, 20 percent: nothing.
    for gap in [240.0, 170.0, 200.0, 290.0, 140.0] {
        assert!(pair(&mut t, gap, 0.0, 1).is_empty(), "gap {gap}");
    }
    // 1.5 times the first distance: one step in, then the reference is the new distance.
    assert_eq!(pair(&mut t, 300.0, 0.0, 2), [Zoom(true)]);
    assert!(pair(&mut t, 400.0, 0.0, 3).is_empty());
    assert_eq!(pair(&mut t, 450.0, 0.0, 4), [Zoom(true)]);
    // Pinching in, to two thirds.
    assert!(pair(&mut t, 310.0, 0.0, 5).is_empty());
    assert_eq!(pair(&mut t, 300.0, 0.0, 6), [Zoom(false)]);
    // A wild jump is one step, not many.
    let out = run(&mut t, &[at(MOVE, 2, 1e9, 500.0, 7)]);
    assert_eq!(out.iter().filter(|g| matches!(g, Zoom(_))).count(), 1);
    // Fingers that sit on one point zoom and turn nothing.
    let mut t = Touch::default();
    two(&mut t, 0.0);
    assert!(pair(&mut t, 0.0, 0.0, 1).is_empty());
    assert!(pair(&mut t, 0.0, 90.0, 2).is_empty());
}

#[test]
fn a_twist_turns_the_view_a_quarter_turn_past_45_degrees() {
    let mut t = Touch::default();
    two(&mut t, 200.0);
    assert!(pair(&mut t, 200.0, 40.0, 1).is_empty(), "40 degrees");
    assert_eq!(
        pair(&mut t, 200.0, 46.0, 2),
        [Rotate(true)],
        "46 degrees, clockwise"
    );
    // Another 45 turn it again; going back is the other way.
    assert!(pair(&mut t, 200.0, 80.0, 3).is_empty());
    assert_eq!(pair(&mut t, 200.0, 92.0, 4), [Rotate(true)]);
    assert_eq!(pair(&mut t, 200.0, 20.0, 5), [Rotate(false)]);
    // Round the half turn, the angle goes from 180 to -180: a small step, no quarter turn.
    let mut t = Touch::default();
    two(&mut t, 200.0);
    pair(&mut t, 200.0, 170.0, 1);
    assert!(pair(&mut t, 200.0, 190.0, 2).is_empty());
    assert!(pair(&mut t, 200.0, 175.0, 3).is_empty());
    // A pinch that stays straight does not turn the view.
    let mut t = Touch::default();
    two(&mut t, 200.0);
    assert_eq!(pair(&mut t, 300.0, 5.0, 1), [Zoom(true)]);
}

#[test]
fn a_second_tap_close_and_soon_is_a_double_click() {
    let tap =
        |t: &mut Touch, id, x, y, ms| run(t, &[at(DOWN, id, x, y, ms), at(UP, id, x, y, ms + 60)]);
    let mut t = Touch::default();
    assert!(tap(&mut t, 1, 100.0, 100.0, 0).contains(&Press(100.0, 100.0)));
    // 300 points of time, 12 points away: a double click, at the second tap.
    let out = tap(&mut t, 2, 110.0, 105.0, 300);
    assert_eq!(
        out,
        [
            Move(110.0, 105.0),
            Move(110.0, 105.0),
            Double(110.0, 105.0),
            Release(110.0, 105.0)
        ]
    );
    // A third tap begins again.
    assert!(tap(&mut t, 3, 110.0, 105.0, 500).contains(&Press(110.0, 105.0)));
    // Too late (400 ms is the limit), too far, with a drag or a long press between.
    let mut t = Touch::default();
    tap(&mut t, 1, 0.0, 0.0, 0);
    assert!(tap(&mut t, 2, 0.0, 0.0, DOUBLE_MS + 1).contains(&Press(0.0, 0.0)));
    let mut t = Touch::default();
    tap(&mut t, 1, 0.0, 0.0, 0);
    assert!(tap(&mut t, 2, 25.0, 0.0, 100).contains(&Press(25.0, 0.0)));
    let mut t = Touch::default();
    tap(&mut t, 1, 0.0, 0.0, 0);
    run(
        &mut t,
        &[
            at(DOWN, 2, 0.0, 0.0, 100),
            at(MOVE, 2, 90.0, 0.0, 110),
            at(UP, 2, 90.0, 0.0, 120),
        ],
    );
    assert!(
        tap(&mut t, 3, 0.0, 0.0, 130).contains(&Press(0.0, 0.0)),
        "a drag between"
    );
    let mut t = Touch::default();
    tap(&mut t, 1, 0.0, 0.0, 0);
    let mut out = run(&mut t, &[at(DOWN, 2, 0.0, 0.0, 100)]);
    t.tick(100 + HOLD_MS, &mut out);
    run(&mut t, &[at(UP, 2, 0.0, 0.0, 700)]);
    assert!(
        tap(&mut t, 3, 0.0, 0.0, 710).contains(&Press(0.0, 0.0)),
        "a long press between"
    );
    // Time that goes backwards is no double click beyond the limit.
    let mut t = Touch::default();
    tap(&mut t, 1, 0.0, 0.0, 1000);
    assert!(tap(&mut t, 2, 0.0, 0.0, 0).contains(&Double(0.0, 0.0)));
}

#[test]
fn a_pen_that_goes_out_of_range_lets_go_where_it_was() {
    let mut t = Touch::default();
    let out = run(
        &mut t,
        &[
            at(DOWN, 1, 10.0, 10.0, 0),
            at(MOVE, 1, 90.0, 40.0, 10),
            at(CANCEL, 1, 0.0, 0.0, 20),
        ],
    );
    assert_eq!(out.last(), Some(&Release(90.0, 40.0)), "not the corner");
    assert!(!t.busy());
}

#[test]
fn only_the_mouse_of_the_touch_screen_is_dropped() {
    assert!(is_touch_mouse(u32::MAX));
    assert!(!is_touch_mouse(0));
    assert!(!is_touch_mouse(1));
}
