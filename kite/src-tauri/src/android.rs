// Optional Android SDK backend. Never use adb's default target or send an
// install to a phone. Both the reserved serial and AVD name must match.
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
type R<T> = Result<T, String>;
const NAME: &str = "KITE_35";
const SERIAL: &str = "emulator-5580";
const SETUP: &str =
    "Open Settings and choose Set up Android. This APK needs the optional Android Emulator.";
#[derive(Serialize, Deserialize, Clone)]
pub struct App {
    pub package: String,
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty", default)]
    pub hash: String,
}
pub fn valid(id: &str) -> bool {
    id.len() <= 200
        && id.contains('.')
        && id.split('.').all(|s| {
            s.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
                && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        })
}
fn package(text: &str) -> R<String> {
    text.lines()
        .find_map(|s| {
            s.strip_prefix("package: name='")?
                .split_once('\'')
                .map(|t| t.0)
        })
        .filter(|p| valid(p))
        .map(str::to_owned)
        .ok_or("No valid Android package name. Choose a single, complete APK.".into())
}
pub fn quiet(path: &Path) -> Command {
    let mut c = Command::new(path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x08000000);
    }
    c.stdin(Stdio::null());
    c
}
fn command(c: &mut Command, timeout: u64) -> R<String> {
    let mut ch = c
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Cannot run Android SDK tool. {e}"))?;
    fn drain(mut r: impl Read + Send + 'static) -> thread::JoinHandle<Vec<u8>> {
        thread::spawn(move || {
            let mut v = vec![];
            let _ = r.by_ref().take(256 * 1024).read_to_end(&mut v);
            let _ = std::io::copy(&mut r, &mut std::io::sink());
            v
        })
    }
    let out = drain(ch.stdout.take().unwrap());
    let err = drain(ch.stderr.take().unwrap());
    let start = Instant::now();
    let status = loop {
        if let Some(s) = ch.try_wait().map_err(|e| e.to_string())? {
            break s;
        }
        if start.elapsed() >= Duration::from_secs(timeout) {
            let _ = ch.kill();
            let _ = ch.wait();
            return Err("Android tool timed out. Close the emulator and retry.".into());
        }
        thread::sleep(Duration::from_millis(50));
    };
    let stdout = String::from_utf8_lossy(&out.join().unwrap_or_default())
        .trim()
        .to_owned();
    let stderr = String::from_utf8_lossy(&err.join().unwrap_or_default())
        .trim()
        .to_owned();
    if !status.success()
        || stdout.contains("Failure [")
        || stdout
            .lines()
            .any(|s| s.starts_with("Error:") || s.starts_with("Status: timeout"))
    {
        let detail = format!("{stderr} {stdout}");
        for (key, why) in [
            (
                "NO_MATCHING_ABIS",
                "This build has incompatible native libraries. Try a universal or x86_64 APK.",
            ),
            ("MISSING_SPLIT", "This APK needs additional split packages."),
            (
                "UPDATE_INCOMPATIBLE",
                "The installed app was signed by a different publisher.",
            ),
            ("VERSION_DOWNGRADE", "A newer version is already installed."),
            ("OLDER_SDK", "This app requires a newer version of Android."),
        ] {
            if detail.contains(key) {
                return Err(why.into());
            }
        }
        return Err(format!(
            "Android could not complete the request. {}",
            detail.chars().take(380).collect::<String>()
        ));
    }
    Ok(stdout)
}
pub struct Engine {
    pub root: PathBuf,
    pub software: bool,
}
impl Engine {
    fn tool(&self, s: &str) -> PathBuf {
        self.root.join("sdk").join(s)
    }
    fn env(&self, p: &str) -> Command {
        let mut c = quiet(&self.tool(p));
        c.env("ANDROID_HOME", self.root.join("sdk"))
            .env("ANDROID_SDK_ROOT", self.root.join("sdk"))
            .env("ANDROID_AVD_HOME", self.root.join("avd"))
            .env("ANDROID_USER_HOME", self.root.join("user"));
        c
    }
    pub fn ready(&self) -> bool {
        [
            "platform-tools/adb.exe",
            "emulator/emulator.exe",
            "build-tools/35.0.0/aapt2.exe",
        ]
        .iter()
        .all(|p| self.tool(p).is_file())
            && self.root.join("avd/KITE_35.ini").is_file()
    }
    pub fn apps(&self) -> Vec<App> {
        fs::read_dir(self.root.join("library"))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                if p.extension()?.to_str()? != "json" {
                    return None;
                }
                let a: App = serde_json::from_slice(&fs::read(&p).ok()?).ok()?;
                (valid(&a.package) && p.file_stem()?.to_str()? == a.package).then_some(a)
            })
            .collect()
    }
    fn adb(&self) -> Command {
        let mut c = self.env("platform-tools/adb.exe");
        c.args(["-s", SERIAL]);
        c
    }
    fn ours(&self) -> R<bool> {
        let list = command(self.env("platform-tools/adb.exe").arg("devices"), 12)?;
        let Some(line) = list
            .lines()
            .find(|l| l.split_whitespace().next() == Some(SERIAL))
        else {
            return Ok(false);
        };
        if line.split_whitespace().nth(1) != Some("device") {
            return Ok(false);
        }
        let avd = command(self.adb().args(["emu", "avd", "name"]), 8)?;
        if avd.lines().next() != Some(NAME) {
            return Err("Another emulator occupies port 5580. Close it and try again.".into());
        }
        Ok(true)
    }
    pub fn boot(&self) -> R<()> {
        if !self.ready() {
            return Err(SETUP.into());
        }
        let mut child = None;
        if !self.ours()? {
            let log =
                fs::File::create(self.root.join("emulator.log")).map_err(|e| e.to_string())?;
            child = Some(
                self.env("emulator/emulator.exe")
                    .args([
                        "-avd",
                        NAME,
                        "-port",
                        "5580",
                        "-gpu",
                        if self.software { "software" } else { "auto" },
                        "-no-boot-anim",
                    ])
                    .stdout(log.try_clone().map_err(|e| e.to_string())?)
                    .stderr(log)
                    .spawn()
                    .map_err(|e| e.to_string())?,
            );
        }
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(180) {
            if self.ours()?
                && command(
                    self.adb().args(["shell", "getprop", "sys.boot_completed"]),
                    8,
                )
                .as_deref()
                    == Ok("1")
            {
                return Ok(());
            }
            if let Some(c) = &mut child {
                if c.try_wait().map_err(|e| e.to_string())?.is_some() {
                    return Err("Emulator exited. Check CPU virtualization, Windows Hypervisor Platform and port 5580. Try Software graphics. See %LOCALAPPDATA%\\Kite\\Runtime\\emulator.log.".into());
                }
            }
            thread::sleep(Duration::from_secs(2))
        }
        Err(
            "Android took more than three minutes to boot. Check the emulator window and retry."
                .into(),
        )
    }
    fn start(&self, id: &str) -> R<String> {
        if !valid(id) || !self.ours()? {
            return Err("KITE device unavailable.".into());
        }
        let out = command(
            self.adb().args([
                "shell",
                "am",
                "start",
                "-W",
                "-a",
                "android.intent.action.MAIN",
                "-c",
                "android.intent.category.LAUNCHER",
                "-p",
                id,
            ]),
            50,
        )?;
        if !out.lines().any(|l| l.trim() == "Status: ok") {
            return Err("Installed, but no launchable activity was confirmed.".into());
        }
        Ok(format!("android:{id}"))
    }
    pub fn reopen(&self, id: &str) -> R<String> {
        if !self.apps().iter().any(|a| a.package == id) {
            return Err("Unknown Android app. Open its APK first.".into());
        }
        self.boot()?;
        self.start(id)
    }
    pub fn import(
        &self,
        path: &Path,
        confirm: impl FnOnce(&str) -> bool,
        progress: impl Fn(&str),
    ) -> R<String> {
        if !path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("apk"))
            || !path.is_file()
        {
            return Err("Choose a single .apk file. Split archives aren’t supported.".into());
        }
        if !self.ready() {
            return Err(SETUP.into());
        }
        let meta = path.metadata().map_err(|e| e.to_string())?;
        if !(64..=4294967296).contains(&meta.len()) {
            return Err("Invalid APK size. The limit is 4 GiB.".into());
        }
        let hash = super::sha256_of(path).map_err(|e| e.to_string())?;
        if let Some(app) = self.apps().iter().find(|a| a.hash == hash) {
            progress("Starting Android");
            self.boot()?;
            if self.ours()?
                && command(self.adb().args(["shell", "pm", "path", &app.package]), 10)
                    .is_ok_and(|s| s.starts_with("package:"))
            {
                return self.start(&app.package);
            }
        }
        if !confirm(&format!("Install or update this app inside KITE’s Android device? Only continue if you trust the source.\n\n{}\n\nSHA-256  {hash}",path.display())){return Ok(String::new())}
        let file = self.root.join("install.apk");
        let _ = fs::remove_file(&file);
        let mut copy = fs::File::create_new(&file).map_err(|e| e.to_string())?;
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = fs::remove_file(&self.0);
            }
        }
        let _cleanup = Cleanup(file.clone());
        std::io::copy(
            &mut fs::File::open(path)
                .map_err(|e| e.to_string())?
                .take(meta.len() + 1),
            &mut copy,
        )
        .map_err(|e| e.to_string())?;
        drop(copy);
        if super::sha256_of(&file).map_err(|e| e.to_string())? != hash {
            return Err("The APK changed. Open it again.".into());
        }
        let info = command(
            self.env("build-tools/35.0.0/aapt2.exe")
                .args(["dump", "badging"])
                .arg(&file),
            45,
        )?;
        let id = package(&info)?;
        let name = info
            .lines()
            .find_map(|s| s.strip_prefix("application-label:'")?.strip_suffix('\''))
            .filter(|s| !s.is_empty())
            .unwrap_or(&id)
            .chars()
            .filter(|c| !c.is_control())
            .take(80)
            .collect();
        progress("Starting Android");
        self.boot()?;
        if !self.ours()? {
            return Err("Lost the KITE Android device.".into());
        }
        progress("Installing APK");
        let result = command(self.adb().args(["install", "-r"]).arg(&file), 300)?;
        if !result.lines().any(|s| s.trim() == "Success") {
            return Err("Android did not confirm installation.".into());
        }
        let folder = self.root.join("library");
        fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        let app = App {
            package: id.clone(),
            hash,
            name,
        };
        fs::write(
            folder.join(format!("{id}.json")),
            serde_json::to_vec(&app).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        progress("Opening app");
        self.start(&id)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn package_name() {
        assert_eq!(
            package("package: name='net.kite.Sample_1' versionCode='1'").unwrap(),
            "net.kite.Sample_1"
        );
        for bad in [
            "net..x",
            "aa.bb;id",
            "-p",
            "../../file",
            "net.foo bar",
            "net.3app",
        ] {
            assert!(!valid(bad))
        }
    }
}
