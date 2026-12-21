# Testing KITE

Use the compatibility issue template on GitHub, or open a pull request adding one row to COMPATIBILITY.md. Keep results scoped to a particular app version, platform, runtime, renderer and test. Never commit APKs, user accounts, device IDs or logs containing private paths. Report crashes without including secrets.

Record launch time separately for a cold and warm start. Identify the last working screen. For apps, complete a task, save and reopen. For games, test movement and a second simultaneous input, audio and a full playable session. Report frame times only if measured and describe the tool and duration. A title screen alone is a partial result.

For code changes use Node 22 and stable Rust on Windows. From kite/ run npm ci, npx tauri icon app-icon.png, npm run build, then cargo test --manifest-path src-tauri/Cargo.toml. For the optional UI checks, install Python Playwright and its Chromium browser and run python scripts/store_check.py. This exercises the built frontend with mock engine state. Test the installed Windows app separately.

Catalog updates should include an upstream package link, exact version, matching x86-64 or universal ABI, source and icon hashes verified against the F-Droid index, and an explanation of redistribution rights. Do not change test labels for promotions.

## KITE Core

From kite/, run these checks with Python Playwright and Chromium installed. The last step downloads just the seven pinned APKs into an ignored test folder and exercises their controls in Chromium. Omit --download to use existing files named as in src/catalog.json. The probe reads the original APKs directly.

```sh
cargo test --manifest-path core/Cargo.toml
cargo build --manifest-path core/Cargo.toml --example probe
python scripts/core_check.py core/target/fixtures --download
```

For a new web title, confirm the APK carries its own offline web entry point. Set core to its asset directory with a trailing slash and supply controls in the catalog. Add a reproducible input test. On Windows, verify a first launch, reopen from cache, local APK import, independent close and keyboard controls without a running Android VM. Keep the hash checks, content policy and process boundary intact.

The original profile DEX decoder is private to the two pinned utility builds. Review bytecode, bounds, object layouts, host methods and resource IDs before any profile change. Never add a digest to bypass a compatibility failure. Test negative and oversized inputs and retain per-request limits. The desktop UI supplies the controls for these two profiles.

## General runtime

Build test fixtures from kite/ with Zig 0.14.1 (for Prism), a JDK, zip and Android build tools 35.0.0. These are developer dependencies only. The script creates a temporary signing key for each build. Keep generated APKs out of the repository.

```sh
export TOOLS="$ANDROID_HOME/build-tools/35.0.0"
export ANDROID_JAR="$ANDROID_HOME/platforms/android-35/android.jar"
bash samples/build.sh
cargo build --manifest-path core/Cargo.toml --example probe
python scripts/runtime_check.py
```

Pass a trusted local copy of org.vi_server.red_screen_3.apk as the optional last argument to include the independent smoke test. An optional second path to com.tmendes.dadosd_4.apk exercises the Generate button. Set KITE_REQUIRE_WEBGL=1 to assert WebGL in addition to the forced Canvas fallback. The network test checks denial by default. Set KITE_TEST_NET=1 only for trusted fixtures to permit the probe to read GitHub Zen without a dialog. This variable has no effect on the desktop player.

Keep app names out of the generic engine. Test alternative package names, malformed headers, empty files, missing Android calls, saved state and bounded execution.
