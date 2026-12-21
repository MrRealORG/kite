# Building KITE 0.6.0

Use Windows 10 or 11 x64, Node 22, Rust stable, Visual Studio C++ build tools and WebView2. Run these commands from the kite directory.

```sh
npm ci
npx tauri icon app-icon.png
npm run build
cargo test --manifest-path core/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml
npx tauri build
```

The portable executable and NSIS installer are built under src-tauri/target/release. Browser previews show the real catalog. File selection, the offline library and launch require the desktop build. See [test instructions](../CONTRIBUTING.md).

Core 0.4 is embedded in KITE 0.6. The historical application identifier is retained for existing preferences and store downloads. Player state is kept under %LOCALAPPDATA%/Kite/Players. Local APK imports use a separate SHA-256 folder identity and a bounded Rust interpreter in core/src/runtime. The older profile decoder in core/src/dex.rs remains restricted to exact matching packages. See the root README for limitations.
## Credits

Animated parts from React Bits (ShinyText, GradientText, SpotlightCard, StarBorder, ClickSpark,
CountUp; MIT + Commons Clause). Toggles, loader and buttons follow Uiverse-style CSS; cards and
layout follow Watermelon UI dashboards.

The Store uses Inter (SIL OFL), Lucide icons (ISC and MIT) and F-Droid package metadata and app icons. Names and icons belong to their respective projects. Source paths and SHA-256 values are recorded in src/catalog.json, relative to https://f-droid.org/repo/. Index snapshot SHA-256 is 2e29fa42ff2289f5c637581b6f7e1a86e9a1d31ce226375088c706b12184a4e6. The catalog is static. If upstream removes a version, refresh the pins before offering it again. Cached files are under the Tauri app cache directory in store/.
