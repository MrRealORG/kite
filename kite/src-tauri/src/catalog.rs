// The renderer supplies only an ID. Filenames, sizes and digests come from the embedded catalog.
use serde::Deserialize;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::Mutex,
};

#[derive(Deserialize)]
struct Package {
    name: String,
    id: String,
    file: String,
    size: u64,
    sha256: String,
}

fn packages() -> Result<Vec<Package>, String> {
    serde_json::from_str(include_str!("../../src/catalog.json")).map_err(|e| e.to_string())
}

fn lookup(id: &str) -> Result<Package, String> {
    packages()?
        .into_iter()
        .find(|p| p.id == id)
        .ok_or_else(|| "Unknown KITE package.".into())
}

fn matches(path: &Path, package: &Package) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && m.len() == package.size)
        && super::sha256_of(path).is_ok_and(|hash| hash == package.sha256)
}

// Keep at most one transfer active and never promote an incomplete download.
static ACTIVE: Mutex<()> = Mutex::new(());

pub fn download(id: &str, dir: &Path, mut curl: Command) -> Result<PathBuf, String> {
    let package = lookup(id)?;
    let _lock = ACTIVE
        .try_lock()
        .map_err(|_| "Another download is in progress.")?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let target = dir.join(&package.file);
    if matches(&target, &package) {
        return Ok(target);
    }
    let part = target.with_extension("part");
    let _ = fs::remove_file(&part);
    let output = fs::File::create_new(&part).map_err(|e| e.to_string())?;
    let result = (|| {
        let status = curl
            .args([
                "--proto",
                "=https",
                "--connect-timeout",
                "15",
                "--max-time",
                "300",
                "--max-filesize",
            ])
            .arg(package.size.to_string())
            .arg(format!("https://f-droid.org/repo/{}", package.file))
            .stdout(output)
            .status()
            .map_err(|e| e.to_string())?;
        drop(curl);
        if !status.success() {
            return Err("Download failed. Check your connection or try again later.".into());
        }
        if !matches(&part, &package) {
            return Err("The APK did not match the KITE catalog. Download discarded.".into());
        }
        fs::rename(&part, &target).map_err(|e| e.to_string())?;
        Ok(target)
    })();
    if result.is_err() {
        let _ = fs::remove_file(part);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalog_has_only_unique_pinned_files() {
        let mut ids = std::collections::HashSet::new();
        for p in packages().unwrap() {
            assert!(ids.insert(p.id.clone()));
            assert!(p
                .id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._".contains(&b)));
            let version = p
                .file
                .strip_prefix(&format!("{}_", p.id))
                .unwrap()
                .strip_suffix(".apk")
                .unwrap();
            assert!(version.parse::<u64>().unwrap() > 0);
            assert!(
                p.size > 0
                    && p.sha256.len() == 64
                    && p.sha256.bytes().all(|b| b.is_ascii_hexdigit())
            );
        }
        assert!(!ids.is_empty());
        assert!(lookup("../fake.apk").is_err());
        assert!(lookup("https://example.org").is_err());
    }

    #[test]
    fn rejects_changed_cache_content() {
        let path = std::env::temp_dir().join(format!("kite-{}-test.apk", std::process::id()));
        fs::write(&path, b"abc").unwrap();
        let mut p = lookup("dudeofx.eval").unwrap();
        p.size = 3;
        p.sha256 = super::super::sha256_of(&path).unwrap();
        assert!(matches(&path, &p));
        fs::write(&path, b"bad").unwrap();
        assert!(!matches(&path, &p));
        fs::remove_file(path).unwrap();
    }
}

pub fn installed(dir: &Path) -> Result<Vec<String>, String> {
    Ok(packages()?
        .into_iter()
        .filter(|p| matches(&dir.join(&p.file), p))
        .map(|p| p.id)
        .collect())
}

pub fn remove(dir: &Path, id: &str) -> Result<(), String> {
    let _lock = ACTIVE
        .try_lock()
        .map_err(|_| "Please wait for the current download.")?;
    let path = dir.join(lookup(id)?.file);
    fs::remove_file(path).map_err(|e| e.to_string())
}

pub fn import(source: &Path, dir: &Path) -> Result<PathBuf, String> {
    use std::io::Read;
    let game=kite_core::Game::open(source)?.ok_or("KITE Core can only open the exact APK versions listed in Discover. This file was left untouched.")?;
    let package = lookup(&game.profile.id)?;
    let _lock = ACTIVE
        .try_lock()
        .map_err(|_| "Please wait for the current download.")?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let target = dir.join(&package.file);
    if matches(&target, &package) {
        return Ok(target);
    }
    let part = target.with_extension("part");
    let _ = fs::remove_file(&part);
    let result = (|| {
        let mut out = fs::File::create_new(&part).map_err(|e| e.to_string())?;
        let file = fs::File::open(source).map_err(|e| e.to_string())?;
        std::io::copy(&mut file.take(package.size + 1), &mut out).map_err(|e| e.to_string())?;
        drop(out);
        if !matches(&part, &package) {
            return Err("The file changed during import.".to_string());
        }
        fs::rename(&part, &target).map_err(|e| e.to_string())?;
        Ok(target)
    })();
    if result.is_err() {
        let _ = fs::remove_file(part);
    }
    result
}

pub fn title(id: &str) -> Result<String, String> {
    Ok(lookup(id)?.name)
}
