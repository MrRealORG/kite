# Compatibility observations

## KITE Core • Linux x86-64 and headless Chromium

The Rust loader served resources from these exact F-Droid APKs with the desktop content policy. The checks used a 480 × 760 viewport. They verify startup and an interaction. Windows WebView2, long sessions, audio, saved games and frame rates still need testing.

| APK | Version | Interaction observed |
| --- | --- | --- |
| org.asafonov.blockbuster | 1.6 | Enter started a game and the right arrow moved the paddle |
| org.asafonov.accelerace | 0.12 | A moved the car left |
| io.github.lufte.lona | 1.0.2 | Play opened the game and Space reversed direction |
| io.github.lunchwine.spacetraderclassic | 0.9.5 | Created a commander and reached System Info |
| dudeofx.eval | 1.2 | Arithmetic, precedence, square root, invalid expression and keypad |
| tk.al54.dev.badpixels | 0.2 | Click and Space cycled all eight colors |
| nl.hansdezwart.bgclock | 1.7 | Opened settings and changed the per-player time toggle |

## Android Emulator backend in 0.4.0

Android build tools 35.0.0 on Linux read the actual F-Droid 2.0.3 APK as org.fdroid.fdroid. A simulated emulator and adb tested the Rust command flow, first-install confirmation, reuse of a previously installed package, software graphics selection and refusal to use a differently named emulator. The UI tests used mocked desktop commands. The setup, shortcut and registration scripts passed PowerShell syntax parsing.

Pending on a physical Windows PC are SDK setup, file associations, shortcut creation and invocation, emulator boot, APK installation, real Android launch and game performance. F-Droid is an inspection sample only.
