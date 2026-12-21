//! Restricted runtime. It never loads Android native libraries, exposes
//! host handles to DEX, or executes APK JavaScript.
mod arm;
mod bridge;
mod gl;
mod machine;
mod network;
mod resources;
use resources::Table;
use serde::Serialize;
use std::collections::HashMap;
use std::io::{Cursor, Read};
use zip::ZipArchive;
type R<T> = Result<T, String>;
#[derive(Clone, Copy)]
struct Reader<'a>(&'a [u8]);
impl<'a> Reader<'a> {
    fn slice(self, p: usize, n: usize) -> R<&'a [u8]> {
        self.0
            .get(p..p.checked_add(n).ok_or("Offset overflow")?)
            .ok_or("Truncated APK data".into())
    }
    fn byte(self, p: usize) -> R<u8> {
        self.0.get(p).copied().ok_or("Invalid byte offset".into())
    }
    fn u16(self, p: usize) -> R<u16> {
        let s = self.slice(p, 2)?;
        Ok(u16::from_le_bytes([s[0], s[1]]))
    }
    fn u32(self, p: usize) -> R<u32> {
        let s = self.slice(p, 4)?;
        Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }
    fn leb(self, p: &mut usize) -> R<usize> {
        let mut x = 0;
        for i in 0..5 {
            let b = self.byte(*p)?;
            *p += 1;
            x |= ((b & 127) as usize) << (7 * i);
            if b < 128 {
                return Ok(x);
            }
        }
        Err("Invalid DEX integer".into())
    }
}
pub struct Runtime {
    program: machine::Program,
    vm: bridge::State,
}
fn entry(z: &mut ZipArchive<Cursor<&[u8]>>, name: &str, max: u64) -> R<Vec<u8>> {
    let f = z.by_name(name).map_err(|_| format!("Missing {name}"))?;
    if f.size() > max || f.is_symlink() {
        return Err(format!("{name} exceeds KITE limits"));
    }
    let mut data = vec![];
    f.take(max + 1)
        .read_to_end(&mut data)
        .map_err(|e| e.to_string())?;
    if data.len() as u64 > max {
        return Err("Oversized entry".into());
    }
    Ok(data)
}
impl Runtime {
    pub fn load(data: &[u8]) -> R<(String, String, Self)> {
        let mut zip = ZipArchive::new(Cursor::new(data)).map_err(|_| "Invalid APK archive")?;
        if zip.len() > 24000 {
            return Err("This large package exceeds Core's archive limit.".into());
        }
        let manifest = resources::xml(&entry(&mut zip, "AndroidManifest.xml", 1024 * 1024)?)?;
        let mut layouts = HashMap::new();
        let native = zip
            .file_names()
            .any(|n| n.starts_with("lib/") && n.ends_with(".so"));
        if zip.index_for_name("classes.dex").is_none() {
            return Err(
                "No classes.dex. Native-only and split APKs need more runtime support.".into(),
            );
        }
        if zip.index_for_name("classes2.dex").is_some() {
            return Err("Multiple DEX files are not yet supported.".into());
        }
        let table = if zip.index_for_name("resources.arsc").is_some() {
            resources::table(&entry(&mut zip, "resources.arsc", 8 << 20)?)?
        } else {
            Table::new()
        };
        let (package, name, class) = resources::manifest(&manifest, &table)?;
        let mut limit = 2usize << 20;
        for path in table
            .values()
            .filter(|s| s.starts_with("res/") && s.ends_with(".xml"))
        {
            if layouts.len() >= 256 || layouts.contains_key(path) {
                continue;
            }
            if let Ok(bytes) = entry(&mut zip, path, limit.min(262144) as u64) {
                limit -= bytes.len();
                layouts.insert(path.clone(), bytes);
            }
        }
        let dex = entry(&mut zip, "classes.dex", 8 << 20)?;
        let program = machine::Program::parse(&dex)?;
        let mut vm = bridge::State::new(table, layouts, package.clone(), class);
        vm.internet = manifest.iter().any(|tag| {
            tag.1 == "uses-permission"
                && tag
                    .2
                    .get("name")
                    .is_some_and(|v| v == "android.permission.INTERNET")
        });
        let mut native_budget = 8usize << 20;
        let libs = zip
            .file_names()
            .filter(|s| s.starts_with("lib/arm64-v8a/lib") && s.ends_with(".so"))
            .take(16)
            .map(str::to_owned)
            .collect::<Vec<_>>();
        for name in libs {
            if let Ok(data) = entry(&mut zip, &name, native_budget as u64) {
                native_budget -= data.len();
                vm.libraries.add(name, data);
            }
        }
        if let Err(e) = vm.start(&program) {
            return Err(if native {
                format!("{e} Only simple ARM64 integer JNI functions are supported.")
            } else {
                e
            });
        }
        Ok((package, name, Self { program, vm }))
    }
    pub fn consent(&mut self, callback: fn(&str) -> bool) {
        self.vm.consent = Some(callback)
    }
    pub fn event(&mut self, input: &str) -> Vec<u8> {
        let result = self.vm.event(&self.program, input);
        match result {
            Ok(v) => v,
            Err(e) => serde_json::to_vec(&serde_json::json!({"error":e})).unwrap_or_default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_short_and_malformed_headers() {
        for size in 0..150 {
            for byte in [0u8, 1, 0xff] {
                let mut data = vec![byte; size];
                assert!(resources::xml(&data).is_err());
                assert!(machine::Program::parse(&data).is_err());
                if size >= 8 {
                    data[..8].copy_from_slice(b"dex\n035\0");
                    assert!(machine::Program::parse(&data).is_err());
                }
            }
        }
    }
    #[test]
    fn rejects_broken_offsets() {
        let mut blob = [0u8; 112];
        blob[..8].copy_from_slice(b"dex\n039\0");
        blob[32] = 112;
        blob[56] = 1;
        blob[60..64].fill(255);
        assert!(machine::Program::parse(&blob).is_err());
        assert!(Reader(&[255; 5]).leb(&mut 0).is_err());
    }
    #[test]
    fn manifest_follows_launcher_alias_and_ignores_other_activities() {
        let node = |d, n: &str, k: &str, v: &str| {
            (
                d,
                n.to_owned(),
                HashMap::from([(k.to_owned(), v.to_owned())]),
            )
        };
        let tags = vec![
            node(0, "manifest", "package", "app.example"),
            node(1, "application", "label", "Demo"),
            node(2, "activity", "name", ".Splash"),
            node(2, "activity-alias", "targetActivity", ".Main"),
            node(3, "intent-filter", "", ""),
            node(4, "action", "name", "android.intent.action.MAIN"),
            node(4, "category", "name", "android.intent.category.LAUNCHER"),
        ];
        assert_eq!(
            resources::manifest(&tags, &Table::new()).unwrap().2,
            "Lapp/example/Main;"
        );
        assert!(resources::manifest(&tags[..6], &Table::new()).is_err());
    }
}
