// Lists the player changelog (`changelog/<version>.en.md` with its `.fr.md`) for `src/changelog.rs`
// to embed; iOS also builds its folder picker and iCloud check, iOS and the Mac App Store build their
// Game Center sign-in; windows also puts the application icon in the .exe (Explorer, taskbar). A
// missing icon or a changelog file without its pair fails the build.
use std::{env, fs, path::Path};

fn main() {
    for f in [
        "rustyzoo.rc",
        "packaging/icon/rustyzoo.ico",
        "build.rs",
        "web/report.js",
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
    // The folder picker of the iOS build (SDL has no dialog there) and its iCloud check, in
    // Objective-C.
    println!("cargo:rerun-if-changed=ios/picker.m");
    println!("cargo:rerun-if-changed=ios/icloud.m");
    println!("cargo:rerun-if-changed=ios/experiments.m");
    if env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "ios") {
        cc::Build::new()
            .file("ios/picker.m")
            .file("ios/icloud.m")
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
    #[cfg(windows)]
    embed_resource::compile_for_everything("rustyzoo.rc", embed_resource::NONE)
        .manifest_required()
        .unwrap();
}
