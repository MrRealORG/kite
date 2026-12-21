# Compatibility observations

Linux x86-64, Lunaria 2026.12.12, headless Mesa software EGL. These are direct runtime smoke tests using the APKs pinned in kite/src/catalog.json on 2026-12-21. No Windows or DSA result is implied. No tested title reached verified interactive use.

| Package | Result in this environment |
| --- | --- |
| org.andstatus.game2048 | Repeated EGL configuration errors |
| org.secuso.privacyfriendly2048 | AppCompat activity exception and black captures |
| org.fdroid.fdroid | Archive path rejected during extraction |
| org.schabi.newpipe | Application initialization failed |
| net.minetest.minetest | Black captures before and after test tap |
| com.shatteredpixel.shatteredpixeldungeon | SoundPool initialization exception and black captures |
| io.anuke.mindustry | Render thread stopped on shader compilation |

To reproduce on Linux, use the upstream x86-64 archive, check the APK digest, and run the following from its extracted directory with a trusted APK. Read the log for the last activity and rendering errors. For Java UI captures, use Lunaria's documented touch FIFO shot command.

```sh
EGL_PLATFORM=surfaceless LIBGL_ALWAYS_SOFTWARE=1 LUNARIA_PBUFFER=1 ./lunaria /path/to/test.apk
```

## Windows reports

| App and version | Windows and hardware | KITE and engine versions | Renderer | What worked or failed | Evidence |
| --- | --- | --- | --- | --- | --- |
