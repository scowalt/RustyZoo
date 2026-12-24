use super::*;
use crate::launcher::tests::drawn;
use crate::launcher::{Hit, W, hit, page_hit, place, spots, tests_state};

fn at(done: u64, total: u64) -> Progress {
    Progress { done, total }
}

/// The launcher on the page of an iOS app, a game found or not, with the picker open.
fn browsing(found: bool) -> State {
    let mut state = tests_state(found, [false; 2]);
    state.french = false;
    state.pick = Pick::Open;
    state
}

#[test]
fn a_copy_is_shown_until_its_answer() {
    let mut fonts = Fonts::new();
    let (t0, later) = (Instant::now(), Instant::now() + Duration::from_secs(9));
    let mut state = browsing(false);
    state.trials.note = Some("the last folder was not imported".into());
    let before = drawn(&mut fonts, &state).pixels;
    state.told(Told::Copying(at(0, 0)), t0);
    assert!(state.copying() && state.trials.note.is_none());
    assert_ne!(before, drawn(&mut fonts, &state).pixels);
    // The band of light goes on from the start of the copy, not from its last file.
    state.told(Told::Copying(at(5, 10)), later);
    assert_eq!(state.pick, Pick::Copying(at(5, 10), t0));
    state.told(Told::Answer(Err("no space left".into())), later);
    assert_eq!(state.pick, Pick::Idle);
    assert!(state.trials.note.as_deref().unwrap().contains("no space"));
    // A picker closed: as before the pick.
    let mut state = browsing(false);
    state.told(Told::Answer(Ok(None)), t0);
    assert_eq!((state.pick, state.folder), (Pick::Idle, None));
}

#[test]
fn a_picker_is_heard_until_its_launcher_closes() {
    let inbox = Inbox::default();
    let slot = Arc::downgrade(&inbox);
    assert!(tell(&slot, Told::Copying(at(1, 2))).is_continue());
    assert!(tell(&slot, Told::Answer(Ok(None))).is_continue());
    let last = inbox.lock().unwrap().take();
    assert!(matches!(last, Some(Told::Answer(Ok(None)))), "{last:?}");
    drop(inbox);
    assert!(tell(&slot, Told::Copying(at(2, 2))).is_break());
}

#[test]
fn nothing_that_uses_the_folder_can_be_clicked_during_the_copy() {
    for found in [false, true] {
        let mut state = browsing(found);
        state.pick = Pick::Idle;
        let extra = state.extra();
        let mut there = |hit: Hit| {
            let mut now = |pick| {
                state.pick = pick;
                let [l, t, r, b] = place(hit, 0, extra);
                let clicked = page_hit(&state, (l + r) / 2, (t + b) / 2, extra) == Some(hit);
                let spots = spots(&state, &state.asked(), extra);
                (clicked, spots.iter().any(|s| s.0 == hit))
            };
            let copying = Pick::Copying(at(1, 2), Instant::now());
            (now(Pick::Idle), now(copying))
        };
        assert_eq!(there(Hit::Browse), ((true, true), (false, false)));
        assert_eq!(there(Hit::Trial(0)), ((!found, !found), (false, false)));
        assert_eq!(there(Hit::Settings), ((true, true), (true, true)));
        // A click on Play is refused by `playable`: a copy replaces the folder of the game found.
        assert_eq!(there(Hit::Play).1, (true, false));
        assert!(!state.playable());
        state.pick = Pick::Idle;
        assert_eq!(state.playable(), found);
    }
    // The box that sits where the longer line of the copy goes.
    let [l, t, ..] = place(Hit::Icloud, 0, 0);
    let page = |copying| {
        let shown = super::super::Shown::new(Vec::new(), false, false, false);
        shown.with_icloud(true).with_copying(copying)
    };
    assert_eq!(hit(l + 5, t + 5, &page(false), 0), Some(Hit::Icloud));
    assert_eq!(hit(l + 5, t + 5, &page(true), 0), None);
}

#[test]
fn the_bar_follows_the_bytes_and_is_whole_only_at_the_end() {
    let width = BAR[2] - BAR[0];
    assert_eq!(filled(at(0, 0)), 0);
    assert_eq!(filled(at(0, 10)), 0);
    assert_eq!(filled(at(5, 10)), width / 2);
    assert_eq!(filled(at(999_999_999, 1_000_000_000)), width - 1);
    assert_eq!(filled(at(10, 10)), width);
    // A file that grew since it was counted, and sizes no disk holds.
    assert_eq!(filled(at(11, 10)), width);
    assert_eq!(filled(at(u64::MAX, u64::MAX)), width);
    // Drawn: green up to there, the field's own colour after.
    let mut fb = Framebuffer::new(W as u32, 120);
    paint_copy(
        &mut fb,
        &mut Fonts::new(),
        (at(5, 10), Duration::ZERO),
        false,
    );
    let pixel = |x: i32| {
        let i = (BAR[1] * W + x) as usize * 4;
        [fb.pixels[i], fb.pixels[i + 1], fb.pixels[i + 2]]
    };
    let half = BAR[0] + width / 2;
    assert_eq!((pixel(half - 1), pixel(half)), (FULL, FIELD));
}

#[test]
fn the_bar_moves_while_one_file_is_copied() {
    let mut fonts = Fonts::new();
    let mut shot = |progress, ms| {
        let mut fb = Framebuffer::new(W as u32, 120);
        let since = Duration::from_millis(ms);
        paint_copy(&mut fb, &mut fonts, (progress, since), false);
        fb.pixels
    };
    for progress in [at(0, 0), at(1, 1000), at(500, 1000), at(1000, 1000)] {
        assert_ne!(shot(progress, 600), shot(progress, 700), "{progress:?}");
    }
}

#[test]
fn the_words_of_the_copy_fit() {
    let fonts = Fonts::new();
    for french in [false, true] {
        let words = fonts.body.width(&to_cp1252(text::COPYING.get(french)));
        let amount = text::MEGABYTES.fill(french, &["88888", "88888"]);
        let amount = fonts.body.width(&to_cp1252(&amount));
        assert!(32 + words + 12 <= 364 - amount, "{french}");
        let keep = fonts.body.width(&to_cp1252(text::KEEP_OPEN.get(french)));
        assert!(42 + keep <= W - 24, "{french}");
    }
}
