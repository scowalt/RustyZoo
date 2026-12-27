#!/bin/sh
# Builds RustyZoo.app for the iOS simulator (default) or for a device (`device`), unsigned, into a
# folder (default target/ios). Needs a Mac with Xcode, and `rustup target add aarch64-apple-ios-sim`
# (or `aarch64-apple-ios`). The app holds no game files: the player picks their own folder.
# Usage: ios/build.sh [sim|device] [out-dir]. See docs/ios.md. Also writes <out-dir>/RustyZoo.app.dSYM.
# Environment: BUILD is CFBundleVersion (default: the version). `device` with IDENTITY (a signing
# identity hash) and PROFILE (an App Store provisioning profile) also signs the app and packs
# <out-dir>/RustyZoo.ipa (with the symbols package of the dSYM) for `altool --type ios`: the `store`
# build, with target/THIRD-PARTY-NOTICES.txt in the app, explicit App Store entitlements and the DT* keys.
set -eu
cd "$(dirname "$0")/.."
kind=${1:-sim}
out=${2:-target/ios}
case $kind in
  sim) target=aarch64-apple-ios-sim; platform=iPhoneSimulator ;;
  device) target=aarch64-apple-ios; platform=iPhoneOS ;;
  *) echo "usage: ios/build.sh [sim|device] [out-dir]" >&2; exit 2 ;;
esac
# rustc targets iOS 10 by default while SDL is built for 15 (ios.cmake): the link then misses
# ___chkstk_darwin. Set here, not in .cargo/config.toml: it would also reach the macOS host build.
: "${IPHONEOS_DEPLOYMENT_TARGET:=15.0}"
export IPHONEOS_DEPLOYMENT_TARGET
# Line tables only, so that the dSYM can name files and lines (the binary only gets a debug map).
: "${CARGO_PROFILE_RELEASE_DEBUG:=line-tables-only}"
export CARGO_PROFILE_RELEASE_DEBUG
# The store ipa is the `store` build, as the Mac App Store one (App Store updates, store defaults).
features=
[ -z "${IDENTITY:-}" ] || features="--no-default-features --features store"
# shellcheck disable=SC2086
cargo build --release --target "$target" --bin rustyzoo $features
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
app=$out/RustyZoo.app
rm -rf "$app"
mkdir -p "$app"
cp "target/$target/release/rustyzoo" "$app/rustyzoo"
rm -rf "$out/RustyZoo.app.dSYM"
dsymutil "$app/rustyzoo" -o "$out/RustyZoo.app.dSYM"
sed -e "s/@VERSION@/$version/g" -e "s/@BUILD@/${BUILD:-$version}/g" -e "s/@PLATFORM@/$platform/" ios/Info.plist > "$app/Info.plist"
# The icon files are copied (icon-256 is the saved game icon; the 120 and 152 pixel ones are the app icon).
cp packaging/icon/png/rustyzoo-256.png "$app/icon-256.png"
cp packaging/icon/png/ios-120.png "$app/AppIcon60x60@2x.png"
cp packaging/icon/png/ios-152.png "$app/AppIcon76x76@2x~ipad.png"
cp packaging/icon/car/ios/Assets.car "$app/"
printf 'APPL????' > "$app/PkgInfo"
cp LICENSE LICENSE-EXCEPTION "$app/"
# The store ipa also carries the third-party notices (release.yml makes them with cargo-about).
[ -z "${IDENTITY:-}" ] || cp target/THIRD-PARTY-NOTICES.txt "$app/"
cp ios/PrivacyInfo.xcprivacy "$app/PrivacyInfo.xcprivacy"
plutil -lint "$app/Info.plist" "$app/PrivacyInfo.xcprivacy" ios/RustyZoo.entitlements
if [ "$(plutil -extract CFBundleIdentifier raw -o - "$app/Info.plist")" = com.scowalt.rustyzoo ]; then
  cp -R ios/Settings.bundle "$app/"
  plutil -lint "$app/Settings.bundle/Root.plist"
fi
if [ -n "${IDENTITY:-}" ]; then
  [ "$kind" = device ] && [ -n "${PROFILE:-}" ] || { echo "IDENTITY needs the device build and PROFILE" >&2; exit 2; }
  cp "$PROFILE" "$app/embedded.mobileprovision"
  # The App Store entitlements are explicit (the profile's own carry wildcards and development
  # values the store refuses): the app's iCloud and Game Center keys, plus the team ones.
  security cms -D -i "$PROFILE" > "$out/profile.plist"
  team=$(plutil -extract TeamIdentifier.0 raw -o - "$out/profile.plist")
  [ -n "$team" ] || { echo "no team in the profile" >&2; exit 2; }
  cp ios/RustyZoo.entitlements "$out/entitlements.plist"
  /usr/libexec/PlistBuddy -c "Add :application-identifier string $team.com.rustyzoo.game" \
    -c "Add :com.apple.developer.team-identifier string $team" \
    -c 'Add :com.apple.developer.icloud-container-environment string Production' \
    -c 'Add :get-task-allow bool false' "$out/entitlements.plist"
  # The keys Xcode adds to Info.plist, from the toolchain (the store refuses an app without them).
  sdk=$(xcrun --sdk iphoneos --show-sdk-version); sdkbuild=$(xcrun --sdk iphoneos --show-sdk-build-version)
  xcode=$(xcodebuild -version | sed -n 's/^Xcode //p'); xcbuild=$(xcodebuild -version | sed -n 's/^Build version //p')
  put() { /usr/libexec/PlistBuddy -c "Add :$1 string $2" "$app/Info.plist"; }
  put DTPlatformName iphoneos; put DTPlatformVersion "$sdk"; put DTPlatformBuild "$sdkbuild"
  put DTSDKName "iphoneos$sdk"; put DTSDKBuild "$sdkbuild"
  put DTXcode "$(echo "$xcode" | awk -F. '{printf "%02d%d%d", $1, $2, $3}')"; put DTXcodeBuild "$xcbuild"
  put DTCompiler com.apple.compilers.llvm.clang.1_0; put BuildMachineOSBuild "$(sw_vers -buildVersion)"
  codesign --force --sign "$IDENTITY" --entitlements "$out/entitlements.plist" "$app"
  rm -rf "$out/ipa" "$out/RustyZoo.ipa"
  mkdir -p "$out/ipa/Payload" "$out/ipa/Symbols"
  cp -R "$app" "$out/ipa/Payload/"
  # The symbols package Xcode puts in an exported ipa: Symbols/<UUID>.symbols.
  xcrun symbols -noTextInSOD -noDaemon -arch arm64 -symbolsPackageDir "$out/ipa/Symbols" "$out/RustyZoo.app.dSYM" \
    || echo "warning: no symbols package in the ipa" >&2
  (cd "$out/ipa" && zip -qry ../RustyZoo.ipa Payload Symbols)
  rm -rf "$out/ipa"
  echo "$out/RustyZoo.ipa"
fi
echo "$app"
