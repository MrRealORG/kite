# KITE

A Windows 10/11 x64 preview for launching a small subset of Android applications. KITE 0.6 uses its own Rust interpreter and Windows WebView2 for the display. There is no AndroidLite, Google Emulator, SDK, JDK, system image, adb or virtualization requirement for users. This version leaves previous SDK or emulator installations alone.

![KITE Discover](kite/store-preview.png)

## First run

1. Extract the whole ZIP to a permanent folder. Keep WebView2Loader.dll beside kite.exe. Start kite.exe.
2. Choose **Open APK** and select **Examples/Orbit-Tap.apk**. Tap the target or aim with WASD or the arrows and press Space. For a custom tap binding, press F2, click a spot, then press a letter or number. F2 then Delete clears bindings.
3. Open **Examples/Pocket-Counter.apk**, count a few taps and reopen the app to check its saved value. Both examples are normal development APKs built from [source](kite/samples). They are outside the store catalog and have no dedicated loader profiles.
4. Use **Settings → Register KITE** and select KITE for .apk in Windows Default apps. Alternatively choose Open with on an APK and select kite.exe. Use **Settings → Add KITE** for the launcher shortcut. In Library, use the monitor icon for imported apps or select a store title and choose **Add to desktop**.

## Try the new demos

* Open **Examples/Prism.apk**. Space reverses the rotating crystal. The APK uses a compiled ARM64 shared library to calculate the rotation and face shading. Rust translates a narrow set of straight-line integer instructions to interpreted register operations. Only simple JNI exports with integer arguments and results can work. Memory access, native dependencies, JNI environment calls and general ARM programs are unsupported.
* The 3D path handles a subset of GL10 with 480 × 760 rendering, matrices, solid colors and float vertex arrays for triangles. WebGL uses depth testing. The Canvas fallback approximates depth by sorting faces and can show seams or incorrect overlaps.
* Open **Examples/Online.apk**, click **Get a quote** and review the Windows prompt. Only an HTTPS GET to https://api.github.com/zen is available. The app must declare INTERNET and the user must approve each request. KITE uses Windows system curl with a 10 second timeout, no redirect following and a 4 KiB response limit. The endpoint sees the request and IP address. APK callbacks run sequentially with a small limit. There is no general threading API.

## What runs

The local APK path reads a compiled Android manifest, selects a launcher activity, resolves a subset of compiled resources and interprets selected DEX instructions. It translates supported Android calls to an in-memory view tree and Canvas drawing commands. It handles simple widgets, click callbacks, touch, key-down events, integer and boolean preferences and a short synthesized beep. It supports a single DEX file up to 8 MiB in an APK up to 64 MiB. A matching size does not ensure compatibility.

The seven store builds retain their existing profiles. Five use embedded offline web content. Two run selected DEX methods with custom controls. Store APKs download from F-Droid using the Windows system curl and are checked against pinned SHA-256 values. Local builds are cached separately by hash. Their publisher signatures are not verified. Use only trusted files. Removing a download leaves player preferences in place.

KITE does not implement the full Android framework, ART, general native execution, multidex, split packages, Play services, unrestricted networking, OpenGL ES 2/3 or Vulkan. Most modern Android apps and 3D games will fail. Unsupported calls can stop an app after launch. Some window and power APIs have no effect. Performance and Windows compatibility remain unverified.

See [test observations](COMPATIBILITY.md), [build and credits](kite/README.md) and [contributing](CONTRIBUTING.md). Sponsors may propose clearly labeled placements. There are no active sponsored listings.

Original KITE code is licensed under [Apache 2.0](LICENSE). Third-party assets and names retain their own terms. No affiliation with listed apps is implied.
