# Compatibility observations

## KITE 0.6.0 on Linux x64 and Chromium

All seven pinned tests below and the Red Screen check passed again. The four sample APKs exercise the generic path. Prism rendered through WebGL with SwiftShader and separately with WebGL disabled. Its two compiled JNI functions drive animation and shading. Online displayed a live GitHub Zen response in the opted-in test harness. A separate run confirmed default denial. No physical Windows, driver or frame rate tests were performed.

### Additional independent F-Droid APKs

The loader read 16 APKs checked against the F-Droid index SHA-256 values. Only DadosD reached the launcher activity UI and completed a click on Gerar Dados. Its clipboard is private to the app session. This is partial support. The other rows show the first observed limitation for that build. No third-party APKs are bundled.

| App and version | F-Droid filename | Result |
| --- | --- | --- |
| Text Launcher 1.4.1 | ademar.textlauncher_10.apk | No supported onCreate method |
| Clock31 1.0.3 | com.dosse.clock31_5.apk | No launcher activity. Choose a complete APK with a home screen entry. |
| Balance the Ball 1.1.0 | com.jeffliu.balancetheball_4.apk | KITE does not implement Landroid/hardware/SensorManager;.getDefaultSensor yet. |
| Tiny Music Player 1.3 | com.martinmimigames.tinymusicplayer_4.apk | KITE does not implement Landroid/content/Intent;.setType yet. |
| Page 1.2 | com.page.bizzle_2.apk | Unsupported DEX opcode 0x16 in &lt;init&gt; |
| DadosD 20160914_V4 | com.tmendes.dadosd_4.apk | Main screen opens |
| Signboard: big text display 1.4 | com.veszelovszki.signboard_7.apk | KITE does not implement Landroid/content/res/Resources;.getDisplayMetrics yet. |
| Box Breathing 1.0.8 | dev.cosmoslab.boxbreathing_10.apk | KITE does not implement Landroid/os/Looper;.getMainLooper yet. |
| Sleep Timer 1.6.3 | fr.smarquis.sleeptimer_16300.apk | No launcher activity. Choose a complete APK with a home screen entry. |
| Bouncy 0.0.1 | io.github.ebraminio.bouncy_1.apk | Unsupported DEX opcode 0x16 in &lt;init&gt; |
| API Flow 1.0.4 | io.github.jeffin_v.apiflow_5.apk | KITE does not implement Ljava/util/concurrent/Executors;.newSingleThreadExecutor yet. |
| Cat Hunt 1.7 | io.github.xtratter.cathunt_8.apk | KITE does not implement Landroid/app/Activity;.setVolumeControlStream yet. |
| FakeBlankScreen 2.1.3 | net.tlfoxhuman.fakeblankscreen_6.apk | KITE does not implement Ljava/lang/Object;.getClass yet. |
| Heading Calculator 1.3 | org.debian.eugen.headingcalculator_4.apk | KITE does not implement Landroid/app/Activity;.getLayoutInflater yet. |
| Ethic Notes 1.0.2 | org.jpi59.ethicnotes_3.apk | Unsupported DEX opcode 0x16 in &lt;init&gt; |
| Patolli 1.1 | ru.henridellal.patolli_2.apk | KITE does not implement Landroid/preference/PreferenceManager;.getDefaultSharedPreferences yet. |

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
