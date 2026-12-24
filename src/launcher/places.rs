//! Where things are in the launcher: the height of the window, the places of the buttons and
//! boxes of each page, what a click lands on, and what a gamepad's focus can land on.

use super::*;

/// What the main page shows: the numbers of the questions asked, in order, and whether the update
/// box, the trial buttons and the "Report a bug" button are there. The click, the focus and the paint all ask [`shows`].
///
/// [`shows`]: Shown::shows
pub(super) struct Shown {
    asked: Vec<usize>,
    updates: bool,
    trials: bool,
    report: bool,
    /// Quit is there: not on iOS, where an app has no way to quit.
    quit: bool,
    /// iCloud is on: its box is there, beside the line of a game found.
    icloud: bool,
    /// The "Game Center" box is there: an Apple store build.
    game_center: bool,
    /// The files of a folder picked are being copied: nothing that picks another is there.
    copying: bool,
    /// Opened from the game: Cancel and the trial buttons are there, whatever the platform and
    /// the folder.
    back: bool,
}

impl std::ops::Deref for Shown {
    type Target = [usize];
    fn deref(&self) -> &[usize] {
        &self.asked
    }
}

impl Shown {
    pub(super) fn new(asked: Vec<usize>, updates: bool, trials: bool, report: bool) -> Self {
        Self {
            asked,
            updates,
            trials,
            report,
            quit: !cfg!(target_os = "ios"),
            icloud: false,
            game_center: false,
            copying: false,
            back: false,
        }
    }

    /// The page opened from the game (`back`) or not.
    pub(super) fn with_back(self, back: bool) -> Self {
        Self { back, ..self }
    }

    /// The page with the iCloud box there or not.
    pub(super) fn with_icloud(self, icloud: bool) -> Self {
        Self { icloud, ..self }
    }

    /// The page with the "Game Center" box there or not.
    pub(super) fn with_game_center(self, game_center: bool) -> Self {
        Self {
            game_center,
            ..self
        }
    }

    /// The page while the files of a folder picked are being copied or not.
    pub(super) fn with_copying(self, copying: bool) -> Self {
        Self { copying, ..self }
    }

    /// The page as an iOS app shows it.
    #[cfg(test)]
    pub(super) fn on_ios(self) -> Self {
        Self {
            quit: false,
            ..self
        }
    }

    /// The page with the questions `asked`, the update box and the trial buttons there.
    #[cfg(test)]
    pub(super) fn of<const N: usize>(asked: [usize; N]) -> Self {
        Self::new(asked.to_vec(), true, true, true)
    }

    /// Whether the place `hit` is on the page, with `extra` pixels for the trial buttons.
    pub(super) fn shows(&self, hit: Hit, extra: i32) -> bool {
        match hit {
            Hit::Answer(slot, _) => slot < self.len(),
            Hit::Privacy => !self.is_empty(),
            Hit::Browse => !self.copying,
            Hit::Trial(_) => !self.copying && (self.trials || self.back) && extra != 0,
            Hit::Updates => self.updates,
            Hit::Report => self.report,
            Hit::Quit => self.quit || self.back,
            Hit::Icloud => self.icloud && !self.trials && !self.copying,
            Hit::GameCenter => self.game_center,
            _ => true,
        }
    }
}

/// The height of the drawing with `n` questions and `extra` pixels for the trial buttons.
pub(super) fn height(n: usize, extra: i32) -> i32 {
    H - ROW * (2 - n.min(2) as i32) + extra + PROFILE_ROW
}

/// Where `hit` is with `n` questions: the things under them move up when fewer are asked, and
/// down by `extra` pixels when the trial buttons take a row.
pub(super) fn place(hit: Hit, n: usize, extra: i32) -> [i32; 4] {
    let [l, t, r, b] = PLACES
        .iter()
        .find(|(h, _)| *h == hit)
        .map_or([0; 4], |p| p.1);
    let up = if matches!(
        hit,
        Hit::Privacy
            | Hit::GameCenter
            | Hit::Quit
            | Hit::Play
            | Hit::Updates
            | Hit::Show
            | Hit::Streamer
    ) {
        H - height(n, extra)
    } else {
        match hit {
            Hit::Answer(..) => -extra - PROFILE_ROW,
            Hit::Edition(_) => -extra,
            _ => 0,
        }
    };
    [l, t - up, r, b - up]
}

/// What a click at (`x`, `y`) lands on when `shown` is shown, with `extra` pixels for the trial
/// buttons (none: they are not there).
pub(super) fn hit(x: i32, y: i32, shown: &Shown, extra: i32) -> Option<Hit> {
    PLACES.iter().find_map(|&(h, _)| {
        let [l, t, r, b] = place(h, shown.len(), extra);
        let inside = (l..=r).contains(&x) && (t..=b).contains(&y);
        if !inside || !shown.shows(h, extra) {
            return None;
        }
        Some(match h {
            Hit::Answer(slot, yes) => Hit::Answer(shown[slot], yes),
            _ => h,
        })
    })
}

/// Where the three choices of the update page are, and the box on it, with `n` questions and
/// `extra` pixels of trial row.
pub(super) fn update_places(n: usize, extra: i32) -> [(Hit, [i32; 4]); 4] {
    let [_, top, _, bottom] = place(Hit::Quit, n, extra);
    [
        (Hit::Skip, [24, top, 164, bottom]),
        (Hit::Later, [W - 270, top, W - 155, bottom]),
        (Hit::Install, place(Hit::Play, n, extra)),
        (Hit::Updates, [24, top - 20, 214, top - 8]),
    ]
}

/// What a click at (`x`, `y`) lands on in the Changelog page.
pub(super) fn log_hit(x: i32, y: i32, n: usize, extra: i32) -> Option<Hit> {
    let [l, t, r, b] = place(Hit::Quit, n, extra);
    ((l..=r).contains(&x) && (t..=b).contains(&y)).then_some(Hit::Back)
}

/// What a click at (`x`, `y`) lands on in the update page.
pub(super) fn update_hit(x: i32, y: i32, n: usize, extra: i32) -> Option<Hit> {
    update_places(n, extra)
        .into_iter()
        .find_map(|(h, [l, t, r, b])| ((l..=r).contains(&x) && (t..=b).contains(&y)).then_some(h))
}

/// What a click at (`x`, `y`) lands on in the page shown.
pub(super) fn page_hit(state: &State, x: i32, y: i32, extra: i32) -> Option<Hit> {
    let shown = state.asked();
    let n = shown.len();
    if state.offer.is_some() {
        update_hit(x, y, n, extra)
    } else if state.log.is_some() {
        log_hit(x, y, n, extra)
    } else if let Some(page) = &state.settings {
        page.hit(x, y, n, extra)
    } else if state.trials.license.is_some() {
        trial::hit(x, y, n, extra)
    } else {
        hit(x, y, &shown, extra)
    }
}

/// What the focus of a gamepad can land on in the page shown, with `shown` the main page and
/// `extra` the pixels of trial row. A click lands on the same places, but for Play, which is drawn
/// grey and not focused while the game cannot start.
pub(super) fn spots(state: &State, shown: &Shown, extra: i32) -> Vec<(Hit, [i32; 4])> {
    let n = shown.len();
    if state.offer.is_some() {
        let all = update_places(n, extra).into_iter();
        return all
            .filter(|p| p.0 != Hit::Updates || state.updates.is_some())
            .collect();
    }
    if state.log.is_some() {
        return vec![(Hit::Back, place(Hit::Quit, n, extra))];
    }
    if let Some(page) = &state.settings {
        return page.places(n, extra);
    }
    if state.trials.license.is_some() {
        return vec![
            (Hit::Decline, place(Hit::Quit, n, extra)),
            (Hit::Accept, place(Hit::Play, n, extra)),
        ];
    }
    PLACES
        .iter()
        .filter(|&&(h, _)| shown.shows(h, extra) && (h != Hit::Play || state.playable()))
        .map(|&(h, _)| {
            let at = place(h, n, extra);
            match h {
                Hit::Answer(slot, yes) => (Hit::Answer(shown[slot], yes), at),
                _ => (h, at),
            }
        })
        .collect()
}
