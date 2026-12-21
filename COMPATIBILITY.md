# Compatibility

## KITE 0.7.0 on Linux x64 (core probe)

The Rust core probe loaded 50 F-Droid APKs: 31 from earlier rounds and 19 new ones. A scripted pass then tapped up to eight clickable views in each app that opened and compared the screen before and after. These are headless Linux results at 480 × 760. Windows WebView2, sound, long sessions and frame rates were not tested on a device.

Status meanings:

* **works**: the app opened and taps produced the expected screen changes.
* **opens**: the app reached its first screen, but interaction was not confirmed.
* **partial**: the app opened, but taps stop it, taps have no effect, or drawing is blocked.
* **fails**: the app stops before its first screen.
* **N/A**: the APK has no launcher activity, so there is nothing to open.

Totals: 14 works, 17 opens, 13 partial, 4 fails, 2 N/A.

| App | Version | APK | Status | Reason |
| --- | --- | --- | --- | --- |
| 1toX | 1.00 | org.og8.a1tox_1.apk | opens | WebView content. Interaction unverified |
| 2048 Open Fun Game | 1.16.4 | org.andstatus.game2048_49.apk | partial | Opens a GLSurfaceView but issues no draw commands |
| Adnihilation | 1.0 | com.trianguloy.adnihilation_3.apk | works | Load random ad responds |
| API Flow | 1.0.4 | io.github.jeffin_v.apiflow_5.apk | works | Taps change the screen in two of seven tries |
| Balance the Ball | 1.1.0 | com.jeffliu.balancetheball_4.apk | opens | Custom canvas view. Keyboard tilt moved the ball in earlier tests |
| BallBreak | 1.8.1 | de.georgsieber.ballbreak_10.apk | fails | Fails to start: Class initializer of Landroidx/core/view/WindowInsetsCompat$Impl30; failed: java.lang.NullPointerException: Attempt to invoke getClass on a null object reference |
| Blitz: Fischer Chess Clock | 2.1.0 | net.leodesouza.blitz_210.apk | partial | Opens, but the screen stays empty. Drawing is blocked on RenderNode |
| BobBall | 1.17 | org.bobstuff.bobball_26.apk | works | Single Player opens the game screen |
| Bouncy | 0.0.1 | io.github.ebraminio.bouncy_1.apk | opens | Custom canvas view. Dragging moved the ball in earlier tests |
| Box Breathing | 1.0.8 | dev.cosmoslab.boxbreathing_10.apk | partial | Opens. Three taps did not change the screen |
| Cat Hunt | 1.7 | io.github.xtratter.cathunt_8.apk | works | The settings button opens its screen |
| Clock31 | 1.0.3 | com.dosse.clock31_5.apk | N/A | No launcher activity, so there is no home screen entry to open |
| CountAway | 1.2.9 | com.santiagorodriguez.countaway_18.apk | works | Counter buttons update the screen |
| Crossword | 1.26 | org.billthefarmer.crossword_126.apk | opens | Two tapped controls did not change the screen |
| DadosD | 20160914_V4 | com.tmendes.dadosd_4.apk | works | Gerar Dados and Sobre change the screen |
| Dodge | 1.5.1 | com.dozingcatsoftware.dodge_10.apk | works | A menu tap changes the screen. Gameplay is unverified |
| Enchanted Fortress | 1.15 | hr.kravarscan.enchantedfortress_16.apk | partial | Opens. New Game and four other taps did not change the screen |
| Ethic Notes | 1.0.2 | org.jpi59.ethicnotes_3.apk | works | Note controls respond and change the screen |
| FakeBlankScreen | 2.1.3 | net.tlfoxhuman.fakeblankscreen_6.apk | opens | Blank screen by design |
| Giant Stopwatch | 1.31 | omegacentauri.mobi.simplestopwatch_31.apk | works | Start runs the stopwatch |
| Guess | 0.15 | ru.zxalexis.ugaday_15.apk | works | Put the number responds |
| Gurgle | 1.36 | org.billthefarmer.gurgle_136.apk | partial | Opens. Eight keyboard taps did not change the board |
| Hayago | 1.09 | com.biotstoiq.hayago_21.apk | works | Clock controls respond in one of three tries |
| Heading Calculator | 1.3 | org.debian.eugen.headingcalculator_4.apk | partial | Opens. Eight keypad taps did not change the screen |
| Japanese Traditional Time | 1.7.1 | com.aragaer.jtt_36.apk | opens | Empty window. No content was drawn |
| King Pong | 2.0.0 | com.kingalex.kingpong_8.apk | opens | WebView content. Interaction unverified |
| LifeMeter | 0.1.3 | dk.cocode.lifemeter_1003.apk | partial | Opens. Tapping Set birth date stops the app: java.lang.IllegalStateException: View can not be anchored to the the parent CoordinatorLayout |
| Micro Timer | 1.9 | dubrowgn.microtimer_9.apk | works | Timer buttons update the display |
| Minos | 1.0.4 | de.tcrass.minos_10004.apk | fails | Fails to start: org.greenrobot.eventbus.EventBusException: Subscriber java.lang.Class@8 and its super classes have no public methods with the @Subscribe annotation |
| MK 61/54 emulator | 3.3.1 | com.cax.pmk.ext_331.apk | works | Calculator keys update the display in one of two tries |
| Mobapp Game | v0.9.8 | io.github.vipaol.mobapp.game_24.apk | opens | SurfaceView game. No tap targets found |
| Numeric Riddle Generator | 2.1 | com.trianguloy.numericriddlegenerator_7.apk | fails | Fails to start: java.lang.NullPointerException: Attempt to invoke getPath on a null object reference |
| Open Chaos Chess | 1.9.9 | dev.corruptedark.openchaoschess_53.apk | partial | Opens. Tapping Solo Play stops the app: java.lang.NullPointerException: array access on null |
| Page | 1.2 | com.page.bizzle_2.apk | opens | No tap targets found. Text input worked in earlier tests |
| Patolli | 1.1 | ru.henridellal.patolli_2.apk | partial | Opens. Tapping One player stops the app: java.lang.NullPointerException: array access on null |
| PhoneFoneFun | 1.3 | com.quaap.phonefonefun_13.apk | partial | Opens. Tapping a keypad button stops the app: java.lang.ArrayIndexOutOfBoundsException: length=0; index=0 |
| PipePanic | 0.21 | org.olgsoft.apipepanic_21.apk | fails | Fails to start: java.lang.IllegalArgumentException: View android.widget.LinearLayout@28 is not a sliding drawer |
| Red Screen | 1.2 | org.vi_server.red_screen_3.apk | opens | Red background shown. Brightness and wake lock are not applied |
| RPN | 2.0.4 | com.ath0.rpn_18.apk | works | Keypad input updates the stack |
| Scribe4 | 1.2.1 | eu.veldsoft.scribe4_4.apk | opens | WebView content. Interaction unverified |
| Shopping List Calculator | 2.5 | io.github.buildsbyben.shoppinglistcalc_34.apk | partial | Opens. Tapping + Item stops the app: java.lang.NullPointerException: Attempt to invoke setOnClickListener on a null object reference |
| Signboard: big text display | 1.4 | com.veszelovszki.signboard_7.apk | opens | Canvas text view. Editing unverified |
| Simple Chess Clock | 2.12.0 | com.chessclock.android_31.apk | opens | The tap harness did not reach its four buttons |
| Sleep Timer | 1.6.3 | fr.smarquis.sleeptimer_16300.apk | N/A | No launcher activity, so there is no home screen entry to open |
| SolitaireCG | 4.1 | net.sourceforge.solitaire_cg_4010.apk | opens | Card table view opens. No tap targets found |
| Sudoku — Hand-drawn Puzzle | 1.3.2 | me.zakharenka.sudoku_1003002.apk | partial | Opens, but the screen stays empty. Drawing is blocked on RenderNode |
| Text Launcher | 1.4.1 | ademar.textlauncher_10.apk | opens | App list opens. No tap targets found |
| Tiny Music Player | 1.3 | com.martinmimigames.tinymusicplayer_4.apk | opens | Empty window. Playback unverified |
| Twist Cubee | 1.6.7 | io.github.zk_haunt.twistcubee_5.apk | partial | Opens. Eight taps did not change the cube |
| Worm 🐍 | 1000001.0-OPTIMIZED | S.N.A.K.E_1000001.apk | opens | Custom canvas view. No tap targets. Dragging drew a path in earlier tests |

The APK filenames refer to F-Droid downloads. No third-party APKs are bundled with KITE.

# Earlier releases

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
