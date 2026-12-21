# KITE

A Windows 10/11 x64 preview for launching a small subset of Android applications. KITE 0.7 uses its own Rust interpreter and Windows WebView2 for the display. There is no AndroidLite, Google Emulator, SDK, JDK, system image, adb or virtualization requirement for users. This version leaves previous SDK or emulator installations alone.

![KITE Discover](kite/store-preview.png)

## First run

The KITE-0.7.0-Windows-x64.zip archive contains kite.exe, this README, COMPATIBILITY.md, CHANGELOG.md and LICENSE. It does not include example APKs.

1. Extract the whole ZIP to a permanent folder and start kite.exe. KITE needs the Microsoft Edge WebView2 Runtime, which Windows 10/11 normally already has.
2. In **Discover**, pick a title and choose **Get & open**. KITE downloads the APK from F-Droid, checks it against a pinned SHA-256 value and opens it. Downloads stay available offline in **Library**.
3. To try a local APK, download one listed as **works** in [COMPATIBILITY.md](COMPATIBILITY.md) from F-Droid, for example DadosD (com.tmendes.dadosd_4.apk). Open it with **Settings → Choose APK**, Ctrl O, or by dropping the file on the window. For a custom tap binding in a game, press F2, click a spot, then press a letter or number. F2 then Delete clears bindings.
4. Use **Settings → Register KITE** and select KITE for .apk in Windows Default apps. Alternatively choose Open with on an APK and select kite.exe. Use **Settings → Add KITE** for the launcher shortcut. In Library, use the monitor icon for imported apps or select a store title and choose **Add to desktop**.

The demo APKs (Orbit Tap, Pocket Counter, Prism and Online) are not shipped in the ZIP. Developers can build them from [kite/samples](kite/samples) with build.sh, which needs the Android build tools and a JDK.

## What changed in 0.7.0

* 50 F-Droid APKs were probed on Linux. 15 respond to taps, 18 open without confirmed interaction, 11 open with problems, 4 fail to start and 2 have no launcher activity. See [COMPATIBILITY.md](COMPATIBILITY.md) for each app.
* The player shows images from the APK's res/ and assets/ folders and bitmaps the app decodes, and lays out more of the standard widgets.
* The interpreter covers more of java.lang, java.util, java.text and the Android framework. An ARM64 interpreter with JNI and libc shims replaces the earlier straight-line translator.

## What runs

The local APK path reads a compiled Android manifest, selects a launcher activity, resolves a subset of compiled resources and interprets DEX bytecode. It translates supported Android calls to an in-memory view tree and Canvas drawing commands. It handles common widgets, click callbacks, touch, key-down events, preferences, SQLite and a short synthesized beep. A matching size does not ensure compatibility.

The seven store builds retain their existing profiles. Five use embedded offline web content. Two run selected DEX methods with custom controls. Store APKs download from F-Droid using the Windows system curl and are checked against pinned SHA-256 values. Local builds are cached separately by hash. Their publisher signatures are not verified. Use only trusted files. Removing a download leaves player preferences in place.

KITE does not implement the full Android framework, ART, general native execution, split packages, Play services, unrestricted networking, OpenGL ES 2/3 or Vulkan. Jetpack Compose screens that draw through RenderNode stay empty. Most modern Android apps and 3D games will fail. Unsupported calls can stop an app after launch. Some window and power APIs have no effect. The 0.7.0 results come from a headless Linux probe. Performance and Windows compatibility remain unverified on a device.

Network access is limited to an HTTPS GET to https://api.github.com/zen, for apps that declare INTERNET, after the user approves each request.

See [test observations](COMPATIBILITY.md), [build and credits](kite/README.md) and [contributing](CONTRIBUTING.md). Sponsors may propose clearly labeled placements. There are no active sponsored listings.

Original KITE code is licensed under [Apache 2.0](LICENSE). Third-party assets and names retain their own terms. No affiliation with listed apps is implied.
