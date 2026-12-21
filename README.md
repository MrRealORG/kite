# KITE

KITE 0.4.0 is a Windows 10/11 x64 preview. KITE Core runs seven specific APK builds without a virtual machine. Other standalone APKs can use a dedicated Google Android Emulator. Neither path uses AndroidLite. Existing AndroidLite installations are left alone.

![KITE Discover](kite/store-preview.png)

## Try it

Extract the entire portable ZIP and start kite.exe. Windows needs WebView2 and the system curl.exe. Choose **Get** for Expression Evaluator, enter 2+3*4 and press Enter. Expect 14. Open the Library to launch it offline or remove its downloaded package. Save bookmarks from a title's details.

Use Ctrl+K for search and Ctrl+O for an APK. Drag and drop works too. To put KITE on your desktop, open **Settings → Add KITE**. For a Core title, select its name and choose **Add to desktop**. For Android apps, use the monitor icon in Library. Windows shortcuts point to this copy of kite.exe, so extract it to a permanent folder first.

## Open APKs beyond the catalog

1. Enable CPU virtualization and Windows Hypervisor Platform on the PC. Restart after changing these settings. For setup, install a 64-bit JDK 17 or 21 or use Android Studio’s bundled Java runtime. KITE checks the standard Android Studio folder.
2. Select **Settings → Set up Android**. A PowerShell window explains the download. Type YES to continue, then review Google's SDK licenses. Setup downloads several GB under %LOCALAPPDATA%/Kite/Runtime. It uses Google command-line tools, Android Emulator, platform tools, build tools 35.0.0 and the Android 15 Google APIs x86_64 image. KITE does not distribute these packages. See [Google's SDK terms](https://developer.android.com/studio) and [emulator acceleration](https://developer.android.com/studio/run/emulator-acceleration).
3. Choose **Open APK**. Review the prompt before installing or updating an app. Only use APKs you trust. KITE runs a single virtual device named KITE_35 on emulator-5580. The first boot may take several minutes. Reopening an identical file reuses its installed package when present. Keep that window running for faster launches. The Android apps share that window and virtual device. Use Android Settings inside the emulator to uninstall. The launcher remembers package names locally and may still list uninstalled apps.
4. For double-clicks, choose **Settings → Register KITE**, then set KITE as the default for .apk in Windows. This adds per-user application registration. Alternatively, use Windows Open with and choose kite.exe. Re-register if you move the folder.
5. If you have rendering problems, close the emulator and choose **Settings → Graphics → Software** before restarting. Software rendering can reduce frame rates. For boot errors check %LOCALAPPDATA%/Kite/Runtime/emulator.log.

## Compatibility

- Expression Evaluator and Bad Pixel Detector run selected methods from classes.dex through a limited Rust interpreter. KITE supplies the desktop controls. Each expression has a fresh state. Variables across calculations, arbitrary Java classes and the full Android activity lifecycle are unsupported.
- Backgammon Clock, Block'Buster, Accelerrace, Lona and Space Trader Classic use offline HTML and scripts from their APKs. KITE opens those assets in a separate WebView2 process with a per-title profile and no Tauri command bridge.
- Core pins the version, size and SHA-256 of every store APK. Other standalone APKs are offered to Android after user confirmation. Split packages, expansion files, ARM-only games, Play Integrity checks, newer Android versions, apps requiring the Play Store and games with anti-cheat may be incompatible. Touch-only games have no universal keyboard mapping. Windows startup and frame rates have not been verified.

See [observations](COMPATIBILITY.md), [build and credits](kite/README.md) and [contributing](CONTRIBUTING.md). For sponsorship proposals use the issue tracker. Any paid listing must be labeled Sponsored and meet the same compatibility checks. No paid placement is active.

Original KITE code is licensed under [Apache 2.0](LICENSE). Third-party assets and names retain their own terms. No affiliation with the listed apps is implied.
