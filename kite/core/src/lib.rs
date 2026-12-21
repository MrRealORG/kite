//! Core loader. Pinned assets and local DEX execution use separate paths.
//! Local APKs expose only the built-in renderer and a bounded event interface.
mod dex;
#[doc(hidden)]
pub mod runtime;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs::File,
    io::{Cursor, Read},
    path::Path,
};
use zip::ZipArchive;

const MAX_APK: u64 = 8 * 1024 * 1024;
const MAX_ASSETS: u64 = 16 * 1024 * 1024;
pub const POLICY:&str="default-src 'none'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; media-src 'self' data:; font-src 'self' data:; connect-src 'self'; object-src 'none'; base-uri 'none'; form-action 'none'; frame-src 'none'; worker-src 'none'";

#[derive(Deserialize)]
pub struct Profile {
    pub id: String,
    pub name: String,
    size: u64,
    sha256: String,
    core: Option<String>,
}

fn profiles() -> Vec<Profile> {
    serde_json::from_str::<Vec<Profile>>(include_str!("../../src/catalog.json"))
        .expect("embedded KITE catalog")
        .into_iter()
        .filter(|p| p.core.is_some())
        .collect()
}

pub struct Game {
    pub profile: Profile,
    dex: Option<dex::Dex>,
    runtime: Option<std::sync::Mutex<runtime::Runtime>>,
    pub package: Option<String>,
    files: HashMap<String, Vec<u8>>,
}

fn mime(path: &str) -> Option<&'static str> {
    Some(match path.rsplit_once('.')?.1 {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "mp3" => "audio/mpeg",
        "png" => "image/png",
        "ini" => "text/plain; charset=utf-8",
        _ => return None,
    })
}

fn safe_path(path: &str) -> bool {
    !path.contains(['\\', ':', '%', '\0'])
        && path.split('/').all(|part| !matches!(part, "" | "." | ".."))
}

impl Game {
    pub fn load(path: &Path) -> Result<Self, String> {
        if let Some(game) = Self::open(path)? {
            return Ok(game);
        }
        if !path
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("apk"))
            || !path.is_file()
        {
            return Err("Select a standalone APK file.".into());
        }
        let bytes = Self::read_local(path)?;
        Self::from_local(&bytes)
    }
    pub fn read_local(path: &Path) -> Result<Vec<u8>, String> {
        let max = 64u64 << 20;
        let mut bytes = vec![];
        let file = File::open(path).map_err(|e| e.to_string())?;
        if !file.metadata().is_ok_and(|m| m.is_file() && m.len() <= max) {
            return Err("Choose a regular APK under 64 MiB.".into());
        }
        file.take(max + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        if bytes.len() as u64 > max {
            return Err("APK exceeds 64 MiB.".into());
        }
        Ok(bytes)
    }
    pub fn from_local(bytes: &[u8]) -> Result<Self, String> {
        let hash = format!("{:x}", Sha256::digest(bytes));
        let (package, name, vm) = runtime::Runtime::load(bytes)?;
        let profile = Profile {
            id: format!("local-{hash}"),
            sha256: hash,
            size: bytes.len() as u64,
            name,
            core: None,
        };
        let files = HashMap::from([(
            "index.html".into(),
            include_bytes!("runtime/player.html").to_vec(),
        )]);
        Ok(Self {
            profile,
            package: Some(package),
            runtime: Some(std::sync::Mutex::new(vm)),
            dex: None,
            files,
        })
    }
    pub fn open(path: &Path) -> Result<Option<Self>, String> {
        if !path
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("apk"))
        {
            return Ok(None);
        }
        let len = path.metadata().map_err(|e| e.to_string())?.len();
        let possible: Vec<_> = profiles()
            .into_iter()
            .filter(|p| p.size == len && len <= MAX_APK)
            .collect();
        if possible.is_empty() {
            return Ok(None);
        }
        let mut data = Vec::with_capacity(len as usize);
        File::open(path)
            .and_then(|f| f.take(len + 1).read_to_end(&mut data))
            .map_err(|e| e.to_string())?;
        let hash = format!("{:x}", Sha256::digest(&data));
        let Some(profile) = possible.into_iter().find(|p| p.sha256 == hash) else {
            return Ok(None);
        };
        let root = profile.core.as_deref().unwrap();
        let mut zip = ZipArchive::new(Cursor::new(data)).map_err(|e| e.to_string())?;
        if zip.len() > 8192 || zip.by_name("AndroidManifest.xml").is_err() {
            return Err("Invalid APK".into());
        }
        let mut files = HashMap::new();
        if root == "dex" {
            let html: &[u8] = match profile.id.as_str() {
                "dudeofx.eval" => include_bytes!("calc.html"),
                "tk.al54.dev.badpixels" => include_bytes!("pixels.html"),
                _ => return Err("No DEX profile".into()),
            };
            let mut bytes = Vec::new();
            zip.by_name("classes.dex")
                .map_err(|e| e.to_string())?
                .take(MAX_ASSETS)
                .read_to_end(&mut bytes)
                .map_err(|e| e.to_string())?;
            files.insert("index.html".into(), html.to_vec());
            return Ok(Some(Self {
                profile,
                files,
                runtime: None,
                package: None,
                dex: Some(dex::Dex::parse(&bytes)),
            }));
        }
        let mut budget = MAX_ASSETS;
        for n in 0..zip.len() {
            let file = zip.by_index(n).map_err(|e| e.to_string())?;
            let Some(name) = file.name().strip_prefix(root) else {
                continue;
            };
            if file.is_dir() || mime(name).is_none() {
                continue;
            }
            if !safe_path(name)
                || file.is_symlink()
                || file.size() > budget
                || files.contains_key(name)
            {
                return Err("Unsafe or oversized asset".into());
            }
            let key = name.to_string();
            let mut bytes = Vec::new();
            file.take(budget + 1)
                .read_to_end(&mut bytes)
                .map_err(|e| e.to_string())?;
            budget = budget
                .checked_sub(bytes.len() as u64)
                .ok_or("Asset limit exceeded")?;
            files.insert(key, bytes);
        }
        if !files.contains_key("index.html") {
            return Err("Missing entry point".into());
        }
        Ok(Some(Self {
            profile,
            files,
            runtime: None,
            package: None,
            dex: None,
        }))
    }

    pub fn asset(&self, path: &str) -> Option<(&'static str, &[u8])> {
        let key = path.strip_prefix('/')?;
        if !safe_path(key) {
            return None;
        }
        Some((mime(key)?, self.files.get(key)?.as_slice()))
    }

    pub fn set_network_consent(&self, callback: fn(&str) -> bool) {
        if let Some(vm) = &self.runtime {
            if let Ok(mut rt) = vm.lock() {
                rt.consent(callback)
            }
        }
    }
    pub fn response(&self, path: &str) -> Option<(&'static str, Vec<u8>)> {
        if let Some(input) = path.strip_prefix("/event/") {
            return Some((
                "application/json",
                self.runtime.as_ref()?.lock().ok()?.event(input),
            ));
        }
        if path.starts_with("/res/") || path.starts_with("/bmp/") {
            if let Some(rt) = self.runtime.as_ref() {
                return rt.lock().ok()?.resource(path);
            }
        }
        if let Some(hex) = path.strip_prefix("/run/") {
            let dex = self.dex.as_ref()?;
            if hex.len() > 192 || hex.len() % 2 != 0 || !hex.is_ascii() {
                return None;
            }
            let bytes = (0..hex.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).ok())
                .collect::<Option<Vec<_>>>()?;
            let input = std::str::from_utf8(&bytes).ok()?;
            let result = dex
                .action(&self.profile.id, input)
                .unwrap_or_else(|e| e.to_string());
            return Some(("text/plain; charset=utf-8", result.into_bytes()));
        }
        self.asset(path).map(|(mime, b)| (mime, b.to_vec()))
    }
    pub fn controls(&self) -> &'static str {
        match self.profile.id.as_str() {
            "org.asafonov.accelerace" => include_str!("steer.js"),
            _ => "",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_are_relative() {
        for path in [
            "/abs.png",
            "../index.html",
            "a//b.js",
            "a/../b.js",
            "c:/x.js",
            "dir\\x.js",
            "%2e%2e/foo.js",
        ] {
            assert!(!safe_path(path));
        }
        assert!(safe_path("images/car.png"));
    }
    #[test]
    fn no_unpinned_entries() {
        let apps = profiles();
        assert!(!apps.is_empty());
        for p in apps {
            assert!(p.size > 0 && p.size <= MAX_APK && p.sha256.len() == 64);
            assert!(matches!(
                p.core.as_deref(),
                Some("assets/" | "assets/www/" | "dex")
            ));
        }
    }
    #[test]
    fn same_size_is_not_a_match() {
        let p = profiles().remove(0);
        let tmp = std::env::temp_dir().join(format!("kite-test-{}.apk", std::process::id()));
        std::fs::write(&tmp, vec![0; p.size as usize]).unwrap();
        assert!(Game::open(&tmp).unwrap().is_none());
        std::fs::remove_file(tmp).unwrap();
    }
}
