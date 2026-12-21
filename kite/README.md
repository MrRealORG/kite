# Building KITE 0.4.0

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

Core 0.2 is embedded in the 0.4 launcher. The historical application identifier is kept to preserve existing bookmarks and cache paths. A package removal leaves player settings and saves in %LOCALAPPDATA%/Kite/Players. APKs are downloaded separately. The Core loader verifies the pinned archive bytes before decoding, then serves resources to a per-title WebView2 window. The bytecode decoder assumes those exact inputs. Do not use it as a general DEX parser.
## Credits

Animated parts from React Bits (ShinyText, GradientText, SpotlightCard, StarBorder, ClickSpark,
CountUp; MIT + Commons Clause). Toggles, loader and buttons follow Uiverse-style CSS; cards and
layout follow Watermelon UI dashboards.

The Store uses Inter (SIL OFL), Lucide icons (ISC and MIT) and F-Droid package metadata and app icons. Names and icons belong to their respective projects. Source paths and SHA-256 values are recorded in src/catalog.json, relative to https://f-droid.org/repo/. Index snapshot SHA-256 is 2e29fa42ff2289f5c637581b6f7e1a86e9a1d31ce226375088c706b12184a4e6. The catalog is static. If upstream removes a version, refresh the pins before offering it again. Cached files are under the Tauri app cache directory in store/.
