//! KITE Dalvik virtual machine: class loading across classesN.dex, virtual and
//! interface dispatch, exceptions with try/catch, green threads, monitors and a
//! conservative mark-and-sweep heap. Guest code only reaches the host through
//! the registered Java and Android shims.
use super::dex::{Code, Dex, Value};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::{Duration, Instant};

pub type Ref = u32;
pub type Sym = u32;
pub type Cid = u32;
pub type Mid = u32;
pub enum Ex {
    Throw(Ref),
    Fatal(String),
}
pub type VR<T> = Result<T, Ex>;
impl From<String> for Ex {
    fn from(s: String) -> Self {
        Ex::Fatal(s)
    }
}
impl From<&str> for Ex {
    fn from(s: &str) -> Self {
        Ex::Fatal(s.into())
    }
}
pub fn fatal<T>(s: impl Into<String>) -> VR<T> {
    Err(Ex::Fatal(s.into()))
}

#[derive(Default)]
pub struct Interner {
    map: HashMap<Rc<str>, Sym>,
    pub names: Vec<Rc<str>>,
}
impl Interner {
    pub fn get(&mut self, s: &str) -> Sym {
        if let Some(&i) = self.map.get(s) {
            return i;
        }
        let r: Rc<str> = Rc::from(s);
        let i = self.names.len() as Sym;
        self.names.push(r.clone());
        self.map.insert(r, i);
        i
    }
    pub fn find(&self, s: &str) -> Option<Sym> {
        self.map.get(s).copied()
    }
}

pub enum Arr {
    I8(Vec<i8>),
    U16(Vec<u16>),
    I16(Vec<i16>),
    I32(Vec<i32>),
    I64(Vec<i64>),
    Ref(Vec<Ref>),
}
impl Arr {
    pub fn len(&self) -> usize {
        match self {
            Arr::I8(v) => v.len(),
            Arr::U16(v) => v.len(),
            Arr::I16(v) => v.len(),
            Arr::I32(v) => v.len(),
            Arr::I64(v) => v.len(),
            Arr::Ref(v) => v.len(),
        }
    }
    pub fn get(&self, i: usize) -> Option<u64> {
        Some(match self {
            Arr::I8(v) => *v.get(i)? as i64 as u64,
            Arr::U16(v) => *v.get(i)? as u64,
            Arr::I16(v) => *v.get(i)? as i64 as u64,
            Arr::I32(v) => *v.get(i)? as u32 as u64,
            Arr::I64(v) => *v.get(i)? as u64,
            Arr::Ref(v) => *v.get(i)? as u64,
        })
    }
    pub fn set(&mut self, i: usize, x: u64) -> bool {
        match self {
            Arr::I8(v) => v.get_mut(i).map(|c| *c = x as i8),
            Arr::U16(v) => v.get_mut(i).map(|c| *c = x as u16),
            Arr::I16(v) => v.get_mut(i).map(|c| *c = x as i16),
            Arr::I32(v) => v.get_mut(i).map(|c| *c = x as i32),
            Arr::I64(v) => v.get_mut(i).map(|c| *c = x as i64),
            Arr::Ref(v) => v.get_mut(i).map(|c| *c = x as Ref),
        }
        .is_some()
    }
    pub fn new(elem: &str, n: usize) -> Arr {
        match elem.as_bytes().first() {
            Some(b'Z' | b'B') => Arr::I8(vec![0; n]),
            Some(b'C') => Arr::U16(vec![0; n]),
            Some(b'S') => Arr::I16(vec![0; n]),
            Some(b'I' | b'F') => Arr::I32(vec![0; n]),
            Some(b'J' | b'D') => Arr::I64(vec![0; n]),
            _ => Arr::Ref(vec![0; n]),
        }
    }
    pub fn bytes(&self) -> usize {
        self.len()
            * match self {
                Arr::I8(_) => 1,
                Arr::U16(_) | Arr::I16(_) => 2,
                Arr::I32(_) | Arr::Ref(_) => 4,
                Arr::I64(_) => 8,
            }
    }
}

/// Host state attached to framework objects. `refs` must report every guest
/// reference the payload keeps, so the collector never frees a live object.
pub trait HostData: std::any::Any {
    fn refs(&self, _out: &mut Vec<Ref>) {}
    fn as_any(&self) -> &dyn std::any::Any;
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any;
}
#[macro_export]
macro_rules! host_data {
    ($t:ty) => {
        impl $crate::runtime::vm::HostData for $t {
            fn as_any(&self) -> &dyn std::any::Any { self }
            fn as_any_mut(&mut self) -> &mut dyn std::any::Any { self }
        }
    };
    ($t:ty, $s:ident, $o:ident, $body:block) => {
        impl $crate::runtime::vm::HostData for $t {
            fn refs(&self, $o: &mut Vec<$crate::runtime::vm::Ref>) { let $s = self; $body }
            fn as_any(&self) -> &dyn std::any::Any { self }
            fn as_any_mut(&mut self) -> &mut dyn std::any::Any { self }
        }
    };
}

#[derive(Default)]
pub struct JMap {
    pub buckets: HashMap<i32, Vec<usize>>,
    pub entries: Vec<Option<(Ref, Ref)>>,
    pub len: usize,
    pub sorted: bool,
    pub comparator: Ref,
}

pub enum Native {
    None,
    Str(Rc<str>),
    Sb(String),
    Prim(u64),
    Arr(Arr),
    List(Vec<Ref>),
    Map(Box<JMap>),
    Iter(Vec<Ref>, usize, Ref),
    Class(Cid),
    Host(Box<dyn HostData>),
}

pub struct Obj {
    pub cls: Cid,
    pub f: Vec<u64>,
    pub x: Option<Box<HashMap<Sym, u64>>>,
    pub n: Native,
}

pub struct MethodInfo {
    pub cls: Cid,
    pub name: Sym,
    pub desc: Sym,
    pub flags: u32,
    pub code: Option<Rc<Code>>,
    pub argw: usize,
}
pub struct Class {
    pub name: Sym,
    pub sup: Option<Cid>,
    pub ifaces: Vec<Cid>,
    pub dex: Option<(u16, u32)>,
    pub flags: u32,
    pub methods: HashMap<(Sym, Sym), Mid>,
    pub islots: HashMap<Sym, u32>,
    pub nslots: u32,
    pub statics: HashMap<Sym, u64>,
    pub init: u8,
    pub fw: bool,
    pub obj: Ref,
}

#[derive(Clone)]
pub struct MRef {
    pub cls: Sym,
    pub name: Sym,
    pub desc: Sym,
    pub argw: usize,
    pub ret: u8,
}
#[derive(Clone, Copy)]
pub enum FRes {
    Slot(u32),
    X(Sym),
    Static(Cid, Sym),
    FwStatic(Sym, Sym),
}
#[derive(Clone, Copy)]
pub enum Target {
    Dex(Mid),
    Host(HostFn, Sym, Sym, Sym),
    Stub(Sym, Sym, Sym),
}
pub type HostFn = fn(&mut Vm, &[u32]) -> VR<u64>;

pub struct Frame {
    pub mid: Mid,
    pub code: Rc<Code>,
    pub pc: usize,
    pub at: usize,
    pub base: usize,
    pub dex: u16,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum TState {
    Run,
    Sleep(Instant),
    Wait(Ref, Option<Instant>),
    Lock(Ref),
    Join(u32),
    Done,
}
pub struct Th {
    pub regs: Vec<u32>,
    pub frames: Vec<Frame>,
    pub ret: u64,
    pub exc: Ref,
    pub state: TState,
    pub obj: Ref,
    pub hdepth: usize,
    pub relock: u32,
}
impl Th {
    fn new(obj: Ref) -> Self {
        Th {
            regs: Vec::with_capacity(1024),
            frames: vec![],
            ret: 0,
            exc: 0,
            state: TState::Run,
            obj,
            hdepth: 0,
            relock: 0,
        }
    }
}
enum Exit {
    Done,
    Yield,
}

pub struct Vm {
    pub dexes: Vec<Dex>,
    pub syms: Interner,
    pub defs: HashMap<Sym, (u16, u32)>,
    pub classes: Vec<Class>,
    pub by_name: HashMap<Sym, Cid>,
    pub methods: Vec<MethodInfo>,
    pub heap: Vec<Option<Obj>>,
    free: Vec<Ref>,
    pub bytes: usize,
    allocs: usize,
    mrefs: Vec<Vec<Option<MRef>>>,
    fres: Vec<Vec<Option<FRes>>>,
    tcache: Vec<Vec<Sym>>,
    vcache: HashMap<(u16, u32, Cid), Target>,
    scache: HashMap<(u16, u32), Target>,
    vresolve: HashMap<(Cid, Sym, Sym), Option<Mid>>,
    pub hosts: HashMap<String, HostFn>,
    pub fw_statics: HashMap<(Sym, Sym), u64>,
    interned: HashMap<Rc<str>, Ref>,
    pub th: Th,
    pub tid: u32,
    pub threads: Vec<Option<Th>>,
    pub monitors: HashMap<Ref, (u32, u32)>,
    pub fuel: u64,
    pub cur: (Sym, Sym, Sym),
    pub stubs: std::collections::BTreeMap<String, u32>,
    pub yield_req: bool,
    pub roots: Vec<Ref>,
    pub ext: Option<Box<dyn std::any::Any>>,
    pub started: Instant,
    pub obj_cid: Cid,
    pub str_cid: Cid,
    pub jni: Option<fn(&mut Vm, Mid, &[u32]) -> VR<u64>>,
    pub last_error: String,
    pub traces: HashMap<Ref, String>,
}

pub fn argw(desc: &str) -> usize {
    let mut n = 0;
    let b = desc.as_bytes();
    let mut i = 1;
    while i < b.len() && b[i] != b')' {
        match b[i] {
            b'J' | b'D' => n += 2,
            b'L' => {
                n += 1;
                while i < b.len() && b[i] != b';' {
                    i += 1
                }
            }
            b'[' => {
                n += 1;
                while b[i] == b'[' {
                    i += 1
                }
                if b[i] == b'L' {
                    while i < b.len() && b[i] != b';' {
                        i += 1
                    }
                }
            }
            _ => n += 1,
        }
        i += 1;
    }
    n
}
pub fn ret_char(desc: &str) -> u8 {
    desc.rsplit(')').next().and_then(|s| s.bytes().next()).unwrap_or(b'V')
}

impl Vm {
    pub fn new(dexes: Vec<Dex>) -> Self {
        let mut vm = Vm {
            mrefs: dexes.iter().map(|d| vec![None; d.methods.len()]).collect(),
            fres: dexes.iter().map(|d| vec![None; d.fields.len()]).collect(),
            tcache: vec![],
            dexes,
            syms: Interner::default(),
            defs: HashMap::new(),
            classes: vec![],
            by_name: HashMap::new(),
            methods: vec![],
            heap: vec![None],
            free: vec![],
            bytes: 0,
            allocs: 0,
            vcache: HashMap::new(),
            scache: HashMap::new(),
            vresolve: HashMap::new(),
            hosts: HashMap::new(),
            fw_statics: HashMap::new(),
            interned: HashMap::new(),
            th: Th::new(0),
            tid: 0,
            threads: vec![None],
            monitors: HashMap::new(),
            fuel: 0,
            cur: (0, 0, 0),
            stubs: Default::default(),
            yield_req: false,
            roots: vec![],
            ext: None,
            started: Instant::now(),
            obj_cid: 0,
            str_cid: 0,
            jni: None,
            last_error: String::new(),
            traces: HashMap::new(),
        };
        let mut tc = vec![];
        for (di, d) in vm.dexes.iter().enumerate() {
            let mut v = vec![];
            for t in 0..d.types.len() {
                v.push(0)
            }
            tc.push(v);
            let _ = di;
        }
        for di in 0..vm.dexes.len() {
            for t in 0..vm.dexes[di].types.len() {
                let name = vm.dexes[di].ty(t as u32).to_string();
                tc[di][t] = vm.syms.get(&name);
            }
            for (ci, c) in vm.dexes[di].classes.iter().enumerate() {
                if api_stub(&vm.dexes[di], c) {
                    // R8 ships throwing stand-ins for newer platform classes; the platform copy wins as on a device.
                    continue;
                }
                let s = tc[di][c.ty as usize];
                vm.defs.entry(s).or_insert((di as u16, ci as u32));
            }
        }
        vm.tcache = tc;
        vm.obj_cid = vm.class_named("Ljava/lang/Object;").unwrap_or(0);
        vm.str_cid = vm.class_named("Ljava/lang/String;").unwrap_or(0);
        vm
    }
    pub fn sym(&mut self, s: &str) -> Sym {
        self.syms.get(s)
    }
    pub fn name(&self, s: Sym) -> &str {
        &self.syms.names[s as usize]
    }
    pub fn cname(&self, c: Cid) -> &str {
        self.name(self.classes[c as usize].name)
    }
    pub fn tsym(&self, dex: u16, t: u32) -> Sym {
        self.tcache[dex as usize][t as usize]
    }

    // ---------- classes ----------
    pub fn class_named(&mut self, name: &str) -> VR<Cid> {
        let s = self.sym(name);
        self.class(s)
    }
    pub fn class(&mut self, name: Sym) -> VR<Cid> {
        if let Some(&c) = self.by_name.get(&name) {
            return Ok(c);
        }
        if self.classes.len() > 200_000 {
            return fatal("Class limit");
        }
        let cid = self.classes.len() as Cid;
        self.by_name.insert(name, cid);
        self.classes.push(Class {
            name,
            sup: None,
            ifaces: vec![],
            dex: None,
            flags: 0,
            methods: HashMap::new(),
            islots: HashMap::new(),
            nslots: 0,
            statics: HashMap::new(),
            init: 2,
            fw: true,
            obj: 0,
        });
        let text = self.name(name).to_string();
        if let Some(&(di, ci)) = self.defs.get(&name) {
            let (sup, ifaces, flags) = {
                let d = &self.dexes[di as usize].classes[ci as usize];
                (d.sup, d.ifaces.clone(), d.flags)
            };
            let sup = match sup {
                Some(t) => Some(self.class(self.tsym(di, t))?),
                None => None,
            };
            let mut ic = vec![];
            for t in ifaces {
                ic.push(self.class(self.tsym(di, t))?)
            }
            let base = sup.map(|s| self.classes[s as usize].nslots).unwrap_or(0);
            let (ifs, sfs, ms) = {
                let d = &self.dexes[di as usize];
                let c = &d.classes[ci as usize];
                let ifs: Vec<u32> = c.ifields.iter().map(|f| d.fields[f.0 as usize].name).collect();
                let sfs: Vec<(u32, u32)> = c
                    .sfields
                    .iter()
                    .map(|f| (d.fields[f.0 as usize].name, d.fields[f.0 as usize].ty))
                    .collect();
                let ms: Vec<(u32, u32, u32, Option<Rc<Code>>)> = c
                    .methods
                    .iter()
                    .map(|m| {
                        let id = &d.methods[m.idx as usize];
                        (id.name, id.proto, m.flags, m.code.clone())
                    })
                    .collect();
                (ifs, sfs, ms)
            };
            let mut islots = HashMap::new();
            for (i, n) in ifs.iter().enumerate() {
                let s = self.sym(&self.dexes[di as usize].strings[*n as usize].clone());
                islots.insert(s, base + i as u32);
            }
            let mut statics = HashMap::new();
            let values = self.dexes[di as usize].classes[ci as usize].statics.clone();
            for (i, (n, t)) in sfs.iter().enumerate() {
                let s = self.sym(&self.dexes[di as usize].strings[*n as usize].clone());
                let v = match values.get(i) {
                    Some(v) => self.const_value(di, v)?,
                    None => 0,
                };
                let _ = t;
                statics.insert(s, v);
            }
            let mut methods = HashMap::new();
            for (n, p, f, code) in ms {
                let ns = self.sym(&self.dexes[di as usize].strings[n as usize].clone());
                let desc = self.dexes[di as usize].desc(p);
                let ds = self.sym(&desc);
                let mid = self.methods.len() as Mid;
                self.methods.push(MethodInfo {
                    cls: cid,
                    name: ns,
                    desc: ds,
                    flags: f,
                    code,
                    argw: argw(&desc) + if f & 8 != 0 { 0 } else { 1 },
                });
                methods.insert((ns, ds), mid);
            }
            let c = &mut self.classes[cid as usize];
            c.sup = sup;
            c.ifaces = ic;
            c.dex = Some((di, ci));
            c.flags = flags;
            c.methods = methods;
            c.nslots = base + ifs.len() as u32;
            c.islots = islots;
            c.statics = statics;
            c.init = 0;
            c.fw = false;
        } else if text != "Ljava/lang/Object;" {
            let sup = if text.starts_with('[') {
                Some("Ljava/lang/Object;".to_string())
            } else {
                Some(super::fw::fw_super(&text).to_string())
            };
            let ifaces: Vec<&str> = super::fw::fw_ifaces(&text).to_vec();
            let s = match sup {
                Some(s) => Some(self.class_named(&s)?),
                None => None,
            };
            let mut ic = vec![];
            for i in ifaces {
                ic.push(self.class_named(i)?)
            }
            let c = &mut self.classes[cid as usize];
            c.sup = s;
            c.ifaces = ic;
            c.flags = if super::fw::is_iface(&text) { 0x200 } else { 0 };
        }
        Ok(cid)
    }
    fn const_value(&mut self, di: u16, v: &Value) -> VR<u64> {
        Ok(match v {
            Value::Int(i) => *i as u32 as u64,
            Value::Long(l) => *l as u64,
            Value::Float(f) => f.to_bits() as u64,
            Value::Double(d) => d.to_bits(),
            Value::Bool(b) => *b as u64,
            Value::Str(s) => {
                let t = self.dexes[di as usize].strings[*s as usize].clone();
                self.intern(&t)? as u64
            }
            Value::Type(t) => {
                let c = self.class(self.tsym(di, *t))?;
                self.class_obj(c)? as u64
            }
            _ => 0,
        })
    }
    pub fn is_sub(&self, c: Cid, target: Cid) -> bool {
        if c == target || target == self.obj_cid {
            return true;
        }
        let mut stack = vec![c];
        let mut n = 0;
        while let Some(x) = stack.pop() {
            n += 1;
            if n > 4096 {
                break;
            }
            if x == target {
                return true;
            }
            let k = &self.classes[x as usize];
            if let Some(s) = k.sup {
                stack.push(s)
            }
            stack.extend_from_slice(&k.ifaces);
        }
        let (a, b) = (self.cname(c), self.cname(target));
        if a.starts_with('[') && b.starts_with('[') {
            let (ea, eb) = (&a[1..], &b[1..]);
            if ea == eb {
                return true;
            }
            if (ea.starts_with('L') || ea.starts_with('[')) && (eb.starts_with('L') || eb.starts_with('[')) {
                if let (Some(&x), Some(&y)) = (self.syms.find(ea).and_then(|s| self.by_name.get(&s)), self.syms.find(eb).and_then(|s| self.by_name.get(&s))) {
                    return self.is_sub(x, y);
                }
            }
        }
        false
    }
    pub fn instance_of(&self, r: Ref, target: Cid) -> bool {
        r != 0 && self.heap.get(r as usize).and_then(|o| o.as_ref()).is_some_and(|o| self.is_sub(o.cls, target))
    }
    /// The nearest framework ancestor names of a class, most derived first.
    pub fn fw_chain(&self, c: Cid) -> Vec<Sym> {
        let mut out = vec![];
        let mut cur = Some(c);
        let mut n = 0;
        while let Some(x) = cur {
            let k = &self.classes[x as usize];
            if k.fw {
                out.push(k.name)
            }
            cur = k.sup;
            n += 1;
            if n > 256 {
                break;
            }
        }
        let mut seen = HashSet::new();
        let mut stack = vec![c];
        while let Some(x) = stack.pop() {
            if !seen.insert(x) || seen.len() > 512 {
                continue;
            }
            let k = &self.classes[x as usize];
            for &i in &k.ifaces {
                if self.classes[i as usize].fw && !out.contains(&self.classes[i as usize].name) {
                    out.push(self.classes[i as usize].name)
                }
                stack.push(i)
            }
            if let Some(s) = k.sup {
                stack.push(s)
            }
        }
        out
    }
    pub fn find_method(&mut self, c: Cid, name: Sym, desc: Sym) -> Option<Mid> {
        if let Some(r) = self.vresolve.get(&(c, name, desc)) {
            return *r;
        }
        let mut found = None;
        let mut cur = Some(c);
        while let Some(x) = cur {
            if let Some(&m) = self.classes[x as usize].methods.get(&(name, desc)) {
                found = Some(m);
                break;
            }
            cur = self.classes[x as usize].sup;
        }
        if found.is_none() {
            let mut seen = HashSet::new();
            let mut stack = vec![c];
            while let Some(x) = stack.pop() {
                if !seen.insert(x) {
                    continue;
                }
                let k = &self.classes[x as usize];
                if k.flags & 0x200 != 0 {
                    if let Some(&m) = k.methods.get(&(name, desc)) {
                        if self.methods[m as usize].code.is_some() {
                            found = Some(m);
                            break;
                        }
                    }
                }
                stack.extend_from_slice(&k.ifaces);
                if let Some(s) = k.sup {
                    stack.push(s)
                }
            }
        }
        self.vresolve.insert((c, name, desc), found);
        found
    }
    /// The guest override of `name desc` on the object's class, if the app defines one.
    pub fn guest_method(&mut self, r: Ref, name: &str, desc: &str) -> Option<Mid> {
        let c = self.heap.get(r as usize)?.as_ref()?.cls;
        let (n, d) = (self.syms.find(name)?, self.syms.find(desc)?);
        let m = self.find_method(c, n, d)?;
        let mi = &self.methods[m as usize];
        if mi.code.is_some() || mi.flags & 0x100 != 0 {
            Some(m)
        } else {
            None
        }
    }
    pub fn class_obj(&mut self, c: Cid) -> VR<Ref> {
        if self.classes[c as usize].obj != 0 {
            return Ok(self.classes[c as usize].obj);
        }
        let k = self.class_named("Ljava/lang/Class;")?;
        let r = self.alloc_n(k, Native::Class(c))?;
        self.classes[c as usize].obj = r;
        Ok(r)
    }
    pub fn init_class(&mut self, c: Cid) -> VR<()> {
        if self.classes[c as usize].init != 0 {
            return Ok(());
        }
        self.classes[c as usize].init = 1;
        if let Some(s) = self.classes[c as usize].sup {
            self.init_class(s)?;
        }
        let n = self.sym("<clinit>");
        let d = self.sym("()V");
        if let Some(&m) = self.classes[c as usize].methods.get(&(n, d)) {
            if let Err(e) = self.call(m, &[]) {
                self.classes[c as usize].init = 2;
                return Err(match e {
                    Ex::Throw(t) => {
                        let msg = self.describe(t);
                        Ex::Fatal(format!("Class initializer of {} failed: {msg}", self.cname(c)))
                    }
                    f => f,
                });
            }
        }
        self.classes[c as usize].init = 2;
        Ok(())
    }

    // ---------- heap ----------
    pub fn alloc_n(&mut self, cls: Cid, n: Native) -> VR<Ref> {
        let slots = self.classes[cls as usize].nslots as usize;
        let size = 48 + slots * 8 + match &n {
            Native::Arr(a) => a.bytes(),
            Native::Str(s) => s.len(),
            _ => 0,
        };
        self.bytes += size;
        self.allocs += 1;
        if self.bytes > 768 << 20 {
            return fatal("The app exceeded KITE's 768 MB guest memory limit");
        }
        let o = Obj {
            cls,
            f: vec![0; slots],
            x: None,
            n,
        };
        if let Some(r) = self.free.pop() {
            self.heap[r as usize] = Some(o);
            return Ok(r);
        }
        if self.heap.len() >= 8_000_000 {
            return fatal("Guest object limit reached");
        }
        self.heap.push(Some(o));
        Ok(self.heap.len() as Ref - 1)
    }
    pub fn alloc(&mut self, cls: &str) -> VR<Ref> {
        let c = self.class_named(cls)?;
        self.alloc_n(c, Native::None)
    }
    pub fn new_host(&mut self, cls: &str, d: Box<dyn HostData>) -> VR<Ref> {
        let c = self.class_named(cls)?;
        self.alloc_n(c, Native::Host(d))
    }
    pub fn o(&self, r: Ref) -> VR<&Obj> {
        match self.heap.get(r as usize).and_then(|o| o.as_ref()) {
            Some(o) if r != 0 => Ok(o),
            _ => Err(self.npe_fatal()),
        }
    }
    fn npe_fatal(&self) -> Ex {
        Ex::Fatal("null".into())
    }
    pub fn om(&mut self, r: Ref) -> VR<&mut Obj> {
        if r == 0 {
            return Err(Ex::Fatal("null".into()));
        }
        match self.heap.get_mut(r as usize).and_then(|o| o.as_mut()) {
            Some(o) => Ok(o),
            None => Err(Ex::Fatal("Invalid guest reference".into())),
        }
    }
    pub fn host<T: 'static>(&self, r: Ref) -> Option<&T> {
        match &self.heap.get(r as usize)?.as_ref()?.n {
            Native::Host(h) => h.as_any().downcast_ref(),
            _ => None,
        }
    }
    pub fn host_mut<T: 'static>(&mut self, r: Ref) -> Option<&mut T> {
        match &mut self.heap.get_mut(r as usize)?.as_mut()?.n {
            Native::Host(h) => h.as_any_mut().downcast_mut(),
            _ => None,
        }
    }
    pub fn cls_of(&self, r: Ref) -> Option<Cid> {
        Some(self.heap.get(r as usize)?.as_ref()?.cls)
    }
    pub fn class_name_of(&self, r: Ref) -> String {
        self.cls_of(r).map(|c| self.cname(c).to_string()).unwrap_or_default()
    }
    pub fn xget(&self, r: Ref, name: &str) -> u64 {
        let Some(s) = self.syms.find(name) else { return 0 };
        self.heap
            .get(r as usize)
            .and_then(|o| o.as_ref())
            .and_then(|o| o.x.as_ref())
            .and_then(|m| m.get(&s).copied())
            .unwrap_or(0)
    }
    pub fn xset(&mut self, r: Ref, name: &str, v: u64) {
        let s = self.sym(name);
        if let Ok(o) = self.om(r) {
            o.x.get_or_insert_with(Default::default).insert(s, v);
        }
    }
    pub fn str(&mut self, s: &str) -> VR<Ref> {
        let c = self.str_cid;
        self.alloc_n(c, Native::Str(Rc::from(s)))
    }
    pub fn intern(&mut self, s: &str) -> VR<Ref> {
        if let Some(&r) = self.interned.get(s) {
            return Ok(r);
        }
        let r = self.str(s)?;
        self.interned.insert(Rc::from(s), r);
        Ok(r)
    }
    pub fn s(&self, r: Ref) -> Option<Rc<str>> {
        match &self.heap.get(r as usize)?.as_ref()?.n {
            Native::Str(s) => Some(s.clone()),
            Native::Sb(s) => Some(Rc::from(s.as_str())),
            _ => None,
        }
    }
    pub fn st(&self, r: Ref) -> String {
        self.s(r).map(|s| s.to_string()).unwrap_or_default()
    }
    pub fn arr(&self, r: Ref) -> VR<&Arr> {
        match &self.o(r)?.n {
            Native::Arr(a) => Ok(a),
            _ => fatal("Expected a guest array"),
        }
    }
    pub fn arr_mut(&mut self, r: Ref) -> VR<&mut Arr> {
        match &mut self.om(r)?.n {
            Native::Arr(a) => Ok(a),
            _ => fatal("Expected a guest array"),
        }
    }
    pub fn new_array(&mut self, desc: &str, n: usize) -> VR<Ref> {
        if n > 64 << 20 {
            return Err(self.throw("Ljava/lang/OutOfMemoryError;", "array too large"));
        }
        let c = self.class_named(desc)?;
        self.alloc_n(c, Native::Arr(Arr::new(&desc[1..], n)))
    }
    pub fn ref_array(&mut self, desc: &str, items: Vec<Ref>) -> VR<Ref> {
        let c = self.class_named(desc)?;
        self.alloc_n(c, Native::Arr(Arr::Ref(items)))
    }
    pub fn byte_array(&mut self, b: &[u8]) -> VR<Ref> {
        let c = self.class_named("[B")?;
        self.alloc_n(c, Native::Arr(Arr::I8(b.iter().map(|&x| x as i8).collect())))
    }

    // ---------- exceptions ----------
    pub fn throw(&mut self, cls: &str, msg: &str) -> Ex {
        match self.make_throwable(cls, msg) {
            Ok(r) => Ex::Throw(r),
            Err(e) => e,
        }
    }
    pub fn make_throwable(&mut self, cls: &str, msg: &str) -> VR<Ref> {
        let c = self.class_named(cls)?;
        let r = self.alloc_n(c, Native::None)?;
        let m = if msg.is_empty() { 0 } else { self.str(msg)? };
        self.xset(r, "message", m as u64);
        let mut tr = vec![];
        for f in self.th.frames.iter().rev().take(4) {
            let mi = &self.methods[f.mid as usize];
            let c = self.cname(mi.cls).trim_start_matches('L').trim_end_matches(';').replace('/', ".");
            tr.push(format!("{c}.{}@{}", self.name(mi.name), f.at));
        }
        if self.traces.len() > 256 {
            self.traces.clear();
        }
        self.traces.insert(r, tr.join(" < "));
        Ok(r)
    }
    pub fn npe(&mut self, what: &str) -> Ex {
        self.throw("Ljava/lang/NullPointerException;", what)
    }
    pub fn describe(&self, t: Ref) -> String {
        let mut cls = self.class_name_of(t);
        cls = cls.trim_start_matches('L').trim_end_matches(';').replace('/', ".");
        let m = self.xget(t, "message") as Ref;
        let mut m = if m != 0 { self.st(m) } else { String::new() };
        if m.is_empty() {
            if let Some(o) = self.heap.get(t as usize).and_then(|o| o.as_ref()) {
                if let Some(cid) = self.syms.find("detailMessage").and_then(|s| self.classes[o.cls as usize].islots.get(&s)) {
                    m = self.st(o.f[*cid as usize] as Ref)
                }
            }
        }
        if m.is_empty() { cls } else { format!("{cls}: {m}") }
    }

    // ---------- host registry ----------
    pub fn reg(&mut self, cls: &str, list: &[(&str, HostFn)]) {
        for (k, f) in list {
            self.hosts.insert(format!("{cls}.{k}"), *f);
        }
    }
    fn host_lookup(&self, cls: &str, name: &str, desc: &str) -> Option<HostFn> {
        let params = &desc[..desc.find(')').map(|i| i + 1).unwrap_or(desc.len())];
        let mut key = String::with_capacity(cls.len() + name.len() + params.len() + 1);
        key.push_str(cls);
        key.push('.');
        key.push_str(name);
        let n = key.len();
        key.push_str(params);
        if let Some(f) = self.hosts.get(&key) {
            return Some(*f);
        }
        key.truncate(n);
        self.hosts.get(&key).copied()
    }
    fn resolve_host(&mut self, start: Cid, name: Sym, desc: Sym, refcls: Sym) -> Target {
        let chain = self.fw_chain(start);
        let (n, d) = (self.name(name).to_string(), self.name(desc).to_string());
        for c in chain.iter().chain(std::iter::once(&refcls)) {
            let cn = self.name(*c).to_string();
            if let Some(f) = self.host_lookup(&cn, &n, &d) {
                return Target::Host(f, *c, name, desc);
            }
        }
        if let Some(f) = self.host_lookup("*", &n, &d) {
            return Target::Host(f, chain.first().copied().unwrap_or(refcls), name, desc);
        }
        Target::Stub(chain.first().copied().unwrap_or(refcls), name, desc)
    }
    /// Run a framework method with no app override, from host code.
    pub fn invoke_host(&mut self, cls: &str, name: &str, desc: &str, args: &[u32]) -> VR<u64> {
        let c = self.class_named(cls)?;
        let (n, d) = (self.sym(name), self.sym(desc));
        let rc = self.classes[c as usize].name;
        let t = self.resolve_host(c, n, d, rc);
        self.run_target(t, args)
    }
    fn run_target(&mut self, t: Target, args: &[u32]) -> VR<u64> {
        match t {
            Target::Dex(m) => self.call(m, args),
            Target::Host(f, c, n, d) => {
                let saved = self.cur;
                self.cur = (c, n, d);
                let r = f(self, args);
                self.cur = saved;
                r
            }
            Target::Stub(c, n, d) => self.stub(c, n, d, args),
        }
    }
    fn stub(&mut self, c: Sym, n: Sym, d: Sym, args: &[u32]) -> VR<u64> {
        let (cls, name, desc) = (self.name(c).to_string(), self.name(n).to_string(), self.name(d).to_string());
        let strict = ["Ljava/lang/", "Ljava/util/", "Ljava/math/", "Ljava/text/"]
            .iter()
            .any(|p| cls.starts_with(p))
            && !cls.starts_with("Ljava/util/logging/")
            && !cls.starts_with("Ljava/lang/reflect/")
            && !cls.starts_with("Ljava/lang/invoke/");
        let key = format!("{cls}.{name}{desc}");
        if strict && !matches!(name.as_str(), "<init>" | "finalize") {
            let mut tr = vec![];
            for f in self.th.frames.iter().rev().take(3) {
                let mi = &self.methods[f.mid as usize];
                let c = self.cname(mi.cls).trim_start_matches('L').trim_end_matches(';').replace('/', ".");
                tr.push(format!("{c}.{}@{}", self.name(mi.name), f.at));
            }
            let at = if tr.is_empty() { String::new() } else { format!(" [at {}]", tr.join(" < ")) };
            return fatal(format!("KITE does not implement {}.{name} yet.{at}", cls));
        }
        *self.stubs.entry(key).or_insert(0) += 1;
        if self.stubs.len() > 4096 {
            self.stubs.pop_first();
        }
        let ret = desc.rsplit(')').next().unwrap_or("V").to_string();
        Ok(match ret.as_bytes()[0] {
            b'L' if ret == "Ljava/lang/String;" || ret == "Ljava/lang/CharSequence;" => self.intern("")? as u64,
            // Builder-style setters on framework classes return the receiver.
            b'L' if !args.is_empty() && args[0] != 0 && self.class_name_of(args[0]) == ret && ret == cls => args[0] as u64,
            b'L' => {
                let rs = self.sym(&ret);
                if self.defs.contains_key(&rs) || ret.starts_with("Ljava/") {
                    0
                } else {
                    self.alloc(&ret)? as u64
                }
            }
            b'[' => self.new_array(&ret, 0)? as u64,
            _ => 0,
        })
    }

    // ---------- calls ----------
    pub fn call(&mut self, m: Mid, args: &[u32]) -> VR<u64> {
        let stop = self.th.frames.len();
        if stop > 900 {
            return Err(self.throw("Ljava/lang/StackOverflowError;", ""));
        }
        if !self.push(m, args)? {
            return Ok(self.th.ret);
        }
        self.th.hdepth += 1;
        let r = self.exec(stop);
        self.th.hdepth -= 1;
        match r {
            Ok(_) => Ok(self.th.ret),
            Err(e) => {
                self.th.frames.truncate(stop);
                if let Some(f) = self.th.frames.last() {
                    let n = f.base + f.code.regs;
                    self.th.regs.truncate(n);
                }
                Err(e)
            }
        }
    }
    /// Call `name desc` on `r` through normal virtual dispatch (guest or host).
    pub fn vcall(&mut self, r: Ref, name: &str, desc: &str, args: &[u32]) -> VR<u64> {
        let c = match self.o(r) {
            Ok(o) => o.cls,
            Err(_) => return Err(self.npe(name)),
        };
        let (n, d) = (self.sym(name), self.sym(desc));
        if let Some(m) = self.find_method(c, n, d) {
            if self.methods[m as usize].code.is_some() || self.methods[m as usize].flags & 0x100 != 0 {
                let mut a = vec![r];
                a.extend_from_slice(args);
                return self.call(m, &a);
            }
        }
        let rc = self.classes[c as usize].name;
        let t = self.resolve_host(c, n, d, rc);
        let mut a = vec![r];
        a.extend_from_slice(args);
        self.run_target(t, &a)
    }
    pub fn scall(&mut self, cls: &str, name: &str, desc: &str, args: &[u32]) -> VR<u64> {
        let c = self.class_named(cls)?;
        self.init_class(c)?;
        let (n, d) = (self.sym(name), self.sym(desc));
        match self.find_method(c, n, d) {
            Some(m) => self.call(m, args),
            None => self.invoke_host(cls, name, desc, args),
        }
    }
    /// Push a frame. Returns false when the call completed immediately (native).
    fn push(&mut self, m: Mid, args: &[u32]) -> VR<bool> {
        let mi = &self.methods[m as usize];
        let flags = mi.flags;
        if flags & 8 != 0 {
            let c = mi.cls;
            if self.classes[c as usize].init == 0 {
                self.init_class(c)?;
            }
        }
        let mi = &self.methods[m as usize];
        let Some(code) = mi.code.clone() else {
            if flags & 0x100 != 0 {
                if let Some(j) = self.jni {
                    self.th.ret = j(self, m, args)?;
                    return Ok(false);
                }
                let (c, n) = (self.cname(mi.cls).to_string(), self.name(mi.name).to_string());
                return Err(self.throw("Ljava/lang/UnsatisfiedLinkError;", &format!("{c}.{n}")));
            }
            let n = self.name(mi.name).to_string();
            return Err(self.throw("Ljava/lang/AbstractMethodError;", &n));
        };
        if args.len() > code.ins || code.regs > 65535 {
            return fatal("Bad DEX argument count");
        }
        let base = self.th.regs.len();
        if base + code.regs > 4 << 20 {
            return Err(self.throw("Ljava/lang/StackOverflowError;", ""));
        }
        self.th.regs.resize(base + code.regs, 0);
        let start = base + code.regs - code.ins;
        self.th.regs[start..start + args.len()].copy_from_slice(args);
        let dex = self.classes[self.methods[m as usize].cls as usize].dex.map(|d| d.0).unwrap_or(0);
        self.th.frames.push(Frame {
            mid: m,
            code,
            pc: 0,
            at: 0,
            base,
            dex,
        });
        Ok(true)
    }
    fn mref(&mut self, dex: u16, idx: u32) -> MRef {
        if let Some(Some(m)) = self.mrefs[dex as usize].get(idx as usize) {
            return m.clone();
        }
        let d = &self.dexes[dex as usize];
        let id = &d.methods[idx as usize];
        let (cls, name, desc) = (d.ty(id.class).to_string(), d.strings[id.name as usize].clone(), d.desc(id.proto));
        let m = MRef {
            cls: self.sym(&cls),
            name: self.sym(&name),
            desc: self.sym(&desc),
            argw: argw(&desc),
            ret: ret_char(&desc),
        };
        self.mrefs[dex as usize][idx as usize] = Some(m.clone());
        m
    }
    fn resolve(&mut self, kind: u8, dex: u16, idx: u32, recv: Ref, caller: Cid) -> VR<Target> {
        if kind == 0 || kind == 4 {
            let c = match self.heap.get(recv as usize).and_then(|o| o.as_ref()) {
                Some(o) if recv != 0 => o.cls,
                _ => {
                    let m = self.mref(dex, idx);
                    let n = self.name(m.name).to_string();
                    return Err(self.npe(&format!("Attempt to invoke {n} on a null object reference")));
                }
            };
            if let Some(t) = self.vcache.get(&(dex, idx, c)) {
                return Ok(*t);
            }
            let m = self.mref(dex, idx);
            let t = match self.find_method(c, m.name, m.desc) {
                Some(x) if self.methods[x as usize].code.is_some() || self.methods[x as usize].flags & 0x100 != 0 => Target::Dex(x),
                _ => self.resolve_host(c, m.name, m.desc, m.cls),
            };
            if self.vcache.len() < 1 << 20 {
                self.vcache.insert((dex, idx, c), t);
            }
            return Ok(t);
        }
        if kind != 1 {
            if let Some(t) = self.scache.get(&(dex, idx)) {
                return Ok(*t);
            }
        }
        let m = self.mref(dex, idx);
        let rc = self.class(m.cls)?;
        let start = if kind == 1 {
            if self.classes[rc as usize].flags & 0x200 != 0 {
                Some(rc)
            } else {
                self.classes[caller as usize].sup
            }
        } else {
            Some(rc)
        };
        let t = match start.and_then(|s| self.find_method(s, m.name, m.desc)) {
            Some(x) if self.methods[x as usize].code.is_some() || self.methods[x as usize].flags & 0x100 != 0 => Target::Dex(x),
            _ => self.resolve_host(start.unwrap_or(rc), m.name, m.desc, m.cls),
        };
        if kind != 1 {
            self.scache.insert((dex, idx), t);
        }
        Ok(t)
    }
    fn field(&mut self, dex: u16, idx: u32, is_static: bool) -> VR<FRes> {
        if let Some(Some(f)) = self.fres[dex as usize].get(idx as usize) {
            return Ok(*f);
        }
        let (cls, name) = {
            let d = &self.dexes[dex as usize];
            let f = &d.fields[idx as usize];
            (self.tsym(dex, f.class), d.strings[f.name as usize].clone())
        };
        let ns = self.sym(&name);
        let mut cur = Some(self.class(cls)?);
        let mut res = None;
        let mut guard = 0;
        while let Some(c) = cur {
            guard += 1;
            if guard > 512 {
                break;
            }
            let k = &self.classes[c as usize];
            if is_static {
                if k.statics.contains_key(&ns) {
                    res = Some(FRes::Static(c, ns));
                    break;
                }
                // static fields can also come from implemented interfaces
                let ifs = k.ifaces.clone();
                let mut hit = None;
                for i in ifs {
                    if self.classes[i as usize].statics.contains_key(&ns) {
                        hit = Some(i)
                    }
                }
                if let Some(i) = hit {
                    res = Some(FRes::Static(i, ns));
                    break;
                }
            } else if let Some(&s) = k.islots.get(&ns) {
                res = Some(FRes::Slot(s));
                break;
            }
            cur = self.classes[c as usize].sup;
        }
        let r = res.unwrap_or(if is_static { FRes::FwStatic(cls, ns) } else { FRes::X(ns) });
        self.fres[dex as usize][idx as usize] = Some(r);
        Ok(r)
    }
    pub fn fw_static_get(&mut self, cls: Sym, name: Sym) -> VR<u64> {
        if let Some(v) = self.fw_statics.get(&(cls, name)) {
            return Ok(*v);
        }
        let (c, n) = (self.name(cls).to_string(), self.name(name).to_string());
        let v = super::fw::static_field(self, &c, &n)?;
        self.fw_statics.insert((cls, name), v);
        Ok(v)
    }

    // ---------- interpreter ----------
    fn exec(&mut self, stop: usize) -> VR<Exit> {
        loop {
            match self.run(stop) {
                Ok(e) => return Ok(e),
                Err(Ex::Throw(t)) => {
                    if !self.unwind(t, stop)? {
                        return Err(Ex::Throw(t));
                    }
                }
                Err(e) => return Err(e),
            }
        }
    }
    /// Find a handler for `t`; returns false when it escapes past `stop`.
    fn unwind(&mut self, t: Ref, stop: usize) -> VR<bool> {
        let tc = self.cls_of(t).unwrap_or(self.obj_cid);
        while self.th.frames.len() > stop {
            let (code, at, dex) = {
                let f = self.th.frames.last().unwrap();
                (f.code.clone(), f.at as u32, f.dex)
            };
            for tr in &code.tries {
                if at >= tr.start && at < tr.start + tr.count {
                    let h = &code.handlers[tr.handler];
                    let mut target = None;
                    for &(ty, addr) in &h.catches {
                        let s = self.tsym(dex, ty);
                        let c = self.class(s)?;
                        if self.is_sub(tc, c) {
                            target = Some(addr);
                            break;
                        }
                    }
                    if target.is_none() {
                        target = h.all;
                    }
                    if let Some(a) = target {
                        let f = self.th.frames.last_mut().unwrap();
                        f.pc = a as usize;
                        self.th.exc = t;
                        return Ok(true);
                    }
                    break;
                }
            }
            let f = self.th.frames.pop().unwrap();
            self.th.regs.truncate(f.base);
        }
        Ok(false)
    }
    #[allow(clippy::cognitive_complexity)]
    fn run(&mut self, stop: usize) -> VR<Exit> {
        macro_rules! frame {
            () => {
                self.th.frames.last().unwrap()
            };
        }
        let (mut code, mut pc, mut base, mut dex, mut mid) = {
            let f = frame!();
            (f.code.clone(), f.pc, f.base, f.dex, f.mid)
        };
        let mut caller = self.methods[mid as usize].cls;
        let mut args: Vec<u32> = Vec::with_capacity(16);
        macro_rules! reload {
            () => {{
                if self.th.frames.len() <= stop {
                    return Ok(Exit::Done);
                }
                let f = frame!();
                code = f.code.clone();
                pc = f.pc;
                base = f.base;
                dex = f.dex;
                mid = f.mid;
                caller = self.methods[mid as usize].cls;
            }};
        }
        macro_rules! save {
            ($at:expr) => {{
                let f = self.th.frames.last_mut().unwrap();
                f.pc = pc;
                f.at = $at;
            }};
        }
        loop {
            if self.fuel == 0 {
                save!(pc);
                if self.tid != 0 && self.th.hdepth == 0 {
                    return Ok(Exit::Yield);
                }
                if self.tid != 0 {
                    self.fuel = 2_000_000;
                } else {
                    return fatal("The app's main thread ran too long without returning (it may be stuck in a loop).");
                }
            }
            self.fuel -= 1;
            let at = pc;
            let ins = &code.insns;
            let u = *ins.get(pc).ok_or("Invalid DEX address")? as usize;
            let w1 = || ins.get(at + 1).copied().map(|x| x as usize).ok_or(Ex::Fatal("Invalid DEX address".into()));
            let w2 = || ins.get(at + 2).copied().map(|x| x as usize).ok_or(Ex::Fatal("Invalid DEX address".into()));
            let op = u & 255;
            let aa = u >> 8;
            let a = aa & 15;
            let b = aa >> 4;

            macro_rules! r {
                ($i:expr) => {
                    self.th.regs[base + ($i)]
                };
            }
            macro_rules! wide {
                ($i:expr) => {
                    (self.th.regs[base + ($i)] as u64 | ((self.th.regs[base + ($i) + 1] as u64) << 32))
                };
            }
            macro_rules! setw {
                ($i:expr, $v:expr) => {{
                    let v: u64 = $v;
                    self.th.regs[base + ($i)] = v as u32;
                    self.th.regs[base + ($i) + 1] = (v >> 32) as u32;
                }};
            }
            macro_rules! jump {
                ($d:expr) => {{
                    let t = at as i64 + ($d) as i64;
                    if t < 0 || t as usize >= ins.len() {
                        return fatal("Invalid DEX branch");
                    }
                    pc = t as usize;
                }};
            }
            macro_rules! throw {
                ($c:expr, $m:expr) => {{
                    save!(at);
                    return Err(self.throw($c, $m));
                }};
            }
            match op {
                0x00 => {
                    if aa == 1 || aa == 2 || aa == 3 {
                        return fatal("Executed DEX payload data");
                    }
                    pc += 1
                }
                0x01 | 0x07 => {
                    r!(a) = r!(b);
                    pc += 1
                }
                0x02 | 0x08 => {
                    let s = w1()?;
                    r!(aa) = r!(s);
                    pc += 2
                }
                0x03 | 0x09 => {
                    let (d, s) = (w1()?, w2()?);
                    r!(d) = r!(s);
                    pc += 3
                }
                0x04 => {
                    let v = wide!(b);
                    setw!(a, v);
                    pc += 1
                }
                0x05 => {
                    let s = w1()?;
                    let v = wide!(s);
                    setw!(aa, v);
                    pc += 2
                }
                0x06 => {
                    let (d, s) = (w1()?, w2()?);
                    let v = wide!(s);
                    setw!(d, v);
                    pc += 3
                }
                0x0a | 0x0c => {
                    r!(aa) = self.th.ret as u32;
                    pc += 1
                }
                0x0b => {
                    let v = self.th.ret;
                    setw!(aa, v);
                    pc += 1
                }
                0x0d => {
                    r!(aa) = self.th.exc;
                    pc += 1
                }
                0x0e | 0x0f | 0x10 | 0x11 => {
                    self.th.ret = match op {
                        0x0e => 0,
                        0x10 => wide!(aa),
                        _ => r!(aa) as u64,
                    };
                    let f = self.th.frames.pop().unwrap();
                    self.th.regs.truncate(f.base);
                    reload!();
                }
                0x12 => {
                    r!(a) = ((u as i16) >> 12) as i32 as u32;
                    pc += 1
                }
                0x13 => {
                    r!(aa) = w1()? as i16 as i32 as u32;
                    pc += 2
                }
                0x14 => {
                    r!(aa) = (w1()? | (w2()? << 16)) as u32;
                    pc += 3
                }
                0x15 => {
                    r!(aa) = (w1()? as u32) << 16;
                    pc += 2
                }
                0x16 => {
                    setw!(aa, w1()? as i16 as i64 as u64);
                    pc += 2
                }
                0x17 => {
                    setw!(aa, ((w1()? | (w2()? << 16)) as u32) as i32 as i64 as u64);
                    pc += 3
                }
                0x18 => {
                    let mut v = 0u64;
                    for i in 0..4 {
                        v |= (*ins.get(at + 1 + i).ok_or("Invalid DEX address")? as u64) << (16 * i)
                    }
                    setw!(aa, v);
                    pc += 5
                }
                0x19 => {
                    setw!(aa, (w1()? as u64) << 48);
                    pc += 2
                }
                0x1a | 0x1b => {
                    let (i, n) = if op == 0x1a { (w1()?, 2) } else { (w1()? | (w2()? << 16), 3) };
                    save!(at);
                    let s = self.dexes[dex as usize].strings.get(i).ok_or("Invalid string index")?.clone();
                    let r = self.intern(&s)?;
                    self.th.regs[base + aa] = r;
                    pc += n
                }
                0x1c => {
                    save!(at);
                    let s = self.tsym(dex, w1()? as u32);
                    let c = self.class(s)?;
                    let r = self.class_obj(c)?;
                    self.th.regs[base + aa] = r;
                    pc += 2
                }
                0x1d => {
                    let o = r!(aa);
                    if o == 0 {
                        throw!("Ljava/lang/NullPointerException;", "synchronized on null")
                    }
                    if !self.monitor_enter(o) {
                        save!(at);
                        self.th.frames.last_mut().unwrap().pc = at;
                        return Ok(Exit::Yield);
                    }
                    pc += 1
                }
                0x1e => {
                    let o = r!(aa);
                    self.monitor_exit(o);
                    pc += 1
                }
                0x1f => {
                    let o = r!(aa);
                    if o != 0 {
                        save!(at);
                        let s = self.tsym(dex, w1()? as u32);
                        let c = self.class(s)?;
                        let oc = self.cls_of(o).ok_or("Invalid guest reference")?;
                        if !self.is_sub(oc, c) && !self.classes[c as usize].fw && !self.classes[oc as usize].fw {
                            let msg = format!("{} cannot be cast to {}", self.cname(oc), self.cname(c));
                            throw!("Ljava/lang/ClassCastException;", &msg)
                        }
                    }
                    pc += 2
                }
                0x20 => {
                    save!(at);
                    let s = self.tsym(dex, w1()? as u32);
                    let c = self.class(s)?;
                    let o = self.th.regs[base + b];
                    let v = self.instance_of(o, c) as u32;
                    self.th.regs[base + a] = v;
                    pc += 2
                }
                0x21 => {
                    let o = r!(b);
                    if o == 0 {
                        throw!("Ljava/lang/NullPointerException;", "length of null array")
                    }
                    let n = self.arr(o)?.len() as u32;
                    self.th.regs[base + a] = n;
                    pc += 1
                }
                0x22 => {
                    save!(at);
                    let s = self.tsym(dex, w1()? as u32);
                    let c = self.class(s)?;
                    self.init_class(c)?;
                    if self.classes[c as usize].flags & 0x600 != 0 && !self.classes[c as usize].fw {
                        throw!("Ljava/lang/InstantiationError;", "abstract class")
                    }
                    let n = super::fw::new_native(self, c);
                    let r = self.alloc_n(c, n)?;
                    self.th.regs[base + aa] = r;
                    pc += 2
                }
                0x23 => {
                    let n = r!(b) as i32;
                    if n < 0 {
                        throw!("Ljava/lang/NegativeArraySizeException;", &n.to_string())
                    }
                    save!(at);
                    let s = self.tsym(dex, w1()? as u32);
                    let t = self.name(s).to_string();
                    let r = self.new_array(&t, n as usize)?;
                    self.th.regs[base + a] = r;
                    pc += 2
                }
                0x24 | 0x25 => {
                    let t = w1()?;
                    let p = w2()?;
                    args.clear();
                    if op == 0x24 {
                        for i in 0..b {
                            args.push(r!(if i == 4 { a } else { (p >> (4 * i)) & 15 }))
                        }
                    } else {
                        for i in 0..aa {
                            args.push(r!(p + i))
                        }
                    }
                    save!(at);
                    let s = self.tsym(dex, t as u32);
                    let ty = self.name(s).to_string();
                    let r = self.new_array(&ty, args.len())?;
                    let arr = self.arr_mut(r)?;
                    for (i, v) in args.iter().enumerate() {
                        arr.set(i, *v as u64);
                    }
                    self.th.ret = r as u64;
                    pc += 3
                }
                0x26 => {
                    let off = (w1()? | (w2()? << 16)) as i32;
                    let t = (at as i64 + off as i64) as usize;
                    let o = r!(aa);
                    if o == 0 {
                        throw!("Ljava/lang/NullPointerException;", "fill null array")
                    }
                    let g = |i: usize| ins.get(t + i).copied().ok_or(Ex::Fatal("Bad DEX array payload".into()));
                    if g(0)? != 0x300 {
                        return fatal("Bad DEX array payload");
                    }
                    let width = g(1)? as usize;
                    let n = (g(2)? as usize) | ((g(3)? as usize) << 16);
                    let bytes: Vec<u8> = (0..(n * width + 1) / 2)
                        .map(|i| g(4 + i))
                        .collect::<VR<Vec<u16>>>()?
                        .iter()
                        .flat_map(|w| w.to_le_bytes())
                        .collect();
                    if bytes.len() < n * width {
                        return fatal("Bad DEX array payload");
                    }
                    self.fuel = self.fuel.saturating_sub(n as u64 / 4);
                    let arr = self.arr_mut(o)?;
                    if arr.len() < n {
                        return fatal("Array payload exceeds array length");
                    }
                    for i in 0..n {
                        let s = &bytes[i * width..(i + 1) * width];
                        let mut v = 0u64;
                        for (k, x) in s.iter().enumerate() {
                            v |= (*x as u64) << (8 * k)
                        }
                        arr.set(i, v);
                    }
                    pc += 3
                }
                0x27 => {
                    let t = r!(aa);
                    save!(at);
                    if t == 0 {
                        return Err(self.npe("throw null"));
                    }
                    return Err(Ex::Throw(t));
                }
                0x28 => jump!(aa as u8 as i8 as i32),
                0x29 => jump!(w1()? as i16 as i32),
                0x2a => jump!((w1()? | (w2()? << 16)) as i32),
                0x2b | 0x2c => {
                    let off = (w1()? | (w2()? << 16)) as i32;
                    let t = (at as i64 + off as i64) as usize;
                    let g = |i: usize| ins.get(t + i).copied().map(|x| x as u32).ok_or(Ex::Fatal("Bad DEX switch".into()));
                    let g32 = |i: usize| -> VR<i32> { Ok((g(i)? | (g(i + 1)? << 16)) as i32) };
                    let n = g(1)? as usize;
                    let key = r!(aa) as i32;
                    let mut target = None;
                    if op == 0x2b {
                        let first = g32(2)?;
                        let i = key.wrapping_sub(first);
                        if i >= 0 && (i as usize) < n {
                            target = Some(g32(4 + 2 * i as usize)?)
                        }
                    } else {
                        let (mut lo, mut hi) = (0usize, n);
                        while lo < hi {
                            let mid = (lo + hi) / 2;
                            let k = g32(2 + 2 * mid)?;
                            if k == key {
                                target = Some(g32(2 + 2 * n + 2 * mid)?);
                                break;
                            } else if k < key {
                                lo = mid + 1
                            } else {
                                hi = mid
                            }
                        }
                    }
                    match target {
                        Some(d) => jump!(d),
                        None => pc += 3,
                    }
                }
                0x2d..=0x31 => {
                    let p = w1()?;
                    let (i, j) = (p & 255, p >> 8);
                    let c = match op {
                        0x31 => Some((wide!(i) as i64).cmp(&(wide!(j) as i64))),
                        0x2f | 0x30 => f64::from_bits(wide!(i)).partial_cmp(&f64::from_bits(wide!(j))),
                        _ => f32::from_bits(r!(i)).partial_cmp(&f32::from_bits(r!(j))),
                    };
                    r!(aa) = c.map(|x| x as i32).unwrap_or(if op == 0x2d || op == 0x2f { -1 } else { 1 }) as u32;
                    pc += 2
                }
                0x32..=0x37 => {
                    let (x, y) = (r!(a) as i32, r!(b) as i32);
                    if [x == y, x != y, x < y, x >= y, x > y, x <= y][op - 0x32] {
                        jump!(w1()? as i16 as i32)
                    } else {
                        pc += 2
                    }
                }
                0x38..=0x3d => {
                    let x = r!(aa) as i32;
                    if [x == 0, x != 0, x < 0, x >= 0, x > 0, x <= 0][op - 0x38] {
                        jump!(w1()? as i16 as i32)
                    } else {
                        pc += 2
                    }
                }
                0x44..=0x51 => {
                    let p = w1()?;
                    let (o, i) = (r!(p & 255), r!(p >> 8) as i32);
                    if o == 0 {
                        throw!("Ljava/lang/NullPointerException;", "array access on null")
                    }
                    let put = op >= 0x4b;
                    let kind = if put { op - 0x4b } else { op - 0x44 };
                    let v = if put {
                        if kind == 1 { wide!(aa) } else { r!(aa) as u64 }
                    } else {
                        0
                    };
                    if put && kind == 2 && v != 0 {
                        // ArrayStoreException checks are skipped; Java code rarely relies on them.
                    }
                    let arr = match &mut self.heap.get_mut(o as usize).and_then(|x| x.as_mut()).ok_or("Invalid guest reference")?.n {
                        Native::Arr(a) => a,
                        _ => return fatal("Expected a guest array"),
                    };
                    let len = arr.len();
                    if i < 0 || i as usize >= len {
                        throw!("Ljava/lang/ArrayIndexOutOfBoundsException;", &format!("length={len}; index={i}"))
                    }
                    if put {
                        arr.set(i as usize, v);
                    } else {
                        let x = arr.get(i as usize).unwrap_or(0);
                        if kind == 1 {
                            let regs = &mut self.th.regs;
                            regs[base + aa] = x as u32;
                            regs[base + aa + 1] = (x >> 32) as u32;
                        } else {
                            self.th.regs[base + aa] = x as u32;
                        }
                    }
                    pc += 2
                }
                0x52..=0x5f => {
                    let o = r!(b);
                    let put = op >= 0x59;
                    let wide = op == 0x53 || op == 0x5a;
                    let v = if put { if wide { wide!(a) } else { r!(a) as u64 } } else { 0 };
                    let idx = w1()? as u32;
                    if o == 0 {
                        save!(at);
                        let n = {
                            let d = &self.dexes[dex as usize];
                            d.strings[d.fields[idx as usize].name as usize].clone()
                        };
                        return Err(self.npe(&format!("Attempt to access field '{n}' on a null object reference")));
                    }
                    let fr = match self.fres[dex as usize].get(idx as usize) {
                        Some(Some(f)) => *f,
                        _ => {
                            save!(at);
                            self.field(dex, idx, false)?
                        }
                    };
                    let x = match fr {
                        FRes::Slot(s) => {
                            let obj = self.heap.get_mut(o as usize).and_then(|x| x.as_mut()).ok_or("Invalid guest reference")?;
                            match obj.f.get_mut(s as usize) {
                                Some(cell) => {
                                    if put {
                                        *cell = v;
                                        0
                                    } else {
                                        *cell
                                    }
                                }
                                None => {
                                    // object created as a framework instance but accessed as a guest class
                                    obj.f.resize(s as usize + 1, 0);
                                    if put {
                                        obj.f[s as usize] = v;
                                    }
                                    0
                                }
                            }
                        }
                        FRes::X(n) => {
                            if put {
                                let obj = self.om(o)?;
                                obj.x.get_or_insert_with(Default::default).insert(n, v);
                                if obj.n_is_host() {
                                    save!(at);
                                    super::fw::field_written(self, o, n)?;
                                }
                                0
                            } else {
                                save!(at);
                                super::fw::field_read(self, o, n)?
                            }
                        }
                        _ => return fatal("Static field used as instance field"),
                    };
                    if !put {
                        if wide {
                            let regs = &mut self.th.regs;
                            regs[base + a] = x as u32;
                            regs[base + a + 1] = (x >> 32) as u32;
                        } else {
                            self.th.regs[base + a] = x as u32;
                        }
                    }
                    pc += 2
                }
                0x60..=0x6d => {
                    let put = op >= 0x67;
                    let wide = op == 0x61 || op == 0x68;
                    let idx = w1()? as u32;
                    save!(at);
                    let fr = match self.fres[dex as usize].get(idx as usize) {
                        Some(Some(f)) => *f,
                        _ => self.field(dex, idx, true)?,
                    };
                    let v = if put {
                        if wide { wide!(aa) } else { r!(aa) as u64 }
                    } else {
                        0
                    };
                    let x = match fr {
                        FRes::Static(c, n) => {
                            if self.classes[c as usize].init == 0 {
                                self.init_class(c)?;
                            }
                            let st = &mut self.classes[c as usize].statics;
                            if put {
                                st.insert(n, v);
                                0
                            } else {
                                *st.get(&n).unwrap_or(&0)
                            }
                        }
                        FRes::FwStatic(c, n) => {
                            if put {
                                self.fw_statics.insert((c, n), v);
                                0
                            } else {
                                self.fw_static_get(c, n)?
                            }
                        }
                        _ => return fatal("Instance field used as static field"),
                    };
                    if !put {
                        let regs = &mut self.th.regs;
                        regs[base + aa] = x as u32;
                        if wide {
                            regs[base + aa + 1] = (x >> 32) as u32;
                        }
                    }
                    pc += 2
                }
                0x6e..=0x72 | 0x74..=0x78 => {
                    let idx = w1()? as u32;
                    let p = w2()?;
                    args.clear();
                    if op < 0x74 {
                        if b > 5 {
                            return fatal("Invalid call arity");
                        }
                        for i in 0..b {
                            args.push(r!(if i == 4 { a } else { (p >> (4 * i)) & 15 }))
                        }
                    } else {
                        if base + p + aa > self.th.regs.len() {
                            return fatal("Invalid register range");
                        }
                        args.extend_from_slice(&self.th.regs[base + p..base + p + aa]);
                    }
                    let kind = ((op - 0x6e) % 6) as u8;
                    pc += 3;
                    save!(at);
                    let recv = args.first().copied().unwrap_or(0);
                    let t = self.resolve(kind, dex, idx, recv, caller)?;
                    match t {
                        Target::Dex(m) => {
                            if kind == 2 && recv == 0 && self.methods[m as usize].flags & 8 == 0 {
                                return Err(self.npe("Attempt to invoke a constructor on null"));
                            }
                            if self.th.frames.len() > 900 {
                                return Err(self.throw("Ljava/lang/StackOverflowError;", ""));
                            }
                            if self.push(m, &args)? {
                                reload!();
                            }
                        }
                        Target::Host(f, c, n, d) => {
                            if kind != 3 && recv == 0 && args.len() > 0 {
                                let mn = self.name(n).to_string();
                                return Err(self.npe(&format!("Attempt to invoke {mn} on a null object reference")));
                            }
                            self.cur = (c, n, d);
                            let r = f(self, &args)?;
                            self.th.ret = r;
                            if self.yield_req {
                                self.yield_req = false;
                                if self.tid != 0 && self.th.hdepth == 0 {
                                    return Ok(Exit::Yield);
                                }
                            }
                            if self.th.frames.len() <= stop {
                                return Ok(Exit::Done);
                            }
                        }
                        Target::Stub(c, n, d) => {
                            self.th.ret = self.stub(c, n, d, &args.clone())?;
                        }
                    }
                }
                0x7b..=0x8f => {
                    let x = r!(b);
                    let xw = x as u64 | ((self.th.regs.get(base + b + 1).copied().unwrap_or(0) as u64) << 32);
                    match op {
                        0x7b => r!(a) = (x as i32).wrapping_neg() as u32,
                        0x7c => r!(a) = !x,
                        0x7d => setw!(a, (xw as i64).wrapping_neg() as u64),
                        0x7e => setw!(a, !xw),
                        0x7f => r!(a) = x ^ 0x8000_0000,
                        0x80 => setw!(a, xw ^ (1 << 63)),
                        0x81 => setw!(a, x as i32 as i64 as u64),
                        0x82 => r!(a) = (x as i32 as f32).to_bits(),
                        0x83 => setw!(a, (x as i32 as f64).to_bits()),
                        0x84 => r!(a) = xw as u32,
                        0x85 => r!(a) = (xw as i64 as f32).to_bits(),
                        0x86 => setw!(a, (xw as i64 as f64).to_bits()),
                        0x87 => r!(a) = f32::from_bits(x) as i32 as u32,
                        0x88 => setw!(a, f32::from_bits(x) as i64 as u64),
                        0x89 => setw!(a, (f32::from_bits(x) as f64).to_bits()),
                        0x8a => r!(a) = f64::from_bits(xw) as i32 as u32,
                        0x8b => setw!(a, f64::from_bits(xw) as i64 as u64),
                        0x8c => r!(a) = (f64::from_bits(xw) as f32).to_bits(),
                        0x8d => r!(a) = x as i8 as i32 as u32,
                        0x8e => r!(a) = x as u16 as u32,
                        _ => r!(a) = x as i16 as i32 as u32,
                    }
                    pc += 1
                }
                0x90..=0xe2 => {
                    // binary operations in 23x, 12x (2addr), 22s (lit16) and 22b (lit8) forms
                    let (d, kind, i, j, lit): (usize, usize, usize, usize, Option<i32>) = match op {
                        0x90..=0xaf => {
                            let p = w1()?;
                            pc += 2;
                            (aa, op - 0x90, p & 255, p >> 8, None)
                        }
                        0xb0..=0xcf => {
                            pc += 1;
                            (a, op - 0xb0, a, b, None)
                        }
                        0xd0..=0xd7 => {
                            pc += 2;
                            (a, op - 0xd0, b, 0, Some(w1()? as i16 as i32))
                        }
                        _ => {
                            let p = w1()?;
                            pc += 2;
                            (aa, op - 0xd8, p & 255, 0, Some((p >> 8) as u8 as i8 as i32))
                        }
                    };
                    if let Some(l) = lit {
                        let x = r!(i) as i32;
                        let k = if op >= 0xd8 && kind >= 8 { kind } else { kind };
                        let v = match k {
                            0 => x.wrapping_add(l),
                            1 => l.wrapping_sub(x),
                            2 => x.wrapping_mul(l),
                            3 | 4 if l == 0 => throw!("Ljava/lang/ArithmeticException;", "divide by zero"),
                            3 => x.wrapping_div(l),
                            4 => x.wrapping_rem(l),
                            5 => x & l,
                            6 => x | l,
                            7 => x ^ l,
                            8 => x.wrapping_shl(l as u32),
                            9 => x.wrapping_shr(l as u32),
                            _ => (x as u32).wrapping_shr(l as u32) as i32,
                        };
                        r!(d) = v as u32;
                    } else if kind <= 10 {
                        let (x, y) = (r!(i) as i32, r!(j) as i32);
                        let v = match kind {
                            0 => x.wrapping_add(y),
                            1 => x.wrapping_sub(y),
                            2 => x.wrapping_mul(y),
                            3 | 4 if y == 0 => throw!("Ljava/lang/ArithmeticException;", "divide by zero"),
                            3 => x.wrapping_div(y),
                            4 => x.wrapping_rem(y),
                            5 => x & y,
                            6 => x | y,
                            7 => x ^ y,
                            8 => x.wrapping_shl(y as u32),
                            9 => x.wrapping_shr(y as u32),
                            _ => (x as u32).wrapping_shr(y as u32) as i32,
                        };
                        r!(d) = v as u32;
                    } else if kind <= 21 {
                        let x = wide!(i) as i64;
                        let v = if kind >= 19 {
                            let s = r!(j);
                            match kind {
                                19 => x.wrapping_shl(s),
                                20 => x.wrapping_shr(s),
                                _ => (x as u64).wrapping_shr(s) as i64,
                            }
                        } else {
                            let y = wide!(j) as i64;
                            match kind {
                                11 => x.wrapping_add(y),
                                12 => x.wrapping_sub(y),
                                13 => x.wrapping_mul(y),
                                14 | 15 if y == 0 => throw!("Ljava/lang/ArithmeticException;", "divide by zero"),
                                14 => x.wrapping_div(y),
                                15 => x.wrapping_rem(y),
                                16 => x & y,
                                17 => x | y,
                                _ => x ^ y,
                            }
                        };
                        setw!(d, v as u64);
                    } else if kind <= 26 {
                        let (x, y) = (f32::from_bits(r!(i)), f32::from_bits(r!(j)));
                        let v = match kind {
                            22 => x + y,
                            23 => x - y,
                            24 => x * y,
                            25 => x / y,
                            _ => x % y,
                        };
                        r!(d) = v.to_bits();
                    } else {
                        let (x, y) = (f64::from_bits(wide!(i)), f64::from_bits(wide!(j)));
                        let v = match kind {
                            27 => x + y,
                            28 => x - y,
                            29 => x * y,
                            30 => x / y,
                            _ => x % y,
                        };
                        setw!(d, v.to_bits());
                    }
                }
                0xfa..=0xfd => return fatal("KITE does not support invoke-polymorphic or invoke-custom bytecode yet."),
                _ => return fatal(format!("Unsupported DEX opcode 0x{op:02x}")),
            }
        }
    }

    // ---------- monitors and threads ----------
    fn monitor_enter(&mut self, o: Ref) -> bool {
        let t = self.tid;
        match self.monitors.get_mut(&o) {
            Some((owner, n)) if *owner == t => {
                *n += 1;
                true
            }
            Some(_) if t != 0 && self.th.hdepth == 0 => {
                self.th.state = TState::Lock(o);
                false
            }
            Some(_) => true,
            None => {
                self.monitors.insert(o, (t, 1));
                true
            }
        }
    }
    fn monitor_exit(&mut self, o: Ref) {
        if let Some((owner, n)) = self.monitors.get_mut(&o) {
            if *owner == self.tid {
                *n -= 1;
                if *n == 0 {
                    self.monitors.remove(&o);
                }
            }
        }
    }
    pub fn release_all(&mut self, o: Ref) -> u32 {
        match self.monitors.get(&o) {
            Some(&(owner, n)) if owner == self.tid => {
                self.monitors.remove(&o);
                n
            }
            _ => 0,
        }
    }
    pub fn can_yield(&self) -> bool {
        self.tid != 0 && self.th.hdepth == 0
    }
    pub fn sleep(&mut self, ms: u64) {
        if self.can_yield() {
            self.th.state = TState::Sleep(Instant::now() + Duration::from_millis(ms.min(86_400_000)));
            self.yield_req = true;
        }
    }
    pub fn wait(&mut self, o: Ref, ms: u64) {
        if self.can_yield() {
            let n = self.release_all(o);
            self.th.relock = n.max(1);
            let until = if ms == 0 { None } else { Some(Instant::now() + Duration::from_millis(ms)) };
            self.th.state = TState::Wait(o, until);
            self.yield_req = true;
        }
    }
    pub fn notify(&mut self, o: Ref, all: bool) {
        for t in self.threads.iter_mut().flatten() {
            if matches!(t.state, TState::Wait(x, _) if x == o) {
                t.state = TState::Lock(o);
                if !all {
                    break;
                }
            }
        }
    }
    /// Start a green thread that runs `run()V` on `target`.
    pub fn spawn(&mut self, thread_obj: Ref, target: Ref, method: &str) -> VR<u32> {
        let c = self.o(target)?.cls;
        let (n, d) = (self.sym(method), self.sym("()V"));
        let Some(m) = self.find_method(c, n, d) else {
            return Ok(0);
        };
        if self.methods[m as usize].code.is_none() {
            return Ok(0);
        }
        if self.threads.len() > 64 {
            return Err(self.throw("Ljava/lang/OutOfMemoryError;", "Too many threads"));
        }
        let mut t = Th::new(thread_obj);
        std::mem::swap(&mut self.th, &mut t);
        let pushed = self.push(m, &[target]);
        std::mem::swap(&mut self.th, &mut t);
        pushed?;
        self.threads.push(Some(t));
        Ok(self.threads.len() as u32 - 1)
    }
    pub fn thread_alive(&self, id: u32) -> bool {
        match self.threads.get(id as usize) {
            Some(Some(t)) => t.state != TState::Done,
            Some(None) => id == self.tid,
            None => false,
        }
    }
    /// Run background threads for at most `slice` of wall time.
    pub fn schedule(&mut self, slice: Duration) -> VR<()> {
        let start = Instant::now();
        let mut idle_rounds = 0;
        while start.elapsed() < slice && idle_rounds < 2 {
            let mut ran = false;
            for id in 1..self.threads.len() {
                if start.elapsed() >= slice {
                    break;
                }
                let joined_alive: Vec<u32> = match self.threads[id].as_ref().map(|t| t.state) {
                    Some(TState::Join(j)) if matches!(self.threads.get(j as usize), Some(Some(x)) if x.state != TState::Done) => vec![j],
                    _ => vec![],
                };
                let mons = match self.threads[id].as_ref().map(|t| t.state) {
                    Some(TState::Lock(o)) => self.monitors.contains_key(&o),
                    _ => false,
                };
                let Some(t) = self.threads[id].as_mut() else { continue };
                let now = Instant::now();
                let ready = match t.state {
                    TState::Run => true,
                    TState::Sleep(w) => w <= now,
                    TState::Wait(_, Some(w)) => w <= now,
                    TState::Wait(_, None) | TState::Done => false,
                    TState::Lock(_) => !mons,
                    TState::Join(j) => !joined_alive.contains(&j),
                };
                if !ready {
                    continue;
                }
                let relock = match t.state {
                    TState::Lock(o) | TState::Wait(o, _) if t.relock > 0 => Some((o, t.relock)),
                    _ => None,
                };
                let mut th = self.threads[id].take().unwrap();
                th.state = TState::Run;
                if let Some((o, n)) = relock {
                    self.monitors.insert(o, (id as u32, n));
                    th.relock = 0;
                }
                let saved_tid = self.tid;
                std::mem::swap(&mut self.th, &mut th);
                self.threads[saved_tid as usize] = Some(th);
                self.tid = id as u32;
                let saved_fuel = self.fuel;
                self.fuel = 3_000_000;
                let r = if self.th.frames.is_empty() { Ok(Exit::Done) } else { self.exec(0) };
                self.fuel = saved_fuel;
                let mut back = self.threads[saved_tid as usize].take().unwrap();
                std::mem::swap(&mut self.th, &mut back);
                self.tid = saved_tid;
                ran = true;
                match r {
                    Ok(Exit::Done) => {
                        back.state = TState::Done;
                        back.regs = vec![];
                        let o = back.obj;
                        self.monitors.retain(|_, v| v.0 != id as u32);
                        self.threads[id] = Some(back);
                        if o != 0 {
                            self.notify(o, true);
                        }
                    }
                    Ok(Exit::Yield) => self.threads[id] = Some(back),
                    Err(Ex::Throw(t)) => {
                        back.state = TState::Done;
                        back.regs = vec![];
                        self.threads[id] = Some(back);
                        self.monitors.retain(|_, v| v.0 != id as u32);
                        let msg = self.describe(t);
                        self.last_error = format!("Uncaught exception in a background thread: {msg}");
                        return fatal(self.last_error.clone());
                    }
                    Err(e) => {
                        back.state = TState::Done;
                        self.threads[id] = Some(back);
                        return Err(e);
                    }
                }
            }
            if !ran {
                idle_rounds += 1;
                if idle_rounds < 2 {
                    break;
                }
            } else {
                idle_rounds = 0;
            }
        }
        Ok(())
    }
    pub fn next_wake(&self) -> Option<Instant> {
        let mut best: Option<Instant> = None;
        for t in self.threads.iter().skip(1).flatten() {
            let w = match t.state {
                TState::Run | TState::Lock(_) | TState::Join(_) => Some(Instant::now()),
                TState::Sleep(w) | TState::Wait(_, Some(w)) => Some(w),
                _ => None,
            };
            if let Some(w) = w {
                best = Some(best.map_or(w, |b| b.min(w)))
            }
        }
        best
    }

    // ---------- collector ----------
    pub fn maybe_gc(&mut self, extra: &[Ref]) {
        if self.allocs < 200_000 && self.bytes < 96 << 20 {
            return;
        }
        self.gc(extra)
    }
    pub fn gc(&mut self, extra: &[Ref]) {
        let n = self.heap.len();
        let mut mark = vec![false; n];
        let mut stack: Vec<Ref> = Vec::with_capacity(4096);
        let mut push = |stack: &mut Vec<Ref>, r: u64| {
            let r = r as u32;
            if r != 0 && (r as usize) < n {
                stack.push(r)
            }
        };
        for &r in extra.iter().chain(&self.roots) {
            push(&mut stack, r as u64)
        }
        for t in std::iter::once(&self.th).chain(self.threads.iter().flatten()) {
            for &r in &t.regs {
                push(&mut stack, r as u64)
            }
            push(&mut stack, t.exc as u64);
            push(&mut stack, t.ret);
            push(&mut stack, t.obj as u64);
        }
        for c in &self.classes {
            push(&mut stack, c.obj as u64);
            for v in c.statics.values() {
                push(&mut stack, *v)
            }
        }
        for v in self.fw_statics.values() {
            push(&mut stack, *v)
        }
        for &r in self.interned.values() {
            push(&mut stack, r as u64)
        }
        for &k in self.monitors.keys() {
            push(&mut stack, k as u64)
        }
        let mut tmp = vec![];
        while let Some(r) = stack.pop() {
            if mark[r as usize] {
                continue;
            }
            mark[r as usize] = true;
            let Some(o) = self.heap[r as usize].as_ref() else { continue };
            for &v in &o.f {
                push(&mut stack, v)
            }
            if let Some(x) = &o.x {
                for &v in x.values() {
                    push(&mut stack, v)
                }
            }
            match &o.n {
                Native::Arr(Arr::Ref(v)) | Native::List(v) => {
                    for &x in v {
                        push(&mut stack, x as u64)
                    }
                }
                Native::Map(m) => {
                    push(&mut stack, m.comparator as u64);
                    for (k, v) in m.entries.iter().flatten() {
                        push(&mut stack, *k as u64);
                        push(&mut stack, *v as u64);
                    }
                }
                Native::Iter(v, _, s) => {
                    push(&mut stack, *s as u64);
                    for &x in v {
                        push(&mut stack, x as u64)
                    }
                }
                Native::Host(h) => {
                    tmp.clear();
                    h.refs(&mut tmp);
                    for &x in &tmp {
                        push(&mut stack, x as u64)
                    }
                }
                _ => (),
            }
        }
        let mut freed_bytes = 0usize;
        for i in 1..n {
            if !mark[i] {
                if let Some(o) = self.heap[i].take() {
                    freed_bytes += 48 + o.f.len() * 8 + match &o.n {
                        Native::Arr(a) => a.bytes(),
                        Native::Str(s) => s.len(),
                        _ => 0,
                    };
                    self.free.push(i as Ref);
                }
            }
        }
        self.bytes = self.bytes.saturating_sub(freed_bytes);
        self.allocs = 0;
        self.vcache.retain(|_, _| true);
    }
}
impl Obj {
    pub fn n_is_host(&self) -> bool {
        matches!(self.n, Native::Host(_))
    }
}

/// True for an app-bundled android.* class whose static initializer just throws NoClassDefFoundError.
fn api_stub(d: &Dex, c: &super::dex::ClassDef) -> bool {
    let name = d.ty(c.ty);
    if !name.starts_with("Landroid/") || name.starts_with("Landroid/support/") || name.starts_with("Landroid/arch/") {
        return false;
    }
    c.methods.iter().any(|m| {
        let mid = &d.methods[m.idx as usize];
        &*d.strings[mid.name as usize] == "<clinit>"
            && m.code.as_ref().is_some_and(|code| code.insns.len() >= 2 && code.insns[0] & 0xff == 0x22 && d.ty(code.insns[1] as u32) == "Ljava/lang/NoClassDefFoundError;")
    })
}
