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

