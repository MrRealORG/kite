# KITE engineering checkpoint · 22 December 2026

This is work in progress after commit c32b2dea10774a10dbb20c4aa6724d08154cdf95. Version metadata still reads 0.6.0. See kite/README.md for building and CONTRIBUTING.md for the developer tests. The previously released archive does not contain these changes.

Rust now supports bounded ARM64 stack-relative loads and stores for 8, 16 and 32 bit values, indexed GL10 triangles, strips and fans, and more DEX instructions and Java and Android callbacks. Prism exercises stack access and indexed drawing. General ARM execution, OpenGL ES 2/3 and unrestricted networking are unsupported.

## APK probes

The first 16 rows repeat the previous batch. Six previous failures returned an initial view. Nine still fail. The last 15 rows include one existing store build. OPEN means the Rust probe returned a view model for /event/state on Linux. It is insufficient to establish that an app is usable. A blank or incomplete screen is possible. No Windows performance or launch verification has been done.

During development, keyboard tilt moved the ball in Balance the Ball. Dragging moved Bouncy and drew a path in Worm. Page accepted text and progress events. Patolli stopped on bitmap creation after One player. BobBall stopped on spinner selection after Single Player. Signboard editing and sustained play remain unverified. Some Android calls have placeholder behavior, including window flags, package queries, list adapters, audio and stack traces. Virtual sensors approximate input. Long sessions may exhaust allocation limits. Use only trusted APKs.

To reproduce, build the probe with the instructions in CONTRIBUTING.md and pipe /event/state followed by a newline to the probe with the APK path as its argument. The filenames below refer to F-Droid downloads. Third-party APKs are excluded.

| App | APK | First result |
| --- | --- | --- |
| Text Launcher 1.4.1 | ademar.textlauncher_10.apk | Ljava/util/Collections;.sort |
| Clock31 1.0.3 | com.dosse.clock31_5.apk | No launcher activity. Choose a complete APK with a home screen entry. |
| Balance the Ball 1.1.0 | com.jeffliu.balancetheball_4.apk | OPEN 4 views 2 draws |
| Tiny Music Player 1.3 | com.martinmimigames.tinymusicplayer_4.apk | Landroid/app/Activity;.startActivityForResult |
| Page 1.2 | com.page.bizzle_2.apk | OPEN 10 views 0 draws |
| DadosD 20160914_V4 | com.tmendes.dadosd_4.apk | OPEN 7 views 0 draws |
| Signboard: big text display 1.4 | com.veszelovszki.signboard_7.apk | OPEN 2 views 1 draws |
| Box Breathing 1.0.8 | dev.cosmoslab.boxbreathing_10.apk | Ljava/io/File;.mkdirs |
| Sleep Timer 1.6.3 | fr.smarquis.sleeptimer_16300.apk | No launcher activity. Choose a complete APK with a home screen entry. |
| Bouncy 0.0.1 | io.github.ebraminio.bouncy_1.apk | OPEN 1 views 1 draws |
| API Flow 1.0.4 | io.github.jeffin_v.apiflow_5.apk | Landroid/widget/LinearLayout$LayoutParams;.setMargins |
| Cat Hunt 1.7 | io.github.xtratter.cathunt_8.apk | Ljava/lang/String;.concat |
| FakeBlankScreen 2.1.3 | net.tlfoxhuman.fakeblankscreen_6.apk | OPEN 1 views 0 draws |
| Heading Calculator 1.3 | org.debian.eugen.headingcalculator_4.apk | Ljava/util/Arrays;.copyOf |
| Ethic Notes 1.0.2 | org.jpi59.ethicnotes_3.apk | Landroid/database/sqlite/SQLiteOpenHelper;.getReadableDatabase |
| Patolli 1.1 | ru.henridellal.patolli_2.apk | OPEN 6 views 0 draws |
| Worm 🐍 1000001.0-OPTIMIZED | S.N.A.K.E_1000001.apk | OPEN 2 views 0 draws |
| Simple Chess Clock 2.12.0 | com.chessclock.android_31.apk | OPEN 15 views 0 draws |
| King Pong 2.0.0 | com.kingalex.kingpong_8.apk | Ljava/security/SecureRandom;.nextBytes |
| CountAway 1.2.9 | com.santiagorodriguez.countaway_18.apk | Ljava/time/Clock;.systemDefaultZone |
| Open Chaos Chess 1.9.9 | dev.corruptedark.openchaoschess_53.apk | Ljava/lang/Class;.getPackage |
| LifeMeter 0.1.3 | dk.cocode.lifemeter_1003.apk | Multiple DEX files are not yet supported. |
| Micro Timer 1.9 | dubrowgn.microtimer_9.apk | La/a;.<init> |
| Shopping List Calculator 2.5 | io.github.buildsbyben.shoppinglistcalc_34.apk | Ljava/util/Arrays;.asList |
| Mobapp Game v0.9.8 | io.github.vipaol.mobapp.game_24.apk | Ljava/io/FileInputStream;.read |
| Sudoku — Hand-drawn Puzzle 1.3.2 | me.zakharenka.sudoku_1003002.apk | Unsupported DEX array payload Only simple ARM64 integer JNI functions are supported. |
| Blitz: Fischer Chess Clock 2.1.0 | net.leodesouza.blitz_210.apk | Unsupported DEX array payload |
| Giant Stopwatch 1.31 | omegacentauri.mobi.simplestopwatch_31.apk | Unsupported DEX array payload |
| 2048 Open Fun Game 1.16.4 | org.andstatus.game2048_49.apk | Unsupported DEX array payload Only simple ARM64 integer JNI functions are supported. |
| Block'Buster 1.6 | org.asafonov.blockbuster_12.apk | Existing profile, see store tests |
| BobBall 1.17 | org.bobstuff.bobball_26.apk | OPEN 10 views 0 draws |
