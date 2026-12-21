// Keep a byte-identical copy of working imports so that desktop shortcuts
// survive moving the original APK. Never use manifest text as a host path.
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};
type R<T> = Result<T, String>;
#[derive(Serialize, Deserialize)]
pub struct Local {
    pub id: String,
    pub name: String,
    pub package: String,
}
pub fn valid(id: &str) -> bool {
    id.strip_prefix("local-").is_some_and(|s| {
        s.len() == 64
            && s.bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    })
}
fn path(dir: &Path, id: &str) -> R<PathBuf> {
    if !valid(id) {
        return Err("Invalid local APK ID".into());
    }
    Ok(dir.join(format!("{id}.apk")))
}
pub fn library(dir: &Path) -> Vec<Local> {
    let mut items: Vec<Local> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|f| {
            let p = f.path();
            if p.extension()?.to_str()? != "json" || f.metadata().ok()?.len() > 16384 {
                return None;
            }
            let item: Local = serde_json::from_slice(&fs::read(&p).ok()?).ok()?;
            (p.file_stem()?.to_str()? == item.id && path(dir, &item.id).ok()?.is_file())
                .then_some(item)
        })
        .collect();
    items.sort_by(|a, b| a.name.cmp(&b.name));
    items
}
pub fn reopen(dir: &Path, id: &str) -> R<PathBuf> {
    let target = path(dir, id)?;
    if !target.is_file() {
        return Err("Saved APK missing. Reimport the original file.".into());
    }
    if super::sha256_of(&target).map_err(|e| e.to_string())? != id[6..] {
        return Err("Saved APK changed. Remove the local copy and reimport it.".into());
    }
    Ok(target)
}
pub fn remove(dir: &Path, id: &str) -> R<()> {
    let file = path(dir, id)?;
    fs::remove_file(&file).map_err(|e| e.to_string())?;
    let _ = fs::remove_file(file.with_extension("json"));
    Ok(())
}
fn save(target: &Path, bytes: &[u8]) -> R<()> {
    let tmp = target.with_extension(format!("part-{}", std::process::id()));
    let mut out = fs::File::create_new(&tmp).map_err(|e| e.to_string())?;
    let result = out.write_all(bytes).and_then(|_| out.sync_all());
    drop(out);
    let saved = result.and_then(|_| fs::rename(&tmp, target));
    if saved.is_err() {
        let _ = fs::remove_file(tmp);
    }
    saved.map_err(|e| e.to_string())
}
pub fn import(dir: &Path, src: &Path) -> R<(PathBuf, String)> {
    if !src
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("apk"))
    {
        return Err("Select one standalone .apk file.".into());
    }
    let bytes = kite_core::Game::read_local(src)?;
    let game = kite_core::Game::from_local(&bytes)?;
    let item = Local {
        id: game.profile.id,
        package: game.package.ok_or("Missing Android package")?,
        name: game
            .profile
            .name
            .chars()
            .filter(|c| !c.is_control())
            .take(90)
            .collect(),
    };
    let target = path(dir, &item.id)?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    if !target.exists() {
        save(&target, &bytes)?;
    } else {
        reopen(dir, &item.id)?;
    }
    let meta = target.with_extension("json");
    if !meta.exists() {
        save(
            &meta,
            &serde_json::to_vec(&item).map_err(|e| e.to_string())?,
        )?;
    }
    Ok((target, item.id))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_path_validation() {
        assert!(valid(&format!("local-{}", "a".repeat(64))));
        for s in ["..", "local-../", "local-", "local-a", "org.example"] {
            assert!(!valid(s))
        }
    }
}
