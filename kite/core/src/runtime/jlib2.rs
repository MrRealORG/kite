//! More java.* shims: Arrays, Collections, Objects, atomics, executors,
//! timers, dates, a private in-memory file system, streams, regex and org.json.
use super::jlib::*;
use super::vm::{fatal, Arr, Native, Ref, Vm, VR};
use std::collections::BTreeMap;

fn w(a: &[u32], i: usize) -> u64 {
    a[i] as u64 | ((*a.get(i + 1).unwrap_or(&0) as u64) << 32)
}
fn arr_items(vm: &mut Vm, r: Ref) -> VR<Vec<u64>> {
    if r == 0 {
        return Err(vm.npe("array"));
    }
    let a = vm.arr(r)?;
    Ok((0..a.len()).map(|i| a.get(i).unwrap_or(0)).collect())
}
fn elem(vm: &Vm, r: Ref) -> char {
    vm.class_name_of(r).chars().nth(1).unwrap_or('L')
}
fn prim_cmp(t: char, x: u64, y: u64) -> std::cmp::Ordering {
    match t {
        'J' => (x as i64).cmp(&(y as i64)),
        'F' => f32::from_bits(x as u32).total_cmp(&f32::from_bits(y as u32)),
        'D' => f64::from_bits(x).total_cmp(&f64::from_bits(y)),
        'C' => (x as u16).cmp(&(y as u16)),
        'B' | 'Z' => (x as i8).cmp(&(y as i8)),
        'S' => (x as i16).cmp(&(y as i16)),
        _ => (x as i32).cmp(&(y as i32)),
    }
}
fn arr_sort(vm: &mut Vm, a: &[u32], from: usize, to: Option<usize>, cmp: Ref) -> VR<u64> {
    let t = elem(vm, a[0]);
    let mut v = arr_items(vm, a[0])?;
    let to = to.unwrap_or(v.len()).min(v.len());
    let from = from.min(to);
    if t == 'L' || t == '[' {
        let mut refs: Vec<Ref> = v[from..to].iter().map(|x| *x as Ref).collect();
        sort(vm, &mut refs, cmp)?;
        for (i, r) in refs.into_iter().enumerate() {
            v[from + i] = r as u64
        }
    } else {
        v[from..to].sort_by(|x, y| prim_cmp(t, *x, *y));
    }
    let arr = vm.arr_mut(a[0])?;
    for (i, x) in v.into_iter().enumerate() {
        arr.set(i, x);
    }
    Ok(0)
}
fn new_list(vm: &mut Vm, v: Vec<Ref>) -> VR<Ref> {
    let r = vm.alloc("Ljava/util/ArrayList;")?;
    *list(vm, r)? = v;
    Ok(r)
}
fn copy_of(vm: &mut Vm, a: &[u32], from: usize, to: usize) -> VR<u64> {
    let cls = vm.class_name_of(a[0]);
    let v = arr_items(vm, a[0])?;
    let r = vm.new_array(&cls, to.saturating_sub(from))?;
    let arr = vm.arr_mut(r)?;
    for i in from..to {
        arr.set(i - from, v.get(i).copied().unwrap_or(0));
    }
    Ok(r as u64)
}

// ---------- virtual file system ----------
#[derive(Default)]
pub struct Files {
    pub map: BTreeMap<String, Vec<u8>>,
    pub dirty: bool,
}
pub fn files(vm: &mut Vm) -> &mut Files {
    if vm.ext.as_ref().is_some_and(|e| e.is::<super::droid::Droid>()) {
        return &mut super::droid::st(vm).files;
    }
    let ext = vm.ext.get_or_insert_with(|| Box::new(Files::default()));
    if !ext.is::<Files>() {
        *ext = Box::new(Files::default());
    }
    ext.downcast_mut::<Files>().unwrap()
}
fn norm(p: &str) -> String {
    let mut out: Vec<&str> = vec![];
    for part in p.split('/') {
        match part {
            "" | "." => (),
            ".." => {
                out.pop();
            }
            x => out.push(x),
        }
    }
    format!("/{}", out.join("/"))
}
fn path_of(vm: &mut Vm, f: Ref) -> VR<String> {
    if let Some(s) = vm.s(f) {
        return Ok(norm(&s));
    }
    let p = vm.xget(f, "path") as Ref;
    Ok(norm(&vm.st(p)))
}
fn file_new(vm: &mut Vm, path: &str) -> VR<Ref> {
    let r = vm.alloc("Ljava/io/File;")?;
    let s = vm.str(&norm(path))?;
    vm.xset(r, "path", s as u64);
    Ok(r)
}
pub fn read_file(vm: &mut Vm, p: &str) -> Option<Vec<u8>> {
    files(vm).map.get(&norm(p)).cloned()
}
pub fn write_file(vm: &mut Vm, p: &str, data: Vec<u8>, append: bool) -> VR<()> {
    let fs = files(vm);
    let total: usize = fs.map.values().map(|v| v.len()).sum();
    if total + data.len() > 8 << 20 {
        return fatal("The app's private storage exceeded KITE's 8 MB limit");
    }
    let e = fs.map.entry(norm(p)).or_default();
    if !append {
        e.clear()
    }
    e.extend(data);
    fs.dirty = true;
    Ok(())
}
fn is_dir(vm: &mut Vm, p: &str) -> bool {
    let p = norm(p);
    let pre = format!("{}/", p.trim_end_matches('/'));
    p == "/" || files(vm).map.keys().any(|k| k.starts_with(&pre))
}

// ---------- streams ----------
pub struct InStream {
    pub data: Vec<u8>,
    pub pos: usize,
    pub mark: usize,
}
crate::host_data!(InStream);
pub struct OutStream {
    pub data: Vec<u8>,
    pub path: Option<String>,
    pub append: bool,
    pub target: Ref,
}
crate::host_data!(OutStream, s, o, { o.push(s.target) });
pub fn in_stream(vm: &mut Vm, cls: &str, data: Vec<u8>) -> VR<Ref> {
    vm.new_host(cls, Box::new(InStream { data, pos: 0, mark: 0 }))
}
fn ins(vm: &mut Vm, r: Ref) -> VR<&mut InStream> {
    if vm.host::<InStream>(r).is_none() {
        // wrapper streams forward to the inner stream
        let inner = vm.xget(r, "in") as Ref;
        if inner != 0 && inner != r {
            return ins(vm, inner);
        }
        return Err(vm.throw("Ljava/io/IOException;", "Stream closed"));
    }
    Ok(vm.host_mut::<InStream>(r).unwrap())
}
fn outs(vm: &mut Vm, r: Ref) -> VR<&mut OutStream> {
    if vm.host::<OutStream>(r).is_none() {
        let inner = vm.xget(r, "out") as Ref;
        if inner != 0 && inner != r {
            return outs(vm, inner);
        }
        let c = vm.cls_of(r).ok_or("null")?;
        vm.om(r)?.n = Native::Host(Box::new(OutStream { data: vec![], path: None, append: false, target: 0 }));
        let _ = c;
    }
    Ok(vm.host_mut::<OutStream>(r).unwrap())
}
fn out_write(vm: &mut Vm, r: Ref, b: &[u8]) -> VR<()> {
    if vm.host::<OutStream>(r).is_none() && vm.xget(r, "out") == 0 && vm.guest_method(r, "write", "(I)V").is_some() {
        for &x in b {
            vm.vcall(r, "write", "(I)V", &[x as u32])?;
        }
        return Ok(());
    }
    let o = outs(vm, r)?;
    if o.data.len() + b.len() > 16 << 20 {
        return fatal("Output stream exceeds 16 MB");
    }
    o.data.extend_from_slice(b);
    Ok(())
}
fn out_flush(vm: &mut Vm, r: Ref) -> VR<()> {
    let (path, data, append) = {
        let o = outs(vm, r)?;
        match &o.path {
            Some(p) => (p.clone(), std::mem::take(&mut o.data), o.append),
            None => return Ok(()),
        }
    };
    write_file(vm, &path, data, append)?;
    outs(vm, r)?.append = true;
    Ok(())
}
fn read_all(vm: &mut Vm, r: Ref) -> VR<Vec<u8>> {
    if vm.host::<InStream>(r).is_none() && vm.xget(r, "in") == 0 && vm.guest_method(r, "read", "()I").is_some() {
        let mut out = vec![];
        for _ in 0..(16 << 20) {
            let b = vm.vcall(r, "read", "()I", &[])? as i32;
            if b < 0 {
                break;
            }
            out.push(b as u8)
        }
        return Ok(out);
    }
    let s = ins(vm, r)?;
    let v = s.data[s.pos..].to_vec();
    s.pos = s.data.len();
    Ok(v)
}
fn reader_text(vm: &mut Vm, r: Ref) -> VR<Ref> {
    // readers keep the decoded text in an InStream
    if vm.host::<InStream>(r).is_some() {
        return Ok(r);
    }
    let inner = vm.xget(r, "in") as Ref;
    if inner != 0 {
        if vm.host::<InStream>(inner).is_some() && vm.class_name_of(inner).contains("Reader") {
            return Ok(inner);
        }
        let data = read_all(vm, inner)?;
        let c = vm.cls_of(r).unwrap();
        let _ = c;
        vm.om(r)?.n = Native::Host(Box::new(InStream { data, pos: 0, mark: 0 }));
        return Ok(r);
    }
    Err(vm.throw("Ljava/io/IOException;", "Reader closed"))
}
fn read_line(vm: &mut Vm, r: Ref) -> VR<Option<String>> {
    let r = reader_text(vm, r)?;
    let s = ins(vm, r)?;
    if s.pos >= s.data.len() {
        return Ok(None);
    }
    let rest = &s.data[s.pos..];
    let (line, used) = match rest.iter().position(|&b| b == b'\n') {
        Some(i) => (&rest[..i], i + 1),
        None => (rest, rest.len()),
    };
    let t = String::from_utf8_lossy(line).trim_end_matches('\r').to_string();
    s.pos += used;
    Ok(Some(t))
}

// ---------- JSON ----------
fn json_to_guest(vm: &mut Vm, v: &serde_json::Value) -> VR<Ref> {
    use serde_json::Value as J;
    Ok(match v {
        J::Null => {
            let c = vm.sym("Lorg/json/JSONObject;");
            let n = vm.sym("NULL");
            vm.fw_static_get(c, n)? as Ref
        }
        J::Bool(b) => boxed(vm, "Ljava/lang/Boolean;", *b as u64)?,
        J::Number(n) => {
            if let Some(i) = n.as_i64() {
                if i >= i32::MIN as i64 && i <= i32::MAX as i64 {
                    boxed(vm, "Ljava/lang/Integer;", i as i32 as u32 as u64)?
                } else {
                    boxed(vm, "Ljava/lang/Long;", i as u64)?
                }
            } else {
                boxed(vm, "Ljava/lang/Double;", n.as_f64().unwrap_or(0.).to_bits())?
            }
        }
        J::String(s) => vm.str(s)?,
        J::Array(a) => {
            let r = vm.alloc("Lorg/json/JSONArray;")?;
            let mut items = vec![];
            for x in a {
                items.push(json_to_guest(vm, x)?)
            }
            *list(vm, r)? = items;
            r
        }
        J::Object(o) => {
            let r = vm.alloc("Lorg/json/JSONObject;")?;
            let m = jmap(vm, r)?;
            m.sorted = false;
            for (k, x) in o {
                let kr = vm.str(k)?;
                let xr = json_to_guest(vm, x)?;
                map_put(vm, r, kr, xr)?;
            }
            r
        }
    })
}
fn guest_to_json(vm: &mut Vm, r: Ref, depth: usize) -> VR<serde_json::Value> {
    use serde_json::Value as J;
    if depth > 64 {
        return fatal("JSON nesting too deep");
    }
    if r == 0 || vm.class_name_of(r) == "Lorg/json/JSONObject$Null;" {
        return Ok(J::Null);
    }
    let cls = vm.class_name_of(r);
    if let Some(s) = vm.s(r) {
        if matches!(vm.o(r)?.n, Native::Str(_)) {
            return Ok(J::String(s.to_string()));
        }
    }
    if let Some(p) = prim(vm, r) {
        return Ok(match cls.as_str() {
            "Ljava/lang/Boolean;" => J::Bool(p != 0),
            "Ljava/lang/Double;" => serde_json::Number::from_f64(f64::from_bits(p)).map(J::Number).unwrap_or(J::Null),
            "Ljava/lang/Float;" => serde_json::Number::from_f64(f32::from_bits(p as u32) as f64).map(J::Number).unwrap_or(J::Null),
            "Ljava/lang/Long;" => J::from(p as i64),
            _ => J::from(p as i32),
        });
    }
    if cls == "Lorg/json/JSONArray;" || matches!(vm.o(r)?.n, Native::List(_)) {
        let v = list(vm, r)?.clone();
        let mut out = vec![];
        for x in v {
            out.push(guest_to_json(vm, x, depth + 1)?)
        }
        return Ok(J::Array(out));
    }
    if matches!(vm.o(r)?.n, Native::Map(_)) {
        let v = map_items(vm, r)?;
        let mut o = serde_json::Map::new();
        for (k, x) in v {
            let ks = tostring(vm, k)?;
            o.insert(ks, guest_to_json(vm, x, depth + 1)?);
        }
        return Ok(J::Object(o));
    }
    Ok(J::String(tostring(vm, r)?))
}
fn jget(vm: &mut Vm, o: Ref, k: Ref, opt: bool) -> VR<Option<Ref>> {
    let is_arr = vm.class_name_of(o) == "Lorg/json/JSONArray;";
    let v = if is_arr {
        list(vm, o)?.get(k as usize).copied()
    } else {
        map_find(vm, o, k)?.map(|i| jmap(vm, o).map(|m| m.entries[i].unwrap().1)).transpose()?
    };
    if v.is_none() && !opt {
        let key = if is_arr { k.to_string() } else { vm.st(k) };
        return Err(vm.throw("Lorg/json/JSONException;", &format!("No value for {key}")));
    }
    Ok(v)
}
fn num_of(vm: &mut Vm, r: Ref) -> VR<f64> {
    if let Some(s) = vm.s(r) {
        return s.trim().parse::<f64>().map_err(|_| vm.throw("Lorg/json/JSONException;", "not a number"));
    }
    let p = prim(vm, r).unwrap_or(0);
    Ok(match vm.class_name_of(r).as_str() {
        "Ljava/lang/Double;" => f64::from_bits(p),
        "Ljava/lang/Float;" => f32::from_bits(p as u32) as f64,
        "Ljava/lang/Long;" => p as i64 as f64,
        _ => p as u32 as i32 as f64,
    })
}

// ---------- dates ----------
pub fn civil(ms: i64) -> (i64, u32, u32, u32, u32, u32, u32, u32) {
    let secs = ms.div_euclid(1000);
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400) as u32;
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    let dow = ((days + 4).rem_euclid(7)) as u32; // 0 = Sunday
    (y, m, d, rem / 3600, rem / 60 % 60, rem % 60, ms.rem_euclid(1000) as u32, dow)
}
pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}
pub fn local_offset_ms() -> i64 {
    std::env::var("KITE_TZ_OFFSET_MIN").ok().and_then(|v| v.parse::<i64>().ok()).unwrap_or(0) * 60000
}
const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
pub fn date_fmt(pat: &str, ms: i64) -> String {
    let (y, mo, d, h, mi, s, milli, dow) = civil(ms + local_offset_ms());
    let mut out = String::new();
    let c: Vec<char> = pat.chars().collect();
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        if ch == '\'' {
            i += 1;
            while i < c.len() && c[i] != '\'' {
                out.push(c[i]);
                i += 1
            }
            i += 1;
            continue;
        }
        let mut n = 1;
        while i + n < c.len() && c[i + n] == ch {
            n += 1
        }
        let num = |v: i64, n: usize| format!("{:0width$}", v, width = n);
        out += &match ch {
            'y' | 'Y' | 'u' => if n == 2 { num(y % 100, 2) } else { num(y, n) },
            'M' | 'L' => match n {
                1 | 2 => num(mo as i64, n),
                3 => MONTHS[mo as usize - 1][..3].to_string(),
                _ => MONTHS[mo as usize - 1].to_string(),
            },
            'd' => num(d as i64, n),
            'H' => num(h as i64, n),
            'k' => num(if h == 0 { 24 } else { h as i64 }, n),
            'h' => num(if h % 12 == 0 { 12 } else { (h % 12) as i64 }, n),
            'K' => num((h % 12) as i64, n),
            'm' => num(mi as i64, n),
            's' => num(s as i64, n),
            'S' => num(milli as i64 / 10i64.pow(3u32.saturating_sub(n as u32)), n),
            'a' => if h < 12 { "AM".into() } else { "PM".into() },
            'E' => if n >= 4 { DAYS[dow as usize].to_string() } else { DAYS[dow as usize][..3].to_string() },
            'z' | 'Z' | 'X' => "+0000".into(),
            _ if ch.is_ascii_alphabetic() => String::new(),
            _ => ch.to_string().repeat(n),
        };
        i += n
    }
    out
}
fn cal_get(vm: &mut Vm, c: Ref) -> i64 {
    vm.xget(c, "ms") as i64
}
fn cal_field(ms: i64, f: u32) -> i64 {
    let (y, mo, d, h, mi, s, milli, dow) = civil(ms + local_offset_ms());
    match f {
        1 => y,
        2 => mo as i64 - 1,
        5 => d as i64,
        6 => days_from_civil(y, mo as i64, d as i64) - days_from_civil(y, 1, 1) + 1,
        7 => dow as i64 + 1,
        9 => (h >= 12) as i64,
        10 => (h % 12) as i64,
        11 => h as i64,
        12 => mi as i64,
        13 => s as i64,
        14 => milli as i64,
        3 => (days_from_civil(y, mo as i64, d as i64) - days_from_civil(y, 1, 1)) / 7 + 1,
        4 => (d as i64 - 1) / 7 + 1,
        8 => (d as i64 - 1) / 7 + 1,
        0 => 1,
        15 | 16 => 0,
        _ => 0,
    }
}
fn cal_set(ms: i64, f: u32, v: i64) -> i64 {
    let off = local_offset_ms();
    let (y, mo, d, h, mi, s, milli, _) = civil(ms + off);
    let (mut y, mut mo, mut d, mut h, mut mi, mut s, mut milli) = (y, mo as i64, d as i64, h as i64, mi as i64, s as i64, milli as i64);
    match f {
        1 => y = v,
        2 => mo = v + 1,
        5 => d = v,
        10 | 11 => h = v,
        12 => mi = v,
        13 => s = v,
        14 => milli = v,
        6 => {
            d = 1;
            mo = 1;
            return (days_from_civil(y, 1, 1) + v - 1) * 86400000 + h * 3600000 + mi * 60000 + s * 1000 + milli - off;
        }
        7 => {
            let cur = cal_field(ms, 7);
            return ms + (v - cur) * 86400000;
        }
        _ => (),
    }
    // normalize month overflow
    y += (mo - 1).div_euclid(12);
    mo = (mo - 1).rem_euclid(12) + 1;
    (days_from_civil(y, mo, 1) + d - 1) * 86400000 + h * 3600000 + mi * 60000 + s * 1000 + milli - off
}
fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

pub fn register(vm: &mut Vm) {
    vm.reg("Ljava/util/Arrays;", &[
        ("asList", h!(vm, a, { let v = arr_items(vm, a[0])?.into_iter().map(|x| x as Ref).collect(); let r = new_list(vm, v)?; r as u64 })),
        ("sort([I)", h!(vm, a, arr_sort(vm, a, 0, None, 0)?)),
        ("sort([J)", h!(vm, a, arr_sort(vm, a, 0, None, 0)?)),
        ("sort([F)", h!(vm, a, arr_sort(vm, a, 0, None, 0)?)),
        ("sort([D)", h!(vm, a, arr_sort(vm, a, 0, None, 0)?)),
        ("sort([C)", h!(vm, a, arr_sort(vm, a, 0, None, 0)?)),
        ("sort([B)", h!(vm, a, arr_sort(vm, a, 0, None, 0)?)),
        ("sort([S)", h!(vm, a, arr_sort(vm, a, 0, None, 0)?)),
        ("sort([Ljava/lang/Object;)", h!(vm, a, arr_sort(vm, a, 0, None, 0)?)),
        ("sort([Ljava/lang/Object;Ljava/util/Comparator;)", h!(vm, a, arr_sort(vm, a, 0, None, a[1])?)),
        ("sort([III)", h!(vm, a, arr_sort(vm, a, a[1] as usize, Some(a[2] as usize), 0)?)),
        ("sort([Ljava/lang/Object;II)", h!(vm, a, arr_sort(vm, a, a[1] as usize, Some(a[2] as usize), 0)?)),
        ("sort([Ljava/lang/Object;IILjava/util/Comparator;)", h!(vm, a, arr_sort(vm, a, a[1] as usize, Some(a[2] as usize), a[3])?)),
        ("fill", h!(vm, a, {
            let n = vm.arr(a[0])?.len();
            let (from, to, v) = if a.len() >= 4 && !matches!(elem(vm, a[0]), 'J' | 'D') || a.len() == 5 { (a[1] as usize, a[2] as usize, w(a, 3)) } else { (0, n, w(a, 1)) };
            let t = elem(vm, a[0]);
            let v = if matches!(t, 'J' | 'D') { v } else { v as u32 as u64 };
            let arr = vm.arr_mut(a[0])?;
            for i in from..to.min(n) { arr.set(i, v); }
            0
        })),
        ("copyOf", h!(vm, a, { let n = a[1] as usize; copy_of(vm, a, 0, n)? })),
        ("copyOfRange", h!(vm, a, copy_of(vm, a, a[1] as usize, a[2] as usize)?)),
        ("equals", h!(vm, a, { if a[0] == 0 || a[1] == 0 { (a[0] == a[1]) as u64 } else { (arr_items(vm, a[0])? == arr_items(vm, a[1])?) as u64 } })),
        ("hashCode", h!(vm, a, { let v = arr_items(vm, a[0])?; let mut h = 1i32; for x in v { h = h.wrapping_mul(31).wrapping_add(x as i32) } h as u32 as u64 })),
        ("toString", h!(vm, a, { let s = deep_str(vm, a[0])?; vm.str(&s)? as u64 })),
        ("deepToString", h!(vm, a, { let s = deep_str(vm, a[0])?; vm.str(&s)? as u64 })),
        ("binarySearch", h!(vm, a, {
            let t = elem(vm, a[0]);
            let v = arr_items(vm, a[0])?;
            let key = if matches!(t, 'J' | 'D') { w(a, 1) } else { a[1] as u64 };
            if t == 'L' { let mut lo = 0i32; let mut hi = v.len() as i32 - 1; let mut res = None; while lo <= hi { let mid = (lo + hi) / 2; let c = compare(vm, v[mid as usize] as Ref, a[1], if a.len() > 2 { a[2] } else { 0 })?; if c < 0 { lo = mid + 1 } else if c > 0 { hi = mid - 1 } else { res = Some(mid); break } } res.unwrap_or(-(lo + 1)) as u32 as u64 }
            else { match v.binary_search_by(|x| prim_cmp(t, *x, key)) { Ok(i) => i as u64, Err(i) => (-(i as i32) - 1) as u32 as u64 } }
        })),
        ("stream", h!(vm, a, { let v = arr_items(vm, a[0])?.into_iter().map(|x| x as Ref).collect(); let r = vm.alloc("Ljava/util/stream/Stream;")?; *list(vm, r)? = v; r as u64 })),
    ]);
    vm.reg("Ljava/util/Collections;", &[
        ("sort", h!(vm, a, { let mut v = list(vm, a[0])?.clone(); sort(vm, &mut v, if a.len() > 1 { a[1] } else { 0 })?; *list(vm, a[0])? = v; 0 })),
        ("reverse", h!(vm, a, { list(vm, a[0])?.reverse(); 0 })),
        ("shuffle", h!(vm, a, {
            let n = list(vm, a[0])?.len();
            let rnd = if a.len() > 1 { a[1] } else { vm.alloc("Ljava/util/Random;")? };
            for i in (1..n).rev() { let j = vm.vcall(rnd, "nextInt", "(I)I", &[(i + 1) as u32])? as usize; list(vm, a[0])?.swap(i, j.min(i)); }
            0
        })),
        ("swap", h!(vm, a, { let l = list(vm, a[0])?; let (i, j) = (a[1] as usize, a[2] as usize); if i < l.len() && j < l.len() { l.swap(i, j) } 0 })),
        ("max", h!(vm, a, { let v = items(vm, a[0])?; let c = if a.len() > 1 { a[1] } else { 0 }; let mut best = *v.first().ok_or_else(|| vm.throw("Ljava/util/NoSuchElementException;", ""))?; for x in v { if compare(vm, x, best, c)? > 0 { best = x } } best as u64 })),
        ("min", h!(vm, a, { let v = items(vm, a[0])?; let c = if a.len() > 1 { a[1] } else { 0 }; let mut best = *v.first().ok_or_else(|| vm.throw("Ljava/util/NoSuchElementException;", ""))?; for x in v { if compare(vm, x, best, c)? < 0 { best = x } } best as u64 })),
        ("unmodifiableList", h!(vm, a, a[0] as u64)),
        ("unmodifiableSet", h!(vm, a, a[0] as u64)),
        ("unmodifiableMap", h!(vm, a, a[0] as u64)),
        ("unmodifiableCollection", h!(vm, a, a[0] as u64)),
        ("unmodifiableSortedSet", h!(vm, a, a[0] as u64)),
        ("synchronizedList", h!(vm, a, a[0] as u64)),
        ("synchronizedMap", h!(vm, a, a[0] as u64)),
        ("synchronizedSet", h!(vm, a, a[0] as u64)),
        ("emptyList", h!(vm, a, new_list(vm, vec![])? as u64)),
        ("emptySet", h!(vm, a, vm.alloc("Ljava/util/HashSet;")? as u64)),
        ("emptyMap", h!(vm, a, vm.alloc("Ljava/util/HashMap;")? as u64)),
        ("emptyIterator", h!(vm, a, iterator(vm, vec![], 0)? as u64)),
        ("singletonList", h!(vm, a, new_list(vm, vec![a[0]])? as u64)),
        ("singleton", h!(vm, a, { let r = vm.alloc("Ljava/util/HashSet;")?; map_put(vm, r, a[0], a[0])?; r as u64 })),
        ("singletonMap", h!(vm, a, { let r = vm.alloc("Ljava/util/HashMap;")?; map_put(vm, r, a[0], a[1])?; r as u64 })),
        ("nCopies", h!(vm, a, new_list(vm, vec![a[1]; (a[0] as usize).min(1 << 20)])? as u64)),
        ("addAll", h!(vm, a, { let v = arr_items(vm, a[1])?; for x in v { vm.vcall(a[0], "add", "(Ljava/lang/Object;)Z", &[x as Ref])?; } 1 })),
        ("reverseOrder", h!(vm, a, if a.is_empty() { vm.alloc("Ljava/util/Collections$ReverseComparator;")? as u64 } else { let r = vm.alloc("Lkite/ReverseCmp;")?; vm.xset(r, "c", a[0] as u64); r as u64 })),
        ("frequency", h!(vm, a, { let v = items(vm, a[0])?; let mut n = 0; for x in v { if equals(vm, a[1], x)? { n += 1 } } n })),
        ("binarySearch", h!(vm, a, { let v = list(vm, a[0])?.clone(); let mut lo = 0i32; let mut hi = v.len() as i32 - 1; let c = if a.len() > 2 { a[2] } else { 0 }; while lo <= hi { let mid = (lo + hi) / 2; let r = compare(vm, v[mid as usize], a[1], c)?; if r < 0 { lo = mid + 1 } else if r > 0 { hi = mid - 1 } else { return Ok(mid as u32 as u64) } } (-(lo + 1)) as u32 as u64 })),
        ("fill", h!(vm, a, { for x in list(vm, a[0])?.iter_mut() { *x = a[1] } 0 })),
        ("rotate", h!(vm, a, { let l = list(vm, a[0])?; let n = l.len(); if n > 0 { let d = (a[1] as i32).rem_euclid(n as i32) as usize; l.rotate_right(d) } 0 })),
    ]);
    vm.reg("Lkite/ReverseCmp;", &[("compare", h!(vm, a, { let c = vm.xget(a[0], "c") as Ref; (-compare(vm, a[1], a[2], c)?) as u32 as u64 }))]);
    vm.reg("Ljava/util/Collections$ReverseComparator;", &[("compare", h!(vm, a, (-compare(vm, a[1], a[2], 0)?) as u32 as u64))]);
    vm.reg("Ljava/util/Comparator;", &[
        ("reversed", h!(vm, a, { let r = vm.alloc("Lkite/ReverseCmp;")?; vm.xset(r, "c", a[0] as u64); r as u64 })),
        ("naturalOrder", h!(vm, a, vm.alloc("Lkite/NaturalCmp;")? as u64)),
        ("reverseOrder", h!(vm, a, vm.alloc("Ljava/util/Collections$ReverseComparator;")? as u64)),
    ]);
    vm.reg("Lkite/NaturalCmp;", &[("compare", h!(vm, a, compare(vm, a[1], a[2], 0)? as u32 as u64))]);
    vm.reg("Ljava/util/Objects;", &[
        ("equals", h!(vm, a, equals(vm, a[0], a[1])? as u64)),
        ("hash", h!(vm, a, { let v = if a[0] == 0 { vec![] } else { arr_items(vm, a[0])? }; let mut h = 1i32; for x in v { h = h.wrapping_mul(31).wrapping_add(hash(vm, x as Ref)?) } h as u32 as u64 })),
        ("hashCode", h!(vm, a, hash(vm, a[0])? as u32 as u64)),
        ("toString", h!(vm, a, { if a[0] == 0 && a.len() > 1 { a[1] as u64 } else { let s = tostring(vm, a[0])?; vm.str(&s)? as u64 } })),
        ("requireNonNull", h!(vm, a, { if a[0] == 0 { let m = if a.len() > 1 && a[1] != 0 { vm.st(a[1]) } else { String::new() }; return Err(vm.npe(&m)) } a[0] as u64 })),
        ("isNull", h!(vm, a, (a[0] == 0) as u64)),
        ("nonNull", h!(vm, a, (a[0] != 0) as u64)),
        ("requireNonNullElse", h!(vm, a, if a[0] != 0 { a[0] } else { a[1] } as u64)),
        ("compare", h!(vm, a, if a[0] == a[1] { 0 } else { compare(vm, a[0], a[1], a[2])? as u32 as u64 })),
    ]);
    // ---- atomics ----
    for cls in ["Ljava/util/concurrent/atomic/AtomicInteger;", "Ljava/util/concurrent/atomic/AtomicLong;", "Ljava/util/concurrent/atomic/AtomicBoolean;"] {
        vm.reg(cls, &[
            ("<init>()", h!(vm, a, { vm.om(a[0])?.n = Native::Prim(0); 0 })),
            ("<init>(I)", h!(vm, a, { vm.om(a[0])?.n = Native::Prim(a[1] as u64); 0 })),
            ("<init>(Z)", h!(vm, a, { vm.om(a[0])?.n = Native::Prim(a[1] as u64); 0 })),
            ("<init>(J)", h!(vm, a, { vm.om(a[0])?.n = Native::Prim(w(a, 1)); 0 })),
            ("get", h!(vm, a, prim(vm, a[0]).unwrap_or(0))),
            ("intValue", h!(vm, a, prim(vm, a[0]).unwrap_or(0) as u32 as u64)),
            ("longValue", h!(vm, a, prim(vm, a[0]).unwrap_or(0))),
            ("set", h!(vm, a, { let v = if vm.class_name_of(a[0]).ends_with("AtomicLong;") { w(a, 1) } else { a[1] as u64 }; vm.om(a[0])?.n = Native::Prim(v); 0 })),
            ("lazySet", h!(vm, a, { let v = if vm.class_name_of(a[0]).ends_with("AtomicLong;") { w(a, 1) } else { a[1] as u64 }; vm.om(a[0])?.n = Native::Prim(v); 0 })),
            ("getAndSet", h!(vm, a, { let v = if vm.class_name_of(a[0]).ends_with("AtomicLong;") { w(a, 1) } else { a[1] as u64 }; let o = prim(vm, a[0]).unwrap_or(0); vm.om(a[0])?.n = Native::Prim(v); o })),
            ("compareAndSet", h!(vm, a, {
                let long = vm.class_name_of(a[0]).ends_with("AtomicLong;");
                let (e, n) = if long { (w(a, 1), w(a, 3)) } else { (a[1] as u64, a[2] as u64) };
                let cur = prim(vm, a[0]).unwrap_or(0);
                let cur = if long { cur } else { cur as u32 as u64 };
                if cur == e { vm.om(a[0])?.n = Native::Prim(n); 1 } else { 0 }
            })),
            ("incrementAndGet", h!(vm, a, atomic_add(vm, a[0], 1, true)?)),
            ("decrementAndGet", h!(vm, a, atomic_add(vm, a[0], -1, true)?)),
            ("getAndIncrement", h!(vm, a, atomic_add(vm, a[0], 1, false)?)),
            ("getAndDecrement", h!(vm, a, atomic_add(vm, a[0], -1, false)?)),
            ("addAndGet", h!(vm, a, { let d = if vm.class_name_of(a[0]).ends_with("AtomicLong;") { w(a, 1) as i64 } else { a[1] as i32 as i64 }; atomic_add(vm, a[0], d, true)? })),
            ("getAndAdd", h!(vm, a, { let d = if vm.class_name_of(a[0]).ends_with("AtomicLong;") { w(a, 1) as i64 } else { a[1] as i32 as i64 }; atomic_add(vm, a[0], d, false)? })),
            ("toString", h!(vm, a, { let s = tostring(vm, a[0])?; vm.str(&s)? as u64 })),
        ]);
    }
    vm.reg("Ljava/util/concurrent/atomic/AtomicReference;", &[
        ("<init>", h!(vm, a, { vm.xset(a[0], "v", *a.get(1).unwrap_or(&0) as u64); 0 })),
        ("get", h!(vm, a, vm.xget(a[0], "v"))),
        ("set", h!(vm, a, { vm.xset(a[0], "v", a[1] as u64); 0 })),
        ("getAndSet", h!(vm, a, { let o = vm.xget(a[0], "v"); vm.xset(a[0], "v", a[1] as u64); o })),
        ("compareAndSet", h!(vm, a, { if vm.xget(a[0], "v") == a[1] as u64 { vm.xset(a[0], "v", a[2] as u64); 1 } else { 0 } })),
    ]);
    // ---- executors: run submitted tasks on green threads ----
    vm.reg("Ljava/util/concurrent/Executors;", &[
        ("newSingleThreadExecutor", h!(vm, a, vm.alloc("Lkite/Executor;")? as u64)),
        ("newFixedThreadPool", h!(vm, a, vm.alloc("Lkite/Executor;")? as u64)),
        ("newCachedThreadPool", h!(vm, a, vm.alloc("Lkite/Executor;")? as u64)),
        ("newSingleThreadScheduledExecutor", h!(vm, a, vm.alloc("Lkite/Executor;")? as u64)),
        ("newScheduledThreadPool", h!(vm, a, vm.alloc("Lkite/Executor;")? as u64)),
        ("newWorkStealingPool", h!(vm, a, vm.alloc("Lkite/Executor;")? as u64)),
    ]);
    let exec_iface = ["Lkite/Executor;", "Ljava/util/concurrent/Executor;", "Ljava/util/concurrent/ExecutorService;", "Ljava/util/concurrent/ThreadPoolExecutor;", "Ljava/util/concurrent/ScheduledExecutorService;", "Ljava/util/concurrent/ScheduledThreadPoolExecutor;"];
    for cls in exec_iface {
        vm.reg(cls, &[
            ("execute", h!(vm, a, { exec_task(vm, a[1], 0)?; 0 })),
            ("submit", h!(vm, a, exec_task(vm, a[1], 0)? as u64)),
            ("schedule", h!(vm, a, { let ms = unit_ms(vm, a[4], w(a, 2)); exec_task(vm, a[1], ms)? as u64 })),
            ("scheduleAtFixedRate", h!(vm, a, { let (d, p) = (unit_ms(vm, a[6], w(a, 2)), unit_ms(vm, a[6], w(a, 4))); super::droid::repeat_task(vm, a[1], d, p)? as u64 })),
            ("scheduleWithFixedDelay", h!(vm, a, { let (d, p) = (unit_ms(vm, a[6], w(a, 2)), unit_ms(vm, a[6], w(a, 4))); super::droid::repeat_task(vm, a[1], d, p)? as u64 })),
            ("shutdown", h!(vm, a, 0)),
            ("shutdownNow", h!(vm, a, new_list(vm, vec![])? as u64)),
            ("isShutdown", h!(vm, a, 0)),
            ("isTerminated", h!(vm, a, 0)),
            ("awaitTermination", h!(vm, a, 1)),
        ]);
    }
    vm.reg("Ljava/util/concurrent/Future;", &[
        ("get", h!(vm, a, vm.xget(a[0], "result"))),
        ("isDone", h!(vm, a, vm.xget(a[0], "done"))),
        ("cancel", h!(vm, a, { vm.xset(a[0], "cancelled", 1); let t = vm.xget(a[0], "task") as Ref; super::droid::cancel_task(vm, t); 1 })),
        ("isCancelled", h!(vm, a, vm.xget(a[0], "cancelled"))),
    ]);
    vm.reg("Ljava/util/concurrent/CountDownLatch;", &[
        ("<init>", h!(vm, a, { vm.xset(a[0], "n", a[1] as u64); 0 })),
        ("countDown", h!(vm, a, { let n = vm.xget(a[0], "n"); vm.xset(a[0], "n", n.saturating_sub(1)); 0 })),
        ("getCount", h!(vm, a, vm.xget(a[0], "n"))),
        ("await", h!(vm, a, 1)),
    ]);
    for cls in ["Ljava/util/concurrent/locks/ReentrantLock;", "Ljava/util/concurrent/Semaphore;", "Ljava/util/concurrent/locks/ReentrantReadWriteLock;", "Ljava/util/concurrent/locks/Lock;"] {
        vm.reg(cls, &[("lock", h!(vm, a, 0)), ("unlock", h!(vm, a, 0)), ("tryLock", h!(vm, a, 1)), ("acquire", h!(vm, a, 0)), ("release", h!(vm, a, 0)), ("tryAcquire", h!(vm, a, 1)), ("readLock", h!(vm, a, a[0] as u64)), ("writeLock", h!(vm, a, a[0] as u64)), ("newCondition", h!(vm, a, vm.alloc("Ljava/util/concurrent/locks/Condition;")? as u64)), ("isLocked", h!(vm, a, 0))]);
    }
    vm.reg("Ljava/util/concurrent/TimeUnit;", &[
        ("toMillis", h!(vm, a, unit_ms(vm, a[0], w(a, 1)))),
        ("toSeconds", h!(vm, a, unit_ms(vm, a[0], w(a, 1)) / 1000)),
        ("toMinutes", h!(vm, a, unit_ms(vm, a[0], w(a, 1)) / 60000)),
        ("toHours", h!(vm, a, unit_ms(vm, a[0], w(a, 1)) / 3600000)),
        ("toNanos", h!(vm, a, unit_conv(vm, a[0], w(a, 1), 0))),
        ("toMicros", h!(vm, a, unit_conv(vm, a[0], w(a, 1), 1))),
        ("toDays", h!(vm, a, unit_conv(vm, a[0], w(a, 1), 6))),
        ("convert(JLjava/util/concurrent/TimeUnit;)", h!(vm, a, { let src = vm.xget(a[3], "unit"); let ns = unit_ns(src) * (w(a, 1) as i64 as i128); let t = unit_ns(vm.xget(a[0], "unit")); (ns / t).clamp(i64::MIN as i128, i64::MAX as i128) as i64 as u64 })),
        ("ordinal", h!(vm, a, vm.xget(a[0], "unit"))),
        ("sleep", h!(vm, a, { let ms = unit_ms(vm, a[0], w(a, 1)); vm.sleep(ms); 0 })),
    ]);
    // ---- java.util.Timer ----
    vm.reg("Ljava/util/Timer;", &[
        ("<init>", h!(vm, a, 0)),
        ("schedule", h!(vm, a, {
            let ms = w(a, 2);
            if a.len() >= 6 { super::droid::repeat_task(vm, a[1], ms, w(a, 4))?; } else { super::droid::delay_task(vm, a[1], ms)?; }
            vm.xset(a[1], "timer", a[0] as u64); 0
        })),
        ("scheduleAtFixedRate", h!(vm, a, { super::droid::repeat_task(vm, a[1], w(a, 2), w(a, 4))?; vm.xset(a[1], "timer", a[0] as u64); 0 })),
        ("cancel", h!(vm, a, { super::droid::cancel_timer(vm, a[0]); 0 })),
        ("purge", h!(vm, a, 0)),
    ]);
    vm.reg("Ljava/util/TimerTask;", &[("<init>", h!(vm, a, 0)), ("cancel", h!(vm, a, { super::droid::cancel_task(vm, a[0]); 1 }))]);
    // ---- dates ----
    vm.reg("Ljava/util/Date;", &[
        ("<init>()", h!(vm, a, { vm.xset(a[0], "ms", now() as u64); 0 })),
        ("<init>(J)", h!(vm, a, { vm.xset(a[0], "ms", w(a, 1)); 0 })),
        ("getTime", h!(vm, a, vm.xget(a[0], "ms"))),
        ("setTime", h!(vm, a, { vm.xset(a[0], "ms", w(a, 1)); 0 })),
        ("before", h!(vm, a, ((vm.xget(a[0], "ms") as i64) < vm.xget(a[1], "ms") as i64) as u64)),
        ("after", h!(vm, a, ((vm.xget(a[0], "ms") as i64) > vm.xget(a[1], "ms") as i64) as u64)),
        ("compareTo", h!(vm, a, (vm.xget(a[0], "ms") as i64).cmp(&(vm.xget(a[1], "ms") as i64)) as i32 as u32 as u64)),
        ("equals", h!(vm, a, (vm.xget(a[0], "ms") == vm.xget(a[1], "ms")) as u64)),
        ("hashCode", h!(vm, a, vm.xget(a[0], "ms") as u32 as u64)),
        ("toString", h!(vm, a, { let s = date_fmt("EEE MMM dd HH:mm:ss 'UTC' yyyy", vm.xget(a[0], "ms") as i64); vm.str(&s)? as u64 })),
        ("getHours", h!(vm, a, cal_field(vm.xget(a[0], "ms") as i64, 11) as u64)),
        ("getMinutes", h!(vm, a, cal_field(vm.xget(a[0], "ms") as i64, 12) as u64)),
        ("getSeconds", h!(vm, a, cal_field(vm.xget(a[0], "ms") as i64, 13) as u64)),
        ("getYear", h!(vm, a, (cal_field(vm.xget(a[0], "ms") as i64, 1) - 1900) as u64)),
        ("getMonth", h!(vm, a, cal_field(vm.xget(a[0], "ms") as i64, 2) as u64)),
        ("getDate", h!(vm, a, cal_field(vm.xget(a[0], "ms") as i64, 5) as u64)),
        ("getDay", h!(vm, a, (cal_field(vm.xget(a[0], "ms") as i64, 7) - 1) as u64)),
    ]);
    vm.reg("Ljava/util/Calendar;", &[
        ("getInstance", h!(vm, a, { let r = vm.alloc("Ljava/util/GregorianCalendar;")?; vm.xset(r, "ms", now() as u64); r as u64 })),
        ("<init>", h!(vm, a, { vm.xset(a[0], "ms", now() as u64); if a.len() >= 4 { let ms = days_from_civil(a[1] as i32 as i64, a[2] as i64 + 1, a[3] as i64) * 86400000 - local_offset_ms(); vm.xset(a[0], "ms", ms as u64); } 0 })),
        ("get", h!(vm, a, cal_field(cal_get(vm, a[0]), a[1]) as u32 as u64)),
        ("set(II)", h!(vm, a, { let ms = cal_set(cal_get(vm, a[0]), a[1], a[2] as i32 as i64); vm.xset(a[0], "ms", ms as u64); 0 })),
        ("set(III)", h!(vm, a, { let mut ms = cal_get(vm, a[0]); ms = cal_set(ms, 1, a[1] as i32 as i64); ms = cal_set(ms, 2, a[2] as i32 as i64); ms = cal_set(ms, 5, a[3] as i32 as i64); vm.xset(a[0], "ms", ms as u64); 0 })),
        ("set(IIIII)", h!(vm, a, { let mut ms = cal_get(vm, a[0]); for (f, v) in [(1, a[1]), (2, a[2]), (5, a[3]), (11, a[4]), (12, a[5])] { ms = cal_set(ms, f, v as i32 as i64) } vm.xset(a[0], "ms", ms as u64); 0 })),
        ("set(IIIIII)", h!(vm, a, { let mut ms = cal_get(vm, a[0]); for (f, v) in [(1, a[1]), (2, a[2]), (5, a[3]), (11, a[4]), (12, a[5]), (13, a[6])] { ms = cal_set(ms, f, v as i32 as i64) } vm.xset(a[0], "ms", ms as u64); 0 })),
        ("add", h!(vm, a, {
            let ms = cal_get(vm, a[0]); let d = a[2] as i32 as i64;
            let n = match a[1] { 13 => ms + d * 1000, 12 => ms + d * 60000, 10 | 11 => ms + d * 3600000, 5 | 6 | 7 => ms + d * 86400000, 3 | 4 | 8 => ms + d * 7 * 86400000, 14 => ms + d, 2 => cal_set(ms, 2, cal_field(ms, 2) + d), 1 => cal_set(ms, 1, cal_field(ms, 1) + d), _ => ms };
            vm.xset(a[0], "ms", n as u64); 0
        })),
        ("getTimeInMillis", h!(vm, a, cal_get(vm, a[0]) as u64)),
        ("setTimeInMillis", h!(vm, a, { vm.xset(a[0], "ms", w(a, 1)); 0 })),
        ("getTime", h!(vm, a, { let r = vm.alloc("Ljava/util/Date;")?; let ms = cal_get(vm, a[0]); vm.xset(r, "ms", ms as u64); r as u64 })),
        ("setTime", h!(vm, a, { let ms = vm.xget(a[1], "ms"); vm.xset(a[0], "ms", ms); 0 })),
        ("getActualMaximum", h!(vm, a, { let ms = cal_get(vm, a[0]); match a[1] { 5 => { let (y, m) = (cal_field(ms, 1), cal_field(ms, 2) + 1); let (ny, nm) = if m == 12 { (y + 1, 1) } else { (y, m + 1) }; (days_from_civil(ny, nm, 1) - days_from_civil(y, m, 1)) as u64 } 6 => 365, 2 => 11, 11 => 23, _ => 59 } })),
        ("getFirstDayOfWeek", h!(vm, a, 1)),
        ("setFirstDayOfWeek", h!(vm, a, 0)),
        ("setTimeZone", h!(vm, a, 0)),
        ("getTimeZone", h!(vm, a, vm.alloc("Ljava/util/TimeZone;")? as u64)),
        ("clear", h!(vm, a, { vm.xset(a[0], "ms", 0); 0 })),
        ("clone", h!(vm, a, { let r = vm.alloc("Ljava/util/GregorianCalendar;")?; let ms = vm.xget(a[0], "ms"); vm.xset(r, "ms", ms); r as u64 })),
        ("before", h!(vm, a, ((vm.xget(a[0], "ms") as i64) < vm.xget(a[1], "ms") as i64) as u64)),
        ("after", h!(vm, a, ((vm.xget(a[0], "ms") as i64) > vm.xget(a[1], "ms") as i64) as u64)),
        ("compareTo", h!(vm, a, (vm.xget(a[0], "ms") as i64).cmp(&(vm.xget(a[1], "ms") as i64)) as i32 as u32 as u64)),
        ("getDisplayName", h!(vm, a, { let ms = cal_get(vm, a[0]); let s = match a[1] { 2 => MONTHS[cal_field(ms, 2) as usize].to_string(), 7 => DAYS[(cal_field(ms, 7) - 1) as usize].to_string(), _ => String::new() }; let s = if a[2] == 1 { s.chars().take(3).collect() } else { s }; vm.str(&s)? as u64 })),
    ]);
    vm.reg("Ljava/util/TimeZone;", &[
        ("getDefault", h!(vm, a, vm.alloc("Ljava/util/TimeZone;")? as u64)),
        ("getTimeZone", h!(vm, a, vm.alloc("Ljava/util/TimeZone;")? as u64)),
        ("getOffset", h!(vm, a, local_offset_ms() as u32 as u64)),
        ("getRawOffset", h!(vm, a, local_offset_ms() as u32 as u64)),
        ("getID", h!(vm, a, vm.intern("UTC")? as u64)),
        ("inDaylightTime", h!(vm, a, 0)),
    ]);
    for cls in ["Ljava/text/SimpleDateFormat;", "Ljava/text/DateFormat;"] {
        vm.reg(cls, &[
            ("<init>", h!(vm, a, { let p = if a.len() > 1 { a[1] } else { vm.intern("yyyy-MM-dd HH:mm:ss")? }; vm.xset(a[0], "p", p as u64); 0 })),
            ("format", h!(vm, a, {
                let p = vm.st(vm.xget(a[0], "p") as Ref);
                let ms = if vm.class_name_of(a[1]).contains("Date") || vm.xget(a[1], "ms") != 0 { vm.xget(a[1], "ms") as i64 } else { prim(vm, a[1]).unwrap_or(0) as i64 };
                vm.str(&date_fmt(&p, ms))? as u64
            })),
            ("setTimeZone", h!(vm, a, 0)),
            ("applyPattern", h!(vm, a, { vm.xset(a[0], "p", a[1] as u64); 0 })),
            ("toPattern", h!(vm, a, vm.xget(a[0], "p"))),
            ("setLenient", h!(vm, a, 0)),
            ("parse", h!(vm, a, {
                let s = sarg(vm, a[1])?;
                let nums: Vec<i64> = s.split(|c: char| !c.is_ascii_digit()).filter(|x| !x.is_empty()).filter_map(|x| x.parse().ok()).collect();
                if nums.len() < 3 { return Err(vm.throw("Ljava/text/ParseException;", &format!("Unparseable date: \"{s}\""))) }
                let ms = days_from_civil(nums[0], nums[1], nums[2]) * 86400000 + nums.get(3).unwrap_or(&0) * 3600000 + nums.get(4).unwrap_or(&0) * 60000 + nums.get(5).unwrap_or(&0) * 1000 - local_offset_ms();
                let r = vm.alloc("Ljava/util/Date;")?; vm.xset(r, "ms", ms as u64); r as u64
            })),
            ("getDateInstance", h!(vm, a, { let r = vm.alloc("Ljava/text/SimpleDateFormat;")?; let p = vm.intern("MMM d, yyyy")?; vm.xset(r, "p", p as u64); r as u64 })),
            ("getTimeInstance", h!(vm, a, { let r = vm.alloc("Ljava/text/SimpleDateFormat;")?; let p = vm.intern("h:mm:ss a")?; vm.xset(r, "p", p as u64); r as u64 })),
            ("getDateTimeInstance", h!(vm, a, { let r = vm.alloc("Ljava/text/SimpleDateFormat;")?; let p = vm.intern("MMM d, yyyy h:mm:ss a")?; vm.xset(r, "p", p as u64); r as u64 })),
        ]);
    }
    for cls in ["Ljava/text/DecimalFormat;", "Ljava/text/NumberFormat;"] {
        vm.reg(cls, &[
            ("<init>", h!(vm, a, { let p = if a.len() > 1 { a[1] } else { vm.intern("#,##0.###")? }; vm.xset(a[0], "p", p as u64); 0 })),
            ("getInstance", h!(vm, a, { let r = vm.alloc("Ljava/text/DecimalFormat;")?; let p = vm.intern("#,##0.###")?; vm.xset(r, "p", p as u64); r as u64 })),
            ("getNumberInstance", h!(vm, a, { let r = vm.alloc("Ljava/text/DecimalFormat;")?; let p = vm.intern("#,##0.###")?; vm.xset(r, "p", p as u64); r as u64 })),
            ("getIntegerInstance", h!(vm, a, { let r = vm.alloc("Ljava/text/DecimalFormat;")?; let p = vm.intern("#,##0")?; vm.xset(r, "p", p as u64); r as u64 })),
            ("getPercentInstance", h!(vm, a, { let r = vm.alloc("Ljava/text/DecimalFormat;")?; let p = vm.intern("#,##0%")?; vm.xset(r, "p", p as u64); r as u64 })),
            ("getCurrencyInstance", h!(vm, a, { let r = vm.alloc("Ljava/text/DecimalFormat;")?; let p = vm.intern("$#,##0.00")?; vm.xset(r, "p", p as u64); r as u64 })),
            ("setMaximumFractionDigits", h!(vm, a, { vm.xset(a[0], "maxf", a[1] as u64 + 1); 0 })),
            ("setMinimumFractionDigits", h!(vm, a, { vm.xset(a[0], "minf", a[1] as u64 + 1); 0 })),
            ("setGroupingUsed", h!(vm, a, { vm.xset(a[0], "nogroup", (a[1] == 0) as u64); 0 })),
            ("setMinimumIntegerDigits", h!(vm, a, 0)),
            ("setMaximumIntegerDigits", h!(vm, a, 0)),
            ("setRoundingMode", h!(vm, a, 0)),
            ("setDecimalFormatSymbols", h!(vm, a, 0)),
            ("format(D)", h!(vm, a, { let s = dec_fmt(vm, a[0], f64::from_bits(w(a, 1))); vm.str(&s)? as u64 })),
            ("format(J)", h!(vm, a, { let s = dec_fmt(vm, a[0], w(a, 1) as i64 as f64); vm.str(&s)? as u64 })),
            ("format(Ljava/lang/Object;)", h!(vm, a, { let p = prim(vm, a[1]).unwrap_or(0); let v = match vm.class_name_of(a[1]).as_str() { "Ljava/lang/Double;" => f64::from_bits(p), "Ljava/lang/Float;" => f32::from_bits(p as u32) as f64, "Ljava/lang/Long;" => p as i64 as f64, _ => p as u32 as i32 as f64 }; let s = dec_fmt(vm, a[0], v); vm.str(&s)? as u64 })),
            ("parse", h!(vm, a, { let s = sarg(vm, a[1])?.replace(',', ""); let v: f64 = s.trim().parse().map_err(|_| vm.throw("Ljava/text/ParseException;", &s))?; boxed(vm, "Ljava/lang/Double;", v.to_bits())? as u64 })),
        ]);
    }
    vm.reg("Ljava/util/Locale;", &[
        ("getDefault", h!(vm, a, { let c = vm.sym("Ljava/util/Locale;"); let n = vm.sym("US"); vm.fw_static_get(c, n)? })),
        ("<init>", h!(vm, a, { vm.xset(a[0], "tag", a[1] as u64); 0 })),
        ("getLanguage", h!(vm, a, { let t = vm.st(vm.xget(a[0], "tag") as Ref); let l = t.split(['-', '_']).next().unwrap_or("en").to_string(); vm.str(&l)? as u64 })),
        ("getCountry", h!(vm, a, { let t = vm.st(vm.xget(a[0], "tag") as Ref); let l = t.split(['-', '_']).nth(1).unwrap_or("").to_string(); vm.str(&l)? as u64 })),
        ("toString", h!(vm, a, { let t = vm.st(vm.xget(a[0], "tag") as Ref).replace('-', "_"); vm.str(&t)? as u64 })),
        ("toLanguageTag", h!(vm, a, vm.xget(a[0], "tag"))),
        ("getScript", h!(vm, a, { let t = vm.st(vm.xget(a[0], "tag") as Ref); let s = t.split(['-', '_']).skip(1).find(|p| p.len() == 4).unwrap_or("").to_string(); vm.str(&s)? as u64 })),
        ("getVariant", h!(vm, a, vm.intern("")? as u64)),
        ("getISO3Language", h!(vm, a, vm.intern("eng")? as u64)),
        ("getISO3Country", h!(vm, a, vm.intern("USA")? as u64)),
        ("getDisplayCountry", h!(vm, a, vm.intern("United States")? as u64)),
        ("getDisplayLanguage", h!(vm, a, vm.intern("English")? as u64)),
        ("getDisplayName", h!(vm, a, vm.intern("English (United States)")? as u64)),
        ("setDefault", h!(vm, a, 0)),
        ("getAvailableLocales", h!(vm, a, { let c = vm.sym("Ljava/util/Locale;"); let n = vm.sym("US"); let l = vm.fw_static_get(c, n)? as Ref; vm.ref_array("[Ljava/util/Locale;", vec![l])? as u64 })),
        ("forLanguageTag", h!(vm, a, { let r = vm.alloc("Ljava/util/Locale;")?; vm.xset(r, "tag", a[0] as u64); r as u64 })),
    ]);
    // ---- java.time (small subset used by timers and clocks) ----
    vm.reg("Ljava/time/Clock;", &[
        ("systemDefaultZone", h!(vm, a, vm.alloc("Ljava/time/Clock;")? as u64)),
        ("systemUTC", h!(vm, a, vm.alloc("Ljava/time/Clock;")? as u64)),
        ("millis", h!(vm, a, now() as u64)),
        ("instant", h!(vm, a, { let r = vm.alloc("Ljava/time/Instant;")?; vm.xset(r, "ms", now() as u64); r as u64 })),
        ("getZone", h!(vm, a, vm.alloc("Ljava/time/ZoneId;")? as u64)),
    ]);
    vm.reg("Ljava/time/Instant;", &[
        ("now", h!(vm, a, { let r = vm.alloc("Ljava/time/Instant;")?; vm.xset(r, "ms", now() as u64); r as u64 })),
        ("ofEpochMilli", h!(vm, a, { let r = vm.alloc("Ljava/time/Instant;")?; vm.xset(r, "ms", w(a, 0)); r as u64 })),
        ("ofEpochSecond", h!(vm, a, { let r = vm.alloc("Ljava/time/Instant;")?; vm.xset(r, "ms", (w(a, 0) as i64 * 1000) as u64); r as u64 })),
        ("toEpochMilli", h!(vm, a, vm.xget(a[0], "ms"))),
        ("getEpochSecond", h!(vm, a, (vm.xget(a[0], "ms") as i64 / 1000) as u64)),
        ("plusMillis", h!(vm, a, { let r = vm.alloc("Ljava/time/Instant;")?; let ms = vm.xget(a[0], "ms") as i64 + w(a, 1) as i64; vm.xset(r, "ms", ms as u64); r as u64 })),
        ("plusSeconds", h!(vm, a, { let r = vm.alloc("Ljava/time/Instant;")?; let ms = vm.xget(a[0], "ms") as i64 + w(a, 1) as i64 * 1000; vm.xset(r, "ms", ms as u64); r as u64 })),
        ("isBefore", h!(vm, a, ((vm.xget(a[0], "ms") as i64) < vm.xget(a[1], "ms") as i64) as u64)),
        ("isAfter", h!(vm, a, ((vm.xget(a[0], "ms") as i64) > vm.xget(a[1], "ms") as i64) as u64)),
        ("compareTo", h!(vm, a, (vm.xget(a[0], "ms") as i64).cmp(&(vm.xget(a[1], "ms") as i64)) as i32 as u32 as u64)),
        ("equals", h!(vm, a, (vm.xget(a[0], "ms") == vm.xget(a[1], "ms")) as u64)),
        ("toString", h!(vm, a, { let s = date_fmt("yyyy-MM-dd'T'HH:mm:ss.SSS'Z'", vm.xget(a[0], "ms") as i64); vm.str(&s)? as u64 })),
    ]);
    vm.reg("Ljava/time/Duration;", &[
        ("between", h!(vm, a, { let r = vm.alloc("Ljava/time/Duration;")?; let d = vm.xget(a[1], "ms") as i64 - vm.xget(a[0], "ms") as i64; vm.xset(r, "ms", d as u64); r as u64 })),
        ("ofMillis", h!(vm, a, { let r = vm.alloc("Ljava/time/Duration;")?; vm.xset(r, "ms", w(a, 0)); r as u64 })),
        ("ofSeconds", h!(vm, a, { let r = vm.alloc("Ljava/time/Duration;")?; vm.xset(r, "ms", (w(a, 0) as i64 * 1000) as u64); r as u64 })),
        ("ofMinutes", h!(vm, a, { let r = vm.alloc("Ljava/time/Duration;")?; vm.xset(r, "ms", (w(a, 0) as i64 * 60000) as u64); r as u64 })),
        ("toMillis", h!(vm, a, vm.xget(a[0], "ms"))),
        ("getSeconds", h!(vm, a, (vm.xget(a[0], "ms") as i64 / 1000) as u64)),
        ("toMinutes", h!(vm, a, (vm.xget(a[0], "ms") as i64 / 60000) as u64)),
        ("toHours", h!(vm, a, (vm.xget(a[0], "ms") as i64 / 3600000) as u64)),
        ("isNegative", h!(vm, a, ((vm.xget(a[0], "ms") as i64) < 0) as u64)),
        ("isZero", h!(vm, a, (vm.xget(a[0], "ms") == 0) as u64)),
        ("plus", h!(vm, a, { let r = vm.alloc("Ljava/time/Duration;")?; let d = vm.xget(a[0], "ms") as i64 + vm.xget(a[1], "ms") as i64; vm.xset(r, "ms", d as u64); r as u64 })),
        ("minus", h!(vm, a, { let r = vm.alloc("Ljava/time/Duration;")?; let d = vm.xget(a[0], "ms") as i64 - vm.xget(a[1], "ms") as i64; vm.xset(r, "ms", d as u64); r as u64 })),
    ]);
    vm.reg("Ljava/time/ZoneId;", &[("systemDefault", h!(vm, a, vm.alloc("Ljava/time/ZoneId;")? as u64)), ("of", h!(vm, a, vm.alloc("Ljava/time/ZoneId;")? as u64))]);
    // ---- java.io.File and streams over the private VFS ----
    vm.reg("Ljava/io/File;", &[
        ("<init>(Ljava/lang/String;)", h!(vm, a, { let s = sarg(vm, a[1])?; let n = vm.str(&norm(&s))?; vm.xset(a[0], "path", n as u64); 0 })),
        ("<init>(Ljava/io/File;Ljava/lang/String;)", h!(vm, a, { let p = path_of(vm, a[1])?; let s = sarg(vm, a[2])?; let n = vm.str(&norm(&format!("{p}/{s}")))?; vm.xset(a[0], "path", n as u64); 0 })),
        ("<init>(Ljava/lang/String;Ljava/lang/String;)", h!(vm, a, { let p = sarg(vm, a[1])?; let s = sarg(vm, a[2])?; let n = vm.str(&norm(&format!("{p}/{s}")))?; vm.xset(a[0], "path", n as u64); 0 })),
        ("getPath", h!(vm, a, vm.xget(a[0], "path"))),
        ("getAbsolutePath", h!(vm, a, vm.xget(a[0], "path"))),
        ("getCanonicalPath", h!(vm, a, vm.xget(a[0], "path"))),
        ("getAbsoluteFile", h!(vm, a, a[0] as u64)),
        ("toString", h!(vm, a, vm.xget(a[0], "path"))),
        ("getName", h!(vm, a, { let p = path_of(vm, a[0])?; let n = p.rsplit('/').next().unwrap_or("").to_string(); vm.str(&n)? as u64 })),
        ("getParent", h!(vm, a, { let p = path_of(vm, a[0])?; let n = p.rsplit_once('/').map(|x| x.0).unwrap_or("/").to_string(); vm.str(&n)? as u64 })),
        ("getParentFile", h!(vm, a, { let p = path_of(vm, a[0])?; let n = p.rsplit_once('/').map(|x| x.0).unwrap_or("/").to_string(); file_new(vm, &n)? as u64 })),
        ("exists", h!(vm, a, { let p = path_of(vm, a[0])?; (files(vm).map.contains_key(&p) || is_dir(vm, &p) || files(vm).map.contains_key(&format!("{p}/.dir"))) as u64 })),
        ("isFile", h!(vm, a, { let p = path_of(vm, a[0])?; files(vm).map.contains_key(&p) as u64 })),
        ("isDirectory", h!(vm, a, { let p = path_of(vm, a[0])?; is_dir(vm, &p) as u64 })),
        ("canRead", h!(vm, a, 1)),
        ("canWrite", h!(vm, a, 1)),
        ("length", h!(vm, a, { let p = path_of(vm, a[0])?; files(vm).map.get(&p).map_or(0, |v| v.len() as u64) })),
        ("lastModified", h!(vm, a, now() as u64)),
        ("mkdir", h!(vm, a, { let p = path_of(vm, a[0])?; write_file(vm, &format!("{p}/.dir"), vec![], false)?; 1 })),
        ("mkdirs", h!(vm, a, { let p = path_of(vm, a[0])?; write_file(vm, &format!("{p}/.dir"), vec![], false)?; 1 })),
        ("createNewFile", h!(vm, a, { let p = path_of(vm, a[0])?; if files(vm).map.contains_key(&p) { 0 } else { write_file(vm, &p, vec![], false)?; 1 } })),
        ("delete", h!(vm, a, { let p = path_of(vm, a[0])?; let fs = files(vm); fs.dirty = true; fs.map.remove(&p).is_some() as u64 })),
        ("renameTo", h!(vm, a, { let (p, q) = (path_of(vm, a[0])?, path_of(vm, a[1])?); let fs = files(vm); match fs.map.remove(&p) { Some(d) => { fs.map.insert(q, d); fs.dirty = true; 1 } None => 0 } })),
        ("list", h!(vm, a, { let p = path_of(vm, a[0])?; let names = list_dir(vm, &p); let mut v = vec![]; for n in names { v.push(vm.str(&n)?) } vm.ref_array("[Ljava/lang/String;", v)? as u64 })),
        ("listFiles", h!(vm, a, { let p = path_of(vm, a[0])?; let names = list_dir(vm, &p); let mut v = vec![]; for n in names { v.push(file_new(vm, &format!("{p}/{n}"))?) } vm.ref_array("[Ljava/io/File;", v)? as u64 })),
        ("toURI", h!(vm, a, a[0] as u64)),
        ("equals", h!(vm, a, (path_of(vm, a[0])? == path_of(vm, a[1]).unwrap_or_default()) as u64)),
        ("hashCode", h!(vm, a, jhash(&path_of(vm, a[0])?) as u32 as u64)),
        ("getFreeSpace", h!(vm, a, 1u64 << 30)),
        ("getUsableSpace", h!(vm, a, 1u64 << 30)),
        ("setReadable", h!(vm, a, 1)),
        ("setWritable", h!(vm, a, 1)),
        ("deleteOnExit", h!(vm, a, 0)),
        ("createTempFile", h!(vm, a, { let p = format!("/data/data/app/cache/{}{}", vm.st(a[0]), now()); file_new(vm, &p)? as u64 })),
    ]);
    vm.reg("Ljava/io/InputStream;", &[
        ("<init>", h!(vm, a, 0)),
        ("read()", h!(vm, a, { let s = ins(vm, a[0])?; if s.pos < s.data.len() { s.pos += 1; s.data[s.pos - 1] as u64 } else { u32::MAX as u64 } })),
        ("read([B)", h!(vm, a, { let n = vm.arr(a[1])?.len(); read_into(vm, a[0], a[1], 0, n)? })),
        ("read([BII)", h!(vm, a, read_into(vm, a[0], a[1], a[2] as usize, a[3] as usize)?)),
        ("available", h!(vm, a, { let s = ins(vm, a[0])?; (s.data.len() - s.pos) as u64 })),
        ("skip", h!(vm, a, { let s = ins(vm, a[0])?; let n = (w(a, 1) as usize).min(s.data.len() - s.pos); s.pos += n; n as u64 })),
        ("close", h!(vm, a, 0)),
        ("mark", h!(vm, a, { if let Ok(s) = ins(vm, a[0]) { s.mark = s.pos } 0 })),
        ("reset", h!(vm, a, { let s = ins(vm, a[0])?; s.pos = s.mark; 0 })),
        ("markSupported", h!(vm, a, 1)),
        ("readAllBytes", h!(vm, a, { let d = read_all(vm, a[0])?; vm.byte_array(&d)? as u64 })),
        ("transferTo", h!(vm, a, { let d = read_all(vm, a[0])?; out_write(vm, a[1], &d)?; d.len() as u64 })),
    ]);
    vm.reg("Ljava/io/FileInputStream;", &[
        ("<init>", h!(vm, a, {
            let p = path_of(vm, a[1])?;
            match read_file(vm, &p) { Some(d) => { vm.om(a[0])?.n = Native::Host(Box::new(InStream { data: d, pos: 0, mark: 0 })); 0 } None => return Err(vm.throw("Ljava/io/FileNotFoundException;", &format!("{p}: open failed: ENOENT (No such file or directory)"))) }
        })),
        ("getChannel", h!(vm, a, a[0] as u64)),
    ]);
    vm.reg("Ljava/io/ByteArrayInputStream;", &[("<init>", h!(vm, a, { let mut d = bytes_of(vm, a[1])?; if a.len() >= 4 { let (o, n) = (a[2] as usize, a[3] as usize); d = d.get(o..(o + n).min(d.len())).unwrap_or(&[]).to_vec(); } vm.om(a[0])?.n = Native::Host(Box::new(InStream { data: d, pos: 0, mark: 0 })); 0 }))]);
    for cls in ["Ljava/io/BufferedInputStream;", "Ljava/io/DataInputStream;", "Ljava/io/FilterInputStream;", "Ljava/io/ObjectInputStream;", "Ljava/util/zip/GZIPInputStream;"] {
        vm.reg(cls, &[("<init>", h!(vm, a, { vm.xset(a[0], "in", a[1] as u64); 0 }))]);
    }
    vm.reg("Ljava/io/DataInputStream;", &[
        ("readInt", h!(vm, a, { let b = read_n(vm, a[0], 4)?; u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as u64 })),
        ("readLong", h!(vm, a, { let b = read_n(vm, a[0], 8)?; u64::from_be_bytes(b.try_into().unwrap()) })),
        ("readShort", h!(vm, a, { let b = read_n(vm, a[0], 2)?; i16::from_be_bytes([b[0], b[1]]) as i32 as u32 as u64 })),
        ("readByte", h!(vm, a, { let b = read_n(vm, a[0], 1)?; b[0] as i8 as i32 as u32 as u64 })),
        ("readUnsignedByte", h!(vm, a, { let b = read_n(vm, a[0], 1)?; b[0] as u64 })),
        ("readBoolean", h!(vm, a, { let b = read_n(vm, a[0], 1)?; (b[0] != 0) as u64 })),
        ("readFloat", h!(vm, a, { let b = read_n(vm, a[0], 4)?; u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as u64 })),
        ("readDouble", h!(vm, a, { let b = read_n(vm, a[0], 8)?; u64::from_be_bytes(b.try_into().unwrap()) })),
        ("readUTF", h!(vm, a, { let b = read_n(vm, a[0], 2)?; let n = u16::from_be_bytes([b[0], b[1]]) as usize; let s = read_n(vm, a[0], n)?; vm.str(&String::from_utf8_lossy(&s))? as u64 })),
        ("readFully", h!(vm, a, { let n = vm.arr(a[1])?.len(); let b = read_n(vm, a[0], n)?; let arr = vm.arr_mut(a[1])?; for (i, x) in b.into_iter().enumerate() { arr.set(i, x as i8 as u64); } 0 })),
    ]);
    vm.reg("Ljava/io/OutputStream;", &[
        ("<init>", h!(vm, a, 0)),
        ("write(I)", h!(vm, a, { out_write(vm, a[0], &[a[1] as u8])?; 0 })),
        ("write([B)", h!(vm, a, { let b = bytes_of(vm, a[1])?; out_write(vm, a[0], &b)?; 0 })),
        ("write([BII)", h!(vm, a, { let b = bytes_of(vm, a[1])?; let (o, n) = (a[2] as usize, a[3] as usize); out_write(vm, a[0], b.get(o..o + n).unwrap_or(&[]))?; 0 })),
        ("flush", h!(vm, a, { out_flush(vm, a[0])?; 0 })),
        ("close", h!(vm, a, { out_flush(vm, a[0])?; 0 })),
    ]);
    vm.reg("Ljava/io/FileOutputStream;", &[
        ("<init>", h!(vm, a, {
            let p = path_of(vm, a[1])?;
            let append = a.len() > 2 && a[2] != 0;
            vm.om(a[0])?.n = Native::Host(Box::new(OutStream { data: vec![], path: Some(p.clone()), append, target: 0 }));
            if !append { write_file(vm, &p, vec![], false)?; outs(vm, a[0])?.append = true; }
            0
        })),
        ("getFD", h!(vm, a, vm.alloc("Ljava/io/FileDescriptor;")? as u64)),
        ("getChannel", h!(vm, a, a[0] as u64)),
    ]);
    vm.reg("Ljava/io/ByteArrayOutputStream;", &[
        ("<init>", h!(vm, a, { vm.om(a[0])?.n = Native::Host(Box::new(OutStream { data: vec![], path: None, append: false, target: 0 })); 0 })),
        ("toByteArray", h!(vm, a, { let d = outs(vm, a[0])?.data.clone(); vm.byte_array(&d)? as u64 })),
        ("toString", h!(vm, a, { let d = outs(vm, a[0])?.data.clone(); vm.str(&String::from_utf8_lossy(&d))? as u64 })),
        ("size", h!(vm, a, outs(vm, a[0])?.data.len() as u64)),
        ("reset", h!(vm, a, { outs(vm, a[0])?.data.clear(); 0 })),
        ("writeTo", h!(vm, a, { let d = outs(vm, a[0])?.data.clone(); out_write(vm, a[1], &d)?; 0 })),
    ]);
    for cls in ["Ljava/io/BufferedOutputStream;", "Ljava/io/DataOutputStream;", "Ljava/io/FilterOutputStream;", "Ljava/io/ObjectOutputStream;", "Ljava/util/zip/GZIPOutputStream;"] {
        vm.reg(cls, &[("<init>", h!(vm, a, { vm.xset(a[0], "out", a[1] as u64); 0 }))]);
    }
    vm.reg("Ljava/io/DataOutputStream;", &[
        ("writeInt", h!(vm, a, { out_write(vm, a[0], &a[1].to_be_bytes())?; 0 })),
        ("writeLong", h!(vm, a, { out_write(vm, a[0], &w(a, 1).to_be_bytes())?; 0 })),
        ("writeShort", h!(vm, a, { out_write(vm, a[0], &(a[1] as u16).to_be_bytes())?; 0 })),
        ("writeByte", h!(vm, a, { out_write(vm, a[0], &[a[1] as u8])?; 0 })),
        ("writeBoolean", h!(vm, a, { out_write(vm, a[0], &[(a[1] != 0) as u8])?; 0 })),
        ("writeFloat", h!(vm, a, { out_write(vm, a[0], &a[1].to_be_bytes())?; 0 })),
        ("writeDouble", h!(vm, a, { out_write(vm, a[0], &w(a, 1).to_be_bytes())?; 0 })),
        ("writeUTF", h!(vm, a, { let s = sarg(vm, a[1])?; let b = s.as_bytes(); out_write(vm, a[0], &(b.len() as u16).to_be_bytes())?; out_write(vm, a[0], b)?; 0 })),
        ("writeBytes", h!(vm, a, { let s = sarg(vm, a[1])?; out_write(vm, a[0], s.as_bytes())?; 0 })),
    ]);
    // readers/writers
    for cls in ["Ljava/io/InputStreamReader;", "Ljava/io/BufferedReader;", "Ljava/io/Reader;", "Ljava/io/LineNumberReader;"] {
        vm.reg(cls, &[
            ("<init>", h!(vm, a, { vm.xset(a[0], "in", a[1] as u64); 0 })),
            ("readLine", h!(vm, a, match read_line(vm, a[0])? { Some(s) => vm.str(&s)? as u64, None => 0 })),
            ("read()", h!(vm, a, { let r = reader_text(vm, a[0])?; let s = ins(vm, r)?; if s.pos < s.data.len() { let rest = String::from_utf8_lossy(&s.data[s.pos..s.data.len().min(s.pos + 4)]).to_string(); let c = rest.chars().next().unwrap_or('\u{fffd}'); s.pos += c.len_utf8(); c as u64 } else { u32::MAX as u64 } })),
            ("read([CII)", h!(vm, a, {
                let r = reader_text(vm, a[0])?;
                let (off, n) = (a[2] as usize, a[3] as usize);
                let s = ins(vm, r)?;
                if s.pos >= s.data.len() { u32::MAX as u64 } else {
                    let text = String::from_utf8_lossy(&s.data[s.pos..]).to_string();
                    let chunk: Vec<u16> = text.encode_utf16().take(n).collect();
                    let used = String::from_utf16_lossy(&chunk).len();
                    s.pos += used;
                    let len = chunk.len();
                    let arr = vm.arr_mut(a[1])?; for (i, c) in chunk.into_iter().enumerate() { arr.set(off + i, c as u64); }
                    len as u64
                }
            })),
            ("read([C)", h!(vm, a, {
                let r = reader_text(vm, a[0])?;
                let n = vm.arr(a[1])?.len();
                let s = ins(vm, r)?;
                if s.pos >= s.data.len() { u32::MAX as u64 } else {
                    let text = String::from_utf8_lossy(&s.data[s.pos..]).to_string();
                    let chunk: Vec<u16> = text.encode_utf16().take(n).collect();
                    s.pos += String::from_utf16_lossy(&chunk).len();
                    let len = chunk.len();
                    let arr = vm.arr_mut(a[1])?; for (i, c) in chunk.into_iter().enumerate() { arr.set(i, c as u64); }
                    len as u64
                }
            })),
            ("ready", h!(vm, a, { let r = reader_text(vm, a[0])?; let s = ins(vm, r)?; (s.pos < s.data.len()) as u64 })),
            ("close", h!(vm, a, 0)),
            ("lines", h!(vm, a, { let mut v = vec![]; while let Some(l) = read_line(vm, a[0])? { v.push(vm.str(&l)?) } let r = vm.alloc("Ljava/util/stream/Stream;")?; *list(vm, r)? = v; r as u64 })),
        ]);
    }
    vm.reg("Ljava/io/FileReader;", &[("<init>", h!(vm, a, { let p = path_of(vm, a[1])?; match read_file(vm, &p) { Some(d) => { vm.om(a[0])?.n = Native::Host(Box::new(InStream { data: d, pos: 0, mark: 0 })); 0 } None => return Err(vm.throw("Ljava/io/FileNotFoundException;", &p)) } }))]);
    vm.reg("Ljava/io/StringReader;", &[("<init>", h!(vm, a, { let s = sarg(vm, a[1])?; vm.om(a[0])?.n = Native::Host(Box::new(InStream { data: s.as_bytes().to_vec(), pos: 0, mark: 0 })); 0 }))]);
    for cls in ["Ljava/io/OutputStreamWriter;", "Ljava/io/BufferedWriter;", "Ljava/io/Writer;", "Ljava/io/PrintWriter;", "Ljava/io/FileWriter;", "Ljava/io/StringWriter;"] {
        vm.reg(cls, &[
            ("<init>", h!(vm, a, {
                let c = vm.class_name_of(a[0]);
                if c == "Ljava/io/FileWriter;" || (c == "Ljava/io/PrintWriter;" && a.len() > 1 && (vm.s(a[1]).is_some() || vm.class_name_of(a[1]) == "Ljava/io/File;")) {
                    let p = path_of(vm, a[1])?; let append = a.len() > 2 && a[2] == 1;
                    vm.om(a[0])?.n = Native::Host(Box::new(OutStream { data: vec![], path: Some(p.clone()), append, target: 0 }));
                    if !append { write_file(vm, &p, vec![], false)?; outs(vm, a[0])?.append = true; }
                } else if a.len() > 1 && a[1] != 0 { vm.xset(a[0], "out", a[1] as u64); }
                else { vm.om(a[0])?.n = Native::Host(Box::new(OutStream { data: vec![], path: None, append: false, target: 0 })); }
                0
            })),
            ("write(Ljava/lang/String;)", h!(vm, a, { let s = sarg(vm, a[1])?; out_write(vm, a[0], s.as_bytes())?; 0 })),
            ("write(I)", h!(vm, a, { let s = char::from_u32(a[1]).unwrap_or('?').to_string(); out_write(vm, a[0], s.as_bytes())?; 0 })),
            ("write([CII)", h!(vm, a, { let s = match vm.arr(a[1])? { Arr::U16(v) => String::from_utf16_lossy(v.get(a[2] as usize..(a[2] + a[3]) as usize).unwrap_or(&[])), _ => String::new() }; out_write(vm, a[0], s.as_bytes())?; 0 })),
            ("write(Ljava/lang/String;II)", h!(vm, a, { let s = sarg(vm, a[1])?; let t = jsub(&s, a[2] as usize, (a[2] + a[3]) as usize).unwrap_or_default(); out_write(vm, a[0], t.as_bytes())?; 0 })),
            ("append", h!(vm, a, { let s = tostring(vm, a[1])?; out_write(vm, a[0], s.as_bytes())?; a[0] as u64 })),
            ("print", h!(vm, a, { let s = tostring(vm, a[1])?; out_write(vm, a[0], s.as_bytes())?; 0 })),
            ("println", h!(vm, a, { let s = if a.len() > 1 { tostring(vm, a[1])? } else { String::new() }; out_write(vm, a[0], format!("{s}\n").as_bytes())?; 0 })),
            ("newLine", h!(vm, a, { out_write(vm, a[0], b"\n")?; 0 })),
            ("flush", h!(vm, a, { out_flush(vm, a[0])?; 0 })),
            ("close", h!(vm, a, { out_flush(vm, a[0])?; 0 })),
            ("toString", h!(vm, a, { let d = outs(vm, a[0])?.data.clone(); vm.str(&String::from_utf8_lossy(&d))? as u64 })),
            ("getBuffer", h!(vm, a, { let d = outs(vm, a[0])?.data.clone(); let r = vm.alloc("Ljava/lang/StringBuffer;")?; vm.om(r)?.n = Native::Sb(String::from_utf8_lossy(&d).to_string()); r as u64 })),
        ]);
    }
    vm.reg("Ljava/io/Closeable;", &[("close", h!(vm, a, 0))]);
    vm.reg("Ljava/lang/AutoCloseable;", &[("close", h!(vm, a, 0))]);
    vm.reg("Ljava/nio/charset/Charset;", &[("forName", h!(vm, a, vm.alloc("Ljava/nio/charset/Charset;")? as u64)), ("defaultCharset", h!(vm, a, vm.alloc("Ljava/nio/charset/Charset;")? as u64)), ("name", h!(vm, a, vm.intern("UTF-8")? as u64))]);
    vm.reg("Ljava/util/Scanner;", &[
        ("<init>", h!(vm, a, { let d = if let Some(s) = vm.s(a[1]) { s.as_bytes().to_vec() } else { read_all(vm, a[1]).unwrap_or_default() }; vm.om(a[0])?.n = Native::Host(Box::new(InStream { data: d, pos: 0, mark: 0 })); 0 })),
        ("hasNextLine", h!(vm, a, { let s = ins(vm, a[0])?; (s.pos < s.data.len()) as u64 })),
        ("hasNext", h!(vm, a, { let s = ins(vm, a[0])?; s.data[s.pos.min(s.data.len())..].iter().any(|b| !b.is_ascii_whitespace()) as u64 })),
        ("nextLine", h!(vm, a, match read_line(vm, a[0])? { Some(s) => vm.str(&s)? as u64, None => return Err(vm.throw("Ljava/util/NoSuchElementException;", "No line found")) })),
        ("next", h!(vm, a, { let t = scan_token(vm, a[0])?; vm.str(&t)? as u64 })),
        ("nextInt", h!(vm, a, { let t = scan_token(vm, a[0])?; t.parse::<i32>().map_err(|_| vm.throw("Ljava/util/InputMismatchException;", &t))? as u32 as u64 })),
        ("useDelimiter", h!(vm, a, a[0] as u64)),
        ("close", h!(vm, a, 0)),
    ]);
    // ---- regex ----
    vm.reg("Ljava/util/regex/Pattern;", &[
        ("compile", h!(vm, a, { let p = sarg(vm, a[0])?; if super::regex::Regex::new(&p).is_err() { return Err(vm.throw("Ljava/util/regex/PatternSyntaxException;", &p)) } let r = vm.alloc("Ljava/util/regex/Pattern;")?; vm.xset(r, "p", a[0] as u64); if a.len() > 1 && a[1] & 2 != 0 { let s = vm.str(&format!("(?i){p}"))?; vm.xset(r, "p", s as u64); } r as u64 })),
        ("matcher", h!(vm, a, { let r = vm.alloc("Ljava/util/regex/Matcher;")?; let p = vm.xget(a[0], "p"); vm.xset(r, "p", p); vm.xset(r, "s", a[1] as u64); r as u64 })),
        ("matches", h!(vm, a, { let (p, s) = (sarg(vm, a[0])?, sarg(vm, a[1])?); super::regex::full_match(&s, &p) as u64 })),
        ("pattern", h!(vm, a, vm.xget(a[0], "p"))),
        ("split", h!(vm, a, { let p = vm.st(vm.xget(a[0], "p") as Ref); let s = sarg(vm, a[1])?; let v = super::regex::split(&s, &p, if a.len() > 2 { a[2] as i32 } else { 0 }); let mut rs = vec![]; for x in v { rs.push(vm.str(&x)?) } vm.ref_array("[Ljava/lang/String;", rs)? as u64 })),
        ("quote", h!(vm, a, { let s = sarg(vm, a[0])?; vm.str(&format!("\\Q{s}\\E"))? as u64 })),
    ]);
    vm.reg("Ljava/util/regex/Matcher;", &[
        ("matches", h!(vm, a, { let (p, s) = (vm.st(vm.xget(a[0], "p") as Ref), vm.st(vm.xget(a[0], "s") as Ref)); super::regex::reset_steps(); let re = super::regex::Regex::new(&p).map_err(|e| vm.throw("Ljava/util/regex/PatternSyntaxException;", &e))?; let c: Vec<char> = s.chars().collect(); match re.full(&c) { Some(caps) => { store_caps(vm, a[0], &c, &caps)?; 1 } None => 0 } })),
        ("find()", h!(vm, a, {
            let (p, s) = (vm.st(vm.xget(a[0], "p") as Ref), vm.st(vm.xget(a[0], "s") as Ref));
            super::regex::reset_steps();
            let re = super::regex::Regex::new(&p).map_err(|e| vm.throw("Ljava/util/regex/PatternSyntaxException;", &e))?;
            let c: Vec<char> = s.chars().collect();
            let from = vm.xget(a[0], "pos") as usize;
            match re.find(&c, from.min(c.len() + 1)) { Some((st, e, caps)) if from <= c.len() => { vm.xset(a[0], "pos", (if e == st { e + 1 } else { e }) as u64); store_caps(vm, a[0], &c, &caps)?; 1 } _ => 0 }
        })),
        ("lookingAt", h!(vm, a, { let (p, s) = (vm.st(vm.xget(a[0], "p") as Ref), vm.st(vm.xget(a[0], "s") as Ref)); super::regex::reset_steps(); let re = super::regex::Regex::new(&p).map_err(|e| vm.throw("Ljava/util/regex/PatternSyntaxException;", &e))?; let c: Vec<char> = s.chars().collect(); match re.match_at(&c, 0) { Some((_, caps)) => { store_caps(vm, a[0], &c, &caps)?; 1 } None => 0 } })),
        ("group()", h!(vm, a, group(vm, a[0], 0))),
        ("group(I)", h!(vm, a, group(vm, a[0], a[1] as usize))),
        ("groupCount", h!(vm, a, vm.xget(a[0], "n").saturating_sub(1))),
        ("start()", h!(vm, a, vm.xget(a[0], "start"))),
        ("end()", h!(vm, a, vm.xget(a[0], "end"))),
        ("reset()", h!(vm, a, { vm.xset(a[0], "pos", 0); a[0] as u64 })),
        ("replaceAll", h!(vm, a, { let (p, s) = (vm.st(vm.xget(a[0], "p") as Ref), vm.st(vm.xget(a[0], "s") as Ref)); let r = sarg(vm, a[1])?; vm.str(&super::regex::replace_all(&s, &p, &r))? as u64 })),
        ("replaceFirst", h!(vm, a, { let (p, s) = (vm.st(vm.xget(a[0], "p") as Ref), vm.st(vm.xget(a[0], "s") as Ref)); let r = sarg(vm, a[1])?; vm.str(&super::regex::replace_first(&s, &p, &r))? as u64 })),
        ("hitEnd", h!(vm, a, 0)),
    ]);
    // ---- org.json ----
    vm.reg("Lorg/json/JSONObject;", &[
        ("<init>()", h!(vm, a, { jmap(vm, a[0])?; 0 })),
        ("<init>(Ljava/lang/String;)", h!(vm, a, { let s = sarg(vm, a[1])?; let v: serde_json::Value = serde_json::from_str(&s).map_err(|e| vm.throw("Lorg/json/JSONException;", &e.to_string()))?; let g = json_to_guest(vm, &v)?; if !v.is_object() { return Err(vm.throw("Lorg/json/JSONException;", "Value is not a JSONObject")) } let n = std::mem::replace(&mut vm.om(g)?.n, Native::None); vm.om(a[0])?.n = n; 0 })),
        ("<init>(Ljava/util/Map;)", h!(vm, a, { jmap(vm, a[0])?; let all = map_items(vm, a[1])?; for (k, v) in all { map_put(vm, a[0], k, v)?; } 0 })),
        ("put", h!(vm, a, {
            let desc = vm.name(vm.cur.2).to_string();
            let v = match desc.as_bytes().get(desc.find(';').map(|i| i + 1).unwrap_or(0)) { Some(b'I') => boxed(vm, "Ljava/lang/Integer;", a[2] as u64)?, Some(b'J') => boxed(vm, "Ljava/lang/Long;", w(a, 2))?, Some(b'D') => boxed(vm, "Ljava/lang/Double;", w(a, 2))?, Some(b'Z') => boxed(vm, "Ljava/lang/Boolean;", a[2] as u64)?, _ => a[2] };
            if v == 0 { map_remove(vm, a[0], a[1])?; } else { map_put(vm, a[0], a[1], v)?; }
            a[0] as u64
        })),
        ("putOpt", h!(vm, a, { if a[1] != 0 && a[2] != 0 { map_put(vm, a[0], a[1], a[2])?; } a[0] as u64 })),
        ("get", h!(vm, a, jget(vm, a[0], a[1], false)?.unwrap_or(0) as u64)),
        ("opt", h!(vm, a, jget(vm, a[0], a[1], true)?.unwrap_or(0) as u64)),
        ("has", h!(vm, a, map_find(vm, a[0], a[1])?.is_some() as u64)),
        ("isNull", h!(vm, a, jget(vm, a[0], a[1], true)?.is_none_or(|v| vm.class_name_of(v) == "Lorg/json/JSONObject$Null;") as u64)),
        ("remove", h!(vm, a, map_remove(vm, a[0], a[1])?.unwrap_or(0) as u64)),
        ("length", h!(vm, a, jmap(vm, a[0])?.len as u64)),
        ("keys", h!(vm, a, { let v = map_items(vm, a[0])?.iter().map(|e| e.0).collect(); iterator(vm, v, 0)? as u64 })),
        ("names", h!(vm, a, { let v = map_items(vm, a[0])?.iter().map(|e| e.0).collect(); let r = vm.alloc("Lorg/json/JSONArray;")?; *list(vm, r)? = v; r as u64 })),
        ("getString", h!(vm, a, { let v = jget(vm, a[0], a[1], false)?.unwrap(); let s = tostring(vm, v)?; vm.str(&s)? as u64 })),
        ("optString", h!(vm, a, match jget(vm, a[0], a[1], true)? { Some(v) if vm.class_name_of(v) != "Lorg/json/JSONObject$Null;" => { let s = tostring(vm, v)?; vm.str(&s)? as u64 } _ => if a.len() > 2 { a[2] as u64 } else { vm.intern("")? as u64 } })),
        ("getInt", h!(vm, a, { let v = jget(vm, a[0], a[1], false)?.unwrap(); num_of(vm, v)? as i32 as u32 as u64 })),
        ("optInt", h!(vm, a, match jget(vm, a[0], a[1], true)? { Some(v) => num_of(vm, v).unwrap_or(0.) as i32 as u32 as u64, None => if a.len() > 2 { a[2] as u64 } else { 0 } })),
        ("getLong", h!(vm, a, { let v = jget(vm, a[0], a[1], false)?.unwrap(); if vm.class_name_of(v) == "Ljava/lang/Long;" { prim(vm, v).unwrap_or(0) } else { num_of(vm, v)? as i64 as u64 } })),
        ("optLong", h!(vm, a, match jget(vm, a[0], a[1], true)? { Some(v) => if vm.class_name_of(v) == "Ljava/lang/Long;" { prim(vm, v).unwrap_or(0) } else { num_of(vm, v).unwrap_or(0.) as i64 as u64 }, None => if a.len() > 3 { w(a, 2) } else { 0 } })),
        ("getDouble", h!(vm, a, { let v = jget(vm, a[0], a[1], false)?.unwrap(); num_of(vm, v)?.to_bits() })),
        ("optDouble", h!(vm, a, match jget(vm, a[0], a[1], true)? { Some(v) => num_of(vm, v).unwrap_or(f64::NAN).to_bits(), None => if a.len() > 3 { w(a, 2) } else { f64::NAN.to_bits() } })),
        ("getBoolean", h!(vm, a, { let v = jget(vm, a[0], a[1], false)?.unwrap(); (prim(vm, v).unwrap_or(0) != 0 || vm.st(v) == "true") as u64 })),
        ("optBoolean", h!(vm, a, match jget(vm, a[0], a[1], true)? { Some(v) => (prim(vm, v).unwrap_or(0) != 0 || vm.st(v) == "true") as u64, None => if a.len() > 2 { a[2] as u64 } else { 0 } })),
        ("getJSONObject", h!(vm, a, jget(vm, a[0], a[1], false)?.unwrap() as u64)),
        ("optJSONObject", h!(vm, a, jget(vm, a[0], a[1], true)?.filter(|v| vm.class_name_of(*v) == "Lorg/json/JSONObject;").unwrap_or(0) as u64)),
        ("getJSONArray", h!(vm, a, jget(vm, a[0], a[1], false)?.unwrap() as u64)),
        ("optJSONArray", h!(vm, a, jget(vm, a[0], a[1], true)?.filter(|v| vm.class_name_of(*v) == "Lorg/json/JSONArray;").unwrap_or(0) as u64)),
        ("toString", h!(vm, a, { let v = guest_to_json(vm, a[0], 0)?; let s = if a.len() > 1 { serde_json::to_string_pretty(&v) } else { serde_json::to_string(&v) }.unwrap_or_default(); vm.str(&s)? as u64 })),
        ("quote", h!(vm, a, { let s = sarg(vm, a[0])?; vm.str(&serde_json::to_string(&*s).unwrap_or_default())? as u64 })),
    ]);
    vm.reg("Lorg/json/JSONArray;", &[
        ("<init>()", h!(vm, a, { list(vm, a[0])?; 0 })),
        ("<init>(Ljava/lang/String;)", h!(vm, a, { let s = sarg(vm, a[1])?; let v: serde_json::Value = serde_json::from_str(&s).map_err(|e| vm.throw("Lorg/json/JSONException;", &e.to_string()))?; if !v.is_array() { return Err(vm.throw("Lorg/json/JSONException;", "Value is not a JSONArray")) } let g = json_to_guest(vm, &v)?; let items = list(vm, g)?.clone(); *list(vm, a[0])? = items; 0 })),
        ("<init>(Ljava/util/Collection;)", h!(vm, a, { let v = items(vm, a[1])?; *list(vm, a[0])? = v; 0 })),
        ("length", h!(vm, a, list(vm, a[0])?.len() as u64)),
        ("put", h!(vm, a, {
            let desc = vm.name(vm.cur.2).to_string();
            let v = match desc.as_bytes().get(1) { Some(b'I') if desc.len() == 4 => boxed(vm, "Ljava/lang/Integer;", a[1] as u64)?, Some(b'J') => boxed(vm, "Ljava/lang/Long;", w(a, 1))?, Some(b'D') => boxed(vm, "Ljava/lang/Double;", w(a, 1))?, Some(b'Z') => boxed(vm, "Ljava/lang/Boolean;", a[1] as u64)?, Some(b'I') => { let i = a[1] as usize; let l = list(vm, a[0])?; if l.len() <= i { l.resize(i + 1, 0) } l[i] = a[2]; return Ok(a[0] as u64) } _ => a[1] };
            list(vm, a[0])?.push(v); a[0] as u64
        })),
        ("get", h!(vm, a, jget(vm, a[0], a[1], false)?.unwrap_or(0) as u64)),
        ("opt", h!(vm, a, jget(vm, a[0], a[1], true)?.unwrap_or(0) as u64)),
        ("getString", h!(vm, a, { let v = jget(vm, a[0], a[1], false)?.unwrap(); let s = tostring(vm, v)?; vm.str(&s)? as u64 })),
        ("optString", h!(vm, a, match jget(vm, a[0], a[1], true)? { Some(v) => { let s = tostring(vm, v)?; vm.str(&s)? as u64 } None => vm.intern("")? as u64 })),
        ("getInt", h!(vm, a, { let v = jget(vm, a[0], a[1], false)?.unwrap(); num_of(vm, v)? as i32 as u32 as u64 })),
        ("optInt", h!(vm, a, match jget(vm, a[0], a[1], true)? { Some(v) => num_of(vm, v).unwrap_or(0.) as i32 as u32 as u64, None => 0 })),
        ("getLong", h!(vm, a, { let v = jget(vm, a[0], a[1], false)?.unwrap(); num_of(vm, v)? as i64 as u64 })),
        ("getDouble", h!(vm, a, { let v = jget(vm, a[0], a[1], false)?.unwrap(); num_of(vm, v)?.to_bits() })),
        ("getBoolean", h!(vm, a, { let v = jget(vm, a[0], a[1], false)?.unwrap(); prim(vm, v).unwrap_or(0) })),
        ("getJSONObject", h!(vm, a, jget(vm, a[0], a[1], false)?.unwrap() as u64)),
        ("optJSONObject", h!(vm, a, jget(vm, a[0], a[1], true)?.unwrap_or(0) as u64)),
        ("getJSONArray", h!(vm, a, jget(vm, a[0], a[1], false)?.unwrap() as u64)),
        ("remove", h!(vm, a, { let l = list(vm, a[0])?; if (a[1] as usize) < l.len() { l.remove(a[1] as usize) as u64 } else { 0 } })),
        ("toString", h!(vm, a, { let v = guest_to_json(vm, a[0], 0)?; let s = serde_json::to_string(&v).unwrap_or_default(); vm.str(&s)? as u64 })),
    ]);
    vm.reg("Lorg/json/JSONObject$Null;", &[("toString", h!(vm, a, vm.intern("null")? as u64)), ("equals", h!(vm, a, (a[1] == 0 || a[0] == a[1]) as u64))]);
    vm.reg("Lorg/json/JSONTokener;", &[("<init>", h!(vm, a, { vm.xset(a[0], "s", a[1] as u64); 0 })), ("nextValue", h!(vm, a, { let s = vm.st(vm.xget(a[0], "s") as Ref); let v: serde_json::Value = serde_json::from_str(&s).map_err(|e| vm.throw("Lorg/json/JSONException;", &e.to_string()))?; json_to_guest(vm, &v)? as u64 }))]);
    // ---- streams (eager) ----
    vm.reg("Ljava/util/stream/Stream;", &[
        ("filter", h!(vm, a, { let v = list(vm, a[0])?.clone(); let mut out = vec![]; for x in v { if vm.vcall(a[1], "test", "(Ljava/lang/Object;)Z", &[x])? != 0 { out.push(x) } } *list(vm, a[0])? = out; a[0] as u64 })),
        ("map", h!(vm, a, { let v = list(vm, a[0])?.clone(); let mut out = vec![]; for x in v { out.push(vm.vcall(a[1], "apply", "(Ljava/lang/Object;)Ljava/lang/Object;", &[x])? as Ref) } *list(vm, a[0])? = out; a[0] as u64 })),
        ("forEach", h!(vm, a, { let v = list(vm, a[0])?.clone(); for x in v { vm.vcall(a[1], "accept", "(Ljava/lang/Object;)V", &[x])?; } 0 })),
        ("sorted", h!(vm, a, { let mut v = list(vm, a[0])?.clone(); sort(vm, &mut v, *a.get(1).unwrap_or(&0))?; *list(vm, a[0])? = v; a[0] as u64 })),
        ("count", h!(vm, a, list(vm, a[0])?.len() as u64)),
        ("collect", h!(vm, a, { let v = list(vm, a[0])?.clone(); let r = vm.alloc("Ljava/util/ArrayList;")?; *list(vm, r)? = v; r as u64 })),
        ("toArray", h!(vm, a, { let v = list(vm, a[0])?.clone(); vm.ref_array("[Ljava/lang/Object;", v)? as u64 })),
        ("limit", h!(vm, a, { list(vm, a[0])?.truncate(w(a, 1) as usize); a[0] as u64 })),
        ("distinct", h!(vm, a, { let v = list(vm, a[0])?.clone(); let mut out: Vec<Ref> = vec![]; for x in v { let mut dup = false; for y in &out { if equals(vm, x, *y)? { dup = true; break } } if !dup { out.push(x) } } *list(vm, a[0])? = out; a[0] as u64 })),
        ("anyMatch", h!(vm, a, { let v = list(vm, a[0])?.clone(); let mut r = 0; for x in v { if vm.vcall(a[1], "test", "(Ljava/lang/Object;)Z", &[x])? != 0 { r = 1; break } } r })),
        ("allMatch", h!(vm, a, { let v = list(vm, a[0])?.clone(); let mut r = 1; for x in v { if vm.vcall(a[1], "test", "(Ljava/lang/Object;)Z", &[x])? == 0 { r = 0; break } } r })),
    ]);
    vm.reg("Ljava/util/stream/Collectors;", &[("toList", h!(vm, a, 0)), ("toSet", h!(vm, a, 0)), ("joining", h!(vm, a, 0))]);
}
fn atomic_add(vm: &mut Vm, r: Ref, d: i64, after: bool) -> VR<u64> {
    let long = vm.class_name_of(r).ends_with("AtomicLong;");
    let old = prim(vm, r).unwrap_or(0);
    let new = if long { (old as i64).wrapping_add(d) as u64 } else { (old as i32).wrapping_add(d as i32) as u32 as u64 };
    vm.om(r)?.n = Native::Prim(new);
    Ok(if after { new } else if long { old } else { old as u32 as u64 })
}
pub fn unit_ms(vm: &Vm, unit: Ref, v: u64) -> u64 {
    let v = v as i64;
    (match vm.xget(unit, "unit") {
        0 => v / 1_000_000,
        1 => v / 1000,
        2 => v,
        3 => v * 1000,
        4 => v * 60000,
        5 => v * 3600000,
        _ => v * 86400000,
    })
    .max(0) as u64
}
fn exec_task(vm: &mut Vm, task: Ref, delay: u64) -> VR<Ref> {
    let fut = vm.alloc("Ljava/util/concurrent/Future;")?;
    vm.xset(fut, "task", task as u64);
    super::droid::future_task(vm, task, fut, delay)?;
    Ok(fut)
}
fn read_into(vm: &mut Vm, s: Ref, arr: Ref, off: usize, n: usize) -> VR<u64> {
    if vm.host::<InStream>(s).is_none() && vm.xget(s, "in") == 0 && vm.guest_method(s, "read", "()I").is_some() {
        let mut k = 0;
        for i in 0..n {
            let b = vm.vcall(s, "read", "()I", &[])? as i32;
            if b < 0 {
                break;
            }
            vm.arr_mut(arr)?.set(off + i, b as i8 as u64);
            k += 1
        }
        return Ok(if k == 0 && n > 0 { u32::MAX as u64 } else { k as u64 });
    }
    let st = ins(vm, s)?;
    if st.pos >= st.data.len() {
        return Ok(if n == 0 { 0 } else { u32::MAX as u64 });
    }
    let k = n.min(st.data.len() - st.pos);
    let chunk = st.data[st.pos..st.pos + k].to_vec();
    st.pos += k;
    let a = vm.arr_mut(arr)?;
    for (i, b) in chunk.into_iter().enumerate() {
        a.set(off + i, b as i8 as u64);
    }
    Ok(k as u64)
}
fn read_n(vm: &mut Vm, s: Ref, n: usize) -> VR<Vec<u8>> {
    let st = ins(vm, s)?;
    if st.pos + n > st.data.len() {
        return Err(vm.throw("Ljava/io/EOFException;", ""));
    }
    let v = st.data[st.pos..st.pos + n].to_vec();
    st.pos += n;
    Ok(v)
}
fn scan_token(vm: &mut Vm, r: Ref) -> VR<String> {
    let s = ins(vm, r)?;
    while s.pos < s.data.len() && s.data[s.pos].is_ascii_whitespace() {
        s.pos += 1
    }
    let start = s.pos;
    while s.pos < s.data.len() && !s.data[s.pos].is_ascii_whitespace() {
        s.pos += 1
    }
    if start == s.pos {
        return Err(vm.throw("Ljava/util/NoSuchElementException;", ""));
    }
    let t = String::from_utf8_lossy(&s.data[start..s.pos]).to_string();
    Ok(t)
}
fn list_dir(vm: &mut Vm, p: &str) -> Vec<String> {
    let pre = format!("{}/", p.trim_end_matches('/'));
    let mut out: Vec<String> = files(vm)
        .map
        .keys()
        .filter_map(|k| k.strip_prefix(&pre))
        .map(|r| r.split('/').next().unwrap_or("").to_string())
        .filter(|n| !n.is_empty() && n != ".dir")
        .collect();
    out.dedup();
    out
}
fn store_caps(vm: &mut Vm, m: Ref, c: &[char], caps: &[Option<(usize, usize)>]) -> VR<()> {
    let mut groups = vec![];
    for g in caps {
        groups.push(match g {
            Some((a, b)) => vm.str(&c[*a..*b].iter().collect::<String>())?,
            None => 0,
        })
    }
    let (s, e) = caps[0].unwrap_or((0, 0));
    vm.xset(m, "start", s as u64);
    vm.xset(m, "end", e as u64);
    vm.xset(m, "n", groups.len() as u64);
    let arr = vm.ref_array("[Ljava/lang/String;", groups)?;
    vm.xset(m, "g", arr as u64);
    Ok(())
}
fn group(vm: &mut Vm, m: Ref, i: usize) -> u64 {
    let g = vm.xget(m, "g") as Ref;
    if g == 0 {
        return 0;
    }
    vm.arr(g).ok().and_then(|a| a.get(i)).unwrap_or(0)
}
fn dec_fmt(vm: &mut Vm, f: Ref, v: f64) -> String {
    let p = vm.st(vm.xget(f, "p") as Ref);
    let (body, pct) = if p.ends_with('%') { (p.trim_end_matches('%').to_string(), true) } else { (p.clone(), false) };
    let v = if pct { v * 100. } else { v };
    let prefix: String = body.chars().take_while(|c| !"#0,.".contains(*c)).collect();
    let core: String = body.chars().filter(|c| "#0,.".contains(*c)).collect();
    let frac = core.split_once('.').map(|x| x.1).unwrap_or("");
    let mut maxf = frac.len();
    let mut minf = frac.chars().filter(|c| *c == '0').count();
    if vm.xget(f, "maxf") > 0 {
        maxf = vm.xget(f, "maxf") as usize - 1
    }
    if vm.xget(f, "minf") > 0 {
        minf = vm.xget(f, "minf") as usize - 1
    }
    let grouping = core.contains(',') && vm.xget(f, "nogroup") == 0;
    let mut s = format!("{:.*}", maxf, v.abs());
    if s.contains('.') {
        while s.ends_with('0') && s.split_once('.').unwrap().1.len() > minf {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    let (ip, fp) = match s.split_once('.') {
        Some((a, b)) => (a.to_string(), format!(".{b}")),
        None => (s.clone(), String::new()),
    };
    let ip = if grouping {
        let b: Vec<char> = ip.chars().collect();
        b.rchunks(3).rev().map(|c| c.iter().collect::<String>()).collect::<Vec<_>>().join(",")
    } else {
        ip
    };
    let sign = if v < 0. && (ip.chars().any(|c| c != '0' && c != ',') || fp.chars().any(|c| c.is_ascii_digit() && c != '0')) { "-" } else { "" };
    format!("{sign}{prefix}{ip}{fp}{}", if pct { "%" } else { "" })
}
fn deep_str(vm: &mut Vm, r: Ref) -> VR<String> {
    if r == 0 {
        return Ok("null".into());
    }
    let t = elem(vm, r);
    let v = arr_items(vm, r)?;
    let mut parts = vec![];
    for x in v {
        parts.push(match t {
            'I' | 'S' | 'B' => (x as u32 as i32).to_string(),
            'J' => (x as i64).to_string(),
            'Z' => (x != 0).to_string(),
            'C' => char::from_u32(x as u32).unwrap_or('?').to_string(),
            'F' => f32::from_bits(x as u32).to_string(),
            'D' => f64::from_bits(x).to_string(),
            '[' => deep_str(vm, x as Ref)?,
            _ => tostring(vm, x as Ref)?,
        })
    }
    Ok(format!("[{}]", parts.join(", ")))
}

fn unit_ns(u: u64) -> i128 {
    [1i128, 1_000, 1_000_000, 1_000_000_000, 60_000_000_000, 3_600_000_000_000, 86_400_000_000_000][u.min(6) as usize]
}
/// Convert a duration in the unit object to the unit with index `to` (0 = nanoseconds .. 6 = days), saturating like Java.
pub fn unit_conv(vm: &Vm, unit: Ref, v: u64, to: u64) -> u64 {
    let ns = unit_ns(vm.xget(unit, "unit")) * (v as i64 as i128);
    (ns / unit_ns(to)).clamp(i64::MIN as i128, i64::MAX as i128) as i64 as u64
}

// ---- java.util.concurrent.atomic arrays (single-threaded VM, so plain array updates) ----
fn atom_arr(vm: &mut Vm, r: Ref) -> VR<Ref> {
    let a = vm.xget(r, "arr") as Ref;
    if a == 0 {
        return Err(vm.npe("atomic array"));
    }
    Ok(a)
}
fn atom_idx(vm: &mut Vm, r: Ref, i: u32) -> VR<(Ref, usize)> {
    let a = atom_arr(vm, r)?;
    let n = vm.arr(a)?.len();
    if i as usize >= n {
        return Err(vm.throw("Ljava/lang/IndexOutOfBoundsException;", &format!("index {}", i as i32)));
    }
    Ok((a, i as usize))
}
fn atom_get(vm: &mut Vm, r: Ref, i: u32) -> VR<u64> {
    let (a, i) = atom_idx(vm, r, i)?;
    Ok(vm.arr(a)?.get(i).unwrap_or(0))
}
fn atom_set(vm: &mut Vm, r: Ref, i: u32, v: u64) -> VR<u64> {
    let (a, i) = atom_idx(vm, r, i)?;
    let old = vm.arr(a)?.get(i).unwrap_or(0);
    vm.arr_mut(a)?.set(i, v);
    Ok(old)
}
fn atom_init(vm: &mut Vm, r: Ref, arg: u32, desc: &str) -> VR<()> {
    // (int length) or (array) which is copied
    let arr = if arg != 0 && vm.cls_of(arg).is_some() && vm.arr(arg).is_ok() {
        let n = vm.arr(arg)?.len();
        let c = vm.new_array(desc, n)?;
        for i in 0..n {
            let x = vm.arr(arg)?.get(i).unwrap_or(0);
            vm.arr_mut(c)?.set(i, x);
        }
        c
    } else {
        vm.new_array(desc, (arg as i32).max(0) as usize)?
    };
    vm.xset(r, "arr", arr as u64);
    Ok(())
}
pub fn register_atomic_arrays(vm: &mut Vm) {
    vm.reg("Ljava/util/concurrent/atomic/AtomicReferenceArray;", &[
        ("<init>", h!(vm, a, { atom_init(vm, a[0], a[1], "[Ljava/lang/Object;")?; 0 })),
        ("length", h!(vm, a, { let x = atom_arr(vm, a[0])?; vm.arr(x)?.len() as u64 })),
        ("get", h!(vm, a, atom_get(vm, a[0], a[1])?)),
        ("getAcquire", h!(vm, a, atom_get(vm, a[0], a[1])?)),
        ("getPlain", h!(vm, a, atom_get(vm, a[0], a[1])?)),
        ("set", h!(vm, a, { atom_set(vm, a[0], a[1], a[2] as u64)?; 0 })),
        ("lazySet", h!(vm, a, { atom_set(vm, a[0], a[1], a[2] as u64)?; 0 })),
        ("setRelease", h!(vm, a, { atom_set(vm, a[0], a[1], a[2] as u64)?; 0 })),
        ("getAndSet", h!(vm, a, atom_set(vm, a[0], a[1], a[2] as u64)?)),
        ("compareAndSet", h!(vm, a, { if atom_get(vm, a[0], a[1])? == a[2] as u64 { atom_set(vm, a[0], a[1], a[3] as u64)?; 1 } else { 0 } })),
        ("weakCompareAndSet", h!(vm, a, { if atom_get(vm, a[0], a[1])? == a[2] as u64 { atom_set(vm, a[0], a[1], a[3] as u64)?; 1 } else { 0 } })),
    ]);
    vm.reg("Ljava/util/concurrent/atomic/AtomicIntegerArray;", &[
        ("<init>", h!(vm, a, { atom_init(vm, a[0], a[1], "[I")?; 0 })),
        ("length", h!(vm, a, { let x = atom_arr(vm, a[0])?; vm.arr(x)?.len() as u64 })),
        ("get", h!(vm, a, atom_get(vm, a[0], a[1])? as u32 as u64)),
        ("set", h!(vm, a, { atom_set(vm, a[0], a[1], a[2] as i32 as i64 as u64)?; 0 })),
        ("lazySet", h!(vm, a, { atom_set(vm, a[0], a[1], a[2] as i32 as i64 as u64)?; 0 })),
        ("getAndSet", h!(vm, a, atom_set(vm, a[0], a[1], a[2] as i32 as i64 as u64)? as u32 as u64)),
        ("compareAndSet", h!(vm, a, { if atom_get(vm, a[0], a[1])? as u32 == a[2] { atom_set(vm, a[0], a[1], a[3] as i32 as i64 as u64)?; 1 } else { 0 } })),
        ("getAndAdd", h!(vm, a, { let o = atom_get(vm, a[0], a[1])? as i32; atom_set(vm, a[0], a[1], o.wrapping_add(a[2] as i32) as i64 as u64)?; o as u32 as u64 })),
        ("addAndGet", h!(vm, a, { let n = (atom_get(vm, a[0], a[1])? as i32).wrapping_add(a[2] as i32); atom_set(vm, a[0], a[1], n as i64 as u64)?; n as u32 as u64 })),
        ("getAndIncrement", h!(vm, a, { let o = atom_get(vm, a[0], a[1])? as i32; atom_set(vm, a[0], a[1], o.wrapping_add(1) as i64 as u64)?; o as u32 as u64 })),
        ("incrementAndGet", h!(vm, a, { let n = (atom_get(vm, a[0], a[1])? as i32).wrapping_add(1); atom_set(vm, a[0], a[1], n as i64 as u64)?; n as u32 as u64 })),
        ("getAndDecrement", h!(vm, a, { let o = atom_get(vm, a[0], a[1])? as i32; atom_set(vm, a[0], a[1], o.wrapping_sub(1) as i64 as u64)?; o as u32 as u64 })),
        ("decrementAndGet", h!(vm, a, { let n = (atom_get(vm, a[0], a[1])? as i32).wrapping_sub(1); atom_set(vm, a[0], a[1], n as i64 as u64)?; n as u32 as u64 })),
    ]);
    vm.reg("Ljava/util/concurrent/atomic/AtomicLongArray;", &[
        ("<init>", h!(vm, a, { atom_init(vm, a[0], a[1], "[J")?; 0 })),
        ("length", h!(vm, a, { let x = atom_arr(vm, a[0])?; vm.arr(x)?.len() as u64 })),
        ("get", h!(vm, a, atom_get(vm, a[0], a[1])?)),
        ("set", h!(vm, a, { atom_set(vm, a[0], a[1], w(a, 2))?; 0 })),
        ("lazySet", h!(vm, a, { atom_set(vm, a[0], a[1], w(a, 2))?; 0 })),
        ("getAndSet", h!(vm, a, atom_set(vm, a[0], a[1], w(a, 2))?)),
        ("compareAndSet", h!(vm, a, { if atom_get(vm, a[0], a[1])? == w(a, 2) { atom_set(vm, a[0], a[1], w(a, 4))?; 1 } else { 0 } })),
        ("getAndAdd", h!(vm, a, { let o = atom_get(vm, a[0], a[1])? as i64; atom_set(vm, a[0], a[1], o.wrapping_add(w(a, 2) as i64) as u64)?; o as u64 })),
        ("addAndGet", h!(vm, a, { let n = (atom_get(vm, a[0], a[1])? as i64).wrapping_add(w(a, 2) as i64); atom_set(vm, a[0], a[1], n as u64)?; n as u64 })),
        ("incrementAndGet", h!(vm, a, { let n = (atom_get(vm, a[0], a[1])? as i64).wrapping_add(1); atom_set(vm, a[0], a[1], n as u64)?; n as u64 })),
        ("getAndIncrement", h!(vm, a, { let o = atom_get(vm, a[0], a[1])? as i64; atom_set(vm, a[0], a[1], o.wrapping_add(1) as u64)?; o as u64 })),
    ]);
}

// ---- java.util.StringTokenizer, java.text.MessageFormat.format, unsigned int division ----
fn tok_list(vm: &mut Vm, r: Ref) -> VR<Ref> {
    let l = vm.xget(r, "toks") as Ref;
    if l == 0 {
        return Err(vm.npe("StringTokenizer"));
    }
    Ok(l)
}
fn tok_split(s: &str, delims: &str) -> Vec<String> {
    s.split(|c: char| delims.contains(c)).filter(|t| !t.is_empty()).map(String::from).collect()
}
fn tok_init(vm: &mut Vm, a: &[u32]) -> VR<u64> {
    let s = if a[1] != 0 { tostring(vm, a[1])? } else { return Err(vm.npe("StringTokenizer")) };
    let d = if a.len() > 2 && a[2] != 0 { tostring(vm, a[2])? } else { " \t\n\r\x0c".to_string() };
    let l = vm.alloc("Ljava/util/ArrayList;")?;
    let mut refs = vec![];
    for t in tok_split(&s, &d) {
        refs.push(vm.str(&t)?);
    }
    *super::jlib::list(vm, l)? = refs;
    vm.xset(a[0], "toks", l as u64);
    vm.xset(a[0], "rest", a[1] as u64);
    vm.xset(a[0], "pos", 0);
    Ok(0)
}
fn tok_next(vm: &mut Vm, r: Ref) -> VR<u64> {
    let l = tok_list(vm, r)?;
    let pos = vm.xget(r, "pos") as usize;
    let item = super::jlib::list(vm, l)?.get(pos).copied();
    match item {
        Some(t) => {
            vm.xset(r, "pos", (pos + 1) as u64);
            Ok(t as u64)
        }
        None => Err(vm.throw("Ljava/util/NoSuchElementException;", "")),
    }
}
fn tok_has(vm: &mut Vm, r: Ref) -> VR<u64> {
    let l = tok_list(vm, r)?;
    let pos = vm.xget(r, "pos") as usize;
    Ok((pos < super::jlib::list(vm, l)?.len()) as u64)
}
fn message_format(vm: &mut Vm, pattern: &str, args: Ref) -> VR<String> {
    let n = if args != 0 { vm.arr(args)?.len() } else { 0 };
    let mut out = String::new();
    let mut chars = pattern.chars().peekable();
    let mut quoted = false;
    while let Some(c) = chars.next() {
        if c == '\'' {
            if chars.peek() == Some(&'\'') {
                chars.next();
                out.push('\'');
            } else {
                quoted = !quoted;
            }
            continue;
        }
        if c == '{' && !quoted {
            let mut spec = String::new();
            let mut depth = 1;
            for x in chars.by_ref() {
                if x == '{' {
                    depth += 1
                } else if x == '}' {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                spec.push(x);
            }
            let idx: usize = spec.split(',').next().unwrap_or("").trim().parse().unwrap_or(usize::MAX);
            if idx < n {
                let r = vm.arr(args)?.get(idx).unwrap_or(0) as Ref;
                out.push_str(&if r == 0 { "null".to_string() } else { tostring(vm, r)? });
            } else {
                out.push('{');
                out.push_str(&spec);
                out.push('}');
            }
            continue;
        }
        out.push(c);
    }
    Ok(out)
}
// ---- java.lang.reflect.Array ----
fn reflect_array(vm: &mut Vm, elem: &str, dims: &[i32]) -> VR<Ref> {
    let n = dims[0];
    if n < 0 {
        return Err(vm.throw("Ljava/lang/NegativeArraySizeException;", &n.to_string()));
    }
    let desc = format!("{}{}", "[".repeat(dims.len()), elem);
    if dims.len() == 1 {
        return vm.new_array(&desc, n as usize);
    }
    if dims.iter().fold(1u64, |p, d| p.saturating_mul((*d).max(1) as u64)) > 16 << 20 {
        return Err(vm.throw("Ljava/lang/OutOfMemoryError;", "array too large"));
    }
    let mut items = Vec::with_capacity(n as usize);
    for _ in 0..n {
        items.push(reflect_array(vm, elem, &dims[1..])?);
    }
    vm.ref_array(&desc, items)
}
fn reflect_new(vm: &mut Vm, cls: Ref, dims: Vec<i32>) -> VR<u64> {
    if cls == 0 {
        return Err(vm.throw("Ljava/lang/NullPointerException;", "componentType"));
    }
    if dims.is_empty() || dims.len() > 255 {
        return Err(vm.throw("Ljava/lang/IllegalArgumentException;", "dimensions"));
    }
    let c = super::jlib::class_cid(vm, cls)?;
    let elem = vm.cname(c).to_string();
    Ok(reflect_array(vm, &elem, &dims)? as u64)
}
pub fn register_reflect_array(vm: &mut Vm) {
    vm.reg("Ljava/lang/reflect/Array;", &[
        ("newInstance(Ljava/lang/Class;I)", h!(vm, a, reflect_new(vm, a[0], vec![a[1] as i32])?)),
        ("newInstance(Ljava/lang/Class;[I)", h!(vm, a, {
            if a[1] == 0 { return Err(vm.throw("Ljava/lang/NullPointerException;", "dimensions")) }
            let dims = match vm.arr(a[1])? { Arr::I32(v) => v.clone(), _ => vec![] };
            reflect_new(vm, a[0], dims)?
        })),
        ("getLength", h!(vm, a, {
            if a[0] == 0 { return Err(vm.throw("Ljava/lang/NullPointerException;", "array")) }
            vm.arr(a[0])?.len() as u64
        })),
    ]);
}
pub fn register_text_extras(vm: &mut Vm) {
    vm.reg("Ljava/util/StringTokenizer;", &[
        ("<init>", tok_init),
        ("hasMoreTokens", h!(vm, a, tok_has(vm, a[0])?)),
        ("hasMoreElements", h!(vm, a, tok_has(vm, a[0])?)),
        ("nextToken()", h!(vm, a, tok_next(vm, a[0])?)),
        ("nextElement", h!(vm, a, tok_next(vm, a[0])?)),
        ("nextToken(Ljava/lang/String;)", h!(vm, a, {
            // re-split what is left with the new delimiters
            let l = tok_list(vm, a[0])?;
            let pos = vm.xget(a[0], "pos") as usize;
            let rest: Vec<Ref> = super::jlib::list(vm, l)?.iter().skip(pos).copied().collect();
            let mut joined = vec![];
            for r in rest { joined.push(tostring(vm, r)?); }
            let d = tostring(vm, a[1])?;
            let mut refs = vec![];
            for t in tok_split(&joined.join(" "), &d) { refs.push(vm.str(&t)?); }
            *super::jlib::list(vm, l)? = refs;
            vm.xset(a[0], "pos", 0);
            tok_next(vm, a[0])?
        })),
        ("countTokens", h!(vm, a, { let l = tok_list(vm, a[0])?; let pos = vm.xget(a[0], "pos") as usize; super::jlib::list(vm, l)?.len().saturating_sub(pos) as u64 })),
    ]);
    vm.reg("Ljava/text/MessageFormat;", &[
        ("format(Ljava/lang/String;[Ljava/lang/Object;)", h!(vm, a, { let p = tostring(vm, a[0])?; let s = message_format(vm, &p, a[1])?; vm.str(&s)? as u64 })),
        ("<init>", h!(vm, a, { vm.xset(a[0], "pattern", a[1] as u64); 0 })),
        ("format(Ljava/lang/Object;)", h!(vm, a, { let p = vm.xget(a[0], "pattern") as Ref; let p = if p != 0 { tostring(vm, p)? } else { String::new() }; let s = message_format(vm, &p, a[1])?; vm.str(&s)? as u64 })),
    ]);
    vm.reg("Ljava/lang/Integer;", &[
        ("divideUnsigned", h!(vm, a, { if a[1] == 0 { return Err(vm.throw("Ljava/lang/ArithmeticException;", "/ by zero")) } (a[0] / a[1]) as u64 })),
        ("remainderUnsigned", h!(vm, a, { if a[1] == 0 { return Err(vm.throw("Ljava/lang/ArithmeticException;", "/ by zero")) } (a[0] % a[1]) as u64 })),
        ("compareUnsigned", h!(vm, a, (a[0].cmp(&a[1]) as i32) as u32 as u64)),
        ("toUnsignedLong", h!(vm, a, a[0] as u64)),
        ("toUnsignedString(I)", h!(vm, a, vm.str(&a[0].to_string())? as u64)),
    ]);
    vm.reg("Ljava/lang/Long;", &[
        ("divideUnsigned", h!(vm, a, { let (x, y) = (w(a, 0), w(a, 2)); if y == 0 { return Err(vm.throw("Ljava/lang/ArithmeticException;", "/ by zero")) } x / y })),
        ("remainderUnsigned", h!(vm, a, { let (x, y) = (w(a, 0), w(a, 2)); if y == 0 { return Err(vm.throw("Ljava/lang/ArithmeticException;", "/ by zero")) } x % y })),
        ("compareUnsigned", h!(vm, a, (w(a, 0).cmp(&w(a, 2)) as i32) as u32 as u64)),
    ]);
}
