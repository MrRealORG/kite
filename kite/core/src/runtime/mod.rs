//! KITE Android runtime: parses an APK, runs its DEX bytecode on the KITE
//! virtual machine with Java and Android framework shims, and runs ARM64 JNI
//! libraries on a private AArch64 interpreter. The player talks to it through
//! a small JSON event protocol; no host handle ever reaches the app.
pub mod a64;
pub mod dex;
pub mod droid;
pub mod fw;
pub mod gfx;
pub mod gles;
pub mod jlib;
pub mod jlib2;
pub mod jtime;
pub mod misc;
pub mod nativelib;
pub mod net;
pub mod network;
pub mod reflect;
pub mod regex;
pub mod resources;
pub mod sqlite;
pub mod views;
pub mod vm;
use resources::Table;
use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::sync::Arc;
use zip::ZipArchive;
pub type R<T> = Result<T, String>;
#[derive(Clone, Copy)]
pub struct Reader<'a>(pub &'a [u8]);
impl<'a> Reader<'a> {
    pub fn slice(self, p: usize, n: usize) -> R<&'a [u8]> {
        self.0.get(p..p.checked_add(n).ok_or("Offset overflow")?).ok_or("Truncated APK data".into())
    }
    pub fn byte(self, p: usize) -> R<u8> {
        self.0.get(p).copied().ok_or("Invalid byte offset".into())
    }
    pub fn u16(self, p: usize) -> R<u16> {
        let s = self.slice(p, 2)?;
        Ok(u16::from_le_bytes([s[0], s[1]]))
    }
    pub fn u32(self, p: usize) -> R<u32> {
        let s = self.slice(p, 4)?;
        Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }
    pub fn leb(self, p: &mut usize) -> R<usize> {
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
    vm: vm::Vm,
    pub package: String,
    pub label: String,
}
// The VM uses Rc internally but every Rc it holds is owned by this Runtime and
// never escapes it; the Runtime is only ever used behind a Mutex.
unsafe impl Send for Runtime {}

fn entry(z: &mut ZipArchive<Cursor<&[u8]>>, name: &str, max: u64) -> R<Vec<u8>> {
    let f = z.by_name(name).map_err(|_| format!("Missing {name}"))?;
    if f.size() > max || f.is_symlink() {
        return Err(format!("{name} exceeds KITE limits"));
    }
    let mut data = vec![];
    f.take(max + 1).read_to_end(&mut data).map_err(|e| e.to_string())?;
    if data.len() as u64 > max {
        return Err("Oversized entry".into());
    }
    Ok(data)
}
/// The launcher activity's theme, else the application's.
fn theme_of(tags: &[resources::Tag], entry: &str) -> u32 {
    let id = |t: &resources::Tag| t.2.get("theme").and_then(|v| v.strip_prefix('@')).and_then(|v| v.parse::<u32>().ok());
    let simple = entry.trim_start_matches('L').trim_end_matches(';').rsplit('/').next().unwrap_or("").to_string();
    let act = tags.iter().filter(|t| t.1 == "activity").find(|t| t.2.get("name").is_some_and(|n| n.rsplit('.').next() == Some(simple.as_str()))).and_then(id);
    act.or_else(|| tags.iter().find(|t| t.1 == "application").and_then(id)).unwrap_or(0)
}
fn err_text(vm: &mut vm::Vm, e: vm::Ex) -> String {
    match e {
        vm::Ex::Fatal(s) => s,
        vm::Ex::Throw(t) => format!("Uncaught {}", vm.describe(t)),
    }
}
impl Runtime {
    pub fn load(data: &[u8]) -> R<(String, String, Self)> {
        let mut zip = ZipArchive::new(Cursor::new(data)).map_err(|_| "Invalid APK archive")?;
        if zip.len() > 40000 {
            return Err("This package exceeds KITE's archive entry limit.".into());
        }
        let manifest = resources::xml(&entry(&mut zip, "AndroidManifest.xml", 2 << 20)?)?;
        if zip.index_for_name("classes.dex").is_none() {
            let native_only = manifest.iter().any(|t| t.1 == "meta-data" && t.2.get("name").is_some_and(|n| n == "android.app.lib_name"));
            return Err(if native_only {
                "This is a NativeActivity app with no Java code. KITE runs DEX apps (with optional ARM64 JNI libraries), not native-only activities.".into()
            } else {
                "No classes.dex. Split or native-only APKs are not supported.".into()
            });
        }
        let (table, names, styles) = if zip.index_for_name("resources.arsc").is_some() {
            let raw = entry(&mut zip, "resources.arsc", 32 << 20)?;
            (resources::table(&raw)?, resources::names(&raw).unwrap_or_default(), resources::styles(&raw).unwrap_or_default())
        } else {
            (Table::new(), HashMap::new(), Default::default())
        };
        let (package, label, class) = resources::manifest(&manifest, &table)?;
        let mut dexes = vec![];
        let mut total = 0usize;
        for i in 1..=64 {
            let name = if i == 1 { "classes.dex".to_string() } else { format!("classes{i}.dex") };
            if zip.index_for_name(&name).is_none() {
                break;
            }
            let bytes = entry(&mut zip, &name, 64 << 20)?;
            total += bytes.len();
            if total > 160 << 20 {
                return Err("The app's DEX code exceeds KITE's 160 MiB limit.".into());
            }
            dexes.push(dex::Dex::parse(&bytes).map_err(|e| format!("{name}: {e}"))?);
        }
        let app_class = manifest.iter().find(|t| t.1 == "application").and_then(|t| t.2.get("name")).map(|c| {
            let full = if c.starts_with('.') { format!("{package}{c}") } else if !c.contains('.') { format!("{package}.{c}") } else { c.clone() };
            format!("L{};", full.replace('.', "/"))
        });
        let internet = manifest.iter().any(|t| t.1 == "uses-permission" && t.2.get("name").is_some_and(|v| v == "android.permission.INTERNET"));
        let perms: Vec<String> = manifest.iter().filter(|t| t.1 == "uses-permission").filter_map(|t| t.2.get("name").cloned()).collect();
        let mut vm = vm::Vm::new(dexes);
        let mut d = droid::Droid::new(Arc::from(data), package.clone(), label.clone(), class, table, names);
        d.internet = internet;
        d.perms = perms;
        d.components = components(&manifest, &package);
        d.app_class = app_class;
        d.styles = styles;
        d.theme = theme_of(&manifest, &d.entry);
        vm.ext = Some(Box::new(d));
        jlib::register(&mut vm);
        reflect::register(&mut vm);
        misc::register_async(&mut vm);
        vm.fuel = 400_000_000;
        if let Err(e) = droid::start(&mut vm) {
            let msg = err_text(&mut vm, e);
            let native = zip.file_names().any(|n| n.starts_with("lib/") && n.ends_with(".so"));
            let arm64 = zip.file_names().any(|n| n.starts_with("lib/arm64-v8a/"));
            return Err(if native && !arm64 { format!("{msg} (this APK's native code is not ARM64)") } else { msg });
        }
        Ok((package.clone(), label.clone(), Self { vm, package, label }))
    }
    pub fn consent(&mut self, callback: fn(&str) -> bool) {
        droid::st(&mut self.vm).consent = Some(callback)
    }
    pub fn event(&mut self, input: &str) -> Vec<u8> {
        let r = droid::event(&mut self.vm, input);
        let v = match r {
            Ok(mut v) => {
                let log = nativelib::native_log(&mut self.vm);
                let mut all = std::mem::take(&mut droid::st(&mut self.vm).log);
                all.extend(log);
                if !all.is_empty() {
                    v["log"] = serde_json::json!(all);
                }
                v
            }
            Err(e) => {
                let msg = err_text(&mut self.vm, e);
                serde_json::json!({ "error": msg })
            }
        };
        serde_json::to_vec(&v).unwrap_or_default()
    }
    /// Image bytes the player shows: res/ and assets/ entries of the APK and decoded app bitmaps.
    pub fn resource(&mut self, path: &str) -> Option<(&'static str, Vec<u8>)> {
        if let Some(id) = path.strip_prefix("/bmp/") {
            let r: vm::Ref = id.parse().ok()?;
            let b = droid::st(&mut self.vm).bitmaps.get(&r)?.data.clone()?;
            return Some((image_mime(&b), b));
        }
        let name = path.strip_prefix("/res/")?;
        if !(name.starts_with("res/") || name.starts_with("assets/")) || name.contains("..") || name.contains('\\') {
            return None;
        }
        let lower = name.to_ascii_lowercase();
        if !lower.ends_with(".png") && !lower.ends_with(".jpg") && !lower.ends_with(".jpeg") && !lower.ends_with(".webp") && !lower.ends_with(".gif") {
            return None;
        }
        let b = droid::zip_entry(&mut self.vm, name, 16 << 20)?;
        Some((image_mime(&b), b))
    }
    /// Framework methods the app called that KITE only stubs (for diagnostics).
    pub fn stubs(&self) -> Vec<(String, u32)> {
        self.vm.stubs.iter().map(|(k, v)| (k.clone(), *v)).collect()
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
                assert!(dex::Dex::parse(&data).is_err());
                if size >= 8 {
                    data[..8].copy_from_slice(b"dex\n035\0");
                    assert!(dex::Dex::parse(&data).is_err());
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
        assert!(dex::Dex::parse(&blob).is_err());
        assert!(Reader(&[255; 5]).leb(&mut 0).is_err());
    }
    #[test]
    fn manifest_follows_launcher_alias_and_ignores_other_activities() {
        let node = |d, n: &str, k: &str, v: &str| (d, n.to_owned(), HashMap::from([(k.to_owned(), v.to_owned())]));
        let tags = vec![
            node(0, "manifest", "package", "app.example"),
            node(1, "application", "label", "Demo"),
            node(2, "activity", "name", ".Splash"),
            node(2, "activity-alias", "targetActivity", ".Main"),
            node(3, "intent-filter", "", ""),
            node(4, "action", "name", "android.intent.action.MAIN"),
            node(4, "category", "name", "android.intent.category.LAUNCHER"),
        ];
        assert_eq!(resources::manifest(&tags, &Table::new()).unwrap().2, "Lapp/example/Main;");
        assert!(resources::manifest(&tags[..6], &Table::new()).is_err());
    }
}

/// Collect activities, services, receivers and providers with their meta-data from the manifest.
fn components(tags: &[resources::Tag], package: &str) -> Vec<(String, String, Vec<(String, String)>)> {
    let mut out: Vec<(String, String, Vec<(String, String)>)> = vec![];
    let mut cur: Vec<(usize, usize)> = vec![];
    for t in tags {
        while cur.last().is_some_and(|c| c.1 >= t.0) {
            cur.pop();
        }
        match t.1.as_str() {
            "application" | "activity" | "activity-alias" | "service" | "receiver" | "provider" => {
                let desc = if t.1 == "application" {
                    String::new()
                } else {
                    let c = t.2.get("name").cloned().unwrap_or_default();
                    let full = if c.starts_with('.') { format!("{package}{c}") } else if !c.contains('.') { format!("{package}.{c}") } else { c };
                    format!("L{};", full.replace('.', "/"))
                };
                out.push((t.1.clone(), desc, vec![]));
                cur.push((out.len() - 1, t.0));
            }
            "meta-data" => {
                if let (Some(&(i, d)), Some(n)) = (cur.last(), t.2.get("name")) {
                    if d + 1 != t.0 {
                        continue;
                    }
                    let v = t.2.get("value").or_else(|| t.2.get("resource")).cloned().unwrap_or_default();
                    out[i].2.push((n.clone(), v));
                }
            }
            _ => (),
        }
    }
    out
}

fn image_mime(b: &[u8]) -> &'static str {
    if b.starts_with(b"\x89PNG") {
        "image/png"
    } else if b.starts_with(&[0xff, 0xd8]) {
        "image/jpeg"
    } else if b.starts_with(b"GIF8") {
        "image/gif"
    } else if b.len() > 12 && &b[8..12] == b"WEBP" {
        "image/webp"
    } else {
        "application/octet-stream"
    }
}
