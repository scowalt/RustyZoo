#!/bin/sh
# Builds RustyZoo.app for the iOS simulator (default) or for a device (`device`), unsigned, into a
# folder (default target/ios). Needs a Mac with Xcode, and `rustup target add aarch64-apple-ios-sim`
# (or `aarch64-apple-ios`). The app holds no game files: the player picks their own folder.
# Usage: ios/build.sh [sim|device] [out-dir]. See docs/ios.md. Also writes <out-dir>/RustyZoo.app.dSYM.
# Environment: BUILD is CFBundleVersion (default: the version). `device` with IDENTITY (a signing
# identity hash) and PROFILE (an App Store provisioning profile) also signs the app and packs
# <out-dir>/RustyZoo.ipa (with the symbols package of the dSYM) for `altool --type ios`: the `store`
# build, with target/THIRD-PARTY-NOTICES.txt in the app.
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
# The SDK and Xcode keys Xcode writes into a device app: App Store Connect refuses an ipa without
# them (90507 missing DTPlatformName, 90534 unsupported SDK or Xcode version).
if [ "$kind" = device ]; then
  sdk=$(xcrun --sdk iphoneos --show-sdk-version)
  sdk_build=$(xcrun --sdk iphoneos --show-sdk-build-version)
  xcode=$(xcodebuild -version | sed -n '1s/^Xcode //p')
  xcode_build=$(xcodebuild -version | sed -n '2s/^Build version //p')
  IFS=. read -r major minor patch <<EOF
$xcode
EOF
  for entry in "DTPlatformName iphoneos" "DTPlatformVersion $sdk" "DTPlatformBuild $sdk_build" \
    "DTSDKName iphoneos$sdk" "DTSDKBuild $sdk_build" \
    "DTXcode $(printf '%d%d%d' "$major" "${minor:-0}" "${patch:-0}")" "DTXcodeBuild $xcode_build" \
    "DTCompiler com.apple.compilers.llvm.clang.1_0" "BuildMachineOSBuild $(sw_vers -buildVersion)"; do
    plutil -replace "${entry%% *}" -string "${entry#* }" "$app/Info.plist"
  done
fi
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
if [ -n "${IDENTITY:-}" ]; then
  [ "$kind" = device ] && [ -n "${PROFILE:-}" ] || { echo "IDENTITY needs the device build and PROFILE" >&2; exit 2; }
  cp "$PROFILE" "$app/embedded.mobileprovision"
  # The entitlements are the profile's, with the iCloud values of this app when the profile allows
  # them and Game Center only when it has it (see docs/ios.md).
  security cms -D -i "$PROFILE" > "$out/profile.plist"
  /usr/libexec/PlistBuddy -x -c 'Print :Entitlements' "$out/profile.plist" > "$out/entitlements.plist"
  key() { /usr/libexec/PlistBuddy -c "Print :com.apple.developer.$1" "$out/entitlements.plist" 2>/dev/null || true; }
  services=$(key icloud-services); containers=$(key icloud-container-identifiers); games=$(key game-center)
  for k in icloud-container-identifiers ubiquity-container-identifiers icloud-services; do
    /usr/libexec/PlistBuddy -c "Delete :com.apple.developer.$k" "$out/entitlements.plist" 2>/dev/null || true
  done
  if echo "$services" | grep -qxE ' *(CloudDocuments|\*)' && echo "$containers" | grep -qxE ' *(iCloud\.com\.rustyzoo\.game|iCloud\.\*|\*)'; then
    /usr/libexec/PlistBuddy -c 'Merge ios/RustyZoo.entitlements' "$out/entitlements.plist"
  fi
  [ -n "$games" ] || /usr/libexec/PlistBuddy -c 'Delete :com.apple.developer.game-center' "$out/entitlements.plist" 2>/dev/null || true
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
