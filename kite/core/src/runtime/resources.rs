// Android binary XML and resource tables. Every offset is relative to the
// enclosing chunk. Resource references are data, never filesystem paths.
use super::{Reader, R};
use std::collections::HashMap;
pub type Table = HashMap<u32, String>;
pub type Tag = (usize, String, HashMap<String, String>);

fn chunks(data: &[u8]) -> R<Vec<Reader<'_>>> {
    let mut r = Reader(data);
    let mut out = vec![];
    while !r.0.is_empty() {
        let n = r.u32(4)? as usize;
        if n < 8 || r.u16(2)? as usize > n || out.len() >= 32768 {
            return Err("Invalid resource chunk".into());
        }
        out.push(Reader(r.slice(0, n)?));
        r = Reader(&r.0[n..]);
    }
    Ok(out)
}
fn pool(r: Reader) -> R<Vec<String>> {
    let count = r.u32(8)? as usize;
    let base = r.u32(20)? as usize;
    if count > 65536 {
        return Err("Resource string pool too large".into());
    }
    let mut left = 4usize << 20;
    (0..count)
        .map(|i| {
            let mut off = base + r.u32(r.u16(2)? as usize + 4 * i)? as usize;
            let utf8 = r.u32(16)? & 256 != 0;
            if utf8 {
                off += if r.byte(off)? & 128 == 0 { 1 } else { 2 };
                let b = r.byte(off)? as usize;
                off += 1;
                let n = if b < 128 {
                    b
                } else {
                    off += 1;
                    ((b & 127) << 8) + r.byte(off - 1)? as usize
                };
                left = left.checked_sub(n).ok_or("String limit")?;
                Ok(String::from_utf8_lossy(r.slice(off, n)?).into_owned())
            } else {
                let n = r.u16(off)? as usize;
                off += 2;
                if n >= 32768 {
                    return Err("Long UTF-16 resource".into());
                }
                left = left.checked_sub(2 * n).ok_or("String limit")?;
                Ok(String::from_utf16_lossy(
                    &r.slice(off, 2 * n)?
                        .chunks_exact(2)
                        .map(|s| u16::from_le_bytes([s[0], s[1]]))
                        .collect::<Vec<_>>(),
                ))
            }
        })
        .collect()
}
fn string(pool: &[String], i: u32) -> R<&str> {
    pool.get(i as usize)
        .map(String::as_str)
        .filter(|s| s.len() <= 4096)
        .ok_or("Invalid resource string".into())
}
fn value(p: &[String], kind: u8, v: u32) -> R<String> {
    Ok(match kind {
        3 => string(p, v)?.to_string(),
        1 => format!("@{v}"),
        0x1c..=0x1f => format!("#{:06x}", v & 0xffffff),
        5 => (v as i32 >> 8).to_string(),
        _ => v.to_string(),
    })
}
pub fn resolve(table: &Table, s: &str) -> String {
    let mut v = s;
    for _ in 0..8 {
        if let Some(next) = v
            .strip_prefix('@')
            .and_then(|v| v.parse().ok())
            .and_then(|k: u32| table.get(&k))
        {
            v = next
        } else {
            break;
        }
    }
    match v.strip_prefix('@').and_then(|s| s.parse::<u32>().ok()) {
        Some(0x01060014) => "#99cc00".into(),
        Some(0x0106000b) => "#ffffff".into(),
        Some(0x0106000c) => "#000000".into(),
        _ => v.into(),
    }
}
pub fn xml(data: &[u8]) -> R<Vec<Tag>> {
    let r = Reader(data);
    if r.u16(0)? != 3 {
        return Err("Expected compiled Android XML".into());
    }
    let mut depth = 0usize;
    let mut pool_data = vec![];
    let mut out = vec![];
    let mut budget = 1usize << 20;
    for c in chunks(data.get(8..).ok_or("Missing XML body")?)? {
        match c.u16(0)? {
            1 => pool_data = pool(c)?,
            0x102 => {
                let name = string(&pool_data, c.u32(20)?)?;
                let (start, stride, n) = (
                    16 + c.u16(24)? as usize,
                    c.u16(26)? as usize,
                    c.u16(28)? as usize,
                );
                if depth > 64 || stride < 20 || n > 128 || out.len() > 4096 || name.len() > 256 {
                    return Err("Excessive XML nesting or elements".into());
                }
                let mut attrs = HashMap::new();
                for i in 0..n {
                    let a = start + i * stride;
                    let key = string(&pool_data, c.u32(a + 4)?)?;
                    let v = value(&pool_data, c.byte(a + 15)?, c.u32(a + 16)?)?;
                    budget = budget
                        .checked_sub(key.len() + v.len() + 32)
                        .ok_or("Excessive XML attributes")?;
                    attrs.insert(key.to_string(), v);
                }
                out.push((depth, name.to_string(), attrs));
                depth += 1;
            }
            0x103 => depth = depth.checked_sub(1).ok_or("Unbalanced XML")?,
            _ => (),
        }
    }
    if depth != 0 || out.is_empty() {
        return Err("Incomplete Android XML".into());
    }
    Ok(out)
}
pub fn manifest(tags: &[Tag], table: &Table) -> R<(String, String, String)> {
    let pkg = tags[0].2.get("package").ok_or("Missing package")?;
    if tags[0].1 != "manifest"
        || pkg.len() > 220
        || !pkg
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._".contains(&b))
    {
        return Err("Invalid package".into());
    }
    let mut label = pkg.clone();
    for (i, (depth, name, attrs)) in tags.iter().enumerate() {
        if name == "application" {
            if let Some(v) = attrs.get("label") {
                label = resolve(table, v)
            }
        }
        if name != "activity" && name != "activity-alias" {
            continue;
        }
        let mut main = false;
        let mut launcher = false;
        for (d, k, v) in &tags[i + 1..] {
            if d <= depth {
                break;
            }
            if k == "intent-filter" {
                main = false;
                launcher = false
            }
            let s = v.get("name").map(String::as_str).unwrap_or("");
            main |= k == "action" && s == "android.intent.action.MAIN";
            launcher |= k == "category" && s == "android.intent.category.LAUNCHER";
            if main && launcher {
                let class = attrs
                    .get("targetActivity")
                    .or_else(|| attrs.get("name"))
                    .ok_or("Missing activity name")?;
                let full = if class.starts_with('.') {
                    format!("{pkg}{class}")
                } else if !class.contains('.') {
                    format!("{pkg}.{class}")
                } else {
                    class.clone()
                };
                if let Some(v) = attrs.get("label") {
                    label = resolve(table, v)
                }
                return Ok((pkg.clone(), label, format!("L{};", full.replace('.', "/"))));
            }
        }
    }
    Err("No launcher activity. Choose a complete APK with a home screen entry.".into())
}
pub fn table(data: &[u8]) -> R<Table> {
    let mut t = Table::new();
    let mut strings = vec![];
    let mut remaining = 8usize << 20;
    let mut entries = 0;
    if data.is_empty() {
        return Ok(t);
    }
    if Reader(data).u16(0)? != 2 {
        return Err("Invalid resources.arsc".into());
    }
    for pkg in chunks(data.get(12..).ok_or("Missing resource data")?)? {
        match pkg.u16(0)? {
            1 => strings = pool(pkg)?,
            0x200 => {
                let id = pkg.u32(8)? << 24;
                for c in chunks(
                    pkg.0
                        .get(pkg.u16(2)? as usize..)
                        .ok_or("Missing resource types")?,
                )? {
                    if c.u16(0)? != 0x201 {
                        continue;
                    }
                    let typ = (c.byte(8)? as u32) << 16;
                    let flags = c.byte(9)?;
                    let n = c.u32(12)? as usize;
                    let start = c.u32(16)? as usize;
                    let offsets = c.u16(2)? as usize;
                    entries += n;
                    if entries > 500000 {
                        return Err("Too many Android resources".into());
                    }
                    for i in 0..n {
                        let (idx, off) = if flags & 1 != 0 {
                            (
                                c.u16(offsets + i * 4)? as u32,
                                c.u16(offsets + i * 4 + 2)? as usize * 4,
                            )
                        } else if flags & 2 != 0 {
                            let off = c.u16(offsets + i * 2)?;
                            if off == 65535 {
                                continue;
                            }
                            (i as u32, off as usize * 4)
                        } else {
                            let off = c.u32(offsets + i * 4)?;
                            if off == u32::MAX {
                                continue;
                            }
                            (i as u32, off as usize)
                        };
                        let key = id | typ | idx;
                        if t.contains_key(&key) {
                            continue;
                        }
                        let pos = start + off;
                        let f = c.u16(pos + 2)?;
                        if f & 1 != 0 {
                            let count = c.u32(pos + 12)? as usize;
                            let header = c.u16(pos)? as usize;
                            if header >= 16 && count <= 256 {
                                let mut list = Vec::new();
                                for n in 0..count {
                                    let v = pos + header + 12 * n;
                                    if ![0x01000000, 0x02000000]
                                        .contains(&(c.u32(v)?.wrapping_sub(n as u32)))
                                    {
                                        break;
                                    }
                                    let s = value(&strings, c.byte(v + 7)?, c.u32(v + 8)?)?;
                                    remaining =
                                        remaining.checked_sub(s.len() + 8).ok_or("Array budget")?;
                                    list.push(s);
                                }
                                if list.len() == count {
                                    let s = serde_json::to_string(&list)
                                        .map_err(|_| "Invalid array")?;
                                    remaining = remaining
                                        .checked_sub(s.len() + 48)
                                        .ok_or("Resource budget")?;
                                    t.insert(key, s);
                                }
                            }
                            continue;
                        }
                        let (k, x) = if f & 8 != 0 {
                            ((f >> 8) as u8, c.u32(pos + 4)?)
                        } else {
                            let v = pos + c.u16(pos)? as usize;
                            (c.byte(v + 3)?, c.u32(v + 4)?)
                        };
                        let val = value(&strings, k, x)?;
                        remaining = remaining
                            .checked_sub(val.len() + 48)
                            .ok_or("Resource budget exceeded")?;
                        t.insert(key, val);
                    }
                }
            }
            _ => (),
        }
    }
    Ok(t)
}
