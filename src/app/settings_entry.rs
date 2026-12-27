//! The "RustyZoo settings" entry (not in the original): a button under Exit in the main menu and
//! under Exit Game in the options window, in the game's own style. It ends the game, after the
//! question about saving, and asks the shell to show the launcher again, which holds the settings
//! of RustyZoo (game folder, game version, the start window, updates, statistics and reports).

use super::*;

/// The label of the entry and its tooltip, in English and French; the options window's button is
/// only 119 pixels wide, so its label is shorter.
pub(super) const TEXT: (&str, &str) = ("RustyZoo Settings", "Réglages RustyZoo");
pub(super) const GAME_TEXT: (&str, &str) = ("RustyZoo", "RustyZoo");
const TIP: (&str, &str) = (
    "Game folder, game version, updates and reports",
    "Dossier du jeu, version du jeu, mises à jour et rapports",
);
/// How far below Exit it sits in the main menu (the distance between Credits and Exit), and below
/// the button above it in the options window.
const MENU_STEP: i32 = 40;
/// The step of the two rows under Exit when the recovery button is there too (one button high,
/// plus a pixel): both stay inside an 800 x 600 menu, whose Exit row ends at 548.
pub(super) const TIGHT_STEP: i32 = 24;

impl App<'_> {
    /// Adds the entry to the main menu or to the options window (once each): under Exit (the
    /// recovery button goes under it) or under the enhanced profile's report button. The web page
    /// has no launcher: no entry.
    pub(super) fn settings_entry(&mut self) {
        if cfg!(target_os = "emscripten") {
            return;
        }
        let (id, above, step) = if self.game.is_none() {
            (SETTINGS_MENU_BUTTON, &[menu::EXIT][..], MENU_STEP)
        } else {
            (
                SETTINGS_GAME_BUTTON,
                &[REPORT_BUTTON, EXIT_BUTTON][..],
                options::FILE_STEP,
            )
        };
        let Some(ui) = self.ui.as_mut().filter(|ui| ui.text(id).is_none()) else {
            return;
        };
        let above = above.iter().copied().find(|&b| ui.text(b).is_some());
        let fr = crate::bugreport::french(self.renderer.vfs().root());
        let words = if self.game.is_none() { TEXT } else { GAME_TEXT };
        let text = to_cp1252(if fr { words.1 } else { words.0 });
        let size = (self.frame.width as i32, self.frame.height as i32);
        if let Some(above) = above
            && ui.add_button_below(above, id, &text, step)
        {
            ui.set_tip(id, (if fr { TIP.1 } else { TIP.0 }).to_string());
            ui.resize(size.0, size.1);
            // The label holds on one line in any language, the original buttons stay where they are.
            if ui.widen_to_text(id) {
                ui.resize(size.0, size.1);
            }
        }
    }

    /// Moves the entry of the main menu up to [`TIGHT_STEP`] below Exit, for the recovery button
    /// that goes under it. Whether the entry is there.
    pub(super) fn tighten_settings_entry(&mut self) -> bool {
        let Some(ui) = &mut self.ui else { return false };
        let Some(i) = ui.tree.find(SETTINGS_MENU_BUTTON) else {
            return false;
        };
        ui.tree.elements[i].y = crate::ui::layout::Pos::Num(TIGHT_STEP);
        true
    }

    /// Whether the entry was used since the last look, once: the shell shows the launcher.
    pub fn take_settings_request(&mut self) -> bool {
        std::mem::take(&mut self.settings_wanted)
    }
}
