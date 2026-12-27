# iOS build (iPad and iPhone)

An early build of RustyZoo for the iPad and the iPhone (one app for both, landscape only), to try in the Xcode simulator, or on a device once signed with one's own developer account. The app holds no game files: at the first start the player picks the folder of their own copy of the game (in the Files app) and the app copies the files the game reads into its own storage, once. The game files never leave the iPad. Local builds are unsigned by default. [Scott's fork](../fork/README.md) distributes signed builds through TestFlight. The app needs iOS 15 or later.

## Building for the simulator

On a Mac with Xcode and the Rust toolchain of this repository:

```sh
rustup target add aarch64-apple-ios-sim
ios/build.sh                  # writes target/ios/RustyZoo.app (unsigned, for the simulator)
xcrun simctl boot "iPad Pro 11-inch (M4)"   # any iPad or iPhone simulator; `xcrun simctl list devices`
open -a Simulator
xcrun simctl install booted target/ios/RustyZoo.app
xcrun simctl launch --console booted com.rustyzoo.game
```

CI builds the same app (the job `ios` of a run with macOS, no game data) and keeps it 3 days as the artifact `rustyzoo-ios-simulator`: unzip it and `simctl install` it. SDL is built from source as on the other systems; the build needs only the Xcode command line tools, CMake and the target. `.cargo/config.toml` tells CMake which SDK (simulator or device) SDL is built for.

## Giving it the game

The launcher shows at the first start. Browse opens the system's document picker: choose the folder that holds `zoo.ini` (or `zoodemo.ini`), or the folder above it. To put the folder in the simulator, drag it onto the simulator window, or into Files > On My iPad. A zip is not read: tap it in Files to unpack it first. The files the game reads are copied into the app's storage (`Library/Application Support/RustyZoo/Game`; the files that only the original installer uses, the documents and the videos of Windows Media are left out, as in the web build: `install::needed`), then the launcher's Play starts the game. The launcher keeps its proportions: it is drawn at one scale, centred in the safe area, and the rest of the screen is the colour of its frame. The bug report form is laid out the same way. A Pencil tap is one click in the launcher: SDL turns it into one mouse click, and the touch it makes for the pen is not read. It shows the game folder as a short line (the files are in the app) instead of the long path of the app's storage, and has no Quit button. Quit in the game's menu closes the game and shows the launcher again, as Shift does at a start of a computer (an iOS app does not end: a program that returns would leave its last picture). The next starts find the copy by themselves. While the files are copied (from a moment to minutes: files that are only in iCloud are downloaded first) the folder field is a bar with the megabytes copied (`launcher/pick.rs`). It grows by whole files, so a band of light runs along it while a large one is read. Browse, the trials and Play wait for the end of the copy, which replaces the folder of a game already in the app. Cancel (in the launcher opened from the game) stops the copy at the end of the file it is at, and that folder stays as it was. A folder that cannot be copied (no `zoo.ini`, or a failed read) is said under the trial buttons. To start again, delete the app.

The copy is kept out of the iCloud and device backups (`NSURLIsExcludedFromBackupKey`, set after each import and at each start; it can be fetched again from the player's own folder), and the app carries a privacy manifest (`ios/PrivacyInfo.xcprivacy`: no tracking, no collected data, the file timestamp and system boot time reasons of SDL and the Rust standard library). The saves stay in the backups.

Saved games and settings: `Documents/RustyZoo/Saved Games` is shown in the Files app (On My iPad > RustyZoo), so a save can be copied out or in.

## iCloud

At each start, at each return to the foreground and when the player's account changes, the app asks the system for its iCloud container (`iCloud.com.rustyzoo.game`, iCloud Documents only): `ios/icloud.m` reads the identity token on the main thread and asks for the container in the background. The launcher says what came of it, right of the Game folder title: iCloud on; off, sign in in Settings (no account, or iCloud Drive off for the app); off, not available to this app (no container: an unsigned build, such as the CI artifacts and the simulator build, or a profile without iCloud); or checking, until the answer. While iCloud is on, a "Sync saves with iCloud" box beside the line of the game found (`[RustyZoo] icloudSync` in `zoo.ini`, on by default, kept at once) switches the sync; cleared, nothing is synced and the line says sync off. The line also says what the last sync could not do (iCloud full, when a pushed save is not uploaded for lack of iCloud space; device storage full; offline, will retry; sync failed, will retry) until a sync without a failure. The game plays on its local files in every case. While iCloud is on and the box ticked, each answer and each save written sync the saves of the local folder with the container's `Documents`, in the background: a save new or changed on one side since the last sync is copied to the other, and the list of saved games shows a pulled one the next time it opens. A save changed on both sides keeps its name for the newest version, and the other version becomes `name (conflict YYYY-MM-DD HH.MM).zoo` (UTC) on both sides. A save written while it is being pulled is kept, and the next sync makes a conflict of it. Before a save of the container is pulled (or made a conflict), each version iCloud keeps as an unresolved conflict of it (two devices saved it offline) becomes such a conflict save in the local folder, dated as the version, which the next sync pushes; the version is then marked resolved and removed. Nothing is ever deleted. A save iCloud lists but has not downloaded yet is asked for, and pulled by a later sync (`src/savesync.rs` decides, `rustyzoo_icloud_copy` reads and writes through a file coordinator, `icloud-sync.txt` in the settings folder remembers what was synced; a failure is a warning). The shim keeps the archived identity token in the app's defaults only to compare the next one with it (`isEqual:`), and gives each account a random id, new each time the token stops being equal; the engine keeps that id in `icloud-account.txt` (never the token, nor anything made from it). Signed out, the sync stops and every local save stays. When another account signs in, what the old one synced means nothing to the new container: the sync starts again from an empty manifest, as a first sync, so a save on both sides that differs becomes a conflict and both versions stay; no save is deleted.

The container needs the entitlements of `ios/RustyZoo.entitlements` (the container in `icloud-container-identifiers` and `ubiquity-container-identifiers`, `CloudDocuments` in `icloud-services`), which a profile of the App ID `com.rustyzoo.game` with the iCloud capability and that container allows. The signing steps below put them in place of the profile's own iCloud values (wildcards such as `*`) when the profile allows `CloudDocuments` (or `*`) for this container (or a wildcard), and keep Game Center only when the profile has it; everything else (the application identifier, the team, `get-task-allow`) comes from the profile. Any other profile (a free account, or iCloud with CloudKit only or another container) signs the app without the iCloud keys: it installs and runs with iCloud off.

## Game Center

The iOS app and the Mac App Store build (feature `store`) can sign the player in to Game Center: a "Game Center" box in the launcher, left of the privacy link (`[RustyZoo] gameCenter` in `zoo.ini`, off by default, kept at once). While it is off nothing calls GameKit. Ticked, at the next start or at once when ticked, `apple/gamecenter.m` sets the local player's authentication handler (once per run): a sign-in screen Game Center hands over is shown over the game's window (`GKDialogController` on macOS), and the label then says signed in as the player's alias, not signed in (cancelled, or no account), or unavailable (any other error, such as an unsigned build or a profile without Game Center). The alias is only shown, never kept; nothing else of the player is read. Clearing the box does not sign out (the system holds the sign-in). The other builds have no box, and the macOS build outside the store does not link GameKit. The signed app needs `com.apple.developer.game-center` (`ios/RustyZoo.entitlements`), which a profile of the App ID with the Game Center capability allows. `packaging/macos/store.sh` seals it into the Mac App Store build only when the embedded profile grants it (never in `store.entitlements`: an ad-hoc build, or a profile without Game Center, is sealed without it, so the build still launches and the box says unavailable).

## Playing

- These gestures are the touch screen's, on a computer too. Tap: left click. Two taps close together (400 ms, 24 points) are a double click. Long press (half a second, finger still): right click.
- One finger that moves pans the map: the ground stays under the finger, and glides to a stop after a flick. It drags with the left button down instead, like a mouse, in two places: off the map (panels, menus, dialogs, scroll bars), and on the map while a tool is held (a path, a fence, the terrain, the bulldozer, an object to place) as long as the Pencil has not been used since the app started. Two fingers that move together pan too, so the map can be moved while a tool is held.
- Pinch zooms the map: it follows two fingers at any size between zoomed out and zoomed in, the ground between them staying between them, and stays at the size where they leave it. If a scenario locks a zoom button, a pinch cannot zoom in that direction either. Left within 7 % of one of the three zoom levels (out, normal, in), the map glides to that level. The zoom begins once the distance between the fingers has changed by 8 %, so that moving the map with two fingers does not change its size. Twisting two fingers by 45 degrees turns the view a quarter turn, the way the fingers turn.
- The Apple Pencil acts at its tip: tap is a left click, held still half a second is a right click, moving drags with the left button down. SDL's own mouse and touch events for the pen are turned off (`SDL_PEN_MOUSE_EVENTS`, `SDL_PEN_TOUCH_EVENTS`) so that it gives one click and never counts as a finger; a palm that rests while the Pencil is down does nothing. A Pencil that hovers over the screen (an iPad with Pencil hover) moves the pointer like a mouse, so the held tool's ghost, the cursor and the highlights follow it; they go when it leaves its range. The Pencil never pans. Once it has been used, the fingers only navigate (pan, pinch, twist, tap): the Pencil draws. On a computer a pen tablet stays a mouse.
- The mouse and the trackpad of an iPad work as on a computer, except the scroll at the edge of the screen.
- In the launcher, a finger drag up or down scrolls the Changelog, the notes, the license and the trial list by rows, as the mouse wheel does; a drag is not a click.
- The keyboard shows only while a text field of the game has the focus. The picture is lifted by what the keyboard covers of the dialog that holds the field (SDL lifts the view by what the keyboard covers of the text input area, which the game sets to that dialog's rectangle), so the whole dialog, its list and its buttons stay in view. The area is cleared when the field goes. The windows are made landscape only (SDL's `SDL_ORIENTATIONS` hint, as in `Info.plist`): left to guess, SDL may take a landscape window for a portrait one when it moves the view for the keyboard, and the picture then stayed shrunk after the keyboard was hidden.
- Use the Enhanced game version (launcher): the game takes the size of the screen. It stays inside the safe area (rounded corners, the home bar); the rest of the screen is black.
- The window is always the whole screen, landscape.

### Tap to build exhibit fences

In Scott's TestFlight builds for iPhone and iPad, open **Game Options** in your zoo. Under **File Options**, tap **Experiments** just above **Load Game**. Check **Tap to Build Exhibit Fences**. Tap **Back** to return to **File Options**.

The setting is off by default. Changes take effect immediately. You can also change it in the Settings app under **RustyZoo**.

Select an exhibit fence and tap each corner with a finger. Drag to pan. Tap the gold post to close a loop, or leave the wall open. A mint outline marks one tile on the animal side of each straight wall. The paired arrows flip the panels, the curved arrow undoes a corner, and the trash can clears the draft. Check the price and tap the gold checkmark to buy.

Opening **Game Options** leaves your draft unpaid. To resume it, turn the switch back on if needed and select an exhibit fence again. Cancelling the tool or choosing a different kind of tool clears the draft.

Decorative fences and tank walls still use dragging. On iPad, a mouse, trackpad, Apple Pencil, or controller can still drag to build. Touch the map with a finger to resume your draft.

## On an iPhone

The same app runs on the iPhone, in landscape only. The game is drawn for at least 800x600 pixels, and an iPhone is about 390 to 430 points high in landscape, so the interface is smaller than on an iPad: where the usable height is under 600 points, the interface scale `auto` takes the largest scale that keeps the game at least 800x600 (the scale `max`), not the one that aims at 1024x768 (the launcher's Settings page, the options or `uiScale` in `zoo.ini` still choose another). An iPhone 16e or 18 Pro gets 1.75 pixels of the screen to a pixel of the game, about 0.58 point (a 32 pixel button of the game is about 19 points, under the 44 points of the system's guidelines: use a finger tip, or the Pencil on an iPad, and zoom the map with a pinch). The game and the launcher stay out of the notch or Dynamic Island, the rounded corners and the home bar (the safe area), and the margins are black (the launcher's frame colour). The Original game version keeps its 1024x768 picture and scales it down to fit (about 0.5 point to a pixel on a phone); the Enhanced version fills the screen, as above.

## iPhone Duo (foldable)

Folding or unfolding changes the size of the window while the game runs. The game and the launcher follow it with no restart: at each event that changes the window or its safe area, the usable area is read again, the game takes the size of the new area (`size`, as a resize of the window of a computer does), and the picture is drawn again. While the size of the window and the size of the screen disagree (the two are read at different moments of a turn or a fold) the whole screen is used, never a safe area of the other shape. Folded, the screen is under 600 points high and gets the scale of an iPhone; unfolded it is taller and gets `auto` as an iPad does. The left and right margins of the safe area are both the larger of the two, so a camera on one side only leaves the picture centred, and turning the device the other way round moves nothing. The whole picture is also drawn once more when the app becomes active, even on a screen where nothing moves: the system may have dropped what was drawn before. The events SDL sends for a new safe area, display scale or turn of the display draw the picture again (the Rust binding delivers the first ones as unknown events). To see what the area is made of, launch with `SIMCTL_CHILD_RUSTYZOO_DEBUG=1 xcrun simctl launch --console booted com.rustyzoo.game`: a `rustyzoo: debug:` line gives the window in points, its pixels, the renderer's output, the safe area, the pixel density, the display scale, the area used and the state of the window (`BORDERLESS` is the game's window, the launcher's is not; `HIDDEN` or `MINIMIZED`: its pictures are dropped), each time they change, and another line tells when the system made the app active or inactive. Both start with the milliseconds since SDL started.

Checked on the iPhone 18 Pro and iPhone 16e simulators (the launcher and a game screen). The iPhone Duo simulator of Xcode 27 starts the game folded, with a window of 678x466 points; `xcrun simctl io <device> screenshot --display=1` captures that outer screen (without `--display` the inner one comes out black). `SIMCTL_CHILD_SDL_ORIENTATIONS=LandscapeLeft` starts it turned the other way: the launcher and the game screen keep the same centred area with the camera on either side. Neither a turn nor the fold can be driven without Xcode's window (DeviceHub; `devicectl device orientation set` turns nothing), so the fold itself was not seen: only the sizes were computed and tested (`cargo test window`). The game window is borderless, which keeps the status bar hidden and defers the home-swipe gesture; checked on the iPad Pro 11-inch and iPhone 18 Pro simulators (no status bar, the game fills the safe area).

## On a real iPad (not tried yet)

To check with a Pencil: hover over the map with a tool held (the ghost follows, and goes when the Pencil is lifted away), tap, hold still (right click), drag a path, rest the palm while drawing. With the fingers: pan, pinch, twist, double tap, drag a path with a finger before the Pencil is used, then pan with a finger after it.

CI also builds the device app (`aarch64-apple-ios`, `ios/build.sh device`) and keeps it 3 days as the artifact `rustyzoo-ios-device` of the `ios` job: unsigned, with no game files. It is not installable as it is: sign it with your own Apple developer account (a free account installs on one's own devices for seven days). Download and unzip the artifact (or build it yourself: `rustup target add aarch64-apple-ios`, `ios/build.sh device`), then on a Mac with Xcode:

```sh
APP=RustyZoo.app                                   # the unzipped artifact
cp MyProfile.mobileprovision "$APP/embedded.mobileprovision"   # a profile of your account for com.rustyzoo.game and your iPad
security cms -D -i "$APP/embedded.mobileprovision" > profile.plist
/usr/libexec/PlistBuddy -x -c 'Print :Entitlements' profile.plist > entitlements.plist
# The profile's iCloud keys are taken out. A profile that allows iCloud Documents for this container
# gets the app's own values back (ios/RustyZoo.entitlements); any other signs without iCloud (off).
key() { /usr/libexec/PlistBuddy -c "Print :com.apple.developer.$1" entitlements.plist 2>/dev/null; }
services=$(key icloud-services); containers=$(key icloud-container-identifiers); games=$(key game-center)
for k in icloud-container-identifiers ubiquity-container-identifiers icloud-services; do
  /usr/libexec/PlistBuddy -c "Delete :com.apple.developer.$k" entitlements.plist 2>/dev/null
done
if echo "$services" | grep -qxE ' *(CloudDocuments|\*)' && echo "$containers" | grep -qxE ' *(iCloud\.com\.rustyzoo\.game|iCloud\.\*|\*)'; then
  /usr/libexec/PlistBuddy -c 'Merge ios/RustyZoo.entitlements' entitlements.plist
fi
# Game Center only when the profile has it.
[ -n "$games" ] || /usr/libexec/PlistBuddy -c 'Delete :com.apple.developer.game-center' entitlements.plist 2>/dev/null
codesign --force --sign "<identity>" --entitlements entitlements.plist "$APP"   # `security find-identity -v -p codesigning`
xcrun devicectl device install app --device <id> "$APP"                         # `xcrun devicectl list devices`
```

Before the first install:

- Turn on Developer Mode on the iPad (Settings > Privacy & Security > Developer Mode, then restart). The switch only appears after Xcode has seen the iPad: connect it to the Mac and trust the Mac first.
- With a free account, trust the developer on the iPad (Settings > General > VPN & Device Management) before opening the app.
- `devicectl` needs Xcode 15 or later on the Mac and iOS 17 or later on the iPad.
- On a Mac reached over SSH, `codesign` may fail with `errSecInternalComponent`: the login keychain is locked to the SSH session. Run it from the logged-in session on the Mac.

The bundle identifier `com.rustyzoo.game` must be one your profile allows: if it is not, change `CFBundleIdentifier` in the app's `Info.plist` to the one of the profile before signing. Publishing needs a paid account and the store's rules for an app that needs the player's own copy of a commercial game, which are not settled (#253).

The app's `Info.plist` sets `ITSAppUsesNonExemptEncryption` to `false` (no non-exempt encryption), so App Store Connect skips the export-compliance question.

## App Store upload

`ios/build.sh` also writes `RustyZoo.app.dSYM` next to the app (the release build keeps line tables for it). With `IDENTITY` (an Apple Distribution identity) and `PROFILE` (the App Store provisioning profile) set, `ios/build.sh device` builds the `store` feature (as the Mac App Store build), puts `target/THIRD-PARTY-NOTICES.txt` in the app, signs it and packs `RustyZoo.ipa` (with `Symbols/<UUID>.symbols` made from the dSYM; `BUILD` sets `CFBundleVersion`, the version by default). The store build is signed with an explicit entitlements set (not the profile's own, which carry wildcards and development values the store refuses): `ios/RustyZoo.entitlements` plus the application identifier and team identifier (the team read from the profile), `icloud-container-environment` Production and `get-task-allow` false. It also writes the `DT*` keys Xcode adds (`DTPlatformName`, `DTSDKName`, `DTXcode`, ...) into `Info.plist` from the toolchain, which must have the iOS 26 SDK (Xcode 26): the `ios-store` job runs on `macos-26` and stops early on an older SDK.

The job `ios-store` of `release.yml` (on a tag, or run by hand) does it with the keychain steps of the Mac App Store job, then validates and uploads the ipa with `altool --type ios`. It uses the secrets `MAS_APP_P12`, `MAS_P12_PASSWORD`, `ASC_KEY_ID`, `ASC_ISSUER_ID`, `ASC_KEY_P8` and `APPLE_TEAM_ID` of that job, plus `IOS_PROFILE`: the base64 of the "RustyZoo iOS App Store" profile (`base64 -i RustyZoo_iOS_App_Store.mobileprovision`). Without one of them it ends green with a notice. `CFBundleVersion` is `<run number>.<run attempt>`: a build of a version already uploaded by hand with a greater build number (such as `2026.12.1902`) needs `BUILD` raised, or a new version.

## Known limits

On an iPhone the game's buttons are small (see above). The icon is the compiled `AppIcon.icon` (`Assets.car`) with the 120 and 152 pixel PNGs older systems and the store read. The device build is ready for a store upload except for signing: SDL is built without its camera (no camera purpose string), the bundle declares its Bluetooth use (game controllers) and its `UserDefaults` use, and carries the keys and `PkgInfo` Xcode writes.
