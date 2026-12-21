// Kite: the control panel and the APK installer of AndroidLite.
//
// Standard installs use the engine’s dsa command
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

mod catalog;
#[cfg(windows)]
mod player;

#[tauri::command]
async fn store_install(app: AppHandle, id: String) -> Result<(), String> {
    let apk = store_file(&app, id).await?;
    show_installer(&app, &apk).map_err(|e| e.to_string())
}

async fn store_file(app: &AppHandle, id: String) -> Result<PathBuf, String> {
    let dir = app.path().app_cache_dir().map_err(|e| e.to_string())?.join("store");
    tauri::async_runtime::spawn_blocking(move || {
        let mut cmd = Command::new("curl.exe");
        cmd.args(["-q", "--silent", "--fail", "--location", "--proto-redir", "=https"]);
        hidden(&mut cmd);
        catalog::download(&id, &dir, cmd)
    }).await.map_err(|e| e.to_string())?
}

// No arbitrary executable or APK path from the renderer. The user explicitly
// selects a trusted, separately installed runtime in a native dialog each time.
#[tauri::command]
async fn test_lunaria(app: AppHandle, id: Option<String>) -> Result<bool, String> {
    let Some(exe) = rfd::AsyncFileDialog::new()
        .set_title("Select a trusted lunaria.exe to run this APK outside AndroidLite")
        .add_filter("Lunaria", &["exe"]).pick_file().await else { return Ok(false) };
    let path = exe.path();
    if !path.is_absolute() || !exe.file_name().eq_ignore_ascii_case("lunaria.exe") {
        return Err("Choose lunaria.exe from your extracted Windows release.".into());
    }
    let apk = match id {
        Some(key) => store_file(&app, key).await?,
        None => match pick_apk().await {Some(file) => PathBuf::from(file), None => return Ok(false)},
    };
    let mut child = Command::new(path)
        .current_dir(path.parent().ok_or("Missing runtime directory")?)
        .arg(apk)
        .stdin(Stdio::null())
        .spawn().map_err(|e| format!("Lunaria could not start: {e}"))?;
    tauri::async_runtime::spawn_blocking(move || {
        std::thread::sleep(std::time::Duration::from_secs(2));
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            return Err(format!("Lunaria closed during startup ({status})."));
        }
        std::thread::spawn(move || { let _ = child.wait(); });
        Ok(true)
    }).await.map_err(|e| e.to_string())?
}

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

/// Where the engine's setup puts `dsa.exe` (setup's default InstallFolder). Checked by path,
/// because a PATH change made by setup does not reach a Kite that is already running.
fn installed_dsa() -> Option<PathBuf> {
    let base = std::env::var_os("ProgramW6432")
        .or_else(|| std::env::var_os("ProgramFiles"))
        .map(PathBuf::from)?;
    Some(base.join("DSA").join("dsa.exe")).filter(|path| path.exists())
}

/// The engine's command line: `KITE_DSA` when set, `dsa.exe` beside Kite, the installed engine,
/// else `dsa` on PATH.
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
    installed_dsa().unwrap_or_else(|| PathBuf::from("dsa"))
}

/// Whether the engine's `dsa` command can be found and run.
fn engine_present() -> bool {
    dsa_command(&["--version".to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok()
}

#[tauri::command]
async fn engine_installed() -> bool {
    tauri::async_runtime::spawn_blocking(engine_present)
        .await
        .unwrap_or(false)
}

/// The engine's releases. Setup installs the engine service, the `dsa` command and the first
/// Android image (the service downloads the image when setup carries none).
const ENGINE_RELEASES: &str =
    "https://api.github.com/repos/thisisthepy/desktop-subsystem-for-android/releases/latest";

/// One step of getting the engine, as the panel shows it.
#[derive(Serialize, Clone)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum SetupEvent {
    /// `finding`, `downloading`, `checking` or `installing`.
    Stage { stage: String },
    /// How much of the setup has downloaded, 0 to 100, and the sizes in MB.
    Progress { percent: u32, done_mb: f64, total_mb: f64 },
    /// The engine is installed. `restart` when Windows must restart first (virtualization
    /// was just turned on).
    Done { restart: bool },
    Error { message: String },
}

fn curl() -> Command {
    // curl.exe ships with Windows 10 1803 and later; no TLS crate in Kite.
    let mut command = Command::new("curl.exe");
    command.args(["--silent", "--show-error", "--location", "--fail", "--retry", "3"]);
    command.args(["--user-agent", "Kite"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    command
}

fn fetch_text(url: &str) -> Result<String, String> {
    let out = curl()
        .arg(url)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("Could not run curl.exe: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "Could not reach {url}: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The setup asset of a release for this PC: (name, url, size). Prefers the setup pinned to
/// Android 16 (`-a16-`, the most-used version), else the plain one.
fn pick_setup(release: &serde_json::Value, arm64: bool) -> Option<(String, String, u64)> {
    let arch = if arm64 { "arm64" } else { "x64" };
    let pinned = format!("-a16-win-{arch}-setup.exe");
    let plain = format!("-win-{arch}-setup.exe");
    find_asset(release, |name| name.ends_with(&pinned)).or_else(|| {
        find_asset(release, |name| {
            name.ends_with(&plain) && !name.contains("-a1") // not another version's pinned setup
        })
    })
}

fn find_asset(
    release: &serde_json::Value,
    wanted: impl Fn(&str) -> bool,
) -> Option<(String, String, u64)> {
    release.get("assets")?.as_array()?.iter().find_map(|asset| {
        let name = asset.get("name")?.as_str()?;
        if !wanted(&name.to_ascii_lowercase()) {
            return None;
        }
        Some((
            name.to_string(),
            asset.get("browser_download_url")?.as_str()?.to_string(),
            asset.get("size")?.as_u64().unwrap_or(0),
        ))
    })
}

/// The SHA-256 a `SHA256SUMS.txt` gives for `name`.
fn sum_for(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        let file = parts.next()?.trim_start_matches('*');
        (file.eq_ignore_ascii_case(name) && hash.len() == 64).then(|| hash.to_ascii_lowercase())
    })
}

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

fn get_engine(emit: &dyn Fn(SetupEvent), drive: Option<String>) -> Result<bool, String> {
    let drive = drive.filter(|d| is_drive(d));
    emit(SetupEvent::Stage { stage: "finding".into() });
    let release: serde_json::Value = serde_json::from_str(&fetch_text(ENGINE_RELEASES)?)
        .map_err(|e| format!("The release list could not be read: {e}"))?;
    let arm64 = std::env::var("PROCESSOR_ARCHITECTURE")
        .map(|a| a.eq_ignore_ascii_case("ARM64"))
        .unwrap_or(false);
    let (name, url, size) =
        pick_setup(&release, arm64).ok_or("The latest engine release has no setup for this PC.")?;
    let sums_url = release
        .get("assets")
        .and_then(|a| a.as_array())
        .and_then(|assets| {
            assets.iter().find_map(|asset| {
                (asset.get("name")?.as_str()? == "SHA256SUMS.txt")
                    .then(|| asset.get("browser_download_url")?.as_str().map(str::to_string))?
            })
        });

    // The setup file waits on the drive Android goes to, so C: needs no room for it either.
    let dir = match &drive {
        Some(d) => PathBuf::from(format!("{d}\\Kite\\Downloads")),
        None => std::env::temp_dir().join("Kite"),
    };
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join(&name);
    let _ = std::fs::remove_file(&file);

    emit(SetupEvent::Stage { stage: "downloading".into() });
    let mut child = curl()
        .arg("--output")
        .arg(&file)
        .arg(&url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Could not run curl.exe: {e}"))?;
    let total_mb = size as f64 / 1_048_576.0;
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break status;
        }
        let done = std::fs::metadata(&file).map(|m| m.len()).unwrap_or(0);
        if size > 0 {
            emit(SetupEvent::Progress {
                percent: ((done as f64 / size as f64) * 100.0).min(100.0) as u32,
                done_mb: done as f64 / 1_048_576.0,
                total_mb,
            });
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
    };
    if !status.success() {
        let mut err = String::new();
        if let Some(mut stderr) = child.stderr.take() {
            use std::io::Read;
            let _ = stderr.read_to_string(&mut err);
        }
        return Err(format!("The download stopped: {}", err.trim()));
    }
    emit(SetupEvent::Progress { percent: 100, done_mb: total_mb, total_mb });

    if let Some(sums_url) = sums_url {
        emit(SetupEvent::Stage { stage: "checking".into() });
        let sums = fetch_text(&sums_url)?;
        let want = sum_for(&sums, &name).ok_or("The release does not list this setup's checksum.")?;
        let got = sha256_of(&file).map_err(|e| e.to_string())?;
        if got != want {
            let _ = std::fs::remove_file(&file);
            return Err("The download was damaged (checksum did not match). Try again.".into());
        }
    }

    emit(SetupEvent::Stage { stage: "installing".into() });
    // Setup asks for administrator rights itself. /passive shows only its progress bar;
    // DSA_ENABLE_VIRTUALIZATION=1 turns on Virtual Machine Platform when it is off.
    // On another drive, the program and its data folder (Android's system image, its updates
    // and logs) go there: setup's InstallFolder and DataFolder.
    let mut args = vec![
        "/passive".to_string(),
        "/norestart".to_string(),
        "DSA_ENABLE_VIRTUALIZATION=1".to_string(),
    ];
    if let Some(d) = &drive {
        args.push(format!("InstallFolder={d}\\Kite\\Engine"));
        args.push(format!("DataFolder={d}\\Kite\\Android"));
    }
    let code = Command::new(&file)
        .args(&args)
        .status()
        .map_err(|e| format!("Setup could not start: {e}"))?
        .code()
        .unwrap_or(-1);
    let _ = std::fs::remove_file(&file);
    match code {
        0 => Ok(false),
        3010 | 1641 => Ok(true),
        1602 | 1223 => Err("Setup was cancelled.".into()),
        other => Err(format!("Setup failed (code {other}). Its log is in %TEMP%.")),
    }
}

/// `C:` and the like.
fn is_drive(d: &str) -> bool {
    let b = d.as_bytes();
    b.len() == 2 && b[0].is_ascii_alphabetic() && b[1] == b':'
}

#[derive(serde::Serialize)]
struct Drive {
    letter: String,
    free_gb: f64,
    size_gb: f64,
}

fn hidden(command: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    command
}

/// The PC's local hard drives with their free space, to pick where Android goes.
#[tauri::command]
async fn list_drives() -> Result<Vec<Drive>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let out = hidden(Command::new("powershell").args([
            "-NoProfile",
            "-Command",
            "@(Get-CimInstance Win32_LogicalDisk -Filter 'DriveType=3' | ForEach-Object { @{ letter = $_.DeviceID; free = [double]$_.FreeSpace; size = [double]$_.Size } }) | ConvertTo-Json -Compress",
        ]))
        .stdin(Stdio::null())
        .output()
        .map_err(|e| e.to_string())?;
        let text = String::from_utf8_lossy(&out.stdout);
        let value: serde_json::Value = serde_json::from_str(text.trim()).map_err(|e| e.to_string())?;
        let list = match value {
            serde_json::Value::Array(a) => a,
            other => vec![other],
        };
        Ok(list
            .iter()
            .filter_map(|d| {
                Some(Drive {
                    letter: d.get("letter")?.as_str()?.to_string(),
                    free_gb: d.get("free")?.as_f64()? / 1e9,
                    size_gb: d.get("size")?.as_f64()? / 1e9,
                })
            })
            .collect())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Where the engine keeps Android's system image: the data folder setup recorded.
#[tauri::command]
async fn engine_data_folder() -> Option<String> {
    tauri::async_runtime::spawn_blocking(|| {
        let out = hidden(Command::new("reg").args([
            "query",
            r"HKLM\SOFTWARE\thisisthepy\DSA",
            "/v",
            "DataFolder",
            "/reg:64",
        ]))
        .stdin(Stdio::null())
        .output()
        .ok()?;
        let text = String::from_utf8_lossy(&out.stdout);
        text.lines()
            .find(|l| l.contains("DataFolder"))
            .and_then(|l| l.split("REG_SZ").nth(1))
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    })
    .await
    .ok()
    .flatten()
}

/// Installs Microsoft's "OpenCL, OpenGL, and Vulkan Compatibility Pack" with winget. It carries
/// Dozen (Vulkan on Direct3D 12), which the engine draws Android with on PCs whose GPU driver has
/// no Vulkan, or no GPU at all (then Windows' software renderer draws). Fails when winget is
/// missing (older Windows 10); Kite then opens the Store page instead.
#[tauri::command]
async fn install_graphics_pack() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(|| {
        let mut command = Command::new("winget");
        command.args([
            "install",
            "--id",
            "Microsoft.OpenCLGLVulkanCompatibilityPack",
            "--exact",
            "--silent",
            "--accept-source-agreements",
            "--accept-package-agreements",
        ]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000);
        }
        let out = command
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("winget is not on this PC: {e}"))?;
        // 0x8A15002B: already installed and no newer version.
        match out.status.code() {
            Some(0) | Some(-1978335189) => Ok(()),
            _ => Err(format!(
                "winget could not install it: {}",
                String::from_utf8_lossy(&out.stdout).lines().last().unwrap_or("").trim()
            )),
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Opens an https page in the user's browser (Google's page for registering the device).
#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    if !url.starts_with("https://") {
        return Err("Only https pages open.".into());
    }
    let mut command = Command::new("explorer.exe");
    command.arg(&url);
    command.spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// The home screen "Open Android" shows: Fossify Launcher (GPL-3.0, about 5 MB, a plain grid of
/// apps), downloaded from F-Droid the first time. The engine's Android has no home screen of its
/// own; each app opens as a window.
pub const LAUNCHER_PACKAGE: &str = "org.fossify.home";

/// The launcher's APK on this PC, downloaded from F-Droid when it is not there yet.
#[tauri::command]
async fn fetch_launcher() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let api = format!("https://f-droid.org/api/v1/packages/{LAUNCHER_PACKAGE}");
        let info: serde_json::Value = serde_json::from_str(&fetch_text(&api)?)
            .map_err(|e| format!("F-Droid's answer could not be read: {e}"))?;
        let code = info
            .get("suggestedVersionCode")
            .and_then(|c| c.as_u64())
            .ok_or("F-Droid did not name a version of the launcher.")?;
        let dir = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join("Kite");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let file = dir.join(format!("{LAUNCHER_PACKAGE}_{code}.apk"));
        if !file.exists() {
            let part = file.with_extension("part");
            let url = format!("https://f-droid.org/repo/{LAUNCHER_PACKAGE}_{code}.apk");
            let out = curl()
                .arg("--output")
                .arg(&part)
                .arg(&url)
                .stdin(Stdio::null())
                .output()
                .map_err(|e| format!("Could not run curl.exe: {e}"))?;
            if !out.status.success() {
                let _ = std::fs::remove_file(&part);
                return Err(format!(
                    "The home screen could not download: {}",
                    String::from_utf8_lossy(&out.stderr).trim()
                ));
            }
            std::fs::rename(&part, &file).map_err(|e| e.to_string())?;
        }
        Ok(file.to_string_lossy().into_owned())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Downloads and installs the engine, sending each step to the window that asked as a
/// `kite://setup` event.
#[tauri::command]
async fn setup_engine(window: tauri::Window, drive: Option<String>) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let emit = |event: SetupEvent| {
            let _ = window.emit_to(window.label(), "kite://setup", event);
        };
        match get_engine(&emit, drive) {
            Ok(restart) => emit(SetupEvent::Done { restart }),
            Err(message) => emit(SetupEvent::Error { message }),
        }
    })
    .await
    .map_err(|e| e.to_string())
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
        .inner_size(1180.0, 760.0)
        .min_inner_size(820.0, 540.0)
        .decorations(false)
        .transparent(true)
        .center()
        .build()?;
    Ok(())
}

// All entry points (store, file association, file picker and drops) share the same route.
// The child checks the bytes again before opening a window, even for direct CLI use.
fn show_installer(app: &AppHandle, file: &Path) -> tauri::Result<()> {
    #[cfg(windows)]
    if let Ok(Some(_)) = kite_core::Game::open(file) {
        let mut child = Command::new(std::env::current_exe()?)
            .arg("--kite-core")
            .arg(file.canonicalize()?)
            .spawn()?;
        let handle = app.clone();
        std::thread::spawn(move || {
            if let Ok(status) = child.wait() {
                if !status.success() {
                    let _ = handle.emit("kite://core-error", "KITE Core closed unexpectedly. Check WebView2 and try again.");
                }
            }
        });
        return Ok(());
    }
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
    #[cfg(windows)]
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--kite-core")) {
        let Some(path) = std::env::args_os().nth(2) else { std::process::exit(2) };
        if let Err(error) = player::run(Path::new(&path)) {
            eprintln!("KITE Core: {error}");
            std::process::exit(1);
        }
        return;
    }
    tauri::Builder::default()
        // A second kite.exe (another double-clicked APK) hands its files to this one, so
        // there is only ever one Kite process in memory.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            open_for(app, &args);
        }))
        .invoke_handler(tauri::generate_handler![test_lunaria, store_install, dsa, engine_installed, setup_engine, fetch_launcher, open_url, install_graphics_pack, list_drives, engine_data_folder, install_apk, open_panel, open_installer, pick_apk])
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
    fn picks_the_setup_for_this_pc() {
        let release = serde_json::json!({"assets": [
            {"name": "SHA256SUMS.txt", "browser_download_url": "https://x/s", "size": 1},
            {"name": "DSA-v1.1.0-a17-win-x64-setup.exe", "browser_download_url": "https://x/17", "size": 7},
            {"name": "DSA-v1.1.0-a16-win-x64-setup.exe", "browser_download_url": "https://x/16", "size": 7},
            {"name": "DSA-v1.1.0-win-arm64-setup.exe", "browser_download_url": "https://x/a", "size": 5},
            {"name": "DSA-v1.1.0-win-x64-setup.exe", "browser_download_url": "https://x/b", "size": 7}
        ]});
        assert_eq!(pick_setup(&release, false).unwrap().1, "https://x/16");
        assert_eq!(pick_setup(&release, true).unwrap().1, "https://x/a");
    }

    #[test]
    fn reads_a_checksum_line() {
        let h = "a".repeat(64);
        let sums = format!("{h}  DSA-v1-win-x64-setup.exe\n{}  other.exe\n", "b".repeat(64));
        assert_eq!(sum_for(&sums, "DSA-v1-win-x64-setup.exe"), Some(h));
        assert_eq!(sum_for(&sums, "missing.exe"), None);
    }

    #[test]
    fn encodes_windows_paths() {
        assert_eq!(encode("C:\\My Apps\\a.apk"), "C%3A%5CMy%20Apps%5Ca.apk");
    }
}
