# Fork-only files

Files in this folder and the `fork-testflight*.yml` workflows exist only in `scowalt/RustyZoo`. Upstream does not have them.

## TestFlight

The [TestFlight workflow](../.github/workflows/fork-testflight.yml) builds, signs and uploads the iOS and macOS apps. It runs on pushes to `master` (except documentation-only changes), including the daily upstream sync. TestFlight builds stop opening 90 days after upload, so scheduled runs on the 1st and 15th of each month keep a current build available.

The iOS build uses upstream's App Store script (`ios/build.sh device` with the `store` feature) with the bundle ID `com.scowalt.rustyzoo` instead of `com.rustyzoo.game`. The store build leaves out the intro movies. iCloud save sync and Game Center are off, because the profile grants neither, so the workflow replaces `ios/RustyZoo.entitlements` before the build.

The workflow runs only in `scowalt/RustyZoo` and reads its secrets from the `testflight` environment, which only `master` can use.

### Automatic retries

If GitHub reports that it couldn't assign a hosted runner, [the retry workflow](../.github/workflows/fork-testflight-retry.yml) reruns only the affected uploads in the latest TestFlight run on `master`. For example, if iOS already uploaded and macOS never got a runner, only macOS retries. A cancellation by a user or a failure on a runner never triggers a retry.

GitHub can post a failure annotation after an upload ends. For uploads with no runner and no steps, the workflow waits up to two minutes for those annotations. It checks both uploads together and skips any that still have no failure reason.

After 24 attempts, including the first run and any manual retries, the retry workflow reports an error if an upload still needs a runner.

### Experimental exhibit fences

Only the fork's iPhone and iPad TestFlight builds offer [tap-to-build exhibit fences](../docs/ios.md#tap-to-build-exhibit-fences). Dragging remains the default. In your zoo, open **Game Options**, tap **Experiments**, and turn on **Tap to Build Exhibit Fences**. The change takes effect immediately and also appears in the Settings app under **RustyZoo**. Tap the corners, then the gold checkmark to build.

### Signing

`fork/appstore` needs an App Store Connect team API key in `ASC_KEY_ID`, `ASC_ISSUER_ID` and `ASC_KEY_PATH`.

1. `fork/appstore ids` registers the App ID `com.scowalt.rustyzoo`.
2. In App Store Connect, create the app with that bundle ID and add yourself to an internal testing group.
3. `fork/appstore signing` writes the certificate and the App Store profile to `~/.config/rustyzoo/signing`. Apple limits how many Apple Distribution certificates a team can have, and Scott's apps share three, so the script does not create one. It uses the live certificate with the latest expiry whose key is in another app's `~/.config/*/signing/distribution.key`.
4. `fork/appstore secrets` stores the key, the certificate and the profile in the `testflight` environment.

`fork/appstore renew` repeats steps 3 and 4 when the profile has changed, and prints nothing otherwise. A monthly bb automation runs it from `origin/master`.
