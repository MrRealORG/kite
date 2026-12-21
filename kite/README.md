# Kite

KITE Core, storefront and AndroidLite control panel, on Windows 10 (2004+) and 11.

- KITE Core opens four pinned APK builds directly (see the [project overview](../README.md)). For other packages, double-click an `.apk`, `.xapk`, `.apks` or `.apkm`: Kite reads it, installs it, checks that
  Android really has it, and opens it in its own window. If the same app is already installed,
  it just opens it. On a failure the kite's string snaps and the reason is shown in plain words.
- The panel: start or stop Android, your apps (open, uninstall, search), Engine settings
  (Window or Full screen apps, copy and paste, file sharing, ARM apps, memory for Android,
  pause when idle, adb), and Look (animations Full / Light / Off, sky, accent colour, compact).
- Drop an APK anywhere on the panel to install it.

Standard app management uses a `dsa` command (`status`, `apps`, `settings`,
`apk-info`, `install --progress`, `launch`), so the engine stays the one source of truth.

## Light on old PCs

- Tauri 2 + WebView2 (already in Windows), not Electron. Front end ~140 KB gzipped.
- One Kite process: a second double-click hands its file to the running one.
- Animations are CSS and one small SVG loop (no WebGL). On PCs with 2 cores or 2 GB, Kite starts
  in Light motion; Off draws still frames.
- The installer window closes itself after the app opens (can be turned off in Look).
- Note: an open WebView2 window costs roughly 60-120 MB of RAM (not measured on our side yet).
  Kite is only open while you install or change settings; apps run without it.

## Build

GitHub Actions: `.github/workflows/kite.yml` builds `kite.exe` and the NSIS installer.

By hand on Windows (Node 22, Rust stable):

```
cd kite
npm ci
npx tauri icon public/app-icon.svg
npx tauri build
```

`npm run dev` runs the front end in a browser with sample data. Try
`?mode=install`, `?mode=install&demo=error` and `?mode=install&demo=installed`.

`KITE_DSA` points Kite at a `dsa.exe` elsewhere; otherwise it uses `dsa.exe` beside `kite.exe`,
then `dsa` on PATH.

## Credits

Animated parts from React Bits (ShinyText, GradientText, SpotlightCard, StarBorder, ClickSpark,
CountUp; MIT + Commons Clause). Toggles, loader and buttons follow Uiverse-style CSS; cards and
layout follow Watermelon UI dashboards.

The Store uses Inter (SIL OFL), Lucide icons (ISC and MIT) and F-Droid package metadata and app icons. Names and icons belong to their respective projects. Source paths and SHA-256 values are recorded in src/catalog.json, relative to https://f-droid.org/repo/. Index snapshot SHA-256 is 2e29fa42ff2289f5c637581b6f7e1a86e9a1d31ce226375088c706b12184a4e6. The catalog is static. If upstream removes a version, refresh the pins before offering it again. Cached files are under the Tauri app cache directory in store/.

Additions to this preview include the Rust downloader, KITE Store, graphics report, and opt-in Lunaria test launcher. See the top-level README for scope and limitations.
