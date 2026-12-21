# KITE

A Windows 10 and 11 x64 launcher for seven specific F-Droid APK builds. This 0.3.0 preview uses KITE Core directly. No AndroidLite, virtual machine, Google account or secondary engine is required. Existing AndroidLite installs are left alone.

![KITE Discover](kite/store-preview.png)

## Try it

Extract the entire portable ZIP and start kite.exe. Windows needs WebView2 and the system curl.exe. Choose **Get** for Expression Evaluator, enter 2+3*4 and press Enter. Expect 14. Open the Library to launch it offline or remove its downloaded package. Save bookmarks from a title's details.

Use Ctrl+K for search and Ctrl+O for an APK. Dragging an exact supported APK into KITE also works. The portable build leaves file associations alone. In Windows, choose Open with and select kite.exe for .apk files if desired.

## Compatibility

- Expression Evaluator and Bad Pixel Detector run selected methods from classes.dex through a limited Rust interpreter. KITE supplies the desktop controls. Each expression has a fresh state. Variables across calculations, arbitrary Java classes and the full Android activity lifecycle are unsupported.
- Backgammon Clock, Block'Buster, Accelerrace, Lona and Space Trader Classic use offline HTML and scripts from their APKs. KITE opens those assets in a separate WebView2 process with a per-title profile and no Tauri command bridge.
- The catalog pins version, size and SHA-256. KITE rejects other APKs, split packages and modified builds. It cannot run arbitrary Android apps, ARM libraries, Google Play services or commercial 3D games. Windows performance and graphics compatibility need testing.

See [observations](COMPATIBILITY.md), [build and credits](kite/README.md) and [contributing](CONTRIBUTING.md). For sponsorship proposals use the issue tracker. Any paid listing must be labeled Sponsored and meet the same compatibility checks. No paid placement is active.

Original KITE code is licensed under [Apache 2.0](LICENSE). Third-party assets and names retain their own terms. No affiliation with the listed apps is implied.
