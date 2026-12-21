#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

mod android;
mod catalog;
fn runtime(software: bool) -> ResultOf<android::Engine> {
    Ok(android::Engine {
        root: PathBuf::from(
            std::env::var_os("LOCALAPPDATA").ok_or("Missing Windows local app data folder")?,
        )
        .join("Kite/Runtime"),
        software,
    })
}
fn ps() -> ResultOf<PathBuf> {
    Ok(
        PathBuf::from(std::env::var_os("SystemRoot").ok_or("Missing Windows folder")?)
            .join("System32/WindowsPowerShell/v1.0/powershell.exe"),
    )
}
#[tauri::command]
async fn associate() -> ResultOf<()> {
    tauri::async_runtime::spawn_blocking(|| {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let result = android::quiet(&ps()?)
            .env("KITE_LINK_EXE", exe)
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                include_str!("register.ps1"),
            ])
            .status()
            .map_err(|e| e.to_string())?;
        if !result.success() {
            return Err("Could not register KITE. Choose Open with on an APK instead.".to_string());
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
fn setup_android() -> ResultOf<()> {
    use std::os::windows::process::CommandExt;
    Command::new(ps()?)
        .creation_flags(0x10)
        .args(["-NoProfile", "-Command", include_str!("setup.ps1")])
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}
#[tauri::command]
fn android_status() -> ResultOf<(bool, Vec<android::App>)> {
    let e = runtime(false)?;
    Ok((e.ready(), e.apps()))
}
#[tauri::command]
async fn desktop(id: String) -> ResultOf<()> {
    tauri::async_runtime::spawn_blocking(move || {
        let name = if id.is_empty() {
            "KITE".into()
        } else if let Some(pkg) = id.strip_prefix("android:") {
            runtime(false)?
                .apps()
                .into_iter()
                .find(|a| a.package == pkg)
                .ok_or("Unknown app")?
                .name
        } else {
            catalog::title(&id)?
        };
        let safe: String = name
            .chars()
            .filter(|c| c.is_alphanumeric() || " -_.".contains(*c))
            .take(60)
            .collect();
        let title = if id.is_empty() {
            "KITE".into()
        } else {
            format!("KITE - {}", safe.trim_matches([' ', '.']))
        };
        let out = android::quiet(&ps()?)
            .env("KITE_LINK_NAME", title)
            .env("KITE_LINK_ID", id)
            .env(
                "KITE_LINK_EXE",
                std::env::current_exe().map_err(|e| e.to_string())?,
            )
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                include_str!("desktop.ps1"),
            ])
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(
                "Windows could not create a desktop shortcut. Check Desktop folder permissions."
                    .to_string(),
            );
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn open_android(id: String, software: bool) -> ResultOf<String> {
    tauri::async_runtime::spawn_blocking(move || {
        let engine = runtime(software)?;
        if id.is_empty() {
            engine.boot()?;
            Ok("Android".into())
        } else {
            engine.reopen(&id)
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(windows)]
mod player;
fn sha256_of(path: &Path) -> std::io::Result<String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}
use std::{process::Command, sync::Mutex};
type ResultOf<T> = Result<T, String>;
fn cache(app: &AppHandle) -> ResultOf<PathBuf> {
    Ok(app
        .path()
        .app_cache_dir()
        .map_err(|e| e.to_string())?
        .join("store"))
}
fn launch(path: PathBuf) -> ResultOf<String> {
    let id = kite_core::Game::open(&path)?
        .ok_or("Unsupported build.")?
        .profile
        .id;
    Command::new(std::env::current_exe().map_err(|e| e.to_string())?)
        .arg("--kite-core")
        .arg(path)
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(id)
}
#[tauri::command]
async fn library(app: AppHandle) -> ResultOf<Vec<String>> {
    let path = cache(&app)?;
    tauri::async_runtime::spawn_blocking(move || catalog::installed(&path))
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn remove_app(app: AppHandle, id: String) -> ResultOf<()> {
    catalog::remove(&cache(&app)?, &id)
}
#[tauri::command]
async fn play(app: AppHandle, id: String) -> ResultOf<String> {
    let dir = cache(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let mut cmd = Command::new(
            PathBuf::from(std::env::var_os("SystemRoot").ok_or("Windows folder unavailable")?)
                .join("System32/curl.exe"),
        );
        cmd.args([
            "-q",
            "--silent",
            "--fail",
            "--location",
            "--proto-redir",
            "=https",
            "--retry",
            "1",
        ]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        launch(catalog::download(&id, &dir, cmd)?)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn import_apk(app: AppHandle, path: String, software: bool) -> ResultOf<String> {
    let dir = cache(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let file = Path::new(&path);
        if kite_core::Game::open(file)?.is_some() {
            return launch(catalog::import(file, &dir)?);
        }
        runtime(software)?.import(
            file,
            |body| {
                rfd::MessageDialog::new()
                    .set_title("KITE | Confirm APK")
                    .set_description(body)
                    .set_buttons(rfd::MessageButtons::OkCancel)
                    .show()
                    == rfd::MessageDialogResult::Ok
            },
            |message| {
                let _ = app.emit("android-progress", message);
            },
        )
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn pick_apk() -> Option<String> {
    rfd::AsyncFileDialog::new()
        .set_title("Open an APK in KITE")
        .add_filter("Android app", &["apk"])
        .pick_file()
        .await
        .map(|f| f.path().display().to_string())
}
static INBOX: Mutex<Vec<String>> = Mutex::new(Vec::new());
#[tauri::command]
fn pending() -> Vec<String> {
    std::mem::take(&mut *INBOX.lock().unwrap())
}
fn receive(app: &AppHandle, args: &[String], cwd: &Path) {
    if args.get(1).is_some_and(|s| s == "--kite-app") {
        if let Some(id) = args.get(2) {
            if catalog::title(id).is_ok() || id.strip_prefix("android:").is_some_and(android::valid)
            {
                INBOX.lock().unwrap().push(format!("shortcut:{id}"));
            }
        }
    }
    let paths = args
        .iter()
        .skip(1)
        .map(|s| cwd.join(s))
        .filter(|p| {
            p.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("apk"))
        })
        .map(|p| p.display().to_string());
    INBOX.lock().unwrap().extend(paths);
    if let Some(panel) = app.get_webview_window("panel") {
        let _ = panel.unminimize();
        let _ = panel.set_focus();
        let _ = panel.emit("open-files", ());
    }
}
fn main() {
    #[cfg(windows)]
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--kite-core")) {
        let Some(path) = std::env::args_os().nth(2) else {
            std::process::exit(2)
        };
        if let Err(error) = player::run(Path::new(&path)) {
            rfd::MessageDialog::new()
                .set_title("KITE Core")
                .set_description(error.to_string())
                .show();
            std::process::exit(1);
        }
        return;
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            receive(app, &args, Path::new(&cwd))
        }))
        .invoke_handler(tauri::generate_handler![
            associate,
            setup_android,
            android_status,
            desktop,
            open_android,
            play,
            library,
            remove_app,
            import_apk,
            pick_apk,
            pending
        ])
        .setup(|app| {
            receive(
                app.handle(),
                &std::env::args().collect::<Vec<_>>(),
                &std::env::current_dir()?,
            );
            WebviewWindowBuilder::new(app, "panel", WebviewUrl::App("index.html".into()))
                .title("KITE")
                .inner_size(1200., 790.)
                .min_inner_size(820., 540.)
                .decorations(false)
                .center()
                .build()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("KITE could not start");
}
