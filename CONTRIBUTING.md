# Testing KITE

Use Test lab → Report a test on GitHub, or open a pull request adding one row to COMPATIBILITY.md. Keep results scoped to a particular app version, platform, runtime, renderer and test. Never commit APKs, user accounts, device IDs or logs containing private paths. Report crashes without including secrets.

Record launch time separately for a cold and warm start. Identify the last working screen. For apps, complete a task, save and reopen. For games, test movement and a second simultaneous input, audio and a full playable session. Report frame times only if measured and describe the tool and duration. A title screen alone is a partial result.

For code changes use Node 22 and stable Rust on Windows. From kite/ run npm ci, npx tauri icon public/app-icon.svg, npm run build, then cargo test --manifest-path src-tauri/Cargo.toml. For the optional UI checks, install Python Playwright and its Chromium browser and run python scripts/store_check.py. This exercises the built frontend with mock engine state. Test the installed Windows app separately.

Catalog updates should include an upstream package link, exact version, matching x86-64 or universal ABI, source and icon hashes verified against the F-Droid index, and an explanation of redistribution rights. Do not change test labels for promotions.
