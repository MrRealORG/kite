//! OpenGL ES for APKs: java.nio buffers, GLSurfaceView, GL10 fixed function
//! (transformed on the host) and GLES 2.0/3.0 recorded as a command stream that
//! the player replays on WebGL 2 (ANGLE → Direct3D 11 inside WebView2).
use super::droid::*;
use super::jlib::*;
use super::vm::{fatal, Arr, Ref, Vm, VR};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

// ---------- java.nio ----------
pub struct Nio {
    pub store: Rc<RefCell<Vec<u8>>>,
    pub base: usize,
    pub cap: usize,
    pub pos: usize,
    pub lim: usize,
    pub mark: usize,
    pub elem: usize,
    pub kind: u8,
    pub le: bool,
}
crate::host_data!(Nio);
fn elem_of(kind: u8) -> usize {
    match kind {
        b'B' => 1,
        b'S' | b'C' => 2,
        b'I' | b'F' => 4,
        _ => 8,
    }
}
fn cls_kind(c: &str) -> u8 {
    if c.contains("Float") {
        b'F'
    } else if c.contains("Short") {
        b'S'
    } else if c.contains("Int") {
        b'I'
    } else if c.contains("Char") {
        b'C'
    } else if c.contains("Double") {
        b'D'
    } else if c.contains("Long") {
        b'J'
    } else {
        b'B'
    }
}
fn kind_cls(k: u8) -> &'static str {
    match k {
        b'F' => "Ljava/nio/FloatBuffer;",
        b'S' => "Ljava/nio/ShortBuffer;",
        b'I' => "Ljava/nio/IntBuffer;",
        b'C' => "Ljava/nio/CharBuffer;",
        b'D' => "Ljava/nio/DoubleBuffer;",
        b'J' => "Ljava/nio/LongBuffer;",
        _ => "Ljava/nio/ByteBuffer;",
    }
}
fn nio(vm: &mut Vm, r: Ref) -> VR<&mut Nio> {
    if vm.host::<Nio>(r).is_none() {
        return Err(vm.npe("Buffer"));
    }
    Ok(vm.host_mut::<Nio>(r).unwrap())
}
pub fn new_nio(vm: &mut Vm, kind: u8, n: usize) -> VR<Ref> {
    if n > 256 << 20 {
        return Err(vm.throw("Ljava/lang/OutOfMemoryError;", "buffer too large"));
    }
    let e = elem_of(kind);
    vm.new_host(kind_cls(kind), Box::new(Nio { store: Rc::new(RefCell::new(vec![0; n * e])), base: 0, cap: n, pos: 0, lim: n, mark: 0, elem: e, kind, le: kind != b'B' }))
}
fn rd(b: &Nio, i: usize) -> u64 {
    let s = b.store.borrow();
    let off = b.base + i * b.elem;
    let mut v = [0u8; 8];
    if let Some(x) = s.get(off..off + b.elem) {
        v[..b.elem].copy_from_slice(x);
        if !b.le {
            v[..b.elem].reverse()
        }
    }
    let raw = u64::from_le_bytes(v);
    match b.kind {
        b'B' => raw as u8 as i8 as i32 as u32 as u64,
        b'S' => raw as u16 as i16 as i32 as u32 as u64,
        _ => raw,
    }
}
fn wr(b: &Nio, i: usize, v: u64) -> bool {
    let mut s = b.store.borrow_mut();
    let off = b.base + i * b.elem;
    let mut bytes = v.to_le_bytes();
    if !b.le {
        bytes[..b.elem].reverse()
    }
    match s.get_mut(off..off + b.elem) {
        Some(x) => {
            x.copy_from_slice(&bytes[..b.elem]);
            true
        }
        None => false,
    }
}
fn typed_rw(vm: &mut Vm, r: Ref, size: usize, idx: Option<usize>, val: Option<u64>) -> VR<u64> {
    let b = nio(vm, r)?;
    let p = idx.unwrap_or(b.pos);
    let off = b.base + p * b.elem;
    if p * b.elem + size > b.lim * b.elem {
        return Err(vm.throw(if val.is_some() { "Ljava/nio/BufferOverflowException;" } else { "Ljava/nio/BufferUnderflowException;" }, ""));
    }
    let le = b.le;
    let store = b.store.clone();
    let out = {
        let mut s = store.borrow_mut();
        let cell = &mut s[off..off + size];
        if let Some(v) = val {
            let mut bytes = v.to_le_bytes();
            if !le {
                bytes[..size].reverse()
            }
            cell.copy_from_slice(&bytes[..size]);
            0
        } else {
            let mut v = [0u8; 8];
            v[..size].copy_from_slice(cell);
            if !le {
                v[..size].reverse()
            }
            u64::from_le_bytes(v)
        }
    };
    if idx.is_none() {
        nio(vm, r)?.pos += size;
    }
    Ok(match size {
        2 => out as u16 as i16 as i32 as u32 as u64,
        1 => out as u8 as i8 as i32 as u32 as u64,
        _ => out,
    })
}
/// Bytes of a buffer from its position to its limit.
pub fn nio_bytes(vm: &mut Vm, r: Ref) -> VR<Vec<u8>> {
    if r == 0 {
        return Ok(vec![]);
    }
    if let Some(b) = vm.host::<Nio>(r) {
        let s = b.store.borrow();
        let (a, e) = (b.base + b.pos * b.elem, b.base + b.lim * b.elem);
        let mut v = s.get(a..e.min(s.len())).unwrap_or(&[]).to_vec();
        if !b.le && b.elem > 1 {
            for c in v.chunks_mut(b.elem) {
                c.reverse()
            }
        }
        return Ok(v);
    }
    // plain Java arrays
    let a = vm.arr(r)?;
    Ok(match a {
        Arr::I8(v) => v.iter().map(|x| *x as u8).collect(),
        Arr::I16(v) => v.iter().flat_map(|x| x.to_le_bytes()).collect(),
        Arr::U16(v) => v.iter().flat_map(|x| x.to_le_bytes()).collect(),
        Arr::I32(v) => v.iter().flat_map(|x| x.to_le_bytes()).collect(),
        Arr::I64(v) => v.iter().flat_map(|x| x.to_le_bytes()).collect(),
        _ => vec![],
    })
}
fn floats(vm: &mut Vm, r: Ref, off: usize) -> VR<Vec<f32>> {
    if vm.host::<Nio>(r).is_some() {
        return Ok(nio_bytes(vm, r)?.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect());
    }
    Ok(match vm.arr(r)? {
        Arr::I32(v) => v.iter().skip(off).map(|x| f32::from_bits(*x as u32)).collect(),
        _ => vec![],
    })
}
fn ints(vm: &mut Vm, r: Ref, off: usize) -> VR<Vec<i32>> {
    if vm.host::<Nio>(r).is_some() {
        return Ok(nio_bytes(vm, r)?.chunks_exact(4).map(|c| i32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect());
    }
    Ok(match vm.arr(r)? {
        Arr::I32(v) => v.iter().skip(off).copied().collect(),
        _ => vec![],
    })
}
fn put_arr(vm: &mut Vm, r: Ref, arr: Ref, off: usize, len: Option<usize>) -> VR<()> {
    let vals: Vec<u64> = {
        let a = vm.arr(arr)?;
        let n = len.unwrap_or(a.len().saturating_sub(off));
        (off..off + n).map(|i| a.get(i).unwrap_or(0)).collect()
    };
    let b = nio(vm, r)?;
    if b.pos + vals.len() > b.lim {
        return Err(vm.throw("Ljava/nio/BufferOverflowException;", ""));
    }
    let start = b.pos;
    for (i, v) in vals.iter().enumerate() {
        wr(b, start + i, *v);
    }
    b.pos += vals.len();
    vm.fuel = vm.fuel.saturating_sub(vals.len() as u64 / 8);
    Ok(())
}
fn b64(v: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(v.len().div_ceil(3) * 4);
    for c in v.chunks(3) {
        let b = [c[0], *c.get(1).unwrap_or(&0), *c.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        for i in 0..4 {
            out.push(if i <= c.len() { T[((n >> (18 - 6 * i)) & 63) as usize] as char } else { '=' })
        }
    }
    out
}

// ---------- GL state ----------
type Mat = [f32; 16];
const I: Mat = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];
fn mul(a: Mat, b: Mat) -> Mat {
    let mut o = [0.; 16];
    for c in 0..4 {
        for r in 0..4 {
            o[c * 4 + r] = (0..4).map(|k| a[k * 4 + r] * b[c * 4 + k]).sum();
        }
    }
    o
}
fn transform(m: Mat, v: [f32; 4]) -> [f32; 4] {
    let mut o = [0.; 4];
    for (r, x) in o.iter_mut().enumerate() {
        *x = (0..4).map(|k| m[k * 4 + r] * v[k]).sum()
    }
    o
}
fn rotate(angle: f32, x: f32, y: f32, z: f32) -> Mat {
    let len = (x * x + y * y + z * z).sqrt();
    if len == 0. {
        return I;
    }
    let (x, y, z) = (x / len, y / len, z / len);
    let (s, c) = angle.to_radians().sin_cos();
    let t = 1. - c;
    [t * x * x + c, t * x * y + s * z, t * x * z - s * y, 0., t * x * y - s * z, t * y * y + c, t * y * z + s * x, 0., t * x * z + s * y, t * y * z - s * x, t * z * z + c, 0., 0., 0., 0., 1.]
}
#[derive(Default)]
pub struct Gl {
    pub out: Vec<Value>,
    pub cmds: Vec<Value>,
    pub view: Ref,
    pub renderer: Ref,
    pub handle: Ref,
    pub created: (i32, i32),
    pub continuous: bool,
    pub requested: bool,
    pub version: i32,
    next: i32,
    sources: HashMap<i32, String>,
    attached: HashMap<i32, Vec<i32>>,
    bound_attr: HashMap<i32, Vec<(String, i32)>>,
    attribs: HashMap<i32, Vec<(String, i32)>>,
    uniforms: HashMap<(i32, String), i32>,
    array_buffer: i32,
    element_buffer: i32,
    client: HashMap<i32, (i32, i32, bool, i32, Ref)>,
    // GL10
    mat: [Mat; 2],
    stack: [Vec<Mat>; 2],
    active: usize,
    color: [f32; 4],
    clear: [f32; 4],
    vertex: (Ref, usize, usize),
    colors: Option<(Ref, usize)>,
    depth: bool,
    tris: Vec<[f32; 8]>,
    gl10_used: bool,
}
impl Gl {
    pub fn refs(&self) -> Vec<Ref> {
        let mut v = vec![self.view, self.renderer, self.handle, self.vertex.0];
        if let Some(c) = self.colors {
            v.push(c.0)
        }
        v.extend(self.client.values().map(|x| x.4));
        v
    }
    fn id(&mut self) -> i32 {
        self.next += 1;
        self.next
    }
    fn cmd(&mut self, v: Value) {
        if self.cmds.len() < 200_000 {
            self.cmds.push(v)
        }
    }
}
fn g(vm: &mut Vm) -> &mut Gl {
    &mut st(vm).gl
}
fn f(a: &[u32], i: usize) -> f32 {
    f32::from_bits(*a.get(i).unwrap_or(&0))
}
fn fl(x: f32) -> Value {
    if x.is_finite() {
        json!(x)
    } else {
        json!(0)
    }
}
fn attrib_names(src: &str) -> Vec<(String, Option<i32>)> {
    let mut out = vec![];
    for stmt in src.split(';') {
        let s = stmt.trim();
        let s = s.rsplit('\n').next().unwrap_or(s).trim();
        let mut loc = None;
        let mut body = s;
        if let Some(rest) = s.strip_prefix("layout") {
            if let (Some(a), Some(b)) = (rest.find('('), rest.find(')')) {
                loc = rest[a + 1..b].split('=').nth(1).and_then(|x| x.trim().parse().ok());
                body = rest[b + 1..].trim();
            }
        }
        let words: Vec<&str> = body.split_whitespace().collect();
        if words.first().is_some_and(|w| *w == "attribute" || *w == "in") && words.len() >= 3 {
            out.push((words.last().unwrap().trim_end_matches(|c: char| !c.is_alphanumeric() && c != '_').to_string(), loc));
        }
    }
    out
}

macro_rules! gl {
    ($vm:ident, $a:ident, $body:expr) => {
        h!($vm, $a, { $body })
    };
}
fn gl_cmd(vm: &mut Vm, name: &str, a: &[u32], floats_at: &[usize]) -> u64 {
    let mut v = vec![json!(name)];
    for (i, x) in a.iter().enumerate() {
        v.push(if floats_at.contains(&i) { fl(f32::from_bits(*x)) } else { json!(*x as i32) });
    }
    g(vm).cmd(Value::Array(v));
    0
}
fn uniform_v(vm: &mut Vm, a: &[u32], comps: usize, int: bool) -> VR<u64> {
    let name = vm.name(vm.cur.1).to_string();
    let desc = vm.name(vm.cur.2).to_string();
    let (loc, count, arr, off) = if desc.contains("Ljava/nio") { (a[0], a[1], a[2], 0) } else { (a[0], a[1], a[2], a[3] as usize) };
    let n = (count as usize * comps).min(65536);
    let vals: Vec<Value> = if int { ints(vm, arr, off)?.into_iter().take(n).map(|x| json!(x)).collect() } else { floats(vm, arr, off)?.into_iter().take(n).map(fl).collect() };
    g(vm).cmd(json!([name, loc as i32, vals]));
    Ok(0)
}
fn uniform_m(vm: &mut Vm, a: &[u32], comps: usize) -> VR<u64> {
    let name = vm.name(vm.cur.1).to_string();
    let desc = vm.name(vm.cur.2).to_string();
    let (loc, count, tr, arr, off) = if desc.contains("Ljava/nio") { (a[0], a[1], a[2], a[3], 0) } else { (a[0], a[1], a[2], a[3], a[4] as usize) };
    let vals: Vec<Value> = floats(vm, arr, off)?.into_iter().take(count as usize * comps).map(fl).collect();
    g(vm).cmd(json!([name, loc as i32, tr != 0, vals]));
    Ok(0)
}
fn attrib_pointer(vm: &mut Vm, a: &[u32]) -> VR<u64> {
    let desc = vm.name(vm.cur.2).to_string();
    let (idx, size, ty, norm, stride) = (a[0] as i32, a[1] as i32, a[2] as i32, a[3] != 0, a[4] as i32);
    if desc.ends_with("I)V") && !desc.contains("Ljava/nio") {
        // offset into the bound array buffer
        g(vm).client.remove(&idx);
        g(vm).cmd(json!(["glVertexAttribPointer", idx, size, ty, norm, stride, a[5] as i32]));
    } else {
        let buf = a[5];
        if g(vm).array_buffer != 0 {
            g(vm).cmd(json!(["glVertexAttribPointer", idx, size, ty, norm, stride, 0]));
        } else {
            g(vm).client.insert(idx, (size, ty, norm, stride, buf));
        }
    }
    Ok(0)
}
fn flush_client(vm: &mut Vm, first: i32, count: i32) -> VR<()> {
    let client: Vec<(i32, (i32, i32, bool, i32, Ref))> = g(vm).client.iter().map(|(k, v)| (*k, *v)).collect();
    for (idx, (size, ty, norm, stride, buf)) in client {
        let bytes = nio_bytes(vm, buf)?;
        let esz = match ty {
            0x1400 | 0x1401 => 1,
            0x1402 | 0x1403 => 2,
            _ => 4,
        };
        let step = if stride > 0 { stride as usize } else { size as usize * esz };
        let need = ((first + count).max(0) as usize * step).min(bytes.len());
        g(vm).cmd(json!(["clientAttrib", idx, size, ty, norm, stride, b64(&bytes[..need])]));
    }
    Ok(())
}
pub fn register(vm: &mut Vm) {
    let buffers = ["Ljava/nio/Buffer;", "Ljava/nio/ByteBuffer;", "Ljava/nio/FloatBuffer;", "Ljava/nio/ShortBuffer;", "Ljava/nio/IntBuffer;", "Ljava/nio/CharBuffer;", "Ljava/nio/DoubleBuffer;", "Ljava/nio/LongBuffer;", "Ljava/nio/MappedByteBuffer;"];
    for cls in buffers {
        vm.reg(cls, &[
            ("allocate", h!(vm, a, { let k = cls_kind(&vm.name(vm.cur.0).to_string()); let mut r = new_nio(vm, k, a[0] as usize)?; if k == b'B' { nio(vm, r)?.le = false; } r = r; r as u64 })),
            ("allocateDirect", h!(vm, a, { let r = new_nio(vm, b'B', a[0] as usize)?; nio(vm, r)?.le = false; r as u64 })),
            ("wrap", h!(vm, a, {
                let k = cls_kind(&vm.name(vm.cur.0).to_string());
                let n = vm.arr(a[0])?.len();
                let r = new_nio(vm, k, n)?;
                if k == b'B' { nio(vm, r)?.le = false; }
                put_arr(vm, r, a[0], 0, None)?;
                let b = nio(vm, r)?; b.pos = if a.len() > 2 { a[1] as usize } else { 0 }; if a.len() > 2 { b.lim = (a[1] + a[2]) as usize; }
                vm.xset(r, "backing", a[0] as u64);
                r as u64
            })),
            ("order()", h!(vm, a, { let le = nio(vm, a[0])?.le; let c = vm.sym("Ljava/nio/ByteOrder;"); let n = vm.sym(if le { "LITTLE_ENDIAN" } else { "BIG_ENDIAN" }); vm.fw_static_get(c, n)? })),
            ("order(Ljava/nio/ByteOrder;)", h!(vm, a, { let le = vm.xget(a[1], "little") != 0; nio(vm, a[0])?.le = le; a[0] as u64 })),
            ("asFloatBuffer", h!(vm, a, view_as(vm, a[0], b'F')? as u64)),
            ("asShortBuffer", h!(vm, a, view_as(vm, a[0], b'S')? as u64)),
            ("asIntBuffer", h!(vm, a, view_as(vm, a[0], b'I')? as u64)),
            ("asCharBuffer", h!(vm, a, view_as(vm, a[0], b'C')? as u64)),
            ("asLongBuffer", h!(vm, a, view_as(vm, a[0], b'J')? as u64)),
            ("asDoubleBuffer", h!(vm, a, view_as(vm, a[0], b'D')? as u64)),
            ("asReadOnlyBuffer", h!(vm, a, a[0] as u64)),
            ("duplicate", h!(vm, a, view_as(vm, a[0], 0)? as u64)),
            ("slice", h!(vm, a, { let r = view_as(vm, a[0], 0)?; let p = nio(vm, a[0])?.pos; let b = nio(vm, r)?; b.base += p * b.elem; b.cap -= p; b.lim -= p; b.pos = 0; r as u64 })),
            ("position()", h!(vm, a, nio(vm, a[0])?.pos as u64)),
            ("position(I)", h!(vm, a, { let b = nio(vm, a[0])?; if a[1] as usize > b.lim { return Err(vm.throw("Ljava/lang/IllegalArgumentException;", "position")) } b.pos = a[1] as usize; a[0] as u64 })),
            ("limit()", h!(vm, a, nio(vm, a[0])?.lim as u64)),
            ("limit(I)", h!(vm, a, { let b = nio(vm, a[0])?; b.lim = (a[1] as usize).min(b.cap); b.pos = b.pos.min(b.lim); a[0] as u64 })),
            ("capacity", h!(vm, a, nio(vm, a[0])?.cap as u64)),
            ("remaining", h!(vm, a, { let b = nio(vm, a[0])?; (b.lim - b.pos) as u64 })),
            ("hasRemaining", h!(vm, a, { let b = nio(vm, a[0])?; (b.pos < b.lim) as u64 })),
            ("flip", h!(vm, a, { let b = nio(vm, a[0])?; b.lim = b.pos; b.pos = 0; a[0] as u64 })),
            ("clear", h!(vm, a, { let b = nio(vm, a[0])?; b.lim = b.cap; b.pos = 0; a[0] as u64 })),
            ("rewind", h!(vm, a, { nio(vm, a[0])?.pos = 0; a[0] as u64 })),
            ("mark", h!(vm, a, { let b = nio(vm, a[0])?; b.mark = b.pos; a[0] as u64 })),
            ("reset", h!(vm, a, { let b = nio(vm, a[0])?; b.pos = b.mark; a[0] as u64 })),
            ("compact", h!(vm, a, { let b = nio(vm, a[0])?; let (p, l) = (b.pos, b.lim); for i in p..l { let v = rd(b, i); wr(b, i - p, v); } b.pos = l - p; b.lim = b.cap; a[0] as u64 })),
            ("isDirect", h!(vm, a, 1)),
            ("hasArray", h!(vm, a, (vm.xget(a[0], "backing") != 0) as u64)),
            ("isReadOnly", h!(vm, a, 0)),
            ("arrayOffset", h!(vm, a, 0)),
            ("array", h!(vm, a, {
                let back = vm.xget(a[0], "backing") as Ref;
                let (k, n) = { let b = nio(vm, a[0])?; (b.kind, b.cap) };
                let desc = match k { b'F' => "[F", b'S' => "[S", b'I' => "[I", b'C' => "[C", b'D' => "[D", b'J' => "[J", _ => "[B" };
                let r = if back != 0 { back } else { vm.new_array(desc, n)? };
                let vals: Vec<u64> = { let b = nio(vm, a[0])?; (0..n).map(|i| rd(b, i)).collect() };
                let arr = vm.arr_mut(r)?; for (i, v) in vals.into_iter().enumerate() { arr.set(i, v); }
                r as u64
            })),
            ("get()", h!(vm, a, { let b = nio(vm, a[0])?; if b.pos >= b.lim { return Err(vm.throw("Ljava/nio/BufferUnderflowException;", "")) } let v = rd(b, b.pos); b.pos += 1; v })),
            ("get(I)", h!(vm, a, { let b = nio(vm, a[0])?; if a[1] as usize >= b.lim { return Err(vm.throw("Ljava/lang/IndexOutOfBoundsException;", "")) } rd(b, a[1] as usize) })),
            ("get([F)", h!(vm, a, { get_arr(vm, a[0], a[1], 0, None)?; a[0] as u64 })),
            ("get([B)", h!(vm, a, { get_arr(vm, a[0], a[1], 0, None)?; a[0] as u64 })),
            ("get([S)", h!(vm, a, { get_arr(vm, a[0], a[1], 0, None)?; a[0] as u64 })),
            ("get([I)", h!(vm, a, { get_arr(vm, a[0], a[1], 0, None)?; a[0] as u64 })),
            ("get([BII)", h!(vm, a, { get_arr(vm, a[0], a[1], a[2] as usize, Some(a[3] as usize))?; a[0] as u64 })),
            ("get([FII)", h!(vm, a, { get_arr(vm, a[0], a[1], a[2] as usize, Some(a[3] as usize))?; a[0] as u64 })),
            ("put(Ljava/nio/ByteBuffer;)", h!(vm, a, { let bytes = nio_bytes(vm, a[1])?; for b in bytes { let d = nio(vm, a[0])?; if d.pos >= d.lim { break } let p = d.pos; wr(d, p, b as u64); d.pos += 1; } let s = nio(vm, a[1])?; s.pos = s.lim; a[0] as u64 })),
            ("put(Ljava/nio/FloatBuffer;)", h!(vm, a, { let v = floats(vm, a[1], 0)?; for x in v { let d = nio(vm, a[0])?; if d.pos >= d.lim { break } let p = d.pos; wr(d, p, x.to_bits() as u64); d.pos += 1; } a[0] as u64 })),
            ("put([F)", h!(vm, a, { put_arr(vm, a[0], a[1], 0, None)?; a[0] as u64 })),
            ("put([B)", h!(vm, a, { put_arr(vm, a[0], a[1], 0, None)?; a[0] as u64 })),
            ("put([S)", h!(vm, a, { put_arr(vm, a[0], a[1], 0, None)?; a[0] as u64 })),
            ("put([I)", h!(vm, a, { put_arr(vm, a[0], a[1], 0, None)?; a[0] as u64 })),
            ("put([C)", h!(vm, a, { put_arr(vm, a[0], a[1], 0, None)?; a[0] as u64 })),
            ("put([D)", h!(vm, a, { put_arr(vm, a[0], a[1], 0, None)?; a[0] as u64 })),
            ("put([J)", h!(vm, a, { put_arr(vm, a[0], a[1], 0, None)?; a[0] as u64 })),
            ("put([FII)", h!(vm, a, { put_arr(vm, a[0], a[1], a[2] as usize, Some(a[3] as usize))?; a[0] as u64 })),
            ("put([BII)", h!(vm, a, { put_arr(vm, a[0], a[1], a[2] as usize, Some(a[3] as usize))?; a[0] as u64 })),
            ("put([SII)", h!(vm, a, { put_arr(vm, a[0], a[1], a[2] as usize, Some(a[3] as usize))?; a[0] as u64 })),
            ("put([III)", h!(vm, a, { put_arr(vm, a[0], a[1], a[2] as usize, Some(a[3] as usize))?; a[0] as u64 })),
            ("put(F)", h!(vm, a, { let b = nio(vm, a[0])?; if b.pos >= b.lim { return Err(vm.throw("Ljava/nio/BufferOverflowException;", "")) } let p = b.pos; wr(b, p, a[1] as u64); b.pos += 1; a[0] as u64 })),
            ("put(B)", h!(vm, a, { let b = nio(vm, a[0])?; if b.pos >= b.lim { return Err(vm.throw("Ljava/nio/BufferOverflowException;", "")) } let p = b.pos; wr(b, p, a[1] as u64); b.pos += 1; a[0] as u64 })),
            ("put(S)", h!(vm, a, { let b = nio(vm, a[0])?; if b.pos >= b.lim { return Err(vm.throw("Ljava/nio/BufferOverflowException;", "")) } let p = b.pos; wr(b, p, a[1] as u64); b.pos += 1; a[0] as u64 })),
            ("put(I)", h!(vm, a, { let b = nio(vm, a[0])?; if b.pos >= b.lim { return Err(vm.throw("Ljava/nio/BufferOverflowException;", "")) } let p = b.pos; wr(b, p, a[1] as u64); b.pos += 1; a[0] as u64 })),
            ("put(C)", h!(vm, a, { let b = nio(vm, a[0])?; if b.pos >= b.lim { return Err(vm.throw("Ljava/nio/BufferOverflowException;", "")) } let p = b.pos; wr(b, p, a[1] as u64); b.pos += 1; a[0] as u64 })),
            ("put(J)", h!(vm, a, { let b = nio(vm, a[0])?; let p = b.pos; wr(b, p, a[1] as u64 | ((a[2] as u64) << 32)); b.pos += 1; a[0] as u64 })),
            ("put(D)", h!(vm, a, { let b = nio(vm, a[0])?; let p = b.pos; wr(b, p, a[1] as u64 | ((a[2] as u64) << 32)); b.pos += 1; a[0] as u64 })),
            ("put(IF)", h!(vm, a, { let b = nio(vm, a[0])?; wr(b, a[1] as usize, a[2] as u64); a[0] as u64 })),
            ("put(IB)", h!(vm, a, { let b = nio(vm, a[0])?; wr(b, a[1] as usize, a[2] as u64); a[0] as u64 })),
            ("put(IS)", h!(vm, a, { let b = nio(vm, a[0])?; wr(b, a[1] as usize, a[2] as u64); a[0] as u64 })),
            ("put(II)", h!(vm, a, { let b = nio(vm, a[0])?; wr(b, a[1] as usize, a[2] as u64); a[0] as u64 })),
            ("putFloat(F)", h!(vm, a, { typed_rw(vm, a[0], 4, None, Some(a[1] as u64))?; a[0] as u64 })),
            ("putFloat(IF)", h!(vm, a, { typed_rw(vm, a[0], 4, Some(a[1] as usize), Some(a[2] as u64))?; a[0] as u64 })),
            ("putInt(I)", h!(vm, a, { typed_rw(vm, a[0], 4, None, Some(a[1] as u64))?; a[0] as u64 })),
            ("putInt(II)", h!(vm, a, { typed_rw(vm, a[0], 4, Some(a[1] as usize), Some(a[2] as u64))?; a[0] as u64 })),
            ("putShort(S)", h!(vm, a, { typed_rw(vm, a[0], 2, None, Some(a[1] as u64))?; a[0] as u64 })),
            ("putShort(IS)", h!(vm, a, { typed_rw(vm, a[0], 2, Some(a[1] as usize), Some(a[2] as u64))?; a[0] as u64 })),
            ("putLong(J)", h!(vm, a, { typed_rw(vm, a[0], 8, None, Some(a[1] as u64 | ((a[2] as u64) << 32)))?; a[0] as u64 })),
            ("putDouble(D)", h!(vm, a, { typed_rw(vm, a[0], 8, None, Some(a[1] as u64 | ((a[2] as u64) << 32)))?; a[0] as u64 })),
            ("putChar(C)", h!(vm, a, { typed_rw(vm, a[0], 2, None, Some(a[1] as u64))?; a[0] as u64 })),
            ("getFloat()", h!(vm, a, typed_rw(vm, a[0], 4, None, None)?)),
            ("getFloat(I)", h!(vm, a, typed_rw(vm, a[0], 4, Some(a[1] as usize), None)?)),
            ("getInt()", h!(vm, a, typed_rw(vm, a[0], 4, None, None)? as u32 as u64)),
            ("getInt(I)", h!(vm, a, typed_rw(vm, a[0], 4, Some(a[1] as usize), None)? as u32 as u64)),
            ("getShort()", h!(vm, a, typed_rw(vm, a[0], 2, None, None)?)),
            ("getShort(I)", h!(vm, a, typed_rw(vm, a[0], 2, Some(a[1] as usize), None)?)),
            ("getLong()", h!(vm, a, typed_rw(vm, a[0], 8, None, None)?)),
            ("getDouble()", h!(vm, a, typed_rw(vm, a[0], 8, None, None)?)),
            ("getChar()", h!(vm, a, typed_rw(vm, a[0], 2, None, None)? & 0xffff)),
        ]);
    }
    vm.reg("Ljava/nio/ByteOrder;", &[("nativeOrder", h!(vm, a, { let c = vm.sym("Ljava/nio/ByteOrder;"); let n = vm.sym("LITTLE_ENDIAN"); vm.fw_static_get(c, n)? }))]);
    // GLSurfaceView
    vm.reg("Landroid/opengl/GLSurfaceView;", &[
        ("<init>", h!(vm, a, { let x = v(vm, a[0])?; x.gl = true; x.lw = -1; x.lh = -1; g(vm).view = a[0]; g(vm).continuous = true; for &x in &a[1..] { if let Some(at) = vm.host::<super::views::AttrSet>(x).map(|s| s.attrs.clone()) { super::views::apply_attrs(vm, a[0], &at)?; } } 0 })),
        ("setRenderer", h!(vm, a, { let gl = g(vm); gl.renderer = a[1]; gl.view = a[0]; let x = v(vm, a[0])?; x.gl = true; if gl_handle(vm)? == 0 {} 0 })),
        ("setEGLContextClientVersion", h!(vm, a, { g(vm).version = a[1] as i32; 0 })),
        ("setRenderMode", h!(vm, a, { g(vm).continuous = a[1] == 1; 0 })),
        ("getRenderMode", h!(vm, a, g(vm).continuous as u64)),
        ("requestRender", h!(vm, a, { g(vm).requested = true; st(vm).frame = true; 0 })),
        ("queueEvent", h!(vm, a, { add_task(vm, TaskKind::Run(a[1]), 0, None, a[0]); 0 })),
        ("onPause", h!(vm, a, 0)),
        ("onResume", h!(vm, a, 0)),
        ("setEGLConfigChooser", h!(vm, a, 0)),
        ("setPreserveEGLContextOnPause", h!(vm, a, 0)),
        ("setDebugFlags", h!(vm, a, 0)),
        ("setEGLContextFactory", h!(vm, a, 0)),
        ("setEGLWindowSurfaceFactory", h!(vm, a, 0)),
        ("setZOrderOnTop", h!(vm, a, 0)),
        ("setZOrderMediaOverlay", h!(vm, a, 0)),
    ]);
    // GL10 fixed function
    vm.reg("Ljavax/microedition/khronos/opengles/GL10;", &[
        ("glClearColor", h!(vm, a, { let gl = g(vm); gl.clear = [f(a, 1), f(a, 2), f(a, 3), f(a, 4)].map(|x| x.clamp(0., 1.)); 0 })),
        ("glClear", h!(vm, a, { let gl = g(vm); gl.gl10_used = true; if a[1] & 0x4000 != 0 { gl.tris.clear() } 0 })),
        ("glColor4f", h!(vm, a, { g(vm).color = [f(a, 1), f(a, 2), f(a, 3), f(a, 4)].map(|x| x.clamp(0., 1.)); 0 })),
        ("glColor4ub", h!(vm, a, { g(vm).color = [a[1], a[2], a[3], a[4]].map(|x| (x & 255) as f32 / 255.); 0 })),
        ("glColor4x", h!(vm, a, { g(vm).color = [a[1], a[2], a[3], a[4]].map(|x| (x as i32 as f32 / 65536.).clamp(0., 1.)); 0 })),
        ("glEnable", h!(vm, a, { if a[1] == 0xb71 { g(vm).depth = true } 0 })),
        ("glDisable", h!(vm, a, { if a[1] == 0xb71 { g(vm).depth = false } 0 })),
        ("glMatrixMode", h!(vm, a, { g(vm).active = if a[1] == 0x1701 { 1 } else { 0 }; 0 })),
        ("glLoadIdentity", h!(vm, a, { let gl = g(vm); gl.mat[gl.active] = I; 0 })),
        ("glPushMatrix", h!(vm, a, { let gl = g(vm); if gl.stack[gl.active].len() < 64 { let m = gl.mat[gl.active]; gl.stack[gl.active].push(m) } 0 })),
        ("glPopMatrix", h!(vm, a, { let gl = g(vm); if let Some(m) = gl.stack[gl.active].pop() { gl.mat[gl.active] = m } 0 })),
        ("glTranslatef", h!(vm, a, { let mut m = I; m[12] = f(a, 1); m[13] = f(a, 2); m[14] = f(a, 3); let gl = g(vm); gl.mat[gl.active] = mul(gl.mat[gl.active], m); 0 })),
        ("glScalef", h!(vm, a, { let mut m = I; m[0] = f(a, 1); m[5] = f(a, 2); m[10] = f(a, 3); let gl = g(vm); gl.mat[gl.active] = mul(gl.mat[gl.active], m); 0 })),
        ("glRotatef", h!(vm, a, { let m = rotate(f(a, 1), f(a, 2), f(a, 3), f(a, 4)); let gl = g(vm); gl.mat[gl.active] = mul(gl.mat[gl.active], m); 0 })),
        ("glMultMatrixf", h!(vm, a, { let v = floats(vm, a[1], *a.get(2).unwrap_or(&0) as usize)?; if v.len() >= 16 { let mut m = I; m.copy_from_slice(&v[..16]); let gl = g(vm); gl.mat[gl.active] = mul(gl.mat[gl.active], m); } 0 })),
        ("glLoadMatrixf", h!(vm, a, { let v = floats(vm, a[1], *a.get(2).unwrap_or(&0) as usize)?; if v.len() >= 16 { let mut m = I; m.copy_from_slice(&v[..16]); let gl = g(vm); gl.mat[gl.active] = m; } 0 })),
        ("glFrustumf", h!(vm, a, { let (l, r, b, t, n, z) = (f(a, 1), f(a, 2), f(a, 3), f(a, 4), f(a, 5), f(a, 6)); if l != r && b != t && n != z && n > 0. { let (w, h, d) = (r - l, t - b, z - n); let m = [2. * n / w, 0., 0., 0., 0., 2. * n / h, 0., 0., (r + l) / w, (t + b) / h, -(z + n) / d, -1., 0., 0., -2. * z * n / d, 0.]; let gl = g(vm); gl.mat[gl.active] = mul(gl.mat[gl.active], m); } 0 })),
        ("glOrthof", h!(vm, a, { let (l, r, b, t, n, z) = (f(a, 1), f(a, 2), f(a, 3), f(a, 4), f(a, 5), f(a, 6)); if l != r && b != t && n != z { let (w, h, d) = (r - l, t - b, z - n); let m = [2. / w, 0., 0., 0., 0., 2. / h, 0., 0., 0., 0., -2. / d, 0., -(r + l) / w, -(t + b) / h, -(z + n) / d, 1.]; let gl = g(vm); gl.mat[gl.active] = mul(gl.mat[gl.active], m); } 0 })),
        ("glVertexPointer", h!(vm, a, { if a[2] != 0x1406 { return fatal("KITE supports GL10 float vertices only") } let dim = a[1] as usize; let stride = if a[3] == 0 { dim } else { a[3] as usize / 4 }; g(vm).vertex = (a[4], dim, stride); 0 })),
        ("glColorPointer", h!(vm, a, { if a[2] == 0x1406 { let stride = if a[3] == 0 { a[1] as usize } else { a[3] as usize / 4 }; g(vm).colors = Some((a[4], stride)); } 0 })),
        ("glEnableClientState", h!(vm, a, 0)),
        ("glDisableClientState", h!(vm, a, { if a[1] == 0x8076 { g(vm).colors = None } 0 })),
        ("glDrawArrays", h!(vm, a, { let idx: Vec<usize> = (a[2] as usize..(a[2] + a[3]) as usize).collect(); gl10_draw(vm, a[1], idx)?; 0 })),
        ("glDrawElements", h!(vm, a, {
            let bytes = nio_bytes(vm, a[4])?;
            let n = a[2] as usize;
            let idx: Vec<usize> = if a[3] == 0x1401 { bytes.iter().take(n).map(|x| *x as usize).collect() } else { bytes.chunks_exact(2).take(n).map(|c| u16::from_le_bytes([c[0], c[1]]) as usize).collect() };
            gl10_draw(vm, a[1], idx)?; 0
        })),
        ("glViewport", h!(vm, a, 0)),
        ("glShadeModel", h!(vm, a, 0)),
        ("glHint", h!(vm, a, 0)),
        ("glDepthFunc", h!(vm, a, 0)),
        ("glClearDepthf", h!(vm, a, 0)),
        ("glCullFace", h!(vm, a, 0)),
        ("glFrontFace", h!(vm, a, 0)),
        ("glBlendFunc", h!(vm, a, 0)),
        ("glNormalPointer", h!(vm, a, 0)),
        ("glNormal3f", h!(vm, a, 0)),
        ("glLightfv", h!(vm, a, 0)),
        ("glLightf", h!(vm, a, 0)),
        ("glMaterialfv", h!(vm, a, 0)),
        ("glMaterialf", h!(vm, a, 0)),
        ("glTexCoordPointer", h!(vm, a, 0)),
        ("glBindTexture", h!(vm, a, 0)),
        ("glGenTextures", h!(vm, a, 0)),
        ("glTexParameterf", h!(vm, a, 0)),
        ("glTexParameterx", h!(vm, a, 0)),
        ("glTexEnvf", h!(vm, a, 0)),
        ("glTexEnvx", h!(vm, a, 0)),
        ("glDepthMask", h!(vm, a, 0)),
        ("glLineWidth", h!(vm, a, 0)),
        ("glPointSize", h!(vm, a, 0)),
        ("glFlush", h!(vm, a, 0)),
        ("glFinish", h!(vm, a, 0)),
        ("glGetError", h!(vm, a, 0)),
        ("glGetString", h!(vm, a, vm.intern("KITE GL10")? as u64)),
        ("glDisable", h!(vm, a, 0)),
    ]);
    // GLES 2.0 / 3.0
    let gles: Vec<(&str, super::vm::HostFn)> = vec![
        ("glClearColor", gl!(vm, a, gl_cmd(vm, "glClearColor", a, &[0, 1, 2, 3]))),
        ("glClear", gl!(vm, a, gl_cmd(vm, "glClear", a, &[]))),
        ("glClearDepthf", gl!(vm, a, gl_cmd(vm, "glClearDepth", a, &[0]))),
        ("glClearStencil", gl!(vm, a, gl_cmd(vm, "glClearStencil", a, &[]))),
        ("glViewport", gl!(vm, a, gl_cmd(vm, "glViewport", a, &[]))),
        ("glScissor", gl!(vm, a, gl_cmd(vm, "glScissor", a, &[]))),
        ("glEnable", gl!(vm, a, gl_cmd(vm, "glEnable", a, &[]))),
        ("glDisable", gl!(vm, a, gl_cmd(vm, "glDisable", a, &[]))),
        ("glIsEnabled", gl!(vm, a, 0)),
        ("glBlendFunc", gl!(vm, a, gl_cmd(vm, "glBlendFunc", a, &[]))),
        ("glBlendFuncSeparate", gl!(vm, a, gl_cmd(vm, "glBlendFuncSeparate", a, &[]))),
        ("glBlendEquation", gl!(vm, a, gl_cmd(vm, "glBlendEquation", a, &[]))),
        ("glBlendEquationSeparate", gl!(vm, a, gl_cmd(vm, "glBlendEquationSeparate", a, &[]))),
        ("glBlendColor", gl!(vm, a, gl_cmd(vm, "glBlendColor", a, &[0, 1, 2, 3]))),
        ("glDepthFunc", gl!(vm, a, gl_cmd(vm, "glDepthFunc", a, &[]))),
        ("glDepthMask", gl!(vm, a, gl_cmd(vm, "glDepthMask", a, &[]))),
        ("glDepthRangef", gl!(vm, a, gl_cmd(vm, "glDepthRange", a, &[0, 1]))),
        ("glColorMask", gl!(vm, a, gl_cmd(vm, "glColorMask", a, &[]))),
        ("glCullFace", gl!(vm, a, gl_cmd(vm, "glCullFace", a, &[]))),
        ("glFrontFace", gl!(vm, a, gl_cmd(vm, "glFrontFace", a, &[]))),
        ("glLineWidth", gl!(vm, a, gl_cmd(vm, "glLineWidth", a, &[0]))),
        ("glPolygonOffset", gl!(vm, a, gl_cmd(vm, "glPolygonOffset", a, &[0, 1]))),
        ("glPixelStorei", gl!(vm, a, gl_cmd(vm, "glPixelStorei", a, &[]))),
        ("glHint", gl!(vm, a, 0)),
        ("glStencilFunc", gl!(vm, a, gl_cmd(vm, "glStencilFunc", a, &[]))),
        ("glStencilOp", gl!(vm, a, gl_cmd(vm, "glStencilOp", a, &[]))),
        ("glStencilMask", gl!(vm, a, gl_cmd(vm, "glStencilMask", a, &[]))),
        ("glFlush", gl!(vm, a, 0)),
        ("glFinish", gl!(vm, a, 0)),
        ("glGetError", gl!(vm, a, 0)),
        ("glGetString", gl!(vm, a, { let s = match a[0] { 0x1f00 => "KITE", 0x1f01 => "KITE WebGL (ANGLE)", 0x1f02 => if g(vm).version >= 3 { "OpenGL ES 3.0 KITE" } else { "OpenGL ES 2.0 KITE" }, 0x8b8c => "OpenGL ES GLSL ES 1.00", _ => "" }; vm.intern(s)? as u64 })),
        ("glGetIntegerv", gl!(vm, a, {
            let v: i32 = match a[0] { 0x0d33 => 4096, 0x8869 => 16, 0x8872 => 16, 0x8b4c => 16, 0x8b4d => 32, 0x8dfb => 256, 0x8dfc => 16, 0x8dfd => 224, 0x84e8 => 4096, 0x0ba2 => 0, _ => 0 };
            let desc = vm.name(vm.cur.2).to_string();
            if desc.contains("[I") { let off = a[2] as usize; vm.arr_mut(a[1])?.set(off, v as u32 as u64); } else { let b = nio(vm, a[1])?; let p = b.pos; wr(b, p, v as u32 as u64); }
            0
        })),
        ("glGetFloatv", gl!(vm, a, 0)),
        ("glGetBooleanv", gl!(vm, a, 0)),
        ("glCreateShader", gl!(vm, a, { let id = g(vm).id(); g(vm).cmd(json!(["glCreateShader", id, a[0]])); id as u64 })),
        ("glShaderSource", gl!(vm, a, { let s = sarg(vm, a[1])?.to_string(); g(vm).sources.insert(a[0] as i32, s.clone()); g(vm).cmd(json!(["glShaderSource", a[0], s])); 0 })),
        ("glCompileShader", gl!(vm, a, gl_cmd(vm, "glCompileShader", a, &[]))),
        ("glDeleteShader", gl!(vm, a, gl_cmd(vm, "glDeleteShader", a, &[]))),
        ("glGetShaderiv", gl!(vm, a, { let v = if a[1] == 0x8b81 { 1 } else { 0 }; let desc = vm.name(vm.cur.2).to_string(); if desc.contains("[I") { let off = a[3] as usize; vm.arr_mut(a[2])?.set(off, v); } else { let b = nio(vm, a[2])?; let p = b.pos; wr(b, p, v); } 0 })),
        ("glGetShaderInfoLog", gl!(vm, a, vm.intern("")? as u64)),
        ("glGetProgramInfoLog", gl!(vm, a, vm.intern("")? as u64)),
        ("glCreateProgram", gl!(vm, a, { let id = g(vm).id(); g(vm).cmd(json!(["glCreateProgram", id])); id as u64 })),
        ("glAttachShader", gl!(vm, a, { g(vm).attached.entry(a[0] as i32).or_default().push(a[1] as i32); gl_cmd(vm, "glAttachShader", a, &[]) })),
        ("glDetachShader", gl!(vm, a, 0)),
        ("glBindAttribLocation", gl!(vm, a, { let n = sarg(vm, a[2])?.to_string(); g(vm).bound_attr.entry(a[0] as i32).or_default().push((n, a[1] as i32)); 0 })),
        ("glLinkProgram", gl!(vm, a, {
            let p = a[0] as i32;
            let gl = g(vm);
            let mut names: Vec<(String, Option<i32>)> = vec![];
            for s in gl.attached.get(&p).cloned().unwrap_or_default() { if let Some(src) = gl.sources.get(&s) { if src.contains("gl_Position") { names.extend(attrib_names(src)); } } }
            let mut taken: Vec<(String, i32)> = gl.bound_attr.get(&p).cloned().unwrap_or_default();
            for (n, loc) in &names { if let Some(l) = loc { if !taken.iter().any(|t| &t.0 == n) { taken.push((n.clone(), *l)) } } }
            let mut next = 0;
            for (n, _) in &names { if !taken.iter().any(|t| &t.0 == n) { while taken.iter().any(|t| t.1 == next) { next += 1 } taken.push((n.clone(), next)); next += 1; } }
            gl.attribs.insert(p, taken.clone());
            gl.cmd(json!(["glLinkProgram", p, taken]));
            0
        })),
        ("glGetProgramiv", gl!(vm, a, { let v = if a[1] == 0x8b82 || a[1] == 0x8b83 { 1 } else { 0 }; let desc = vm.name(vm.cur.2).to_string(); if desc.contains("[I") { let off = a[3] as usize; vm.arr_mut(a[2])?.set(off, v); } else { let b = nio(vm, a[2])?; let p = b.pos; wr(b, p, v); } 0 })),
        ("glValidateProgram", gl!(vm, a, 0)),
        ("glUseProgram", gl!(vm, a, gl_cmd(vm, "glUseProgram", a, &[]))),
        ("glDeleteProgram", gl!(vm, a, gl_cmd(vm, "glDeleteProgram", a, &[]))),
        ("glIsProgram", gl!(vm, a, 1)),
        ("glGetAttribLocation", gl!(vm, a, { let n = sarg(vm, a[1])?.to_string(); g(vm).attribs.get(&(a[0] as i32)).and_then(|v| v.iter().find(|x| x.0 == n).map(|x| x.1)).unwrap_or(-1) as u32 as u64 })),
        ("glGetUniformLocation", gl!(vm, a, { let n = sarg(vm, a[1])?.to_string(); let key = (a[0] as i32, n.clone()); let gl = g(vm); if let Some(i) = gl.uniforms.get(&key) { *i as u64 } else { let id = gl.id(); gl.uniforms.insert(key, id); gl.cmd(json!(["uniformLoc", a[0], id, n])); id as u64 } })),
        ("glEnableVertexAttribArray", gl!(vm, a, gl_cmd(vm, "glEnableVertexAttribArray", a, &[]))),
        ("glDisableVertexAttribArray", gl!(vm, a, { g(vm).client.remove(&(a[0] as i32)); gl_cmd(vm, "glDisableVertexAttribArray", a, &[]) })),
        ("glVertexAttribPointer", attrib_pointer),
        ("glVertexAttribIPointer", attrib_pointer),
        ("glVertexAttrib1f", gl!(vm, a, gl_cmd(vm, "glVertexAttrib1f", a, &[1]))),
        ("glVertexAttrib2f", gl!(vm, a, gl_cmd(vm, "glVertexAttrib2f", a, &[1, 2]))),
        ("glVertexAttrib3f", gl!(vm, a, gl_cmd(vm, "glVertexAttrib3f", a, &[1, 2, 3]))),
        ("glVertexAttrib4f", gl!(vm, a, gl_cmd(vm, "glVertexAttrib4f", a, &[1, 2, 3, 4]))),
        ("glVertexAttribDivisor", gl!(vm, a, gl_cmd(vm, "glVertexAttribDivisor", a, &[]))),
        ("glUniform1f", gl!(vm, a, gl_cmd(vm, "glUniform1f", a, &[1]))),
        ("glUniform2f", gl!(vm, a, gl_cmd(vm, "glUniform2f", a, &[1, 2]))),
        ("glUniform3f", gl!(vm, a, gl_cmd(vm, "glUniform3f", a, &[1, 2, 3]))),
        ("glUniform4f", gl!(vm, a, gl_cmd(vm, "glUniform4f", a, &[1, 2, 3, 4]))),
        ("glUniform1i", gl!(vm, a, gl_cmd(vm, "glUniform1i", a, &[]))),
        ("glUniform2i", gl!(vm, a, gl_cmd(vm, "glUniform2i", a, &[]))),
        ("glUniform3i", gl!(vm, a, gl_cmd(vm, "glUniform3i", a, &[]))),
        ("glUniform4i", gl!(vm, a, gl_cmd(vm, "glUniform4i", a, &[]))),
        ("glUniform1fv", gl!(vm, a, uniform_v(vm, a, 1, false)?)),
        ("glUniform2fv", gl!(vm, a, uniform_v(vm, a, 2, false)?)),
        ("glUniform3fv", gl!(vm, a, uniform_v(vm, a, 3, false)?)),
        ("glUniform4fv", gl!(vm, a, uniform_v(vm, a, 4, false)?)),
        ("glUniform1iv", gl!(vm, a, uniform_v(vm, a, 1, true)?)),
        ("glUniform2iv", gl!(vm, a, uniform_v(vm, a, 2, true)?)),
        ("glUniformMatrix2fv", gl!(vm, a, uniform_m(vm, a, 4)?)),
        ("glUniformMatrix3fv", gl!(vm, a, uniform_m(vm, a, 9)?)),
        ("glUniformMatrix4fv", gl!(vm, a, uniform_m(vm, a, 16)?)),
        ("glGenBuffers", gl!(vm, a, gen_ids(vm, a, "glGenBuffers")?)),
        ("glGenTextures", gl!(vm, a, gen_ids(vm, a, "glGenTextures")?)),
        ("glGenFramebuffers", gl!(vm, a, gen_ids(vm, a, "glGenFramebuffers")?)),
        ("glGenRenderbuffers", gl!(vm, a, gen_ids(vm, a, "glGenRenderbuffers")?)),
        ("glGenVertexArrays", gl!(vm, a, gen_ids(vm, a, "glGenVertexArrays")?)),
        ("glDeleteBuffers", gl!(vm, a, del_ids(vm, a, "glDeleteBuffers")?)),
        ("glDeleteTextures", gl!(vm, a, del_ids(vm, a, "glDeleteTextures")?)),
        ("glDeleteFramebuffers", gl!(vm, a, del_ids(vm, a, "glDeleteFramebuffers")?)),
        ("glDeleteRenderbuffers", gl!(vm, a, del_ids(vm, a, "glDeleteRenderbuffers")?)),
        ("glDeleteVertexArrays", gl!(vm, a, del_ids(vm, a, "glDeleteVertexArrays")?)),
        ("glBindBuffer", gl!(vm, a, { if a[0] == 0x8892 { g(vm).array_buffer = a[1] as i32 } else if a[0] == 0x8893 { g(vm).element_buffer = a[1] as i32 } gl_cmd(vm, "glBindBuffer", a, &[]) })),
        ("glBufferData", gl!(vm, a, { let bytes = if a[2] != 0 { nio_bytes(vm, a[2])? } else { vec![0; (a[1] as usize).min(64 << 20)] }; let n = (a[1] as usize).min(bytes.len()); g(vm).cmd(json!(["glBufferData", a[0], b64(&bytes[..n]), a[3]])); 0 })),
        ("glBufferSubData", gl!(vm, a, { let bytes = nio_bytes(vm, a[3])?; let n = (a[2] as usize).min(bytes.len()); g(vm).cmd(json!(["glBufferSubData", a[0], a[1], b64(&bytes[..n])])); 0 })),
        ("glBindTexture", gl!(vm, a, gl_cmd(vm, "glBindTexture", a, &[]))),
        ("glActiveTexture", gl!(vm, a, gl_cmd(vm, "glActiveTexture", a, &[]))),
        ("glTexParameteri", gl!(vm, a, gl_cmd(vm, "glTexParameteri", a, &[]))),
        ("glTexParameterf", gl!(vm, a, gl_cmd(vm, "glTexParameterf", a, &[2]))),
        ("glGenerateMipmap", gl!(vm, a, gl_cmd(vm, "glGenerateMipmap", a, &[]))),
        ("glTexImage2D", gl!(vm, a, { let bytes = if a[8] != 0 { nio_bytes(vm, a[8])? } else { vec![] }; g(vm).cmd(json!(["glTexImage2D", a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7], if a[8] != 0 { json!(b64(&bytes)) } else { Value::Null }])); 0 })),
        ("glTexSubImage2D", gl!(vm, a, { let bytes = nio_bytes(vm, a[8])?; g(vm).cmd(json!(["glTexSubImage2D", a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7], b64(&bytes)])); 0 })),
        ("glCompressedTexImage2D", gl!(vm, a, 0)),
        ("glBindFramebuffer", gl!(vm, a, gl_cmd(vm, "glBindFramebuffer", a, &[]))),
        ("glBindRenderbuffer", gl!(vm, a, gl_cmd(vm, "glBindRenderbuffer", a, &[]))),
        ("glRenderbufferStorage", gl!(vm, a, gl_cmd(vm, "glRenderbufferStorage", a, &[]))),
        ("glFramebufferTexture2D", gl!(vm, a, gl_cmd(vm, "glFramebufferTexture2D", a, &[]))),
        ("glFramebufferRenderbuffer", gl!(vm, a, gl_cmd(vm, "glFramebufferRenderbuffer", a, &[]))),
        ("glCheckFramebufferStatus", gl!(vm, a, 0x8cd5)),
        ("glBindVertexArray", gl!(vm, a, gl_cmd(vm, "glBindVertexArray", a, &[]))),
        ("glDrawArrays", gl!(vm, a, { flush_client(vm, a[1] as i32, a[2] as i32)?; gl_cmd(vm, "glDrawArrays", a, &[]) })),
        ("glDrawArraysInstanced", gl!(vm, a, { flush_client(vm, a[1] as i32, a[2] as i32)?; gl_cmd(vm, "glDrawArraysInstanced", a, &[]) })),
        ("glDrawElements", gl!(vm, a, {
            let desc = vm.name(vm.cur.2).to_string();
            if desc.contains("Ljava/nio") {
                let bytes = nio_bytes(vm, a[3])?;
                let esz = if a[2] == 0x1401 { 1 } else if a[2] == 0x1405 { 4 } else { 2 };
                let n = (a[1] as usize * esz).min(bytes.len());
                let max = match esz { 1 => bytes[..n].iter().map(|x| *x as i32).max().unwrap_or(0), 2 => bytes[..n].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]]) as i32).max().unwrap_or(0), _ => bytes[..n].chunks_exact(4).map(|c| i32::from_le_bytes([c[0], c[1], c[2], c[3]])).max().unwrap_or(0) };
                flush_client(vm, 0, max + 1)?;
                g(vm).cmd(json!(["clientElements", a[0], a[1], a[2], b64(&bytes[..n])]));
            } else {
                flush_client(vm, 0, 65536)?;
                gl_cmd(vm, "glDrawElements", a, &[]);
            }
            0
        })),
        ("glDrawElementsInstanced", gl!(vm, a, gl_cmd(vm, "glDrawElementsInstanced", a, &[]))),
        ("glReadPixels", gl!(vm, a, 0)),
        ("glIsTexture", gl!(vm, a, 1)),
        ("glIsBuffer", gl!(vm, a, 1)),
        ("glGetUniformBlockIndex", gl!(vm, a, 0)),
        ("glUniformBlockBinding", gl!(vm, a, 0)),
        ("glBindBufferBase", gl!(vm, a, gl_cmd(vm, "glBindBufferBase", a, &[]))),
        ("glMapBufferRange", gl!(vm, a, 0)),
        ("glDrawBuffers", gl!(vm, a, 0)),
        ("glReadBuffer", gl!(vm, a, 0)),
        ("glTexStorage2D", gl!(vm, a, gl_cmd(vm, "glTexStorage2D", a, &[]))),
        ("glGetActiveUniform", gl!(vm, a, 0)),
        ("glGetActiveAttrib", gl!(vm, a, 0)),
    ];
    for cls in ["Landroid/opengl/GLES20;", "Landroid/opengl/GLES30;", "Landroid/opengl/GLES31;", "Landroid/opengl/GLES32;"] {
        vm.reg(cls, &gles);
    }
    vm.reg("Landroid/opengl/GLUtils;", &[
        ("texImage2D", h!(vm, a, {
            let bmp = if a.len() == 4 { a[2] } else { a[3] };
            let (src, w0, h0) = match st(vm).bitmaps.get(&bmp).cloned() { Some(b) => (b, b_w(&st(vm).bitmaps, bmp), 0), None => return Ok(0) };
            let _ = (w0, h0);
            let op = json!({"src": src.src, "ops": src.ops, "w": src.w, "h": src.h, "crop": src.crop});
            g(vm).cmd(json!(["texBitmap", a[0], a[1], op]));
            0
        })),
        ("texSubImage2D", h!(vm, a, 0)),
        ("getInternalFormat", h!(vm, a, 0x1908)),
        ("getType", h!(vm, a, 0x1401)),
        ("getEGLErrorString", h!(vm, a, vm.intern("")? as u64)),
    ]);
    vm.reg("Landroid/opengl/Matrix;", &[
        ("setIdentityM", h!(vm, a, { set_m(vm, a[0], a[1] as usize, I)?; 0 })),
        ("multiplyMM", h!(vm, a, { let (l, r) = (get_m(vm, a[2], a[3] as usize)?, get_m(vm, a[4], a[5] as usize)?); set_m(vm, a[0], a[1] as usize, mul(l, r))?; 0 })),
        ("multiplyMV", h!(vm, a, { let m = get_m(vm, a[2], a[3] as usize)?; let v = floats(vm, a[4], a[5] as usize)?; let r = transform(m, [v[0], v[1], v[2], v[3]]); let arr = vm.arr_mut(a[0])?; for i in 0..4 { arr.set(a[1] as usize + i, r[i].to_bits() as u64); } 0 })),
        ("translateM", h!(vm, a, { let mut t = I; t[12] = f(a, 2); t[13] = f(a, 3); t[14] = f(a, 4); let m = get_m(vm, a[0], a[1] as usize)?; set_m(vm, a[0], a[1] as usize, mul(m, t))?; 0 })),
        ("scaleM", h!(vm, a, { let desc = vm.name(vm.cur.2).to_string(); let (dst, doff, src, soff, o) = if desc.starts_with("([FI[FI") { (a[0], a[1], a[2], a[3], 4) } else { (a[0], a[1], a[0], a[1], 2) }; let mut s = I; s[0] = f(a, o); s[5] = f(a, o + 1); s[10] = f(a, o + 2); let m = get_m(vm, src, soff as usize)?; set_m(vm, dst, doff as usize, mul(m, s))?; 0 })),
        ("rotateM", h!(vm, a, { let desc = vm.name(vm.cur.2).to_string(); let (dst, doff, src, soff, o) = if desc.starts_with("([FI[FI") { (a[0], a[1], a[2], a[3], 4) } else { (a[0], a[1], a[0], a[1], 2) }; let r = rotate(f(a, o), f(a, o + 1), f(a, o + 2), f(a, o + 3)); let m = get_m(vm, src, soff as usize)?; set_m(vm, dst, doff as usize, mul(m, r))?; 0 })),
        ("setRotateM", h!(vm, a, { set_m(vm, a[0], a[1] as usize, rotate(f(a, 2), f(a, 3), f(a, 4), f(a, 5)))?; 0 })),
        ("frustumM", h!(vm, a, { let (l, r, b, t, n, z) = (f(a, 2), f(a, 3), f(a, 4), f(a, 5), f(a, 6), f(a, 7)); let (w, h, d) = (r - l, t - b, z - n); set_m(vm, a[0], a[1] as usize, [2. * n / w, 0., 0., 0., 0., 2. * n / h, 0., 0., (r + l) / w, (t + b) / h, -(z + n) / d, -1., 0., 0., -2. * z * n / d, 0.])?; 0 })),
        ("orthoM", h!(vm, a, { let (l, r, b, t, n, z) = (f(a, 2), f(a, 3), f(a, 4), f(a, 5), f(a, 6), f(a, 7)); let (w, h, d) = (r - l, t - b, z - n); set_m(vm, a[0], a[1] as usize, [2. / w, 0., 0., 0., 0., 2. / h, 0., 0., 0., 0., -2. / d, 0., -(r + l) / w, -(t + b) / h, -(z + n) / d, 1.])?; 0 })),
        ("perspectiveM", h!(vm, a, { let (fovy, asp, n, z) = (f(a, 2), f(a, 3), f(a, 4), f(a, 5)); let fct = 1. / (fovy.to_radians() / 2.).tan(); let ri = 1. / (n - z); set_m(vm, a[0], a[1] as usize, [fct / asp, 0., 0., 0., 0., fct, 0., 0., 0., 0., (z + n) * ri, -1., 0., 0., 2. * z * n * ri, 0.])?; 0 })),
        ("setLookAtM", h!(vm, a, {
            let e = [f(a, 2), f(a, 3), f(a, 4)]; let c = [f(a, 5), f(a, 6), f(a, 7)]; let u = [f(a, 8), f(a, 9), f(a, 10)];
            let fw = { let v = [c[0] - e[0], c[1] - e[1], c[2] - e[2]]; let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-9); [v[0] / l, v[1] / l, v[2] / l] };
            let s = { let v = [fw[1] * u[2] - fw[2] * u[1], fw[2] * u[0] - fw[0] * u[2], fw[0] * u[1] - fw[1] * u[0]]; let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-9); [v[0] / l, v[1] / l, v[2] / l] };
            let uu = [s[1] * fw[2] - s[2] * fw[1], s[2] * fw[0] - s[0] * fw[2], s[0] * fw[1] - s[1] * fw[0]];
            let m = [s[0], uu[0], -fw[0], 0., s[1], uu[1], -fw[1], 0., s[2], uu[2], -fw[2], 0., 0., 0., 0., 1.];
            let mut t = I; t[12] = -e[0]; t[13] = -e[1]; t[14] = -e[2];
            set_m(vm, a[0], a[1] as usize, mul(m, t))?; 0
        })),
        ("invertM", h!(vm, a, { let m = get_m(vm, a[2], a[3] as usize)?; match invert(m) { Some(i) => { set_m(vm, a[0], a[1] as usize, i)?; 1 } None => 0 } })),
        ("transposeM", h!(vm, a, { let m = get_m(vm, a[2], a[3] as usize)?; let mut t = [0.; 16]; for i in 0..4 { for j in 0..4 { t[i * 4 + j] = m[j * 4 + i] } } set_m(vm, a[0], a[1] as usize, t)?; 0 })),
        ("length", h!(vm, a, (f(a, 0) * f(a, 0) + f(a, 1) * f(a, 1) + f(a, 2) * f(a, 2)).sqrt().to_bits() as u64)),
    ]);
    vm.reg("Ljavax/microedition/khronos/egl/EGL10;", &[]);
}
fn b_w(m: &HashMap<Ref, super::gfx::Bmp>, r: Ref) -> i32 {
    m.get(&r).map(|b| b.w).unwrap_or(0)
}
fn get_m(vm: &mut Vm, arr: Ref, off: usize) -> VR<Mat> {
    let v = floats(vm, arr, off)?;
    if v.len() < 16 {
        return Err(vm.throw("Ljava/lang/IllegalArgumentException;", "matrix length"));
    }
    let mut m = [0.; 16];
    m.copy_from_slice(&v[..16]);
    Ok(m)
}
fn set_m(vm: &mut Vm, arr: Ref, off: usize, m: Mat) -> VR<()> {
    let a = vm.arr_mut(arr)?;
    for (i, x) in m.iter().enumerate() {
        a.set(off + i, x.to_bits() as u64);
    }
    Ok(())
}
fn invert(m: Mat) -> Option<Mat> {
    let mut inv = [0f64; 16];
    let m: Vec<f64> = m.iter().map(|x| *x as f64).collect();
    inv[0] = m[5] * m[10] * m[15] - m[5] * m[11] * m[14] - m[9] * m[6] * m[15] + m[9] * m[7] * m[14] + m[13] * m[6] * m[11] - m[13] * m[7] * m[10];
    inv[4] = -m[4] * m[10] * m[15] + m[4] * m[11] * m[14] + m[8] * m[6] * m[15] - m[8] * m[7] * m[14] - m[12] * m[6] * m[11] + m[12] * m[7] * m[10];
    inv[8] = m[4] * m[9] * m[15] - m[4] * m[11] * m[13] - m[8] * m[5] * m[15] + m[8] * m[7] * m[13] + m[12] * m[5] * m[11] - m[12] * m[7] * m[9];
    inv[12] = -m[4] * m[9] * m[14] + m[4] * m[10] * m[13] + m[8] * m[5] * m[14] - m[8] * m[6] * m[13] - m[12] * m[5] * m[10] + m[12] * m[6] * m[9];
    inv[1] = -m[1] * m[10] * m[15] + m[1] * m[11] * m[14] + m[9] * m[2] * m[15] - m[9] * m[3] * m[14] - m[13] * m[2] * m[11] + m[13] * m[3] * m[10];
    inv[5] = m[0] * m[10] * m[15] - m[0] * m[11] * m[14] - m[8] * m[2] * m[15] + m[8] * m[3] * m[14] + m[12] * m[2] * m[11] - m[12] * m[3] * m[10];
    inv[9] = -m[0] * m[9] * m[15] + m[0] * m[11] * m[13] + m[8] * m[1] * m[15] - m[8] * m[3] * m[13] - m[12] * m[1] * m[11] + m[12] * m[3] * m[9];
    inv[13] = m[0] * m[9] * m[14] - m[0] * m[10] * m[13] - m[8] * m[1] * m[14] + m[8] * m[2] * m[13] + m[12] * m[1] * m[10] - m[12] * m[2] * m[9];
    inv[2] = m[1] * m[6] * m[15] - m[1] * m[7] * m[14] - m[5] * m[2] * m[15] + m[5] * m[3] * m[14] + m[13] * m[2] * m[7] - m[13] * m[3] * m[6];
    inv[6] = -m[0] * m[6] * m[15] + m[0] * m[7] * m[14] + m[4] * m[2] * m[15] - m[4] * m[3] * m[14] - m[12] * m[2] * m[7] + m[12] * m[3] * m[6];
    inv[10] = m[0] * m[5] * m[15] - m[0] * m[7] * m[13] - m[4] * m[1] * m[15] + m[4] * m[3] * m[13] + m[12] * m[1] * m[7] - m[12] * m[3] * m[5];
    inv[14] = -m[0] * m[5] * m[14] + m[0] * m[6] * m[13] + m[4] * m[1] * m[14] - m[4] * m[2] * m[13] - m[12] * m[1] * m[6] + m[12] * m[2] * m[5];
    inv[3] = -m[1] * m[6] * m[11] + m[1] * m[7] * m[10] + m[5] * m[2] * m[11] - m[5] * m[3] * m[10] - m[9] * m[2] * m[7] + m[9] * m[3] * m[6];
    inv[7] = m[0] * m[6] * m[11] - m[0] * m[7] * m[10] - m[4] * m[2] * m[11] + m[4] * m[3] * m[10] + m[8] * m[2] * m[7] - m[8] * m[3] * m[6];
    inv[11] = -m[0] * m[5] * m[11] + m[0] * m[7] * m[9] + m[4] * m[1] * m[11] - m[4] * m[3] * m[9] - m[8] * m[1] * m[7] + m[8] * m[3] * m[5];
    inv[15] = m[0] * m[5] * m[10] - m[0] * m[6] * m[9] - m[4] * m[1] * m[10] + m[4] * m[2] * m[9] + m[8] * m[1] * m[6] - m[8] * m[2] * m[5];
    let det = m[0] * inv[0] + m[1] * inv[4] + m[2] * inv[8] + m[3] * inv[12];
    if det.abs() < 1e-12 {
        return None;
    }
    let mut o = [0f32; 16];
    for i in 0..16 {
        o[i] = (inv[i] / det) as f32
    }
    Some(o)
}
fn view_as(vm: &mut Vm, r: Ref, kind: u8) -> VR<Ref> {
    let (store, base, pos, lim, cap, le, k0, e0) = {
        let b = nio(vm, r)?;
        (b.store.clone(), b.base, b.pos, b.lim, b.cap, b.le, b.kind, b.elem)
    };
    let kind = if kind == 0 { k0 } else { kind };
    let e = elem_of(kind);
    let (nb, ncap, npos, nlim) = if kind == k0 { (base, cap, pos, lim) } else { (base + pos * e0, (lim - pos) * e0 / e, 0, (lim - pos) * e0 / e) };
    vm.new_host(kind_cls(kind), Box::new(Nio { store, base: nb, cap: ncap, pos: npos, lim: nlim, mark: 0, elem: e, kind, le }))
}
fn get_arr(vm: &mut Vm, r: Ref, arr: Ref, off: usize, len: Option<usize>) -> VR<()> {
    let n = len.unwrap_or(vm.arr(arr)?.len().saturating_sub(off));
    let vals: Vec<u64> = {
        let b = nio(vm, r)?;
        if b.pos + n > b.lim {
            return Err(vm.throw("Ljava/nio/BufferUnderflowException;", ""));
        }
        let v = (b.pos..b.pos + n).map(|i| rd(b, i)).collect();
        b.pos += n;
        v
    };
    let a = vm.arr_mut(arr)?;
    for (i, v) in vals.into_iter().enumerate() {
        a.set(off + i, v);
    }
    Ok(())
}
fn gen_ids(vm: &mut Vm, a: &[u32], name: &str) -> VR<u64> {
    let desc = vm.name(vm.cur.2).to_string();
    let n = a[0] as usize;
    let mut ids = vec![];
    for _ in 0..n.min(4096) {
        ids.push(g(vm).id())
    }
    g(vm).cmd(json!([name, ids]));
    if desc.contains("[I") {
        let off = a[2] as usize;
        let arr = vm.arr_mut(a[1])?;
        for (i, id) in ids.iter().enumerate() {
            arr.set(off + i, *id as u32 as u64);
        }
    } else {
        let b = nio(vm, a[1])?;
        let p = b.pos;
        for (i, id) in ids.iter().enumerate() {
            wr(b, p + i, *id as u32 as u64);
        }
    }
    Ok(0)
}
fn del_ids(vm: &mut Vm, a: &[u32], name: &str) -> VR<u64> {
    let desc = vm.name(vm.cur.2).to_string();
    let ids: Vec<i32> = if desc.contains("[I") { ints(vm, a[1], a[2] as usize)?.into_iter().take(a[0] as usize).collect() } else { ints(vm, a[1], 0)?.into_iter().take(a[0] as usize).collect() };
    g(vm).cmd(json!([name, ids]));
    Ok(0)
}
fn gl10_draw(vm: &mut Vm, mode: u32, idx: Vec<usize>) -> VR<()> {
    let order: Vec<usize> = match mode {
        4 => idx.clone(),
        5 => idx.windows(3).enumerate().flat_map(|(i, w)| if i % 2 == 0 { [w[0], w[1], w[2]] } else { [w[1], w[0], w[2]] }).collect(),
        6 => idx.windows(2).skip(1).flat_map(|w| [idx[0], w[0], w[1]]).collect(),
        _ => return Ok(()),
    };
    let (vbuf, dim, stride) = g(vm).vertex;
    if vbuf == 0 {
        return Ok(());
    }
    let verts = floats(vm, vbuf, 0)?;
    let cols = match g(vm).colors {
        Some((c, s)) => Some((floats(vm, c, 0)?, s)),
        None => None,
    };
    let gl = g(vm);
    gl.gl10_used = true;
    let m = mul(gl.mat[1], gl.mat[0]);
    if gl.tris.len() + order.len() > 300_000 {
        return Ok(());
    }
    for k in order {
        let p = k * stride;
        let Some(src) = verts.get(p..p + dim) else { continue };
        let mut v4 = [0., 0., 0., 1.];
        v4[..dim].copy_from_slice(src);
        let [x, y, z, w] = transform(m, v4);
        let c = match &cols {
            Some((cv, s)) => cv.get(k * s..k * s + 4).map(|c| [c[0], c[1], c[2], c[3]]).unwrap_or(gl.color),
            None => gl.color,
        };
        gl.tris.push([x, y, z, w, c[0], c[1], c[2], c[3]]);
    }
    Ok(())
}
fn gl_handle(vm: &mut Vm) -> VR<Ref> {
    if g(vm).handle == 0 {
        let h = vm.alloc("Ljavax/microedition/khronos/opengles/GL10;")?;
        g(vm).handle = h;
    }
    Ok(g(vm).handle)
}
/// Drive the GLSurfaceView renderer for one frame once the view has a size.
pub fn frame(vm: &mut Vm) -> VR<()> {
    let (view, renderer) = (g(vm).view, g(vm).renderer);
    if view == 0 || renderer == 0 {
        return Ok(());
    }
    let (w, h) = vget(vm, view).map(|x| (x.rect[2] as i32, x.rect[3] as i32)).unwrap_or((0, 0));
    if w <= 0 || h <= 0 {
        return Ok(());
    }
    let handle = gl_handle(vm)?;
    if g(vm).created == (0, 0) {
        let ver = g(vm).version.max(2);
        g(vm).cmds.push(json!(["reset", ver]));
        guard(vm, |vm| vm.vcall(renderer, "onSurfaceCreated", "(Ljavax/microedition/khronos/opengles/GL10;Ljavax/microedition/khronos/egl/EGLConfig;)V", &[handle, 0]))?;
    }
    if g(vm).created != (w, h) {
        g(vm).created = (w, h);
        guard(vm, |vm| vm.vcall(renderer, "onSurfaceChanged", "(Ljavax/microedition/khronos/opengles/GL10;II)V", &[handle, w as u32, h as u32]))?;
        g(vm).requested = true;
    }
    if !(g(vm).continuous || g(vm).requested) {
        return Ok(());
    }
    g(vm).requested = false;
    guard(vm, |vm| vm.vcall(renderer, "onDrawFrame", "(Ljavax/microedition/khronos/opengles/GL10;)V", &[handle]))?;
    let gl = g(vm);
    let mut cmds = std::mem::take(&mut gl.cmds);
    if gl.gl10_used {
        let tris: Vec<Value> = std::mem::take(&mut gl.tris).into_iter().map(|t| json!(t.map(|x| if x.is_finite() { x } else { 0. }))).collect();
        cmds.push(json!(["mesh", gl.clear, tris, gl.depth]));
    }
    gl.out.push(json!({"view": view, "cmds": cmds}));
    if gl.out.len() > 2 {
        // the player only needs setup commands and the latest frame
        let keep_setup: Vec<Value> = gl.out.drain(..gl.out.len() - 1).collect();
        let mut merged = vec![];
        for f in keep_setup {
            if let Some(c) = f.get("cmds").and_then(|c| c.as_array()) {
                merged.extend(c.iter().filter(|x| !matches!(x[0].as_str(), Some("glDrawArrays" | "glDrawElements" | "clientElements" | "mesh" | "glClear" | "clientAttrib" | "glDrawArraysInstanced"))).cloned());
            }
        }
        let last = gl.out.pop().unwrap();
        let mut c = merged;
        c.extend(last["cmds"].as_array().cloned().unwrap_or_default());
        gl.out.push(json!({"view": view, "cmds": c}));
    }
    st(vm).frame = g(vm).continuous || st(vm).frame;
    st(vm).frame_count += 1;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn attribute_locations() {
        let v = attrib_names("uniform mat4 m;\nattribute vec4 aPos;\nattribute vec2 aTex;\nvoid main(){gl_Position=m*aPos;}");
        assert_eq!(v.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["aPos", "aTex"]);
        let v = attrib_names("#version 300 es\nlayout(location = 2) in vec3 pos;\nin vec2 uv;\nout vec2 v;");
        assert_eq!(v[0], ("pos".to_string(), Some(2)));
        assert_eq!(v[1].0, "uv");
    }
    #[test]
    fn matrix_inverse() {
        let mut m = I;
        m[12] = 3.;
        m[0] = 2.;
        let i = invert(m).unwrap();
        let p = mul(m, i);
        for k in 0..16 {
            assert!((p[k] - I[k]).abs() < 1e-5)
        }
    }
}
