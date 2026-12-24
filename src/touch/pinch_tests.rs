//! Two fingers: the pan, the pinch and the twist.

use super::tests::{CANCEL, DOWN, MOVE, UP, at, run};
use super::*;
use Gesture::{Pan, Rotate, Scale};

/// Two fingers `gap` points apart at `degrees` (clockwise on the screen) round (500, 500), the
/// first then the second, as a screen reports them. The pans are not what is looked at.
fn pair(t: &mut Touch, gap: f32, degrees: f32, ms: u64) -> Vec<Gesture> {
    let (s, c) = degrees.to_radians().sin_cos();
    let (dx, dy) = (c * gap / 2.0, s * gap / 2.0);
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

/// A map at `view` with two fingers `gap` points apart round (500, 500).
fn two(view: f32, gap: f32) -> Touch {
    let mut t = Touch {
        scale: Some(view),
        ..Touch::default()
    };
    run(
        &mut t,
        &[
            at(DOWN, 1, 500.0 - gap / 2.0, 500.0, 0),
            at(DOWN, 2, 500.0 + gap / 2.0, 500.0, 0),
        ],
    );
    t
}

fn scales(out: &[Gesture]) -> Vec<f32> {
    out.iter()
        .filter_map(|g| match *g {
            Scale { to, .. } => Some(to),
            _ => None,
        })
        .collect()
}

/// The scale the view has after the fingers went to `gap` apart.
fn spread(t: &mut Touch, gap: f32) -> f32 {
    pair(t, gap, 0.0, 1);
    t.scale.unwrap()
}

/// A pinch that has begun: the scale is `view` at 220 points apart, and the fingers are at 222.
fn zooming(view: f32) -> Touch {
    let mut t = two(view, 200.0);
    spread(&mut t, 220.0);
    spread(&mut t, 222.0);
    t
}

/// The fingers go from `from` to `to` points apart, two points a report as a hand does.
fn walk(t: &mut Touch, from: f32, to: f32) -> Vec<f32> {
    let steps = ((to - from).abs() / 4.0).ceil().max(1.0) as u32;
    (1..=steps)
        .flat_map(|step| {
            let gap = from + (to - from) * step as f32 / steps as f32;
            scales(&pair(t, gap, 0.0, u64::from(step)))
        })
        .collect()
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-4
}

#[test]
fn a_two_finger_pan_or_a_change_of_7_percent_never_zooms() {
    let mut t = two(1.0, 100.0);
    for gap in [107.0, 93.5, 100.0, 107.0] {
        assert!(pair(&mut t, gap, 0.0, 1).is_empty(), "gap {gap}");
    }
    // A fast pan along the line of the fingers, either finger first: after the first of the two
    // events the distance seems to have changed by 40 percent.
    for order in [[1, 2], [2, 1]] {
        let mut t = two(1.0, 100.0);
        for step in 1..20 {
            let shift = 40.0 * step as f32;
            for id in order {
                let x = if id == 1 { 450.0 } else { 550.0 } + shift;
                let out = run(&mut t, &[at(MOVE, id, x, 500.0, step)]);
                assert!(scales(&out).is_empty(), "{order:?} step {step}: {out:?}");
                assert!(matches!(out[..], [Pan(..)]), "{out:?}");
            }
        }
    }
    // A third finger that moves is not the second move that agrees with the first.
    let mut t = two(1.0, 100.0);
    run(&mut t, &[at(DOWN, 3, 0.0, 0.0, 0)]);
    let out = run(
        &mut t,
        &[
            at(MOVE, 1, 420.0, 500.0, 1),
            at(MOVE, 3, 10.0, 10.0, 1),
            // The same position again is no second move either.
            at(MOVE, 1, 420.0, 500.0, 2),
            at(MOVE, 2, 520.0, 500.0, 2),
        ],
    );
    assert!(scales(&out).is_empty(), "{out:?}");
}

#[test]
fn past_8_percent_the_zoom_begins_without_a_jump_and_follows_the_distance() {
    let mut t = two(1.0, 200.0);
    assert!(pair(&mut t, 214.0, 0.0, 1).is_empty(), "7 percent");
    assert!(pair(&mut t, 217.0, 0.0, 2).is_empty(), "one move past 8");
    let out = pair(&mut t, 220.0, 0.0, 3);
    // The reference is where the two moves agreed, so the first step is one finger's move.
    let [first] = scales(&out)[..] else {
        panic!("{out:?}");
    };
    assert!(first > 1.0 && first < 1.02, "{first}");
    assert!(close(spread(&mut t, 325.5), 1.5));
    assert!(close(spread(&mut t, 271.25), 1.25));
    assert!(close(spread(&mut t, 162.75), 0.75));
    let out = pair(&mut t, 217.0, 0.0, 4);
    let Some(&Scale { at: about, .. }) = out.last() else {
        panic!("{out:?}");
    };
    assert_eq!(about, (500.0, 500.0), "the point between the fingers");
    // Pinching in from the start, and a view that begins between two levels.
    let mut t = two(1.3, 200.0);
    spread(&mut t, 185.0);
    spread(&mut t, 184.0);
    assert!(close(spread(&mut t, 148.0), 1.3 * 148.0 / 185.0));
    // One finger held still, the other moving.
    let mut t = two(1.0, 200.0);
    let out = run(
        &mut t,
        &[
            at(MOVE, 2, 620.0, 500.0, 1),
            at(MOVE, 2, 622.0, 500.0, 2),
            at(MOVE, 2, 644.0, 500.0, 3),
        ],
    );
    assert!(
        close(*scales(&out).last().unwrap(), 244.0 / 220.0),
        "{out:?}"
    );
}

#[test]
fn a_move_pans_first_and_then_scales_about_the_new_middle() {
    let mut t = zooming(1.0);
    let out = run(&mut t, &[at(MOVE, 1, 369.0, 510.0, 2)]);
    let dist = (611.0f32 - 369.0).hypot(10.0);
    assert_eq!(
        out,
        [
            Pan(10.0, -5.0),
            Scale {
                at: (490.0, 505.0),
                to: dist / 220.0
            }
        ]
    );
}

#[test]
fn past_a_limit_the_scale_stops_and_turning_back_acts_at_once() {
    for (far, back, limit) in [(900.0, 850.0, MAX_SCALE), (60.0, 66.0, MIN_SCALE)] {
        let mut t = zooming(1.0);
        walk(&mut t, 222.0, far);
        assert!(close(t.scale.unwrap(), limit), "{limit}");
        walk(&mut t, far, back);
        let now = t.scale.unwrap();
        let want = limit * back / far;
        assert!((now / want - 1.0).abs() < 0.035, "{limit}: {now} {want}");
    }
}

#[test]
fn a_scale_that_the_game_does_not_take_is_not_counted() {
    // A game that stops at normal size, whatever the fingers ask.
    let mut t = zooming(0.8);
    for step in 0..40 {
        pair(&mut t, 222.0 + 4.0 * step as f32, 0.0, step);
        t.scale = t.scale.map(|asked| asked.min(1.0));
    }
    assert_eq!(t.scale, Some(1.0));
    // Turning back acts at once, from what the map shows.
    let now = spread(&mut t, 340.0);
    assert!(now < 0.92 && now > 0.88, "{now}");
}

#[test]
fn a_pan_at_a_limit_leaves_the_scale_there() {
    for order in [[1, 2], [2, 1]] {
        let mut t = zooming(1.0);
        walk(&mut t, 222.0, 1000.0);
        for step in 1..10 {
            for id in order {
                let x = if id == 1 { 0.0 } else { 1000.0 } + 30.0 * step as f32;
                run(&mut t, &[at(MOVE, id, x, 500.0, step)]);
            }
            assert_eq!(t.scale, Some(MAX_SCALE), "{order:?} step {step}");
        }
    }
}

#[test]
fn a_view_at_an_outer_level_keeps_it_while_the_fingers_push_past() {
    for (view, far, back) in [(2.0, 400.0, 380.0), (0.5, 100.0, 108.0)] {
        let mut t = two(view, 200.0);
        let out = walk(&mut t, 200.0, far);
        assert!(out.is_empty(), "{view}: {out:?}");
        walk(&mut t, far, back);
        let now = t.scale.unwrap();
        let want = view * back / far;
        assert!((now / want - 1.0).abs() < 0.025, "{view}: {now} {want}");
    }
}

/// Lifts the first finger at `ms` and runs the clock until nothing moves; the scales on the way.
fn lift_and_watch(t: &mut Touch, ms: u64) -> Vec<f32> {
    let mut out = run(t, &[at(UP, 1, 0.0, 0.0, ms)]);
    for step in 1..30 {
        t.tick(ms + step * 8, &mut out);
    }
    assert!(!t.coasting(), "the glide is over");
    assert!(out.iter().all(|g| matches!(
        *g,
        Scale { at, .. } if at == (500.0, 500.0)
    )));
    scales(&out)
}

#[test]
fn a_lift_near_a_level_glides_there_and_one_far_from_it_stays() {
    for (view, gap, level) in [
        (1.0, 228.8, 1.0),
        (1.0, 211.2, 1.0),
        (1.0, 418.0, 2.0),
        (1.0, 114.4, 0.5),
    ] {
        let mut t = zooming(view);
        let left = spread(&mut t, gap);
        assert!(!t.coasting());
        let steps = lift_and_watch(&mut t, 100);
        assert_eq!(steps.last(), Some(&level), "from {left}");
        assert!(steps.len() > 5, "a glide, not a jump: {steps:?}");
        let mut before = left;
        for now in steps {
            assert!((level - now).abs() <= (level - before).abs(), "{left}");
            before = now;
        }
        // The other finger lifts later: nothing more happens.
        assert!(run(&mut t, &[at(UP, 2, 0.0, 0.0, 400)]).is_empty());
    }
    // The glide takes its time.
    let mut t = zooming(1.0);
    spread(&mut t, 228.8);
    let mut out = run(
        &mut t,
        &[at(UP, 1, 0.0, 0.0, 100), at(UP, 2, 0.0, 0.0, 108)],
    );
    t.tick(100 + SETTLE_MS - 1, &mut out);
    assert!(t.coasting());
    t.tick(100 + SETTLE_MS, &mut out);
    assert!(!t.coasting());
    assert_eq!(scales(&out).last(), Some(&1.0));
    // Far from a level, or on one already, the map stays.
    for gap in [286.0, 176.0, 220.0] {
        let mut t = zooming(1.0);
        spread(&mut t, gap);
        assert!(lift_and_watch(&mut t, 100).is_empty(), "gap {gap}");
    }
}

#[test]
fn a_new_finger_or_a_cancel_ends_on_the_level_at_once() {
    let gliding = || {
        let mut t = zooming(1.0);
        spread(&mut t, 228.8);
        run(&mut t, &[at(UP, 1, 0.0, 0.0, 100)]);
        assert!(t.coasting());
        t
    };
    let ended = |t: &Touch, out: &[Gesture]| {
        assert_eq!(scales(out), [1.0], "{out:?}");
        assert!(!t.coasting());
    };
    // A finger that lands, the other still down or gone.
    let mut t = gliding();
    let out = run(&mut t, &[at(DOWN, 3, 9.0, 9.0, 110)]);
    ended(&t, &out);
    let mut t = gliding();
    run(&mut t, &[at(UP, 2, 0.0, 0.0, 105)]);
    let out = run(&mut t, &[at(DOWN, 3, 9.0, 9.0, 110)]);
    ended(&t, &out);
    // The system takes the finger that is left, or the pencil lands.
    let mut t = gliding();
    let out = run(&mut t, &[at(CANCEL, 2, 0.0, 0.0, 110)]);
    ended(&t, &out);
    let mut t = gliding();
    run(&mut t, &[at(UP, 2, 0.0, 0.0, 105)]);
    let mut out = Vec::new();
    t.cancel(&mut out);
    ended(&t, &out);
    // A cancel of the pinch itself does not glide.
    let mut t = zooming(1.0);
    spread(&mut t, 228.8);
    let out = run(&mut t, &[at(CANCEL, 1, 0.0, 0.0, 100)]);
    ended(&t, &out);
    let mut t = zooming(1.0);
    spread(&mut t, 228.8);
    let mut out = Vec::new();
    t.cancel(&mut out);
    ended(&t, &out);
    // Far from a level, a cancel leaves the map where it is.
    let mut t = zooming(1.0);
    spread(&mut t, 286.0);
    let mut out = Vec::new();
    t.cancel(&mut out);
    assert!(out.is_empty() && !t.coasting(), "{out:?}");
}

#[test]
fn a_finger_that_stops_the_glide_to_a_level_clicks_nothing_on_the_map() {
    for (target, clicks) in [
        (Target::Map, false),
        (Target::Tool, false),
        (Target::Panel, true),
    ] {
        let mut t = zooming(1.0);
        spread(&mut t, 228.8);
        run(
            &mut t,
            &[at(UP, 1, 0.0, 0.0, 100), at(UP, 2, 0.0, 0.0, 105)],
        );
        assert!(t.coasting());
        run(&mut t, &[at(DOWN, 3, 9.0, 9.0, 110)]);
        t.target = target;
        let out = run(&mut t, &[at(UP, 3, 9.0, 9.0, 150)]);
        assert_eq!(
            out.contains(&Gesture::Press(9.0, 9.0)),
            clicks,
            "{target:?}"
        );
    }
}

#[test]
fn a_twist_turns_the_view_a_quarter_turn_past_45_degrees_and_zooms_nothing() {
    let mut t = two(1.0, 200.0);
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
    let mut t = two(1.0, 200.0);
    pair(&mut t, 200.0, 170.0, 1);
    assert!(pair(&mut t, 200.0, 190.0, 2).is_empty());
    assert!(pair(&mut t, 200.0, 175.0, 3).is_empty());
    // A pinch that stays straight does not turn the view.
    let mut t = two(1.0, 200.0);
    let out = [pair(&mut t, 300.0, 5.0, 1), pair(&mut t, 320.0, 5.0, 2)].concat();
    assert!(!out.is_empty() && out.iter().all(|g| matches!(g, Scale { .. })));
}

#[test]
fn without_a_map_nothing_zooms() {
    let mut t = two(1.0, 200.0);
    t.scale = None;
    for gap in [300.0, 400.0, 100.0] {
        assert!(pair(&mut t, gap, 0.0, 1).is_empty(), "gap {gap}");
    }
    let out = run(&mut t, &[at(UP, 1, 0.0, 0.0, 2)]);
    assert!(out.is_empty() && !t.coasting());
}

#[test]
fn fingers_on_one_point_zoom_nothing_until_they_part() {
    let mut t = two(1.0, 0.0);
    assert!(pair(&mut t, 0.0, 0.0, 1).is_empty());
    assert!(pair(&mut t, 0.0, 90.0, 2).is_empty());
    assert!(pair(&mut t, 100.0, 0.0, 3).is_empty(), "they part here");
    assert!(pair(&mut t, 104.0, 0.0, 4).is_empty());
    pair(&mut t, 120.0, 0.0, 5);
    assert!(spread(&mut t, 150.0) > 1.2);
}

#[test]
fn wild_positions_keep_the_scale_inside_the_limits() {
    let wild = [f32::NAN, f32::INFINITY, f32::MAX, -f32::MAX, 1e30, 0.0, 7.0];
    for gap in [0.0, 200.0] {
        let mut t = two(1.0, gap);
        let mut out = Vec::new();
        for (step, x) in wild.iter().cycle().take(200).enumerate() {
            let id = 1 + (step / 3) as u64 % 2;
            let y = wild[step % 5];
            t.note(at(MOVE, id, *x, y, step as u64), &mut out);
        }
        t.note(at(UP, 1, 0.0, 0.0, 300), &mut out);
        t.tick(1000, &mut out);
        assert!(
            scales(&out)
                .iter()
                .all(|s| (0.5..=2.0).contains(s) && s.is_finite()),
            "{out:?}"
        );
    }
}

#[test]
fn when_three_fingers_become_two_the_new_pair_goes_on_without_a_jump() {
    let mut t = zooming(1.0);
    let now = spread(&mut t, 330.0);
    run(&mut t, &[at(DOWN, 3, 900.0, 500.0, 2)]);
    let out = run(&mut t, &[at(UP, 1, 0.0, 0.0, 3)]);
    assert!(out.is_empty(), "{out:?}");
    // The pair is now the second finger at 665 and the third at 900.
    let out = run(&mut t, &[at(MOVE, 3, 947.0, 500.0, 4)]);
    assert!(close(*scales(&out).last().unwrap(), now * 282.0 / 235.0));
    // Before a zoom began, the new pair starts over.
    let mut t = two(1.0, 200.0);
    run(
        &mut t,
        &[at(DOWN, 3, 1000.0, 500.0, 2), at(UP, 1, 0.0, 0.0, 3)],
    );
    let out = run(
        &mut t,
        &[at(MOVE, 3, 1001.0, 500.0, 4), at(MOVE, 3, 1002.0, 500.0, 5)],
    );
    assert!(scales(&out).is_empty(), "{out:?}");
}

#[test]
fn a_real_hand_lands_spreads_and_lifts_one_finger_at_a_time() {
    let mut t = Touch {
        scale: Some(1.0),
        target: Target::Map,
        ..Touch::default()
    };
    let mut out = run(
        &mut t,
        &[
            at(DOWN, 1, 450.0, 500.0, 0),
            at(MOVE, 1, 446.0, 500.0, 8),
            at(DOWN, 2, 550.0, 500.0, 20),
        ],
    );
    // Both part by 3 points a report, 8 ms apart, the second finger 3 ms after the first.
    for step in 1..=40 {
        let (ms, gone) = (20 + 8 * step, step as f32);
        out.extend(run(
            &mut t,
            &[
                at(MOVE, 1, 446.0 - gone, 500.0, ms),
                at(MOVE, 2, 550.0 + gone, 500.0, ms + 3),
            ],
        ));
    }
    let steps = scales(&out);
    assert!(steps.windows(2).all(|w| w[0] < w[1]), "{steps:?}");
    assert!(steps[0] < 1.04, "no jump as it begins: {steps:?}");
    let left = *steps.last().unwrap();
    assert!(left > 1.5 && left < 2.0, "{left}");
    // The last report of each finger repeats its position.
    let end = run(
        &mut t,
        &[
            at(MOVE, 1, 406.0, 500.0, 350),
            at(UP, 1, 406.0, 500.0, 351),
            at(MOVE, 2, 590.0, 500.0, 356),
            at(UP, 2, 590.0, 500.0, 357),
        ],
    );
    assert!(end.is_empty() && !t.coasting() && !t.busy(), "{end:?}");
}
