//! java.lang.reflect over DEX classes (fields, methods, constructors),
//! sun.misc.Unsafe field and array access, and the java.util.concurrent
//! atomic field updaters built on top of it.
use super::jlib::*;
use super::vm::{fatal, Cid, Native, Ref, Vm, VR};

pub struct FieldR {
    pub cls: Cid,
    pub name: String,
    pub ty: String,
    pub flags: u32,
}
crate::host_data!(FieldR);
pub struct MethodR {
    pub cls: Cid,
    pub name: String,
    pub desc: String,
    pub flags: u32,
}
crate::host_data!(MethodR);

fn cid_of(vm: &mut Vm, r: Ref) -> VR<Cid> {
    match vm.o(r)?.n {
        Native::Class(c) => Ok(c),
        _ => fatal("Expected java.lang.Class"),
    }
}
fn type_class(vm: &mut Vm, desc: &str) -> VR<Ref> {
    let c = vm.class_named(desc)?;
    vm.class_obj(c)
}
/// Fields declared by a DEX class: (name, type, access flags).
fn declared_fields(vm: &Vm, c: Cid) -> Vec<(String, String, u32)> {
    let Some((d, ci)) = vm.classes[c as usize].dex else { return vec![] };
    let dex = &vm.dexes[d as usize];
    let cd = &dex.classes[ci as usize];
    cd.sfields.iter().chain(cd.ifields.iter()).map(|(fi, fl)| {
        let f = &dex.fields[*fi as usize];
        (dex.strings[f.name as usize].to_string(), dex.ty(f.ty).to_string(), *fl)
    }).collect()
}
fn field_obj(vm: &mut Vm, c: Cid, name: &str, ty: &str, flags: u32) -> VR<Ref> {
    vm.new_host("Ljava/lang/reflect/Field;", Box::new(FieldR { cls: c, name: name.into(), ty: ty.into(), flags }))
}
fn find_field(vm: &mut Vm, c: Cid, name: &str, public_only: bool) -> VR<Option<Ref>> {
    let mut cur = Some(c);
    while let Some(k) = cur {
        if let Some((n, t, f)) = declared_fields(vm, k).into_iter().find(|x| x.0 == name) {
            if !public_only || f & 1 != 0 {
                return Ok(Some(field_obj(vm, k, &n, &t, f)?));
            }
        }
        if !public_only {
            break;
        }
        cur = vm.classes[k as usize].sup;
    }
    Ok(None)
}
fn fr(vm: &mut Vm, r: Ref) -> VR<(Cid, String, String, u32)> {
    match vm.host::<FieldR>(r) {
        Some(f) => Ok((f.cls, f.name.clone(), f.ty.clone(), f.flags)),
        None => Err(vm.npe("Field")),
    }
}
fn slot_of(vm: &Vm, c: Cid, name: &str) -> Option<u32> {
    let n = vm.syms.find(name)?;
    let mut cur = Some(c);
    while let Some(k) = cur {
        if let Some(s) = vm.classes[k as usize].islots.get(&n) {
            return Some(*s);
        }
        cur = vm.classes[k as usize].sup;
    }
    None
}
pub fn raw_get(vm: &mut Vm, c: Cid, name: &str, is_static: bool, o: Ref) -> VR<u64> {
    if is_static {
        vm.init_class(c)?;
        let n = vm.sym(name);
        return Ok(vm.classes[c as usize].statics.get(&n).copied().unwrap_or(0));
    }
    if o == 0 {
        return Err(vm.npe(name));
    }
    match slot_of(vm, c, name) {
        Some(s) => Ok(vm.o(o)?.f.get(s as usize).copied().unwrap_or(0)),
        None => Ok(vm.xget(o, name)),
    }
}
pub fn raw_set(vm: &mut Vm, c: Cid, name: &str, is_static: bool, o: Ref, v: u64) -> VR<()> {
    if is_static {
        vm.init_class(c)?;
        let n = vm.sym(name);
        vm.classes[c as usize].statics.insert(n, v);
        return Ok(());
    }
    if o == 0 {
        return Err(vm.npe(name));
    }
    match slot_of(vm, c, name) {
        Some(s) => {
            if let Some(x) = vm.om(o)?.f.get_mut(s as usize) {
                *x = v
            }
        }
        None => vm.xset(o, name, v),
    }
    Ok(())
}
fn box_of(vm: &mut Vm, ty: &str, v: u64) -> VR<Ref> {
    let cls = match ty {
        "I" => "Ljava/lang/Integer;",
        "J" => "Ljava/lang/Long;",
        "Z" => "Ljava/lang/Boolean;",
        "F" => "Ljava/lang/Float;",
        "D" => "Ljava/lang/Double;",
        "B" => "Ljava/lang/Byte;",
        "S" => "Ljava/lang/Short;",
        "C" => "Ljava/lang/Character;",
        _ => return Ok(v as Ref),
    };
    let v = match ty {
        "J" | "D" => v,
        _ => v & 0xffff_ffff,
    };
    boxed(vm, cls, v)
}
fn unbox(vm: &mut Vm, ty: &str, r: Ref) -> VR<u64> {
    if !matches!(ty, "I" | "J" | "Z" | "F" | "D" | "B" | "S" | "C") {
        return Ok(r as u64);
    }
    if r == 0 {
        return Err(vm.throw("Ljava/lang/IllegalArgumentException;", "null for primitive"));
    }
    let v = prim(vm, r).unwrap_or(0);
    // widen between boxed kinds the way Field.set does
    let src = vm.class_name_of(r);
    Ok(match (ty, src.as_str()) {
        ("J", "Ljava/lang/Integer;" | "Ljava/lang/Short;" | "Ljava/lang/Byte;") => v as u32 as i32 as i64 as u64,
        ("F", "Ljava/lang/Integer;") => (v as u32 as i32 as f32).to_bits() as u64,
        ("D", "Ljava/lang/Float;") => (f32::from_bits(v as u32) as f64).to_bits(),
        ("D", "Ljava/lang/Integer;") => (v as u32 as i32 as f64).to_bits(),
        ("D", "Ljava/lang/Long;") => (v as i64 as f64).to_bits(),
        _ => v,
    })
}
fn params(desc: &str) -> Vec<String> {
    let inner = desc.trim_start_matches('(').split(')').next().unwrap_or("");
    let b = inner.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        let s = i;
        while b[i] == b'[' {
            i += 1
        }
        if b[i] == b'L' {
            while b[i] != b';' {
                i += 1
            }
        }
        i += 1;
        out.push(inner[s..i].to_string());
    }
    out
}
fn methods_of(vm: &mut Vm, c: Cid, ctor: bool) -> Vec<(String, String, u32)> {
    let ms: Vec<_> = vm.classes[c as usize].methods.iter().map(|(k, m)| (*k, *m)).collect();
    let mut out = vec![];
    for ((n, d), m) in ms {
        let name = vm.name(n).to_string();
        if (name == "<init>") != ctor || name == "<clinit>" {
            continue;
        }
        let mi = &vm.methods[m as usize];
        if mi.cls != c {
            continue;
        }
        out.push((name, vm.name(d).to_string(), mi.flags));
    }
    out.sort();
    out
}
fn method_obj(vm: &mut Vm, c: Cid, name: &str, desc: &str, flags: u32) -> VR<Ref> {
    let cls = if name == "<init>" { "Ljava/lang/reflect/Constructor;" } else { "Ljava/lang/reflect/Method;" };
    vm.new_host(cls, Box::new(MethodR { cls: c, name: name.into(), desc: desc.into(), flags }))
}
fn class_array_desc(vm: &mut Vm, arr: Ref) -> VR<Vec<String>> {
    if arr == 0 {
        return Ok(vec![]);
    }
    let items = vm.arr(arr)?.len();
    let mut out = vec![];
    for i in 0..items {
        let r = vm.arr(arr)?.get(i).unwrap_or(0) as Ref;
        let c = cid_of(vm, r)?;
        out.push(vm.cname(c).to_string());
    }
    Ok(out)
}
fn find_method(vm: &mut Vm, c: Cid, name: &str, ps: &[String], public_only: bool) -> VR<Option<Ref>> {
    let mut cur = Some(c);
    while let Some(k) = cur {
        for (n, d, f) in methods_of(vm, k, name == "<init>") {
            if n == name && params(&d) == ps && (!public_only || f & 1 != 0) {
                return Ok(Some(method_obj(vm, k, &n, &d, f)?));
            }
        }
        if !public_only || name == "<init>" {
            break;
        }
        cur = vm.classes[k as usize].sup;
    }
    // framework classes: offer a handle that dispatches through the shims
    if vm.classes[c as usize].fw && name != "<init>" {
        let key = format!("{}.{name}(", vm.cname(c));
        if vm.hosts.keys().any(|k| k.starts_with(&key) || k == &format!("{}.{name}", vm.cname(c))) {
            let desc = format!("({})V", ps.concat());
            return Ok(Some(method_obj(vm, c, name, &desc, 1 | FW_SHIM)?));
        }
    }
    Ok(None)
}
fn mr(vm: &mut Vm, r: Ref) -> VR<(Cid, String, String, u32)> {
    match vm.host::<MethodR>(r) {
        Some(m) => Ok((m.cls, m.name.clone(), m.desc.clone(), m.flags)),
        None => Err(vm.npe("Method")),
    }
}
/// Marks a reflective handle onto a framework shim whose static-ness and return type are unknown.
const FW_SHIM: u32 = 0x1000_0000;
fn invoke(vm: &mut Vm, m: Ref, obj: Ref, args: Ref) -> VR<u64> {
    let (c, name, desc, flags) = mr(vm, m)?;
    let ps = params(&desc);
    let mut words: Vec<u32> = vec![];
    for (i, p) in ps.iter().enumerate() {
        let a = if args == 0 { 0 } else { vm.arr(args)?.get(i).unwrap_or(0) as Ref };
        let v = unbox(vm, p, a)?;
        if p == "J" || p == "D" {
            words.push(v as u32);
            words.push((v >> 32) as u32);
        } else {
            words.push(v as u32);
        }
    }
    let ret = desc.rsplit(')').next().unwrap_or("V").to_string();
    let r = if name == "<init>" {
        vm.init_class(c)?;
        let nat = super::fw::new_native(vm, c);
        let o = vm.alloc_n(c, nat)?;
        vm.vcall(o, "<init>", &desc, &words).map_err(|e| wrap(vm, e))?;
        return Ok(o as u64);
    } else if flags & FW_SHIM != 0 {
        // Static when no receiver is given; an object result is passed through as-is.
        let cls = vm.cname(c).to_string();
        let r = if obj == 0 { vm.scall(&cls, &name, &desc, &words) } else { vm.vcall(obj, &name, &desc, &words) }.map_err(|e| wrap(vm, e))?;
        return Ok(if r != 0 && r <= u32::MAX as u64 && vm.cls_of(r as Ref).is_some() { r } else { 0 });
    } else if flags & 8 != 0 {
        let cls = vm.cname(c).to_string();
        vm.scall(&cls, &name, &desc, &words).map_err(|e| wrap(vm, e))?
    } else {
        if obj == 0 {
            return Err(vm.npe(&name));
        }
        vm.vcall(obj, &name, &desc, &words).map_err(|e| wrap(vm, e))?
    };
    if ret == "V" {
        return Ok(0);
    }
    Ok(box_of(vm, &ret, r)? as u64)
}
fn wrap(vm: &mut Vm, e: super::vm::Ex) -> super::vm::Ex {
    match e {
        super::vm::Ex::Throw(t) => match vm.make_throwable("Ljava/lang/reflect/InvocationTargetException;", "") {
            Ok(w) => {
                vm.xset(w, "cause", t as u64);
                vm.xset(w, "target", t as u64);
                super::vm::Ex::Throw(w)
            }
            Err(e) => e,
        },
        e => e,
    }
}
fn modifiers_str(f: u32) -> String {
    let mut v = vec![];
    if f & 1 != 0 {
        v.push("public")
    }
    if f & 2 != 0 {
        v.push("private")
    }
    if f & 4 != 0 {
        v.push("protected")
    }
    if f & 8 != 0 {
        v.push("static")
    }
    if f & 16 != 0 {
        v.push("final")
    }
    v.join(" ")
}

// Unsafe offsets: instance and static fields get stable ids; arrays use the index.
const ARRAY_BASE: u64 = 16;
fn unsafe_field(vm: &mut Vm, off: u64) -> Option<(Cid, String, bool)> {
    let st = super::droid::st(vm);
    st.unsafe_fields.get(off as usize).cloned()
}
fn unsafe_get(vm: &mut Vm, o: Ref, off: u64) -> VR<u64> {
    if o != 0 && vm.arr(o).is_ok() && off >= ARRAY_BASE {
        let i = (off - ARRAY_BASE) as usize;
        return Ok(vm.arr(o)?.get(i).unwrap_or(0));
    }
    let Some((c, n, s)) = unsafe_field(vm, off) else { return fatal("Unsafe: bad field offset") };
    raw_get(vm, c, &n, s, o)
}
fn unsafe_put(vm: &mut Vm, o: Ref, off: u64, v: u64) -> VR<()> {
    if o != 0 && vm.arr(o).is_ok() && off >= ARRAY_BASE {
        let i = (off - ARRAY_BASE) as usize;
        vm.arr_mut(o)?.set(i, v);
        return Ok(());
    }
    let Some((c, n, s)) = unsafe_field(vm, off) else { return fatal("Unsafe: bad field offset") };
    raw_set(vm, c, &n, s, o, v)
}
fn field_offset(vm: &mut Vm, f: Ref) -> VR<u64> {
    let (c, n, _, fl) = fr(vm, f)?;
    let key = (c, n, fl & 8 != 0);
    let st = super::droid::st(vm);
    if let Some(i) = st.unsafe_fields.iter().position(|x| *x == key) {
        return Ok(i as u64);
    }
    st.unsafe_fields.push(key);
    Ok(st.unsafe_fields.len() as u64 - 1)
}
fn wide(a: &[u32], i: usize) -> u64 {
    a[i] as u64 | ((a[i + 1] as u64) << 32)
}
/// Updaters: AtomicInteger/Long/ReferenceFieldUpdater.newUpdater(Class, [Class,] String).
fn new_updater(vm: &mut Vm, cls: Ref, name: Ref, kind: &str) -> VR<Ref> {
    let c = cid_of(vm, cls)?;
    let n = sarg(vm, name)?.to_string();
    let Some(f) = find_field(vm, c, &n, false)? else {
        return Err(vm.throw("Ljava/lang/RuntimeException;", &format!("java.lang.NoSuchFieldException: {n}")));
    };
    let off = field_offset(vm, f)?;
    let r = vm.alloc(kind)?;
    vm.xset(r, "off", off);
    Ok(r)
}

pub fn register(vm: &mut Vm) {
    vm.reg("Ljava/lang/Class;", &[
        ("getDeclaredFields", h!(vm, a, {
            let c = cid_of(vm, a[0])?;
            let fs = declared_fields(vm, c);
            let mut v = vec![];
            for (n, t, f) in fs { v.push(field_obj(vm, c, &n, &t, f)?) }
            vm.ref_array("[Ljava/lang/reflect/Field;", v)? as u64
        })),
        ("getFields", h!(vm, a, {
            let c = cid_of(vm, a[0])?;
            let mut v = vec![];
            let mut cur = Some(c);
            while let Some(k) = cur { for (n, t, f) in declared_fields(vm, k) { if f & 1 != 0 { v.push(field_obj(vm, k, &n, &t, f)?) } } cur = vm.classes[k as usize].sup; }
            vm.ref_array("[Ljava/lang/reflect/Field;", v)? as u64
        })),
        ("getDeclaredField", h!(vm, a, {
            let c = cid_of(vm, a[0])?;
            let n = sarg(vm, a[1])?.to_string();
            if vm.cname(c) == "Lsun/misc/Unsafe;" && (n == "theUnsafe" || n == "THE_ONE") {
                return Ok(field_obj(vm, c, "theUnsafe", "Lsun/misc/Unsafe;", 0x1a)? as u64);
            }
            match find_field(vm, c, &n, false)? { Some(f) => f as u64, None => return Err(vm.throw("Ljava/lang/NoSuchFieldException;", &n)) }
        })),
        ("getField", h!(vm, a, {
            let c = cid_of(vm, a[0])?;
            let n = sarg(vm, a[1])?.to_string();
            match find_field(vm, c, &n, true)? { Some(f) => f as u64, None => return Err(vm.throw("Ljava/lang/NoSuchFieldException;", &n)) }
        })),
        ("getDeclaredMethods", h!(vm, a, {
            let c = cid_of(vm, a[0])?;
            let ms = methods_of(vm, c, false);
            let mut v = vec![];
            for (n, d, f) in ms { v.push(method_obj(vm, c, &n, &d, f)?) }
            vm.ref_array("[Ljava/lang/reflect/Method;", v)? as u64
        })),
        ("getMethods", h!(vm, a, {
            let c = cid_of(vm, a[0])?;
            let mut v = vec![];
            let mut cur = Some(c);
            while let Some(k) = cur { for (n, d, f) in methods_of(vm, k, false) { if f & 1 != 0 { v.push(method_obj(vm, k, &n, &d, f)?) } } cur = vm.classes[k as usize].sup; }
            vm.ref_array("[Ljava/lang/reflect/Method;", v)? as u64
        })),
        ("getDeclaredConstructors", h!(vm, a, {
            let c = cid_of(vm, a[0])?;
            let ms = methods_of(vm, c, true);
            let mut v = vec![];
            for (n, d, f) in ms { v.push(method_obj(vm, c, &n, &d, f)?) }
            if v.is_empty() && vm.classes[c as usize].fw { v.push(method_obj(vm, c, "<init>", "()V", 1)?) }
            vm.ref_array("[Ljava/lang/reflect/Constructor;", v)? as u64
        })),
        ("getConstructors", h!(vm, a, {
            let c = cid_of(vm, a[0])?;
            let ms = methods_of(vm, c, true);
            let mut v = vec![];
            for (n, d, f) in ms { if f & 1 != 0 { v.push(method_obj(vm, c, &n, &d, f)?) } }
            vm.ref_array("[Ljava/lang/reflect/Constructor;", v)? as u64
        })),
        ("getDeclaredMethod", h!(vm, a, {
            let c = cid_of(vm, a[0])?;
            let n = sarg(vm, a[1])?.to_string();
            let ps = class_array_desc(vm, *a.get(2).unwrap_or(&0))?;
            match find_method(vm, c, &n, &ps, false)? { Some(m) => m as u64, None => return Err(vm.throw("Ljava/lang/NoSuchMethodException;", &n)) }
        })),
        ("getMethod", h!(vm, a, {
            let c = cid_of(vm, a[0])?;
            let n = sarg(vm, a[1])?.to_string();
            let ps = class_array_desc(vm, *a.get(2).unwrap_or(&0))?;
            match find_method(vm, c, &n, &ps, true)? { Some(m) => m as u64, None => return Err(vm.throw("Ljava/lang/NoSuchMethodException;", &n)) }
        })),
        ("getDeclaredConstructor", h!(vm, a, {
            let c = cid_of(vm, a[0])?;
            let ps = class_array_desc(vm, *a.get(1).unwrap_or(&0))?;
            match find_method(vm, c, "<init>", &ps, false)? {
                Some(m) => m as u64,
                None if vm.classes[c as usize].fw || ps.is_empty() => method_obj(vm, c, "<init>", &format!("({})V", ps.concat()), 1)? as u64,
                None => return Err(vm.throw("Ljava/lang/NoSuchMethodException;", "<init>")),
            }
        })),
        ("getConstructor", h!(vm, a, {
            let c = cid_of(vm, a[0])?;
            let ps = class_array_desc(vm, *a.get(1).unwrap_or(&0))?;
            match find_method(vm, c, "<init>", &ps, false)? {
                Some(m) => m as u64,
                None if vm.classes[c as usize].fw || ps.is_empty() => method_obj(vm, c, "<init>", &format!("({})V", ps.concat()), 1)? as u64,
                None => return Err(vm.throw("Ljava/lang/NoSuchMethodException;", "<init>")),
            }
        })),
    ]);
    vm.reg("Ljava/lang/reflect/Field;", &[
        ("getName", h!(vm, a, { let n = fr(vm, a[0])?.1; vm.str(&n)? as u64 })),
        ("getType", h!(vm, a, { let t = fr(vm, a[0])?.2; type_class(vm, &t)? as u64 })),
        ("getGenericType", h!(vm, a, { let t = fr(vm, a[0])?.2; type_class(vm, &t)? as u64 })),
        ("getDeclaringClass", h!(vm, a, { let c = fr(vm, a[0])?.0; vm.class_obj(c)? as u64 })),
        ("getModifiers", h!(vm, a, (fr(vm, a[0])?.3 & 0xffff) as u64)),
        ("isSynthetic", h!(vm, a, (fr(vm, a[0])?.3 & 0x1000 != 0) as u64)),
        ("isEnumConstant", h!(vm, a, (fr(vm, a[0])?.3 & 0x4000 != 0) as u64)),
        ("setAccessible", h!(vm, a, 0)),
        ("isAccessible", h!(vm, a, 1)),
        ("trySetAccessible", h!(vm, a, 1)),
        ("getAnnotation", h!(vm, a, 0)),
        ("getDeclaredAnnotations", h!(vm, a, vm.ref_array("[Ljava/lang/annotation/Annotation;", vec![])? as u64)),
        ("getAnnotations", h!(vm, a, vm.ref_array("[Ljava/lang/annotation/Annotation;", vec![])? as u64)),
        ("isAnnotationPresent", h!(vm, a, 0)),
        ("toString", h!(vm, a, { let (c, n, t, f) = fr(vm, a[0])?; let cn = vm.cname(c).trim_start_matches('L').trim_end_matches(';').replace('/', "."); let s = format!("{} {} {cn}.{n}", modifiers_str(f), t); vm.str(s.trim())? as u64 })),
        ("get", h!(vm, a, {
            let (c, n, t, f) = fr(vm, a[0])?;
            if vm.cname(c) == "Lsun/misc/Unsafe;" { let r = vm.alloc("Lsun/misc/Unsafe;")?; return Ok(r as u64) }
            let v = raw_get(vm, c, &n, f & 8 != 0, a[1])?;
            box_of(vm, &t, v)? as u64
        })),
        ("set", h!(vm, a, { let (c, n, t, f) = fr(vm, a[0])?; let v = unbox(vm, &t, a[2])?; raw_set(vm, c, &n, f & 8 != 0, a[1], v)?; 0 })),
        ("getInt", h!(vm, a, { let (c, n, _, f) = fr(vm, a[0])?; raw_get(vm, c, &n, f & 8 != 0, a[1])? & 0xffff_ffff })),
        ("getBoolean", h!(vm, a, { let (c, n, _, f) = fr(vm, a[0])?; raw_get(vm, c, &n, f & 8 != 0, a[1])? & 1 })),
        ("getFloat", h!(vm, a, { let (c, n, _, f) = fr(vm, a[0])?; raw_get(vm, c, &n, f & 8 != 0, a[1])? & 0xffff_ffff })),
        ("getLong", h!(vm, a, { let (c, n, _, f) = fr(vm, a[0])?; raw_get(vm, c, &n, f & 8 != 0, a[1])? })),
        ("getDouble", h!(vm, a, { let (c, n, _, f) = fr(vm, a[0])?; raw_get(vm, c, &n, f & 8 != 0, a[1])? })),
        ("setInt", h!(vm, a, { let (c, n, _, f) = fr(vm, a[0])?; raw_set(vm, c, &n, f & 8 != 0, a[1], a[2] as u64)?; 0 })),
        ("setBoolean", h!(vm, a, { let (c, n, _, f) = fr(vm, a[0])?; raw_set(vm, c, &n, f & 8 != 0, a[1], a[2] as u64 & 1)?; 0 })),
        ("setFloat", h!(vm, a, { let (c, n, _, f) = fr(vm, a[0])?; raw_set(vm, c, &n, f & 8 != 0, a[1], a[2] as u64)?; 0 })),
        ("setLong", h!(vm, a, { let (c, n, _, f) = fr(vm, a[0])?; raw_set(vm, c, &n, f & 8 != 0, a[1], wide(a, 2))?; 0 })),
        ("setDouble", h!(vm, a, { let (c, n, _, f) = fr(vm, a[0])?; raw_set(vm, c, &n, f & 8 != 0, a[1], wide(a, 2))?; 0 })),
    ]);
    let method_api: Vec<(&str, super::vm::HostFn)> = vec![
        ("getName", h!(vm, a, { let (c, n, _, _) = mr(vm, a[0])?; let n = if n == "<init>" { vm.cname(c).trim_start_matches('L').trim_end_matches(';').replace('/', ".") } else { n }; vm.str(&n)? as u64 })),
        ("getReturnType", h!(vm, a, { let d = mr(vm, a[0])?.2; let r = d.rsplit(')').next().unwrap_or("V").to_string(); type_class(vm, &r)? as u64 })),
        ("getGenericReturnType", h!(vm, a, { let d = mr(vm, a[0])?.2; let r = d.rsplit(')').next().unwrap_or("V").to_string(); type_class(vm, &r)? as u64 })),
        ("getParameterTypes", h!(vm, a, { let d = mr(vm, a[0])?.2; let mut v = vec![]; for p in params(&d) { v.push(type_class(vm, &p)?) } vm.ref_array("[Ljava/lang/Class;", v)? as u64 })),
        ("getGenericParameterTypes", h!(vm, a, { let d = mr(vm, a[0])?.2; let mut v = vec![]; for p in params(&d) { v.push(type_class(vm, &p)?) } vm.ref_array("[Ljava/lang/reflect/Type;", v)? as u64 })),
        ("getParameterCount", h!(vm, a, { let d = mr(vm, a[0])?.2; params(&d).len() as u64 })),
        ("getDeclaringClass", h!(vm, a, { let c = mr(vm, a[0])?.0; vm.class_obj(c)? as u64 })),
        ("getModifiers", h!(vm, a, (mr(vm, a[0])?.3 & 0xffff) as u64)),
        ("isVarArgs", h!(vm, a, (mr(vm, a[0])?.3 & 0x80 != 0) as u64)),
        ("isSynthetic", h!(vm, a, (mr(vm, a[0])?.3 & 0x1000 != 0) as u64)),
        ("isBridge", h!(vm, a, (mr(vm, a[0])?.3 & 0x40 != 0) as u64)),
        ("isDefault", h!(vm, a, 0)),
        ("setAccessible", h!(vm, a, 0)),
        ("isAccessible", h!(vm, a, 1)),
        ("getAnnotation", h!(vm, a, 0)),
        ("isAnnotationPresent", h!(vm, a, 0)),
        ("getDeclaredAnnotations", h!(vm, a, vm.ref_array("[Ljava/lang/annotation/Annotation;", vec![])? as u64)),
        ("getParameterAnnotations", h!(vm, a, { let d = mr(vm, a[0])?.2; let n = params(&d).len(); let mut v = vec![]; for _ in 0..n { v.push(vm.ref_array("[Ljava/lang/annotation/Annotation;", vec![])?) } vm.ref_array("[[Ljava/lang/annotation/Annotation;", v)? as u64 })),
        ("getExceptionTypes", h!(vm, a, vm.ref_array("[Ljava/lang/Class;", vec![])? as u64)),
        ("invoke", h!(vm, a, invoke(vm, a[0], a[1], *a.get(2).unwrap_or(&0))?)),
        ("newInstance", h!(vm, a, invoke(vm, a[0], 0, *a.get(1).unwrap_or(&0))?)),
        ("toString", h!(vm, a, { let (c, n, d, f) = mr(vm, a[0])?; let cn = vm.cname(c).trim_start_matches('L').trim_end_matches(';').replace('/', "."); let s = format!("{} {cn}.{n}{d}", modifiers_str(f)); vm.str(s.trim())? as u64 })),
        ("hashCode", h!(vm, a, { let (c, n, _, _) = mr(vm, a[0])?; (jhash(&n) ^ c as i32) as u32 as u64 })),
        ("equals", h!(vm, a, { if a[1] == 0 || vm.host::<MethodR>(a[1]).is_none() { 0 } else { (mr(vm, a[0])?.0 == mr(vm, a[1])?.0 && mr(vm, a[0])?.1 == mr(vm, a[1])?.1 && mr(vm, a[0])?.2 == mr(vm, a[1])?.2) as u64 } })),
    ];
    vm.reg("Ljava/lang/reflect/Method;", &method_api);
    vm.reg("Ljava/lang/reflect/Constructor;", &method_api);
    vm.reg("Ljava/lang/reflect/Modifier;", &[
        ("isStatic", h!(vm, a, (a[0] & 8 != 0) as u64)),
        ("isPublic", h!(vm, a, (a[0] & 1 != 0) as u64)),
        ("isPrivate", h!(vm, a, (a[0] & 2 != 0) as u64)),
        ("isProtected", h!(vm, a, (a[0] & 4 != 0) as u64)),
        ("isFinal", h!(vm, a, (a[0] & 16 != 0) as u64)),
        ("isAbstract", h!(vm, a, (a[0] & 0x400 != 0) as u64)),
        ("isInterface", h!(vm, a, (a[0] & 0x200 != 0) as u64)),
        ("isTransient", h!(vm, a, (a[0] & 0x80 != 0) as u64)),
        ("isVolatile", h!(vm, a, (a[0] & 0x40 != 0) as u64)),
        ("isSynchronized", h!(vm, a, (a[0] & 0x20 != 0) as u64)),
        ("isNative", h!(vm, a, (a[0] & 0x100 != 0) as u64)),
        ("toString", h!(vm, a, vm.str(&modifiers_str(a[0]))? as u64)),
    ]);
    vm.reg("Lsun/misc/Unsafe;", &[
        ("objectFieldOffset", h!(vm, a, field_offset(vm, a[1])?)),
        ("staticFieldOffset", h!(vm, a, field_offset(vm, a[1])?)),
        ("staticFieldBase", h!(vm, a, 0)),
        ("arrayBaseOffset", h!(vm, a, ARRAY_BASE as u32 as u64)),
        ("arrayIndexScale", h!(vm, a, 1)),
        ("addressSize", h!(vm, a, 8)),
        ("pageSize", h!(vm, a, 4096)),
        ("getInt", h!(vm, a, unsafe_get(vm, a[1], wide(a, 2))? & 0xffff_ffff)),
        ("getIntVolatile", h!(vm, a, unsafe_get(vm, a[1], wide(a, 2))? & 0xffff_ffff)),
        ("getLong", h!(vm, a, unsafe_get(vm, a[1], wide(a, 2))?)),
        ("getLongVolatile", h!(vm, a, unsafe_get(vm, a[1], wide(a, 2))?)),
        ("getObject", h!(vm, a, unsafe_get(vm, a[1], wide(a, 2))? & 0xffff_ffff)),
        ("getObjectVolatile", h!(vm, a, unsafe_get(vm, a[1], wide(a, 2))? & 0xffff_ffff)),
        ("getBoolean", h!(vm, a, unsafe_get(vm, a[1], wide(a, 2))? & 1)),
        ("getByte", h!(vm, a, unsafe_get(vm, a[1], wide(a, 2))? & 0xffff_ffff)),
        ("getFloat", h!(vm, a, unsafe_get(vm, a[1], wide(a, 2))? & 0xffff_ffff)),
        ("getDouble", h!(vm, a, unsafe_get(vm, a[1], wide(a, 2))?)),
        ("putInt", h!(vm, a, { unsafe_put(vm, a[1], wide(a, 2), a[4] as u64)?; 0 })),
        ("putIntVolatile", h!(vm, a, { unsafe_put(vm, a[1], wide(a, 2), a[4] as u64)?; 0 })),
        ("putOrderedInt", h!(vm, a, { unsafe_put(vm, a[1], wide(a, 2), a[4] as u64)?; 0 })),
        ("putLong", h!(vm, a, { unsafe_put(vm, a[1], wide(a, 2), wide(a, 4))?; 0 })),
        ("putLongVolatile", h!(vm, a, { unsafe_put(vm, a[1], wide(a, 2), wide(a, 4))?; 0 })),
        ("putOrderedLong", h!(vm, a, { unsafe_put(vm, a[1], wide(a, 2), wide(a, 4))?; 0 })),
        ("putObject", h!(vm, a, { unsafe_put(vm, a[1], wide(a, 2), a[4] as u64)?; 0 })),
        ("putObjectVolatile", h!(vm, a, { unsafe_put(vm, a[1], wide(a, 2), a[4] as u64)?; 0 })),
        ("putOrderedObject", h!(vm, a, { unsafe_put(vm, a[1], wide(a, 2), a[4] as u64)?; 0 })),
        ("putBoolean", h!(vm, a, { unsafe_put(vm, a[1], wide(a, 2), a[4] as u64 & 1)?; 0 })),
        ("putByte", h!(vm, a, { unsafe_put(vm, a[1], wide(a, 2), a[4] as u64)?; 0 })),
        ("putFloat", h!(vm, a, { unsafe_put(vm, a[1], wide(a, 2), a[4] as u64)?; 0 })),
        ("putDouble", h!(vm, a, { unsafe_put(vm, a[1], wide(a, 2), wide(a, 4))?; 0 })),
        ("compareAndSwapInt", h!(vm, a, { let off = wide(a, 2); let cur = unsafe_get(vm, a[1], off)? as u32; if cur == a[4] { unsafe_put(vm, a[1], off, a[5] as u64)?; 1 } else { 0 } })),
        ("compareAndSwapLong", h!(vm, a, { let off = wide(a, 2); let cur = unsafe_get(vm, a[1], off)?; if cur == wide(a, 4) { unsafe_put(vm, a[1], off, wide(a, 6))?; 1 } else { 0 } })),
        ("compareAndSwapObject", h!(vm, a, { let off = wide(a, 2); let cur = unsafe_get(vm, a[1], off)? as u32; if cur == a[4] { unsafe_put(vm, a[1], off, a[5] as u64)?; 1 } else { 0 } })),
        ("getAndAddInt", h!(vm, a, { let off = wide(a, 2); let cur = unsafe_get(vm, a[1], off)? as u32; unsafe_put(vm, a[1], off, cur.wrapping_add(a[4]) as u64)?; cur as u64 })),
        ("getAndAddLong", h!(vm, a, { let off = wide(a, 2); let cur = unsafe_get(vm, a[1], off)?; unsafe_put(vm, a[1], off, cur.wrapping_add(wide(a, 4)))?; cur })),
        ("getAndSetInt", h!(vm, a, { let off = wide(a, 2); let cur = unsafe_get(vm, a[1], off)?; unsafe_put(vm, a[1], off, a[4] as u64)?; cur & 0xffff_ffff })),
        ("getAndSetLong", h!(vm, a, { let off = wide(a, 2); let cur = unsafe_get(vm, a[1], off)?; unsafe_put(vm, a[1], off, wide(a, 4))?; cur })),
        ("getAndSetObject", h!(vm, a, { let off = wide(a, 2); let cur = unsafe_get(vm, a[1], off)?; unsafe_put(vm, a[1], off, a[4] as u64)?; cur & 0xffff_ffff })),
        ("allocateInstance", h!(vm, a, { let c = cid_of(vm, a[1])?; vm.init_class(c)?; let n = super::fw::new_native(vm, c); vm.alloc_n(c, n)? as u64 })),
        ("ensureClassInitialized", h!(vm, a, { let c = cid_of(vm, a[1])?; vm.init_class(c)?; 0 })),
        ("shouldBeInitialized", h!(vm, a, 0)),
        ("loadFence", h!(vm, a, 0)),
        ("storeFence", h!(vm, a, 0)),
        ("fullFence", h!(vm, a, 0)),
        ("park", h!(vm, a, 0)),
        ("unpark", h!(vm, a, 0)),
        ("throwException", h!(vm, a, return Err(super::vm::Ex::Throw(a[1])))),
    ]);
    vm.reg("Ljava/util/concurrent/atomic/AtomicIntegerFieldUpdater;", &[
        ("newUpdater", h!(vm, a, new_updater(vm, a[0], a[1], "Ljava/util/concurrent/atomic/AtomicIntegerFieldUpdater;")? as u64)),
        ("get", h!(vm, a, unsafe_get(vm, a[1], vm.xget(a[0], "off"))? & 0xffff_ffff)),
        ("set", h!(vm, a, { let o = vm.xget(a[0], "off"); unsafe_put(vm, a[1], o, a[2] as u64)?; 0 })),
        ("lazySet", h!(vm, a, { let o = vm.xget(a[0], "off"); unsafe_put(vm, a[1], o, a[2] as u64)?; 0 })),
        ("compareAndSet", h!(vm, a, { let o = vm.xget(a[0], "off"); let c = unsafe_get(vm, a[1], o)? as u32; if c == a[2] { unsafe_put(vm, a[1], o, a[3] as u64)?; 1 } else { 0 } })),
        ("weakCompareAndSet", h!(vm, a, { let o = vm.xget(a[0], "off"); let c = unsafe_get(vm, a[1], o)? as u32; if c == a[2] { unsafe_put(vm, a[1], o, a[3] as u64)?; 1 } else { 0 } })),
        ("getAndSet", h!(vm, a, { let o = vm.xget(a[0], "off"); let c = unsafe_get(vm, a[1], o)?; unsafe_put(vm, a[1], o, a[2] as u64)?; c & 0xffff_ffff })),
        ("getAndIncrement", h!(vm, a, { let o = vm.xget(a[0], "off"); let c = unsafe_get(vm, a[1], o)? as u32; unsafe_put(vm, a[1], o, c.wrapping_add(1) as u64)?; c as u64 })),
        ("getAndDecrement", h!(vm, a, { let o = vm.xget(a[0], "off"); let c = unsafe_get(vm, a[1], o)? as u32; unsafe_put(vm, a[1], o, c.wrapping_sub(1) as u64)?; c as u64 })),
        ("getAndAdd", h!(vm, a, { let o = vm.xget(a[0], "off"); let c = unsafe_get(vm, a[1], o)? as u32; unsafe_put(vm, a[1], o, c.wrapping_add(a[2]) as u64)?; c as u64 })),
        ("incrementAndGet", h!(vm, a, { let o = vm.xget(a[0], "off"); let c = (unsafe_get(vm, a[1], o)? as u32).wrapping_add(1); unsafe_put(vm, a[1], o, c as u64)?; c as u64 })),
        ("decrementAndGet", h!(vm, a, { let o = vm.xget(a[0], "off"); let c = (unsafe_get(vm, a[1], o)? as u32).wrapping_sub(1); unsafe_put(vm, a[1], o, c as u64)?; c as u64 })),
        ("addAndGet", h!(vm, a, { let o = vm.xget(a[0], "off"); let c = (unsafe_get(vm, a[1], o)? as u32).wrapping_add(a[2]); unsafe_put(vm, a[1], o, c as u64)?; c as u64 })),
    ]);
    vm.reg("Ljava/util/concurrent/atomic/AtomicLongFieldUpdater;", &[
        ("newUpdater", h!(vm, a, new_updater(vm, a[0], a[1], "Ljava/util/concurrent/atomic/AtomicLongFieldUpdater;")? as u64)),
        ("get", h!(vm, a, unsafe_get(vm, a[1], vm.xget(a[0], "off"))?)),
        ("set", h!(vm, a, { let o = vm.xget(a[0], "off"); unsafe_put(vm, a[1], o, wide(a, 2))?; 0 })),
        ("lazySet", h!(vm, a, { let o = vm.xget(a[0], "off"); unsafe_put(vm, a[1], o, wide(a, 2))?; 0 })),
        ("compareAndSet", h!(vm, a, { let o = vm.xget(a[0], "off"); let c = unsafe_get(vm, a[1], o)?; if c == wide(a, 2) { unsafe_put(vm, a[1], o, wide(a, 4))?; 1 } else { 0 } })),
        ("getAndIncrement", h!(vm, a, { let o = vm.xget(a[0], "off"); let c = unsafe_get(vm, a[1], o)?; unsafe_put(vm, a[1], o, c.wrapping_add(1))?; c })),
        ("incrementAndGet", h!(vm, a, { let o = vm.xget(a[0], "off"); let c = unsafe_get(vm, a[1], o)?.wrapping_add(1); unsafe_put(vm, a[1], o, c)?; c })),
        ("getAndAdd", h!(vm, a, { let o = vm.xget(a[0], "off"); let c = unsafe_get(vm, a[1], o)?; unsafe_put(vm, a[1], o, c.wrapping_add(wide(a, 2)))?; c })),
        ("addAndGet", h!(vm, a, { let o = vm.xget(a[0], "off"); let c = unsafe_get(vm, a[1], o)?.wrapping_add(wide(a, 2)); unsafe_put(vm, a[1], o, c)?; c })),
        ("decrementAndGet", h!(vm, a, { let o = vm.xget(a[0], "off"); let c = unsafe_get(vm, a[1], o)?.wrapping_sub(1); unsafe_put(vm, a[1], o, c)?; c })),
        ("getAndDecrement", h!(vm, a, { let o = vm.xget(a[0], "off"); let c = unsafe_get(vm, a[1], o)?; unsafe_put(vm, a[1], o, c.wrapping_sub(1))?; c })),
    ]);
    vm.reg("Ljava/util/concurrent/atomic/AtomicReferenceFieldUpdater;", &[
        ("newUpdater", h!(vm, a, new_updater(vm, a[0], a[2], "Ljava/util/concurrent/atomic/AtomicReferenceFieldUpdater;")? as u64)),
        ("get", h!(vm, a, unsafe_get(vm, a[1], vm.xget(a[0], "off"))? & 0xffff_ffff)),
        ("set", h!(vm, a, { let o = vm.xget(a[0], "off"); unsafe_put(vm, a[1], o, a[2] as u64)?; 0 })),
        ("lazySet", h!(vm, a, { let o = vm.xget(a[0], "off"); unsafe_put(vm, a[1], o, a[2] as u64)?; 0 })),
        ("compareAndSet", h!(vm, a, { let o = vm.xget(a[0], "off"); let c = unsafe_get(vm, a[1], o)? as u32; if c == a[2] { unsafe_put(vm, a[1], o, a[3] as u64)?; 1 } else { 0 } })),
        ("weakCompareAndSet", h!(vm, a, { let o = vm.xget(a[0], "off"); let c = unsafe_get(vm, a[1], o)? as u32; if c == a[2] { unsafe_put(vm, a[1], o, a[3] as u64)?; 1 } else { 0 } })),
        ("getAndSet", h!(vm, a, { let o = vm.xget(a[0], "off"); let c = unsafe_get(vm, a[1], o)?; unsafe_put(vm, a[1], o, a[2] as u64)?; c & 0xffff_ffff })),
    ]);
}
