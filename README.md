# KITE

A Windows 10 (2004+) and Windows 11 x64 desktop app for browsing, importing and testing Android apps. Experimental developer preview.

![Storefront preview with simulated engine status](kite/store-preview.png)

## What runs where

- **Store** lists 15 pinned F-Droid apps and games. Search with Ctrl+K. Select a title for version, size, source and saved items. Get downloads the APK, checks its size and SHA-256 in Rust, and opens the standard installer. A listing carries no compatibility guarantee. The desktop interface can open without Android.
- **Library** keeps the animated sky, engine setup, app management and settings. The normal launcher and APK associations use [DSA / AndroidLite](https://github.com/thisisthepy/desktop-subsystem-for-android), a separate runtime. A portable build does not register Windows file associations. For driver errors, use Settings → Graphics report → Check graphics. Supported DSA versions can compare Auto, Native and Dozen. CPU rendering may be slow.
- **Test lab** launches a trusted local APK in a separate, user-selected [Lunaria](https://github.com/yui0/lunaria/releases) Windows x64 distribution. Extract that distribution first. Or open a store listing and select Test with Lunaria for a checked catalog download. KITE does not bundle Lunaria or sandbox that process. Only select trusted executables and packages. A process starting does not establish compatibility.

This branch was cross-compiled on Linux. Windows app execution and performance are unverified. Browser preview uses sample state. See [build instructions](kite/README.md), [testing and contributions](CONTRIBUTING.md) and [test findings](COMPATIBILITY.md).

## Sponsorship

Developers may propose a clearly labeled **Sponsored** placement through a repository discussion or issue. No paid placement is active. Sponsors cannot buy a compatibility result, bypass package checks or influence test reports.

## License and credits

Original KITE code follows the [Apache 2.0 license](LICENSE) declared in the Rust manifest. Third-party components, artwork and trademarks retain their respective terms. See [credits](kite/README.md). No affiliation with the listed apps is implied.
