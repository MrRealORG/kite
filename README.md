# KITE

A Windows 10 (2004+) and Windows 11 x64 desktop app for browsing, importing and testing Android apps. Experimental developer preview.

![Storefront preview with simulated engine status](kite/store-preview.png)

## KITE Core 0.1 in the 0.2.0 desktop preview

Select **Instant** and then **Play**. KITE fetches the selected APK from F-Droid on first launch. It checks the pinned bytes, reads the offline web game from the APK in memory, and starts a separate WebView2 window with a per-title profile under %LOCALAPPDATA%/Kite/Players. The web game has no Tauri command bridge. The same route handles an exact matching APK opened from the file picker, drag and drop, or a file association.

This first backend runs the embedded web content of four specific APK versions. It does not run Java, DEX, native libraries or Cordova plugins. It skips Android's application lifecycle. Saves are separate from AndroidLite. Updated or repackaged files follow the standard AndroidLite route. Play needs no AndroidLite setup, Lunaria, or running virtual machine.

| Game | Controls |
| --- | --- |
| Block'Buster | Enter to start, arrow keys to move, Space to pause |
| Accelerrace | A/D or left/right arrows to steer |
| Lona | Select Play and use Space or click to turn |
| Space Trader Classic | Click the title screen and create a commander |

## What runs where

- **Store** lists 19 pinned F-Droid apps and games. Search with Ctrl+K. Select a title for version, size, source and saved items. Get downloads the APK, checks its size and SHA-256 in Rust, and opens the standard installer. A listing carries no compatibility guarantee. The desktop interface can open without Android.
- **Library** keeps the animated sky, engine setup, app management and settings. Other APKs use [DSA / AndroidLite](https://github.com/thisisthepy/desktop-subsystem-for-android), a separate runtime. A portable build does not register Windows file associations. For driver errors, use Settings → Graphics report → Check graphics. Supported DSA versions can compare Auto, Native and Dozen. CPU rendering may be slow.
- **Test lab** launches a trusted local APK in a separate, user-selected [Lunaria](https://github.com/yui0/lunaria/releases) Windows x64 distribution. Extract that distribution first. Or open a store listing and select Test with Lunaria for a checked catalog download. KITE does not bundle Lunaria or sandbox that process. Only select trusted executables and packages. A process starting does not establish compatibility.

This branch was cross-compiled on Linux. Windows app execution and performance are unverified. Browser preview uses sample state. See [build instructions](kite/README.md), [testing and contributions](CONTRIBUTING.md) and [test findings](COMPATIBILITY.md).

## Sponsorship

Developers may propose a clearly labeled **Sponsored** placement through a repository discussion or issue. No paid placement is active. Sponsors cannot buy a compatibility result, bypass package checks or influence test reports.

## License and credits

Original KITE code follows the [Apache 2.0 license](LICENSE) declared in the Rust manifest. Third-party components, artwork and trademarks retain their respective terms. See [credits](kite/README.md). No affiliation with the listed apps is implied.
