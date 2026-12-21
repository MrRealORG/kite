# Changelog

## 0.7.0 (unreleased)

* The interpreter now covers more of the DEX instruction set, java.lang, java.util, java.time and java.util.concurrent, Android activities, views, resources, SQLite and Canvas drawing. See COMPATIBILITY.md for the apps that were tried.
* Views receive onAttachedToWindow and onDetachedFromWindow, and attach-state listeners, once the activity window is shown. An exception in one view's attach callback is logged instead of stopping the app.
* An ARM64 interpreter and native library loader with JNI and libc shims replace the earlier straight-line translator for compiled libraries. General native programs remain unsupported.
* The GitHub Actions workflow runs the core tests and publishes KITE-0.7.0-Windows-x64.zip as a build artifact.
* The player shows images from the APK's res/ and assets/ folders (served under /res/) and bitmaps the app decodes (under /bmp/). Bitmap and nine-patch drawable wrappers report the size of their image.
* The launcher activity starts with an ACTION_MAIN intent, the options menu is reported to the player, and PreferenceManager.setDefaultValues applies XML defaults.
* Added java.util.StringTokenizer, java.text.MessageFormat.format and unsigned Integer and Long division. printStackTrace output is kept in the player log.
* Fixed tap crashes: AlertDialog.getButton returns a button whose click listener replaces the default handling, java.lang.reflect.Array.newInstance builds multi-dimensional arrays, Character.TYPE, Short.TYPE and Byte.TYPE exist, MenuItem.getActionView builds the android:actionViewClass or android:actionLayout view, string arrays whose item names were stripped load, and findViewById(View.NO_ID) returns null. Shopping List Calculator, Open Chaos Chess, Patolli and PhoneFoneFun no longer stop on their first taps.
* COMPATIBILITY.md lists 50 F-Droid APKs: 15 works, 18 opens, 11 partial, 4 fails and 2 N/A.
* The README first-run steps no longer refer to an Examples folder, which the ZIP does not contain.

## 0.6.0

* ARM64 integer JNI translation, GL10 triangle rendering and a single consent-gated HTTPS endpoint.
