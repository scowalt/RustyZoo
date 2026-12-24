//! Finding the player's game folder when neither `--data` nor `ZT_DATA_DIR` gives one: the folder
//! remembered in the user settings, then the usual install places (the CD and the Complete
//! Collection, Steam and GOG, Wine and Proton prefixes, CrossOver bottles), then on Windows the
//! registry. A folder counts only if [`Vfs::open`] accepts it. The store build (feature `store`)
//! tries only the remembered folder.

use std::ffi::OsString;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use crate::bookmark;
use crate::userdir;
use crate::vfs::Vfs;

/// The folder of the user folder where the iOS build keeps the files it imported.
pub const IMPORTED: &str = "Game";

/// Where the remembered folder is kept in the user's `zoo.ini`.
pub(crate) const SECTION: &str = "RustyZoo";
const KEY: &str = "data";

/// The folders of an install below a `Program Files` folder.
const UNDER_PROGRAM_FILES: [&str; 3] = [
    "Microsoft Games/Zoo Tycoon",
    "Steam/steamapps/common/Zoo Tycoon",
    "GOG Galaxy/Games/Zoo Tycoon",
];

/// The registry keys whose values may name the install, read with all their subkeys.
const REGISTRY_KEYS: [&str; 4] = [
    r"HKLM\SOFTWARE\Microsoft\Microsoft Games\Zoo Tycoon",
    r"HKLM\SOFTWARE\WOW6432Node\Microsoft\Microsoft Games\Zoo Tycoon",
    r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\zoo.exe",
    r"HKLM\SOFTWARE\WOW6432Node\GOG.com\Games",
];

/// Whether `dir` holds an install the engine can open.
pub fn usable(dir: &Path) -> bool {
    Vfs::open(dir).is_ok()
}

/// Which data an install folder holds: the full game or one of the two free trials.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Data {
    #[default]
    Full,
    BaseTrial,
    ExpansionTrial,
}

impl Data {
    /// The data in `dir`, by its files: the base trial has `zoodemo.exe` and no `zoo.exe`; the
    /// expansion trial has `zoo.exe` and `cfg.ztd` but not the `animals.ztd` of the full game.
    pub fn of(dir: &Path) -> Data {
        let names: Vec<String> = children(dir)
            .filter_map(|f| Some(f.file_name()?.to_str()?.to_ascii_lowercase()))
            .collect();
        let has = |name: &str| names.iter().any(|n| n == name);
        match (has("zoo.exe"), has("zoodemo.exe")) {
            (false, true) => Data::BaseTrial,
            (true, _) if has("cfg.ztd") && !has("animals.ztd") => Data::ExpansionTrial,
            _ => Data::Full,
        }
    }

    /// The value of the `data` line of a bug report.
    pub fn tag(self) -> &'static str {
        match self {
            Data::Full => "full",
            Data::BaseTrial => "base trial",
            Data::ExpansionTrial => "expansion trial",
        }
    }
}

/// Whether the game reads the file at `path` (relative to the game folder, `/` between folders,
/// any letter case): what an import of the folder copies (the web build). Everything is, as the
/// folder itself is in the resource path, but documents, Windows Media videos, the DirectX setup,
/// the saved games of the original, and programs and libraries other than the game's own
/// (`zoo.exe` or `zoodemo.exe`, which tell the edition, and the `lang*.dll` and `res*.dll` of the
/// folder).
pub fn needed(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    let (folder, name) = lower.rsplit_once('/').unwrap_or(("", &lower));
    let extension = name.rsplit_once('.').map_or("", |(_, e)| e);
    let top = folder.is_empty();
    let first = lower.split('/').next().unwrap_or_default();
    match extension {
        _ if !top && ["directx", "saved games"].contains(&first) => false,
        "pdf" | "rtf" | "wmv" => false,
        "exe" => top && ["zoo.exe", "zoodemo.exe"].contains(&name),
        "dll" => top && (name.starts_with("lang") || name.starts_with("res")),
        _ => !name.is_empty(),
    }
}

/// The folder at `dir` or one level below it that holds the game's `zoo.ini` or `zoodemo.ini`
/// (the first by name): the player may pick the folder above the install.
pub fn game_root(dir: &Path) -> Option<PathBuf> {
    let has = |d: &Path| {
        children(d).any(|f| {
            f.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                ["zoo.ini", "zoodemo.ini"].contains(&n.to_ascii_lowercase().as_str())
            })
        })
    };
    has(dir)
        .then(|| dir.to_path_buf())
        .or_else(|| children(dir).find(|d| d.is_dir() && has(d)))
}

/// How far an [`import`] is, in bytes; `total` is 0 until the files are counted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub done: u64,
    pub total: u64,
}

/// Copies the files of the game folder `from` that the game reads ([`needed`]) to `to`, which is
/// made again (the files are written beside it and put in place at the end): what the iOS build
/// does with the folder the player picks, so that the game never depends on the access the
/// picker gave. `from` may also be the folder above the install ([`game_root`]). `tell` hears how
/// far it is, once the files are counted and after each file, and may stop it there: `to` is then
/// left as it was. Gives the number of bytes copied.
pub fn import(
    from: &Path,
    to: &Path,
    tell: impl FnMut(Progress) -> ControlFlow<()>,
) -> Result<u64, String> {
    let root = game_root(from).ok_or("the folder holds no zoo.ini or zoodemo.ini")?;
    let part = to.with_extension("part");
    let done = std::fs::remove_dir_all(&part)
        .or_else(|e| {
            (e.kind() == std::io::ErrorKind::NotFound)
                .then_some(())
                .ok_or(e)
        })
        .map_err(|e| e.to_string())
        .and_then(|()| copy_needed(&root, &part, tell))
        .and_then(|bytes| {
            let _ = std::fs::remove_dir_all(to);
            std::fs::rename(&part, to).map_err(|e| e.to_string())?;
            Ok(bytes)
        });
    if done.is_err() {
        let _ = std::fs::remove_dir_all(&part);
    }
    done
}

fn copy_needed(
    root: &Path,
    to: &Path,
    mut tell: impl FnMut(Progress) -> ControlFlow<()>,
) -> Result<u64, String> {
    std::fs::create_dir_all(to).map_err(|e| e.to_string())?;
    let files = list_needed(root)?;
    let mut tell = |progress| match tell(progress) {
        ControlFlow::Continue(()) => Ok(()),
        ControlFlow::Break(()) => Err("the copy was stopped"),
    };
    let mut progress = Progress {
        done: 0,
        total: files.iter().map(|(_, _, size)| size).sum(),
    };
    tell(progress)?;
    for (file, relative, _) in files {
        let target = to.join(&relative);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        progress.done += std::fs::copy(file, &target).map_err(|e| format!("{relative}: {e}"))?;
        tell(progress)?;
    }
    Ok(progress.done)
}

/// The files under `root` that the game reads: each with its path in `root` and its size.
fn list_needed(root: &Path) -> Result<Vec<(PathBuf, String, u64)>, String> {
    let (mut files, mut todo) = (Vec::new(), vec![(root.to_path_buf(), String::new())]);
    while let Some((dir, relative)) = todo.pop() {
        for entry in std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))? {
            let entry = entry.map_err(|e| e.to_string())?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let relative = format!("{relative}{name}");
            // A link is never followed: it could lead out of the folder the player picked.
            match entry.file_type().map_err(|e| e.to_string())? {
                t if t.is_dir() => todo.push((entry.path(), format!("{relative}/"))),
                t if t.is_file() && needed(&relative) => {
                    let size = entry.metadata().map_err(|e| format!("{relative}: {e}"))?;
                    files.push((entry.path(), relative, size.len()));
                }
                _ => {}
            }
        }
    }
    Ok(files)
}

/// The game folder found on this system, if any.
pub fn find() -> Option<PathBuf> {
    static RESTORED: std::sync::Once = std::sync::Once::new();
    RESTORED.call_once(restore);
    search(
        std::env::consts::OS,
        |name| std::env::var_os(name),
        registry,
    )
}

/// Keeps `dir` as the folder [`find`] tries first.
pub fn remember(dir: &Path) -> Result<(), String> {
    keep(
        &userdir::dir().ok_or("the system gives no user folder")?,
        dir,
    )
}

/// Keeps `dir` in the settings of the user folder `user`, as [`remember`] does, with the bookmark
/// that keeps the access to it in the sandbox of the store build.
pub fn keep(user: &Path, dir: &Path) -> Result<(), String> {
    let text = dir.to_str().ok_or("the path is not valid Unicode")?;
    userdir::save(user, SECTION, KEY, text)?;
    bookmark::picked(user, dir);
    Ok(())
}

/// Starts the access to the remembered folder through its bookmark, once per run, and keeps the
/// folder's path when the bookmark says it moved.
fn restore() {
    let Some(user) = userdir::dir() else { return };
    let Some(dir) = bookmark::resolve(&user) else {
        return;
    };
    if userdir::setting(&user, SECTION, KEY).as_deref() != dir.to_str()
        && let Err(e) = dir
            .to_str()
            .ok_or("the path is not valid Unicode".to_string())
            .and_then(|text| userdir::save(&user, SECTION, KEY, text))
    {
        eprintln!("rustyzoo: warning: the game folder is not remembered: {e}");
    }
}

/// [`find`] for the operating system `os` and the environment `env`.
fn search(
    os: &str,
    env: impl Fn(&str) -> Option<OsString>,
    registry: impl FnOnce() -> Vec<PathBuf>,
) -> Option<PathBuf> {
    let var = |name: &str| env(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let remembered = userdir::dir_of(os, &env)
        .and_then(|user| userdir::setting(&user, SECTION, KEY))
        .map(PathBuf::from);
    // The store build (sandboxed) looks only at the remembered pick, never at the usual places.
    let scan = !cfg!(feature = "store");
    let registry = std::iter::once(registry)
        .filter(|_| scan && os == "windows")
        .flat_map(|read| read());
    // The iOS build never sees the folder the player picked again: it keeps a copy of its files.
    let imported = userdir::dir_of(os, &env)
        .map(|user| user.join(IMPORTED))
        .filter(|_| os == "ios");
    remembered
        .into_iter()
        .chain(imported)
        .chain(places(os, var).into_iter().filter(|_| scan))
        .chain(registry)
        .find(|dir| usable(dir))
}

/// The usual install places of `os`, in the order they are tried.
fn places(os: &str, var: impl Fn(&str) -> Option<PathBuf>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if os == "windows" {
        for name in ["ProgramFiles(x86)", "ProgramFiles"] {
            out.extend(var(name).into_iter().flat_map(program_files));
        }
        if let Some(drive) = var("SystemDrive") {
            let mut folder = drive.into_os_string();
            folder.push(r"\GOG Games\Zoo Tycoon");
            out.push(folder.into());
        }
        return out;
    }
    let Some(home) = var("HOME") else {
        return out;
    };
    let steam: &[&str] = if os == "macos" {
        &["Library/Application Support/Steam"]
    } else {
        &[".local/share/Steam", ".steam/steam"]
    };
    let mut prefixes: Vec<PathBuf> = var("WINEPREFIX").into_iter().collect();
    prefixes.push(home.join(".wine"));
    for root in steam {
        prefixes
            .extend(children(&home.join(root).join("steamapps/compatdata")).map(|p| p.join("pfx")));
    }
    if os == "macos" {
        prefixes.extend(children(
            &home.join("Library/Application Support/CrossOver/Bottles"),
        ));
    }
    for prefix in prefixes {
        let drive = prefix.join("drive_c");
        for folder in ["Program Files (x86)", "Program Files"] {
            out.extend(program_files(drive.join(folder)));
        }
        out.push(drive.join("GOG Games/Zoo Tycoon"));
    }
    out.extend(
        steam
            .iter()
            .map(|root| home.join(root).join("steamapps/common/Zoo Tycoon")),
    );
    out.push(home.join("GOG Games/Zoo Tycoon"));
    out
}

fn program_files(root: PathBuf) -> impl Iterator<Item = PathBuf> {
    UNDER_PROGRAM_FILES.iter().map(move |tail| root.join(tail))
}

/// The entries of `dir` in name order; none if it cannot be read.
fn children(dir: &Path) -> impl Iterator<Item = PathBuf> {
    let mut list: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .collect();
    list.sort();
    list.into_iter()
}

/// The folders named by the values of [`REGISTRY_KEYS`], read with the system's `reg` tool.
fn registry() -> Vec<PathBuf> {
    REGISTRY_KEYS
        .iter()
        .filter_map(|key| {
            let mut command = std::process::Command::new("reg");
            command.args(["query", key, "/s"]);
            // No console window flashing up from the GUI program.
            #[cfg(windows)]
            std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
            command.output().ok()
        })
        .flat_map(|out| registry_paths(&String::from_utf8_lossy(&out.stdout)))
        .collect()
}

/// The folders in the text of `reg query`: each text value, or the folder of a value that names
/// a program.
fn registry_paths(text: &str) -> Vec<PathBuf> {
    text.lines()
        .filter_map(|line| {
            let (_, value) = line
                .split_once("    REG_SZ    ")
                .or_else(|| line.split_once("    REG_EXPAND_SZ    "))?;
            let value = value.trim().trim_matches('"');
            // Split at `\`, not with `Path`: the text is a Windows path on every host.
            let program = value.to_ascii_lowercase().ends_with(".exe");
            let folder = match value.rsplit_once('\\') {
                Some((folder, _)) if program => folder,
                _ if program => "",
                _ => value,
            };
            Some(PathBuf::from(folder))
        })
        .filter(|path| !path.as_os_str().is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::TempDir;

    /// What an import that nobody stops is told.
    fn to_the_end(_: Progress) -> ControlFlow<()> {
        ControlFlow::Continue(())
    }

    fn install(tree: &TempDir, relative: &str) -> PathBuf {
        tree.write(&format!("{relative}/zoo.ini"), b"[resource]\npath=.\n");
        tree.0.join(relative)
    }

    fn found(os: &str, tree: &TempDir, extra: &[(&str, &Path)]) -> Option<PathBuf> {
        found_with(os, tree, extra, Vec::new)
    }

    fn found_with(
        os: &str,
        tree: &TempDir,
        extra: &[(&str, &Path)],
        registry: impl FnOnce() -> Vec<PathBuf>,
    ) -> Option<PathBuf> {
        let home = tree.0.join("home");
        let user = tree.0.join("user");
        search(
            os,
            |name| match name {
                "HOME" => Some(home.clone().into()),
                "RUSTYZOO_USER_DIR" => Some(user.clone().into()),
                _ => extra
                    .iter()
                    .find(|(n, _)| *n == name)
                    .map(|(_, p)| p.as_os_str().to_owned()),
            },
            registry,
        )
    }

    #[test]
    fn the_data_is_told_by_the_files() {
        let tree = TempDir::new("install-data");
        let of = |name: &str, files: &[&str]| {
            for f in files {
                tree.write(&format!("{name}/{f}"), b"x");
            }
            Data::of(&tree.0.join(name))
        };
        assert_eq!(of("none", &[]), Data::Full);
        assert_eq!(
            of("full", &["zoo.exe", "ANIMALS.ZTD", "cfg.ztd"]),
            Data::Full
        );
        assert_eq!(of("base", &["ZooDemo.exe", "animals.ztd"]), Data::BaseTrial);
        assert_eq!(of("both", &["zoo.exe", "zoodemo.exe"]), Data::Full);
        assert_eq!(
            of("expansion", &["ZOO.EXE", "CFG.ZTD"]),
            Data::ExpansionTrial
        );
        assert_eq!(of("odd", &["zoo.exe"]), Data::Full);
        assert_eq!(Data::of(&tree.0.join("missing")), Data::Full);
    }

    #[test]
    fn an_import_copies_what_the_game_reads_and_nothing_else() {
        let tree = TempDir::new("install-import");
        let files = [
            ("Zoo Tycoon/zoo.ini", "[resource]\npath=.\n"),
            ("Zoo Tycoon/ZOO.EXE", "exe"),
            ("Zoo Tycoon/lang0.dll", "dll"),
            ("Zoo Tycoon/other.dll", "no"),
            ("Zoo Tycoon/manual.pdf", "no"),
            ("Zoo Tycoon/DirectX/setup.bin", "no"),
            ("Zoo Tycoon/Saved Games/a.zoo", "no"),
            ("Zoo Tycoon/Animals/Lion/lion.ztd", "ztd"),
            ("Zoo Tycoon/dupes/a.wmv", "no"),
        ];
        for (name, text) in files {
            tree.write(name, text.as_bytes());
        }
        // The player may pick the folder above the install.
        let to = tree.0.join("out/Game");
        let mut told = Vec::new();
        let bytes = import(&tree.0.join("Zoo Tycoon"), &to, |p| {
            told.push(p);
            ControlFlow::Continue(())
        })
        .unwrap();
        // Told once the files are counted, then after each of the four, up to the whole.
        assert_eq!((told.len(), told[0].done), (1 + 4, 0));
        assert!(told.iter().all(|p| p.total == 3 + 3 + 3 + 18));
        assert!(told.windows(2).all(|p| p[0].done < p[1].done));
        assert_eq!(told[4].done, told[4].total);
        let mut copied: Vec<String> = Vec::new();
        let mut todo = vec![to.clone()];
        while let Some(dir) = todo.pop() {
            for e in std::fs::read_dir(dir).unwrap() {
                let path = e.unwrap().path();
                if path.is_dir() {
                    todo.push(path);
                } else {
                    copied.push(
                        path.strip_prefix(&to)
                            .unwrap()
                            .to_str()
                            .unwrap()
                            .replace('\\', "/"),
                    );
                }
            }
        }
        copied.sort();
        assert_eq!(
            copied,
            ["Animals/Lion/lion.ztd", "ZOO.EXE", "lang0.dll", "zoo.ini"]
        );
        assert_eq!(bytes, 3 + 3 + 3 + 18);
        assert!(!tree.0.join("out/Game.part").exists());
        assert!(usable(&to));
        // Again over the copy: the old files go, the new ones come.
        std::fs::remove_file(tree.0.join("Zoo Tycoon/Animals/Lion/lion.ztd")).unwrap();
        assert!(import(&tree.0.join("Zoo Tycoon"), &to, to_the_end).is_ok());
        assert!(!to.join("Animals").exists());
        // Picked one level up: found below.
        assert!(import(&tree.0, &tree.0.join("again"), to_the_end).is_ok());
        assert!(tree.0.join("again/zoo.ini").is_file());
    }

    #[test]
    fn an_import_of_a_folder_with_no_game_or_no_folder_fails_and_leaves_nothing() {
        let tree = TempDir::new("install-import-fail");
        tree.write("empty/readme.txt", b"x");
        let to = tree.0.join("Game");
        let import = |from: &Path, to: &Path| import(from, to, to_the_end);
        assert!(import(&tree.0.join("empty"), &to).is_err());
        assert!(import(&tree.0.join("missing"), &to).is_err());
        assert!(import(Path::new(""), &to).is_err());
        assert!(!to.exists() && !tree.0.join("Game.part").exists());
        // The old copy stays when the new import fails.
        tree.write("Game/zoo.ini", b"old");
        assert!(import(&tree.0.join("empty"), &to).is_err());
        assert_eq!(std::fs::read(to.join("zoo.ini")).unwrap(), b"old");
    }

    #[test]
    fn an_import_that_is_stopped_leaves_the_old_copy_and_nothing_else() {
        let tree = TempDir::new("install-import-stop");
        for name in ["g/zoo.ini", "g/a.ztd", "g/b.ztd"] {
            tree.write(name, b"new");
        }
        tree.write("Game/zoo.ini", b"old");
        let (from, to) = (tree.0.join("g"), tree.0.join("Game"));
        // Once the files are counted, after the first of them, and after the last.
        for files in [0, 1, 3] {
            let mut told = 0;
            let stopped = import(&from, &to, |progress| {
                told += 1;
                if progress.done == 3 * files {
                    ControlFlow::Break(())
                } else {
                    ControlFlow::Continue(())
                }
            });
            assert!(stopped.is_err());
            assert_eq!(told, files + 1);
            assert_eq!(std::fs::read(to.join("zoo.ini")).unwrap(), b"old");
            assert!(!to.join("a.ztd").exists() && !tree.0.join("Game.part").exists());
        }
        assert!(import(&from, &to, to_the_end).is_ok());
        assert_eq!(std::fs::read(to.join("zoo.ini")).unwrap(), b"new");
    }

    #[cfg(unix)]
    #[test]
    fn an_import_does_not_follow_a_link() {
        let tree = TempDir::new("install-import-link");
        tree.write("g/zoo.ini", b"[resource]\npath=.\n");
        tree.write("secret/key.txt", b"s");
        std::os::unix::fs::symlink(tree.0.join("secret"), tree.0.join("g/link")).unwrap();
        std::os::unix::fs::symlink(tree.0.join("secret/key.txt"), tree.0.join("g/key.txt"))
            .unwrap();
        let to = tree.0.join("out");
        import(&tree.0.join("g"), &to, to_the_end).unwrap();
        assert!(!to.join("link").exists() && !to.join("key.txt").exists());
    }

    #[test]
    fn the_ios_copy_is_found_after_the_remembered_folder() {
        let tree = TempDir::new("install-ios");
        let user = tree.0.join("user");
        let home = tree.0.join("home");
        std::fs::create_dir_all(&home).unwrap();
        let find = || {
            search(
                "ios",
                |name| match name {
                    "HOME" => Some(home.clone().into()),
                    "RUSTYZOO_USER_DIR" => Some(user.clone().into()),
                    _ => None,
                },
                Vec::new,
            )
        };
        assert_eq!(find(), None);
        let copy = install(&tree, "user/Game");
        assert_eq!(find(), Some(copy));
        let other = install(&tree, "other");
        userdir::save(&user, SECTION, KEY, other.to_str().unwrap()).unwrap();
        assert_eq!(find(), Some(other));
    }

    #[cfg(not(feature = "store"))]
    #[test]
    fn the_registry_is_read_only_when_no_earlier_place_is_usable() {
        let tree = TempDir::new("install-lazy-registry");
        let reads = std::cell::Cell::new(0);
        let read = || {
            reads.set(reads.get() + 1);
            vec![install(&tree, "registry/Zoo Tycoon")]
        };
        let pf = install(&tree, "pf/Microsoft Games/Zoo Tycoon");
        let env = [("ProgramFiles", tree.0.join("pf"))];
        let env: Vec<(&str, &Path)> = env.iter().map(|(n, p)| (*n, p.as_path())).collect();
        assert_eq!(found_with("windows", &tree, &env, read), Some(pf));
        assert_eq!(reads.get(), 0);
        let registry = tree.0.join("registry/Zoo Tycoon");
        assert_eq!(found_with("windows", &tree, &[], read), Some(registry));
        assert_eq!(reads.get(), 1);
        assert_eq!(found_with("linux", &tree, &[], read), None);
        assert_eq!(reads.get(), 1);
    }

    #[cfg(not(feature = "store"))]
    #[test]
    fn the_search_tries_the_setting_then_the_usual_places_in_order() {
        let tree = TempDir::new("install-search");
        assert_eq!(found("linux", &tree, &[]), None);
        let gog = install(&tree, "home/GOG Games/Zoo Tycoon");
        assert_eq!(found("linux", &tree, &[]), Some(gog.clone()));
        let steam = install(&tree, "home/.local/share/Steam/steamapps/common/Zoo Tycoon");
        assert_eq!(found("linux", &tree, &[]), Some(steam));
        let proton = install(
            &tree,
            "home/.steam/steam/steamapps/compatdata/123/pfx/drive_c/Program Files/Microsoft Games/Zoo Tycoon",
        );
        assert_eq!(found("linux", &tree, &[]), Some(proton));
        let wine = install(
            &tree,
            "home/.wine/drive_c/Program Files (x86)/Microsoft Games/Zoo Tycoon",
        );
        assert_eq!(found("linux", &tree, &[]), Some(wine.clone()));
        let prefix = tree.0.join("prefix");
        let own = install(&tree, "prefix/drive_c/GOG Games/Zoo Tycoon");
        assert_eq!(found("linux", &tree, &[("WINEPREFIX", &prefix)]), Some(own));

        // The remembered folder comes first; one that is no install is passed over.
        let user = tree.0.join("user");
        userdir::save(&user, SECTION, KEY, gog.to_str().unwrap()).unwrap();
        assert_eq!(found("linux", &tree, &[]), Some(gog));
        userdir::save(&user, SECTION, KEY, "").unwrap();
        assert_eq!(found("linux", &tree, &[]), Some(wine.clone()));
        let long = "x".repeat(100_000);
        userdir::save(&user, SECTION, KEY, &long).unwrap();
        assert_eq!(found("linux", &tree, &[]), Some(wine.clone()));
        for value in ["0", "-1"] {
            userdir::save(&user, SECTION, KEY, value).unwrap();
            assert_eq!(found("linux", &tree, &[]), Some(wine.clone()));
        }
    }

    #[cfg(not(feature = "store"))]
    #[test]
    fn windows_and_macos_have_their_own_places() {
        let tree = TempDir::new("install-places");
        let x86 = tree.0.join("pf86");
        let pf = tree.0.join("pf");
        let vars = [
            ("ProgramFiles(x86)", x86.as_path()),
            ("ProgramFiles", pf.as_path()),
        ];
        let steam = install(&tree, "pf/Steam/steamapps/common/Zoo Tycoon");
        assert_eq!(found("windows", &tree, &vars), Some(steam));
        let cd = install(&tree, "pf86/Microsoft Games/Zoo Tycoon");
        assert_eq!(found("windows", &tree, &vars), Some(cd));

        let bottle = install(
            &tree,
            "home/Library/Application Support/CrossOver/Bottles/Zoo/drive_c/Program Files/Microsoft Games/Zoo Tycoon",
        );
        assert_eq!(found("macos", &tree, &[]), Some(bottle));
        // A Linux search does not look in the bottles.
        assert_eq!(found("linux", &tree, &[]), None);
    }

    #[cfg(feature = "store")]
    #[test]
    fn the_store_build_scans_no_default_place() {
        let tree = TempDir::new("install-store");
        install(&tree, "home/GOG Games/Zoo Tycoon");
        install(&tree, "pf/Microsoft Games/Zoo Tycoon");
        let pf = tree.0.join("pf");
        let registry = || vec![install(&tree, "registry/Zoo Tycoon")];
        for os in ["linux", "macos"] {
            assert_eq!(found(os, &tree, &[]), None);
        }
        assert_eq!(
            found_with("windows", &tree, &[("ProgramFiles", &pf)], registry),
            None
        );
        // The player's pick still counts.
        let pick = install(&tree, "pick/Zoo Tycoon");
        let user = tree.0.join("user");
        userdir::save(&user, SECTION, KEY, pick.to_str().unwrap()).unwrap();
        assert_eq!(found("macos", &tree, &[]), Some(pick));
    }

    #[test]
    fn an_import_keeps_the_files_the_game_reads() {
        for path in [
            "zoo.ini",
            "ZOODEMO.INI",
            "zoo.exe",
            "zoodemo.exe",
            "lang0.dll",
            "Lang100.DLL",
            "res200.dll",
            "animals.ztd",
            "BFLOGO.AVI",
            "maps/airport.zoo",
            "XPACK1/loc/loc.ztd",
            "updates/animal-yeti.dld",
            "mods/readme.txt",
        ] {
            assert!(needed(path), "{path}");
        }
        for path in [
            "",
            "maps/",
            "Manual.pdf",
            "EULA.RTF",
            "BFLOGO.WMV",
            "dw.exe",
            "UNINSTAL.EXE",
            "maps/zoo.exe",
            "ijl15.dll",
            "1033/dwintl.dll",
            "xpack1/lang0.dll",
            "DirectX/dxsetup.ini",
            "Saved Games/my zoo.zoo",
        ] {
            assert!(!needed(path), "{path}");
        }
    }

    #[test]
    fn a_folder_is_usable_when_the_engine_can_open_it() {
        let tree = TempDir::new("install-usable");
        assert!(!usable(&tree.0));
        assert!(!usable(&tree.0.join("missing")));
        tree.write("trial/zoodemo.ini", b"");
        assert!(usable(&tree.0.join("trial")));
        tree.write("full/ZOO.INI", b"[resource]\npath=.\n");
        assert!(usable(&tree.0.join("full")));
        tree.write("file", b"");
        assert!(!usable(&tree.0.join("file")));
    }

    #[test]
    fn the_registry_values_name_folders() {
        let text = "\r\nHKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Microsoft Games\\Zoo Tycoon\\1.0\r\n    \
                    InstallationDirectory    REG_SZ    C:\\Games\\Zoo Tycoon\r\n    \
                    Version    REG_DWORD    0x1\r\n    \
                    (Default)    REG_SZ    \"D:\\Zoo\\zoo.exe\"\r\n    \
                    Path    REG_EXPAND_SZ    E:\\Zoo\r\n    \
                    Empty    REG_SZ    \r\n";
        assert_eq!(
            registry_paths(text),
            ["C:\\Games\\Zoo Tycoon", "D:\\Zoo", "E:\\Zoo"].map(PathBuf::from)
        );
        assert!(registry_paths("").is_empty());
    }
}
