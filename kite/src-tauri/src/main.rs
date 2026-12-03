// Kite: the control panel and the APK installer of AndroidLite.
//
// Kite holds no engine logic of its own. Every action goes through the engine's `dsa` command
// line (status, apps, settings, apk-info, install, launch), so Kite stays a thin, light front
// end and the engine stays the one source of truth.
//
//   kite.exe                 opens the control panel
//   kite.exe some-app.apk    opens the installer for that file (also what double-click does)
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

/// The files Kite installs.
const APP_FILES: [&str; 4] = ["apk", "xapk", "apks", "apkm"];

static NEXT_INSTALLER: AtomicU32 = AtomicU32::new(1);

/// What one run of `dsa` gave back.
#[derive(Serialize)]
struct RunOutput {
    code: i32,
    stdout: String,
    stderr: String,
}

/// One step of an install, as the installer window shows it.
#[derive(Serialize, Clone)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum InstallEvent {
    /// `starting`, `sending` or `installing`.
    Stage { stage: String },
    /// How much of the APK has gone to Android, 0 to 100.
    Progress { percent: u32 },
    /// Android has the app.
    Done { package: String },
    /// Android refused it, or the engine could not be reached. `reason` is the engine's code
    /// (`incompatible`, `insufficient-storage`, ...) when it gave one.
    Error { reason: String, message: String },
}

/// The engine's command line: `KITE_DSA` when set, `dsa.exe` beside Kite, else `dsa` on PATH.
fn dsa_program() -> PathBuf {
    if let Some(path) = std::env::var_os("KITE_DSA") {
        return PathBuf::from(path);
    }
    if let Some(beside) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("dsa.exe")))
        .filter(|path| path.exists())
    {
        return beside;
    }
    PathBuf::from("dsa")
}

fn dsa_command(args: &[String]) -> Command {
    let mut command = Command::new(dsa_program());
    command.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// Runs `dsa <args>` and returns what it printed.
#[tauri::command]
async fn dsa(args: Vec<String>) -> Result<RunOutput, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let output = dsa_command(&args)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("The Android engine is not installed or could not start: {e}"))?;
        Ok(RunOutput {
            code: output.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Installs `path`, sending each step to the window that asked as a `kite://install` event.
#[tauri::command]
async fn install_apk(window: tauri::Window, path: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let emit = |event: InstallEvent| {
            let _ = window.emit_to(window.label(), "kite://install", event);
        };
        let args = vec![
            "install".to_string(),
            "--progress".to_string(),
            "--json".to_string(),
            path,
        ];
        let mut child = match dsa_command(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
        {
            Ok(child) => child,
            Err(e) => {
                emit(InstallEvent::Error {
                    reason: "engine-missing".into(),
                    message: format!("The Android engine is not installed: {e}"),
                });
                return;
            }
        };
        let stderr = child.stderr.take();
        let errors = std::thread::spawn(move || {
            let mut text = String::new();
            if let Some(stderr) = stderr {
                for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                    text.push_str(&line);
                    text.push('\n');
                }
            }
            text
        });
        let mut result: Option<serde_json::Value> = None;
        if let Some(stdout) = child.stdout.take() {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                let line = line.trim();
                if let Some(stage) = line.strip_prefix("stage ") {
                    let stage = stage.split_whitespace().next().unwrap_or(stage);
                    emit(InstallEvent::Stage { stage: stage.to_string() });
                } else if let Some(percent) = line.strip_prefix("progress ") {
                    if let Ok(percent) = percent.trim().trim_end_matches('%').parse::<f64>() {
                        emit(InstallEvent::Progress {
                            percent: percent.clamp(0.0, 100.0) as u32,
                        });
                    }
                } else if line.starts_with('{') {
                    result = serde_json::from_str(line).ok();
                }
            }
        }
        let status = child.wait();
        let stderr = errors.join().unwrap_or_default();
        let installed = result
            .as_ref()
            .and_then(|r| r.get("installed"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let package = result
            .as_ref()
            .and_then(|r| r.get("package"))
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();
        if installed && status.map(|s| s.success()).unwrap_or(false) {
            emit(InstallEvent::Done { package });
        } else {
            let field = |name: &str| {
                result
                    .as_ref()
                    .and_then(|r| r.get(name))
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string()
            };
            let reason = match field("status") {
                s if s.is_empty() => refusal_reason(&stderr),
                s => s,
            };
            let message = match field("message") {
                m if m.is_empty() => stderr.trim().to_string(),
                m => m,
            };
            emit(InstallEvent::Error { reason, message });
        }
    })
    .await
    .map_err(|e| e.to_string())
}

/// The reason in a `not installed (<reason>): ...` line, or `other`.
fn refusal_reason(stderr: &str) -> String {
    stderr
        .lines()
        .find_map(|line| {
            let rest = line.trim().strip_prefix("not installed (")?;
            Some(rest.split(')').next()?.to_string())
        })
        .unwrap_or_else(|| "other".into())
}

/// Brings the control panel to the front, opening it if it is closed.
#[tauri::command]
fn open_panel(app: AppHandle) -> Result<(), String> {
    show_panel(&app).map_err(|e| e.to_string())
}

/// Opens the installer for a file dropped on the panel.
#[tauri::command]
fn open_installer(app: AppHandle, path: String) -> Result<(), String> {
    let path = PathBuf::from(path);
    if app_files(&["kite".into(), path.to_string_lossy().into_owned()]).is_empty() {
        return Err("Kite installs .apk, .xapk, .apks and .apkm files.".into());
    }
    show_installer(&app, &path).map_err(|e| e.to_string())
}

/// The "Add app" button: Windows' own file picker, filtered to Android app files.
#[tauri::command]
async fn pick_apk() -> Option<String> {
    rfd::AsyncFileDialog::new()
        .set_title("Choose an Android app")
        .add_filter("Android app", &APP_FILES)
        .pick_file()
        .await
        .map(|file| file.path().display().to_string())
}

fn show_panel(app: &AppHandle) -> tauri::Result<()> {
    if let Some(panel) = app.get_webview_window("panel") {
        panel.unminimize()?;
        panel.show()?;
        return panel.set_focus();
    }
    WebviewWindowBuilder::new(app, "panel", WebviewUrl::App("index.html?mode=panel".into()))
        .title("Kite")
        .inner_size(1040.0, 660.0)
        .min_inner_size(820.0, 540.0)
        .decorations(false)
        .transparent(true)
        .center()
        .build()?;
    Ok(())
}

fn show_installer(app: &AppHandle, file: &Path) -> tauri::Result<()> {
    let n = NEXT_INSTALLER.fetch_add(1, Ordering::Relaxed);
    let url = format!(
        "index.html?mode=install&file={}",
        encode(&file.to_string_lossy())
    );
    WebviewWindowBuilder::new(app, format!("install-{n}"), WebviewUrl::App(url.into()))
        .title("Kite: installing")
        .inner_size(440.0, 560.0)
        .resizable(false)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .center()
        .build()?;
    Ok(())
}

/// Percent-encodes a path for the window's address.
fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 3);
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// The app files among `args`.
fn app_files(args: &[String]) -> Vec<PathBuf> {
    args.iter()
        .skip(1)
        .map(PathBuf::from)
        .filter(|path| {
            path.extension()
                .and_then(|ext| ext.to_str())
                .map(|ext| APP_FILES.contains(&ext.to_ascii_lowercase().as_str()))
                .unwrap_or(false)
        })
        .collect()
}

/// Opens what a launch with `args` asks for: an installer per app file, or the panel.
fn open_for(app: &AppHandle, args: &[String]) {
    let files = app_files(args);
    let result = if files.is_empty() {
        show_panel(app)
    } else {
        files.iter().try_for_each(|file| show_installer(app, file))
    };
    if let Err(e) = result {
        eprintln!("kite: could not open a window: {e}");
    }
}

fn main() {
    tauri::Builder::default()
        // A second kite.exe (another double-clicked APK) hands its files to this one, so
        // there is only ever one Kite process in memory.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            open_for(app, &args);
        }))
        .invoke_handler(tauri::generate_handler![dsa, install_apk, open_panel, open_installer, pick_apk])
        .setup(|app| {
            let args: Vec<String> = std::env::args().collect();
            open_for(app.handle(), &args);
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("Kite could not start");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_app_files_in_any_case() {
        let args: Vec<String> = ["kite.exe", "C:\\a\\Game.APK", "notes.txt", "b.xapk"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let files = app_files(&args);
        assert_eq!(files.len(), 2);
    }

    #[test]
    fn reads_the_refusal_reason() {
        assert_eq!(
            refusal_reason("not installed (insufficient-storage): no room"),
            "insufficient-storage"
        );
        assert_eq!(refusal_reason("something else"), "other");
    }

    #[test]
    fn encodes_windows_paths() {
        assert_eq!(encode("C:\\My Apps\\a.apk"), "C%3A%5CMy%20Apps%5Ca.apk");
    }
}
