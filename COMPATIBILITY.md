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

## KITE 0.5.0 • generic DEX path

All three tests used real APK archives with no catalog profile. The Linux Rust probe served the same renderer, content policy and event handler used by the Windows player. Chromium ran the UI checks.

| APK | Observation |
| --- | --- |
| [Red Screen](https://f-droid.org/packages/org.vi_server.red_screen/) 1.2, code 3 | The launcher activity inflated the layout and set the background to #ff0000. Brightness, wake locks and overlays were not applied. |
| Pocket Counter, sample | Counted to three, reloaded with three retained and reset to zero. Tested a DEX listener and an XML handler. |
| Orbit Tap, sample | Verified the drawn cursor and target after keyboard movement, Space, a direct pointer tap and an F2 mapping. Sound output was not measured. |

Red Screen APK SHA-256 is 70e9b8490e5303210b93c7505e05f6b04724f20a426f5ac20c5d677b9147d085. F-Droid 2.0.3 itself was rejected. The import harness verified hash-based reopening, changed-cache rejection and removal. Desktop commands were simulated in launcher tests. The Windows binary was cross-compiled on Linux. Actual Windows launch, Explorer registration, desktop shortcuts, timing, sound and GPU behavior still need on-device testing.
