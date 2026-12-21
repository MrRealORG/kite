# Changelog

## 0.7.0 (unreleased)

* The interpreter now covers more of the DEX instruction set, java.lang, java.util, java.time and java.util.concurrent, Android activities, views, resources, SQLite and Canvas drawing. See COMPATIBILITY.md for the apps that were tried.
* Views receive onAttachedToWindow and onDetachedFromWindow, and attach-state listeners, once the activity window is shown. An exception in one view's attach callback is logged instead of stopping the app.
* An ARM64 interpreter and native library loader with JNI and libc shims replace the earlier straight-line translator for compiled libraries. General native programs remain unsupported.
* The GitHub Actions workflow runs the core tests and publishes KITE-0.7.0-Windows-x64.zip as a build artifact.

## 0.6.0

* ARM64 integer JNI translation, GL10 triangle rendering and a single consent-gated HTTPS endpoint.
