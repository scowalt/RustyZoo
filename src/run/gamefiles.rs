//! Which game files a log was made with. The simulation draws from what is installed (a new guest's
//! favourite is one of the installed species), so a log replays the same only with the same files.

use rustyzoo::install::needed;
use rustyzoo::vfs::Vfs;

/// What the line of a log starts with. A log's `startup` lines are skipped by every reader of logs,
/// also by the versions before this line.
const LINE: &str = "startup files ";

/// The files with rules and layouts. The settings (`.ini`) differ from player to player and stay out,
/// as do the pictures and their lists (`.ani`), which are slow to read.
const READ: [&str; 7] = [".ai", ".cfg", ".lyt", ".scn", ".uca", ".ucb", ".ucs"];

/// Whether the file `name` counts: those of [`READ`] and the maps. The original keeps the player's
/// saved games in the game folder, so a `.zoo` file elsewhere is no game file, and neither is what an
/// import of the folder leaves out, or a `._NAME` file, which macOS adds on some drives.
fn counts(name: &str) -> bool {
    let hidden = name.rsplit('/').next().is_some_and(|n| n.starts_with("._"));
    let map = name.starts_with("maps/") && name.ends_with(".zoo");
    !hidden && needed(name) && (map || READ.iter().any(|end| name.ends_with(end)))
}

/// The line of a log that tells the game files of `vfs`: a hash (FNV-1a) over the name and the
/// content of each of these files, of the copy that the game reads.
pub(crate) fn line(vfs: &Vfs) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    let mut add = |bytes: &[u8]| {
        for part in [&(bytes.len() as u64).to_le_bytes()[..], bytes] {
            for &b in part {
                hash = (hash ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
            }
        }
    };
    for name in vfs.list(None) {
        if counts(&name) {
            add(name.as_bytes());
            add(&vfs.read(&name).unwrap_or_default());
        }
    }
    format!("{LINE}{hash:016x}")
}

/// Warns when `log` was made with other game files than those of `vfs`.
pub(crate) fn check(log: &str, vfs: &Vfs) {
    if told(log).is_some_and(|told| told != line(vfs)) {
        eprintln!(
            "rustyzoo: warning: the log was made with other game files (add-ons, mods or another \
             edition): the replay can differ from it"
        );
    }
}

/// The [`line`] that `log` tells. A log from a version before it has none.
fn told(log: &str) -> Option<&str> {
    log.lines().find(|l| l.starts_with(LINE)).map(str::trim_end)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// A game folder with these files, removed at the end.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str, files: &[(&str, &str)]) -> Folder {
            let dir = std::env::temp_dir().join(format!("rustyzoo-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            for (file, text) in files {
                let path = dir.join(file);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, text).unwrap();
            }
            Folder(dir)
        }

        fn line(&self) -> String {
            line(&Vfs::open(&self.0).unwrap_or_else(|e| panic!("{e}")))
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const INI: (&str, &str) = ("zoo.ini", "[resource]\npath=./updates;.\n");
    const LION: (&str, &str) = ("animals/lion.ai", "cNameID=5000");

    #[test]
    fn a_log_made_with_an_add_on_differs_and_one_made_with_the_same_files_does_not() {
        let plain = Folder::new("files-plain", &[INI, LION]).line();
        let same = Folder::new("files-same", &[INI, LION]).line();
        let bongo = ("updates/animals/bongo.ai", "cNameID=5001");
        let added = Folder::new("files-added", &[INI, LION, bongo]).line();
        // The add-on's copy of a file wins over the game's own, so the content counts as well.
        let lion = ("updates/animals/lion.ai", "cNameID=5002");
        let changed = Folder::new("files-changed", &[INI, LION, lion]).line();

        let map = ("updates/maps/med_kids.zoo", "map");
        let mapped = Folder::new("files-map", &[INI, LION, map]).line();

        let log = format!("size 64x48\nprofile faithful\n{plain}\npass 0 t=0 draw -\n");
        assert_eq!(told(&log), Some(&same[..]));
        assert_ne!(told(&log), Some(&added[..]));
        assert_ne!(told(&log), Some(&changed[..]));
        assert_ne!(told(&log), Some(&mapped[..]));
        // A log read on Windows can have its line ends changed.
        assert_eq!(told(&log.replace('\n', "\r\n")), Some(&same[..]));
    }

    #[test]
    fn settings_saved_games_and_loose_programs_are_no_other_game_files() {
        let plain = Folder::new("files-base", &[INI, LION]).line();
        let ini = (
            INI.0,
            "[resource]\npath=./updates;.\n[user]\nfullscreen=1\n",
        );
        let more = [
            ini,
            LION,
            ("dw.exe", "x"),
            ("bflogo.wmv", "x"),
            ("directx/setup.cfg", "x"),
            ("Saved Games/my zoo.zoo", "x"),
            ("My saves/my zoo.zoo", "x"),
            ("maps/._med_kids.zoo", "x"),
            ("animals/._lion.ai", "x"),
        ];
        assert_eq!(Folder::new("files-more", &more).line(), plain);
    }

    #[test]
    fn a_log_without_the_line_tells_nothing_and_the_line_is_no_error_to_a_replay() {
        let here = Folder::new("files-old", &[INI, LION]).line();
        assert_eq!(told("size 64x48\nprofile faithful\n"), None);
        let (_, (passes, ..)) = super::super::replay(&format!("size 64x48\n{here}\n")).unwrap();
        assert!(passes.is_empty());
    }
}
