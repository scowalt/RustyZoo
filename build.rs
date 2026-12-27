// Lists the player changelog (`changelog/<version>.en.md` with its `.fr.md`) for `src/changelog.rs`
// to embed; iOS also builds its folder picker, iOS and the Mac App Store build their iCloud check
// (the cfg `icloud`) and Game Center sign-in; windows also puts the application icon in the .exe
// (Explorer, taskbar). A missing icon or a changelog file without its pair fails the build.
use std::{env, fs, path::Path};

fn main() {
    for f in [
        "rustyzoo.rc",
        "packaging/icon/rustyzoo.ico",
        "build.rs",
        "web/report.js",
        "web/page.js",
        "web/tools/api.js",
    ] {
        println!("cargo:rerun-if-changed={f}");
    }
    println!("cargo:rerun-if-changed=changelog");
    let root = env::current_dir().unwrap();
    let mut versions: Vec<String> = fs::read_dir("changelog")
        .unwrap()
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter_map(|n| n.strip_suffix(".en.md").map(String::from))
        .collect();
    versions.sort();
    let mut list = String::from("const FILES: &[(&str, &str, &str)] = &[\n");
    for v in &versions {
        let at = |lang: &str| root.join("changelog").join(format!("{v}.{lang}.md"));
        assert!(at("fr").exists(), "changelog/{v}.fr.md is missing");
        list += &format!(
            "    ({v:?}, include_str!({:?}), include_str!({:?})),\n",
            at("en"),
            at("fr")
        );
    }
    list += "];\n";
    fs::write(
        Path::new(&env::var("OUT_DIR").unwrap()).join("changelog.rs"),
        list,
    )
    .unwrap();
    // The folder picker of the iOS build (SDL has no dialog there), in Objective-C.
    println!("cargo:rerun-if-changed=ios/picker.m");
    println!("cargo:rerun-if-changed=ios/experiments.m");
    if env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "ios") {
        cc::Build::new()
            .file("ios/picker.m")
            .file("ios/experiments.m")
            .flag("-fobjc-arc")
            .compile("picker");
        for framework in ["UIKit", "UniformTypeIdentifiers", "Foundation"] {
            println!("cargo:rustc-link-lib=framework={framework}");
        }
    }
    // The Help menu and "Check for Updates..." of the macOS menu bar (src/macos.rs).
    println!("cargo:rerun-if-changed=apple/menu.m");
    if env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "macos") {
        cc::Build::new()
            .file("apple/menu.m")
            .flag("-fobjc-arc")
            .compile("menu");
        for framework in ["AppKit", "Foundation"] {
            println!("cargo:rustc-link-lib=framework={framework}");
        }
    }
    // Game Center sign-in (src/gamecenter.rs): only iOS and the Mac App Store build (feature `store`)
    // build the shim and link GameKit.
    println!("cargo:rerun-if-changed=apple/gamecenter.m");
    let os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if os == "ios" || (os == "macos" && env::var_os("CARGO_FEATURE_STORE").is_some()) {
        cc::Build::new()
            .file("apple/gamecenter.m")
            .flag("-fobjc-arc")
            .compile("gamecenter");
        println!("cargo:rustc-link-lib=framework=GameKit");
    }
    // The iCloud check and sync (src/icloud.rs, the cfg `icloud`): the same two builds.
    println!("cargo:rustc-check-cfg=cfg(icloud)");
    println!("cargo:rerun-if-changed=apple/icloud.m");
    if os == "ios" || (os == "macos" && env::var_os("CARGO_FEATURE_STORE").is_some()) {
        println!("cargo:rustc-cfg=icloud");
        cc::Build::new()
            .file("apple/icloud.m")
            .flag("-fobjc-arc")
            .compile("icloud");
        println!("cargo:rustc-link-lib=framework=Foundation");
    }
    if os == "emscripten" {
        for (program, flags) in WEB {
            for flag in flags.iter().chain(&["-sALLOW_MEMORY_GROWTH"]) {
                println!("cargo:rustc-link-arg-bin={program}={flag}");
            }
        }
    }
    #[cfg(windows)]
    embed_resource::compile_for_everything("rustyzoo.rc", embed_resource::NONE)
        .manifest_required()
        .unwrap();
}

/// The link flags of the three programs of the web build (docs/web.md).
///
/// The game: the window loop is a turn that the browser's timer calls; the paint order recursion,
/// which runs on a big thread elsewhere, needs a big stack; IDBFS keeps the settings in the browser;
/// the page starts `main` itself, after its own steps, and asks the engine which files an import
/// copies; the imports keep their names, which the page wraps for the saved games; the bug reports
/// go through `fetch`.
///
/// The tools: a function that makes the module, for a page or a worker, with one call added
/// (`web/tools/api.js`), and no file system.
///
/// The tools with game files: the same, for a worker only, with the file system that mounts the
/// game files (`web/tools/game_api.js`).
const WEB: [(&str, &[&str]); 3] = [
    (
        "rustyzoo",
        &[
            "-sDECLARE_ASM_MODULE_EXPORTS=0",
            "-sSTACK_SIZE=33554432",
            "-sINITIAL_MEMORY=67108864",
            "-sMAXIMUM_MEMORY=4GB",
            "-sENVIRONMENT=web",
            "-sEXPORTED_RUNTIME_METHODS=FS,ENV,addRunDependency,removeRunDependency,callMain,ccall",
            "-sEXPORTED_FUNCTIONS=_main,_rustyzoo_needed",
            "-sINVOKE_RUN=0",
            "-lidbfs.js",
            "--js-library=web/report.js",
            "--js-library=web/page.js",
        ],
    ),
    (
        "rustyzoo_tools",
        &[
            "-sMODULARIZE",
            "-sEXPORT_NAME=RustyzooTools",
            "-sSTACK_SIZE=1048576",
            "-sENVIRONMENT=web,worker",
            "-sEXPORTED_FUNCTIONS=_main,_rustyzoo_save_report,_malloc,_free",
            "-sFILESYSTEM=0",
            "--post-js=web/tools/api.js",
        ],
    ),
    (
        "rustyzoo_tools_game",
        &[
            "-sMODULARIZE",
            "-sEXPORT_NAME=RustyzooToolsGame",
            "-sSTACK_SIZE=1048576",
            "-sENVIRONMENT=worker",
            "-sEXPORTED_FUNCTIONS=_main,_rustyzoo_save_report_game,_malloc,_free",
            "-sEXPORTED_RUNTIME_METHODS=FS,UTF8ToString,HEAPU8",
            "--post-js=web/tools/game_api.js",
        ],
    ),
];
