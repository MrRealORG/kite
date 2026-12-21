//! java.lang, java.util and java.io shims backed by host data.
use super::vm::{fatal, Arr, Ex, JMap, Native, Ref, Vm, VR};
use std::rc::Rc;

type A<'a> = &'a [u32];
fn w(a: A, i: usize) -> u64 {
    a[i] as u64 | ((*a.get(i + 1).unwrap_or(&0) as u64) << 32)
}
fn f(a: A, i: usize) -> f32 {
    f32::from_bits(a[i])
}
fn d(a: A, i: usize) -> f64 {
    f64::from_bits(w(a, i))
}
pub fn u16s(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}
pub fn jlen(s: &str) -> usize {
    if s.is_ascii() { s.len() } else { s.encode_utf16().count() }
}
pub fn jsub(s: &str, a: usize, b: usize) -> Option<String> {
    if s.is_ascii() {
        return s.get(a..b).map(|x| x.to_string());
    }
    let v = u16s(s);
    v.get(a..b).map(String::from_utf16_lossy)
}
pub fn jhash(s: &str) -> i32 {
    let mut h: i32 = 0;
    for c in s.encode_utf16() {
        h = h.wrapping_mul(31).wrapping_add(c as i32)
    }
    h
}
pub fn sarg(vm: &mut Vm, r: u32) -> VR<Rc<str>> {
    if r == 0 {
        return Err(vm.npe("String argument is null"));
    }
    match vm.s(r) {
        Some(s) => Ok(s),
        None => Ok(Rc::from(tostring(vm, r)?.as_str())),
    }
}
pub fn boxed(vm: &mut Vm, cls: &str, v: u64) -> VR<Ref> {
    let c = vm.class_named(cls)?;
    vm.alloc_n(c, Native::Prim(v))
}
pub fn prim(vm: &Vm, r: Ref) -> Option<u64> {
    match &vm.heap.get(r as usize)?.as_ref()?.n {
        Native::Prim(v) => Some(*v),
        _ => None,
    }
}
fn fmt_float(x: f64, single: bool) -> String {
    if x.is_nan() {
        return "NaN".into();
    }
    if x.is_infinite() {
        return if x > 0. { "Infinity".into() } else { "-Infinity".into() };
    }
    if x == x.trunc() && x.abs() < 1e7 {
        return format!("{:.1}", x);
    }
    let a = x.abs();
    if (1e-3..1e7).contains(&a) {
        if single { format!("{}", x as f32) } else { format!("{}", x) }
    } else {
        let s = if single { format!("{:E}", x as f32) } else { format!("{:E}", x) };
        if s.contains('.') { s } else { s.replacen('E', ".0E", 1) }
    }
}
pub fn tostring(vm: &mut Vm, r: Ref) -> VR<String> {
    if r == 0 {
        return Ok("null".into());
    }
    if let Some(s) = vm.s(r) {
        return Ok(s.to_string());
    }
    let cls = vm.class_name_of(r);
    if let Some(v) = prim(vm, r) {
        return Ok(match cls.as_str() {
            "Ljava/lang/Long;" | "Ljava/util/concurrent/atomic/AtomicLong;" => (v as i64).to_string(),
            "Ljava/lang/Float;" => fmt_float(f32::from_bits(v as u32) as f64, true),
            "Ljava/lang/Double;" => fmt_float(f64::from_bits(v), false),
            "Ljava/lang/Boolean;" | "Ljava/util/concurrent/atomic/AtomicBoolean;" => (v != 0).to_string(),
            "Ljava/lang/Character;" => char::from_u32(v as u32).unwrap_or('?').to_string(),
            _ => (v as i32).to_string(),
        });
    }
    let m = vm.guest_method(r, "toString", "()Ljava/lang/String;");
    if m.is_some() {
        let s = vm.vcall(r, "toString", "()Ljava/lang/String;", &[])? as Ref;
        return Ok(vm.st(s));
    }
    let s = obj_tostring(vm, &[r])? as Ref;
    Ok(vm.st(s))
}
pub fn hash(vm: &mut Vm, r: Ref) -> VR<i32> {
    if r == 0 {
        return Ok(0);
    }
    if let Some(s) = vm.s(r) {
        return Ok(jhash(&s));
    }
    if let Some(v) = prim(vm, r) {
        return Ok((v ^ (v >> 32)) as i32);
    }
    if vm.guest_method(r, "hashCode", "()I").is_some() {
        return Ok(vm.vcall(r, "hashCode", "()I", &[])? as i32);
    }
    if let Some(Native::List(_)) = vm.heap.get(r as usize).and_then(|o| o.as_ref()).map(|o| &o.n) {
        let items = list(vm, r)?.clone();
        let mut h = 1i32;
        for x in items {
            h = h.wrapping_mul(31).wrapping_add(hash(vm, x)?)
        }
        return Ok(h);
    }
    Ok(r as i32)
}
pub fn equals(vm: &mut Vm, a: Ref, b: Ref) -> VR<bool> {
    if a == b {
        return Ok(true);
    }
    if a == 0 || b == 0 {
        return Ok(false);
    }
    if let (Some(x), Some(y)) = (vm.s(a), vm.s(b)) {
        if matches!(vm.o(a)?.n, Native::Str(_)) && matches!(vm.o(b)?.n, Native::Str(_)) {
            return Ok(x == y);
        }
    }
    if let (Some(x), Some(y)) = (prim(vm, a), prim(vm, b)) {
        return Ok(x == y && vm.cls_of(a) == vm.cls_of(b));
    }
    if vm.guest_method(a, "equals", "(Ljava/lang/Object;)Z").is_some() {
        return Ok(vm.vcall(a, "equals", "(Ljava/lang/Object;)Z", &[b])? != 0);
    }
    let la = matches!(vm.o(a)?.n, Native::List(_));
    if la && matches!(vm.o(b)?.n, Native::List(_)) {
        let (x, y) = (list(vm, a)?.clone(), list(vm, b)?.clone());
        if x.len() != y.len() {
            return Ok(false);
        }
        for (p, q) in x.into_iter().zip(y) {
            if !equals(vm, p, q)? {
                return Ok(false);
            }
        }
        return Ok(true);
    }
    Ok(false)
}
pub fn compare(vm: &mut Vm, a: Ref, b: Ref, cmp: Ref) -> VR<i32> {
    if cmp != 0 {
        if vm.class_name_of(cmp) == "Ljava/lang/String$CaseInsensitiveComparator;" {
            let (x, y) = (vm.st(a).to_lowercase(), vm.st(b).to_lowercase());
            return Ok(x.cmp(&y) as i32);
        }
        if vm.class_name_of(cmp) == "Ljava/util/Collections$ReverseComparator;" {
            return Ok(-compare(vm, a, b, 0)?);
        }
        return Ok(vm.vcall(cmp, "compare", "(Ljava/lang/Object;Ljava/lang/Object;)I", &[a, b])? as i32);
    }
    if a == 0 || b == 0 {
        return Err(vm.npe("compare null"));
    }
    if let (Some(x), Some(y)) = (vm.s(a), vm.s(b)) {
        let (p, q) = (u16s(&x), u16s(&y));
        for (c, e) in p.iter().zip(&q) {
            if c != e {
                return Ok(*c as i32 - *e as i32);
            }
        }
        return Ok(p.len() as i32 - q.len() as i32);
    }
    if let (Some(x), Some(y)) = (prim(vm, a), prim(vm, b)) {
        let cls = vm.class_name_of(a);
        return Ok(match cls.as_str() {
            "Ljava/lang/Long;" => (x as i64).cmp(&(y as i64)) as i32,
            "Ljava/lang/Float;" => f32::from_bits(x as u32).partial_cmp(&f32::from_bits(y as u32)).map_or(0, |o| o as i32),
            "Ljava/lang/Double;" => f64::from_bits(x).partial_cmp(&f64::from_bits(y)).map_or(0, |o| o as i32),
            _ => (x as i32).cmp(&(y as i32)) as i32,
        });
    }
    if vm.class_name_of(a).is_empty() {
        return fatal("compare");
    }
    let ord = vm.xget(a, "ordinal");
    if vm.guest_method(a, "compareTo", "(Ljava/lang/Object;)I").is_none() && vm.instance_of(a, vm.by_name.get(&vm.syms.find("Ljava/lang/Enum;").unwrap_or(0)).copied().unwrap_or(u32::MAX)) {
        return Ok(ord as i32 - vm.xget(b, "ordinal") as i32);
    }
    Ok(vm.vcall(a, "compareTo", "(Ljava/lang/Object;)I", &[b])? as i32)
}
pub fn sort(vm: &mut Vm, v: &mut [Ref], cmp: Ref) -> VR<()> {
    // insertion-merge sort that tolerates guest comparators throwing
    let n = v.len();
    if n < 2 {
        return Ok(());
    }
    let mut buf = v.to_vec();
    let mut width = 1;
    let mut src = v.to_vec();
    while width < n {
        let mut i = 0;
        while i < n {
            let (mid, end) = ((i + width).min(n), (i + 2 * width).min(n));
            let (mut l, mut r, mut k) = (i, mid, i);
            while l < mid && r < end {
                if compare(vm, src[l], src[r], cmp)? <= 0 {
                    buf[k] = src[l];
                    l += 1
                } else {
                    buf[k] = src[r];
                    r += 1
                }
                k += 1
            }
            while l < mid {
                buf[k] = src[l];
                l += 1;
                k += 1
            }
            while r < end {
                buf[k] = src[r];
                r += 1;
                k += 1
            }
            i += 2 * width
        }
        std::mem::swap(&mut src, &mut buf);
        width *= 2
    }
    v.copy_from_slice(&src);
    Ok(())
}
pub fn list(vm: &mut Vm, r: Ref) -> VR<&mut Vec<Ref>> {
    if r == 0 {
        return Err(vm.npe("collection is null"));
    }
    let o = vm.om(r)?;
    if matches!(o.n, Native::None) {
        o.n = Native::List(vec![]);
    }
    if !matches!(o.n, Native::List(_)) {
        let c = vm.class_name_of(r);
        let at = vm.th.frames.last().map(|f| { let mi = &vm.methods[f.mid as usize]; format!("{}.{}", vm.cname(mi.cls), vm.name(mi.name)) }).unwrap_or_default();
        return fatal(format!("Expected a list, got {c} (in {at}, calling {})", vm.name(vm.cur.1)));
    }
    match &mut vm.om(r)?.n {
        Native::List(v) => Ok(v),
        _ => fatal("Expected a list"),
    }
}
pub fn jmap(vm: &mut Vm, r: Ref) -> VR<&mut JMap> {
    if r == 0 {
        return Err(vm.npe("map is null"));
    }
    let o = vm.om(r)?;
    if matches!(o.n, Native::None) {
        o.n = Native::Map(Default::default());
    }
    if !matches!(o.n, Native::Map(_)) {
        let c = vm.class_name_of(r);
        let at = vm.th.frames.last().map(|f| { let mi = &vm.methods[f.mid as usize]; format!("{}.{}", vm.cname(mi.cls), vm.name(mi.name)) }).unwrap_or_default();
        return fatal(format!("Expected a map, got {c} (in {at}, calling {})", vm.name(vm.cur.1)));
    }
    match &mut vm.om(r)?.n {
        Native::Map(m) => Ok(m),
        _ => fatal("Expected a map"),
    }
}
pub fn map_find(vm: &mut Vm, m: Ref, k: Ref) -> VR<Option<usize>> {
    let sorted = jmap(vm, m)?.sorted;
    if sorted {
        let cmp = jmap(vm, m)?.comparator;
        let keys: Vec<(usize, Ref)> = jmap(vm, m)?.entries.iter().enumerate().filter_map(|(i, e)| e.map(|e| (i, e.0))).collect();
        for (i, x) in keys {
            if compare(vm, x, k, cmp)? == 0 {
                return Ok(Some(i));
            }
        }
        return Ok(None);
    }
    let h = hash(vm, k)?;
    let cands = jmap(vm, m)?.buckets.get(&h).cloned().unwrap_or_default();
    for i in cands {
        let Some((x, _)) = jmap(vm, m)?.entries.get(i).copied().flatten() else { continue };
        if x == k || equals(vm, k, x)? {
            return Ok(Some(i));
        }
    }
    Ok(None)
}
pub fn map_put(vm: &mut Vm, m: Ref, k: Ref, v: Ref) -> VR<Ref> {
    if let Some(i) = map_find(vm, m, k)? {
        let e = jmap(vm, m)?.entries[i].as_mut().unwrap();
        return Ok(std::mem::replace(&mut e.1, v));
    }
    let h = if jmap(vm, m)?.sorted { 0 } else { hash(vm, k)? };
    let mm = jmap(vm, m)?;
    if mm.sorted {
        // keep insertion order sorted by key
        let cmp = mm.comparator;
        let keys: Vec<(usize, Ref)> = mm.entries.iter().enumerate().filter_map(|(i, e)| e.map(|e| (i, e.0))).collect();
        let mut pos = None;
        for (i, x) in keys {
            if compare(vm, k, x, cmp)? < 0 {
                pos = Some(i);
                break;
            }
        }
        let mm = jmap(vm, m)?;
        match pos {
            Some(p) => mm.entries.insert(p, Some((k, v))),
            None => mm.entries.push(Some((k, v))),
        }
        mm.len += 1;
        return Ok(0);
    }
    if mm.entries.len() > 64 && mm.entries.len() > mm.len * 2 {
        compact(mm);
    }
    let i = mm.entries.len();
    mm.entries.push(Some((k, v)));
    mm.buckets.entry(h).or_default().push(i);
    mm.len += 1;
    Ok(0)
}
fn compact(mm: &mut JMap) {
    let old = std::mem::take(&mut mm.entries);
    let mut remap = std::collections::HashMap::new();
    for (i, e) in old.into_iter().enumerate() {
        if let Some(e) = e {
            remap.insert(i, mm.entries.len());
            mm.entries.push(Some(e));
        }
    }
    for v in mm.buckets.values_mut() {
        v.retain_mut(|i| match remap.get(i) {
            Some(n) => {
                *i = *n;
                true
            }
            None => false,
        })
    }
    mm.buckets.retain(|_, v| !v.is_empty());
}
pub fn map_remove(vm: &mut Vm, m: Ref, k: Ref) -> VR<Option<Ref>> {
    let Some(i) = map_find(vm, m, k)? else { return Ok(None) };
    let mm = jmap(vm, m)?;
    let e = mm.entries[i].take();
    mm.len -= 1;
    if mm.sorted {
        mm.entries.remove(i);
    } else {
        for v in mm.buckets.values_mut() {
            v.retain(|x| *x != i)
        }
    }
    Ok(e.map(|e| e.1))
}
pub fn map_items(vm: &mut Vm, m: Ref) -> VR<Vec<(Ref, Ref)>> {
    Ok(jmap(vm, m)?.entries.iter().flatten().copied().collect())
}
pub fn iterator(vm: &mut Vm, items: Vec<Ref>, src: Ref) -> VR<Ref> {
    let c = vm.class_named("Ljava/util/Iterator;")?;
    let c2 = vm.class_named("Lkite/Iter;")?;
    let _ = c;
    vm.classes[c2 as usize].ifaces = vec![c, vm.class_named("Ljava/util/ListIterator;")?, vm.class_named("Ljava/util/Enumeration;")?];
    vm.alloc_n(c2, Native::Iter(items, 0, src))
}
fn is_set(vm: &Vm, r: Ref) -> bool {
    let c = vm.class_name_of(r);
    c.contains("Set;") || vm.xget(r, "__set") != 0
}
/// Items of any iterable: lists, sets, map views, arrays, or guest iterables.
pub fn items(vm: &mut Vm, r: Ref) -> VR<Vec<Ref>> {
    if r == 0 {
        return Err(vm.npe("iterate null"));
    }
    let view = vm.xget(r, "__view");
    if view != 0 {
        let m = vm.xget(r, "__map") as Ref;
        let all = map_items(vm, m)?;
        return match view {
            1 => Ok(all.iter().map(|e| e.0).collect()),
            2 => Ok(all.iter().map(|e| e.1).collect()),
            _ => {
                let mut out = vec![];
                for (k, v) in all {
                    out.push(entry(vm, k, v, m)?)
                }
                Ok(out)
            }
        };
    }
    match &vm.o(r)?.n {
        Native::List(v) => return Ok(v.clone()),
        Native::Map(_) => {
            return Ok(map_items(vm, r)?.iter().map(|e| e.0).collect());
        }
        Native::Arr(Arr::Ref(v)) => return Ok(v.clone()),
        _ => (),
    }
    if vm.guest_method(r, "iterator", "()Ljava/util/Iterator;").is_some() {
        let it = vm.vcall(r, "iterator", "()Ljava/util/Iterator;", &[])? as Ref;
        let mut out = vec![];
        for _ in 0..1_000_000 {
            if vm.vcall(it, "hasNext", "()Z", &[])? == 0 {
                break;
            }
            out.push(vm.vcall(it, "next", "()Ljava/lang/Object;", &[])? as Ref)
        }
        return Ok(out);
    }
    Ok(list(vm, r)?.clone())
}
fn entry(vm: &mut Vm, k: Ref, v: Ref, m: Ref) -> VR<Ref> {
    let e = vm.alloc("Ljava/util/AbstractMap$SimpleEntry;")?;
    vm.xset(e, "k", k as u64);
    vm.xset(e, "v", v as u64);
    vm.xset(e, "m", m as u64);
    Ok(e)
}
fn view(vm: &mut Vm, m: Ref, kind: u64, cls: &str) -> VR<Ref> {
    let r = vm.alloc(cls)?;
    vm.xset(r, "__view", kind);
    vm.xset(r, "__map", m as u64);
    Ok(r)
}

macro_rules! h {
    ($vm:ident, $a:ident, $body:expr) => {{
        #[allow(unused_variables, unreachable_code)]
        fn __f($vm: &mut Vm, $a: &[u32]) -> VR<u64> {
            #[allow(unused_imports)]
            use super::jlib::*;
            Ok($body)
        }
        __f as super::vm::HostFn
    }};
}
pub(crate) use h;

fn obj_tostring(vm: &mut Vm, a: A) -> VR<u64> {
    let c = vm.class_name_of(a[0]);
    let n = c.trim_start_matches('L').trim_end_matches(';').replace('/', ".");
    let hc = hash(vm, a[0])?;
    Ok(vm.str(&format!("{n}@{:x}", hc))? as u64)
}
fn sfmt(vm: &mut Vm, fmt: &str, args: &[Ref]) -> VR<String> {
    let mut out = String::new();
    let mut it = fmt.chars().peekable();
    let mut ai = 0;
    while let Some(c) = it.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        let mut spec = String::new();
        while let Some(&n) = it.peek() {
            spec.push(n);
            it.next();
            if n.is_ascii_alphabetic() || n == '%' {
                break;
            }
        }
        let conv = spec.chars().last().unwrap_or('s');
        let flags = &spec[..spec.len().saturating_sub(1)];
        let (flags, explicit) = match flags.find('$') {
            Some(p) => (&flags[p + 1..], flags[..p].parse::<usize>().ok()),
            None => (flags, None),
        };
        if conv == '%' {
            out.push('%');
            continue;
        }
        if conv == 'n' {
            out.push('\n');
            continue;
        }
        let idx = explicit.map(|e| e - 1).unwrap_or_else(|| {
            ai += 1;
            ai - 1
        });
        let arg = args.get(idx).copied().unwrap_or(0);
        let zero = flags.starts_with('0') || flags.contains(",0");
        let comma = flags.contains(',');
        let left = flags.contains('-');
        let plus = flags.contains('+');
        let digits: String = flags.chars().skip_while(|c| !c.is_ascii_digit() || *c == '0').take_while(|c| c.is_ascii_digit()).collect();
        let (width, prec) = match flags.split_once('.') {
            Some((a, b)) => (a.trim_start_matches(['-', '0', ',', '+', ' ']).parse::<usize>().ok(), b.parse::<usize>().ok()),
            None => (digits.parse::<usize>().ok(), None),
        };
        let mut s = match conv {
            'd' | 'x' | 'X' | 'o' | 'c' => {
                let v = prim(vm, arg).unwrap_or(0);
                let long = vm.class_name_of(arg) == "Ljava/lang/Long;";
                let n = if long { v as i64 } else { v as i32 as i64 };
                match conv {
                    'x' => if long { format!("{:x}", n) } else { format!("{:x}", n as i32) },
                    'X' => if long { format!("{:X}", n) } else { format!("{:X}", n as i32) },
                    'o' => format!("{:o}", n),
                    'c' => char::from_u32(v as u32).unwrap_or('?').to_string(),
                    _ => {
                        let mut t = n.abs().to_string();
                        if comma {
                            let b: Vec<char> = t.chars().collect();
                            t = b.rchunks(3).rev().map(|c| c.iter().collect::<String>()).collect::<Vec<_>>().join(",");
                        }
                        if n < 0 { format!("-{t}") } else if plus { format!("+{t}") } else { t }
                    }
                }
            }
            'f' | 'e' | 'g' => {
                let v = prim(vm, arg).unwrap_or(0);
                let x = if vm.class_name_of(arg) == "Ljava/lang/Float;" { f32::from_bits(v as u32) as f64 } else { f64::from_bits(v) };
                let p = prec.unwrap_or(6);
                if conv == 'e' { format!("{:.*e}", p, x) } else { format!("{:.*}", p, x) }
            }
            'b' => (arg != 0 && prim(vm, arg).unwrap_or(1) != 0).to_string(),
            _ => {
                let t = tostring(vm, arg)?;
                match prec {
                    Some(p) => t.chars().take(p).collect(),
                    None => t,
                }
            }
        };
        if conv == 'S' {
            s = s.to_uppercase()
        }
        if let Some(wd) = width {
            let n = s.chars().count();
            if n < wd {
                let pad = wd - n;
                if left {
                    s += &" ".repeat(pad)
                } else if zero && conv != 's' {
                    let (sign, rest) = if s.starts_with('-') { ("-", &s[1..]) } else { ("", &s[..]) };
                    s = format!("{sign}{}{rest}", "0".repeat(pad))
                } else {
                    s = format!("{}{s}", " ".repeat(pad))
                }
            }
        }
        out += &s;
        if out.len() > 1 << 20 {
            return fatal("Formatted string too long");
        }
    }
    Ok(out)
}
pub fn format(vm: &mut Vm, fmt: Ref, arr: Ref) -> VR<Ref> {
    let f = sarg(vm, fmt)?;
    let args = if arr == 0 { vec![] } else { match vm.arr(arr)? { Arr::Ref(v) => v.clone(), _ => vec![] } };
    let s = sfmt(vm, &f, &args)?;
    vm.str(&s)
}
fn parse_int(vm: &mut Vm, s: &str, radix: u32) -> VR<i64> {
    let t = s.trim_start_matches('+');
    i64::from_str_radix(t, radix).map_err(|_| vm.throw("Ljava/lang/NumberFormatException;", &format!("For input string: \"{s}\"")))
}
fn cs(vm: &mut Vm, r: Ref) -> VR<String> {
    if r == 0 {
        return Ok("null".into());
    }
    tostring(vm, r)
}
fn arraycopy(vm: &mut Vm, a: A) -> VR<u64> {
    let (src, sp, dst, dp, n) = (a[0], a[1] as i32, a[2], a[3] as i32, a[4] as i32);
    if src == 0 || dst == 0 {
        return Err(vm.npe("arraycopy"));
    }
    let (sl, dl) = (vm.arr(src)?.len() as i32, vm.arr(dst)?.len() as i32);
    if sp < 0 || dp < 0 || n < 0 || sp + n > sl || dp + n > dl {
        return Err(vm.throw("Ljava/lang/ArrayIndexOutOfBoundsException;", "arraycopy"));
    }
    let vals: Vec<u64> = {
        let s = vm.arr(src)?;
        (sp..sp + n).map(|i| s.get(i as usize).unwrap_or(0)).collect()
    };
    let dd = vm.arr_mut(dst)?;
    for (i, v) in vals.into_iter().enumerate() {
        dd.set(dp as usize + i, v);
    }
    Ok(0)
}
fn sb_append(vm: &mut Vm, r: Ref, s: &str) -> VR<u64> {
    match &mut vm.om(r)?.n {
        Native::Sb(b) => {
            if b.len() + s.len() > 16 << 20 {
                return fatal("StringBuilder exceeds 16 MB");
            }
            b.push_str(s)
        }
        n => *n = Native::Sb(s.to_string()),
    }
    Ok(r as u64)
}
fn sb(vm: &mut Vm, r: Ref) -> VR<&mut String> {
    let o = vm.om(r)?;
    if !matches!(o.n, Native::Sb(_)) {
        o.n = Native::Sb(String::new())
    }
    match &mut o.n {
        Native::Sb(b) => Ok(b),
        _ => unreachable!(),
    }
}
fn char_at(vm: &mut Vm, s: &str, i: i32) -> VR<u64> {
    if s.is_ascii() {
        return match s.as_bytes().get(i as usize) {
            Some(c) if i >= 0 => Ok(*c as u64),
            _ => Err(vm.throw("Ljava/lang/StringIndexOutOfBoundsException;", &format!("index={i} length={}", s.len()))),
        };
    }
    let v = u16s(s);
    match v.get(i as usize) {
        Some(c) if i >= 0 => Ok(*c as u64),
        _ => Err(vm.throw("Ljava/lang/StringIndexOutOfBoundsException;", &format!("index={i}"))),
    }
}
fn index_of(s: &str, part: &str, from: i32) -> i32 {
    let v = u16s(s);
    let p = u16s(part);
    let from = from.max(0) as usize;
    if p.is_empty() {
        return from.min(v.len()) as i32;
    }
    if v.len() < p.len() {
        return -1;
    }
    (from..=v.len() - p.len()).find(|&i| v[i..i + p.len()] == p[..]).map_or(-1, |i| i as i32)
}
fn last_index_of(s: &str, part: &str, from: i32) -> i32 {
    let v = u16s(s);
    let p = u16s(part);
    if v.len() < p.len() {
        return -1;
    }
    let top = (from.max(-1) as i64).min((v.len() - p.len()) as i64);
    let mut i = top;
    while i >= 0 {
        if v[i as usize..i as usize + p.len()] == p[..] {
            return i as i32;
        }
        i -= 1
    }
    -1
}
fn ch(c: u32) -> String {
    char::from_u32(c).map(|c| c.to_string()).unwrap_or_else(|| String::from_utf16_lossy(&[c as u16]))
}
fn str_arr(vm: &mut Vm, v: Vec<String>) -> VR<Ref> {
    let mut rs = vec![];
    for s in v {
        rs.push(vm.str(&s)?)
    }
    vm.ref_array("[Ljava/lang/String;", rs)
}
pub fn regex_split(s: &str, re: &str, limit: i32) -> Vec<String> {
    let mut parts: Vec<String> = match re {
        "\\s+" | " +" | "\\s" => s.split(|c: char| c.is_whitespace()).filter(|x| re == "\\s" || !x.is_empty()).map(String::from).collect(),
        _ => {
            let lit = re.replace("\\.", ".").replace("\\|", "|").replace("\\$", "$").replace("\\+", "+").replace("\\*", "*").replace("\\?", "?").replace("\\\\", "\\");
            if re.len() > 1 && re.starts_with('[') && re.ends_with(']') {
                let set: Vec<char> = re[1..re.len() - 1].chars().filter(|c| *c != '\\').collect();
                s.split(|c| set.contains(&c)).map(String::from).collect()
            } else if limit > 0 {
                s.splitn(limit as usize, lit.as_str()).map(String::from).collect()
            } else if lit.is_empty() {
                s.chars().map(|c| c.to_string()).collect()
            } else {
                s.split(lit.as_str()).map(String::from).collect()
            }
        }
    };
    if s.is_empty() {
        return vec![String::new()];
    }
    if limit == 0 {
        while parts.last().is_some_and(|x| x.is_empty()) {
            parts.pop();
        }
    }
    parts
}
fn now_ms(vm: &Vm) -> i64 {
    let _ = vm;
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}
fn rnd_next(vm: &mut Vm, r: Ref, bits: u32) -> u64 {
    let mut seed = vm.xget(r, "seed");
    if vm.xget(r, "seeded") == 0 {
        seed = (now_ms(vm) as u64 ^ 0x5DEECE66D ^ (r as u64).wrapping_mul(0x9E3779B97F4A7C15)) & ((1 << 48) - 1);
        vm.xset(r, "seeded", 1);
    }
    seed = (seed.wrapping_mul(0x5DEECE66D).wrapping_add(0xB)) & ((1 << 48) - 1);
    vm.xset(r, "seed", seed);
    (seed >> (48 - bits)) as u32 as i32 as i64 as u64
}
fn rnd_int(vm: &mut Vm, r: Ref, bound: i32) -> VR<u64> {
    if bound <= 0 {
        return Err(vm.throw("Ljava/lang/IllegalArgumentException;", "bound must be positive"));
    }
    if bound & -bound == bound {
        return Ok((((bound as i64) * (rnd_next(vm, r, 31) as i64)) >> 31) as u64);
    }
    loop {
        let bits = rnd_next(vm, r, 31) as i32;
        let val = bits % bound;
        if bits.wrapping_sub(val).wrapping_add(bound - 1) >= 0 {
            return Ok(val as u32 as u64);
        }
    }
}
fn rnd_double(vm: &mut Vm, r: Ref) -> u64 {
    let hi = rnd_next(vm, r, 26) as u32 as u64;
    let lo = rnd_next(vm, r, 27) as u32 as u64;
    (((hi << 27) + lo) as f64 * (1.0 / (1u64 << 53) as f64)).to_bits()
}
fn global_rnd(vm: &mut Vm) -> VR<Ref> {
    let r = vm.xget(0, "") as Ref;
    let _ = r;
    let k = vm.class_named("Ljava/util/Random;")?;
    let s = vm.sym("__global");
    if let Some(v) = vm.classes[k as usize].statics.get(&s) {
        return Ok(*v as Ref);
    }
    let r = vm.alloc("Ljava/util/Random;")?;
    vm.classes[k as usize].statics.insert(s, r as u64);
    Ok(r)
}
fn throwable_init(vm: &mut Vm, a: A) -> VR<u64> {
    if a.len() > 1 {
        let s = a[1];
        if s != 0 && vm.s(s).is_some() {
            vm.xset(a[0], "message", s as u64);
            if a.len() > 2 {
                vm.xset(a[0], "cause", a[2] as u64);
            }
        } else if s != 0 {
            vm.xset(a[0], "cause", s as u64);
            let t = tostring(vm, s)?;
            let m = vm.str(&t)?;
            vm.xset(a[0], "message", m as u64);
        }
    }
    Ok(0)
}
fn class_of(vm: &mut Vm, r: Ref) -> VR<u64> {
    let c = vm.cls_of(r).ok_or("null")?;
    Ok(vm.class_obj(c)? as u64)
}
pub fn class_cid(vm: &mut Vm, r: Ref) -> VR<u32> {
    match vm.o(r)?.n {
        Native::Class(c) => Ok(c),
        _ => fatal("Expected java.lang.Class"),
    }
}
fn java_name(n: &str) -> String {
    if n.starts_with('[') {
        return n.replace('/', ".");
    }
    match n {
        "I" => "int".into(),
        "J" => "long".into(),
        "Z" => "boolean".into(),
        "F" => "float".into(),
        "D" => "double".into(),
        "V" => "void".into(),
        _ => n.trim_start_matches('L').trim_end_matches(';').replace('/', "."),
    }
}
pub fn enum_values(vm: &mut Vm, c: u32) -> VR<Vec<Ref>> {
    let n = vm.cname(c).to_string();
    let r = vm.scall(&n, "values", &format!("()[{n}"), &[])? as Ref;
    if r == 0 {
        return Ok(vec![]);
    }
    Ok(match vm.arr(r)? {
        Arr::Ref(v) => v.clone(),
        _ => vec![],
    })
}
fn deep_tostring_arr(vm: &mut Vm, r: Ref) -> VR<String> {
    if r == 0 {
        return Ok("null".into());
    }
    let cls = vm.class_name_of(r);
    let n = vm.arr(r)?.len();
    let mut parts = vec![];
    for i in 0..n {
        let v = vm.arr(r)?.get(i).unwrap_or(0);
        parts.push(match &cls[1..2] {
            "I" | "S" | "B" => (v as i32).to_string(),
            "J" => (v as i64).to_string(),
            "Z" => (v != 0).to_string(),
            "C" => ch(v as u32),
            "F" => fmt_float(f32::from_bits(v as u32) as f64, true),
            "D" => fmt_float(f64::from_bits(v), false),
            _ => tostring(vm, v as Ref)?,
        })
    }
    Ok(format!("[{}]", parts.join(", ")))
}
fn coll_add(vm: &mut Vm, r: Ref, x: Ref) -> VR<bool> {
    if is_set(vm, r) || matches!(vm.o(r)?.n, Native::Map(_)) {
        if map_find(vm, r, x)?.is_some() {
            return Ok(false);
        }
        map_put(vm, r, x, x)?;
        return Ok(true);
    }
    let pq = vm.class_name_of(r) == "Ljava/util/PriorityQueue;";
    list(vm, r)?.push(x);
    if pq {
        let cmp = vm.xget(r, "cmp") as Ref;
        let mut v = list(vm, r)?.clone();
        sort(vm, &mut v, cmp)?;
        *list(vm, r)? = v;
    }
    Ok(true)
}
fn coll_items(vm: &mut Vm, r: Ref) -> VR<Vec<Ref>> {
    if is_set(vm, r) && matches!(vm.o(r)?.n, Native::Map(_)) {
        return Ok(map_items(vm, r)?.iter().map(|e| e.0).collect());
    }
    items(vm, r)
}
fn coll_size(vm: &mut Vm, r: Ref) -> VR<usize> {
    if vm.xget(r, "__view") != 0 {
        let m = vm.xget(r, "__map") as Ref;
        return Ok(jmap(vm, m)?.len);
    }
    Ok(match &vm.o(r)?.n {
        Native::Map(m) => m.len,
        Native::List(v) => v.len(),
        _ => items(vm, r)?.len(),
    })
}
fn coll_remove(vm: &mut Vm, r: Ref, x: Ref) -> VR<bool> {
    if matches!(vm.o(r)?.n, Native::Map(_)) {
        return Ok(map_remove(vm, r, x)?.is_some());
    }
    let v = list(vm, r)?.clone();
    for (i, e) in v.iter().enumerate() {
        if equals(vm, x, *e)? {
            list(vm, r)?.remove(i);
            return Ok(true);
        }
    }
    Ok(false)
}
fn idx(vm: &mut Vm, i: u32, n: usize) -> VR<usize> {
    let i = i as i32;
    if i < 0 || i as usize >= n {
        return Err(vm.throw("Ljava/lang/IndexOutOfBoundsException;", &format!("Index: {i}, Size: {n}")));
    }
    Ok(i as usize)
}
fn empty_err(vm: &mut Vm) -> Ex {
    vm.throw("Ljava/util/NoSuchElementException;", "")
}

pub fn register(vm: &mut Vm) {
    vm.reg("Ljava/lang/Object;", &[
        ("<init>", h!(vm, a, 0)),
        ("hashCode", h!(vm, a, (a[0] as i32) as u32 as u64)),
        ("equals", h!(vm, a, (a[0] == a[1]) as u64)),
        ("toString", obj_tostring),
        ("getClass", h!(vm, a, class_of(vm, a[0])?)),
        ("notify", h!(vm, a, { vm.notify(a[0], false); 0 })),
        ("notifyAll", h!(vm, a, { vm.notify(a[0], true); 0 })),
        ("wait()", h!(vm, a, { vm.wait(a[0], 0); 0 })),
        ("wait(J)", h!(vm, a, { vm.wait(a[0], w(a, 1).max(1)); 0 })),
        ("clone", h!(vm, a, {
            let o = vm.o(a[0])?;
            let (cls, fields, x) = (o.cls, o.f.clone(), o.x.clone());
            let n = match &o.n {
                Native::Arr(arr) => Native::Arr(match arr {
                    Arr::I8(v) => Arr::I8(v.clone()),
                    Arr::U16(v) => Arr::U16(v.clone()),
                    Arr::I16(v) => Arr::I16(v.clone()),
                    Arr::I32(v) => Arr::I32(v.clone()),
                    Arr::I64(v) => Arr::I64(v.clone()),
                    Arr::Ref(v) => Arr::Ref(v.clone()),
                }),
                Native::List(v) => Native::List(v.clone()),
                Native::Prim(p) => Native::Prim(*p),
                Native::Str(s) => Native::Str(s.clone()),
                Native::Sb(s) => Native::Sb(s.clone()),
                Native::Map(m) => Native::Map(Box::new(JMap { buckets: m.buckets.clone(), entries: m.entries.clone(), len: m.len, sorted: m.sorted, comparator: m.comparator })),
                _ => Native::None,
            };
            let r = vm.alloc_n(cls, n)?;
            let o = vm.om(r)?;
            o.f = fields;
            o.x = x;
            r as u64
        })),
        ("finalize", h!(vm, a, 0)),
    ]);
    // ---- String ----
    vm.reg("Ljava/lang/String;", &[
        ("<init>()", h!(vm, a, { vm.om(a[0])?.n = Native::Str(Rc::from("")); 0 })),
        ("<init>(Ljava/lang/String;)", h!(vm, a, { let s = sarg(vm, a[1])?; vm.om(a[0])?.n = Native::Str(s); 0 })),
        ("<init>(Ljava/lang/StringBuilder;)", h!(vm, a, { let s = sarg(vm, a[1])?; vm.om(a[0])?.n = Native::Str(s); 0 })),
        ("<init>(Ljava/lang/StringBuffer;)", h!(vm, a, { let s = sarg(vm, a[1])?; vm.om(a[0])?.n = Native::Str(s); 0 })),
        ("<init>([C)", h!(vm, a, {
            let s = match vm.arr(a[1])? { Arr::U16(v) => String::from_utf16_lossy(v), _ => String::new() };
            vm.om(a[0])?.n = Native::Str(Rc::from(s.as_str())); 0
        })),
        ("<init>([CII)", h!(vm, a, {
            let s = match vm.arr(a[1])? { Arr::U16(v) => String::from_utf16_lossy(v.get(a[2] as usize..(a[2] + a[3]) as usize).unwrap_or(&[])), _ => String::new() };
            vm.om(a[0])?.n = Native::Str(Rc::from(s.as_str())); 0
        })),
        ("<init>([B)", h!(vm, a, { let b = bytes_of(vm, a[1])?; vm.om(a[0])?.n = Native::Str(Rc::from(String::from_utf8_lossy(&b).as_ref())); 0 })),
        ("<init>([BLjava/lang/String;)", h!(vm, a, { let b = bytes_of(vm, a[1])?; vm.om(a[0])?.n = Native::Str(Rc::from(String::from_utf8_lossy(&b).as_ref())); 0 })),
        ("<init>([BLjava/nio/charset/Charset;)", h!(vm, a, { let b = bytes_of(vm, a[1])?; vm.om(a[0])?.n = Native::Str(Rc::from(String::from_utf8_lossy(&b).as_ref())); 0 })),
        ("<init>([BII)", h!(vm, a, { let b = bytes_of(vm, a[1])?; let s = String::from_utf8_lossy(b.get(a[2] as usize..(a[2] + a[3]) as usize).unwrap_or(&[])).to_string(); vm.om(a[0])?.n = Native::Str(Rc::from(s.as_str())); 0 })),
        ("<init>([BIILjava/lang/String;)", h!(vm, a, { let b = bytes_of(vm, a[1])?; let s = String::from_utf8_lossy(b.get(a[2] as usize..(a[2] + a[3]) as usize).unwrap_or(&[])).to_string(); vm.om(a[0])?.n = Native::Str(Rc::from(s.as_str())); 0 })),
        ("length", h!(vm, a, jlen(&sarg(vm, a[0])?) as u64)),
        ("isEmpty", h!(vm, a, sarg(vm, a[0])?.is_empty() as u64)),
        ("charAt", h!(vm, a, { let s = sarg(vm, a[0])?; char_at(vm, &s, a[1] as i32)? })),
        ("codePointAt", h!(vm, a, { let s = sarg(vm, a[0])?; char_at(vm, &s, a[1] as i32)? })),
        ("equals", h!(vm, a, (a[1] != 0 && vm.s(a[1]).is_some() && matches!(vm.o(a[1])?.n, Native::Str(_)) && sarg(vm, a[0])? == sarg(vm, a[1])?) as u64)),
        ("equalsIgnoreCase", h!(vm, a, (a[1] != 0 && sarg(vm, a[0])?.to_lowercase() == sarg(vm, a[1])?.to_lowercase()) as u64)),
        ("contentEquals", h!(vm, a, (sarg(vm, a[0])? == sarg(vm, a[1])?) as u64)),
        ("hashCode", h!(vm, a, jhash(&sarg(vm, a[0])?) as u32 as u64)),
        ("toString", h!(vm, a, a[0] as u64)),
        ("intern", h!(vm, a, { let s = sarg(vm, a[0])?; vm.intern(&s)? as u64 })),
        ("compareTo", h!(vm, a, compare(vm, a[0], a[1], 0)? as u32 as u64)),
        ("compareToIgnoreCase", h!(vm, a, { let (x, y) = (sarg(vm, a[0])?.to_lowercase(), sarg(vm, a[1])?.to_lowercase()); let (x, y) = (vm.str(&x)?, vm.str(&y)?); compare(vm, x, y, 0)? as u32 as u64 })),
        ("concat", h!(vm, a, { let s = format!("{}{}", sarg(vm, a[0])?, sarg(vm, a[1])?); vm.str(&s)? as u64 })),
        ("substring(I)", h!(vm, a, {
            let s = sarg(vm, a[0])?;
            let n = jlen(&s);
            if a[1] as i32 <= 0 { a[0] as u64 } else {
                match jsub(&s, a[1] as usize, n) { Some(t) if (a[1] as usize) <= n => vm.str(&t)? as u64, _ => return Err(vm.throw("Ljava/lang/StringIndexOutOfBoundsException;", &format!("begin {}, length {n}", a[1] as i32))) }
            }
        })),
        ("substring(II)", h!(vm, a, {
            let s = sarg(vm, a[0])?;
            let (b, e) = (a[1] as i32, a[2] as i32);
            match (b >= 0 && e >= b).then(|| jsub(&s, b as usize, e as usize)).flatten() { Some(t) => vm.str(&t)? as u64, None => return Err(vm.throw("Ljava/lang/StringIndexOutOfBoundsException;", &format!("begin {b}, end {e}, length {}", jlen(&s)))) }
        })),
        ("subSequence", h!(vm, a, {
            let s = sarg(vm, a[0])?;
            match jsub(&s, a[1] as usize, a[2] as usize) { Some(t) => vm.str(&t)? as u64, None => return Err(vm.throw("Ljava/lang/StringIndexOutOfBoundsException;", "subSequence")) }
        })),
        ("indexOf(I)", h!(vm, a, { let s = sarg(vm, a[0])?; index_of(&s, &ch(a[1]), 0) as u32 as u64 })),
        ("indexOf(II)", h!(vm, a, { let s = sarg(vm, a[0])?; index_of(&s, &ch(a[1]), a[2] as i32) as u32 as u64 })),
        ("indexOf(Ljava/lang/String;)", h!(vm, a, { let (s, p) = (sarg(vm, a[0])?, sarg(vm, a[1])?); index_of(&s, &p, 0) as u32 as u64 })),
        ("indexOf(Ljava/lang/String;I)", h!(vm, a, { let (s, p) = (sarg(vm, a[0])?, sarg(vm, a[1])?); index_of(&s, &p, a[2] as i32) as u32 as u64 })),
        ("lastIndexOf(I)", h!(vm, a, { let s = sarg(vm, a[0])?; last_index_of(&s, &ch(a[1]), i32::MAX) as u32 as u64 })),
        ("lastIndexOf(II)", h!(vm, a, { let s = sarg(vm, a[0])?; last_index_of(&s, &ch(a[1]), a[2] as i32) as u32 as u64 })),
        ("lastIndexOf(Ljava/lang/String;)", h!(vm, a, { let (s, p) = (sarg(vm, a[0])?, sarg(vm, a[1])?); last_index_of(&s, &p, i32::MAX) as u32 as u64 })),
        ("lastIndexOf(Ljava/lang/String;I)", h!(vm, a, { let (s, p) = (sarg(vm, a[0])?, sarg(vm, a[1])?); last_index_of(&s, &p, a[2] as i32) as u32 as u64 })),
        ("contains", h!(vm, a, { let (s, p) = (sarg(vm, a[0])?, sarg(vm, a[1])?); s.contains(&*p) as u64 })),
        ("startsWith(Ljava/lang/String;)", h!(vm, a, { let (s, p) = (sarg(vm, a[0])?, sarg(vm, a[1])?); s.starts_with(&*p) as u64 })),
        ("startsWith(Ljava/lang/String;I)", h!(vm, a, { let (s, p) = (sarg(vm, a[0])?, sarg(vm, a[1])?); u16s(&s).get(a[2] as usize..).is_some_and(|t| t.starts_with(&u16s(&p))) as u64 })),
        ("endsWith", h!(vm, a, { let (s, p) = (sarg(vm, a[0])?, sarg(vm, a[1])?); s.ends_with(&*p) as u64 })),
        ("toLowerCase", h!(vm, a, { let s = sarg(vm, a[0])?.to_lowercase(); vm.str(&s)? as u64 })),
        ("toUpperCase", h!(vm, a, { let s = sarg(vm, a[0])?.to_uppercase(); vm.str(&s)? as u64 })),
        ("trim", h!(vm, a, { let s = sarg(vm, a[0])?; let t = s.trim_matches(|c: char| c <= ' '); if t.len() == s.len() { a[0] as u64 } else { vm.str(t)? as u64 } })),
        ("strip", h!(vm, a, { let s = sarg(vm, a[0])?.trim().to_string(); vm.str(&s)? as u64 })),
        ("isBlank", h!(vm, a, sarg(vm, a[0])?.trim().is_empty() as u64)),
        ("replace(CC)", h!(vm, a, { let s = sarg(vm, a[0])?; let t = s.replace(&ch(a[1]), &ch(a[2])); vm.str(&t)? as u64 })),
        ("replace", h!(vm, a, { let (s, x, y) = (sarg(vm, a[0])?, cs(vm, a[1])?, cs(vm, a[2])?); let t = s.replace(&x, &y); vm.str(&t)? as u64 })),
        ("replaceAll", h!(vm, a, { let (s, x, y) = (sarg(vm, a[0])?, sarg(vm, a[1])?, sarg(vm, a[2])?); let t = super::regex::replace_all(&s, &x, &y); vm.str(&t)? as u64 })),
        ("replaceFirst", h!(vm, a, { let (s, x, y) = (sarg(vm, a[0])?, sarg(vm, a[1])?, sarg(vm, a[2])?); let t = super::regex::replace_first(&s, &x, &y); vm.str(&t)? as u64 })),
        ("matches", h!(vm, a, { let (s, x) = (sarg(vm, a[0])?, sarg(vm, a[1])?); super::regex::full_match(&s, &x) as u64 })),
        ("split(Ljava/lang/String;)", h!(vm, a, { let (s, x) = (sarg(vm, a[0])?, sarg(vm, a[1])?); let v = super::regex::split(&s, &x, 0); str_arr(vm, v)? as u64 })),
        ("split(Ljava/lang/String;I)", h!(vm, a, { let (s, x) = (sarg(vm, a[0])?, sarg(vm, a[1])?); let v = super::regex::split(&s, &x, a[2] as i32); str_arr(vm, v)? as u64 })),
        ("toCharArray", h!(vm, a, { let v = u16s(&sarg(vm, a[0])?); let c = vm.class_named("[C")?; vm.alloc_n(c, Native::Arr(Arr::U16(v)))? as u64 })),
        ("getChars", h!(vm, a, {
            let v = u16s(&sarg(vm, a[0])?);
            let (b, e, dst, dp) = (a[1] as usize, a[2] as usize, a[3], a[4] as usize);
            let part = v.get(b..e).ok_or("getChars bounds")?.to_vec();
            let arr = vm.arr_mut(dst)?;
            for (i, c) in part.into_iter().enumerate() { arr.set(dp + i, c as u64); }
            0
        })),
        ("getBytes", h!(vm, a, { let s = sarg(vm, a[0])?; vm.byte_array(s.as_bytes())? as u64 })),
        ("format", h!(vm, a, {
            let (fi, ai) = if a.len() == 3 { (1, 2) } else { (0, 1) };
            format(vm, a[fi], a[ai])? as u64
        })),
        ("valueOf(Ljava/lang/Object;)", h!(vm, a, { let s = cs(vm, a[0])?; vm.str(&s)? as u64 })),
        ("valueOf(I)", h!(vm, a, vm.str(&(a[0] as i32).to_string())? as u64)),
        ("valueOf(J)", h!(vm, a, vm.str(&(w(a, 0) as i64).to_string())? as u64)),
        ("valueOf(F)", h!(vm, a, vm.str(&fmt_float(f(a, 0) as f64, true))? as u64)),
        ("valueOf(D)", h!(vm, a, vm.str(&fmt_float(d(a, 0), false))? as u64)),
        ("valueOf(Z)", h!(vm, a, vm.intern(if a[0] != 0 { "true" } else { "false" })? as u64)),
        ("valueOf(C)", h!(vm, a, vm.str(&ch(a[0]))? as u64)),
        ("valueOf([C)", h!(vm, a, { let s = match vm.arr(a[0])? { Arr::U16(v) => String::from_utf16_lossy(v), _ => String::new() }; vm.str(&s)? as u64 })),
        ("valueOf([CII)", h!(vm, a, { let s = match vm.arr(a[0])? { Arr::U16(v) => String::from_utf16_lossy(v.get(a[1] as usize..(a[1] + a[2]) as usize).unwrap_or(&[])), _ => String::new() }; vm.str(&s)? as u64 })),
        ("copyValueOf", h!(vm, a, { let s = match vm.arr(a[0])? { Arr::U16(v) => String::from_utf16_lossy(v), _ => String::new() }; vm.str(&s)? as u64 })),
        ("join", h!(vm, a, {
            let sep = cs(vm, a[0])?;
            let parts = if vm.class_name_of(a[1]).starts_with('[') { match vm.arr(a[1])? { Arr::Ref(v) => v.clone(), _ => vec![] } } else { items(vm, a[1])? };
            let mut out = vec![];
            for p in parts { out.push(cs(vm, p)?) }
            vm.str(&out.join(&sep))? as u64
        })),
        ("repeat", h!(vm, a, { let s = sarg(vm, a[0])?.repeat((a[1] as usize).min(1 << 20)); vm.str(&s)? as u64 })),
        ("codePointCount", h!(vm, a, (a[2] - a[1]) as u64)),
        ("regionMatches", h!(vm, a, {
            let (ic, o) = if a.len() == 6 { (a[1] != 0, 2) } else { (false, 1) };
            let s = u16s(&sarg(vm, a[0])?);
            let t = u16s(&sarg(vm, a[o + 1])?);
            let (to, oo, n) = (a[o] as usize, a[o + 2] as usize, a[o + 3] as usize);
            let r = match (s.get(to..to + n), t.get(oo..oo + n)) {
                (Some(x), Some(y)) => if ic { String::from_utf16_lossy(x).to_lowercase() == String::from_utf16_lossy(y).to_lowercase() } else { x == y },
                _ => false,
            };
            r as u64
        })),
    ]);
    // ---- CharSequence default dispatch on strings and builders ----
    vm.reg("Ljava/lang/CharSequence;", &[
        ("length", h!(vm, a, jlen(&sarg(vm, a[0])?) as u64)),
        ("charAt", h!(vm, a, { let s = sarg(vm, a[0])?; char_at(vm, &s, a[1] as i32)? })),
        ("toString", h!(vm, a, { let s = tostring(vm, a[0])?; vm.str(&s)? as u64 })),
        ("subSequence", h!(vm, a, { let s = sarg(vm, a[0])?; let t = jsub(&s, a[1] as usize, a[2] as usize).unwrap_or_default(); vm.str(&t)? as u64 })),
        ("isEmpty", h!(vm, a, sarg(vm, a[0])?.is_empty() as u64)),
    ]);
    // ---- StringBuilder ----
    for cls in ["Ljava/lang/StringBuilder;", "Ljava/lang/StringBuffer;", "Ljava/lang/AbstractStringBuilder;"] {
        vm.reg(cls, &[
            ("<init>()", h!(vm, a, { vm.om(a[0])?.n = Native::Sb(String::new()); 0 })),
            ("<init>(I)", h!(vm, a, { vm.om(a[0])?.n = Native::Sb(String::with_capacity((a[1] as usize).min(4096))); 0 })),
            ("<init>(Ljava/lang/String;)", h!(vm, a, { let s = sarg(vm, a[1])?; vm.om(a[0])?.n = Native::Sb(s.to_string()); 0 })),
            ("<init>(Ljava/lang/CharSequence;)", h!(vm, a, { let s = sarg(vm, a[1])?; vm.om(a[0])?.n = Native::Sb(s.to_string()); 0 })),
            ("append(Ljava/lang/String;)", h!(vm, a, { let s = cs(vm, a[1])?; sb_append(vm, a[0], &s)? })),
            ("append(Ljava/lang/Object;)", h!(vm, a, { let s = cs(vm, a[1])?; sb_append(vm, a[0], &s)? })),
            ("append(Ljava/lang/CharSequence;)", h!(vm, a, { let s = cs(vm, a[1])?; sb_append(vm, a[0], &s)? })),
            ("append(Ljava/lang/StringBuffer;)", h!(vm, a, { let s = cs(vm, a[1])?; sb_append(vm, a[0], &s)? })),
            ("append(Ljava/lang/CharSequence;II)", h!(vm, a, { let s = cs(vm, a[1])?; let t = jsub(&s, a[2] as usize, a[3] as usize).unwrap_or_default(); sb_append(vm, a[0], &t)? })),
            ("append([C)", h!(vm, a, { let s = match vm.arr(a[1])? { Arr::U16(v) => String::from_utf16_lossy(v), _ => String::new() }; sb_append(vm, a[0], &s)? })),
            ("append([CII)", h!(vm, a, { let s = match vm.arr(a[1])? { Arr::U16(v) => String::from_utf16_lossy(v.get(a[2] as usize..(a[2] + a[3]) as usize).unwrap_or(&[])), _ => String::new() }; sb_append(vm, a[0], &s)? })),
            ("append(I)", h!(vm, a, sb_append(vm, a[0], &(a[1] as i32).to_string())?)),
            ("append(J)", h!(vm, a, sb_append(vm, a[0], &(w(a, 1) as i64).to_string())?)),
            ("append(F)", h!(vm, a, sb_append(vm, a[0], &fmt_float(f(a, 1) as f64, true))?)),
            ("append(D)", h!(vm, a, sb_append(vm, a[0], &fmt_float(d(a, 1), false))?)),
            ("append(Z)", h!(vm, a, sb_append(vm, a[0], if a[1] != 0 { "true" } else { "false" })?)),
            ("append(C)", h!(vm, a, sb_append(vm, a[0], &ch(a[1]))?)),
            ("toString", h!(vm, a, { let s = sb(vm, a[0])?.clone(); vm.str(&s)? as u64 })),
            ("length", h!(vm, a, jlen(sb(vm, a[0])?) as u64)),
            ("charAt", h!(vm, a, { let s = sb(vm, a[0])?.clone(); char_at(vm, &s, a[1] as i32)? })),
            ("setLength", h!(vm, a, { let s = sb(vm, a[0])?; let mut v = u16s(s); v.resize(a[1] as usize, 0); *s = String::from_utf16_lossy(&v); 0 })),
            ("reverse", h!(vm, a, { let s = sb(vm, a[0])?; *s = s.chars().rev().collect(); a[0] as u64 })),
            ("insert(ILjava/lang/String;)", h!(vm, a, { let t = cs(vm, a[2])?; let s = sb(vm, a[0])?; let mut v = u16s(s); let p = (a[1] as usize).min(v.len()); v.splice(p..p, u16s(&t)); *s = String::from_utf16_lossy(&v); a[0] as u64 })),
            ("insert(IC)", h!(vm, a, { let s = sb(vm, a[0])?; let mut v = u16s(s); let p = (a[1] as usize).min(v.len()); v.insert(p, a[2] as u16); *s = String::from_utf16_lossy(&v); a[0] as u64 })),
            ("insert(II)", h!(vm, a, { let t = (a[2] as i32).to_string(); let s = sb(vm, a[0])?; let mut v = u16s(s); let p = (a[1] as usize).min(v.len()); v.splice(p..p, u16s(&t)); *s = String::from_utf16_lossy(&v); a[0] as u64 })),
            ("insert(ILjava/lang/Object;)", h!(vm, a, { let t = cs(vm, a[2])?; let s = sb(vm, a[0])?; let mut v = u16s(s); let p = (a[1] as usize).min(v.len()); v.splice(p..p, u16s(&t)); *s = String::from_utf16_lossy(&v); a[0] as u64 })),
            ("insert(ILjava/lang/CharSequence;)", h!(vm, a, { let t = cs(vm, a[2])?; let s = sb(vm, a[0])?; let mut v = u16s(s); let p = (a[1] as usize).min(v.len()); v.splice(p..p, u16s(&t)); *s = String::from_utf16_lossy(&v); a[0] as u64 })),
            ("deleteCharAt", h!(vm, a, { let s = sb(vm, a[0])?; let mut v = u16s(s); if (a[1] as usize) < v.len() { v.remove(a[1] as usize); } *s = String::from_utf16_lossy(&v); a[0] as u64 })),
            ("delete", h!(vm, a, { let s = sb(vm, a[0])?; let mut v = u16s(s); let e = (a[2] as usize).min(v.len()); let b = (a[1] as usize).min(e); v.drain(b..e); *s = String::from_utf16_lossy(&v); a[0] as u64 })),
            ("replace", h!(vm, a, { let t = cs(vm, a[3])?; let s = sb(vm, a[0])?; let mut v = u16s(s); let e = (a[2] as usize).min(v.len()); let b = (a[1] as usize).min(e); v.splice(b..e, u16s(&t)); *s = String::from_utf16_lossy(&v); a[0] as u64 })),
            ("setCharAt", h!(vm, a, { let s = sb(vm, a[0])?; let mut v = u16s(s); if let Some(c) = v.get_mut(a[1] as usize) { *c = a[2] as u16 } *s = String::from_utf16_lossy(&v); 0 })),
            ("indexOf(Ljava/lang/String;)", h!(vm, a, { let p = cs(vm, a[1])?; let s = sb(vm, a[0])?.clone(); index_of(&s, &p, 0) as u32 as u64 })),
            ("lastIndexOf(Ljava/lang/String;)", h!(vm, a, { let p = cs(vm, a[1])?; let s = sb(vm, a[0])?.clone(); last_index_of(&s, &p, i32::MAX) as u32 as u64 })),
            ("substring(I)", h!(vm, a, { let s = sb(vm, a[0])?.clone(); let t = jsub(&s, a[1] as usize, jlen(&s)).unwrap_or_default(); vm.str(&t)? as u64 })),
            ("substring(II)", h!(vm, a, { let s = sb(vm, a[0])?.clone(); let t = jsub(&s, a[1] as usize, a[2] as usize).unwrap_or_default(); vm.str(&t)? as u64 })),
            ("capacity", h!(vm, a, 16)),
            ("ensureCapacity", h!(vm, a, 0)),
            ("trimToSize", h!(vm, a, 0)),
        ]);
    }
    // ---- boxing ----
    for (cls, p) in [("Ljava/lang/Integer;", 'I'), ("Ljava/lang/Long;", 'J'), ("Ljava/lang/Float;", 'F'), ("Ljava/lang/Double;", 'D'), ("Ljava/lang/Boolean;", 'Z'), ("Ljava/lang/Character;", 'C'), ("Ljava/lang/Short;", 'S'), ("Ljava/lang/Byte;", 'B')] {
        let _ = p;
        vm.reg(cls, &[
            ("<init>", h!(vm, a, {
                let v = if a.len() == 2 {
                    if let Some(s) = vm.s(a[1]) {
                        let c = vm.class_name_of(a[0]);
                        match c.as_str() {
                            "Ljava/lang/Double;" => s.trim().parse::<f64>().map(|x| x.to_bits()).unwrap_or(0),
                            "Ljava/lang/Float;" => s.trim().parse::<f32>().map(|x| x.to_bits() as u64).unwrap_or(0),
                            "Ljava/lang/Boolean;" => s.eq_ignore_ascii_case("true") as u64,
                            _ => parse_int(vm, &s, 10)? as u64,
                        }
                    } else { a[1] as u64 }
                } else { w(a, 1) };
                vm.om(a[0])?.n = Native::Prim(v); 0
            })),
            ("hashCode", h!(vm, a, { let v = prim(vm, a[0]).unwrap_or(0); ((v ^ (v >> 32)) as u32) as u64 })),
            ("equals", h!(vm, a, equals(vm, a[0], a[1])? as u64)),
            ("toString()", h!(vm, a, { let s = tostring(vm, a[0])?; vm.str(&s)? as u64 })),
            ("compareTo", h!(vm, a, compare(vm, a[0], a[1], 0)? as u32 as u64)),
            ("intValue", h!(vm, a, {
                let v = prim(vm, a[0]).unwrap_or(0);
                match vm.class_name_of(a[0]).as_str() { "Ljava/lang/Float;" => f32::from_bits(v as u32) as i32 as u32 as u64, "Ljava/lang/Double;" => f64::from_bits(v) as i32 as u32 as u64, _ => v as u32 as u64 }
            })),
            ("longValue", h!(vm, a, {
                let v = prim(vm, a[0]).unwrap_or(0);
                match vm.class_name_of(a[0]).as_str() { "Ljava/lang/Float;" => f32::from_bits(v as u32) as i64 as u64, "Ljava/lang/Double;" => f64::from_bits(v) as i64 as u64, "Ljava/lang/Long;" => v, _ => v as u32 as i32 as i64 as u64 }
            })),
            ("floatValue", h!(vm, a, {
                let v = prim(vm, a[0]).unwrap_or(0);
                (match vm.class_name_of(a[0]).as_str() { "Ljava/lang/Float;" => f32::from_bits(v as u32), "Ljava/lang/Double;" => f64::from_bits(v) as f32, "Ljava/lang/Long;" => v as i64 as f32, _ => v as u32 as i32 as f32 }).to_bits() as u64
            })),
            ("doubleValue", h!(vm, a, {
                let v = prim(vm, a[0]).unwrap_or(0);
                (match vm.class_name_of(a[0]).as_str() { "Ljava/lang/Float;" => f32::from_bits(v as u32) as f64, "Ljava/lang/Double;" => f64::from_bits(v), "Ljava/lang/Long;" => v as i64 as f64, _ => v as u32 as i32 as f64 }).to_bits()
            })),
            ("booleanValue", h!(vm, a, prim(vm, a[0]).unwrap_or(0))),
            ("charValue", h!(vm, a, prim(vm, a[0]).unwrap_or(0))),
            ("shortValue", h!(vm, a, prim(vm, a[0]).unwrap_or(0) as i16 as i32 as u32 as u64)),
            ("byteValue", h!(vm, a, prim(vm, a[0]).unwrap_or(0) as i8 as i32 as u32 as u64)),
            ("isNaN()", h!(vm, a, { let v = prim(vm, a[0]).unwrap_or(0); (if vm.class_name_of(a[0]) == "Ljava/lang/Float;" { f32::from_bits(v as u32).is_nan() } else { f64::from_bits(v).is_nan() }) as u64 })),
        ]);
    }
    vm.reg("Ljava/lang/Number;", &[
        ("<init>", h!(vm, a, 0)),
        ("intValue", h!(vm, a, prim(vm, a[0]).unwrap_or(0) as u32 as u64)),
        ("longValue", h!(vm, a, prim(vm, a[0]).unwrap_or(0))),
    ]);
    vm.reg("Ljava/lang/Integer;", &[
        ("valueOf(I)", h!(vm, a, boxed(vm, "Ljava/lang/Integer;", a[0] as u64)? as u64)),
        ("valueOf(Ljava/lang/String;)", h!(vm, a, { let s = sarg(vm, a[0])?; let v = parse_int(vm, s.trim(), 10)?; if v > i32::MAX as i64 || v < i32::MIN as i64 { return Err(vm.throw("Ljava/lang/NumberFormatException;", &s)) } boxed(vm, "Ljava/lang/Integer;", v as i32 as u32 as u64)? as u64 })),
        ("valueOf(Ljava/lang/String;I)", h!(vm, a, { let s = sarg(vm, a[0])?; let v = parse_int(vm, &s, a[1])?; boxed(vm, "Ljava/lang/Integer;", v as i32 as u32 as u64)? as u64 })),
        ("parseInt(Ljava/lang/String;)", h!(vm, a, { let s = sarg(vm, a[0])?; let v = parse_int(vm, &s, 10)?; if v > i32::MAX as i64 || v < i32::MIN as i64 { return Err(vm.throw("Ljava/lang/NumberFormatException;", &s)) } v as i32 as u32 as u64 })),
        ("parseInt(Ljava/lang/String;I)", h!(vm, a, { let s = sarg(vm, a[0])?; let v = parse_int(vm, &s, a[1])?; v as i32 as u32 as u64 })),
        ("parseUnsignedInt", h!(vm, a, { let s = sarg(vm, a[0])?; let r = if a.len() > 1 { a[1] } else { 10 }; parse_int(vm, &s, r)? as u32 as u64 })),
        ("decode", h!(vm, a, { let s = sarg(vm, a[0])?; let (r, t) = if let Some(t) = s.strip_prefix("0x").or(s.strip_prefix("#")) { (16, t) } else { (10, &s[..]) }; let v = parse_int(vm, t, r)?; boxed(vm, "Ljava/lang/Integer;", v as i32 as u32 as u64)? as u64 })),
        ("toString(I)", h!(vm, a, vm.str(&(a[0] as i32).to_string())? as u64)),
        ("toString(II)", h!(vm, a, { let v = a[0] as i32; let r = a[1]; let s = radix(v as i64, r); vm.str(&s)? as u64 })),
        ("toHexString", h!(vm, a, vm.str(&format!("{:x}", a[0]))? as u64)),
        ("toBinaryString", h!(vm, a, vm.str(&format!("{:b}", a[0]))? as u64)),
        ("toOctalString", h!(vm, a, vm.str(&format!("{:o}", a[0]))? as u64)),
        ("compare", h!(vm, a, (a[0] as i32).cmp(&(a[1] as i32)) as i32 as u32 as u64)),
        ("signum", h!(vm, a, (a[0] as i32).signum() as u32 as u64)),
        ("bitCount", h!(vm, a, a[0].count_ones() as u64)),
        ("reverse", h!(vm, a, a[0].reverse_bits() as u64)),
        ("reverseBytes", h!(vm, a, a[0].swap_bytes() as u64)),
        ("highestOneBit", h!(vm, a, if a[0] == 0 { 0 } else { 1u64 << (31 - a[0].leading_zeros()) })),
        ("lowestOneBit", h!(vm, a, (a[0] & a[0].wrapping_neg()) as u64)),
        ("numberOfLeadingZeros", h!(vm, a, a[0].leading_zeros() as u64)),
        ("numberOfTrailingZeros", h!(vm, a, a[0].trailing_zeros() as u64)),
        ("rotateLeft", h!(vm, a, a[0].rotate_left(a[1]) as u64)),
        ("rotateRight", h!(vm, a, a[0].rotate_right(a[1]) as u64)),
        ("max", h!(vm, a, (a[0] as i32).max(a[1] as i32) as u32 as u64)),
        ("min", h!(vm, a, (a[0] as i32).min(a[1] as i32) as u32 as u64)),
        ("sum", h!(vm, a, (a[0] as i32).wrapping_add(a[1] as i32) as u32 as u64)),
        ("hashCode(I)", h!(vm, a, a[0] as u64)),
    ]);
    vm.reg("Ljava/lang/Long;", &[
        ("valueOf(J)", h!(vm, a, boxed(vm, "Ljava/lang/Long;", w(a, 0))? as u64)),
        ("valueOf(Ljava/lang/String;)", h!(vm, a, { let s = sarg(vm, a[0])?; let v = parse_int(vm, s.trim(), 10)?; boxed(vm, "Ljava/lang/Long;", v as u64)? as u64 })),
        ("parseLong(Ljava/lang/String;)", h!(vm, a, { let s = sarg(vm, a[0])?; parse_int(vm, s.trim(), 10)? as u64 })),
        ("parseLong(Ljava/lang/String;I)", h!(vm, a, { let s = sarg(vm, a[0])?; parse_int(vm, &s, a[1])? as u64 })),
        ("toString(J)", h!(vm, a, vm.str(&(w(a, 0) as i64).to_string())? as u64)),
        ("toString(JI)", h!(vm, a, { let s = radix(w(a, 0) as i64, a[2]); vm.str(&s)? as u64 })),
        ("toHexString", h!(vm, a, vm.str(&format!("{:x}", w(a, 0)))? as u64)),
        ("toBinaryString", h!(vm, a, vm.str(&format!("{:b}", w(a, 0)))? as u64)),
        ("compare", h!(vm, a, (w(a, 0) as i64).cmp(&(w(a, 2) as i64)) as i32 as u32 as u64)),
        ("signum", h!(vm, a, (w(a, 0) as i64).signum() as i32 as u32 as u64)),
        ("bitCount", h!(vm, a, w(a, 0).count_ones() as u64)),
        ("numberOfLeadingZeros", h!(vm, a, w(a, 0).leading_zeros() as u64)),
        ("numberOfTrailingZeros", h!(vm, a, w(a, 0).trailing_zeros() as u64)),
        ("hashCode(J)", h!(vm, a, { let v = w(a, 0); (v ^ (v >> 32)) as u32 as u64 })),
        ("max", h!(vm, a, (w(a, 0) as i64).max(w(a, 2) as i64) as u64)),
        ("min", h!(vm, a, (w(a, 0) as i64).min(w(a, 2) as i64) as u64)),
        ("sum", h!(vm, a, (w(a, 0) as i64).wrapping_add(w(a, 2) as i64) as u64)),
        ("rotateLeft", h!(vm, a, w(a, 0).rotate_left(a[2]))),
        ("reverse", h!(vm, a, w(a, 0).reverse_bits())),
    ]);
    vm.reg("Ljava/lang/Float;", &[
        ("valueOf(F)", h!(vm, a, boxed(vm, "Ljava/lang/Float;", a[0] as u64)? as u64)),
        ("valueOf(Ljava/lang/String;)", h!(vm, a, { let s = sarg(vm, a[0])?; let v: f32 = s.trim().trim_end_matches(['f', 'F']).parse().map_err(|_| vm.throw("Ljava/lang/NumberFormatException;", &s))?; boxed(vm, "Ljava/lang/Float;", v.to_bits() as u64)? as u64 })),
        ("parseFloat", h!(vm, a, { let s = sarg(vm, a[0])?; let v: f32 = s.trim().trim_end_matches(['f', 'F']).parse().map_err(|_| vm.throw("Ljava/lang/NumberFormatException;", &format!("For input string: \"{s}\"")))?; v.to_bits() as u64 })),
        ("toString(F)", h!(vm, a, vm.str(&fmt_float(f(a, 0) as f64, true))? as u64)),
        ("isNaN(F)", h!(vm, a, f(a, 0).is_nan() as u64)),
        ("isInfinite(F)", h!(vm, a, f(a, 0).is_infinite() as u64)),
        ("isFinite", h!(vm, a, f(a, 0).is_finite() as u64)),
        ("floatToIntBits", h!(vm, a, if f(a, 0).is_nan() { 0x7fc00000 } else { a[0] as u64 })),
        ("floatToRawIntBits", h!(vm, a, a[0] as u64)),
        ("intBitsToFloat", h!(vm, a, a[0] as u64)),
        ("compare", h!(vm, a, f(a, 0).partial_cmp(&f(a, 1)).map_or(0, |o| o as i32) as u32 as u64)),
        ("max", h!(vm, a, f(a, 0).max(f(a, 1)).to_bits() as u64)),
        ("min", h!(vm, a, f(a, 0).min(f(a, 1)).to_bits() as u64)),
        ("hashCode(F)", h!(vm, a, a[0] as u64)),
        ("sum", h!(vm, a, (f(a, 0) + f(a, 1)).to_bits() as u64)),
    ]);
    vm.reg("Ljava/lang/Double;", &[
        ("valueOf(D)", h!(vm, a, boxed(vm, "Ljava/lang/Double;", w(a, 0))? as u64)),
        ("valueOf(Ljava/lang/String;)", h!(vm, a, { let s = sarg(vm, a[0])?; let v: f64 = s.trim().trim_end_matches(['d', 'D']).parse().map_err(|_| vm.throw("Ljava/lang/NumberFormatException;", &s))?; boxed(vm, "Ljava/lang/Double;", v.to_bits())? as u64 })),
        ("parseDouble", h!(vm, a, { let s = sarg(vm, a[0])?; let v: f64 = s.trim().trim_end_matches(['d', 'D']).parse().map_err(|_| vm.throw("Ljava/lang/NumberFormatException;", &format!("For input string: \"{s}\"")))?; v.to_bits() })),
        ("toString(D)", h!(vm, a, vm.str(&fmt_float(d(a, 0), false))? as u64)),
        ("isNaN(D)", h!(vm, a, d(a, 0).is_nan() as u64)),
        ("isInfinite(D)", h!(vm, a, d(a, 0).is_infinite() as u64)),
        ("isFinite", h!(vm, a, d(a, 0).is_finite() as u64)),
        ("doubleToLongBits", h!(vm, a, w(a, 0))),
        ("doubleToRawLongBits", h!(vm, a, w(a, 0))),
        ("longBitsToDouble", h!(vm, a, w(a, 0))),
        ("compare", h!(vm, a, d(a, 0).partial_cmp(&d(a, 2)).map_or(0, |o| o as i32) as u32 as u64)),
        ("max", h!(vm, a, d(a, 0).max(d(a, 2)).to_bits())),
        ("min", h!(vm, a, d(a, 0).min(d(a, 2)).to_bits())),
        ("hashCode(D)", h!(vm, a, { let v = w(a, 0); (v ^ (v >> 32)) as u32 as u64 })),
        ("sum", h!(vm, a, (d(a, 0) + d(a, 2)).to_bits())),
    ]);
    vm.reg("Ljava/lang/Boolean;", &[
        ("getBoolean", h!(vm, a, 0)),
        ("valueOf(Z)", h!(vm, a, { let n = if a[0] != 0 { "TRUE" } else { "FALSE" }; let c = vm.sym("Ljava/lang/Boolean;"); let s = vm.sym(n); vm.fw_static_get(c, s)? })),
        ("valueOf(Ljava/lang/String;)", h!(vm, a, { let t = a[0] != 0 && vm.st(a[0]).eq_ignore_ascii_case("true"); let c = vm.sym("Ljava/lang/Boolean;"); let s = vm.sym(if t { "TRUE" } else { "FALSE" }); vm.fw_static_get(c, s)? })),
        ("parseBoolean", h!(vm, a, (a[0] != 0 && vm.st(a[0]).eq_ignore_ascii_case("true")) as u64)),
        ("toString(Z)", h!(vm, a, vm.intern(if a[0] != 0 { "true" } else { "false" })? as u64)),
        ("compare", h!(vm, a, (a[0] as i32 - a[1] as i32) as u32 as u64)),
        ("hashCode(Z)", h!(vm, a, if a[0] != 0 { 1231 } else { 1237 })),
        ("hashCode()", h!(vm, a, if prim(vm, a[0]).unwrap_or(0) != 0 { 1231 } else { 1237 })),
        ("logicalXor", h!(vm, a, ((a[0] != 0) ^ (a[1] != 0)) as u64)),
    ]);
    vm.reg("Ljava/lang/Character;", &[
        ("valueOf", h!(vm, a, boxed(vm, "Ljava/lang/Character;", a[0] as u64)? as u64)),
        ("isDigit", h!(vm, a, char::from_u32(a[0]).is_some_and(|c| c.is_numeric()) as u64)),
        ("isLetter", h!(vm, a, char::from_u32(a[0]).is_some_and(|c| c.is_alphabetic()) as u64)),
        ("isLetterOrDigit", h!(vm, a, char::from_u32(a[0]).is_some_and(|c| c.is_alphanumeric()) as u64)),
        ("isAlphabetic", h!(vm, a, char::from_u32(a[0]).is_some_and(|c| c.is_alphabetic()) as u64)),
        ("isWhitespace", h!(vm, a, char::from_u32(a[0]).is_some_and(|c| c.is_whitespace()) as u64)),
        ("isSpaceChar", h!(vm, a, char::from_u32(a[0]).is_some_and(|c| c.is_whitespace()) as u64)),
        ("isUpperCase", h!(vm, a, char::from_u32(a[0]).is_some_and(|c| c.is_uppercase()) as u64)),
        ("isLowerCase", h!(vm, a, char::from_u32(a[0]).is_some_and(|c| c.is_lowercase()) as u64)),
        ("toUpperCase", h!(vm, a, char::from_u32(a[0]).map(|c| c.to_uppercase().next().unwrap_or(c) as u64).unwrap_or(a[0] as u64))),
        ("toLowerCase", h!(vm, a, char::from_u32(a[0]).map(|c| c.to_lowercase().next().unwrap_or(c) as u64).unwrap_or(a[0] as u64))),
        ("toString(C)", h!(vm, a, vm.str(&ch(a[0]))? as u64)),
        ("toChars", h!(vm, a, { let c = vm.class_named("[C")?; vm.alloc_n(c, Native::Arr(Arr::U16(ch(a[0]).encode_utf16().collect())))? as u64 })),
        ("digit", h!(vm, a, char::from_u32(a[0]).and_then(|c| c.to_digit(a[1])).map_or(u32::MAX as u64, |d| d as u64))),
        ("getNumericValue", h!(vm, a, char::from_u32(a[0]).and_then(|c| c.to_digit(36)).map_or(u32::MAX as u64, |d| d as u64))),
        ("forDigit", h!(vm, a, char::from_digit(a[0], a[1]).map_or(0, |c| c as u64))),
        ("compare", h!(vm, a, (a[0] as i32 - a[1] as i32) as u32 as u64)),
        ("hashCode(C)", h!(vm, a, a[0] as u64)),
        ("charCount", h!(vm, a, if a[0] >= 0x10000 { 2 } else { 1 })),
        ("isSurrogate", h!(vm, a, (0xd800..0xe000).contains(&a[0]) as u64)),
        ("isHighSurrogate", h!(vm, a, (0xd800..0xdc00).contains(&a[0]) as u64)),
        ("isLowSurrogate", h!(vm, a, (0xdc00..0xe000).contains(&a[0]) as u64)),
    ]);
    vm.reg("Ljava/lang/Short;", &[("valueOf", h!(vm, a, boxed(vm, "Ljava/lang/Short;", a[0] as u64)? as u64)), ("parseShort", h!(vm, a, { let s = sarg(vm, a[0])?; parse_int(vm, &s, 10)? as i16 as i32 as u32 as u64 }))]);
    vm.reg("Ljava/lang/Byte;", &[("valueOf", h!(vm, a, boxed(vm, "Ljava/lang/Byte;", a[0] as u64)? as u64)), ("parseByte", h!(vm, a, { let s = sarg(vm, a[0])?; parse_int(vm, &s, 10)? as i8 as i32 as u32 as u64 }))]);
    // ---- Math ----
    let m1: &[(&str, fn(f64) -> f64)] = &[];
    let _ = m1;
    vm.reg("Ljava/lang/Math;", &[
        ("sqrt", h!(vm, a, d(a, 0).sqrt().to_bits())),
        ("cbrt", h!(vm, a, d(a, 0).cbrt().to_bits())),
        ("sin", h!(vm, a, d(a, 0).sin().to_bits())),
        ("cos", h!(vm, a, d(a, 0).cos().to_bits())),
        ("tan", h!(vm, a, d(a, 0).tan().to_bits())),
        ("asin", h!(vm, a, d(a, 0).asin().to_bits())),
        ("acos", h!(vm, a, d(a, 0).acos().to_bits())),
        ("atan", h!(vm, a, d(a, 0).atan().to_bits())),
        ("sinh", h!(vm, a, d(a, 0).sinh().to_bits())),
        ("cosh", h!(vm, a, d(a, 0).cosh().to_bits())),
        ("tanh", h!(vm, a, d(a, 0).tanh().to_bits())),
        ("atan2", h!(vm, a, d(a, 0).atan2(d(a, 2)).to_bits())),
        ("hypot", h!(vm, a, d(a, 0).hypot(d(a, 2)).to_bits())),
        ("pow", h!(vm, a, d(a, 0).powf(d(a, 2)).to_bits())),
        ("exp", h!(vm, a, d(a, 0).exp().to_bits())),
        ("expm1", h!(vm, a, d(a, 0).exp_m1().to_bits())),
        ("log", h!(vm, a, d(a, 0).ln().to_bits())),
        ("log10", h!(vm, a, d(a, 0).log10().to_bits())),
        ("log1p", h!(vm, a, d(a, 0).ln_1p().to_bits())),
        ("floor", h!(vm, a, d(a, 0).floor().to_bits())),
        ("ceil", h!(vm, a, d(a, 0).ceil().to_bits())),
        ("rint", h!(vm, a, d(a, 0).round_ties_even().to_bits())),
        ("signum(D)", h!(vm, a, { let x = d(a, 0); (if x == 0. || x.is_nan() { x } else { x.signum() }).to_bits() })),
        ("signum(F)", h!(vm, a, { let x = f(a, 0); (if x == 0. || x.is_nan() { x } else { x.signum() }).to_bits() as u64 })),
        ("toRadians", h!(vm, a, d(a, 0).to_radians().to_bits())),
        ("toDegrees", h!(vm, a, d(a, 0).to_degrees().to_bits())),
        ("random", h!(vm, a, { let r = global_rnd(vm)?; rnd_double(vm, r) })),
        ("abs(I)", h!(vm, a, (a[0] as i32).wrapping_abs() as u32 as u64)),
        ("abs(J)", h!(vm, a, (w(a, 0) as i64).wrapping_abs() as u64)),
        ("abs(F)", h!(vm, a, f(a, 0).abs().to_bits() as u64)),
        ("abs(D)", h!(vm, a, d(a, 0).abs().to_bits())),
        ("max(II)", h!(vm, a, (a[0] as i32).max(a[1] as i32) as u32 as u64)),
        ("min(II)", h!(vm, a, (a[0] as i32).min(a[1] as i32) as u32 as u64)),
        ("max(JJ)", h!(vm, a, (w(a, 0) as i64).max(w(a, 2) as i64) as u64)),
        ("min(JJ)", h!(vm, a, (w(a, 0) as i64).min(w(a, 2) as i64) as u64)),
        ("max(FF)", h!(vm, a, f(a, 0).max(f(a, 1)).to_bits() as u64)),
        ("min(FF)", h!(vm, a, f(a, 0).min(f(a, 1)).to_bits() as u64)),
        ("max(DD)", h!(vm, a, d(a, 0).max(d(a, 2)).to_bits())),
        ("min(DD)", h!(vm, a, d(a, 0).min(d(a, 2)).to_bits())),
        ("round(F)", h!(vm, a, (f(a, 0) + 0.5).floor() as i32 as u32 as u64)),
        ("round(D)", h!(vm, a, (d(a, 0) + 0.5).floor() as i64 as u64)),
        ("floorDiv(II)", h!(vm, a, { if a[1] == 0 { return Err(vm.throw("Ljava/lang/ArithmeticException;", "/ by zero")) } (a[0] as i32).div_euclid(a[1] as i32) as u32 as u64 })),
        ("floorMod(II)", h!(vm, a, { if a[1] == 0 { return Err(vm.throw("Ljava/lang/ArithmeticException;", "/ by zero")) } let (x, y) = (a[0] as i32, a[1] as i32); (((x % y) + y) % y) as u32 as u64 })),
        ("floorMod(JJ)", h!(vm, a, { let (x, y) = (w(a, 0) as i64, w(a, 2) as i64); if y == 0 { return Err(vm.throw("Ljava/lang/ArithmeticException;", "/ by zero")) } (((x % y) + y) % y) as u64 })),
        ("floorDiv(JJ)", h!(vm, a, { let (x, y) = (w(a, 0) as i64, w(a, 2) as i64); if y == 0 { return Err(vm.throw("Ljava/lang/ArithmeticException;", "/ by zero")) } x.div_euclid(y) as u64 })),
        ("addExact(II)", h!(vm, a, (a[0] as i32).checked_add(a[1] as i32).ok_or_else(|| vm.throw("Ljava/lang/ArithmeticException;", "integer overflow"))? as u32 as u64)),
        ("multiplyExact(II)", h!(vm, a, (a[0] as i32).checked_mul(a[1] as i32).ok_or_else(|| vm.throw("Ljava/lang/ArithmeticException;", "integer overflow"))? as u32 as u64)),
        ("toIntExact", h!(vm, a, { let v = w(a, 0) as i64; i32::try_from(v).map_err(|_| vm.throw("Ljava/lang/ArithmeticException;", "integer overflow"))? as u32 as u64 })),
        ("ulp(F)", h!(vm, a, { let x = f(a, 0); (f32::from_bits(x.to_bits() + 1) - x).to_bits() as u64 })),
    ]);
    let math: Vec<(String, super::vm::HostFn)> = vm.hosts.iter().filter(|(k, _)| k.starts_with("Ljava/lang/Math;.")).map(|(k, v)| (k.replace("Ljava/lang/Math;", "Ljava/lang/StrictMath;"), *v)).collect();
    for (k, v) in math {
        vm.hosts.insert(k, v);
    }
    vm.reg("Landroid/util/FloatMath;", &[
        ("sqrt", h!(vm, a, f(a, 0).sqrt().to_bits() as u64)),
        ("sin", h!(vm, a, f(a, 0).sin().to_bits() as u64)),
        ("cos", h!(vm, a, f(a, 0).cos().to_bits() as u64)),
        ("floor", h!(vm, a, f(a, 0).floor().to_bits() as u64)),
        ("ceil", h!(vm, a, f(a, 0).ceil().to_bits() as u64)),
    ]);
    // ---- System / Runtime / Thread ----
    vm.reg("Ljava/lang/System;", &[
        ("currentTimeMillis", h!(vm, a, now_ms(vm) as u64)),
        ("nanoTime", h!(vm, a, vm.started.elapsed().as_nanos() as u64 + 1_000_000_000)),
        ("arraycopy", arraycopy),
        ("identityHashCode", h!(vm, a, a[0] as u64)),
        ("getProperty", h!(vm, a, {
            let k = sarg(vm, a[0])?;
            let v = match &*k { "line.separator" => "\n", "file.separator" => "/", "path.separator" => ":", "java.vm.version" => "2.1.0", "os.name" => "Linux", "os.arch" => "aarch64", "http.agent" => "Dalvik/2.1.0 (Linux; U; Android 11; KITE)", "user.home" | "java.io.tmpdir" => "/data/local/tmp", _ => "" };
            if v.is_empty() { if a.len() > 1 { a[1] as u64 } else { 0 } } else { vm.intern(v)? as u64 }
        })),
        ("getenv()", h!(vm, a, vm.alloc("Ljava/util/HashMap;")? as u64)),
        ("getenv", h!(vm, a, 0)),
        ("lineSeparator", h!(vm, a, vm.intern("\n")? as u64)),
        ("gc", h!(vm, a, 0)),
        ("exit", h!(vm, a, return fatal("The app called System.exit()"))),
        ("loadLibrary", h!(vm, a, { let n = sarg(vm, a[0])?; super::nativelib::load_library(vm, &n)?; 0 })),
        ("load", h!(vm, a, 0)),
        ("setProperty", h!(vm, a, 0)),
    ]);
    vm.reg("Ljava/lang/Runtime;", &[
        ("getRuntime", h!(vm, a, vm.alloc("Ljava/lang/Runtime;")? as u64)),
        ("availableProcessors", h!(vm, a, 4)),
        ("maxMemory", h!(vm, a, 512u64 << 20)),
        ("totalMemory", h!(vm, a, 256u64 << 20)),
        ("freeMemory", h!(vm, a, 128u64 << 20)),
        ("gc", h!(vm, a, 0)),
        ("exit", h!(vm, a, return fatal("The app called Runtime.exit()"))),
        ("loadLibrary", h!(vm, a, { let n = sarg(vm, a[1])?; super::nativelib::load_library(vm, &n)?; 0 })),
    ]);
    vm.reg("Ljava/lang/Thread;", &[
        ("<init>", h!(vm, a, {
            for &x in &a[1..] { if x != 0 && vm.s(x).is_none() && vm.cls_of(x).is_some_and(|c| vm.find_method(c, vm.syms.find("run").unwrap_or(u32::MAX), vm.syms.find("()V").unwrap_or(u32::MAX)).is_some()) { vm.xset(a[0], "target", x as u64); } }
            0
        })),
        ("start", h!(vm, a, {
            let t = vm.xget(a[0], "target") as Ref;
            let target = if t != 0 { t } else { a[0] };
            let id = vm.spawn(a[0], target, "run")?;
            vm.xset(a[0], "tid", id as u64);
            0
        })),
        ("run", h!(vm, a, { let t = vm.xget(a[0], "target") as Ref; if t != 0 { vm.vcall(t, "run", "()V", &[])?; } 0 })),
        ("sleep", h!(vm, a, { vm.sleep(w(a, 0)); 0 })),
        ("yield", h!(vm, a, { if vm.can_yield() { vm.yield_req = true } 0 })),
        ("currentThread", h!(vm, a, {
            if vm.th.obj == 0 { let r = vm.alloc("Ljava/lang/Thread;")?; vm.th.obj = r; vm.roots.push(r); }
            vm.th.obj as u64
        })),
        ("isAlive", h!(vm, a, { let id = vm.xget(a[0], "tid") as u32; (id != 0 && vm.thread_alive(id)) as u64 })),
        ("join", h!(vm, a, {
            let id = vm.xget(a[0], "tid") as u32;
            if id != 0 && vm.thread_alive(id) && vm.can_yield() { vm.th.state = super::vm::TState::Join(id); vm.yield_req = true; }
            0
        })),
        ("interrupt", h!(vm, a, { vm.xset(a[0], "interrupted", 1); 0 })),
        ("isInterrupted", h!(vm, a, vm.xget(a[0], "interrupted"))),
        ("interrupted", h!(vm, a, 0)),
        ("getId", h!(vm, a, vm.xget(a[0], "tid") + 1)),
        ("getName", h!(vm, a, { let n = vm.xget(a[0], "name"); if n != 0 { n } else { vm.intern("main")? as u64 } })),
        ("setName", h!(vm, a, { vm.xset(a[0], "name", a[1] as u64); 0 })),
        ("setDaemon", h!(vm, a, { vm.xset(a[0], "daemon", a[1] as u64 & 1); 0 })),
        ("isDaemon", h!(vm, a, vm.xget(a[0], "daemon") & 1)),
        ("setPriority", h!(vm, a, { vm.xset(a[0], "priority", a[1] as u64); 0 })),
        ("getPriority", h!(vm, a, { let p = vm.xget(a[0], "priority"); if p == 0 { 5 } else { p } })),
        ("getStackTrace", h!(vm, a, vm.ref_array("[Ljava/lang/StackTraceElement;", vec![])? as u64)),
        ("getContextClassLoader", h!(vm, a, vm.alloc("Ljava/lang/ClassLoader;")? as u64)),
        ("setUncaughtExceptionHandler", h!(vm, a, 0)),
        ("setDefaultUncaughtExceptionHandler", h!(vm, a, 0)),
        ("getDefaultUncaughtExceptionHandler", h!(vm, a, 0)),
    ]);
    // ---- Throwable / Class / Enum ----
    vm.reg("Ljava/lang/Throwable;", &[
        ("<init>", throwable_init),
        ("getMessage", h!(vm, a, vm.xget(a[0], "message"))),
        ("getLocalizedMessage", h!(vm, a, vm.xget(a[0], "message"))),
        ("getCause", h!(vm, a, vm.xget(a[0], "cause"))),
        ("initCause", h!(vm, a, { vm.xset(a[0], "cause", a[1] as u64); a[0] as u64 })),
        ("toString", h!(vm, a, { let s = vm.describe(a[0]); vm.str(&s)? as u64 })),
        ("printStackTrace", h!(vm, a, {
            // Apps often swallow exceptions this way; keep a bounded trace in the player log.
            let msg = vm.describe(a[0]);
            let at = vm.traces.get(&a[0]).map(|s| format!(" [at {s}]")).unwrap_or_default();
            let d = super::droid::st(vm);
            if d.log.len() < 200 { d.log.push(format!("printStackTrace: {msg}{at}")); }
            0
        })),
        ("getStackTrace", h!(vm, a, vm.ref_array("[Ljava/lang/StackTraceElement;", vec![])? as u64)),
        ("setStackTrace", h!(vm, a, 0)),
        ("fillInStackTrace", h!(vm, a, a[0] as u64)),
        ("addSuppressed", h!(vm, a, 0)),
    ]);
    vm.reg("Ljava/lang/Class;", &[
        ("getName", h!(vm, a, { let c = class_cid(vm, a[0])?; let n = java_name(vm.cname(c)); vm.str(&n)? as u64 })),
        ("getCanonicalName", h!(vm, a, { let c = class_cid(vm, a[0])?; let n = java_name(vm.cname(c)).replace('$', "."); vm.str(&n)? as u64 })),
        ("getSimpleName", h!(vm, a, { let c = class_cid(vm, a[0])?; let n = java_name(vm.cname(c)); let s = n.rsplit(['.', '$']).next().unwrap_or("").to_string(); vm.str(&s)? as u64 })),
        ("toString", h!(vm, a, { let c = class_cid(vm, a[0])?; let n = format!("class {}", java_name(vm.cname(c))); vm.str(&n)? as u64 })),
        ("getPackage", h!(vm, a, { let p = vm.alloc("Ljava/lang/Package;")?; let c = class_cid(vm, a[0])?; let n = java_name(vm.cname(c)); let pk = n.rsplit_once('.').map(|x| x.0).unwrap_or("").to_string(); let s = vm.str(&pk)?; vm.xset(p, "name", s as u64); p as u64 })),
        ("isAnonymousClass", h!(vm, a, { let c = class_cid(vm, a[0])?; let n = vm.cname(c).to_string(); n.rsplit_once('$').is_some_and(|(_, t)| t.trim_end_matches(';').chars().all(|ch| ch.is_ascii_digit()) && t.len() > 1) as u64 })),
        ("isLocalClass", h!(vm, a, 0)),
        ("isMemberClass", h!(vm, a, { let c = class_cid(vm, a[0])?; let n = vm.cname(c).to_string(); n.rsplit_once('$').is_some_and(|(_, t)| !t.trim_end_matches(';').chars().all(|ch| ch.is_ascii_digit())) as u64 })),
        ("getSuperclass", h!(vm, a, { let c = class_cid(vm, a[0])?; match vm.classes[c as usize].sup { Some(s) => vm.class_obj(s)? as u64, None => 0 } })),
        ("isInstance", h!(vm, a, { let c = class_cid(vm, a[0])?; vm.instance_of(a[1], c) as u64 })),
        ("isAssignableFrom", h!(vm, a, { let (c, d) = (class_cid(vm, a[0])?, class_cid(vm, a[1])?); vm.is_sub(d, c) as u64 })),
        ("isInterface", h!(vm, a, { let c = class_cid(vm, a[0])?; (vm.classes[c as usize].flags & 0x200 != 0) as u64 })),
        ("isArray", h!(vm, a, { let c = class_cid(vm, a[0])?; vm.cname(c).starts_with('[') as u64 })),
        ("isEnum", h!(vm, a, { let c = class_cid(vm, a[0])?; (vm.classes[c as usize].flags & 0x4000 != 0) as u64 })),
        ("isPrimitive", h!(vm, a, { let c = class_cid(vm, a[0])?; (vm.cname(c).len() == 1) as u64 })),
        ("getComponentType", h!(vm, a, { let c = class_cid(vm, a[0])?; let n = vm.cname(c).to_string(); match n.strip_prefix('[') { Some(e) => { let e = e.to_string(); let k = vm.class_named(&e)?; vm.class_obj(k)? as u64 } None => 0 } })),
        ("getEnumConstants", h!(vm, a, { let c = class_cid(vm, a[0])?; let v = enum_values(vm, c)?; let n = format!("[{}", vm.cname(c)); vm.ref_array(&n, v)? as u64 })),
        ("desiredAssertionStatus", h!(vm, a, 0)),
        ("hashCode", h!(vm, a, a[0] as u64)),
        ("getClassLoader", h!(vm, a, vm.alloc("Ljava/lang/ClassLoader;")? as u64)),
        ("forName", h!(vm, a, {
            let n = sarg(vm, a[0])?;
            let d = format!("L{};", n.replace('.', "/"));
            let s = vm.sym(&d);
            if !vm.defs.contains_key(&s) && !d.starts_with("Ljava/") && !d.starts_with("Landroid/") { return Err(vm.throw("Ljava/lang/ClassNotFoundException;", &n)) }
            let c = vm.class(s)?; vm.init_class(c)?; vm.class_obj(c)? as u64
        })),
        ("newInstance", h!(vm, a, {
            let c = class_cid(vm, a[0])?; vm.init_class(c)?;
            let nat = super::fw::new_native(vm, c);
            let r = vm.alloc_n(c, nat)?;
            let (n, dd) = (vm.sym("<init>"), vm.sym("()V"));
            if let Some(m) = vm.find_method(c, n, dd) { if vm.methods[m as usize].code.is_some() { vm.call(m, &[r])?; } }
            r as u64
        })),
        ("getModifiers", h!(vm, a, { let c = class_cid(vm, a[0])?; vm.classes[c as usize].flags as u64 })),
        ("cast", h!(vm, a, a[1] as u64)),
        ("getResourceAsStream", h!(vm, a, 0)),
        ("getAnnotation", h!(vm, a, 0)),
        ("isAnnotationPresent", h!(vm, a, 0)),
        ("getInterfaces", h!(vm, a, vm.ref_array("[Ljava/lang/Class;", vec![])? as u64)),
        ("getDeclaredFields", h!(vm, a, vm.ref_array("[Ljava/lang/reflect/Field;", vec![])? as u64)),
        ("getFields", h!(vm, a, vm.ref_array("[Ljava/lang/reflect/Field;", vec![])? as u64)),
        ("getDeclaredMethods", h!(vm, a, vm.ref_array("[Ljava/lang/reflect/Method;", vec![])? as u64)),
        ("getMethods", h!(vm, a, vm.ref_array("[Ljava/lang/reflect/Method;", vec![])? as u64)),
        ("getDeclaredConstructors", h!(vm, a, vm.ref_array("[Ljava/lang/reflect/Constructor;", vec![])? as u64)),
        ("getMethod", h!(vm, a, { let n = sarg(vm, a[1])?; return Err(vm.throw("Ljava/lang/NoSuchMethodException;", &n)) })),
        ("getDeclaredMethod", h!(vm, a, { let n = sarg(vm, a[1])?; return Err(vm.throw("Ljava/lang/NoSuchMethodException;", &n)) })),
        ("getField", h!(vm, a, { let n = sarg(vm, a[1])?; return Err(vm.throw("Ljava/lang/NoSuchFieldException;", &n)) })),
        ("getDeclaredField", h!(vm, a, { let n = sarg(vm, a[1])?; return Err(vm.throw("Ljava/lang/NoSuchFieldException;", &n)) })),
        ("getConstructor", h!(vm, a, { let r = vm.alloc("Ljava/lang/reflect/Constructor;")?; vm.xset(r, "cls", a[0] as u64); r as u64 })),
        ("getDeclaredConstructor", h!(vm, a, { let r = vm.alloc("Ljava/lang/reflect/Constructor;")?; vm.xset(r, "cls", a[0] as u64); r as u64 })),
    ]);
    vm.reg("Ljava/lang/reflect/Constructor;", &[
        ("newInstance", h!(vm, a, { let c = vm.xget(a[0], "cls") as Ref; let cid = class_cid(vm, c)?; vm.init_class(cid)?; let nat = super::fw::new_native(vm, cid); let r = vm.alloc_n(cid, nat)?; let (n, dd) = (vm.sym("<init>"), vm.sym("()V")); if let Some(m) = vm.find_method(cid, n, dd) { if vm.methods[m as usize].code.is_some() { vm.call(m, &[r])?; } } r as u64 })),
        ("setAccessible", h!(vm, a, 0)),
    ]);
    vm.reg("Ljava/lang/Package;", &[("getName", h!(vm, a, vm.xget(a[0], "name")))]);
    vm.reg("Ljava/lang/ClassLoader;", &[("getResourceAsStream", h!(vm, a, 0)), ("loadClass", h!(vm, a, { let n = sarg(vm, a[1])?; let d = format!("L{};", n.replace('.', "/")); let c = vm.class_named(&d)?; vm.class_obj(c)? as u64 })), ("getResource", h!(vm, a, 0))]);
    vm.reg("Ljava/lang/Enum;", &[
        ("<init>", h!(vm, a, { vm.xset(a[0], "name", a[1] as u64); vm.xset(a[0], "ordinal", a[2] as u64); 0 })),
        ("name", h!(vm, a, vm.xget(a[0], "name"))),
        ("toString", h!(vm, a, vm.xget(a[0], "name"))),
        ("ordinal", h!(vm, a, vm.xget(a[0], "ordinal"))),
        ("hashCode", h!(vm, a, a[0] as u64)),
        ("equals", h!(vm, a, (a[0] == a[1]) as u64)),
        ("compareTo", h!(vm, a, (vm.xget(a[0], "ordinal") as i32 - vm.xget(a[1], "ordinal") as i32) as u32 as u64)),
        ("getDeclaringClass", h!(vm, a, class_of(vm, a[0])?)),
        ("valueOf", h!(vm, a, {
            let c = class_cid(vm, a[0])?;
            let n = sarg(vm, a[1])?;
            let vals = enum_values(vm, c)?;
            let mut found = 0;
            for v in vals { if vm.st(vm.xget(v, "name") as Ref) == *n { found = v } }
            if found == 0 { return Err(vm.throw("Ljava/lang/IllegalArgumentException;", &format!("No enum constant {n}"))) }
            found as u64
        })),
    ]);
    vm.reg("Ljava/lang/StackTraceElement;", &[("getClassName", h!(vm, a, vm.intern("")? as u64)), ("getMethodName", h!(vm, a, vm.intern("")? as u64)), ("getLineNumber", h!(vm, a, 0))]);
    vm.reg("Ljava/lang/ThreadLocal;", &[
        ("<init>", h!(vm, a, 0)),
        ("get", h!(vm, a, {
            if vm.xget(a[0], "set") == 0 {
                let v = if vm.guest_method(a[0], "initialValue", "()Ljava/lang/Object;").is_some() { vm.vcall(a[0], "initialValue", "()Ljava/lang/Object;", &[])? } else { 0 };
                vm.xset(a[0], "v", v); vm.xset(a[0], "set", 1);
            }
            vm.xget(a[0], "v")
        })),
        ("set", h!(vm, a, { vm.xset(a[0], "v", a[1] as u64); vm.xset(a[0], "set", 1); 0 })),
        ("remove", h!(vm, a, { vm.xset(a[0], "set", 0); 0 })),
    ]);
    vm.reg("Ljava/lang/ref/WeakReference;", &[("<init>", h!(vm, a, { vm.xset(a[0], "ref", a[1] as u64); 0 })), ("get", h!(vm, a, vm.xget(a[0], "ref"))), ("clear", h!(vm, a, { vm.xset(a[0], "ref", 0); 0 }))]);
    vm.reg("Ljava/lang/ref/SoftReference;", &[("<init>", h!(vm, a, { vm.xset(a[0], "ref", a[1] as u64); 0 })), ("get", h!(vm, a, vm.xget(a[0], "ref")))]);
    vm.reg("Ljava/lang/ref/Reference;", &[("get", h!(vm, a, vm.xget(a[0], "ref")))]);
    vm.reg("Ljava/io/PrintStream;", &[("println", h!(vm, a, 0)), ("print", h!(vm, a, 0)), ("printf", h!(vm, a, a[0] as u64)), ("format", h!(vm, a, a[0] as u64)), ("flush", h!(vm, a, 0))]);
    // ---- Random ----
    vm.reg("Ljava/util/Random;", &[
        ("<init>()", h!(vm, a, 0)),
        ("<init>(J)", h!(vm, a, { vm.xset(a[0], "seed", (w(a, 1) ^ 0x5DEECE66D) & ((1 << 48) - 1)); vm.xset(a[0], "seeded", 1); 0 })),
        ("setSeed", h!(vm, a, { vm.xset(a[0], "seed", (w(a, 1) ^ 0x5DEECE66D) & ((1 << 48) - 1)); vm.xset(a[0], "seeded", 1); 0 })),
        ("nextInt()", h!(vm, a, rnd_next(vm, a[0], 32) as u32 as u64)),
        ("nextInt(I)", h!(vm, a, rnd_int(vm, a[0], a[1] as i32)?)),
        ("nextInt(II)", h!(vm, a, { let (lo, hi) = (a[1] as i32, a[2] as i32); (lo + rnd_int(vm, a[0], hi - lo)? as i32) as u32 as u64 })),
        ("nextLong", h!(vm, a, { let hi = rnd_next(vm, a[0], 32) as i64; let lo = rnd_next(vm, a[0], 32) as i64; ((hi << 32).wrapping_add(lo)) as u64 })),
        ("nextBoolean", h!(vm, a, rnd_next(vm, a[0], 1) & 1)),
        ("nextFloat", h!(vm, a, ((rnd_next(vm, a[0], 24) as u32) as f32 / (1u32 << 24) as f32).to_bits() as u64)),
        ("nextDouble", h!(vm, a, rnd_double(vm, a[0]))),
        ("nextGaussian", h!(vm, a, {
            let (u, v) = (f64::from_bits(rnd_double(vm, a[0])).max(1e-12), f64::from_bits(rnd_double(vm, a[0])));
            ((-2. * u.ln()).sqrt() * (std::f64::consts::TAU * v).cos()).to_bits()
        })),
        ("nextBytes", h!(vm, a, { let n = vm.arr(a[1])?.len(); for i in 0..n { let v = rnd_next(vm, a[0], 8); vm.arr_mut(a[1])?.set(i, v); } 0 })),
        ("current", h!(vm, a, global_rnd(vm)? as u64)),
        ("getInstance", h!(vm, a, vm.alloc("Ljava/security/SecureRandom;")? as u64)),
        ("getInstanceStrong", h!(vm, a, vm.alloc("Ljava/security/SecureRandom;")? as u64)),
    ]);
    vm.reg("Ljava/util/concurrent/ThreadLocalRandom;", &[("current", h!(vm, a, global_rnd(vm)? as u64))]);
    vm.reg("Ljava/security/SecureRandom;", &[
        ("getInstance", h!(vm, a, vm.alloc("Ljava/security/SecureRandom;")? as u64)),
        ("getSeed", h!(vm, a, { let n = (a[0] as usize).min(1 << 16); let mut b = vec![0u8; n]; seed_bytes(&mut b); vm.byte_array(&b)? as u64 })),
    ]);
    // System properties beyond getProperty are absent: the default argument (or null) is returned.
    vm.reg("Ljava/lang/Integer;", &[("getInteger(Ljava/lang/String;)", h!(vm, a, 0)), ("getInteger(Ljava/lang/String;I)", h!(vm, a, boxed(vm, "Ljava/lang/Integer;", a[1] as u64)? as u64)), ("getInteger(Ljava/lang/String;Ljava/lang/Integer;)", h!(vm, a, a[1] as u64))]);
    vm.reg("Ljava/lang/Long;", &[("getLong(Ljava/lang/String;)", h!(vm, a, 0)), ("getLong(Ljava/lang/String;J)", h!(vm, a, boxed(vm, "Ljava/lang/Long;", w(a, 1))? as u64)), ("getLong(Ljava/lang/String;Ljava/lang/Long;)", h!(vm, a, a[1] as u64))]);
    vm.reg("Ljava/security/AccessController;", &[
        ("doPrivileged", h!(vm, a, vm.vcall(a[0], "run", "()Ljava/lang/Object;", &[])?)),
        ("getContext", h!(vm, a, vm.alloc("Ljava/security/AccessControlContext;")? as u64)),
    ]);
    vm.reg("Ljava/util/UUID;", &[
        ("randomUUID", h!(vm, a, {
            let r = global_rnd(vm)?;
            let mut b = [0u8; 16];
            for x in b.iter_mut() { *x = rnd_next(vm, r, 8) as u8 }
            b[6] = (b[6] & 0x0f) | 0x40; b[8] = (b[8] & 0x3f) | 0x80;
            let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
            let s = format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..]);
            let u = vm.alloc("Ljava/util/UUID;")?; let sr = vm.str(&s)?; vm.xset(u, "s", sr as u64); u as u64
        })),
        ("fromString", h!(vm, a, { let u = vm.alloc("Ljava/util/UUID;")?; vm.xset(u, "s", a[0] as u64); u as u64 })),
        ("toString", h!(vm, a, vm.xget(a[0], "s"))),
        ("hashCode", h!(vm, a, { let s = vm.xget(a[0], "s") as Ref; jhash(&vm.st(s)) as u32 as u64 })),
        ("equals", h!(vm, a, (vm.st(vm.xget(a[0], "s") as Ref) == vm.st(vm.xget(a[1], "s") as Ref)) as u64)),
    ]);
    register_collections(vm);
    super::jlib2::register(vm);
    super::jtime::register(vm);
    super::jlib2::register_atomic_arrays(vm);
    super::jlib2::register_text_extras(vm);
    super::jlib2::register_reflect_array(vm);
    register_nav(vm);
}
pub fn radix(v: i64, r: u32) -> String {
    if !(2..=36).contains(&r) || r == 10 {
        return v.to_string();
    }
    let neg = v < 0;
    let mut n = v.unsigned_abs();
    let mut s = vec![];
    loop {
        s.push(std::char::from_digit((n % r as u64) as u32, r).unwrap());
        n /= r as u64;
        if n == 0 {
            break;
        }
    }
    if neg {
        s.push('-')
    }
    s.iter().rev().collect()
}
pub fn bytes_of(vm: &mut Vm, r: Ref) -> VR<Vec<u8>> {
    if r == 0 {
        return Err(vm.npe("byte array"));
    }
    Ok(match vm.arr(r)? {
        Arr::I8(v) => v.iter().map(|&x| x as u8).collect(),
        _ => vec![],
    })
}

fn register_collections(vm: &mut Vm) {
    let list_like = ["Ljava/util/ArrayList;", "Ljava/util/LinkedList;", "Ljava/util/Vector;", "Ljava/util/Stack;", "Ljava/util/AbstractList;", "Ljava/util/List;", "Ljava/util/ArrayDeque;", "Ljava/util/Deque;", "Ljava/util/Queue;", "Ljava/util/concurrent/CopyOnWriteArrayList;", "Ljava/util/PriorityQueue;", "Ljava/util/concurrent/LinkedBlockingQueue;", "Ljava/util/concurrent/ConcurrentLinkedQueue;", "Ljava/util/concurrent/BlockingQueue;", "Ljava/util/concurrent/ArrayBlockingQueue;", "Ljava/util/concurrent/LinkedBlockingDeque;", "Ljava/util/AbstractCollection;", "Ljava/util/Collection;", "Ljava/lang/Iterable;", "Ljava/util/AbstractSequentialList;"];
    for cls in list_like {
        vm.reg(cls, &[
            ("<init>()", h!(vm, a, { list(vm, a[0])?; 0 })),
            ("<init>(I)", h!(vm, a, { list(vm, a[0])?; 0 })),
            ("<init>(Ljava/util/Comparator;)", h!(vm, a, { list(vm, a[0])?; vm.xset(a[0], "cmp", a[1] as u64); 0 })),
            ("<init>(ILjava/util/Comparator;)", h!(vm, a, { list(vm, a[0])?; vm.xset(a[0], "cmp", a[2] as u64); 0 })),
            ("<init>(Ljava/util/Collection;)", h!(vm, a, { let v = coll_items(vm, a[1])?; *list(vm, a[0])? = v; if vm.class_name_of(a[0]) == "Ljava/util/PriorityQueue;" { let mut v = list(vm, a[0])?.clone(); sort(vm, &mut v, 0)?; *list(vm, a[0])? = v; } 0 })),
            ("size", h!(vm, a, coll_size(vm, a[0])? as u64)),
            ("isEmpty", h!(vm, a, (coll_size(vm, a[0])? == 0) as u64)),
            ("add(Ljava/lang/Object;)", h!(vm, a, coll_add(vm, a[0], a[1])? as u64)),
            ("add(ILjava/lang/Object;)", h!(vm, a, { let n = list(vm, a[0])?.len(); if a[1] as usize > n { return Err(vm.throw("Ljava/lang/IndexOutOfBoundsException;", "add")) } list(vm, a[0])?.insert(a[1] as usize, a[2]); 0 })),
            ("addElement", h!(vm, a, { list(vm, a[0])?.push(a[1]); 0 })),
            ("addAll(Ljava/util/Collection;)", h!(vm, a, { let v = coll_items(vm, a[1])?; let n = v.len(); for x in v { coll_add(vm, a[0], x)?; } (n > 0) as u64 })),
            ("addAll(ILjava/util/Collection;)", h!(vm, a, { let v = coll_items(vm, a[2])?; let n = v.len(); let l = list(vm, a[0])?; let p = (a[1] as usize).min(l.len()); l.splice(p..p, v); (n > 0) as u64 })),
            ("get", h!(vm, a, { let n = list(vm, a[0])?.len(); let i = idx(vm, a[1], n)?; list(vm, a[0])?[i] as u64 })),
            ("elementAt", h!(vm, a, { let n = list(vm, a[0])?.len(); let i = idx(vm, a[1], n)?; list(vm, a[0])?[i] as u64 })),
            ("set", h!(vm, a, { let n = list(vm, a[0])?.len(); let i = idx(vm, a[1], n)?; std::mem::replace(&mut list(vm, a[0])?[i], a[2]) as u64 })),
            ("remove(I)", h!(vm, a, { let n = list(vm, a[0])?.len(); let i = idx(vm, a[1], n)?; list(vm, a[0])?.remove(i) as u64 })),
            ("remove(Ljava/lang/Object;)", h!(vm, a, coll_remove(vm, a[0], a[1])? as u64)),
            ("removeElement", h!(vm, a, coll_remove(vm, a[0], a[1])? as u64)),
            ("remove()", h!(vm, a, { let l = list(vm, a[0])?; if l.is_empty() { return Err(empty_err(vm)) } l.remove(0) as u64 })),
            ("removeAll", h!(vm, a, { let v = coll_items(vm, a[1])?; let mut ch = false; for x in v { while coll_remove(vm, a[0], x)? { ch = true } } ch as u64 })),
            ("retainAll", h!(vm, a, { let keep = coll_items(vm, a[1])?; let cur = list(vm, a[0])?.clone(); let mut out = vec![]; for x in &cur { let mut k = false; for y in &keep { if equals(vm, *x, *y)? { k = true; break } } if k { out.push(*x) } } let ch = out.len() != cur.len(); *list(vm, a[0])? = out; ch as u64 })),
            ("removeIf", h!(vm, a, { let cur = list(vm, a[0])?.clone(); let mut out = vec![]; for x in &cur { if vm.vcall(a[1], "test", "(Ljava/lang/Object;)Z", &[*x])? == 0 { out.push(*x) } } let ch = out.len() != cur.len(); *list(vm, a[0])? = out; ch as u64 })),
            ("removeRange", h!(vm, a, { let l = list(vm, a[0])?; let e = (a[2] as usize).min(l.len()); l.drain((a[1] as usize).min(e)..e); 0 })),
            ("clear", h!(vm, a, { list(vm, a[0])?.clear(); 0 })),
            ("removeAllElements", h!(vm, a, { list(vm, a[0])?.clear(); 0 })),
            ("contains", h!(vm, a, { let v = list(vm, a[0])?.clone(); let mut f = false; for x in v { if equals(vm, a[1], x)? { f = true; break } } f as u64 })),
            ("containsAll", h!(vm, a, { let v = list(vm, a[0])?.clone(); let want = coll_items(vm, a[1])?; let mut all = true; for y in want { let mut f = false; for x in &v { if equals(vm, y, *x)? { f = true; break } } if !f { all = false; break } } all as u64 })),
            ("indexOf", h!(vm, a, { let v = list(vm, a[0])?.clone(); let mut r = -1i32; for (i, x) in v.iter().enumerate() { if equals(vm, a[1], *x)? { r = i as i32; break } } r as u32 as u64 })),
            ("lastIndexOf", h!(vm, a, { let v = list(vm, a[0])?.clone(); let mut r = -1i32; for (i, x) in v.iter().enumerate().rev() { if equals(vm, a[1], *x)? { r = i as i32; break } } r as u32 as u64 })),
            ("iterator", h!(vm, a, { let v = list(vm, a[0])?.clone(); iterator(vm, v, a[0])? as u64 })),
            ("listIterator()", h!(vm, a, { let v = list(vm, a[0])?.clone(); iterator(vm, v, a[0])? as u64 })),
            ("listIterator(I)", h!(vm, a, { let v = list(vm, a[0])?.clone(); let it = iterator(vm, v, a[0])?; if let Native::Iter(_, p, _) = &mut vm.om(it)?.n { *p = a[1] as usize } it as u64 })),
            ("descendingIterator", h!(vm, a, { let mut v = list(vm, a[0])?.clone(); v.reverse(); iterator(vm, v, 0)? as u64 })),
            ("elements", h!(vm, a, { let v = list(vm, a[0])?.clone(); iterator(vm, v, 0)? as u64 })),
            ("toArray()", h!(vm, a, { let v = coll_items(vm, a[0])?; vm.ref_array("[Ljava/lang/Object;", v)? as u64 })),
            ("toArray([Ljava/lang/Object;)", h!(vm, a, { let v = coll_items(vm, a[0])?; let c = vm.class_name_of(a[1]); let c = if c.is_empty() { "[Ljava/lang/Object;".to_string() } else { c }; vm.ref_array(&c, v)? as u64 })),
            ("subList", h!(vm, a, { let v = list(vm, a[0])?.clone(); let e = (a[2] as usize).min(v.len()); let s = v[(a[1] as usize).min(e)..e].to_vec(); let r = vm.alloc("Ljava/util/ArrayList;")?; *list(vm, r)? = s; r as u64 })),
            ("sort", h!(vm, a, { let mut v = list(vm, a[0])?.clone(); sort(vm, &mut v, a[1])?; *list(vm, a[0])? = v; 0 })),
            ("forEach", h!(vm, a, { let v = coll_items(vm, a[0])?; for x in v { vm.vcall(a[1], "accept", "(Ljava/lang/Object;)V", &[x])?; } 0 })),
            ("hashCode", h!(vm, a, hash(vm, a[0])? as u32 as u64)),
            ("equals", h!(vm, a, equals(vm, a[0], a[1])? as u64)),
            ("toString", h!(vm, a, { let v = coll_items(vm, a[0])?; let mut p = vec![]; for x in v { p.push(cs(vm, x)?) } vm.str(&format!("[{}]", p.join(", ")))? as u64 })),
            ("ensureCapacity", h!(vm, a, 0)),
            ("trimToSize", h!(vm, a, 0)),
            ("stream", h!(vm, a, { let v = coll_items(vm, a[0])?; let r = vm.alloc("Ljava/util/stream/Stream;")?; *list(vm, r)? = v; r as u64 })),
            // deque / queue / stack
            ("push", h!(vm, a, { if vm.class_name_of(a[0]).contains("Stack;") { list(vm, a[0])?.push(a[1]); } else { list(vm, a[0])?.insert(0, a[1]); } a[1] as u64 })),
            ("pop", h!(vm, a, { let st = vm.class_name_of(a[0]).contains("Stack;"); let l = list(vm, a[0])?; if l.is_empty() { return Err(if st { vm.throw("Ljava/util/EmptyStackException;", "") } else { empty_err(vm) }) } (if st { l.pop().unwrap() } else { l.remove(0) }) as u64 })),
            ("peek", h!(vm, a, { let st = vm.class_name_of(a[0]).contains("Stack;"); let l = list(vm, a[0])?; (if st { l.last() } else { l.first() }).copied().unwrap_or(0) as u64 })),
            ("empty", h!(vm, a, list(vm, a[0])?.is_empty() as u64)),
            ("search", h!(vm, a, { let v = list(vm, a[0])?.clone(); let mut r = -1i32; for (i, x) in v.iter().rev().enumerate() { if equals(vm, a[1], *x)? { r = i as i32 + 1; break } } r as u32 as u64 })),
            ("offer", h!(vm, a, coll_add(vm, a[0], a[1])? as u64)),
            ("put", h!(vm, a, coll_add(vm, a[0], a[1])? as u64)),
            ("offerLast", h!(vm, a, { list(vm, a[0])?.push(a[1]); 1 })),
            ("addLast", h!(vm, a, { list(vm, a[0])?.push(a[1]); 0 })),
            ("offerFirst", h!(vm, a, { list(vm, a[0])?.insert(0, a[1]); 1 })),
            ("addFirst", h!(vm, a, { list(vm, a[0])?.insert(0, a[1]); 0 })),
            ("poll()", h!(vm, a, { let l = list(vm, a[0])?; if l.is_empty() { 0 } else { l.remove(0) as u64 } })),
            ("take", h!(vm, a, { let l = list(vm, a[0])?; if l.is_empty() { 0 } else { l.remove(0) as u64 } })),
            ("pollFirst", h!(vm, a, { let l = list(vm, a[0])?; if l.is_empty() { 0 } else { l.remove(0) as u64 } })),
            ("pollLast", h!(vm, a, list(vm, a[0])?.pop().unwrap_or(0) as u64)),
            ("removeFirst", h!(vm, a, { let l = list(vm, a[0])?; if l.is_empty() { return Err(empty_err(vm)) } l.remove(0) as u64 })),
            ("removeLast", h!(vm, a, { let l = list(vm, a[0])?; match l.pop() { Some(x) => x as u64, None => return Err(empty_err(vm)) } })),
            ("element", h!(vm, a, { let l = list(vm, a[0])?; match l.first() { Some(x) => *x as u64, None => return Err(empty_err(vm)) } })),
            ("getFirst", h!(vm, a, { let l = list(vm, a[0])?; match l.first() { Some(x) => *x as u64, None => return Err(empty_err(vm)) } })),
            ("firstElement", h!(vm, a, { let l = list(vm, a[0])?; match l.first() { Some(x) => *x as u64, None => return Err(empty_err(vm)) } })),
            ("getLast", h!(vm, a, { let l = list(vm, a[0])?; match l.last() { Some(x) => *x as u64, None => return Err(empty_err(vm)) } })),
            ("lastElement", h!(vm, a, { let l = list(vm, a[0])?; match l.last() { Some(x) => *x as u64, None => return Err(empty_err(vm)) } })),
            ("peekFirst", h!(vm, a, list(vm, a[0])?.first().copied().unwrap_or(0) as u64)),
            ("peekLast", h!(vm, a, list(vm, a[0])?.last().copied().unwrap_or(0) as u64)),
            ("clone", h!(vm, a, { let v = list(vm, a[0])?.clone(); let c = vm.cls_of(a[0]).unwrap(); let r = vm.alloc_n(c, Native::List(v))?; r as u64 })),
        ]);
    }
    let maps = ["Ljava/util/HashMap;", "Ljava/util/LinkedHashMap;", "Ljava/util/TreeMap;", "Ljava/util/Hashtable;", "Ljava/util/Map;", "Ljava/util/AbstractMap;", "Ljava/util/concurrent/ConcurrentHashMap;", "Ljava/util/WeakHashMap;", "Ljava/util/SortedMap;", "Ljava/util/NavigableMap;", "Ljava/util/concurrent/ConcurrentMap;", "Ljava/util/IdentityHashMap;", "Ljava/util/EnumMap;", "Ljava/util/Properties;", "Ljava/util/Dictionary;", "Landroid/util/ArrayMap;", "Ljava/util/concurrent/ConcurrentSkipListMap;"];
    for cls in maps {
        vm.reg(cls, &[
            ("<init>()", h!(vm, a, { jmap(vm, a[0])?; 0 })),
            ("<init>(I)", h!(vm, a, { jmap(vm, a[0])?; 0 })),
            ("<init>(IF)", h!(vm, a, { jmap(vm, a[0])?; 0 })),
            ("<init>(IFZ)", h!(vm, a, { jmap(vm, a[0])?; 0 })),
            ("<init>(Ljava/lang/Class;)", h!(vm, a, { jmap(vm, a[0])?; 0 })),
            ("<init>(Ljava/util/Comparator;)", h!(vm, a, { let m = jmap(vm, a[0])?; m.sorted = true; m.comparator = a[1]; 0 })),
            ("<init>(Ljava/util/Map;)", h!(vm, a, { jmap(vm, a[0])?; let all = map_items(vm, a[1])?; for (k, v) in all { map_put(vm, a[0], k, v)?; } 0 })),
            ("put", h!(vm, a, map_put(vm, a[0], a[1], a[2])? as u64)),
            ("putIfAbsent", h!(vm, a, { match map_find(vm, a[0], a[1])? { Some(i) => jmap(vm, a[0])?.entries[i].unwrap().1 as u64, None => { map_put(vm, a[0], a[1], a[2])?; 0 } } })),
            ("get", h!(vm, a, { match map_find(vm, a[0], a[1])? { Some(i) => jmap(vm, a[0])?.entries[i].unwrap().1 as u64, None => 0 } })),
            ("getOrDefault", h!(vm, a, { match map_find(vm, a[0], a[1])? { Some(i) => jmap(vm, a[0])?.entries[i].unwrap().1 as u64, None => a[2] as u64 } })),
            ("containsKey", h!(vm, a, map_find(vm, a[0], a[1])?.is_some() as u64)),
            ("containsValue", h!(vm, a, { let v = map_items(vm, a[0])?; let mut f = false; for (_, x) in v { if equals(vm, a[1], x)? { f = true; break } } f as u64 })),
            ("remove(Ljava/lang/Object;)", h!(vm, a, map_remove(vm, a[0], a[1])?.unwrap_or(0) as u64)),
            ("size", h!(vm, a, jmap(vm, a[0])?.len as u64)),
            ("isEmpty", h!(vm, a, (jmap(vm, a[0])?.len == 0) as u64)),
            ("clear", h!(vm, a, { let m = jmap(vm, a[0])?; m.entries.clear(); m.buckets.clear(); m.len = 0; 0 })),
            ("putAll", h!(vm, a, { let all = map_items(vm, a[1])?; for (k, v) in all { map_put(vm, a[0], k, v)?; } 0 })),
            ("keySet", h!(vm, a, view(vm, a[0], 1, "Ljava/util/HashSet;")? as u64)),
            ("navigableKeySet", h!(vm, a, view(vm, a[0], 1, "Ljava/util/TreeSet;")? as u64)),
            ("values", h!(vm, a, view(vm, a[0], 2, "Ljava/util/ArrayList;")? as u64)),
            ("entrySet", h!(vm, a, view(vm, a[0], 3, "Ljava/util/HashSet;")? as u64)),
            ("keys", h!(vm, a, { let v = map_items(vm, a[0])?.iter().map(|e| e.0).collect(); iterator(vm, v, 0)? as u64 })),
            ("elements", h!(vm, a, { let v = map_items(vm, a[0])?.iter().map(|e| e.1).collect(); iterator(vm, v, 0)? as u64 })),
            ("firstKey", h!(vm, a, { match map_items(vm, a[0])?.first() { Some(e) => e.0 as u64, None => return Err(empty_err(vm)) } })),
            ("lastKey", h!(vm, a, { match map_items(vm, a[0])?.last() { Some(e) => e.0 as u64, None => return Err(empty_err(vm)) } })),
            ("firstEntry", h!(vm, a, { match map_items(vm, a[0])?.first().copied() { Some(e) => entry(vm, e.0, e.1, a[0])? as u64, None => 0 } })),
            ("lastEntry", h!(vm, a, { match map_items(vm, a[0])?.last().copied() { Some(e) => entry(vm, e.0, e.1, a[0])? as u64, None => 0 } })),
            ("forEach", h!(vm, a, { let v = map_items(vm, a[0])?; for (k, x) in v { vm.vcall(a[1], "accept", "(Ljava/lang/Object;Ljava/lang/Object;)V", &[k, x])?; } 0 })),
            ("hashCode", h!(vm, a, jmap(vm, a[0])?.len as u64)),
            ("toString", h!(vm, a, { let v = map_items(vm, a[0])?; let mut p = vec![]; for (k, x) in v { p.push(format!("{}={}", cs(vm, k)?, cs(vm, x)?)) } vm.str(&format!("{{{}}}", p.join(", ")))? as u64 })),
            ("getProperty", h!(vm, a, { match map_find(vm, a[0], a[1])? { Some(i) => jmap(vm, a[0])?.entries[i].unwrap().1 as u64, None => if a.len() > 2 { a[2] as u64 } else { 0 } } })),
            ("setProperty", h!(vm, a, map_put(vm, a[0], a[1], a[2])? as u64)),
            ("clone", h!(vm, a, { let c = vm.cls_of(a[0]).unwrap(); let r = vm.alloc_n(c, Native::Map(Default::default()))?; let all = map_items(vm, a[0])?; for (k, v) in all { map_put(vm, r, k, v)?; } r as u64 })),
        ]);
    }
    let sets = ["Ljava/util/HashSet;", "Ljava/util/LinkedHashSet;", "Ljava/util/TreeSet;", "Ljava/util/Set;", "Ljava/util/AbstractSet;", "Ljava/util/SortedSet;", "Ljava/util/NavigableSet;", "Landroid/util/ArraySet;", "Ljava/util/concurrent/CopyOnWriteArraySet;"];
    for cls in sets {
        vm.reg(cls, &[
            ("<init>()", h!(vm, a, { jmap(vm, a[0])?; 0 })),
            ("<init>(I)", h!(vm, a, { jmap(vm, a[0])?; 0 })),
            ("<init>(Ljava/util/Comparator;)", h!(vm, a, { let m = jmap(vm, a[0])?; m.sorted = true; m.comparator = a[1]; 0 })),
            ("<init>(Ljava/util/Collection;)", h!(vm, a, { jmap(vm, a[0])?; let v = coll_items(vm, a[1])?; for x in v { coll_add(vm, a[0], x)?; } 0 })),
            ("add", h!(vm, a, coll_add(vm, a[0], a[1])? as u64)),
            ("addAll", h!(vm, a, { let v = coll_items(vm, a[1])?; let mut ch = false; for x in v { ch |= coll_add(vm, a[0], x)?; } ch as u64 })),
            ("contains", h!(vm, a, {
                if vm.xget(a[0], "__view") != 0 { let v = items(vm, a[0])?; let mut f = false; for x in v { if equals(vm, a[1], x)? { f = true; break } } f as u64 } else { map_find(vm, a[0], a[1])?.is_some() as u64 }
            })),
            ("remove", h!(vm, a, { if vm.xget(a[0], "__view") == 1 { let m = vm.xget(a[0], "__map") as Ref; map_remove(vm, m, a[1])?.is_some() as u64 } else { map_remove(vm, a[0], a[1])?.is_some() as u64 } })),
            ("removeAll", h!(vm, a, { let v = coll_items(vm, a[1])?; let mut ch = false; for x in v { ch |= map_remove(vm, a[0], x)?.is_some(); } ch as u64 })),
            ("retainAll", h!(vm, a, { let keep = coll_items(vm, a[1])?; let cur = coll_items(vm, a[0])?; let mut ch = false; for x in cur { let mut k = false; for y in &keep { if equals(vm, x, *y)? { k = true; break } } if !k { map_remove(vm, a[0], x)?; ch = true } } ch as u64 })),
            ("size", h!(vm, a, coll_size(vm, a[0])? as u64)),
            ("isEmpty", h!(vm, a, (coll_size(vm, a[0])? == 0) as u64)),
            ("clear", h!(vm, a, { if vm.xget(a[0], "__view") != 0 { let m = vm.xget(a[0], "__map") as Ref; let mm = jmap(vm, m)?; mm.entries.clear(); mm.buckets.clear(); mm.len = 0; } else { let m = jmap(vm, a[0])?; m.entries.clear(); m.buckets.clear(); m.len = 0; } 0 })),
            ("iterator", h!(vm, a, { let v = coll_items(vm, a[0])?; iterator(vm, v, a[0])? as u64 })),
            ("toArray()", h!(vm, a, { let v = coll_items(vm, a[0])?; vm.ref_array("[Ljava/lang/Object;", v)? as u64 })),
            ("toArray([Ljava/lang/Object;)", h!(vm, a, { let v = coll_items(vm, a[0])?; let c = vm.class_name_of(a[1]); vm.ref_array(&c, v)? as u64 })),
            ("first", h!(vm, a, { match coll_items(vm, a[0])?.first() { Some(x) => *x as u64, None => return Err(empty_err(vm)) } })),
            ("last", h!(vm, a, { match coll_items(vm, a[0])?.last() { Some(x) => *x as u64, None => return Err(empty_err(vm)) } })),
            ("pollFirst", h!(vm, a, { match coll_items(vm, a[0])?.first().copied() { Some(x) => { map_remove(vm, a[0], x)?; x as u64 } None => 0 } })),
            ("forEach", h!(vm, a, { let v = coll_items(vm, a[0])?; for x in v { vm.vcall(a[1], "accept", "(Ljava/lang/Object;)V", &[x])?; } 0 })),
            ("containsAll", h!(vm, a, { let v = coll_items(vm, a[1])?; let mut all = true; for x in v { if map_find(vm, a[0], x)?.is_none() { all = false; break } } all as u64 })),
            ("hashCode", h!(vm, a, { let v = coll_items(vm, a[0])?; let mut h = 0i32; for x in v { h = h.wrapping_add(hash(vm, x)?) } h as u32 as u64 })),
            ("toString", h!(vm, a, { let v = coll_items(vm, a[0])?; let mut p = vec![]; for x in v { p.push(cs(vm, x)?) } vm.str(&format!("[{}]", p.join(", ")))? as u64 })),
            ("stream", h!(vm, a, { let v = coll_items(vm, a[0])?; let r = vm.alloc("Ljava/util/stream/Stream;")?; *list(vm, r)? = v; r as u64 })),
        ]);
    }
    vm.reg("Ljava/util/Map$Entry;", &[
        ("getKey", h!(vm, a, vm.xget(a[0], "k"))),
        ("getValue", h!(vm, a, vm.xget(a[0], "v"))),
        ("setValue", h!(vm, a, { let (m, k) = (vm.xget(a[0], "m") as Ref, vm.xget(a[0], "k") as Ref); if m != 0 { map_put(vm, m, k, a[1])?; } let o = vm.xget(a[0], "v"); vm.xset(a[0], "v", a[1] as u64); o })),
        ("hashCode", h!(vm, a, { let k = vm.xget(a[0], "k") as Ref; let v = vm.xget(a[0], "v") as Ref; (hash(vm, k)? ^ hash(vm, v)?) as u32 as u64 })),
    ]);
    vm.reg("Ljava/util/AbstractMap$SimpleEntry;", &[("<init>", h!(vm, a, { vm.xset(a[0], "k", a[1] as u64); vm.xset(a[0], "v", a[2] as u64); 0 }))]);
    vm.reg("Lkite/Iter;", &[
        ("hasNext", h!(vm, a, match &vm.o(a[0])?.n { Native::Iter(v, p, _) => (*p < v.len()) as u64, _ => 0 })),
        ("hasMoreElements", h!(vm, a, match &vm.o(a[0])?.n { Native::Iter(v, p, _) => (*p < v.len()) as u64, _ => 0 })),
        ("hasPrevious", h!(vm, a, match &vm.o(a[0])?.n { Native::Iter(_, p, _) => (*p > 0) as u64, _ => 0 })),
        ("next", h!(vm, a, { let r = match &mut vm.om(a[0])?.n { Native::Iter(v, p, _) => { let x = v.get(*p).copied(); *p += 1; x } _ => None }; match r { Some(x) => x as u64, None => return Err(empty_err(vm)) } })),
        ("nextElement", h!(vm, a, { let r = match &mut vm.om(a[0])?.n { Native::Iter(v, p, _) => { let x = v.get(*p).copied(); *p += 1; x } _ => None }; r.unwrap_or(0) as u64 })),
        ("previous", h!(vm, a, { let r = match &mut vm.om(a[0])?.n { Native::Iter(v, p, _) => { if *p == 0 { None } else { *p -= 1; v.get(*p).copied() } } _ => None }; r.unwrap_or(0) as u64 })),
        ("nextIndex", h!(vm, a, match &vm.o(a[0])?.n { Native::Iter(_, p, _) => *p as u64, _ => 0 })),
        ("remove", h!(vm, a, {
            let (x, src) = match &vm.o(a[0])?.n { Native::Iter(v, p, s) => (v.get(p.wrapping_sub(1)).copied(), *s), _ => (None, 0) };
            if let (Some(x), true) = (x, src != 0) {
                if vm.xget(src, "__view") != 0 { let m = vm.xget(src, "__map") as Ref; let key = if vm.xget(src, "__view") == 3 { vm.xget(x, "k") as Ref } else { x }; if vm.xget(src, "__view") == 2 { let all = map_items(vm, m)?; for (k, v) in all { if v == x { map_remove(vm, m, k)?; break } } } else { map_remove(vm, m, key)?; } }
                else if matches!(vm.o(src)?.n, Native::Map(_)) { map_remove(vm, src, x)?; }
                else { let l = list(vm, src)?; if let Some(i) = l.iter().position(|y| *y == x) { l.remove(i); } }
            }
            0
        })),
        ("set", h!(vm, a, { let (x, src) = match &vm.o(a[0])?.n { Native::Iter(v, p, s) => (v.get(p.wrapping_sub(1)).copied(), *s), _ => (None, 0) }; if let (Some(x), true) = (x, src != 0) { let l = list(vm, src)?; if let Some(i) = l.iter().position(|y| *y == x) { l[i] = a[1]; } } 0 })),
        ("forEachRemaining", h!(vm, a, { let rest = match &mut vm.om(a[0])?.n { Native::Iter(v, p, _) => { let r = v[*p..].to_vec(); *p = v.len(); r } _ => vec![] }; for x in rest { vm.vcall(a[1], "accept", "(Ljava/lang/Object;)V", &[x])?; } 0 })),
    ]);
    vm.reg("Ljava/lang/Iterable;", &[("forEach", h!(vm, a, { let v = items(vm, a[0])?; for x in v { vm.vcall(a[1], "accept", "(Ljava/lang/Object;)V", &[x])?; } 0 }))]);
    // sparse arrays keyed by int
    for cls in ["Landroid/util/SparseArray;", "Landroid/util/SparseIntArray;", "Landroid/util/SparseBooleanArray;", "Landroid/util/LongSparseArray;"] {
        vm.reg(cls, &[
            ("<init>", h!(vm, a, { let m = jmap(vm, a[0])?; m.sorted = true; 0 })),
            ("put", h!(vm, a, { let k = boxed(vm, "Ljava/lang/Integer;", a[1] as u64)?; let wrap = vm.class_name_of(a[0]) != "Landroid/util/SparseArray;"; let v = if wrap { boxed(vm, "Ljava/lang/Integer;", a[2] as u64)? } else { a[2] }; let m = jmap(vm, a[0])?; m.sorted = true; map_put(vm, a[0], k, v)?; 0 })),
            ("append", h!(vm, a, { let k = boxed(vm, "Ljava/lang/Integer;", a[1] as u64)?; let wrap = vm.class_name_of(a[0]) != "Landroid/util/SparseArray;"; let v = if wrap { boxed(vm, "Ljava/lang/Integer;", a[2] as u64)? } else { a[2] }; jmap(vm, a[0])?.sorted = true; map_put(vm, a[0], k, v)?; 0 })),
            ("get", h!(vm, a, {
                let k = boxed(vm, "Ljava/lang/Integer;", a[1] as u64)?;
                let wrap = vm.class_name_of(a[0]) != "Landroid/util/SparseArray;";
                jmap(vm, a[0])?.sorted = true;
                match map_find(vm, a[0], k)? { Some(i) => { let v = jmap(vm, a[0])?.entries[i].unwrap().1; if wrap { prim(vm, v).unwrap_or(0) } else { v as u64 } } None => if a.len() > 2 { a[2] as u64 } else { 0 } }
            })),
            ("delete", h!(vm, a, { let k = boxed(vm, "Ljava/lang/Integer;", a[1] as u64)?; jmap(vm, a[0])?.sorted = true; map_remove(vm, a[0], k)?; 0 })),
            ("remove", h!(vm, a, { let k = boxed(vm, "Ljava/lang/Integer;", a[1] as u64)?; jmap(vm, a[0])?.sorted = true; map_remove(vm, a[0], k)?; 0 })),
            ("size", h!(vm, a, jmap(vm, a[0])?.len as u64)),
            ("keyAt", h!(vm, a, { let v = map_items(vm, a[0])?; prim(vm, v.get(a[1] as usize).map(|e| e.0).unwrap_or(0)).unwrap_or(0) })),
            ("valueAt", h!(vm, a, { let v = map_items(vm, a[0])?; let x = v.get(a[1] as usize).map(|e| e.1).unwrap_or(0); if vm.class_name_of(a[0]) != "Landroid/util/SparseArray;" { prim(vm, x).unwrap_or(0) } else { x as u64 } })),
            ("indexOfKey", h!(vm, a, { let v = map_items(vm, a[0])?; let mut r = -1i32; for (i, e) in v.iter().enumerate() { if prim(vm, e.0) == Some(a[1] as u64) { r = i as i32 } } r as u32 as u64 })),
            ("clear", h!(vm, a, { let m = jmap(vm, a[0])?; m.entries.clear(); m.buckets.clear(); m.len = 0; 0 })),
        ]);
    }
}

// ---------- NavigableMap / NavigableSet ----------
fn nav(vm: &mut Vm, m: Ref, k: Ref, mode: u8) -> VR<Option<(Ref, Ref)>> {
    let items = map_items(vm, m)?;
    let cmp = jmap(vm, m)?.comparator;
    let mut hit = None;
    for (key, v) in items {
        let c = compare(vm, key, k, cmp)?;
        let ok = match mode {
            0 => c >= 0,
            1 => c > 0,
            2 => c <= 0,
            _ => c < 0,
        };
        if ok {
            hit = Some((key, v));
            if mode < 2 {
                break;
            }
        } else if mode >= 2 {
            break;
        }
    }
    Ok(hit)
}
fn sub_range(vm: &mut Vm, m: Ref, lo: Option<(Ref, bool)>, hi: Option<(Ref, bool)>, set: bool) -> VR<Ref> {
    let items = map_items(vm, m)?;
    let cmp = jmap(vm, m)?.comparator;
    let cls = if set { "Ljava/util/TreeSet;" } else { "Ljava/util/TreeMap;" };
    let c = vm.class_named(cls)?;
    let n = super::fw::new_native(vm, c);
    let r = vm.alloc_n(c, n)?;
    jmap(vm, r)?.comparator = cmp;
    for (k, v) in items {
        if let Some((l, inc)) = lo {
            let x = compare(vm, k, l, cmp)?;
            if x < 0 || (x == 0 && !inc) {
                continue;
            }
        }
        if let Some((h, inc)) = hi {
            let x = compare(vm, k, h, cmp)?;
            if x > 0 || (x == 0 && !inc) {
                continue;
            }
        }
        map_put(vm, r, k, v)?;
    }
    Ok(r)
}
fn descending(vm: &mut Vm, m: Ref, set: bool) -> VR<Ref> {
    let mut items = map_items(vm, m)?;
    items.reverse();
    let c = vm.class_named(if set { "Ljava/util/LinkedHashSet;" } else { "Ljava/util/LinkedHashMap;" })?;
    let n = super::fw::new_native(vm, c);
    let r = vm.alloc_n(c, n)?;
    for (k, v) in items {
        map_put(vm, r, k, v)?;
    }
    Ok(r)
}
pub fn register_nav(vm: &mut Vm) {
    for cls in ["Ljava/util/TreeMap;", "Ljava/util/NavigableMap;", "Ljava/util/SortedMap;", "Ljava/util/concurrent/ConcurrentSkipListMap;"] {
        vm.reg(cls, &[
            ("ceilingEntry", h!(vm, a, match nav(vm, a[0], a[1], 0)? { Some((k, v)) => entry(vm, k, v, a[0])? as u64, None => 0 })),
            ("higherEntry", h!(vm, a, match nav(vm, a[0], a[1], 1)? { Some((k, v)) => entry(vm, k, v, a[0])? as u64, None => 0 })),
            ("floorEntry", h!(vm, a, match nav(vm, a[0], a[1], 2)? { Some((k, v)) => entry(vm, k, v, a[0])? as u64, None => 0 })),
            ("lowerEntry", h!(vm, a, match nav(vm, a[0], a[1], 3)? { Some((k, v)) => entry(vm, k, v, a[0])? as u64, None => 0 })),
            ("ceilingKey", h!(vm, a, nav(vm, a[0], a[1], 0)?.map(|e| e.0).unwrap_or(0) as u64)),
            ("higherKey", h!(vm, a, nav(vm, a[0], a[1], 1)?.map(|e| e.0).unwrap_or(0) as u64)),
            ("floorKey", h!(vm, a, nav(vm, a[0], a[1], 2)?.map(|e| e.0).unwrap_or(0) as u64)),
            ("lowerKey", h!(vm, a, nav(vm, a[0], a[1], 3)?.map(|e| e.0).unwrap_or(0) as u64)),
            ("pollFirstEntry", h!(vm, a, match map_items(vm, a[0])?.first().copied() { Some((k, v)) => { map_remove(vm, a[0], k)?; entry(vm, k, v, 0)? as u64 } None => 0 })),
            ("pollLastEntry", h!(vm, a, match map_items(vm, a[0])?.last().copied() { Some((k, v)) => { map_remove(vm, a[0], k)?; entry(vm, k, v, 0)? as u64 } None => 0 })),
            ("headMap(Ljava/lang/Object;)", h!(vm, a, sub_range(vm, a[0], None, Some((a[1], false)), false)? as u64)),
            ("headMap(Ljava/lang/Object;Z)", h!(vm, a, sub_range(vm, a[0], None, Some((a[1], a[2] != 0)), false)? as u64)),
            ("tailMap(Ljava/lang/Object;)", h!(vm, a, sub_range(vm, a[0], Some((a[1], true)), None, false)? as u64)),
            ("tailMap(Ljava/lang/Object;Z)", h!(vm, a, sub_range(vm, a[0], Some((a[1], a[2] != 0)), None, false)? as u64)),
            ("subMap(Ljava/lang/Object;Ljava/lang/Object;)", h!(vm, a, sub_range(vm, a[0], Some((a[1], true)), Some((a[2], false)), false)? as u64)),
            ("subMap(Ljava/lang/Object;ZLjava/lang/Object;Z)", h!(vm, a, sub_range(vm, a[0], Some((a[1], a[2] != 0)), Some((a[3], a[4] != 0)), false)? as u64)),
            ("descendingMap", h!(vm, a, descending(vm, a[0], false)? as u64)),
            ("descendingKeySet", h!(vm, a, descending(vm, a[0], true)? as u64)),
            ("comparator", h!(vm, a, jmap(vm, a[0])?.comparator as u64)),
        ]);
    }
    for cls in ["Ljava/util/TreeSet;", "Ljava/util/NavigableSet;", "Ljava/util/SortedSet;", "Ljava/util/concurrent/ConcurrentSkipListSet;"] {
        vm.reg(cls, &[
            ("ceiling", h!(vm, a, nav(vm, a[0], a[1], 0)?.map(|e| e.0).unwrap_or(0) as u64)),
            ("higher", h!(vm, a, nav(vm, a[0], a[1], 1)?.map(|e| e.0).unwrap_or(0) as u64)),
            ("floor", h!(vm, a, nav(vm, a[0], a[1], 2)?.map(|e| e.0).unwrap_or(0) as u64)),
            ("lower", h!(vm, a, nav(vm, a[0], a[1], 3)?.map(|e| e.0).unwrap_or(0) as u64)),
            ("headSet(Ljava/lang/Object;)", h!(vm, a, sub_range(vm, a[0], None, Some((a[1], false)), true)? as u64)),
            ("headSet(Ljava/lang/Object;Z)", h!(vm, a, sub_range(vm, a[0], None, Some((a[1], a[2] != 0)), true)? as u64)),
            ("tailSet(Ljava/lang/Object;)", h!(vm, a, sub_range(vm, a[0], Some((a[1], true)), None, true)? as u64)),
            ("tailSet(Ljava/lang/Object;Z)", h!(vm, a, sub_range(vm, a[0], Some((a[1], a[2] != 0)), None, true)? as u64)),
            ("subSet(Ljava/lang/Object;Ljava/lang/Object;)", h!(vm, a, sub_range(vm, a[0], Some((a[1], true)), Some((a[2], false)), true)? as u64)),
            ("descendingSet", h!(vm, a, descending(vm, a[0], true)? as u64)),
            ("comparator", h!(vm, a, jmap(vm, a[0])?.comparator as u64)),
        ]);
    }
}

/// Seed bytes from the host clock and address-space entropy; not cryptographic.
fn seed_bytes(b: &mut [u8]) {
    let mut x = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1) ^ (b.as_ptr() as u64);
    for v in b.iter_mut() {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        *v = x as u8;
    }
}
