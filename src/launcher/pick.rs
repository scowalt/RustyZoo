//! The pick of the game folder: from the Browse button, through the picker of the system, to its
//! answer. On iOS the files of the folder picked are copied into the app first, which takes from a
//! moment to minutes (they may still have to come from iCloud): the folder field fills as a bar
//! meanwhile, and nothing that would use the folder can be clicked.

use std::ops::ControlFlow;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use rustyzoo::Framebuffer;
use rustyzoo::install::Progress;
use rustyzoo::text::{Justify, to_cp1252};

use super::draw::blend;
use super::{FIELD, Fonts, GREY, Hit, INK, LEAF, Rgb, SAND, Shown, State};
use super::{bevel, button, fit, line, place, text, write};

/// What a picker says to the launcher, from another thread.
#[derive(Debug)]
pub(crate) enum Told {
    /// The files of the folder picked are being copied (iOS).
    #[cfg_attr(not(target_os = "ios"), allow(dead_code))]
    Copying(Progress),
    /// The folder to use, none when the picker was closed, or why a pick failed.
    Answer(Result<Option<PathBuf>, String>),
}

/// Where a launcher finds the last thing its picker said.
pub(super) type Inbox = Arc<Mutex<Option<Told>>>;

/// The inbox of the launcher that opened a picker, as long as that launcher is there.
pub(crate) type Slot = Weak<Mutex<Option<Told>>>;

/// Says `told` to the launcher of `slot`; breaks once it is closed (Cancel, when it was opened from
/// the game), which ends a copy: nobody waits for it, and the game may be running again.
pub(crate) fn tell(slot: &Slot, told: Told) -> ControlFlow<()> {
    let Some(inbox) = slot.upgrade() else {
        return ControlFlow::Break(());
    };
    if let Ok(mut inbox) = inbox.lock() {
        *inbox = Some(told);
    }
    ControlFlow::Continue(())
}

/// Where the pick of a folder is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Pick {
    #[default]
    Idle,
    /// The picker is open.
    Open,
    /// The files are being copied, since the moment kept here.
    Copying(Progress, Instant),
}

impl State {
    /// Whether the files of a folder picked are being copied.
    pub(super) fn copying(&self) -> bool {
        matches!(self.pick, Pick::Copying(..))
    }

    /// Takes in what the picker said at the moment `now`.
    pub(super) fn told(&mut self, told: Told, now: Instant) {
        self.pick = match (told, self.pick) {
            (Told::Copying(progress), Pick::Copying(_, since)) => Pick::Copying(progress, since),
            (Told::Copying(progress), _) => {
                // The failure of an earlier pick is no longer news.
                self.trials.note = None;
                Pick::Copying(progress, now)
            }
            (Told::Answer(answer), _) => {
                self.pick_done(answer);
                Pick::Idle
            }
        };
    }
}

/// The inside of the folder field, `[left, top, right, bottom]`, right and bottom excluded.
const BAR: [i32; 4] = [26, 88, 369, 107];
/// The part of the bar already copied.
const FULL: Rgb = [176, 212, 146];
/// How wide the band of light is that runs along the bar, and how long it takes: it shows that the
/// copy goes on while one large file holds the bar still.
const BAND: i32 = 60;
const LAP: Duration = Duration::from_millis(1800);

/// How far the bar goes, in pixels: whole only once everything is copied.
fn filled(Progress { done, total }: Progress) -> i32 {
    let width = (BAR[2] - BAR[0]) as u64;
    (u128::from(done.min(total)) * u128::from(width) / u128::from(total.max(1))) as i32
}

/// Draws the folder field, with the folder or how far its copy is, and the Browse button, grey
/// while `shown` does not have it.
pub(super) fn paint(fb: &mut Framebuffer, fonts: &mut Fonts, state: &State, shown: &Shown) {
    bevel(fb, [24, 86, 370, 108], [FIELD, SAND[2], SAND[1]], 2);
    if let Pick::Copying(progress, since) = state.pick {
        paint_copy(fb, fonts, (progress, since.elapsed()), state.french);
    } else {
        let folder = fit(&fonts.body, &state.folder_text(), 330);
        let at = (&mut fonts.body, 32, 370, 97);
        write(fb, at, &folder, INK, Justify::Left);
    }
    let extra = state.extra();
    let (colours, ink) = if shown.shows(Hit::Browse, extra) {
        (SAND, INK)
    } else {
        (GREY, [210, 210, 195])
    };
    let label = to_cp1252(text::BROWSE.get(state.french));
    let at = place(Hit::Browse, shown.len(), extra);
    let look = state.pointer.look(Hit::Browse);
    button(fb, &mut fonts.bold, at, &label, colours, ink, look);
}

/// Draws the copy in the folder field, `since` its start: a bar, the words, and how much is copied
/// once the files are counted.
fn paint_copy(
    fb: &mut Framebuffer,
    fonts: &mut Fonts,
    (progress, since): (Progress, Duration),
    french: bool,
) {
    let [l, t, r, b] = BAR;
    let full = l + filled(progress);
    let lap = (since.as_millis() % LAP.as_millis()) as i32;
    let band = l - BAND + (r - l + BAND) * lap / LAP.as_millis() as i32;
    for x in l..r {
        let ground = if x < full { FULL } else { FIELD };
        // Strongest in the middle of the band, nothing at its edges.
        let light = (BAND / 2 - (x - band - BAND / 2).abs()).max(0) * 6 / (BAND / 2);
        line(fb, (x, t), (x, b - 1), blend(ground, LEAF[1], light));
    }
    let mid = (t + b) / 2;
    let words = to_cp1252(text::COPYING.get(french));
    write(
        fb,
        (&mut fonts.body, 32, r, mid),
        &words,
        INK,
        Justify::Left,
    );
    if progress.total > 0 {
        let mb = |bytes: u64| bytes.div_ceil(1 << 20).to_string();
        let amount = text::MEGABYTES.fill(french, &[&mb(progress.done), &mb(progress.total)]);
        write(
            fb,
            (&mut fonts.body, l, 364, mid),
            &to_cp1252(&amount),
            INK,
            Justify::Right,
        );
    }
}

#[cfg(test)]
mod tests;
