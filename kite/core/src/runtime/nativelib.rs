//! Native libraries (lib/arm64-v8a/*.so): ELF64 loading with relocations
//! (RELA, Android APS2 packed, RELR), a private heap and stack, libc/libm/
//! liblog/libandroid shims, Linux system calls and a JNI environment, all
//! running on the AArch64 interpreter in a64.rs.
use super::a64::{Cpu, Mem, Stop};
use super::droid::*;
use super::jlib::*;
use super::vm::{fatal, Arr, Ex, Mid, Native, Ref, Vm, VR};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

const THUNK: u64 = 0x0e00_0000;
const THUNK_END: u64 = 0x0e10_0000;
const JNI_BASE: u64 = 0x0e08_0000;
const JVM_BASE: u64 = 0x0e0c_0000;
const RET: u64 = 0x0dea_d000;
const LIB_BASE: u64 = 0x1000_0000;
const HEAP: u64 = 0x4000_0000;
const HEAP_SIZE: usize = 192 << 20;
const STACK: u64 = 0x7000_0000;
const STACK_SIZE: usize = 2 << 20;

pub struct Lib {
    pub name: String,
    pub base: u64,
    pub exports: HashMap<String, u64>,
}
pub struct NativeState {
    pub mem: Mem,
    pub cpu: Cpu,
    pub libs: Vec<Lib>,
    imports: Vec<String>,
    import_idx: HashMap<String, u64>,
    data_syms: HashMap<String, u64>,
    heap_next: u64,
    free: HashMap<u64, Vec<u64>>,
    sizes: HashMap<u64, u64>,
    registered: HashMap<(String, String, String), u64>,
    methods: Vec<(u32, String, String, bool)>,
    fields: Vec<(u32, String, String, bool)>,
    pinned: HashMap<u64, (Ref, usize)>,
    pub globals: Vec<Ref>,
    pending: Ref,
    env: u64,
    jvm: u64,
    errno: u64,
    depth: u32,
    tls_next: u64,
    keys: HashMap<u64, u64>,
    next_key: u64,
    assets: HashMap<u64, (Vec<u8>, usize)>,
    next_asset: u64,
    rand: u64,
    pub log: Vec<String>,
    pub fuel: u64,
}
pub type Shared = Rc<RefCell<NativeState>>;

const JNI_NAMES: [&str; 233] = {
    let mut t = [""; 233];
    let base = [
        (4, "GetVersion"), (5, "DefineClass"), (6, "FindClass"), (7, "FromReflectedMethod"), (8, "FromReflectedField"), (9, "ToReflectedMethod"), (10, "GetSuperclass"),
        (11, "IsAssignableFrom"), (12, "ToReflectedField"), (13, "Throw"), (14, "ThrowNew"), (15, "ExceptionOccurred"), (16, "ExceptionDescribe"), (17, "ExceptionClear"),
        (18, "FatalError"), (19, "PushLocalFrame"), (20, "PopLocalFrame"), (21, "NewGlobalRef"), (22, "DeleteGlobalRef"), (23, "DeleteLocalRef"), (24, "IsSameObject"),
        (25, "NewLocalRef"), (26, "EnsureLocalCapacity"), (27, "AllocObject"), (28, "NewObject"), (29, "NewObjectV"), (30, "NewObjectA"), (31, "GetObjectClass"),
        (32, "IsInstanceOf"), (33, "GetMethodID"), (94, "GetFieldID"), (113, "GetStaticMethodID"), (144, "GetStaticFieldID"), (163, "NewString"), (164, "GetStringLength"),
        (165, "GetStringChars"), (166, "ReleaseStringChars"), (167, "NewStringUTF"), (168, "GetStringUTFLength"), (169, "GetStringUTFChars"), (170, "ReleaseStringUTFChars"),
        (171, "GetArrayLength"), (172, "NewObjectArray"), (173, "GetObjectArrayElement"), (174, "SetObjectArrayElement"), (215, "RegisterNatives"), (216, "UnregisterNatives"),
        (217, "MonitorEnter"), (218, "MonitorExit"), (219, "GetJavaVM"), (220, "GetStringRegion"), (221, "GetStringUTFRegion"), (222, "GetPrimitiveArrayCritical"),
        (223, "ReleasePrimitiveArrayCritical"), (224, "GetStringCritical"), (225, "ReleaseStringCritical"), (226, "NewWeakGlobalRef"), (227, "DeleteWeakGlobalRef"),
        (228, "ExceptionCheck"), (229, "NewDirectByteBuffer"), (230, "GetDirectBufferAddress"), (231, "GetDirectBufferCapacity"), (232, "GetObjectRefType"),
    ];
    let mut i = 0;
    while i < base.len() {
        t[base[i].0] = base[i].1;
        i += 1;
    }
    t
};
const TYPES: &[u8; 10] = b"LZBCSIJFDV";
const PRIMS: &[u8; 8] = b"ZBCSIJFD";

/// What a JNI table slot does.
enum Jni {
    Named(&'static str),
    Call { ret: u8, form: u8, kind: u8 }, // kind 0 virtual, 1 nonvirtual, 2 static
    GetField(u8, bool),
    SetField(u8, bool),
    NewArr(u8),
    GetElems(u8),
    RelElems(u8),
    GetRegion(u8),
    SetRegion(u8),
}
fn jni_slot(i: usize) -> Jni {
    match i {
        34..=63 => Jni::Call { ret: TYPES[(i - 34) / 3], form: ((i - 34) % 3) as u8, kind: 0 },
        64..=93 => Jni::Call { ret: TYPES[(i - 64) / 3], form: ((i - 64) % 3) as u8, kind: 1 },
        95..=103 => Jni::GetField(TYPES[i - 95], false),
        104..=112 => Jni::SetField(TYPES[i - 104], false),
        114..=143 => Jni::Call { ret: TYPES[(i - 114) / 3], form: ((i - 114) % 3) as u8, kind: 2 },
        145..=153 => Jni::GetField(TYPES[i - 145], true),
        154..=162 => Jni::SetField(TYPES[i - 154], true),
        175..=182 => Jni::NewArr(PRIMS[i - 175]),
        183..=190 => Jni::GetElems(PRIMS[i - 183]),
        191..=198 => Jni::RelElems(PRIMS[i - 191]),
        199..=206 => Jni::GetRegion(PRIMS[i - 199]),
        207..=214 => Jni::SetRegion(PRIMS[i - 207]),
        _ => Jni::Named(JNI_NAMES.get(i).copied().unwrap_or("")),
    }
}
fn esize(k: u8) -> usize {
    match k {
        b'Z' | b'B' => 1,
        b'C' | b'S' => 2,
        b'I' | b'F' => 4,
        _ => 8,
    }
}

impl NativeState {
    pub fn new() -> Self {
        let mut mem = Mem::new();
        mem.map(THUNK, (THUNK_END - THUNK) as usize, false);
        mem.map(HEAP, HEAP_SIZE, true);
        mem.map(STACK - STACK_SIZE as u64, STACK_SIZE, true);
        mem.map(RET, 16, false);
        let mut ns = NativeState {
            mem,
            cpu: Cpu::default(),
            libs: vec![],
            imports: vec![],
            import_idx: HashMap::new(),
            data_syms: HashMap::new(),
            heap_next: HEAP + 0x1000,
            free: HashMap::new(),
            sizes: HashMap::new(),
            registered: HashMap::new(),
            methods: vec![],
            fields: vec![],
            pinned: HashMap::new(),
            globals: vec![],
            pending: 0,
            env: 0,
            jvm: 0,
            errno: 0,
            depth: 0,
            tls_next: 16,
            keys: HashMap::new(),
            next_key: 1,
            assets: HashMap::new(),
            next_asset: 1,
            rand: 0x2545F4914F6CDD1D,
            log: vec![],
            fuel: 0,
        };
        // JNIEnv: pointer to a function table whose slots are host thunks
        let table = ns.malloc(233 * 8);
        for i in 0..233u64 {
            let _ = ns.mem.wr(table + i * 8, 8, JNI_BASE + i * 4);
        }
        ns.env = ns.malloc(16);
        let _ = ns.mem.wr(ns.env, 8, table);
        let vt = ns.malloc(8 * 8);
        for i in 0..8u64 {
            let _ = ns.mem.wr(vt + i * 8, 8, JVM_BASE + i * 4);
        }
        ns.jvm = ns.malloc(16);
        let _ = ns.mem.wr(ns.jvm, 8, vt);
        ns.errno = ns.malloc(16);
        // thread pointer block with the bionic stack guard in TLS slot 5
        let tls = ns.malloc(0x10000);
        ns.cpu.tpidr = tls;
        let _ = ns.mem.wr(tls + 0x28, 8, 0x4b49_5445_2a2a_2a2a);
        ns
    }
    pub fn malloc(&mut self, n: u64) -> u64 {
        let size = n.max(16).next_power_of_two();
        if let Some(a) = self.free.get_mut(&size).and_then(|v| v.pop()) {
            let _ = self.mem.write(a, &vec![0; size as usize]);
            self.sizes.insert(a, size);
            return a;
        }
        let align = if size >= 4096 { 4096 } else { 16 };
        let a = (self.heap_next + align - 1) & !(align - 1);
        if a + size > HEAP + HEAP_SIZE as u64 {
            return 0;
        }
        self.heap_next = a + size;
        self.sizes.insert(a, size);
        a
    }
    pub fn free(&mut self, a: u64) {
        if let Some(s) = self.sizes.remove(&a) {
            self.free.entry(s).or_default().push(a)
        }
    }
    fn thunk(&mut self, name: &str) -> u64 {
        if let Some(a) = self.import_idx.get(name) {
            return *a;
        }
        let a = THUNK + self.imports.len() as u64 * 4;
        self.imports.push(name.to_string());
        self.import_idx.insert(name.to_string(), a);
        a
    }
    fn data_sym(&mut self, name: &str) -> u64 {
        if let Some(a) = self.data_syms.get(name) {
            return *a;
        }
        let a = self.malloc(512);
        if name == "__stack_chk_guard" {
            let _ = self.mem.wr(a, 8, 0x4b49_5445_2a2a_2a2a);
        }
        if name == "__sF" {
            for i in 0..3u64 {
                let _ = self.mem.wr(a + i * 152 + 0x12, 2, i);
            }
        }
        self.data_syms.insert(name.into(), a);
        a
    }
    fn resolve(&mut self, name: &str, data: bool) -> u64 {
        for l in &self.libs {
            if let Some(a) = l.exports.get(name) {
                return *a;
            }
        }
        if data || matches!(name, "__stack_chk_guard" | "__sF" | "environ" | "__progname" | "stdin" | "stdout" | "stderr" | "_ctype_" | "__page_size") {
            return self.data_sym(name);
        }
        self.thunk(name)
    }
    fn cstr(&mut self, a: u64) -> String {
        if a == 0 {
            return String::new();
        }
        self.mem.cstr(a, 1 << 20).unwrap_or_default()
    }
    fn new_cstr(&mut self, s: &str) -> u64 {
        let a = self.malloc(s.len() as u64 + 1);
        let _ = self.mem.write(a, s.as_bytes());
        let _ = self.mem.wr(a + s.len() as u64, 1, 0);
        a
    }
    fn next_rand(&mut self) -> u64 {
        self.rand ^= self.rand << 13;
        self.rand ^= self.rand >> 7;
        self.rand ^= self.rand << 17;
        self.rand
    }
}
impl Default for NativeState {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------- ELF loading ----------------
fn u16le(b: &[u8], o: usize) -> u64 {
    b.get(o..o + 2).map(|x| u16::from_le_bytes([x[0], x[1]]) as u64).unwrap_or(0)
}
fn u32le(b: &[u8], o: usize) -> u64 {
    b.get(o..o + 4).map(|x| u32::from_le_bytes(x.try_into().unwrap()) as u64).unwrap_or(0)
}
fn u64le(b: &[u8], o: usize) -> u64 {
    b.get(o..o + 8).map(|x| u64::from_le_bytes(x.try_into().unwrap())).unwrap_or(0)
}
fn sleb(b: &[u8], p: &mut usize) -> i64 {
    let mut r: i64 = 0;
    let mut sh = 0;
    loop {
        let Some(&x) = b.get(*p) else { return r };
        *p += 1;
        r |= ((x & 0x7f) as i64) << sh;
        sh += 7;
        if x & 0x80 == 0 {
            if sh < 64 && x & 0x40 != 0 {
                r |= -1i64 << sh
            }
            return r;
        }
        if sh >= 64 {
            return r;
        }
    }
}

pub struct Loaded {
    pub init: Vec<u64>,
    pub needed: Vec<String>,
}
/// Map an ELF image and apply its relocations. Returns its constructors.
pub fn load_elf(ns: &mut NativeState, name: &str, b: &[u8]) -> Result<Loaded, String> {
    if b.len() < 64 || &b[..4] != b"\x7fELF" {
        return Err(format!("{name} is not an ELF library"));
    }
    if b[4] != 2 || u16le(b, 18) != 183 {
        return Err(format!("{name} is not an ARM64 (AArch64) library"));
    }
    let phoff = u64le(b, 32) as usize;
    let phn = u16le(b, 56) as usize;
    let phsz = u16le(b, 54) as usize;
    let mut span = 0u64;
    let mut dynamic = None;
    let mut tls = None;
    for i in 0..phn {
        let p = phoff + i * phsz;
        let ty = u32le(b, p);
        let (off, va, fsz, msz) = (u64le(b, p + 8), u64le(b, p + 16), u64le(b, p + 32), u64le(b, p + 40));
        match ty {
            1 => span = span.max(va + msz),
            2 => dynamic = Some(va),
            7 => tls = Some((off, va, fsz, msz)),
            _ => (),
        }
    }
    if span == 0 || span > 256 << 20 {
        return Err(format!("{name} has no loadable segments or is too large"));
    }
    let base = ns.libs.last().map(|l| l.base).unwrap_or(LIB_BASE - 0x100_0000) + 0x100_0000;
    let base = ns.mem.regions.iter().filter(|r| r.base >= LIB_BASE && r.base < HEAP).map(|r| (r.base + r.data.len() as u64 + 0xffff) & !0xffff).max().unwrap_or(LIB_BASE).max(base);
    let size = ((span + 0xffff) & !0xffff) as usize;
    ns.mem.map(base, size, true);
    for i in 0..phn {
        let p = phoff + i * phsz;
        if u32le(b, p) != 1 {
            continue;
        }
        let (off, va, fsz) = (u64le(b, p + 8) as usize, u64le(b, p + 16), u64le(b, p + 32) as usize);
        let src = b.get(off..off + fsz).ok_or(format!("{name}: truncated segment"))?;
        ns.mem.write(base + va, src)?;
    }
    let tls_off = if let Some((off, _va, fsz, msz)) = tls {
        let o = (ns.tls_next + 15) & !15;
        ns.tls_next = o + msz;
        let init = b.get(off as usize..off as usize + fsz as usize).unwrap_or(&[]).to_vec();
        let tp = ns.cpu.tpidr;
        ns.mem.write(tp + o, &init)?;
        o
    } else {
        0
    };
    let mut d = HashMap::<u64, Vec<u64>>::new();
    if let Some(dv) = dynamic {
        let mut o = 0;
        loop {
            let tag = ns.mem.rd(base + dv + o, 8)?;
            let val = ns.mem.rd(base + dv + o + 8, 8)?;
            if tag == 0 || o > 0x4000 {
                break;
            }
            d.entry(tag).or_default().push(val);
            o += 16;
        }
    }
    let one = |t: u64| d.get(&t).and_then(|v| v.first().copied());
    let strtab = one(5).unwrap_or(0);
    let symtab = one(6).unwrap_or(0);
    // symbol count from section headers, falling back to the table distance
    let mut nsyms = 0u64;
    let shoff = u64le(b, 40) as usize;
    let shn = u16le(b, 60) as usize;
    for i in 0..shn {
        let s = shoff + i * 64;
        if u32le(b, s + 4) == 11 {
            nsyms = u64le(b, s + 32) / 24
        }
    }
    if nsyms == 0 && strtab > symtab {
        nsyms = (strtab - symtab) / 24
    }
    let nsyms = nsyms.min(200_000);
    let rd_str = |ns: &mut NativeState, o: u64| ns.mem.cstr(base + strtab + o, 4096).unwrap_or_default();
    let mut syms = Vec::with_capacity(nsyms as usize);
    let mut exports = HashMap::new();
    for i in 0..nsyms {
        let s = base + symtab + i * 24;
        let nm = ns.mem.rd(s, 4)?;
        let info = ns.mem.rd(s + 4, 1)? as u8;
        let shndx = ns.mem.rd(s + 6, 2)?;
        let val = ns.mem.rd(s + 8, 8)?;
        let n = rd_str(ns, nm);
        if shndx != 0 && !n.is_empty() && info & 0xf != 6 {
            exports.insert(n.clone(), base + val);
        }
        syms.push((n, info, shndx, val));
    }
    let needed: Vec<String> = d.get(&1).cloned().unwrap_or_default().into_iter().map(|o| rd_str(ns, o)).collect();
    ns.libs.push(Lib { name: name.into(), base, exports });
    let mut relocs: Vec<(u64, u64, i64)> = vec![];
    for (tab, sz) in [(7u64, 8u64), (23, 2)] {
        if let (Some(t), Some(s)) = (one(tab), one(sz)) {
            for k in 0..s / 24 {
                let a = base + t + k * 24;
                relocs.push((ns.mem.rd(a, 8)?, ns.mem.rd(a + 8, 8)?, ns.mem.rd(a + 16, 8)? as i64));
            }
        }
    }
    // Android packed relocations (APS2)
    if let (Some(t), Some(s)) = (one(0x6000_0011).or(one(0x6000_000f)), one(0x6000_0012).or(one(0x6000_0010))) {
        let raw = ns.mem.read(base + t, s as usize)?.to_vec();
        if raw.starts_with(b"APS2") {
            let mut p = 4;
            let count = sleb(&raw, &mut p);
            let mut off = sleb(&raw, &mut p) as u64;
            let (mut info, mut addend) = (0u64, 0i64);
            let mut done = 0;
            while done < count && p < raw.len() {
                let gsize = sleb(&raw, &mut p);
                let flags = sleb(&raw, &mut p);
                let by_off = flags & 2 != 0;
                let by_info = flags & 1 != 0;
                let by_add = flags & 4 != 0;
                let has_add = flags & 8 != 0;
                let goff = if by_off { sleb(&raw, &mut p) } else { 0 };
                if by_info {
                    info = sleb(&raw, &mut p) as u64
                }
                if has_add && by_add {
                    addend += sleb(&raw, &mut p)
                }
                if !has_add {
                    addend = 0
                }
                for _ in 0..gsize {
                    off = off.wrapping_add(if by_off { goff } else { sleb(&raw, &mut p) } as u64);
                    if !by_info {
                        info = sleb(&raw, &mut p) as u64
                    }
                    if has_add && !by_add {
                        addend += sleb(&raw, &mut p)
                    }
                    relocs.push((off, info, addend));
                }
                done += gsize;
            }
        }
    }
    // RELR relative relocations
    if let (Some(t), Some(s)) = (one(36).or(one(0x6fff_e000)), one(35).or(one(0x6fff_e001))) {
        let mut where_ = 0u64;
        for k in 0..s / 8 {
            let e = ns.mem.rd(base + t + k * 8, 8)?;
            if e & 1 == 0 {
                where_ = e;
                let v = ns.mem.rd(base + where_, 8)?;
                ns.mem.wr(base + where_, 8, v.wrapping_add(base))?;
                where_ += 8;
            } else {
                let mut bits = e >> 1;
                let mut w = where_;
                while bits != 0 {
                    if bits & 1 == 1 {
                        let v = ns.mem.rd(base + w, 8)?;
                        ns.mem.wr(base + w, 8, v.wrapping_add(base))?;
                    }
                    bits >>= 1;
                    w += 8;
                }
                where_ += 63 * 8;
            }
        }
    }
    let tlsdesc = ns.thunk("__kite_tlsdesc");
    for (off, info, addend) in relocs {
        let ty = info & 0xffff_ffff;
        let si = (info >> 32) as usize;
        let p = base + off;
        let sym_addr = |ns: &mut NativeState| -> u64 {
            let Some((n, inf, shndx, val)) = syms.get(si).cloned() else { return 0 };
            if shndx != 0 {
                return base + val;
            }
            ns.resolve(&n, inf & 0xf == 1)
        };
        match ty {
            0 => (),
            1027 => ns.mem.wr(p, 8, base.wrapping_add(addend as u64))?,
            1025 | 1026 | 257 => {
                let s = sym_addr(ns);
                ns.mem.wr(p, 8, s.wrapping_add(if ty == 1026 { 0 } else { addend as u64 }))?
            }
            1032 => {
                let v = syms.get(si).map(|s| s.3).unwrap_or(0);
                ns.mem.wr(p, 8, tls_off.wrapping_add(v).wrapping_add(addend as u64))?
            }
            1031 => {
                let v = syms.get(si).map(|s| s.3).unwrap_or(0);
                ns.mem.wr(p, 8, tlsdesc)?;
                ns.mem.wr(p + 8, 8, tls_off.wrapping_add(v).wrapping_add(addend as u64))?
            }
            1028 => {
                // IRELATIVE: resolvers are not run; point at the resolver itself
                ns.mem.wr(p, 8, base.wrapping_add(addend as u64))?
            }
            _ => return Err(format!("{name}: unsupported relocation type {ty}")),
        }
    }
    let mut init = vec![];
    if let Some(f) = one(12) {
        init.push(base + f)
    }
    if let (Some(a), Some(n)) = (one(25), one(27)) {
        for k in 0..n / 8 {
            let f = ns.mem.rd(base + a + k * 8, 8)?;
            if f != 0 && f != u64::MAX {
                init.push(f)
            }
        }
    }
    Ok(Loaded { init, needed })
}

// ---------------- execution ----------------
fn shared(vm: &mut Vm) -> Shared {
    if let Some(s) = &st(vm).native {
        return s.clone();
    }
    let s = Rc::new(RefCell::new(NativeState::new()));
    st(vm).native = Some(s.clone());
    vm.jni = Some(native_method);
    s
}
/// Call guest code at `addr` with integer and floating point arguments.
pub fn call(vm: &mut Vm, rc: &Shared, addr: u64, ints: &[u64], floats: &[(u64, bool)], stack: &[u64]) -> VR<(u64, u128)> {
    let saved = {
        let mut ns = rc.borrow_mut();
        let saved = ns.cpu.clone();
        let mut sp = if ns.depth == 0 { STACK - 64 } else { (ns.cpu.sp - 256) & !15 };
        if sp < STACK - STACK_SIZE as u64 + 0x4000 {
            return fatal("Native stack overflow");
        }
        sp -= (stack.len() as u64 * 8 + 15) & !15;
        for (i, v) in stack.iter().enumerate() {
            ns.mem.wr(sp + i as u64 * 8, 8, *v)?;
        }
        ns.cpu.sp = sp;
        for (i, v) in ints.iter().enumerate().take(8) {
            ns.cpu.x[i] = *v
        }
        for (i, (v, _)) in floats.iter().enumerate().take(8) {
            ns.cpu.q[i] = *v as u128
        }
        ns.cpu.x[30] = RET;
        ns.cpu.pc = addr;
        if ns.depth == 0 {
            ns.fuel = 2_000_000_000;
        }
        ns.depth += 1;
        saved
    };
    let result = run_loop(vm, rc);
    let mut ns = rc.borrow_mut();
    ns.depth -= 1;
    let out = (ns.cpu.x[0], ns.cpu.q[0]);
    let tp = ns.cpu.tpidr;
    ns.cpu = saved;
    ns.cpu.tpidr = tp;
    result.map(|_| out)
}
fn run_loop(vm: &mut Vm, rc: &Shared) -> VR<()> {
    loop {
        let stop = {
            let mut ns = rc.borrow_mut();
            let NativeState { cpu, mem, fuel, .. } = &mut *ns;
            cpu.run(mem, fuel, &|pc| pc == RET || (THUNK..THUNK_END).contains(&pc))
        };
        match stop {
            Ok(Stop::Host(RET)) => return Ok(()),
            Ok(Stop::Host(a)) => {
                let r = host_call(vm, rc, a);
                match r {
                    Ok(()) => {
                        let mut ns = rc.borrow_mut();
                        ns.cpu.pc = ns.cpu.x[30];
                    }
                    Err(e) => return Err(e),
                }
            }
            Ok(Stop::Svc(_)) => syscall(rc)?,
            Err(e) => {
                let pc = rc.borrow().cpu.pc;
                let lib = rc.borrow().libs.iter().rev().find(|l| pc >= l.base).map(|l| format!(" ({}+0x{:x})", l.name, pc - l.base)).unwrap_or_default();
                return fatal(format!("{e}{lib}"));
            }
        }
    }
}

/// Load lib<name>.so (and the libraries it needs) from the APK.
pub fn load_library(vm: &mut Vm, name: &str) -> VR<()> {
    let file = if name.ends_with(".so") { name.rsplit('/').next().unwrap_or(name).to_string() } else { format!("lib{name}.so") };
    let rc = shared(vm);
    if rc.borrow().libs.iter().any(|l| l.name == file) {
        return Ok(());
    }
    let data = match zip_entry(vm, &format!("lib/arm64-v8a/{file}"), 128 << 20) {
        Some(d) => d,
        None => {
            let other = ["armeabi-v7a", "armeabi", "x86", "x86_64"].iter().find(|abi| !zip_names(vm, &format!("lib/{abi}/{file}")).is_empty());
            let msg = match other {
                Some(abi) => format!("{file} is only shipped for {abi}; KITE runs ARM64 (arm64-v8a) native code only"),
                None => format!("{file} is not in this APK"),
            };
            return Err(vm.throw("Ljava/lang/UnsatisfiedLinkError;", &msg));
        }
    };
    let loaded = load_elf(&mut rc.borrow_mut(), &file, &data).map_err(Ex::Fatal)?;
    for n in &loaded.needed {
        if !is_system_lib(n) {
            load_library(vm, n)?;
        }
    }
    for f in loaded.init {
        call(vm, &rc, f, &[0, 0, 0], &[], &[])?;
    }
    let onload = rc.borrow().libs.iter().find(|l| l.name == file).and_then(|l| l.exports.get("JNI_OnLoad").copied());
    if let Some(f) = onload {
        let jvm = rc.borrow().jvm;
        call(vm, &rc, f, &[jvm, 0], &[], &[])?;
        take_pending(vm, &rc)?;
    }
    st(vm).log.push(format!("KITE loaded native library {file}"));
    Ok(())
}
fn is_system_lib(n: &str) -> bool {
    matches!(n, "libc.so" | "libm.so" | "libdl.so" | "liblog.so" | "libandroid.so" | "libGLESv1_CM.so" | "libGLESv2.so" | "libGLESv3.so" | "libEGL.so" | "libOpenSLES.so" | "libz.so" | "libjnigraphics.so" | "libstdc++.so" | "libaaudio.so" | "libmediandk.so" | "libvulkan.so")
}
fn take_pending(vm: &mut Vm, rc: &Shared) -> VR<()> {
    let p = std::mem::take(&mut rc.borrow_mut().pending);
    if p != 0 {
        return Err(Ex::Throw(p));
    }
    Ok(())
}
fn mangle(s: &str) -> String {
    let mut o = String::new();
    for ch in s.chars() {
        match ch {
            '/' => o.push('_'),
            '_' => o.push_str("_1"),
            ';' => o.push_str("_2"),
            '[' => o.push_str("_3"),
            c if c.is_ascii_alphanumeric() => o.push(c),
            c => o.push_str(&format!("_0{:04x}", c as u32)),
        }
    }
    o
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
/// Entry point for every Java `native` method.
pub fn native_method(vm: &mut Vm, m: Mid, args: &[u32]) -> VR<u64> {
    let rc = shared(vm);
    let mi = &vm.methods[m as usize];
    let is_static = mi.flags & 8 != 0;
    let (cid, cls, name, desc) = (mi.cls, vm.cname(mi.cls).to_string(), vm.name(mi.name).to_string(), vm.name(mi.desc).to_string());
    let inner = cls.trim_start_matches('L').trim_end_matches(';').to_string();
    let addr = {
        let ns = rc.borrow();
        let key = (inner.clone(), name.clone(), desc.clone());
        ns.registered.get(&key).copied().or_else(|| {
            let short = format!("Java_{}_{}", mangle(&inner), mangle(&name));
            let long = format!("{short}__{}", mangle(desc.trim_start_matches('(').split(')').next().unwrap_or("")));
            ns.libs.iter().find_map(|l| l.exports.get(&short).or_else(|| l.exports.get(&long)).copied())
        })
    };
    let Some(addr) = addr else {
        return Err(vm.throw("Ljava/lang/UnsatisfiedLinkError;", &format!("No implementation found for {}.{name}{desc}", inner.replace('/', "."))));
    };
    let env = rc.borrow().env;
    let roots = vm.roots.len();
    let mut ints = vec![env];
    let mut fl = vec![];
    let mut stack = vec![];
    let mut k = 0;
    if is_static {
        ints.push(vm.class_obj(cid)? as u64);
    } else {
        ints.push(args[0] as u64);
        vm.roots.push(args[0]);
        k = 1;
    }
    for p in params(&desc) {
        let c = p.as_bytes()[0];
        let v = match c {
            b'J' | b'D' => {
                let v = args[k] as u64 | ((args[k + 1] as u64) << 32);
                k += 2;
                v
            }
            _ => {
                let v = args[k];
                k += 1;
                match c {
                    b'L' | b'[' => {
                        vm.roots.push(v);
                        v as u64
                    }
                    b'Z' | b'C' => v as u64 & if c == b'Z' { 0xff } else { 0xffff },
                    b'F' => v as u64,
                    _ => v as i32 as i64 as u64,
                }
            }
        };
        if c == b'F' || c == b'D' {
            if fl.len() < 8 { fl.push((v, c == b'D')) } else { stack.push(v) }
        } else if ints.len() < 8 {
            ints.push(v)
        } else {
            stack.push(v)
        }
    }
    let r = call(vm, &rc, addr, &ints, &fl, &stack);
    vm.roots.truncate(roots);
    let (x0, v0) = r?;
    take_pending(vm, &rc)?;
    let ret = desc.rsplit(')').next().unwrap_or("V").as_bytes()[0];
    Ok(match ret {
        b'V' => 0,
        b'Z' => (x0 & 0xff != 0) as u64,
        b'B' => x0 as i8 as i32 as u32 as u64,
        b'C' => x0 & 0xffff,
        b'S' => x0 as i16 as i32 as u32 as u64,
        b'I' => x0 & 0xffff_ffff,
        b'J' => x0,
        b'F' => v0 as u32 as u64,
        b'D' => v0 as u64,
        _ => {
            let r = x0 as u32;
            r as u64
        }
    })
}

// ---------------- argument readers ----------------
enum Src {
    Regs { gi: usize, fi: usize, sp: u64 },
    VaList { at: u64 },
    Array { at: u64 },
}
fn next_int(ns: &mut NativeState, s: &mut Src) -> R2<u64> {
    match s {
        Src::Regs { gi, sp, .. } => {
            if *gi < 8 {
                *gi += 1;
                Ok(ns.cpu.x[*gi - 1])
            } else {
                let v = ns.mem.rd(*sp, 8)?;
                *sp += 8;
                Ok(v)
            }
        }
        Src::VaList { at } => {
            let a = *at;
            let gr_offs = ns.mem.rd(a + 24, 4)? as i32;
            if gr_offs < 0 {
                let top = ns.mem.rd(a + 8, 8)?;
                let v = ns.mem.rd((top as i64 + gr_offs as i64) as u64, 8)?;
                ns.mem.wr(a + 24, 4, (gr_offs + 8) as u32 as u64)?;
                Ok(v)
            } else {
                let stk = ns.mem.rd(a, 8)?;
                let v = ns.mem.rd(stk, 8)?;
                ns.mem.wr(a, 8, stk + 8)?;
                Ok(v)
            }
        }
        Src::Array { at } => {
            let v = ns.mem.rd(*at, 8)?;
            *at += 8;
            Ok(v)
        }
    }
}
/// Next floating point argument as f64 (variadic and va_list floats are doubles).
fn next_f(ns: &mut NativeState, s: &mut Src, is_float_slot: bool) -> R2<f64> {
    match s {
        Src::Regs { fi, sp, .. } => {
            if *fi < 8 {
                *fi += 1;
                Ok(f64::from_bits(ns.cpu.q[*fi - 1] as u64))
            } else {
                let v = ns.mem.rd(*sp, 8)?;
                *sp += 8;
                Ok(f64::from_bits(v))
            }
        }
        Src::VaList { at } => {
            let a = *at;
            let vr_offs = ns.mem.rd(a + 28, 4)? as i32;
            if vr_offs < 0 {
                let top = ns.mem.rd(a + 16, 8)?;
                let v = ns.mem.rd((top as i64 + vr_offs as i64) as u64, 8)?;
                ns.mem.wr(a + 28, 4, (vr_offs + 16) as u32 as u64)?;
                Ok(f64::from_bits(v))
            } else {
                let stk = ns.mem.rd(a, 8)?;
                let v = ns.mem.rd(stk, 8)?;
                ns.mem.wr(a, 8, stk + 8)?;
                Ok(f64::from_bits(v))
            }
        }
        Src::Array { at } => {
            let v = ns.mem.rd(*at, 8)?;
            *at += 8;
            Ok(if is_float_slot { f32::from_bits(v as u32) as f64 } else { f64::from_bits(v) })
        }
    }
}
type R2<T> = Result<T, String>;

/// printf-style formatting over a guest argument source.
fn cformat(ns: &mut NativeState, fmt: &str, src: &mut Src) -> R2<String> {
    let b = fmt.as_bytes();
    let mut out = String::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'%' {
            let s = i;
            while i < b.len() && b[i] != b'%' {
                i += 1
            }
            out.push_str(&fmt[s..i]);
            continue;
        }
        i += 1;
        if i >= b.len() {
            break;
        }
        if b[i] == b'%' {
            out.push('%');
            i += 1;
            continue;
        }
        let mut flags = String::new();
        while i < b.len() && b"-+ #0".contains(&b[i]) {
            flags.push(b[i] as char);
            i += 1
        }
        let mut width: Option<usize> = None;
        if i < b.len() && b[i] == b'*' {
            width = Some(next_int(ns, src)? as i32 as usize);
            i += 1
        } else {
            let s = i;
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1
            }
            if i > s {
                width = fmt[s..i].parse().ok()
            }
        }
        let mut prec: Option<usize> = None;
        if i < b.len() && b[i] == b'.' {
            i += 1;
            if i < b.len() && b[i] == b'*' {
                prec = Some(next_int(ns, src)? as i32 as usize);
                i += 1
            } else {
                let s = i;
                while i < b.len() && b[i].is_ascii_digit() {
                    i += 1
                }
                prec = Some(fmt[s..i].parse().unwrap_or(0))
            }
        }
        let mut long = 0;
        while i < b.len() && b"hlqjztL".contains(&b[i]) {
            if b[i] == b'l' || b[i] == b'j' || b[i] == b'z' || b[i] == b't' || b[i] == b'q' {
                long += 1
            }
            if b[i] == b'h' {
                long -= 1
            }
            i += 1
        }
        let Some(&conv) = b.get(i) else { break };
        i += 1;
        let s = match conv {
            b'd' | b'i' => {
                let v = next_int(ns, src)?;
                let v = if long > 0 { v as i64 } else if long < 0 { v as i16 as i64 } else { v as i32 as i64 };
                let mut s = v.unsigned_abs().to_string();
                if let Some(p) = prec {
                    while s.len() < p {
                        s.insert(0, '0')
                    }
                }
                if v < 0 {
                    s.insert(0, '-')
                } else if flags.contains('+') {
                    s.insert(0, '+')
                }
                s
            }
            b'u' | b'x' | b'X' | b'o' => {
                let v = next_int(ns, src)?;
                let v = if long > 0 { v } else { v as u32 as u64 };
                let mut s = match conv {
                    b'u' => v.to_string(),
                    b'x' => format!("{v:x}"),
                    b'X' => format!("{v:X}"),
                    _ => format!("{v:o}"),
                };
                if let Some(p) = prec {
                    while s.len() < p {
                        s.insert(0, '0')
                    }
                }
                if flags.contains('#') && v != 0 && conv != b'u' {
                    s.insert_str(0, if conv == b'o' { "0" } else if conv == b'x' { "0x" } else { "0X" })
                }
                s
            }
            b'p' => format!("0x{:x}", next_int(ns, src)?),
            b'c' => ((next_int(ns, src)? as u8) as char).to_string(),
            b's' => {
                let a = next_int(ns, src)?;
                let s = if a == 0 { "(null)".to_string() } else { ns.cstr(a) };
                match prec {
                    Some(p) => s.chars().take(p).collect(),
                    None => s,
                }
            }
            b'f' | b'F' | b'e' | b'E' | b'g' | b'G' | b'a' => {
                let v = next_f(ns, src, false)?;
                let p = prec.unwrap_or(6);
                let mut s = match conv {
                    b'e' | b'E' => {
                        let s = format!("{v:.p$e}");
                        // C prints at least two exponent digits with a sign
                        let (m, e) = s.split_once('e').unwrap_or((&s, "0"));
                        let ev: i32 = e.parse().unwrap_or(0);
                        let s = format!("{m}e{}{:02}", if ev < 0 { '-' } else { '+' }, ev.abs());
                        if conv == b'E' { s.to_uppercase() } else { s }
                    }
                    b'g' | b'G' => {
                        let p = if p == 0 { 1 } else { p };
                        let exp = if v == 0. { 0 } else { v.abs().log10().floor() as i32 };
                        let s = if exp < -4 || exp >= p as i32 {
                            format!("{v:.*e}", p - 1)
                        } else {
                            let s = format!("{v:.*}", (p as i32 - 1 - exp).max(0) as usize);
                            if s.contains('.') && !flags.contains('#') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
                        };
                        s
                    }
                    _ => format!("{v:.p$}"),
                };
                if flags.contains('+') && v >= 0. {
                    s.insert(0, '+')
                }
                s
            }
            b'n' => {
                next_int(ns, src)?;
                String::new()
            }
            _ => String::new(),
        };
        let w = width.unwrap_or(0);
        if s.len() < w {
            if flags.contains('-') {
                out.push_str(&s);
                out.push_str(&" ".repeat(w - s.len()));
            } else if flags.contains('0') && !matches!(conv, b's' | b'c') {
                let (sign, rest) = if s.starts_with('-') || s.starts_with('+') { s.split_at(1) } else { ("", s.as_str()) };
                out.push_str(sign);
                out.push_str(&"0".repeat(w - s.len()));
                out.push_str(rest);
            } else {
                out.push_str(&" ".repeat(w - s.len()));
                out.push_str(&s);
            }
        } else {
            out.push_str(&s)
        }
    }
    Ok(out)
}

// ---------------- host calls ----------------
fn x(ns: &NativeState, i: usize) -> u64 {
    ns.cpu.x[i]
}
fn ret(ns: &mut NativeState, v: u64) {
    ns.cpu.x[0] = v
}
fn retf(ns: &mut NativeState, v: f64, dbl: bool) {
    ns.cpu.q[0] = if dbl { v.to_bits() as u128 } else { (v as f32).to_bits() as u128 };
}
fn fa(ns: &NativeState, i: usize, dbl: bool) -> f64 {
    if dbl { f64::from_bits(ns.cpu.q[i] as u64) } else { f32::from_bits(ns.cpu.q[i] as u32) as f64 }
}
fn host_call(vm: &mut Vm, rc: &Shared, addr: u64) -> VR<()> {
    if addr >= JVM_BASE {
        let i = (addr - JVM_BASE) / 4;
        let mut ns = rc.borrow_mut();
        match i {
            4 | 6 | 7 => {
                let p = x(&ns, 1);
                let env = ns.env;
                if p != 0 {
                    ns.mem.wr(p, 8, env)?;
                }
                ret(&mut ns, 0)
            }
            _ => ret(&mut ns, 0),
        }
        return Ok(());
    }
    if addr >= JNI_BASE {
        return jni(vm, rc, ((addr - JNI_BASE) / 4) as usize);
    }
    let name = rc.borrow().imports.get(((addr - THUNK) / 4) as usize).cloned().unwrap_or_default();
    libc(vm, rc, &name)
}
fn libc(vm: &mut Vm, rc: &Shared, name: &str) -> VR<()> {
    // calls that re-enter guest code
    match name {
        "qsort" => {
            let (base, n, size, cmp) = {
                let ns = rc.borrow();
                (x(&ns, 0), x(&ns, 1), x(&ns, 2), x(&ns, 3))
            };
            if n > 1 && size > 0 && n * size < 64 << 20 {
                let lr = rc.borrow().cpu.x[30];
                let items: Vec<Vec<u8>> = {
                    let mut ns = rc.borrow_mut();
                    (0..n).map(|i| ns.mem.read(base + i * size, size as usize).map(|s| s.to_vec())).collect::<Result<_, _>>()?
                };
                let (ta, tb) = {
                    let mut ns = rc.borrow_mut();
                    (ns.malloc(size), ns.malloc(size))
                };
                let mut idx: Vec<usize> = (0..n as usize).collect();
                // merge sort calling the guest comparator
                let mut err = None;
                let mut cmpf = |a: usize, b: usize, vm: &mut Vm| -> std::cmp::Ordering {
                    if err.is_some() {
                        return std::cmp::Ordering::Equal;
                    }
                    {
                        let mut ns = rc.borrow_mut();
                        let _ = ns.mem.write(ta, &items[a]);
                        let _ = ns.mem.write(tb, &items[b]);
                    }
                    match call(vm, rc, cmp, &[ta, tb], &[], &[]) {
                        Ok((r, _)) => (r as i32).cmp(&0),
                        Err(e) => {
                            err = Some(e);
                            std::cmp::Ordering::Equal
                        }
                    }
                };
                let mut buf = idx.clone();
                let mut width = 1;
                let len = idx.len();
                while width < len {
                    let mut i = 0;
                    while i < len {
                        let (mid, end) = ((i + width).min(len), (i + 2 * width).min(len));
                        let (mut l, mut r, mut k) = (i, mid, i);
                        while l < mid && r < end {
                            if cmpf(idx[r], idx[l], vm) == std::cmp::Ordering::Less {
                                buf[k] = idx[r];
                                r += 1
                            } else {
                                buf[k] = idx[l];
                                l += 1
                            }
                            k += 1
                        }
                        while l < mid {
                            buf[k] = idx[l];
                            l += 1;
                            k += 1
                        }
                        while r < end {
                            buf[k] = idx[r];
                            r += 1;
                            k += 1
                        }
                        i += 2 * width;
                    }
                    std::mem::swap(&mut idx, &mut buf);
                    width *= 2;
                }
                if let Some(e) = err {
                    return Err(e);
                }
                let mut ns = rc.borrow_mut();
                for (i, k) in idx.into_iter().enumerate() {
                    ns.mem.write(base + i as u64 * size, &items[k])?;
                }
                ns.free(ta);
                ns.free(tb);
                ns.cpu.x[30] = lr;
            }
            return Ok(());
        }
        "pthread_once" => {
            let (ctl, f) = {
                let ns = rc.borrow();
                (x(&ns, 0), x(&ns, 1))
            };
            let lr = rc.borrow().cpu.x[30];
            let done = rc.borrow_mut().mem.rd(ctl, 4)?;
            if done == 0 {
                rc.borrow_mut().mem.wr(ctl, 4, 1)?;
                call(vm, rc, f, &[], &[], &[])?;
            }
            let mut ns = rc.borrow_mut();
            ns.cpu.x[30] = lr;
            ret(&mut ns, 0);
            return Ok(());
        }
        "__cxa_guard_acquire" => {
            let mut ns = rc.borrow_mut();
            let g = x(&ns, 0);
            let v = ns.mem.rd(g, 1)?;
            ret(&mut ns, (v == 0) as u64);
            return Ok(());
        }
        "__cxa_guard_release" => {
            let mut ns = rc.borrow_mut();
            let g = x(&ns, 0);
            ns.mem.wr(g, 1, 1)?;
            return Ok(());
        }
        "dlopen" | "android_dlopen_ext" => {
            let n = {
                let mut ns = rc.borrow_mut();
                let a = x(&ns, 0);
                ns.cstr(a)
            };
            let lr = rc.borrow().cpu.x[30];
            let file = n.rsplit('/').next().unwrap_or("").to_string();
            let h = if file.is_empty() || is_system_lib(&file) {
                1
            } else {
                match load_library(vm, &file) {
                    Ok(()) => rc.borrow().libs.iter().position(|l| l.name == file).map(|i| i as u64 + 2).unwrap_or(0),
                    Err(Ex::Throw(_)) => 0,
                    Err(e) => return Err(e),
                }
            };
            let mut ns = rc.borrow_mut();
            ns.cpu.x[30] = lr;
            ret(&mut ns, h);
            return Ok(());
        }
        "AAssetManager_fromJava" => {
            let mut ns = rc.borrow_mut();
            ret(&mut ns, 0x5a5a);
            return Ok(());
        }
        "AAssetManager_open" => {
            let n = {
                let mut ns = rc.borrow_mut();
                let a = x(&ns, 1);
                ns.cstr(a)
            };
            let data = zip_entry(vm, &format!("assets/{n}"), 64 << 20);
            let mut ns = rc.borrow_mut();
            match data {
                Some(d) => {
                    let h = 0x7000 + ns.next_asset;
                    ns.next_asset += 1;
                    ns.assets.insert(h, (d, 0));
                    ret(&mut ns, h)
                }
                None => ret(&mut ns, 0),
            }
            return Ok(());
        }
        _ => (),
    }
    let mut ns = rc.borrow_mut();
    let ns = &mut *ns;
    let a0 = x(ns, 0);
    let a1 = x(ns, 1);
    let a2 = x(ns, 2);
    macro_rules! m1 {
        ($f:expr, $d:expr) => {{
            let v = fa(ns, 0, $d);
            retf(ns, $f(v), $d)
        }};
    }
    macro_rules! m2 {
        ($f:expr, $d:expr) => {{
            let (a, b) = (fa(ns, 0, $d), fa(ns, 1, $d));
            retf(ns, $f(a, b), $d)
        }};
    }
    match name {
        "malloc" | "_Znwm" | "_Znam" | "_ZnwmRKSt9nothrow_t" | "_ZnamRKSt9nothrow_t" => {
            let p = ns.malloc(a0);
            ret(ns, p)
        }
        "calloc" => {
            let p = ns.malloc(a0.saturating_mul(a1));
            ret(ns, p)
        }
        "posix_memalign" => {
            let p = ns.malloc(a2.max(a1));
            ns.mem.wr(a0, 8, p)?;
            ret(ns, 0)
        }
        "memalign" | "aligned_alloc" => {
            let p = ns.malloc(a1.max(a0));
            ret(ns, p)
        }
        "realloc" => {
            let old = ns.sizes.get(&a0).copied().unwrap_or(0);
            let p = ns.malloc(a1);
            if a0 != 0 {
                let n = old.min(a1) as usize;
                let d = ns.mem.read(a0, n)?.to_vec();
                ns.mem.write(p, &d)?;
                ns.free(a0);
            }
            ret(ns, p)
        }
        "free" | "_ZdlPv" | "_ZdaPv" | "_ZdlPvm" | "_ZdaPvm" => ns.free(a0),
        "malloc_usable_size" => {
            let s = ns.sizes.get(&a0).copied().unwrap_or(0);
            ret(ns, s)
        }
        "memcpy" | "memmove" | "__memcpy_chk" | "__memmove_chk" => {
            if a2 > 0 {
                let d = ns.mem.read(a1, a2 as usize)?.to_vec();
                ns.mem.write(a0, &d)?;
            }
            ret(ns, a0)
        }
        "memset" | "__memset_chk" => {
            if a2 > 0 {
                ns.mem.write(a0, &vec![a1 as u8; a2 as usize])?;
            }
            ret(ns, a0)
        }
        "memcmp" | "bcmp" => {
            let (a, b) = (ns.mem.read(a0, a2 as usize)?.to_vec(), ns.mem.read(a1, a2 as usize)?.to_vec());
            let r = a.iter().zip(&b).find(|(x, y)| x != y).map(|(x, y)| *x as i32 - *y as i32).unwrap_or(0);
            ret(ns, r as i64 as u64)
        }
        "memchr" => {
            let d = ns.mem.read(a0, a2 as usize)?.to_vec();
            let r = d.iter().position(|c| *c == a1 as u8).map(|i| a0 + i as u64).unwrap_or(0);
            ret(ns, r)
        }
        "strlen" | "__strlen_chk" => {
            let s = ns.cstr(a0);
            ret(ns, s.len() as u64)
        }
        "strnlen" => {
            let mut n = 0;
            while n < a1 && ns.mem.rd(a0 + n, 1)? != 0 {
                n += 1
            }
            ret(ns, n)
        }
        "strcmp" | "strncmp" | "strcasecmp" | "strncasecmp" | "strcoll" => {
            let lim = if name.contains('n') && name != "strcoll" && !name.starts_with("strcasecmp") { a2 as usize } else { usize::MAX };
            let mut i = 0u64;
            let mut r = 0i32;
            while (i as usize) < lim {
                let (mut c1, mut c2) = (ns.mem.rd(a0 + i, 1)? as u8, ns.mem.rd(a1 + i, 1)? as u8);
                if name.contains("case") {
                    c1 = c1.to_ascii_lowercase();
                    c2 = c2.to_ascii_lowercase();
                }
                if c1 != c2 || c1 == 0 {
                    r = c1 as i32 - c2 as i32;
                    break;
                }
                i += 1
            }
            ret(ns, r as i64 as u64)
        }
        "strcpy" | "__strcpy_chk" | "stpcpy" => {
            let s = ns.cstr(a1);
            ns.mem.write(a0, s.as_bytes())?;
            ns.mem.wr(a0 + s.len() as u64, 1, 0)?;
            ret(ns, if name == "stpcpy" { a0 + s.len() as u64 } else { a0 })
        }
        "strncpy" | "__strncpy_chk" => {
            let s = ns.cstr(a1);
            let mut b = s.into_bytes();
            b.resize(a2 as usize, 0);
            ns.mem.write(a0, &b)?;
            ret(ns, a0)
        }
        "strlcpy" => {
            let s = ns.cstr(a1);
            if a2 > 0 {
                let n = s.len().min(a2 as usize - 1);
                ns.mem.write(a0, &s.as_bytes()[..n])?;
                ns.mem.wr(a0 + n as u64, 1, 0)?;
            }
            ret(ns, s.len() as u64)
        }
        "strcat" | "__strcat_chk" | "strncat" | "strlcat" => {
            let d = ns.cstr(a0);
            let mut s = ns.cstr(a1);
            if name == "strncat" {
                s.truncate(a2 as usize)
            }
            ns.mem.write(a0 + d.len() as u64, s.as_bytes())?;
            ns.mem.wr(a0 + (d.len() + s.len()) as u64, 1, 0)?;
            ret(ns, if name == "strlcat" { (d.len() + s.len()) as u64 } else { a0 })
        }
        "strchr" | "strrchr" | "__strchr_chk" | "__strrchr_chk" => {
            let s = ns.cstr(a0);
            let c = a1 as u8;
            let r = if c == 0 {
                Some(s.len())
            } else if name.contains("rchr") {
                s.bytes().rposition(|b| b == c)
            } else {
                s.bytes().position(|b| b == c)
            };
            ret(ns, r.map(|i| a0 + i as u64).unwrap_or(0))
        }
        "strstr" => {
            let (h, n) = (ns.cstr(a0), ns.cstr(a1));
            ret(ns, h.find(&n).map(|i| a0 + i as u64).unwrap_or(0))
        }
        "strdup" | "strndup" => {
            let mut s = ns.cstr(a0);
            if name == "strndup" {
                s.truncate(a1 as usize)
            }
            let p = ns.new_cstr(&s);
            ret(ns, p)
        }
        "strtok" | "strtok_r" => ret(ns, 0),
        "strerror" => {
            let p = ns.new_cstr("error");
            ret(ns, p)
        }
        "atoi" | "atol" | "atoll" => {
            let s = ns.cstr(a0);
            let t = s.trim_start();
            let end = t.char_indices().take_while(|(i, c)| c.is_ascii_digit() || (*i == 0 && (*c == '-' || *c == '+'))).count();
            ret(ns, t[..end].parse::<i64>().unwrap_or(0) as u64)
        }
        "strtol" | "strtoll" | "strtoul" | "strtoull" | "strtoimax" | "strtoumax" => {
            let s = ns.cstr(a0);
            let lead = s.len() - s.trim_start().len();
            let t = s.trim_start();
            let (neg, t2) = if let Some(r) = t.strip_prefix('-') { (true, r) } else { (false, t.strip_prefix('+').unwrap_or(t)) };
            let mut base = a2 as u32;
            let mut body = t2;
            if (base == 16 || base == 0) && (body.starts_with("0x") || body.starts_with("0X")) {
                body = &body[2..];
                base = 16
            } else if base == 0 && body.starts_with('0') && body.len() > 1 {
                base = 8
            } else if base == 0 {
                base = 10
            }
            let n = body.chars().take_while(|c| c.is_digit(base)).count();
            let v = u64::from_str_radix(&body[..n], base).unwrap_or(if n > 0 { u64::MAX } else { 0 });
            if a1 != 0 {
                let consumed = if n == 0 { 0 } else { lead + (t.len() - body.len()) + n };
                ns.mem.wr(a1, 8, a0 + consumed as u64)?;
            }
            ret(ns, if neg { (v as i64).wrapping_neg() as u64 } else { v })
        }
        "atof" | "strtod" | "strtof" | "strtold" => {
            let s = ns.cstr(a0);
            let lead = s.len() - s.trim_start().len();
            let t = s.trim_start();
            let mut n = 0;
            let mut seen_e = false;
            for (i, c) in t.char_indices() {
                let ok = c.is_ascii_digit() || c == '.' || ((c == '-' || c == '+') && (i == 0 || t.as_bytes()[i - 1] | 0x20 == b'e')) || ((c == 'e' || c == 'E') && !seen_e && i > 0);
                if c == 'e' || c == 'E' {
                    seen_e = true
                }
                if !ok {
                    break;
                }
                n = i + 1
            }
            let v: f64 = t[..n].parse().unwrap_or(0.);
            if name != "atof" && a1 != 0 {
                ns.mem.wr(a1, 8, a0 + (lead + n) as u64)?;
            }
            retf(ns, v, name != "strtof")
        }
        "toupper" => ret(ns, (a0 as u8).to_ascii_uppercase() as u64),
        "tolower" => ret(ns, (a0 as u8).to_ascii_lowercase() as u64),
        "isdigit" => ret(ns, (a0 as u8).is_ascii_digit() as u64),
        "isalpha" => ret(ns, (a0 as u8).is_ascii_alphabetic() as u64),
        "isalnum" => ret(ns, (a0 as u8).is_ascii_alphanumeric() as u64),
        "isspace" => ret(ns, (a0 as u8).is_ascii_whitespace() as u64),
        "isupper" => ret(ns, (a0 as u8).is_ascii_uppercase() as u64),
        "islower" => ret(ns, (a0 as u8).is_ascii_lowercase() as u64),
        "isxdigit" => ret(ns, (a0 as u8).is_ascii_hexdigit() as u64),
        "isprint" => ret(ns, (0x20..0x7f).contains(&a0) as u64),
        "abs" => ret(ns, (a0 as i32).wrapping_abs() as u32 as u64),
        "labs" | "llabs" => ret(ns, (a0 as i64).wrapping_abs() as u64),
        "rand" | "random" | "lrand48" => {
            let v = ns.next_rand() >> 33;
            ret(ns, v & 0x7fff_ffff)
        }
        "srand" | "srandom" | "srand48" => ns.rand = a0 | 1,
        "arc4random" => {
            let v = ns.next_rand() as u32;
            ret(ns, v as u64)
        }
        "arc4random_uniform" => {
            let v = ns.next_rand() % a0.max(1);
            ret(ns, v)
        }
        "drand48" => {
            let v = (ns.next_rand() >> 11) as f64 / (1u64 << 53) as f64;
            retf(ns, v, true)
        }
        "time" => {
            let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            if a0 != 0 {
                ns.mem.wr(a0, 8, t)?;
            }
            ret(ns, t)
        }
        "clock_gettime" | "gettimeofday" => {
            let d = if name == "clock_gettime" && a0 != 0 { vm.started.elapsed() } else { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default() };
            let p = if name == "clock_gettime" { a1 } else { a0 };
            if p != 0 {
                ns.mem.wr(p, 8, d.as_secs())?;
                ns.mem.wr(p + 8, 8, if name == "clock_gettime" { d.subsec_nanos() as u64 } else { d.subsec_micros() as u64 })?;
            }
            ret(ns, 0)
        }
        "clock" => ret(ns, vm.started.elapsed().as_micros() as u64),
        "usleep" | "nanosleep" | "sleep" | "sched_yield" | "pthread_yield" => ret(ns, 0),
        "sin" => m1!(f64::sin, true),
        "cos" => m1!(f64::cos, true),
        "tan" => m1!(f64::tan, true),
        "asin" => m1!(f64::asin, true),
        "acos" => m1!(f64::acos, true),
        "atan" => m1!(f64::atan, true),
        "sinh" => m1!(f64::sinh, true),
        "cosh" => m1!(f64::cosh, true),
        "tanh" => m1!(f64::tanh, true),
        "exp" => m1!(f64::exp, true),
        "exp2" => m1!(f64::exp2, true),
        "log" => m1!(f64::ln, true),
        "log2" => m1!(f64::log2, true),
        "log10" => m1!(f64::log10, true),
        "sqrt" => m1!(f64::sqrt, true),
        "cbrt" => m1!(f64::cbrt, true),
        "floor" => m1!(f64::floor, true),
        "ceil" => m1!(f64::ceil, true),
        "round" => m1!(f64::round, true),
        "trunc" => m1!(f64::trunc, true),
        "fabs" => m1!(f64::abs, true),
        "rint" | "nearbyint" => m1!(f64::round_ties_even, true),
        "sinf" => m1!(f64::sin, false),
        "cosf" => m1!(f64::cos, false),
        "tanf" => m1!(f64::tan, false),
        "asinf" => m1!(f64::asin, false),
        "acosf" => m1!(f64::acos, false),
        "atanf" => m1!(f64::atan, false),
        "expf" => m1!(f64::exp, false),
        "exp2f" => m1!(f64::exp2, false),
        "logf" => m1!(f64::ln, false),
        "log2f" => m1!(f64::log2, false),
        "log10f" => m1!(f64::log10, false),
        "sqrtf" => m1!(f64::sqrt, false),
        "floorf" => m1!(f64::floor, false),
        "ceilf" => m1!(f64::ceil, false),
        "roundf" => m1!(f64::round, false),
        "truncf" => m1!(f64::trunc, false),
        "fabsf" => m1!(f64::abs, false),
        "tanhf" => m1!(f64::tanh, false),
        "atan2" => m2!(f64::atan2, true),
        "atan2f" => m2!(f64::atan2, false),
        "pow" => m2!(f64::powf, true),
        "powf" => m2!(f64::powf, false),
        "fmod" => m2!(|a: f64, b: f64| a % b, true),
        "fmodf" => m2!(|a: f64, b: f64| a % b, false),
        "hypot" => m2!(f64::hypot, true),
        "hypotf" => m2!(f64::hypot, false),
        "fmin" => m2!(f64::min, true),
        "fmax" => m2!(f64::max, true),
        "fminf" => m2!(f64::min, false),
        "fmaxf" => m2!(f64::max, false),
        "ldexp" | "ldexpf" | "scalbn" | "scalbnf" => {
            let d = !name.ends_with('f');
            let v = fa(ns, 0, d) * 2f64.powi(a0 as i32);
            retf(ns, v, d)
        }
        "lround" | "llround" | "lroundf" | "llroundf" => {
            let v = fa(ns, 0, !name.ends_with('f')).round();
            ret(ns, v as i64 as u64)
        }
        "lrint" | "lrintf" => {
            let v = fa(ns, 0, !name.ends_with('f')).round_ties_even();
            ret(ns, v as i64 as u64)
        }
        "sincosf" | "sincos" => {
            let d = name == "sincos";
            let v = fa(ns, 0, d);
            let (s, c) = v.sin_cos();
            if d {
                ns.mem.wr(a0, 8, s.to_bits())?;
                ns.mem.wr(a1, 8, c.to_bits())?;
            } else {
                ns.mem.wr(a0, 4, (s as f32).to_bits() as u64)?;
                ns.mem.wr(a1, 4, (c as f32).to_bits() as u64)?;
            }
        }
        "__errno" | "__errno_location" => {
            let e = ns.errno;
            ret(ns, e)
        }
        "getpid" | "gettid" | "getuid" | "geteuid" => ret(ns, 10_000),
        "pthread_self" => ret(ns, 1),
        "pthread_equal" => ret(ns, (a0 == a1) as u64),
        "pthread_create" => {
            ns.log.push("pthread_create: KITE runs native code on one thread; new native threads are refused".into());
            ret(ns, 11)
        }
        "pthread_key_create" => {
            let k = ns.next_key;
            ns.next_key += 1;
            ns.mem.wr(a0, 4, k)?;
            ret(ns, 0)
        }
        "pthread_getspecific" => {
            let v = ns.keys.get(&(a0 & 0xffff_ffff)).copied().unwrap_or(0);
            ret(ns, v)
        }
        "pthread_setspecific" => {
            ns.keys.insert(a0 & 0xffff_ffff, a1);
            ret(ns, 0)
        }
        "__kite_tlsdesc" => {
            let v = ns.mem.rd(a0 + 8, 8)?;
            ret(ns, v)
        }
        "__android_log_print" | "__android_log_vprint" | "__android_log_write" | "__android_log_buf_print" | "__android_log_assert" => {
            let (tag_a, fmt_a, mut src) = match name {
                "__android_log_print" => (a1, a2, Src::Regs { gi: 3, fi: 0, sp: ns.cpu.sp }),
                "__android_log_vprint" => (a1, a2, Src::VaList { at: x(ns, 3) }),
                "__android_log_buf_print" => (a2, x(ns, 3), Src::Regs { gi: 4, fi: 0, sp: ns.cpu.sp }),
                "__android_log_assert" => (a1, a2, Src::Regs { gi: 3, fi: 0, sp: ns.cpu.sp }),
                _ => (a1, a2, Src::Array { at: 0 }),
            };
            let tag = ns.cstr(tag_a);
            let f = ns.cstr(fmt_a);
            let msg = if name == "__android_log_write" { f } else { cformat(ns, &f, &mut src).unwrap_or(f) };
            if ns.log.len() < 2000 {
                ns.log.push(format!("{tag}: {msg}"));
            }
            if name == "__android_log_assert" {
                return fatal(format!("Native assertion failed: {msg}"));
            }
            ret(ns, 1)
        }
        "printf" | "vprintf" | "puts" | "fprintf" | "vfprintf" | "fputs" | "putchar" | "fputc" | "fwrite" | "fflush" => {
            let s = match name {
                "printf" => {
                    let f = ns.cstr(a0);
                    let mut src = Src::Regs { gi: 1, fi: 0, sp: ns.cpu.sp };
                    cformat(ns, &f, &mut src).unwrap_or(f)
                }
                "vprintf" => {
                    let f = ns.cstr(a0);
                    let mut src = Src::VaList { at: a1 };
                    cformat(ns, &f, &mut src).unwrap_or(f)
                }
                "fprintf" => {
                    let f = ns.cstr(a1);
                    let mut src = Src::Regs { gi: 2, fi: 0, sp: ns.cpu.sp };
                    cformat(ns, &f, &mut src).unwrap_or(f)
                }
                "vfprintf" => {
                    let f = ns.cstr(a1);
                    let mut src = Src::VaList { at: a2 };
                    cformat(ns, &f, &mut src).unwrap_or(f)
                }
                "puts" | "fputs" => ns.cstr(a0),
                "fwrite" => String::from_utf8_lossy(ns.mem.read(a0, (a1 * a2).min(4096) as usize)?).into_owned(),
                "putchar" | "fputc" => ((a0 as u8) as char).to_string(),
                _ => String::new(),
            };
            if !s.trim().is_empty() && ns.log.len() < 2000 {
                ns.log.push(s.trim_end().to_string())
            }
            ret(ns, if name == "fwrite" { a2 } else { s.len() as u64 })
        }
        "sprintf" | "snprintf" | "vsprintf" | "vsnprintf" | "__sprintf_chk" | "__snprintf_chk" | "__vsnprintf_chk" | "__vsprintf_chk" | "asprintf" | "vasprintf" => {
            let (dst, lim, fmt_a, mut src) = match name {
                "sprintf" => (a0, u64::MAX, a1, Src::Regs { gi: 2, fi: 0, sp: ns.cpu.sp }),
                "snprintf" => (a0, a1, a2, Src::Regs { gi: 3, fi: 0, sp: ns.cpu.sp }),
                "vsprintf" => (a0, u64::MAX, a1, Src::VaList { at: a2 }),
                "vsnprintf" => (a0, a1, a2, Src::VaList { at: x(ns, 3) }),
                "__sprintf_chk" => (a0, u64::MAX, x(ns, 3), Src::Regs { gi: 4, fi: 0, sp: ns.cpu.sp }),
                "__snprintf_chk" => (a0, a1, x(ns, 4), Src::Regs { gi: 5, fi: 0, sp: ns.cpu.sp }),
                "__vsnprintf_chk" => (a0, a1, x(ns, 4), Src::VaList { at: x(ns, 5) }),
                "__vsprintf_chk" => (a0, u64::MAX, x(ns, 3), Src::VaList { at: x(ns, 4) }),
                "asprintf" => (a0, u64::MAX, a1, Src::Regs { gi: 2, fi: 0, sp: ns.cpu.sp }),
                _ => (a0, u64::MAX, a1, Src::VaList { at: a2 }),
            };
            let f = ns.cstr(fmt_a);
            let s = cformat(ns, &f, &mut src)?;
            if name.contains("asprintf") {
                let p = ns.new_cstr(&s);
                ns.mem.wr(dst, 8, p)?;
            } else if lim > 0 {
                let n = s.len().min(lim.saturating_sub(1) as usize);
                ns.mem.write(dst, &s.as_bytes()[..n])?;
                ns.mem.wr(dst + n as u64, 1, 0)?;
            }
            ret(ns, s.len() as u64)
        }
        "sscanf" => ret(ns, 0),
        "abort" | "exit" | "_exit" | "__assert" | "__assert2" | "__cxa_throw" | "_ZSt9terminatev" | "__cxa_pure_virtual" | "__stack_chk_fail" | "__fortify_fatal" => {
            let detail = if name == "__assert2" { format!(": {} ({}:{})", ns.cstr(x(ns, 3)), ns.cstr(a0), a1) } else { String::new() };
            return fatal(format!("Native code stopped the app ({name}{detail})"));
        }
        "__cxa_atexit" | "atexit" | "__cxa_finalize" | "__register_atfork" | "pthread_atfork" => ret(ns, 0),
        "pthread_mutex_init" | "pthread_mutex_lock" | "pthread_mutex_unlock" | "pthread_mutex_trylock" | "pthread_mutex_destroy" | "pthread_mutexattr_init" | "pthread_mutexattr_settype" | "pthread_mutexattr_destroy" | "pthread_cond_init" | "pthread_cond_signal" | "pthread_cond_broadcast" | "pthread_cond_destroy" | "pthread_rwlock_rdlock" | "pthread_rwlock_wrlock" | "pthread_rwlock_unlock" | "pthread_rwlock_init" | "pthread_attr_init" | "pthread_attr_destroy" | "pthread_attr_setstacksize" | "pthread_attr_setdetachstate" | "pthread_detach" | "pthread_setname_np" | "pthread_key_delete" | "sem_init" | "sem_post" | "sem_destroy" | "prctl" | "sigaction" | "signal" | "sigemptyset" | "sigaddset" | "pthread_sigmask" | "setpriority" | "__system_property_get" | "madvise" | "mprotect" | "munmap" | "fclose" | "close" | "setlocale" => ret(ns, 0),
        "pthread_cond_wait" | "pthread_cond_timedwait" | "sem_wait" | "pthread_join" => {
            return fatal(format!("Native code waits on another thread ({name}), which KITE does not run"));
        }
        "pthread_getattr_np" | "pthread_attr_getstack" => ret(ns, 0),
        "sysconf" => ret(ns, match a0 { 39 | 40 => 4096, 96 | 97 | 83 | 84 => 4, _ => 0 }),
        "getpagesize" => ret(ns, 4096),
        "mmap" | "mmap64" => {
            let p = ns.malloc((a1 + 4095) & !4095);
            ret(ns, if p == 0 { u64::MAX } else { p })
        }
        "fopen" | "open" | "openat" | "fdopen" | "opendir" | "popen" => {
            ns.mem.wr(ns.errno, 4, 2)?;
            ret(ns, if name == "fopen" || name == "fdopen" || name == "opendir" || name == "popen" { 0 } else { u64::MAX })
        }
        "getenv" | "dladdr" | "dlerror" | "dl_iterate_phdr" | "dlclose" | "__cxa_begin_catch" | "__cxa_end_catch" | "__cxa_allocate_exception" | "__gxx_personality_v0" | "_Unwind_Resume" | "localtime" | "localtime_r" | "gmtime" | "gmtime_r" | "android_set_abort_message" => ret(ns, 0),
        "dlsym" => {
            let n = ns.cstr(a1);
            let found = ns.libs.iter().find_map(|l| l.exports.get(&n).copied());
            let v = found.unwrap_or_else(|| if known_import(&n) { ns.thunk(&n) } else { 0 });
            ret(ns, v)
        }
        "AAsset_getLength" | "AAsset_getLength64" | "AAsset_getRemainingLength" | "AAsset_getRemainingLength64" => {
            let v = ns.assets.get(&a0).map(|(d, p)| if name.contains("Remaining") { d.len() - p } else { d.len() }).unwrap_or(0);
            ret(ns, v as u64)
        }
        "AAsset_read" => {
            let chunk = ns.assets.get_mut(&a0).map(|(d, p)| {
                let n = (a2 as usize).min(d.len() - *p);
                let c = d[*p..*p + n].to_vec();
                *p += n;
                c
            });
            match chunk {
                Some(c) => {
                    ns.mem.write(a1, &c)?;
                    ret(ns, c.len() as u64)
                }
                None => ret(ns, u64::MAX),
            }
        }
        "AAsset_seek" | "AAsset_seek64" => {
            let r = ns.assets.get_mut(&a0).map(|(d, p)| {
                let base = match a2 { 1 => *p as i64, 2 => d.len() as i64, _ => 0 };
                *p = (base + a1 as i64).clamp(0, d.len() as i64) as usize;
                *p as u64
            });
            ret(ns, r.unwrap_or(u64::MAX))
        }
        "AAsset_getBuffer" => {
            let d = ns.assets.get(&a0).map(|(d, _)| d.clone());
            match d {
                Some(d) => {
                    let p = ns.malloc(d.len() as u64 + 1);
                    ns.mem.write(p, &d)?;
                    ret(ns, p)
                }
                None => ret(ns, 0),
            }
        }
        "AAsset_close" => {
            ns.assets.remove(&a0);
        }
        "__kite_unused" => (),
        _ => return fatal(format!("Native code called {name}, which KITE does not provide")),
    }
    Ok(())
}
fn known_import(n: &str) -> bool {
    matches!(n, "malloc" | "free" | "calloc" | "realloc" | "memcpy" | "memset" | "strlen" | "printf" | "__android_log_print" | "sin" | "cos" | "sqrt" | "pow")
}
fn syscall(rc: &Shared) -> VR<()> {
    let mut ns = rc.borrow_mut();
    let ns = &mut *ns;
    let nr = ns.cpu.x[8];
    let (a0, a1, a2) = (ns.cpu.x[0], ns.cpu.x[1], ns.cpu.x[2]);
    let r: i64 = match nr {
        64 => {
            if a0 == 1 || a0 == 2 {
                let s = String::from_utf8_lossy(ns.mem.read(a1, a2.min(4096) as usize)?).into_owned();
                if ns.log.len() < 2000 {
                    ns.log.push(s.trim_end().to_string())
                }
            }
            a2 as i64
        }
        63 => 0,
        93 | 94 => return fatal(format!("Native code exited with status {}", a0 as i32)),
        172 | 178 | 174 | 175 => 10_000,
        113 => {
            let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
            ns.mem.wr(a1, 8, d.as_secs())?;
            ns.mem.wr(a1 + 8, 8, d.subsec_nanos() as u64)?;
            0
        }
        222 => {
            let p = ns.malloc((a1 + 4095) & !4095);
            if p == 0 { -12 } else { p as i64 }
        }
        215 | 226 | 124 | 98 | 101 | 134 | 135 | 261 | 167 | 233 => 0,
        278 => {
            let mut v = vec![0u8; a1.min(4096) as usize];
            for b in v.iter_mut() {
                *b = ns.next_rand() as u8
            }
            ns.mem.write(a0, &v)?;
            v.len() as i64
        }
        56 => -2,
        57 => 0,
        29 => -25,
        _ => {
            ns.log.push(format!("KITE: unsupported system call {nr}"));
            -38
        }
    };
    ns.cpu.x[0] = r as u64;
    Ok(())
}

// ---------------- JNI ----------------
fn class_cid(vm: &mut Vm, c: Ref) -> VR<u32> {
    match vm.o(c).map(|o| &o.n) {
        Ok(Native::Class(cid)) => Ok(*cid),
        _ => {
            let cid = vm.cls_of(c).ok_or("bad jclass")?;
            Ok(cid)
        }
    }
}
fn field_slot(vm: &Vm, cid: u32, name: &str) -> Option<u32> {
    let n = vm.syms.find(name)?;
    let mut c = Some(cid);
    while let Some(k) = c {
        if let Some(s) = vm.classes[k as usize].islots.get(&n) {
            return Some(*s);
        }
        c = vm.classes[k as usize].sup;
    }
    None
}
fn get_field(vm: &mut Vm, o: Ref, name: &str) -> VR<u64> {
    let cid = vm.cls_of(o).ok_or("null object")?;
    if let Some(s) = field_slot(vm, cid, name) {
        return Ok(vm.o(o)?.f.get(s as usize).copied().unwrap_or(0));
    }
    let n = vm.sym(name);
    super::fw::field_read(vm, o, n)
}
fn set_field(vm: &mut Vm, o: Ref, name: &str, v: u64) -> VR<()> {
    let cid = vm.cls_of(o).ok_or("null object")?;
    if let Some(s) = field_slot(vm, cid, name) {
        if let Some(x) = vm.om(o)?.f.get_mut(s as usize) {
            *x = v
        }
        return Ok(());
    }
    vm.xset(o, name, v);
    Ok(())
}
fn static_of(vm: &mut Vm, cid: u32, name: &str) -> VR<Option<(u32, u32)>> {
    vm.init_class(cid)?;
    let n = vm.sym(name);
    let mut c = Some(cid);
    while let Some(k) = c {
        if vm.classes[k as usize].statics.contains_key(&n) {
            return Ok(Some((k, n)));
        }
        c = vm.classes[k as usize].sup;
    }
    Ok(None)
}
fn to_words(c: u8, v: u64, out: &mut Vec<u32>) {
    match c {
        b'J' | b'D' => {
            out.push(v as u32);
            out.push((v >> 32) as u32)
        }
        _ => out.push(v as u32),
    }
}
fn java_args(ns: &mut NativeState, desc: &str, src: &mut Src) -> R2<Vec<u32>> {
    let mut out = vec![];
    for p in params(desc) {
        let c = p.as_bytes()[0];
        match c {
            b'F' => {
                let v = next_f(ns, src, true)?;
                out.push((v as f32).to_bits())
            }
            b'D' => {
                let v = next_f(ns, src, false)?;
                to_words(b'D', v.to_bits(), &mut out)
            }
            b'J' => {
                let v = next_int(ns, src)?;
                to_words(b'J', v, &mut out)
            }
            b'Z' => out.push((next_int(ns, src)? & 0xff != 0) as u32),
            b'B' => out.push(next_int(ns, src)? as i8 as i32 as u32),
            b'C' => out.push(next_int(ns, src)? as u16 as u32),
            b'S' => out.push(next_int(ns, src)? as i16 as i32 as u32),
            _ => out.push(next_int(ns, src)? as u32),
        }
    }
    Ok(out)
}
fn put_ret(ns: &mut NativeState, kind: u8, v: u64) {
    match kind {
        b'F' => ns.cpu.q[0] = (v as u32) as u128,
        b'D' => ns.cpu.q[0] = v as u128,
        b'Z' => ns.cpu.x[0] = v & 1,
        b'B' => ns.cpu.x[0] = v as i8 as i64 as u64,
        b'C' => ns.cpu.x[0] = v & 0xffff,
        b'S' => ns.cpu.x[0] = v as i16 as i64 as u64,
        b'I' => ns.cpu.x[0] = v as i32 as i64 as u64,
        b'V' => (),
        b'J' => ns.cpu.x[0] = v,
        _ => ns.cpu.x[0] = v & 0xffff_ffff,
    }
}
fn arr_kind(vm: &Vm, r: Ref) -> u8 {
    vm.class_name_of(r).as_bytes().get(1).copied().unwrap_or(b'I')
}
fn read_elems(vm: &Vm, r: Ref, start: usize, n: usize, k: u8) -> VR<Vec<u8>> {
    let a = vm.arr(r)?;
    if start + n > a.len() {
        return fatal("JNI array region out of bounds");
    }
    let es = esize(k);
    let mut out = Vec::with_capacity(n * es);
    for i in start..start + n {
        let v = a.get(i).unwrap_or(0);
        out.extend_from_slice(&v.to_le_bytes()[..es]);
    }
    Ok(out)
}
fn write_elems(vm: &mut Vm, r: Ref, start: usize, bytes: &[u8], k: u8) -> VR<()> {
    let es = esize(k);
    let a = vm.arr_mut(r)?;
    for (j, c) in bytes.chunks_exact(es).enumerate() {
        let mut v = [0u8; 8];
        v[..es].copy_from_slice(c);
        let raw = u64::from_le_bytes(v);
        let val = match k {
            b'B' | b'Z' => raw as u8 as i8 as i64 as u64,
            b'S' => raw as u16 as i16 as i64 as u64,
            b'I' | b'F' => raw as u32 as i32 as i64 as u64,
            _ => raw,
        };
        a.set(start + j, val);
    }
    Ok(())
}
fn jni(vm: &mut Vm, rc: &Shared, i: usize) -> VR<()> {
    let (a1, a2, a3, a4) = {
        let ns = rc.borrow();
        (x(&ns, 1), x(&ns, 2), x(&ns, 3), x(&ns, 4))
    };
    let lr = rc.borrow().cpu.x[30];
    let r = jni_inner(vm, rc, i, a1, a2, a3, a4);
    let mut ns = rc.borrow_mut();
    ns.cpu.x[30] = lr;
    match r {
        Ok(()) => Ok(()),
        Err(Ex::Throw(t)) => {
            ns.pending = t;
            ns.cpu.x[0] = 0;
            ns.cpu.q[0] = 0;
            Ok(())
        }
        Err(e) => Err(e),
    }
}
#[allow(clippy::too_many_arguments)]
fn jni_inner(vm: &mut Vm, rc: &Shared, i: usize, a1: u64, a2: u64, a3: u64, a4: u64) -> VR<()> {
    let r1 = a1 as Ref;
    macro_rules! out {
        ($v:expr) => {{
            let v = $v;
            ret(&mut rc.borrow_mut(), v as u64);
            return Ok(());
        }};
    }
    match jni_slot(i) {
        Jni::Call { ret: rk, form, kind } => {
            let mid_arg = if kind == 1 { a3 } else { a2 };
            let (cid, name, desc, _st) = rc.borrow().methods.get(mid_arg.wrapping_sub(1) as usize).cloned().ok_or("Invalid jmethodID")?;
            let first = if kind == 1 { 4 } else { 3 };
            let args = {
                let mut ns = rc.borrow_mut();
                let sp = ns.cpu.sp;
                let fi = 0;
                let mut src = match form {
                    0 => Src::Regs { gi: first, fi, sp },
                    1 => Src::VaList { at: ns.cpu.x[first] },
                    _ => Src::Array { at: ns.cpu.x[first] },
                };
                java_args(&mut ns, &desc, &mut src)?
            };
            let v = if kind == 2 {
                let cls = vm.cname(cid).to_string();
                vm.scall(&cls, &name, &desc, &args)?
            } else if kind == 1 {
                let (n, d) = (vm.sym(&name), vm.sym(&desc));
                match vm.find_method(cid, n, d) {
                    Some(m) if vm.methods[m as usize].code.is_some() => {
                        let mut a = vec![r1];
                        a.extend(args);
                        vm.call(m, &a)?
                    }
                    _ => {
                        let cls = vm.cname(cid).to_string();
                        let mut a = vec![r1];
                        a.extend(args);
                        vm.invoke_host(&cls, &name, &desc, &a)?
                    }
                }
            } else {
                vm.vcall(r1, &name, &desc, &args)?
            };
            if rk == b'L' {
                vm.roots.push(v as Ref);
            }
            put_ret(&mut rc.borrow_mut(), rk, v);
            return Ok(());
        }
        Jni::GetField(k, is_static) => {
            let (cid, name, _desc, _) = rc.borrow().fields.get(a2.wrapping_sub(1) as usize).cloned().ok_or("Invalid jfieldID")?;
            let v = if is_static {
                match static_of(vm, cid, &name)? {
                    Some((c, n)) => vm.classes[c as usize].statics.get(&n).copied().unwrap_or(0),
                    None => {
                        let cls = vm.cname(cid).to_string();
                        let (cs, ns_) = (vm.sym(&cls), vm.sym(&name));
                        vm.fw_static_get(cs, ns_)?
                    }
                }
            } else {
                get_field(vm, r1, &name)?
            };
            if k == b'L' {
                vm.roots.push(v as Ref);
            }
            put_ret(&mut rc.borrow_mut(), k, v);
            return Ok(());
        }
        Jni::SetField(k, is_static) => {
            let (cid, name, _desc, _) = rc.borrow().fields.get(a2.wrapping_sub(1) as usize).cloned().ok_or("Invalid jfieldID")?;
            let v = match k {
                b'F' => rc.borrow().cpu.q[0] as u32 as u64,
                b'D' => rc.borrow().cpu.q[0] as u64,
                b'J' => a3,
                b'Z' => a3 & 1,
                b'B' => a3 as i8 as i32 as u32 as u64,
                b'C' => a3 & 0xffff,
                b'S' => a3 as i16 as i32 as u32 as u64,
                _ => a3 & 0xffff_ffff,
            };
            if is_static {
                if let Some((c, n)) = static_of(vm, cid, &name)? {
                    vm.classes[c as usize].statics.insert(n, v);
                }
            } else {
                set_field(vm, r1, &name, v)?;
            }
            return Ok(());
        }
        Jni::NewArr(k) => {
            let r = vm.new_array(&format!("[{}", k as char), a1 as usize)?;
            vm.roots.push(r);
            out!(r)
        }
        Jni::GetElems(k) => {
            let n = vm.arr(r1)?.len();
            let bytes = read_elems(vm, r1, 0, n, k)?;
            let mut ns = rc.borrow_mut();
            let p = ns.malloc(bytes.len() as u64 + 8);
            ns.mem.write(p, &bytes)?;
            if a2 != 0 {
                ns.mem.wr(a2, 1, 1)?;
            }
            ns.pinned.insert(p, (r1, esize(k)));
            ret(&mut ns, p);
            return Ok(());
        }
        Jni::RelElems(k) => {
            let n = vm.arr(r1)?.len();
            if a3 != 2 {
                let bytes = rc.borrow_mut().mem.read(a2, n * esize(k))?.to_vec();
                write_elems(vm, r1, 0, &bytes, k)?;
            }
            if a3 != 1 {
                let mut ns = rc.borrow_mut();
                ns.pinned.remove(&a2);
                ns.free(a2);
            }
            return Ok(());
        }
        Jni::GetRegion(k) => {
            let bytes = read_elems(vm, r1, a2 as usize, a3 as usize, k)?;
            rc.borrow_mut().mem.write(a4, &bytes)?;
            return Ok(());
        }
        Jni::SetRegion(k) => {
            let bytes = rc.borrow_mut().mem.read(a4, a3 as usize * esize(k))?.to_vec();
            write_elems(vm, r1, a2 as usize, &bytes, k)?;
            return Ok(());
        }
        Jni::Named(name) => match name {
            "GetVersion" => out!(0x0001_0006u64),
            "FindClass" => {
                let n = { let mut ns = rc.borrow_mut(); ns.cstr(a1) };
                let d = if n.starts_with('[') { n.clone() } else { format!("L{};", n.trim_start_matches('L').trim_end_matches(';')) };
                let cid = vm.class_named(&d)?;
                let r = vm.class_obj(cid)?;
                out!(r)
            }
            "GetSuperclass" => {
                let cid = class_cid(vm, r1)?;
                match vm.classes[cid as usize].sup {
                    Some(s) => {
                        let r = vm.class_obj(s)?;
                        out!(r)
                    }
                    None => out!(0),
                }
            }
            "IsAssignableFrom" => {
                let (a, b) = (class_cid(vm, r1)?, class_cid(vm, a2 as Ref)?);
                out!(vm.is_sub(a, b))
            }
            "Throw" => {
                rc.borrow_mut().pending = r1;
                out!(0)
            }
            "ThrowNew" => {
                let msg = { let mut ns = rc.borrow_mut(); ns.cstr(a2) };
                let cid = class_cid(vm, r1)?;
                let cls = vm.cname(cid).to_string();
                let t = vm.make_throwable(&cls, &msg)?;
                rc.borrow_mut().pending = t;
                out!(0)
            }
            "ExceptionOccurred" => out!(rc.borrow().pending),
            "ExceptionCheck" => out!((rc.borrow().pending != 0) as u64),
            "ExceptionClear" => {
                rc.borrow_mut().pending = 0;
                out!(0)
            }
            "ExceptionDescribe" => out!(0),
            "FatalError" => {
                let m = { let mut ns = rc.borrow_mut(); ns.cstr(a1) };
                return fatal(format!("Native FatalError: {m}"));
            }
            "PushLocalFrame" | "EnsureLocalCapacity" | "DeleteLocalRef" | "DeleteWeakGlobalRef" | "MonitorEnter" | "MonitorExit" | "UnregisterNatives" | "ReleaseStringCritical" => out!(0),
            "PopLocalFrame" | "NewLocalRef" => out!(a1),
            "NewGlobalRef" | "NewWeakGlobalRef" => {
                if r1 != 0 {
                    rc.borrow_mut().globals.push(r1)
                }
                out!(a1)
            }
            "DeleteGlobalRef" => {
                let mut ns = rc.borrow_mut();
                if let Some(p) = ns.globals.iter().position(|g| *g == r1) {
                    ns.globals.swap_remove(p);
                }
                ret(&mut ns, 0);
                return Ok(());
            }
            "IsSameObject" => out!((a1 & 0xffff_ffff == a2 & 0xffff_ffff) as u64),
            "GetObjectRefType" => out!(2u64),
            "AllocObject" | "NewObject" | "NewObjectV" | "NewObjectA" => {
                let cid = class_cid(vm, r1)?;
                vm.init_class(cid)?;
                let nat = super::fw::new_native(vm, cid);
                let o = vm.alloc_n(cid, nat)?;
                vm.roots.push(o);
                if name != "AllocObject" {
                    let (_, mname, desc, _) = rc.borrow().methods.get(a2.wrapping_sub(1) as usize).cloned().ok_or("Invalid jmethodID")?;
                    let args = {
                        let mut ns = rc.borrow_mut();
                        let sp = ns.cpu.sp;
                        let mut src = match name {
                            "NewObject" => Src::Regs { gi: 3, fi: 0, sp },
                            "NewObjectV" => Src::VaList { at: a3 },
                            _ => Src::Array { at: a3 },
                        };
                        java_args(&mut ns, &desc, &mut src)?
                    };
                    vm.vcall(o, &mname, &desc, &args)?;
                }
                out!(o)
            }
            "GetObjectClass" => {
                let cid = vm.cls_of(r1).ok_or("null object")?;
                let r = vm.class_obj(cid)?;
                out!(r)
            }
            "IsInstanceOf" => {
                if r1 == 0 {
                    out!(1u64)
                }
                let cid = class_cid(vm, a2 as Ref)?;
                out!(vm.instance_of(r1, cid))
            }
            "GetMethodID" | "GetStaticMethodID" | "GetFieldID" | "GetStaticFieldID" | "FromReflectedMethod" => {
                let cid = class_cid(vm, r1)?;
                vm.init_class(cid)?;
                let (n, d) = { let mut ns = rc.borrow_mut(); (ns.cstr(a2), ns.cstr(a3)) };
                let mut ns = rc.borrow_mut();
                let id = if name.contains("Field") {
                    ns.fields.push((cid, n, d, name.contains("Static")));
                    ns.fields.len()
                } else {
                    ns.methods.push((cid, n, d, name.contains("Static")));
                    ns.methods.len()
                };
                ret(&mut ns, id as u64);
                return Ok(());
            }
            "NewStringUTF" => {
                if a1 == 0 {
                    out!(0)
                }
                let s = { let mut ns = rc.borrow_mut(); let b = mutf8_bytes(&mut ns, a1)?; decode_mutf8(&b) };
                let r = vm.str(&s)?;
                vm.roots.push(r);
                out!(r)
            }
            "NewString" => {
                let units: Vec<u16> = {
                    let mut ns = rc.borrow_mut();
                    let b = ns.mem.read(a1, a2 as usize * 2)?.to_vec();
                    b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect()
                };
                let r = vm.str(&String::from_utf16_lossy(&units))?;
                vm.roots.push(r);
                out!(r)
            }
            "GetStringLength" => {
                let s = str_of(vm, r1)?;
                out!(jlen(&s))
            }
            "GetStringUTFLength" => {
                let s = str_of(vm, r1)?;
                out!(encode_mutf8(&s).len())
            }
            "GetStringUTFChars" | "GetStringChars" | "GetStringCritical" => {
                let s = str_of(vm, r1)?;
                let mut ns = rc.borrow_mut();
                let bytes: Vec<u8> = if name == "GetStringUTFChars" { let mut b = encode_mutf8(&s); b.push(0); b } else { let mut b: Vec<u8> = s.encode_utf16().flat_map(|u| u.to_le_bytes()).collect(); b.extend([0, 0]); b };
                let p = ns.malloc(bytes.len() as u64);
                ns.mem.write(p, &bytes)?;
                if a2 != 0 {
                    ns.mem.wr(a2, 1, 1)?;
                }
                ret(&mut ns, p);
                return Ok(());
            }
            "ReleaseStringUTFChars" | "ReleaseStringChars" => {
                rc.borrow_mut().free(a2);
                out!(0)
            }
            "GetStringRegion" | "GetStringUTFRegion" => {
                let s = str_of(vm, r1)?;
                let units: Vec<u16> = s.encode_utf16().collect();
                let part = units.get(a2 as usize..(a2 + a3) as usize).ok_or("JNI string region out of bounds")?.to_vec();
                let mut ns = rc.borrow_mut();
                if name == "GetStringRegion" {
                    let b: Vec<u8> = part.iter().flat_map(|u| u.to_le_bytes()).collect();
                    ns.mem.write(a4, &b)?;
                } else {
                    let mut b = encode_mutf8(&String::from_utf16_lossy(&part));
                    b.push(0);
                    ns.mem.write(a4, &b)?;
                }
                ret(&mut ns, 0);
                return Ok(());
            }
            "GetArrayLength" => out!(vm.arr(r1)?.len()),
            "NewObjectArray" => {
                let cid = class_cid(vm, a2 as Ref)?;
                let cn = vm.cname(cid).to_string();
                let desc = if cn.starts_with('[') { format!("[{cn}") } else { format!("[{cn}") };
                let r = vm.ref_array(&desc, vec![a3 as Ref; a1 as usize])?;
                vm.roots.push(r);
                out!(r)
            }
            "GetObjectArrayElement" => {
                let v = vm.arr(r1)?.get(a2 as usize);
                match v {
                    Some(v) => {
                        vm.roots.push(v as Ref);
                        out!(v)
                    }
                    None => return Err(vm.throw("Ljava/lang/ArrayIndexOutOfBoundsException;", &a2.to_string())),
                }
            }
            "SetObjectArrayElement" => {
                if !vm.arr_mut(r1)?.set(a2 as usize, a3 & 0xffff_ffff) {
                    return Err(vm.throw("Ljava/lang/ArrayIndexOutOfBoundsException;", &a2.to_string()));
                }
                out!(0)
            }
            "RegisterNatives" => {
                let cid = class_cid(vm, r1)?;
                let cls = vm.cname(cid).trim_start_matches('L').trim_end_matches(';').to_string();
                let mut ns = rc.borrow_mut();
                for k in 0..a3 {
                    let e = a2 + k * 24;
                    let (n, s, f) = (ns.mem.rd(e, 8)?, ns.mem.rd(e + 8, 8)?, ns.mem.rd(e + 16, 8)?);
                    let (n, s) = (ns.cstr(n), ns.cstr(s));
                    ns.registered.insert((cls.clone(), n, s), f);
                }
                ret(&mut ns, 0);
                return Ok(());
            }
            "GetJavaVM" => {
                let mut ns = rc.borrow_mut();
                let j = ns.jvm;
                ns.mem.wr(a1, 8, j)?;
                ret(&mut ns, 0);
                return Ok(());
            }
            "GetPrimitiveArrayCritical" => {
                let k = arr_kind(vm, r1);
                let n = vm.arr(r1)?.len();
                let bytes = read_elems(vm, r1, 0, n, k)?;
                let mut ns = rc.borrow_mut();
                let p = ns.malloc(bytes.len() as u64 + 8);
                ns.mem.write(p, &bytes)?;
                ns.pinned.insert(p, (r1, esize(k)));
                ret(&mut ns, p);
                return Ok(());
            }
            "ReleasePrimitiveArrayCritical" => {
                let k = arr_kind(vm, r1);
                let n = vm.arr(r1)?.len();
                if a3 != 2 {
                    let bytes = rc.borrow_mut().mem.read(a2, n * esize(k))?.to_vec();
                    write_elems(vm, r1, 0, &bytes, k)?;
                }
                rc.borrow_mut().free(a2);
                out!(0)
            }
            "NewDirectByteBuffer" => {
                let bytes = rc.borrow_mut().mem.read(a1, a2 as usize)?.to_vec();
                let b = super::gles::new_nio(vm, b'B', bytes.len())?;
                let arr = vm.byte_array(&bytes)?;
                vm.invoke_host("Ljava/nio/ByteBuffer;", "put", "([B)Ljava/nio/ByteBuffer;", &[b, arr])?;
                vm.invoke_host("Ljava/nio/ByteBuffer;", "flip", "()Ljava/nio/Buffer;", &[b])?;
                vm.roots.push(b);
                out!(b)
            }
            "GetDirectBufferAddress" => out!(0),
            "GetDirectBufferCapacity" => out!(u64::MAX),
            "ToReflectedMethod" | "ToReflectedField" | "FromReflectedField" | "DefineClass" => {
                return fatal(format!("Native code used JNI {name}, which KITE does not provide"));
            }
            _ => return fatal(format!("Native code used JNI slot {i}, which KITE does not provide")),
        },
    }
}
fn mutf8_bytes(ns: &mut NativeState, a: u64) -> R2<Vec<u8>> {
    let mut out = vec![];
    for i in 0..(16u64 << 20) {
        let b = ns.mem.rd(a + i, 1)? as u8;
        if b == 0 {
            break;
        }
        out.push(b)
    }
    Ok(out)
}
fn decode_mutf8(b: &[u8]) -> String {
    // modified UTF-8: 0xC0 0x80 for NUL and surrogate pairs as two 3-byte sequences
    let mut units: Vec<u16> = vec![];
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c < 0x80 {
            units.push(c as u16);
            i += 1
        } else if c & 0xe0 == 0xc0 && i + 1 < b.len() {
            units.push((((c & 0x1f) as u16) << 6) | (b[i + 1] & 0x3f) as u16);
            i += 2
        } else if c & 0xf0 == 0xe0 && i + 2 < b.len() {
            units.push((((c & 0x0f) as u16) << 12) | (((b[i + 1] & 0x3f) as u16) << 6) | (b[i + 2] & 0x3f) as u16);
            i += 3
        } else if c & 0xf8 == 0xf0 && i + 3 < b.len() {
            let cp = (((c & 7) as u32) << 18) | (((b[i + 1] & 0x3f) as u32) << 12) | (((b[i + 2] & 0x3f) as u32) << 6) | (b[i + 3] & 0x3f) as u32;
            let mut buf = [0u16; 2];
            units.extend_from_slice(char::from_u32(cp).unwrap_or('\u{fffd}').encode_utf16(&mut buf));
            i += 4
        } else {
            units.push(0xfffd);
            i += 1
        }
    }
    String::from_utf16_lossy(&units)
}
fn encode_mutf8(s: &str) -> Vec<u8> {
    let mut out = vec![];
    for u in s.encode_utf16() {
        match u {
            1..=0x7f => out.push(u as u8),
            0 | 0x80..=0x7ff => {
                out.push(0xc0 | (u >> 6) as u8);
                out.push(0x80 | (u & 0x3f) as u8)
            }
            _ => {
                out.push(0xe0 | (u >> 12) as u8);
                out.push(0x80 | ((u >> 6) & 0x3f) as u8);
                out.push(0x80 | (u & 0x3f) as u8)
            }
        }
    }
    out
}
pub fn native_log(vm: &mut Vm) -> Vec<String> {
    match &st(vm).native {
        Some(n) => std::mem::take(&mut n.borrow_mut().log),
        None => vec![],
    }
}
#[allow(dead_code)]
fn _unused(_: Arr) {}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mangling_and_params() {
        assert_eq!(mangle("dev/example/my_app/Main"), "dev_example_my_1app_Main");
        assert_eq!(params("(I[JLjava/lang/String;D)V"), ["I", "[J", "Ljava/lang/String;", "D"]);
        assert_eq!(decode_mutf8(&encode_mutf8("a\u{0}é😀")), "a\u{0}é😀");
    }
    #[test]
    fn printf_formats() {
        let mut ns = NativeState::new();
        ns.cpu.x[1] = 42;
        ns.cpu.x[2] = (-7i64) as u64;
        ns.cpu.q[0] = 3.14159f64.to_bits() as u128;
        let s = ns.new_cstr("hi");
        ns.cpu.x[3] = s;
        let mut src = Src::Regs { gi: 1, fi: 0, sp: 0 };
        let out = cformat(&mut ns, "%d|%5d|%.2f|%s|%x", &mut src).unwrap();
        assert_eq!(out, "42|   -7|3.14|hi|0");
    }
}
