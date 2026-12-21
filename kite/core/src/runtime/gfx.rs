//! android.graphics: Canvas, Paint, Path, Rect, Matrix, Bitmap and Drawable.
//! Drawing becomes a list of JSON operations the player replays on a 2D canvas.
use super::droid::*;
use super::jlib::*;
use super::vm::{Arr, Native, Ref, Vm, VR};
use serde_json::{json, Value};

pub struct CanvasD {
    pub ops: Vec<Value>,
    pub target: Ref,
    pub bitmap: bool,
    pub w: f32,
    pub h: f32,
    pub depth: i32,
}
crate::host_data!(CanvasD, s, o, { o.push(s.target) });
#[derive(Clone)]
pub struct PaintD {
    pub color: u32,
    pub style: u8,
    pub width: f32,
    pub size: f32,
    pub align: u8,
    pub bold: bool,
    pub shader: Option<Value>,
    pub cap: u8,
    pub join: u8,
    pub font: String,
    pub filter: Option<u32>,
    pub shadow: Option<Value>,
    pub alpha_mod: Option<u8>,
    pub xfer: u8,
    pub dash: Option<Value>,
    pub skew: f32,
    pub scale_x: f32,
    pub under: bool,
}
crate::host_data!(PaintD);
impl Default for PaintD {
    fn default() -> Self {
        PaintD { color: 0xff000000, style: 0, width: 0., size: 12., align: 0, bold: false, shader: None, cap: 0, join: 0, font: String::new(), filter: None, shadow: None, alpha_mod: None, xfer: 0, dash: None, skew: 0., scale_x: 1., under: false }
    }
}
pub struct PathD {
    pub cmds: Vec<Value>,
    pub last: (f32, f32),
    pub fill_even: bool,
}
crate::host_data!(PathD);
#[derive(Clone)]
pub struct Bmp {
    pub w: i32,
    pub h: i32,
    pub src: Option<String>,
    pub crop: Option<[f32; 4]>,
    pub ops: Vec<Value>,
    pub ver: u64,
    pub sent: u64,
    pub pixels: Option<Vec<u32>>,
    pub data: Option<Vec<u8>>,
}
pub struct BmpRef;
crate::host_data!(BmpRef);
pub struct DrawD {
    pub src: Option<String>,
    pub color: Option<u32>,
    pub bounds: [f32; 4],
    pub w: i32,
    pub h: i32,
    pub bmp: Ref,
    pub alpha: u8,
    pub radius: f32,
}
crate::host_data!(DrawD, s, o, { o.push(s.bmp) });

fn f(a: &[u32], i: usize) -> f32 {
    f32::from_bits(a[i])
}
fn fc(x: f32) -> f32 {
    if x.is_finite() { x.clamp(-1e6, 1e6) } else { 0. }
}
pub fn paint_json(vm: &mut Vm, p: Ref) -> Value {
    let d = vm.host::<PaintD>(p).cloned().unwrap_or_default();
    let mut o = serde_json::Map::new();
    let mut color = d.color;
    if let Some(a) = d.alpha_mod {
        color = (color & 0xffffff) | ((a as u32) << 24)
    }
    o.insert("c".into(), json!(css(color)));
    if d.style != 0 {
        o.insert("s".into(), json!(d.style));
    }
    if d.width != 0. {
        o.insert("w".into(), json!(d.width));
    }
    o.insert("t".into(), json!(d.size));
    if d.align != 0 {
        o.insert("a".into(), json!(d.align));
    }
    if d.bold {
        o.insert("b".into(), json!(1));
    }
    if let Some(s) = d.shader {
        o.insert("sh".into(), s);
    }
    if d.cap != 0 {
        o.insert("cap".into(), json!(d.cap));
    }
    if d.join != 0 {
        o.insert("j".into(), json!(d.join));
    }
    if !d.font.is_empty() {
        o.insert("f".into(), json!(d.font));
    }
    if let Some(c) = d.filter {
        o.insert("cf".into(), json!(css(c)));
    }
    if let Some(s) = d.shadow {
        o.insert("sd".into(), s);
    }
    if d.xfer != 0 {
        o.insert("x".into(), json!(d.xfer));
    }
    if let Some(dash) = d.dash {
        o.insert("dash".into(), dash);
    }
    if d.under {
        o.insert("u".into(), json!(1));
    }
    Value::Object(o)
}
fn pd(vm: &mut Vm, p: Ref) -> VR<&mut PaintD> {
    if vm.host::<PaintD>(p).is_none() {
        let c = vm.cls_of(p).ok_or_else(|| vm.npe("Paint"))?;
        let _ = c;
        vm.om(p)?.n = Native::Host(Box::new(PaintD::default()));
    }
    Ok(vm.host_mut::<PaintD>(p).unwrap())
}
pub fn paint_set_size(vm: &mut Vm, p: Ref, s: f32) {
    if let Ok(d) = pd(vm, p) {
        d.size = s
    }
}
fn path(vm: &mut Vm, p: Ref) -> VR<&mut PathD> {
    if vm.host::<PathD>(p).is_none() {
        vm.om(p)?.n = Native::Host(Box::new(PathD { cmds: vec![], last: (0., 0.), fill_even: false }));
    }
    Ok(vm.host_mut::<PathD>(p).unwrap())
}
fn cv(vm: &mut Vm, c: Ref) -> VR<&mut CanvasD> {
    if vm.host::<CanvasD>(c).is_none() {
        vm.om(c)?.n = Native::Host(Box::new(CanvasD { ops: vec![], target: 0, bitmap: false, w: 0., h: 0., depth: 0 }));
    }
    Ok(vm.host_mut::<CanvasD>(c).unwrap())
}
fn op(vm: &mut Vm, c: Ref, v: Value) -> VR<()> {
    let d = cv(vm, c)?;
    if d.ops.len() >= 60000 {
        return Ok(());
    }
    d.ops.push(v);
    if d.bitmap {
        let t = d.target;
        let o = d.ops.last().cloned();
        if let Some(b) = st(vm).bitmaps.get_mut(&t) {
            if let Some(o) = o {
                if b.ops.len() < 200000 {
                    b.ops.push(o)
                }
            }
            b.ver += 1;
        }
        if let Some(d) = vm.host_mut::<CanvasD>(c) {
            d.ops.clear()
        }
    }
    vm.fuel = vm.fuel.saturating_sub(20);
    Ok(())
}
pub fn canvas_for(vm: &mut Vm, view: Ref) -> VR<Ref> {
    let (w, h) = vget(vm, view).map(|x| (x.rect[2], x.rect[3])).unwrap_or((0., 0.));
    let (w, h) = if w <= 0. { (st(vm).w as f32, st(vm).h as f32) } else { (w, h) };
    vm.new_host("Landroid/graphics/Canvas;", Box::new(CanvasD { ops: vec![], target: view, bitmap: false, w, h, depth: 0 }))
}
pub fn take_ops(vm: &mut Vm, c: Ref) -> Vec<Value> {
    vm.host_mut::<CanvasD>(c).map(|d| std::mem::take(&mut d.ops)).unwrap_or_default()
}
fn rectf(vm: &mut Vm, r: Ref) -> [f32; 4] {
    let cls = vm.class_name_of(r);
    let g = |vm: &mut Vm, k: &str| vm.xget(r, k);
    if cls.ends_with("RectF;") {
        ["left", "top", "right", "bottom"].map(|k| f32::from_bits(g(vm, k) as u32))
    } else {
        ["left", "top", "right", "bottom"].map(|k| g(vm, k) as u32 as i32 as f32)
    }
}
pub fn set_rect(vm: &mut Vm, r: Ref, l: f32, t: f32, rr: f32, b: f32) {
    let float = vm.class_name_of(r).ends_with("RectF;");
    for (k, v) in [("left", l), ("top", t), ("right", rr), ("bottom", b)] {
        vm.xset(r, k, if float { v.to_bits() as u64 } else { v as i32 as u32 as u64 });
    }
}
fn new_rect(vm: &mut Vm, float: bool, r: [f32; 4]) -> VR<Ref> {
    let o = vm.alloc(if float { "Landroid/graphics/RectF;" } else { "Landroid/graphics/Rect;" })?;
    set_rect(vm, o, r[0], r[1], r[2], r[3]);
    Ok(o)
}
fn img_dims(b: &[u8]) -> Option<(i32, i32)> {
    if b.len() > 24 && &b[..8] == b"\x89PNG\r\n\x1a\n" {
        return Some((u32::from_be_bytes(b[16..20].try_into().ok()?) as i32, u32::from_be_bytes(b[20..24].try_into().ok()?) as i32));
    }
    if b.len() > 30 && &b[..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        match &b[12..16] {
            b"VP8 " => return Some(((u16::from_le_bytes([b[26], b[27]]) & 0x3fff) as i32, (u16::from_le_bytes([b[28], b[29]]) & 0x3fff) as i32)),
            b"VP8L" => {
                let v = u32::from_le_bytes(b[21..25].try_into().ok()?);
                return Some(((v & 0x3fff) as i32 + 1, ((v >> 14) & 0x3fff) as i32 + 1));
            }
            b"VP8X" => return Some(((b[24] as i32 | (b[25] as i32) << 8 | (b[26] as i32) << 16) + 1, (b[27] as i32 | (b[28] as i32) << 8 | (b[29] as i32) << 16) + 1)),
            _ => return None,
        }
    }
    if b.len() > 4 && b[0] == 0xff && b[1] == 0xd8 {
        let mut i = 2;
        while i + 9 < b.len() {
            if b[i] != 0xff {
                i += 1;
                continue;
            }
            let m = b[i + 1];
            let len = u16::from_be_bytes([b[i + 2], b[i + 3]]) as usize;
            if (0xc0..=0xcf).contains(&m) && m != 0xc4 && m != 0xc8 && m != 0xcc {
                return Some((u16::from_be_bytes([b[i + 7], b[i + 8]]) as i32, u16::from_be_bytes([b[i + 5], b[i + 6]]) as i32));
            }
            i += 2 + len;
        }
    }
    if b.len() > 10 && &b[..3] == b"GIF" {
        return Some((u16::from_le_bytes([b[6], b[7]]) as i32, u16::from_le_bytes([b[8], b[9]]) as i32));
    }
    None
}
pub fn new_bitmap(vm: &mut Vm, b: Bmp) -> VR<Ref> {
    let r = vm.new_host("Landroid/graphics/Bitmap;", Box::new(BmpRef))?;
    st(vm).bitmaps.insert(r, b);
    Ok(r)
}
pub fn bitmap_from_res(vm: &mut Vm, id: u32) -> VR<Ref> {
    let Some(path) = res_value(vm, id) else { return Ok(0) };
    if path.ends_with(".xml") {
        let (c, img, _) = super::views::drawable_css(vm, &path);
        let (w, h) = (64, 64);
        let mut ops = vec![];
        if let Some(c) = c {
            ops.push(json!(["color", css(c)]))
        }
        return new_bitmap(vm, Bmp { w, h, src: img, crop: None, ops, ver: 1, sent: 0, pixels: None, data: None });
    }
    let bytes = zip_entry(vm, &path, 32 << 20).unwrap_or_default();
    let (w, h) = img_dims(&bytes).unwrap_or((1, 1));
    new_bitmap(vm, Bmp { w, h, src: Some(format!("/res/{path}")), crop: None, ops: vec![], ver: 0, sent: 0, pixels: None, data: None })
}
pub fn bitmap_from_bytes(vm: &mut Vm, bytes: Vec<u8>) -> VR<Ref> {
    let Some((w, h)) = img_dims(&bytes) else { return Ok(0) };
    let r = new_bitmap(vm, Bmp { w, h, src: None, crop: None, ops: vec![], ver: 0, sent: 0, pixels: None, data: None })?;
    if let Some(b) = st(vm).bitmaps.get_mut(&r) {
        b.src = Some(format!("/bmp/{r}"));
        b.data = Some(bytes);
    }
    Ok(r)
}
fn bmp(vm: &mut Vm, r: Ref) -> VR<Bmp> {
    st(vm).bitmaps.get(&r).cloned().ok_or_else(|| vm.npe("Bitmap"))
}
/// Reference used in draw operations; includes the bitmap's own drawing when it changed.
pub fn bitmap_src(vm: &mut Vm, r: Ref) -> VR<String> {
    let b = bmp(vm, r)?;
    Ok(match (&b.src, b.ops.is_empty()) {
        (Some(s), true) => s.clone(),
        _ => format!("bmp:{r}"),
    })
}
fn bitmap_op(vm: &mut Vm, r: Ref) -> VR<Value> {
    let b = bmp(vm, r)?;
    let src = bitmap_src(vm, r)?;
    let mut o = json!({"src": src, "w": b.w, "h": b.h});
    if let Some(c) = b.crop {
        o["crop"] = json!(c);
    }
    if !b.ops.is_empty() {
        o["ver"] = json!(b.ver);
        if b.sent != b.ver {
            o["ops"] = Value::Array(b.ops.clone());
            if let Some(src_img) = &b.src {
                o["base"] = json!(src_img);
            }
            if let Some(x) = st(vm).bitmaps.get_mut(&r) {
                x.sent = x.ver
            }
        }
    }
    Ok(o)
}
pub fn drawable(vm: &mut Vm, id: u32) -> VR<Ref> {
    let val = res_value(vm, id).unwrap_or_default();
    let (color, img, radius) = super::views::drawable_css(vm, &val);
    let (w, h) = if val.starts_with("res/") && !val.ends_with(".xml") {
        let bytes = zip_entry(vm, &val, 32 << 20).unwrap_or_default();
        img_dims(&bytes).unwrap_or((-1, -1))
    } else {
        (-1, -1)
    };
    let first = if val.starts_with("res/") && val.ends_with(".xml") {
        zip_entry(vm, &val, 4 << 20).and_then(|b| super::resources::xml(&b).ok()).and_then(|t| t.into_iter().next())
    } else {
        None
    };
    let root = first.as_ref().map(|t| t.1.clone());
    // <bitmap android:src> and <nine-patch> wrappers report the size of the image they point at.
    let (w, h) = match &first {
        Some((_, tag, at)) if (tag == "bitmap" || tag == "nine-patch") && w < 0 => {
            let src = at.get("src").map(|s| super::resources::resolve(&st(vm).table, s)).unwrap_or_default();
            if src.starts_with("res/") && !src.ends_with(".xml") {
                let bytes = zip_entry(vm, &src, 32 << 20).unwrap_or_default();
                img_dims(&bytes).unwrap_or((w, h))
            } else {
                (w, h)
            }
        }
        _ => (w, h),
    };
    let cls = match root.as_deref() {
        Some("vector") => "Landroid/graphics/drawable/VectorDrawable;",
        Some("animated-vector") => "Landroid/graphics/drawable/AnimatedVectorDrawable;",
        _ if color.is_some() && img.is_none() => "Landroid/graphics/drawable/ColorDrawable;",
        _ => "Landroid/graphics/drawable/BitmapDrawable;",
    };
    vm.new_host(cls, Box::new(DrawD { src: img, color, bounds: [0.; 4], w, h, bmp: 0, alpha: 255, radius }))
}
pub fn drawable_src(vm: &mut Vm, d: Ref) -> Option<String> {
    if d == 0 {
        return None;
    }
    let (src, color, b) = vm.host::<DrawD>(d).map(|x| (x.src.clone(), x.color, x.bmp))?;
    if b != 0 {
        return bitmap_src(vm, b).ok();
    }
    src.or(color.map(|c| format!("color:{}", css(c))))
}
pub fn apply_drawable_bg(vm: &mut Vm, view: Ref, d: Ref) -> VR<()> {
    let info = vm.host::<DrawD>(d).map(|x| (x.src.clone(), x.color, x.radius));
    let gradient = vm.xget(d, "gcolor");
    let x = v(vm, view)?;
    match info {
        Some((src, color, r)) => {
            x.bg = color;
            x.bgimg = src;
            x.radius = r;
        }
        None => {
            x.bg = if gradient != 0 { Some(gradient as u32) } else { None };
            x.bgimg = None;
        }
    }
    Ok(())
}
fn dd(vm: &mut Vm, d: Ref) -> VR<&mut DrawD> {
    if vm.host::<DrawD>(d).is_none() {
        vm.om(d)?.n = Native::Host(Box::new(DrawD { src: None, color: None, bounds: [0.; 4], w: -1, h: -1, bmp: 0, alpha: 255, radius: 0. }));
    }
    Ok(vm.host_mut::<DrawD>(d).unwrap())
}
fn pts(vm: &mut Vm, arr: Ref, off: usize, n: usize) -> VR<Vec<f32>> {
    let a = vm.arr(arr)?;
    let len = a.len();
    let end = if n == usize::MAX { len } else { (off + n).min(len) };
    Ok((off..end).map(|i| fc(f32::from_bits(a.get(i).unwrap_or(0) as u32))).collect())
}
fn matrix_vals(vm: &mut Vm, m: Ref) -> [f32; 9] {
    let mut out = [1., 0., 0., 0., 1., 0., 0., 0., 1.];
    let r = vm.xget(m, "v") as Ref;
    if r != 0 {
        if let Ok(Arr::I32(v)) = vm.arr(r) {
            for (i, x) in v.iter().take(9).enumerate() {
                out[i] = f32::from_bits(*x as u32)
            }
        }
    }
    out
}
fn set_matrix(vm: &mut Vm, m: Ref, v: [f32; 9]) -> VR<()> {
    let r = vm.xget(m, "v") as Ref;
    let r = if r == 0 {
        let n = vm.new_array("[F", 9)?;
        vm.xset(m, "v", n as u64);
        n
    } else {
        r
    };
    let a = vm.arr_mut(r)?;
    for (i, x) in v.iter().enumerate() {
        a.set(i, x.to_bits() as u64);
    }
    Ok(())
}
fn mmul(a: [f32; 9], b: [f32; 9]) -> [f32; 9] {
    let mut o = [0.; 9];
    for i in 0..3 {
        for j in 0..3 {
            o[i * 3 + j] = (0..3).map(|k| a[i * 3 + k] * b[k * 3 + j]).sum();
        }
    }
    o
}
fn rot(deg: f32, px: f32, py: f32) -> [f32; 9] {
    let (s, c) = deg.to_radians().sin_cos();
    [c, -s, px - c * px + s * py, s, c, py - s * px - c * py, 0., 0., 1.]
}
fn path_bounds(cmds: &[Value]) -> [f32; 4] {
    let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for c in cmds {
        if let Some(a) = c.as_array() {
            let nums: Vec<f32> = a.iter().skip(1).filter_map(|x| x.as_f64()).map(|x| x as f32).collect();
            for p in nums.chunks(2) {
                if p.len() == 2 {
                    b[0] = b[0].min(p[0]);
                    b[1] = b[1].min(p[1]);
                    b[2] = b[2].max(p[0]);
                    b[3] = b[3].max(p[1]);
                }
            }
        }
    }
    if b[0] > b[2] {
        [0.; 4]
    } else {
        b
    }
}
fn shader_json(vm: &mut Vm, s: Ref) -> Option<Value> {
    if s == 0 {
        return None;
    }
    let k = vm.xget(s, "kind");
    let colors = vm.xget(s, "colors") as Ref;
    let positions = vm.xget(s, "pos") as Ref;
    let cols: Vec<String> = if colors != 0 { match vm.arr(colors) { Ok(Arr::I32(v)) => v.iter().map(|c| css(*c as u32)).collect(), _ => vec![] } } else { vec![css(vm.xget(s, "c0") as u32), css(vm.xget(s, "c1") as u32)] };
    let pos: Vec<f32> = if positions != 0 { match vm.arr(positions) { Ok(Arr::I32(v)) => v.iter().map(|c| f32::from_bits(*c as u32)).collect(), _ => vec![] } } else { vec![] };
    let g = |k: &str| f32::from_bits(vm.xget(s, k) as u32);
    Some(match k {
        1 => json!({"k": "lin", "p": [g("x0"), g("y0"), g("x1"), g("y1")], "c": cols, "o": pos}),
        2 => json!({"k": "rad", "p": [g("x0"), g("y0"), g("r")], "c": cols, "o": pos}),
        3 => {
            let b = vm.xget(s, "bmp") as Ref;
            let src = if b != 0 { bitmap_src(vm, b).ok() } else { None };
            json!({"k": "bmp", "src": src})
        }
        _ => json!({"k": "sweep", "p": [g("x0"), g("y0")], "c": cols, "o": pos}),
    })
}

pub fn register(vm: &mut Vm) {
    vm.reg("Landroid/graphics/Canvas;", &[
        ("<init>()", h!(vm, a, { cv(vm, a[0])?; 0 })),
        ("<init>(Landroid/graphics/Bitmap;)", h!(vm, a, { let b = bmp(vm, a[1])?; vm.om(a[0])?.n = Native::Host(Box::new(CanvasD { ops: vec![], target: a[1], bitmap: true, w: b.w as f32, h: b.h as f32, depth: 0 })); 0 })),
        ("setBitmap", h!(vm, a, { let b = bmp(vm, a[1])?; vm.om(a[0])?.n = Native::Host(Box::new(CanvasD { ops: vec![], target: a[1], bitmap: true, w: b.w as f32, h: b.h as f32, depth: 0 })); 0 })),
        ("getWidth", h!(vm, a, cv(vm, a[0])?.w as i32 as u32 as u64)),
        ("getHeight", h!(vm, a, cv(vm, a[0])?.h as i32 as u32 as u64)),
        ("getDensity", h!(vm, a, 160)),
        ("setDensity", h!(vm, a, 0)),
        ("isHardwareAccelerated", h!(vm, a, 0)),
        ("getMaximumBitmapWidth", h!(vm, a, 8192)),
        ("getMaximumBitmapHeight", h!(vm, a, 8192)),
        ("save()", h!(vm, a, { op(vm, a[0], json!(["save"]))?; let d = cv(vm, a[0])?; d.depth += 1; d.depth as u64 })),
        ("save(I)", h!(vm, a, { op(vm, a[0], json!(["save"]))?; let d = cv(vm, a[0])?; d.depth += 1; d.depth as u64 })),
        ("saveLayer", h!(vm, a, { op(vm, a[0], json!(["save"]))?; let d = cv(vm, a[0])?; d.depth += 1; d.depth as u64 })),
        ("saveLayerAlpha", h!(vm, a, { let al = *a.get(a.len().saturating_sub(if vm.name(vm.cur.2).ends_with("II)I") { 2 } else { 1 })).unwrap_or(&255); op(vm, a[0], json!(["save"]))?; op(vm, a[0], json!(["alpha", (al & 255) as f32 / 255.]))?; let d = cv(vm, a[0])?; d.depth += 1; d.depth as u64 })),
        ("restore", h!(vm, a, { if cv(vm, a[0])?.depth > 0 { op(vm, a[0], json!(["restore"]))?; cv(vm, a[0])?.depth -= 1; } 0 })),
        ("restoreToCount", h!(vm, a, { while cv(vm, a[0])?.depth >= a[1] as i32 && cv(vm, a[0])?.depth > 0 { op(vm, a[0], json!(["restore"]))?; cv(vm, a[0])?.depth -= 1; } 0 })),
        ("getSaveCount", h!(vm, a, (cv(vm, a[0])?.depth + 1) as u64)),
        ("translate", h!(vm, a, { op(vm, a[0], json!(["tr", fc(f(a, 1)), fc(f(a, 2))]))?; 0 })),
        ("scale(FF)", h!(vm, a, { op(vm, a[0], json!(["sc", fc(f(a, 1)), fc(f(a, 2)), 0, 0]))?; 0 })),
        ("scale(FFFF)", h!(vm, a, { op(vm, a[0], json!(["sc", fc(f(a, 1)), fc(f(a, 2)), fc(f(a, 3)), fc(f(a, 4))]))?; 0 })),
        ("rotate(F)", h!(vm, a, { op(vm, a[0], json!(["rot", fc(f(a, 1)), 0, 0]))?; 0 })),
        ("rotate(FFF)", h!(vm, a, { op(vm, a[0], json!(["rot", fc(f(a, 1)), fc(f(a, 2)), fc(f(a, 3))]))?; 0 })),
        ("skew", h!(vm, a, { op(vm, a[0], json!(["mat", 1, f(a, 2), f(a, 1), 1, 0, 0]))?; 0 })),
        ("concat", h!(vm, a, { let m = matrix_vals(vm, a[1]); op(vm, a[0], json!(["mat", m[0], m[3], m[1], m[4], m[2], m[5]]))?; 0 })),
        ("setMatrix", h!(vm, a, { let m = if a[1] == 0 { [1., 0., 0., 0., 1., 0., 0., 0., 1.] } else { matrix_vals(vm, a[1]) }; op(vm, a[0], json!(["setmat", m[0], m[3], m[1], m[4], m[2], m[5]]))?; 0 })),
        ("getMatrix", h!(vm, a, vm.alloc("Landroid/graphics/Matrix;")? as u64)),
        ("clipRect(FFFF)", h!(vm, a, { op(vm, a[0], json!(["clip", f(a, 1), f(a, 2), f(a, 3), f(a, 4)]))?; 1 })),
        ("clipRect(IIII)", h!(vm, a, { op(vm, a[0], json!(["clip", a[1] as i32, a[2] as i32, a[3] as i32, a[4] as i32]))?; 1 })),
        ("clipRect(Landroid/graphics/Rect;)", h!(vm, a, { let r = rectf(vm, a[1]); op(vm, a[0], json!(["clip", r[0], r[1], r[2], r[3]]))?; 1 })),
        ("clipRect(Landroid/graphics/RectF;)", h!(vm, a, { let r = rectf(vm, a[1]); op(vm, a[0], json!(["clip", r[0], r[1], r[2], r[3]]))?; 1 })),
        ("clipRect", h!(vm, a, 1)),
        ("clipPath", h!(vm, a, { let c = path(vm, a[1])?.cmds.clone(); op(vm, a[0], json!(["clipp", c]))?; 1 })),
        ("clipOutRect", h!(vm, a, 1)),
        ("getClipBounds()", h!(vm, a, { let (w, h) = { let d = cv(vm, a[0])?; (d.w, d.h) }; new_rect(vm, false, [0., 0., w, h])? as u64 })),
        ("getClipBounds(Landroid/graphics/Rect;)", h!(vm, a, { let (w, h) = { let d = cv(vm, a[0])?; (d.w, d.h) }; set_rect(vm, a[1], 0., 0., w, h); 1 })),
        ("quickReject", h!(vm, a, 0)),
        ("drawColor(I)", h!(vm, a, { op(vm, a[0], json!(["color", css(a[1])]))?; 0 })),
        ("drawColor(ILandroid/graphics/PorterDuff$Mode;)", h!(vm, a, { let mode = vm.st(vm.xget(a[2], "name") as Ref); op(vm, a[0], json!(["color", css(a[1]), mode]))?; 0 })),
        ("drawARGB", h!(vm, a, { op(vm, a[0], json!(["color", css((a[1] << 24) | ((a[2] & 255) << 16) | ((a[3] & 255) << 8) | (a[4] & 255))]))?; 0 })),
        ("drawRGB", h!(vm, a, { op(vm, a[0], json!(["color", css(0xff000000 | ((a[1] & 255) << 16) | ((a[2] & 255) << 8) | (a[3] & 255))]))?; 0 })),
        ("drawPaint", h!(vm, a, { let p = paint_json(vm, a[1]); op(vm, a[0], json!(["paint", p]))?; 0 })),
        ("drawRect(FFFFLandroid/graphics/Paint;)", h!(vm, a, { let p = paint_json(vm, a[5]); op(vm, a[0], json!(["rect", fc(f(a, 1)), fc(f(a, 2)), fc(f(a, 3)), fc(f(a, 4)), p]))?; 0 })),
        ("drawRect(Landroid/graphics/Rect;Landroid/graphics/Paint;)", h!(vm, a, { let r = rectf(vm, a[1]); let p = paint_json(vm, a[2]); op(vm, a[0], json!(["rect", r[0], r[1], r[2], r[3], p]))?; 0 })),
        ("drawRect(Landroid/graphics/RectF;Landroid/graphics/Paint;)", h!(vm, a, { let r = rectf(vm, a[1]); let p = paint_json(vm, a[2]); op(vm, a[0], json!(["rect", r[0], r[1], r[2], r[3], p]))?; 0 })),
        ("drawRoundRect(Landroid/graphics/RectF;FFLandroid/graphics/Paint;)", h!(vm, a, { let r = rectf(vm, a[1]); let p = paint_json(vm, a[4]); op(vm, a[0], json!(["rrect", r[0], r[1], r[2], r[3], f(a, 2), f(a, 3), p]))?; 0 })),
        ("drawRoundRect(FFFFFFLandroid/graphics/Paint;)", h!(vm, a, { let p = paint_json(vm, a[7]); op(vm, a[0], json!(["rrect", f(a, 1), f(a, 2), f(a, 3), f(a, 4), f(a, 5), f(a, 6), p]))?; 0 })),
        ("drawOval(Landroid/graphics/RectF;Landroid/graphics/Paint;)", h!(vm, a, { let r = rectf(vm, a[1]); let p = paint_json(vm, a[2]); op(vm, a[0], json!(["oval", r[0], r[1], r[2], r[3], p]))?; 0 })),
        ("drawOval(FFFFLandroid/graphics/Paint;)", h!(vm, a, { let p = paint_json(vm, a[5]); op(vm, a[0], json!(["oval", f(a, 1), f(a, 2), f(a, 3), f(a, 4), p]))?; 0 })),
        ("drawCircle", h!(vm, a, { let p = paint_json(vm, a[4]); op(vm, a[0], json!(["circle", fc(f(a, 1)), fc(f(a, 2)), fc(f(a, 3)), p]))?; 0 })),
        ("drawArc(Landroid/graphics/RectF;FFZLandroid/graphics/Paint;)", h!(vm, a, { let r = rectf(vm, a[1]); let p = paint_json(vm, a[5]); op(vm, a[0], json!(["arc", r[0], r[1], r[2], r[3], f(a, 2), f(a, 3), a[4] != 0, p]))?; 0 })),
        ("drawArc(FFFFFFZLandroid/graphics/Paint;)", h!(vm, a, { let p = paint_json(vm, a[8]); op(vm, a[0], json!(["arc", f(a, 1), f(a, 2), f(a, 3), f(a, 4), f(a, 5), f(a, 6), a[7] != 0, p]))?; 0 })),
        ("drawLine", h!(vm, a, { let p = paint_json(vm, a[5]); op(vm, a[0], json!(["line", fc(f(a, 1)), fc(f(a, 2)), fc(f(a, 3)), fc(f(a, 4)), p]))?; 0 })),
        ("drawLines([FLandroid/graphics/Paint;)", h!(vm, a, { let v = pts(vm, a[1], 0, usize::MAX)?; let p = paint_json(vm, a[2]); op(vm, a[0], json!(["lines", v, p]))?; 0 })),
        ("drawLines([FIILandroid/graphics/Paint;)", h!(vm, a, { let v = pts(vm, a[1], a[2] as usize, a[3] as usize)?; let p = paint_json(vm, a[4]); op(vm, a[0], json!(["lines", v, p]))?; 0 })),
        ("drawPoint", h!(vm, a, { let p = paint_json(vm, a[3]); op(vm, a[0], json!(["points", [f(a, 1), f(a, 2)], p]))?; 0 })),
        ("drawPoints([FLandroid/graphics/Paint;)", h!(vm, a, { let v = pts(vm, a[1], 0, usize::MAX)?; let p = paint_json(vm, a[2]); op(vm, a[0], json!(["points", v, p]))?; 0 })),
        ("drawPoints([FIILandroid/graphics/Paint;)", h!(vm, a, { let v = pts(vm, a[1], a[2] as usize, a[3] as usize)?; let p = paint_json(vm, a[4]); op(vm, a[0], json!(["points", v, p]))?; 0 })),
        ("drawPath", h!(vm, a, { let (c, even) = { let pth = path(vm, a[1])?; (pth.cmds.clone(), pth.fill_even) }; let p = paint_json(vm, a[2]); op(vm, a[0], json!(["path", c, p, even]))?; 0 })),
        ("drawText(Ljava/lang/String;FFLandroid/graphics/Paint;)", h!(vm, a, { let s = text_of(vm, a[1])?; let p = paint_json(vm, a[4]); op(vm, a[0], json!(["text", s, fc(f(a, 2)), fc(f(a, 3)), p]))?; 0 })),
        ("drawText(Ljava/lang/CharSequence;IIFFLandroid/graphics/Paint;)", h!(vm, a, { let s = text_of(vm, a[1])?; let t = jsub(&s, a[2] as usize, a[3] as usize).unwrap_or_default(); let p = paint_json(vm, a[6]); op(vm, a[0], json!(["text", t, f(a, 4), f(a, 5), p]))?; 0 })),
        ("drawText(Ljava/lang/String;IIFFLandroid/graphics/Paint;)", h!(vm, a, { let s = text_of(vm, a[1])?; let t = jsub(&s, a[2] as usize, a[3] as usize).unwrap_or_default(); let p = paint_json(vm, a[6]); op(vm, a[0], json!(["text", t, f(a, 4), f(a, 5), p]))?; 0 })),
        ("drawText([CIIFFLandroid/graphics/Paint;)", h!(vm, a, { let s = match vm.arr(a[1])? { Arr::U16(v) => String::from_utf16_lossy(v.get(a[2] as usize..(a[2] + a[3]) as usize).unwrap_or(&[])), _ => String::new() }; let p = paint_json(vm, a[6]); op(vm, a[0], json!(["text", s, f(a, 4), f(a, 5), p]))?; 0 })),
        ("drawTextOnPath", h!(vm, a, 0)),
        ("drawBitmap(Landroid/graphics/Bitmap;FFLandroid/graphics/Paint;)", h!(vm, a, { let b = bitmap_op(vm, a[1])?; let p = if a[4] != 0 { paint_json(vm, a[4]) } else { Value::Null }; let (w, h) = { let x = bmp(vm, a[1])?; (x.w as f32, x.h as f32) }; op(vm, a[0], json!(["bmp", b, null, [fc(f(a, 2)), fc(f(a, 3)), fc(f(a, 2)) + w, fc(f(a, 3)) + h], p]))?; 0 })),
        ("drawBitmap(Landroid/graphics/Bitmap;Landroid/graphics/Rect;Landroid/graphics/Rect;Landroid/graphics/Paint;)", h!(vm, a, { let b = bitmap_op(vm, a[1])?; let s = if a[2] != 0 { json!(rectf(vm, a[2])) } else { Value::Null }; let d = rectf(vm, a[3]); let p = if a[4] != 0 { paint_json(vm, a[4]) } else { Value::Null }; op(vm, a[0], json!(["bmp", b, s, d, p]))?; 0 })),
        ("drawBitmap(Landroid/graphics/Bitmap;Landroid/graphics/Rect;Landroid/graphics/RectF;Landroid/graphics/Paint;)", h!(vm, a, { let b = bitmap_op(vm, a[1])?; let s = if a[2] != 0 { json!(rectf(vm, a[2])) } else { Value::Null }; let d = rectf(vm, a[3]); let p = if a[4] != 0 { paint_json(vm, a[4]) } else { Value::Null }; op(vm, a[0], json!(["bmp", b, s, d, p]))?; 0 })),
        ("drawBitmap(Landroid/graphics/Bitmap;Landroid/graphics/Matrix;Landroid/graphics/Paint;)", h!(vm, a, { let b = bitmap_op(vm, a[1])?; let m = matrix_vals(vm, a[2]); let p = if a[3] != 0 { paint_json(vm, a[3]) } else { Value::Null }; op(vm, a[0], json!(["bmpm", b, [m[0], m[3], m[1], m[4], m[2], m[5]], p]))?; 0 })),
        ("drawBitmap([IIIFFIIZLandroid/graphics/Paint;)", h!(vm, a, 0)),
        ("drawPicture", h!(vm, a, 0)),
        ("drawVertices", h!(vm, a, 0)),
        ("drawBitmapMesh", h!(vm, a, 0)),
        ("drawRenderNode", h!(vm, a, 0)),
        ("setDrawFilter", h!(vm, a, 0)),
    ]);
    vm.reg("Landroid/graphics/Paint;", &[
        ("<init>()", h!(vm, a, { vm.om(a[0])?.n = Native::Host(Box::new(PaintD::default())); 0 })),
        ("<init>(I)", h!(vm, a, { vm.om(a[0])?.n = Native::Host(Box::new(PaintD::default())); 0 })),
        ("<init>(Landroid/graphics/Paint;)", h!(vm, a, { let src = vm.host::<PaintD>(a[1]).cloned().unwrap_or_default(); vm.om(a[0])?.n = Native::Host(Box::new(src)); 0 })),
        ("set", h!(vm, a, { let src = vm.host::<PaintD>(a[1]).cloned().unwrap_or_default(); vm.om(a[0])?.n = Native::Host(Box::new(src)); 0 })),
        ("reset", h!(vm, a, { vm.om(a[0])?.n = Native::Host(Box::new(PaintD::default())); 0 })),
        ("setColor", h!(vm, a, { let p = pd(vm, a[0])?; p.color = a[1]; p.alpha_mod = None; 0 })),
        ("getColor", h!(vm, a, pd(vm, a[0])?.color as u64)),
        ("setARGB", h!(vm, a, { pd(vm, a[0])?.color = (a[1] << 24) | ((a[2] & 255) << 16) | ((a[3] & 255) << 8) | (a[4] & 255); 0 })),
        ("setAlpha", h!(vm, a, { let p = pd(vm, a[0])?; p.color = (p.color & 0xffffff) | ((a[1] & 255) << 24); 0 })),
        ("getAlpha", h!(vm, a, (pd(vm, a[0])?.color >> 24) as u64)),
        ("setStyle", h!(vm, a, { let n = vm.st(vm.xget(a[1], "name") as Ref); pd(vm, a[0])?.style = match n.as_str() { "STROKE" => 1, "FILL_AND_STROKE" => 2, _ => 0 }; 0 })),
        ("getStyle", h!(vm, a, { let s = pd(vm, a[0])?.style; let c = vm.sym("Landroid/graphics/Paint$Style;"); let n = vm.sym(["FILL", "STROKE", "FILL_AND_STROKE"][s as usize]); vm.fw_static_get(c, n)? })),
        ("setStrokeWidth", h!(vm, a, { pd(vm, a[0])?.width = fc(f(a, 1)); 0 })),
        ("getStrokeWidth", h!(vm, a, pd(vm, a[0])?.width.to_bits() as u64)),
        ("setStrokeCap", h!(vm, a, { let n = vm.st(vm.xget(a[1], "name") as Ref); pd(vm, a[0])?.cap = match n.as_str() { "ROUND" => 1, "SQUARE" => 2, _ => 0 }; 0 })),
        ("setStrokeJoin", h!(vm, a, { let n = vm.st(vm.xget(a[1], "name") as Ref); pd(vm, a[0])?.join = match n.as_str() { "ROUND" => 1, "BEVEL" => 2, _ => 0 }; 0 })),
        ("setStrokeMiter", h!(vm, a, 0)),
        ("setTextSize", h!(vm, a, { pd(vm, a[0])?.size = fc(f(a, 1)).clamp(0., 2000.); 0 })),
        ("getTextSize", h!(vm, a, pd(vm, a[0])?.size.to_bits() as u64)),
        ("setTextAlign", h!(vm, a, { let n = vm.st(vm.xget(a[1], "name") as Ref); pd(vm, a[0])?.align = match n.as_str() { "CENTER" => 1, "RIGHT" => 2, _ => 0 }; 0 })),
        ("getTextAlign", h!(vm, a, { let s = pd(vm, a[0])?.align; let c = vm.sym("Landroid/graphics/Paint$Align;"); let n = vm.sym(["LEFT", "CENTER", "RIGHT"][s as usize]); vm.fw_static_get(c, n)? })),
        ("setTypeface", h!(vm, a, { let (b, fam) = if a[1] != 0 { (vm.xget(a[1], "style") & 1 != 0, vm.st(vm.xget(a[1], "family") as Ref)) } else { (false, String::new()) }; let p = pd(vm, a[0])?; p.bold = b; p.font = fam; a[1] as u64 })),
        ("getTypeface", h!(vm, a, vm.alloc("Landroid/graphics/Typeface;")? as u64)),
        ("setFakeBoldText", h!(vm, a, { pd(vm, a[0])?.bold = a[1] != 0; 0 })),
        ("setUnderlineText", h!(vm, a, { pd(vm, a[0])?.under = a[1] != 0; 0 })),
        ("setTextSkewX", h!(vm, a, { pd(vm, a[0])?.skew = f(a, 1); 0 })),
        ("setTextScaleX", h!(vm, a, { pd(vm, a[0])?.scale_x = f(a, 1); 0 })),
        ("setAntiAlias", h!(vm, a, 0)),
        ("isAntiAlias", h!(vm, a, 1)),
        ("setDither", h!(vm, a, 0)),
        ("setFilterBitmap", h!(vm, a, 0)),
        ("setFlags", h!(vm, a, 0)),
        ("getFlags", h!(vm, a, 1)),
        ("setLinearText", h!(vm, a, 0)),
        ("setSubpixelText", h!(vm, a, 0)),
        ("setHinting", h!(vm, a, 0)),
        ("setLetterSpacing", h!(vm, a, 0)),
        ("setElegantTextHeight", h!(vm, a, 0)),
        ("setShader", h!(vm, a, { let s = shader_json(vm, a[1]); pd(vm, a[0])?.shader = s; a[1] as u64 })),
        ("getShader", h!(vm, a, 0)),
        ("setColorFilter", h!(vm, a, { let c = if a[1] != 0 { Some(vm.xget(a[1], "color") as u32) } else { None }; pd(vm, a[0])?.filter = c.filter(|c| *c != 0); a[1] as u64 })),
        ("setMaskFilter", h!(vm, a, a[1] as u64)),
        ("setPathEffect", h!(vm, a, { let iv = vm.xget(a[1], "intervals") as Ref; let d = if a[1] != 0 && iv != 0 { Some(json!(pts(vm, iv, 0, usize::MAX)?)) } else { None }; pd(vm, a[0])?.dash = d; a[1] as u64 })),
        ("setXfermode", h!(vm, a, { let m = if a[1] != 0 { vm.xget(a[1], "mode") as u8 } else { 0 }; pd(vm, a[0])?.xfer = m; a[1] as u64 })),
        ("setShadowLayer", h!(vm, a, { pd(vm, a[0])?.shadow = Some(json!([f(a, 1), f(a, 2), f(a, 3), css(a[4])])); 0 })),
        ("clearShadowLayer", h!(vm, a, { pd(vm, a[0])?.shadow = None; 0 })),
        ("measureText(Ljava/lang/String;)", h!(vm, a, { let s = text_of(vm, a[1])?; let p = pd(vm, a[0])?; text_width(&s, p).to_bits() as u64 })),
        ("measureText(Ljava/lang/CharSequence;II)", h!(vm, a, { let s = text_of(vm, a[1])?; let t = jsub(&s, a[2] as usize, a[3] as usize).unwrap_or_default(); let p = pd(vm, a[0])?; text_width(&t, p).to_bits() as u64 })),
        ("measureText(Ljava/lang/String;II)", h!(vm, a, { let s = text_of(vm, a[1])?; let t = jsub(&s, a[2] as usize, a[3] as usize).unwrap_or_default(); let p = pd(vm, a[0])?; text_width(&t, p).to_bits() as u64 })),
        ("measureText([CII)", h!(vm, a, { let s = match vm.arr(a[1])? { Arr::U16(v) => String::from_utf16_lossy(v.get(a[2] as usize..(a[2] + a[3]) as usize).unwrap_or(&[])), _ => String::new() }; let p = pd(vm, a[0])?; text_width(&s, p).to_bits() as u64 })),
        ("getTextBounds(Ljava/lang/String;IILandroid/graphics/Rect;)", h!(vm, a, { let s = text_of(vm, a[1])?; let t = jsub(&s, a[2] as usize, a[3] as usize).unwrap_or_default(); let (w, sz) = { let p = pd(vm, a[0])?; (text_width(&t, p), p.size) }; set_rect(vm, a[4], 0., -(sz * 0.72).round(), w.round(), (sz * 0.21).round()); 0 })),
        ("getTextBounds(Ljava/lang/CharSequence;IILandroid/graphics/Rect;)", h!(vm, a, { let s = text_of(vm, a[1])?; let t = jsub(&s, a[2] as usize, a[3] as usize).unwrap_or_default(); let (w, sz) = { let p = pd(vm, a[0])?; (text_width(&t, p), p.size) }; set_rect(vm, a[4], 0., -(sz * 0.72).round(), w.round(), (sz * 0.21).round()); 0 })),
        ("getTextBounds([CIILandroid/graphics/Rect;)", h!(vm, a, { let sz = pd(vm, a[0])?.size; set_rect(vm, a[4], 0., -sz * 0.72, sz * 0.55 * a[3] as f32, sz * 0.21); 0 })),
        ("getTextWidths(Ljava/lang/String;[F)", h!(vm, a, { let s = text_of(vm, a[1])?; let p = pd(vm, a[0])?.clone(); let n = s.chars().count(); let arr = vm.arr_mut(a[2])?; for (i, c) in s.chars().enumerate() { arr.set(i, text_width(&c.to_string(), &p).to_bits() as u64); } n as u64 })),
        ("breakText", h!(vm, a, { let s = text_of(vm, a[1])?; let p = pd(vm, a[0])?.clone(); let maxw = f(a, 3); let mut n = 0; let mut wsum = 0.; for c in s.chars() { let cw = text_width(&c.to_string(), &p); if wsum + cw > maxw { break } wsum += cw; n += 1 } n })),
        ("ascent", h!(vm, a, (-pd(vm, a[0])?.size * 0.928).to_bits() as u64)),
        ("descent", h!(vm, a, (pd(vm, a[0])?.size * 0.244).to_bits() as u64)),
        ("getFontSpacing", h!(vm, a, (pd(vm, a[0])?.size * 1.17).to_bits() as u64)),
        ("getFontMetrics()", h!(vm, a, { let s = pd(vm, a[0])?.size; let m = vm.alloc("Landroid/graphics/Paint$FontMetrics;")?; for (k, v) in [("top", -s * 1.056), ("ascent", -s * 0.928), ("descent", s * 0.244), ("bottom", s * 0.271), ("leading", 0.)] { vm.xset(m, k, (v as f32).to_bits() as u64) } m as u64 })),
        ("getFontMetrics(Landroid/graphics/Paint$FontMetrics;)", h!(vm, a, { let s = pd(vm, a[0])?.size; if a[1] != 0 { for (k, v) in [("top", -s * 1.056), ("ascent", -s * 0.928), ("descent", s * 0.244), ("bottom", s * 0.271), ("leading", 0.)] { vm.xset(a[1], k, (v as f32).to_bits() as u64) } } (s * 1.17).to_bits() as u64 })),
        ("getFontMetricsInt()", h!(vm, a, { let s = pd(vm, a[0])?.size; let m = vm.alloc("Landroid/graphics/Paint$FontMetricsInt;")?; for (k, v) in [("top", -s * 1.056), ("ascent", -s * 0.928), ("descent", s * 0.244), ("bottom", s * 0.271), ("leading", 0.)] { vm.xset(m, k, v.round() as i32 as u32 as u64) } m as u64 })),
        ("getFontMetricsInt(Landroid/graphics/Paint$FontMetricsInt;)", h!(vm, a, { let s = pd(vm, a[0])?.size; if a[1] != 0 { for (k, v) in [("top", -s * 1.056), ("ascent", -s * 0.928), ("descent", s * 0.244), ("bottom", s * 0.271), ("leading", 0.)] { vm.xset(a[1], k, v.round() as i32 as u32 as u64) } } (s * 1.17) as u64 })),
        ("getTextPath", h!(vm, a, 0)),
        ("setBlendMode", h!(vm, a, 0)),
        ("setFontFeatureSettings", h!(vm, a, 0)),
    ]);
    vm.reg("Landroid/text/TextPaint;", &[("<init>", h!(vm, a, { vm.om(a[0])?.n = Native::Host(Box::new(PaintD::default())); 0 }))]);
    vm.reg("Landroid/graphics/Path;", &[
        ("<init>()", h!(vm, a, { path(vm, a[0])?; 0 })),
        ("<init>(Landroid/graphics/Path;)", h!(vm, a, { let c = path(vm, a[1])?.cmds.clone(); path(vm, a[0])?.cmds = c; 0 })),
        ("set", h!(vm, a, { let c = path(vm, a[1])?.cmds.clone(); path(vm, a[0])?.cmds = c; 0 })),
        ("reset", h!(vm, a, { path(vm, a[0])?.cmds.clear(); 0 })),
        ("rewind", h!(vm, a, { path(vm, a[0])?.cmds.clear(); 0 })),
        ("moveTo", h!(vm, a, { let p = path(vm, a[0])?; p.cmds.push(json!(["M", fc(f(a, 1)), fc(f(a, 2))])); p.last = (f(a, 1), f(a, 2)); 0 })),
        ("lineTo", h!(vm, a, { let p = path(vm, a[0])?; p.cmds.push(json!(["L", fc(f(a, 1)), fc(f(a, 2))])); p.last = (f(a, 1), f(a, 2)); 0 })),
        ("rMoveTo", h!(vm, a, { let p = path(vm, a[0])?; let (x, y) = (p.last.0 + f(a, 1), p.last.1 + f(a, 2)); p.cmds.push(json!(["M", x, y])); p.last = (x, y); 0 })),
        ("rLineTo", h!(vm, a, { let p = path(vm, a[0])?; let (x, y) = (p.last.0 + f(a, 1), p.last.1 + f(a, 2)); p.cmds.push(json!(["L", x, y])); p.last = (x, y); 0 })),
        ("quadTo", h!(vm, a, { let p = path(vm, a[0])?; p.cmds.push(json!(["Q", f(a, 1), f(a, 2), f(a, 3), f(a, 4)])); p.last = (f(a, 3), f(a, 4)); 0 })),
        ("rQuadTo", h!(vm, a, { let p = path(vm, a[0])?; let (x, y) = p.last; p.cmds.push(json!(["Q", x + f(a, 1), y + f(a, 2), x + f(a, 3), y + f(a, 4)])); p.last = (x + f(a, 3), y + f(a, 4)); 0 })),
        ("cubicTo", h!(vm, a, { let p = path(vm, a[0])?; p.cmds.push(json!(["C", f(a, 1), f(a, 2), f(a, 3), f(a, 4), f(a, 5), f(a, 6)])); p.last = (f(a, 5), f(a, 6)); 0 })),
        ("rCubicTo", h!(vm, a, { let p = path(vm, a[0])?; let (x, y) = p.last; p.cmds.push(json!(["C", x + f(a, 1), y + f(a, 2), x + f(a, 3), y + f(a, 4), x + f(a, 5), y + f(a, 6)])); p.last = (x + f(a, 5), y + f(a, 6)); 0 })),
        ("close", h!(vm, a, { path(vm, a[0])?.cmds.push(json!(["Z"])); 0 })),
        ("addRect(FFFFLandroid/graphics/Path$Direction;)", h!(vm, a, { path(vm, a[0])?.cmds.push(json!(["R", f(a, 1), f(a, 2), f(a, 3), f(a, 4)])); 0 })),
        ("addRect(Landroid/graphics/RectF;Landroid/graphics/Path$Direction;)", h!(vm, a, { let r = rectf(vm, a[1]); path(vm, a[0])?.cmds.push(json!(["R", r[0], r[1], r[2], r[3]])); 0 })),
        ("addCircle", h!(vm, a, { path(vm, a[0])?.cmds.push(json!(["O", f(a, 1) - f(a, 3), f(a, 2) - f(a, 3), f(a, 1) + f(a, 3), f(a, 2) + f(a, 3)])); 0 })),
        ("addOval(Landroid/graphics/RectF;Landroid/graphics/Path$Direction;)", h!(vm, a, { let r = rectf(vm, a[1]); path(vm, a[0])?.cmds.push(json!(["O", r[0], r[1], r[2], r[3]])); 0 })),
        ("addOval(FFFFLandroid/graphics/Path$Direction;)", h!(vm, a, { path(vm, a[0])?.cmds.push(json!(["O", f(a, 1), f(a, 2), f(a, 3), f(a, 4)])); 0 })),
        ("addRoundRect(Landroid/graphics/RectF;FFLandroid/graphics/Path$Direction;)", h!(vm, a, { let r = rectf(vm, a[1]); path(vm, a[0])?.cmds.push(json!(["RR", r[0], r[1], r[2], r[3], f(a, 2), f(a, 3)])); 0 })),
        ("addRoundRect(FFFFFFLandroid/graphics/Path$Direction;)", h!(vm, a, { path(vm, a[0])?.cmds.push(json!(["RR", f(a, 1), f(a, 2), f(a, 3), f(a, 4), f(a, 5), f(a, 6)])); 0 })),
        ("addRoundRect(Landroid/graphics/RectF;[FLandroid/graphics/Path$Direction;)", h!(vm, a, { let r = rectf(vm, a[1]); let rr = pts(vm, a[2], 0, 1)?.first().copied().unwrap_or(0.); path(vm, a[0])?.cmds.push(json!(["RR", r[0], r[1], r[2], r[3], rr, rr])); 0 })),
        ("addArc(Landroid/graphics/RectF;FF)", h!(vm, a, { let r = rectf(vm, a[1]); path(vm, a[0])?.cmds.push(json!(["A", r[0], r[1], r[2], r[3], f(a, 2), f(a, 3), true])); 0 })),
        ("arcTo(Landroid/graphics/RectF;FFZ)", h!(vm, a, { let r = rectf(vm, a[1]); path(vm, a[0])?.cmds.push(json!(["A", r[0], r[1], r[2], r[3], f(a, 2), f(a, 3), a[4] != 0])); 0 })),
        ("arcTo(Landroid/graphics/RectF;FF)", h!(vm, a, { let r = rectf(vm, a[1]); path(vm, a[0])?.cmds.push(json!(["A", r[0], r[1], r[2], r[3], f(a, 2), f(a, 3), false])); 0 })),
        ("arcTo(FFFFFFZ)", h!(vm, a, { path(vm, a[0])?.cmds.push(json!(["A", f(a, 1), f(a, 2), f(a, 3), f(a, 4), f(a, 5), f(a, 6), a[7] != 0])); 0 })),
        ("addPath(Landroid/graphics/Path;)", h!(vm, a, { let c = path(vm, a[1])?.cmds.clone(); path(vm, a[0])?.cmds.extend(c); 0 })),
        ("addPath(Landroid/graphics/Path;FF)", h!(vm, a, { let c = path(vm, a[1])?.cmds.clone(); let (dx, dy) = (f(a, 2), f(a, 3)); let moved = c.into_iter().map(|cmd| offset_cmd(cmd, dx, dy)).collect::<Vec<_>>(); path(vm, a[0])?.cmds.extend(moved); 0 })),
        ("offset(FF)", h!(vm, a, { let (dx, dy) = (f(a, 1), f(a, 2)); let p = path(vm, a[0])?; p.cmds = std::mem::take(&mut p.cmds).into_iter().map(|c| offset_cmd(c, dx, dy)).collect(); 0 })),
        ("isEmpty", h!(vm, a, path(vm, a[0])?.cmds.is_empty() as u64)),
        ("setFillType", h!(vm, a, { let n = vm.st(vm.xget(a[1], "name") as Ref); path(vm, a[0])?.fill_even = n.contains("EVEN"); 0 })),
        ("computeBounds", h!(vm, a, { let b = path_bounds(&path(vm, a[0])?.cmds); set_rect(vm, a[1], b[0], b[1], b[2], b[3]); 0 })),
        ("transform(Landroid/graphics/Matrix;)", h!(vm, a, { let m = matrix_vals(vm, a[1]); let p = path(vm, a[0])?; p.cmds = std::mem::take(&mut p.cmds).into_iter().map(|c| transform_cmd(c, &m)).collect(); 0 })),
        ("transform(Landroid/graphics/Matrix;Landroid/graphics/Path;)", h!(vm, a, { let m = matrix_vals(vm, a[1]); let c: Vec<Value> = path(vm, a[0])?.cmds.clone().into_iter().map(|c| transform_cmd(c, &m)).collect(); path(vm, a[2])?.cmds = c; 0 })),
        ("incReserve", h!(vm, a, 0)),
        ("op", h!(vm, a, 1)),
        ("isConvex", h!(vm, a, 1)),
    ]);
    for cls in ["Landroid/graphics/Rect;", "Landroid/graphics/RectF;"] {
        vm.reg(cls, &[
            ("<init>()", h!(vm, a, 0)),
            ("<init>(IIII)", h!(vm, a, { set_rect(vm, a[0], a[1] as i32 as f32, a[2] as i32 as f32, a[3] as i32 as f32, a[4] as i32 as f32); 0 })),
            ("<init>(FFFF)", h!(vm, a, { set_rect(vm, a[0], f(a, 1), f(a, 2), f(a, 3), f(a, 4)); 0 })),
            ("<init>(Landroid/graphics/Rect;)", h!(vm, a, { let r = if a[1] != 0 { rectf(vm, a[1]) } else { [0.; 4] }; set_rect(vm, a[0], r[0], r[1], r[2], r[3]); 0 })),
            ("<init>(Landroid/graphics/RectF;)", h!(vm, a, { let r = if a[1] != 0 { rectf(vm, a[1]) } else { [0.; 4] }; set_rect(vm, a[0], r[0], r[1], r[2], r[3]); 0 })),
            ("set(IIII)", h!(vm, a, { set_rect(vm, a[0], a[1] as i32 as f32, a[2] as i32 as f32, a[3] as i32 as f32, a[4] as i32 as f32); 0 })),
            ("set(FFFF)", h!(vm, a, { set_rect(vm, a[0], f(a, 1), f(a, 2), f(a, 3), f(a, 4)); 0 })),
            ("set(Landroid/graphics/Rect;)", h!(vm, a, { let r = rectf(vm, a[1]); set_rect(vm, a[0], r[0], r[1], r[2], r[3]); 0 })),
            ("set(Landroid/graphics/RectF;)", h!(vm, a, { let r = rectf(vm, a[1]); set_rect(vm, a[0], r[0], r[1], r[2], r[3]); 0 })),
            ("setEmpty", h!(vm, a, { set_rect(vm, a[0], 0., 0., 0., 0.); 0 })),
            ("width", h!(vm, a, { let r = rectf(vm, a[0]); if vm.class_name_of(a[0]).ends_with("RectF;") { (r[2] - r[0]).to_bits() as u64 } else { (r[2] - r[0]) as i32 as u32 as u64 } })),
            ("height", h!(vm, a, { let r = rectf(vm, a[0]); if vm.class_name_of(a[0]).ends_with("RectF;") { (r[3] - r[1]).to_bits() as u64 } else { (r[3] - r[1]) as i32 as u32 as u64 } })),
            ("centerX", h!(vm, a, { let r = rectf(vm, a[0]); if vm.class_name_of(a[0]).ends_with("RectF;") { ((r[2] + r[0]) / 2.).to_bits() as u64 } else { ((r[2] + r[0]) as i32 >> 1) as u32 as u64 } })),
            ("centerY", h!(vm, a, { let r = rectf(vm, a[0]); if vm.class_name_of(a[0]).ends_with("RectF;") { ((r[3] + r[1]) / 2.).to_bits() as u64 } else { ((r[3] + r[1]) as i32 >> 1) as u32 as u64 } })),
            ("exactCenterX", h!(vm, a, { let r = rectf(vm, a[0]); ((r[2] + r[0]) / 2.).to_bits() as u64 })),
            ("exactCenterY", h!(vm, a, { let r = rectf(vm, a[0]); ((r[3] + r[1]) / 2.).to_bits() as u64 })),
            ("isEmpty", h!(vm, a, { let r = rectf(vm, a[0]); (r[0] >= r[2] || r[1] >= r[3]) as u64 })),
            ("contains(II)", h!(vm, a, { let r = rectf(vm, a[0]); let (x, y) = (a[1] as i32 as f32, a[2] as i32 as f32); (x >= r[0] && x < r[2] && y >= r[1] && y < r[3]) as u64 })),
            ("contains(FF)", h!(vm, a, { let r = rectf(vm, a[0]); let (x, y) = (f(a, 1), f(a, 2)); (x >= r[0] && x < r[2] && y >= r[1] && y < r[3]) as u64 })),
            ("contains(Landroid/graphics/Rect;)", h!(vm, a, { let (r, o) = (rectf(vm, a[0]), rectf(vm, a[1])); (o[0] >= r[0] && o[1] >= r[1] && o[2] <= r[2] && o[3] <= r[3]) as u64 })),
            ("contains(Landroid/graphics/RectF;)", h!(vm, a, { let (r, o) = (rectf(vm, a[0]), rectf(vm, a[1])); (o[0] >= r[0] && o[1] >= r[1] && o[2] <= r[2] && o[3] <= r[3]) as u64 })),
            ("intersects(IIII)", h!(vm, a, { let r = rectf(vm, a[0]); let o = [a[1] as i32 as f32, a[2] as i32 as f32, a[3] as i32 as f32, a[4] as i32 as f32]; (r[0] < o[2] && o[0] < r[2] && r[1] < o[3] && o[1] < r[3]) as u64 })),
            ("intersects(FFFF)", h!(vm, a, { let r = rectf(vm, a[0]); let o = [f(a, 1), f(a, 2), f(a, 3), f(a, 4)]; (r[0] < o[2] && o[0] < r[2] && r[1] < o[3] && o[1] < r[3]) as u64 })),
            ("intersects(Landroid/graphics/Rect;Landroid/graphics/Rect;)", h!(vm, a, { let (r, o) = (rectf(vm, a[0]), rectf(vm, a[1])); (r[0] < o[2] && o[0] < r[2] && r[1] < o[3] && o[1] < r[3]) as u64 })),
            ("intersects(Landroid/graphics/RectF;Landroid/graphics/RectF;)", h!(vm, a, { let (r, o) = (rectf(vm, a[0]), rectf(vm, a[1])); (r[0] < o[2] && o[0] < r[2] && r[1] < o[3] && o[1] < r[3]) as u64 })),
            ("intersect(Landroid/graphics/Rect;)", h!(vm, a, { let (r, o) = (rectf(vm, a[0]), rectf(vm, a[1])); if r[0] < o[2] && o[0] < r[2] && r[1] < o[3] && o[1] < r[3] { set_rect(vm, a[0], r[0].max(o[0]), r[1].max(o[1]), r[2].min(o[2]), r[3].min(o[3])); 1 } else { 0 } })),
            ("intersect(Landroid/graphics/RectF;)", h!(vm, a, { let (r, o) = (rectf(vm, a[0]), rectf(vm, a[1])); if r[0] < o[2] && o[0] < r[2] && r[1] < o[3] && o[1] < r[3] { set_rect(vm, a[0], r[0].max(o[0]), r[1].max(o[1]), r[2].min(o[2]), r[3].min(o[3])); 1 } else { 0 } })),
            ("union(Landroid/graphics/Rect;)", h!(vm, a, { let (r, o) = (rectf(vm, a[0]), rectf(vm, a[1])); set_rect(vm, a[0], r[0].min(o[0]), r[1].min(o[1]), r[2].max(o[2]), r[3].max(o[3])); 0 })),
            ("union(Landroid/graphics/RectF;)", h!(vm, a, { let (r, o) = (rectf(vm, a[0]), rectf(vm, a[1])); set_rect(vm, a[0], r[0].min(o[0]), r[1].min(o[1]), r[2].max(o[2]), r[3].max(o[3])); 0 })),
            ("offset(II)", h!(vm, a, { let r = rectf(vm, a[0]); let (dx, dy) = (a[1] as i32 as f32, a[2] as i32 as f32); set_rect(vm, a[0], r[0] + dx, r[1] + dy, r[2] + dx, r[3] + dy); 0 })),
            ("offset(FF)", h!(vm, a, { let r = rectf(vm, a[0]); let (dx, dy) = (f(a, 1), f(a, 2)); set_rect(vm, a[0], r[0] + dx, r[1] + dy, r[2] + dx, r[3] + dy); 0 })),
            ("offsetTo(II)", h!(vm, a, { let r = rectf(vm, a[0]); let (x, y) = (a[1] as i32 as f32, a[2] as i32 as f32); set_rect(vm, a[0], x, y, x + r[2] - r[0], y + r[3] - r[1]); 0 })),
            ("offsetTo(FF)", h!(vm, a, { let r = rectf(vm, a[0]); let (x, y) = (f(a, 1), f(a, 2)); set_rect(vm, a[0], x, y, x + r[2] - r[0], y + r[3] - r[1]); 0 })),
            ("inset(II)", h!(vm, a, { let r = rectf(vm, a[0]); let (dx, dy) = (a[1] as i32 as f32, a[2] as i32 as f32); set_rect(vm, a[0], r[0] + dx, r[1] + dy, r[2] - dx, r[3] - dy); 0 })),
            ("inset(FF)", h!(vm, a, { let r = rectf(vm, a[0]); let (dx, dy) = (f(a, 1), f(a, 2)); set_rect(vm, a[0], r[0] + dx, r[1] + dy, r[2] - dx, r[3] - dy); 0 })),
            ("sort", h!(vm, a, { let r = rectf(vm, a[0]); set_rect(vm, a[0], r[0].min(r[2]), r[1].min(r[3]), r[0].max(r[2]), r[1].max(r[3])); 0 })),
            ("round", h!(vm, a, { let r = rectf(vm, a[0]); set_rect(vm, a[1], r[0].round(), r[1].round(), r[2].round(), r[3].round()); 0 })),
            ("equals", h!(vm, a, (a[1] != 0 && rectf(vm, a[0]) == rectf(vm, a[1])) as u64)),
            ("hashCode", h!(vm, a, { let r = rectf(vm, a[0]); (r.iter().fold(0i32, |h, x| h.wrapping_mul(31).wrapping_add(*x as i32))) as u32 as u64 })),
            ("toString", h!(vm, a, { let r = rectf(vm, a[0]); vm.str(&format!("Rect({}, {} - {}, {})", r[0], r[1], r[2], r[3]))? as u64 })),
        ]);
    }
    for cls in ["Landroid/graphics/Point;", "Landroid/graphics/PointF;"] {
        vm.reg(cls, &[
            ("<init>()", h!(vm, a, 0)),
            ("<init>(II)", h!(vm, a, { vm.xset(a[0], "x", a[1] as u64); vm.xset(a[0], "y", a[2] as u64); 0 })),
            ("<init>(FF)", h!(vm, a, { vm.xset(a[0], "x", a[1] as u64); vm.xset(a[0], "y", a[2] as u64); 0 })),
            ("<init>(Landroid/graphics/Point;)", h!(vm, a, { let (x, y) = (vm.xget(a[1], "x"), vm.xget(a[1], "y")); vm.xset(a[0], "x", x); vm.xset(a[0], "y", y); 0 })),
            ("set", h!(vm, a, { vm.xset(a[0], "x", a[1] as u64); vm.xset(a[0], "y", a[2] as u64); 0 })),
            ("offset", h!(vm, a, { let fl = vm.class_name_of(a[0]).ends_with("PointF;"); for (k, i) in [("x", 1), ("y", 2)] { let o = vm.xget(a[0], k); let n = if fl { (f32::from_bits(o as u32) + f(a, i)).to_bits() as u64 } else { (o as i32).wrapping_add(a[i] as i32) as u32 as u64 }; vm.xset(a[0], k, n) } 0 })),
            ("equals(Ljava/lang/Object;)", h!(vm, a, (a[1] != 0 && vm.xget(a[0], "x") == vm.xget(a[1], "x") && vm.xget(a[0], "y") == vm.xget(a[1], "y")) as u64)),
            ("equals(II)", h!(vm, a, (vm.xget(a[0], "x") == a[1] as u64 && vm.xget(a[0], "y") == a[2] as u64) as u64)),
            ("hashCode", h!(vm, a, (vm.xget(a[0], "x") as u32).wrapping_mul(31).wrapping_add(vm.xget(a[0], "y") as u32) as u64)),
            ("length", h!(vm, a, { let (x, y) = (f32::from_bits(vm.xget(a[0], "x") as u32), f32::from_bits(vm.xget(a[0], "y") as u32)); x.hypot(y).to_bits() as u64 })),
        ]);
    }
    vm.reg("Landroid/graphics/Color;", &[
        ("rgb(III)", h!(vm, a, (0xff000000 | ((a[0] & 255) << 16) | ((a[1] & 255) << 8) | (a[2] & 255)) as u64)),
        ("rgb(FFF)", h!(vm, a, (0xff000000 | (((f(a, 0) * 255.) as u32 & 255) << 16) | (((f(a, 1) * 255.) as u32 & 255) << 8) | ((f(a, 2) * 255.) as u32 & 255)) as u64)),
        ("argb(IIII)", h!(vm, a, (((a[0] & 255) << 24) | ((a[1] & 255) << 16) | ((a[2] & 255) << 8) | (a[3] & 255)) as u64)),
        ("argb(FFFF)", h!(vm, a, ((((f(a, 0) * 255.) as u32 & 255) << 24) | (((f(a, 1) * 255.) as u32 & 255) << 16) | (((f(a, 2) * 255.) as u32 & 255) << 8) | ((f(a, 3) * 255.) as u32 & 255)) as u64)),
        ("alpha", h!(vm, a, (a[0] >> 24) as u64)),
        ("red", h!(vm, a, ((a[0] >> 16) & 255) as u64)),
        ("green", h!(vm, a, ((a[0] >> 8) & 255) as u64)),
        ("blue", h!(vm, a, (a[0] & 255) as u64)),
        ("parseColor", h!(vm, a, { let s = sarg(vm, a[0])?; let c = parse_color(&s).or(match s.to_lowercase().as_str() { "red" => Some(0xffff0000), "green" => Some(0xff00ff00), "blue" => Some(0xff0000ff), "black" => Some(0xff000000), "white" => Some(0xffffffff), "gray" | "grey" => Some(0xff888888), "yellow" => Some(0xffffff00), "cyan" => Some(0xff00ffff), "magenta" => Some(0xffff00ff), "transparent" => Some(0), _ => None }); match c { Some(c) => c as u64, None => return Err(vm.throw("Ljava/lang/IllegalArgumentException;", "Unknown color")) } })),
        ("HSVToColor([F)", h!(vm, a, { let v = pts(vm, a[0], 0, 3)?; hsv(255, v) as u64 })),
        ("HSVToColor(I[F)", h!(vm, a, { let v = pts(vm, a[1], 0, 3)?; hsv(a[0] & 255, v) as u64 })),
        ("colorToHSV", h!(vm, a, { let (r, g, b) = (((a[0] >> 16) & 255) as f32 / 255., ((a[0] >> 8) & 255) as f32 / 255., (a[0] & 255) as f32 / 255.); let mx = r.max(g).max(b); let mn = r.min(g).min(b); let d = mx - mn; let h = if d == 0. { 0. } else if mx == r { 60. * (((g - b) / d) % 6.) } else if mx == g { 60. * ((b - r) / d + 2.) } else { 60. * ((r - g) / d + 4.) }; let h = if h < 0. { h + 360. } else { h }; let s = if mx == 0. { 0. } else { d / mx }; let arr = vm.arr_mut(a[1])?; arr.set(0, h.to_bits() as u64); arr.set(1, s.to_bits() as u64); arr.set(2, mx.to_bits() as u64); 0 })),
        ("RGBToHSV", h!(vm, a, 0)),
        ("luminance", h!(vm, a, { let l = 0.2126 * ((a[0] >> 16) & 255) as f32 / 255. + 0.7152 * ((a[0] >> 8) & 255) as f32 / 255. + 0.0722 * (a[0] & 255) as f32 / 255.; l.to_bits() as u64 })),
        ("valueOf", h!(vm, a, vm.alloc("Landroid/graphics/Color;")? as u64)),
        ("toArgb", h!(vm, a, a[0] as u64)),
    ]);
    vm.reg("Landroid/graphics/Typeface;", &[
        ("create(Ljava/lang/String;I)", h!(vm, a, { let r = vm.alloc("Landroid/graphics/Typeface;")?; vm.xset(r, "style", a[1] as u64); vm.xset(r, "family", a[0] as u64); r as u64 })),
        ("create(Landroid/graphics/Typeface;I)", h!(vm, a, { let r = vm.alloc("Landroid/graphics/Typeface;")?; vm.xset(r, "style", a[1] as u64); let fam = if a[0] != 0 { vm.xget(a[0], "family") } else { 0 }; vm.xset(r, "family", fam); r as u64 })),
        ("defaultFromStyle", h!(vm, a, { let r = vm.alloc("Landroid/graphics/Typeface;")?; vm.xset(r, "style", a[0] as u64); r as u64 })),
        ("createFromAsset", h!(vm, a, vm.alloc("Landroid/graphics/Typeface;")? as u64)),
        ("createFromFile", h!(vm, a, vm.alloc("Landroid/graphics/Typeface;")? as u64)),
        ("getStyle", h!(vm, a, vm.xget(a[0], "style"))),
        ("isBold", h!(vm, a, vm.xget(a[0], "style") & 1)),
    ]);
    vm.reg("Landroid/graphics/Matrix;", &[
        ("<init>()", h!(vm, a, { set_matrix(vm, a[0], [1., 0., 0., 0., 1., 0., 0., 0., 1.])?; 0 })),
        ("<init>(Landroid/graphics/Matrix;)", h!(vm, a, { let m = matrix_vals(vm, a[1]); set_matrix(vm, a[0], m)?; 0 })),
        ("set", h!(vm, a, { let m = if a[1] != 0 { matrix_vals(vm, a[1]) } else { [1., 0., 0., 0., 1., 0., 0., 0., 1.] }; set_matrix(vm, a[0], m)?; 0 })),
        ("reset", h!(vm, a, { set_matrix(vm, a[0], [1., 0., 0., 0., 1., 0., 0., 0., 1.])?; 0 })),
        ("setTranslate", h!(vm, a, { set_matrix(vm, a[0], [1., 0., f(a, 1), 0., 1., f(a, 2), 0., 0., 1.])?; 0 })),
        ("setScale(FF)", h!(vm, a, { set_matrix(vm, a[0], [f(a, 1), 0., 0., 0., f(a, 2), 0., 0., 0., 1.])?; 0 })),
        ("setScale(FFFF)", h!(vm, a, { let (sx, sy, px, py) = (f(a, 1), f(a, 2), f(a, 3), f(a, 4)); set_matrix(vm, a[0], [sx, 0., px - sx * px, 0., sy, py - sy * py, 0., 0., 1.])?; 0 })),
        ("setRotate(F)", h!(vm, a, { set_matrix(vm, a[0], rot(f(a, 1), 0., 0.))?; 0 })),
        ("setRotate(FFF)", h!(vm, a, { set_matrix(vm, a[0], rot(f(a, 1), f(a, 2), f(a, 3)))?; 0 })),
        ("postTranslate", h!(vm, a, { let m = matrix_vals(vm, a[0]); set_matrix(vm, a[0], mmul([1., 0., f(a, 1), 0., 1., f(a, 2), 0., 0., 1.], m))?; 1 })),
        ("preTranslate", h!(vm, a, { let m = matrix_vals(vm, a[0]); set_matrix(vm, a[0], mmul(m, [1., 0., f(a, 1), 0., 1., f(a, 2), 0., 0., 1.]))?; 1 })),
        ("postScale(FF)", h!(vm, a, { let m = matrix_vals(vm, a[0]); set_matrix(vm, a[0], mmul([f(a, 1), 0., 0., 0., f(a, 2), 0., 0., 0., 1.], m))?; 1 })),
        ("postScale(FFFF)", h!(vm, a, { let m = matrix_vals(vm, a[0]); let (sx, sy, px, py) = (f(a, 1), f(a, 2), f(a, 3), f(a, 4)); set_matrix(vm, a[0], mmul([sx, 0., px - sx * px, 0., sy, py - sy * py, 0., 0., 1.], m))?; 1 })),
        ("preScale(FF)", h!(vm, a, { let m = matrix_vals(vm, a[0]); set_matrix(vm, a[0], mmul(m, [f(a, 1), 0., 0., 0., f(a, 2), 0., 0., 0., 1.]))?; 1 })),
        ("postRotate(F)", h!(vm, a, { let m = matrix_vals(vm, a[0]); set_matrix(vm, a[0], mmul(rot(f(a, 1), 0., 0.), m))?; 1 })),
        ("postRotate(FFF)", h!(vm, a, { let m = matrix_vals(vm, a[0]); set_matrix(vm, a[0], mmul(rot(f(a, 1), f(a, 2), f(a, 3)), m))?; 1 })),
        ("preRotate(F)", h!(vm, a, { let m = matrix_vals(vm, a[0]); set_matrix(vm, a[0], mmul(m, rot(f(a, 1), 0., 0.)))?; 1 })),
        ("preRotate(FFF)", h!(vm, a, { let m = matrix_vals(vm, a[0]); set_matrix(vm, a[0], mmul(m, rot(f(a, 1), f(a, 2), f(a, 3))))?; 1 })),
        ("postConcat", h!(vm, a, { let (m, o) = (matrix_vals(vm, a[0]), matrix_vals(vm, a[1])); set_matrix(vm, a[0], mmul(o, m))?; 1 })),
        ("preConcat", h!(vm, a, { let (m, o) = (matrix_vals(vm, a[0]), matrix_vals(vm, a[1])); set_matrix(vm, a[0], mmul(m, o))?; 1 })),
        ("setConcat", h!(vm, a, { let (m, o) = (matrix_vals(vm, a[1]), matrix_vals(vm, a[2])); set_matrix(vm, a[0], mmul(m, o))?; 1 })),
        ("getValues", h!(vm, a, { let m = matrix_vals(vm, a[0]); let arr = vm.arr_mut(a[1])?; for (i, x) in m.iter().enumerate() { arr.set(i, x.to_bits() as u64); } 0 })),
        ("setValues", h!(vm, a, { let v = pts(vm, a[1], 0, 9)?; let mut m = [0.; 9]; m[..v.len().min(9)].copy_from_slice(&v[..v.len().min(9)]); set_matrix(vm, a[0], m)?; 0 })),
        ("mapPoints([F)", h!(vm, a, { let m = matrix_vals(vm, a[0]); let p = pts(vm, a[1], 0, usize::MAX)?; let arr = vm.arr_mut(a[1])?; for i in 0..p.len() / 2 { let (x, y) = (p[2 * i], p[2 * i + 1]); arr.set(2 * i, (m[0] * x + m[1] * y + m[2]).to_bits() as u64); arr.set(2 * i + 1, (m[3] * x + m[4] * y + m[5]).to_bits() as u64); } 0 })),
        ("mapRect(Landroid/graphics/RectF;)", h!(vm, a, { let m = matrix_vals(vm, a[0]); let r = rectf(vm, a[1]); let c = [(r[0], r[1]), (r[2], r[1]), (r[0], r[3]), (r[2], r[3])].map(|(x, y)| (m[0] * x + m[1] * y + m[2], m[3] * x + m[4] * y + m[5])); let xs = c.map(|p| p.0); let ys = c.map(|p| p.1); set_rect(vm, a[1], xs.iter().cloned().fold(f32::MAX, f32::min), ys.iter().cloned().fold(f32::MAX, f32::min), xs.iter().cloned().fold(f32::MIN, f32::max), ys.iter().cloned().fold(f32::MIN, f32::max)); 1 })),
        ("invert", h!(vm, a, { let m = matrix_vals(vm, a[0]); let det = m[0] * m[4] - m[1] * m[3]; if det.abs() < 1e-9 { 0 } else { let i = [m[4] / det, -m[1] / det, (m[1] * m[5] - m[4] * m[2]) / det, -m[3] / det, m[0] / det, (m[3] * m[2] - m[0] * m[5]) / det, 0., 0., 1.]; set_matrix(vm, a[1], i)?; 1 } })),
        ("isIdentity", h!(vm, a, (matrix_vals(vm, a[0]) == [1., 0., 0., 0., 1., 0., 0., 0., 1.]) as u64)),
        ("setRectToRect", h!(vm, a, { let (s, d) = (rectf(vm, a[1]), rectf(vm, a[2])); let sx = (d[2] - d[0]) / (s[2] - s[0]).max(1e-6); let sy = (d[3] - d[1]) / (s[3] - s[1]).max(1e-6); set_matrix(vm, a[0], [sx, 0., d[0] - s[0] * sx, 0., sy, d[1] - s[1] * sy, 0., 0., 1.])?; 1 })),
    ]);
    vm.reg("Landroid/graphics/Bitmap;", &[
        ("createBitmap(IILandroid/graphics/Bitmap$Config;)", h!(vm, a, { let (w, h) = (a[0] as i32, a[1] as i32); if w <= 0 || h <= 0 || w > 8192 || h > 8192 { return Err(vm.throw("Ljava/lang/IllegalArgumentException;", "width and height must be > 0")) } new_bitmap(vm, Bmp { w, h, src: None, crop: None, ops: vec![], ver: 1, sent: 0, pixels: None, data: None })? as u64 })),
        ("createBitmap(Landroid/util/DisplayMetrics;IILandroid/graphics/Bitmap$Config;)", h!(vm, a, new_bitmap(vm, Bmp { w: a[1] as i32, h: a[2] as i32, src: None, crop: None, ops: vec![], ver: 1, sent: 0, pixels: None, data: None })? as u64)),
        ("createBitmap(Landroid/graphics/Bitmap;)", h!(vm, a, { let b = bmp(vm, a[0])?; new_bitmap(vm, b)? as u64 })),
        ("createBitmap(Landroid/graphics/Bitmap;IIII)", h!(vm, a, { let mut b = bmp(vm, a[0])?; if b.ops.is_empty() { b.crop = Some([a[1] as f32, a[2] as f32, a[3] as f32, a[4] as f32]); b.w = a[3] as i32; b.h = a[4] as i32; new_bitmap(vm, b)? as u64 } else { let src = bitmap_op(vm, a[0])?; new_bitmap(vm, Bmp { w: a[3] as i32, h: a[4] as i32, src: None, crop: None, ops: vec![json!(["bmp", src, [a[1], a[2], a[1] + a[3], a[2] + a[4]], [0, 0, a[3], a[4]], null])], ver: 1, sent: 0, pixels: None, data: None })? as u64 } })),
        ("createBitmap(Landroid/graphics/Bitmap;IIIILandroid/graphics/Matrix;Z)", h!(vm, a, {
            let m = if a[5] != 0 { matrix_vals(vm, a[5]) } else { [1., 0., 0., 0., 1., 0., 0., 0., 1.] };
            let (w, h) = (a[3] as f32, a[4] as f32);
            let c = [(0., 0.), (w, 0.), (0., h), (w, h)].map(|(x, y)| (m[0] * x + m[1] * y + m[2], m[3] * x + m[4] * y + m[5]));
            let (minx, miny) = (c.iter().map(|p| p.0).fold(f32::MAX, f32::min), c.iter().map(|p| p.1).fold(f32::MAX, f32::min));
            let (maxx, maxy) = (c.iter().map(|p| p.0).fold(f32::MIN, f32::max), c.iter().map(|p| p.1).fold(f32::MIN, f32::max));
            let src = bitmap_op(vm, a[0])?;
            let mut sub = src.clone(); sub["crop"] = json!([a[1], a[2], a[3], a[4]]);
            new_bitmap(vm, Bmp { w: (maxx - minx).round().max(1.) as i32, h: (maxy - miny).round().max(1.) as i32, src: None, crop: None, ops: vec![json!(["bmpm", sub, [m[0], m[3], m[1], m[4], m[2] - minx, m[5] - miny], null])], ver: 1, sent: 0, pixels: None, data: None })? as u64
        })),
        ("createBitmap([IIILandroid/graphics/Bitmap$Config;)", h!(vm, a, { let px: Vec<u32> = match vm.arr(a[0])? { Arr::I32(v) => v.iter().map(|x| *x as u32).collect(), _ => vec![] }; let (w, h) = (a[1] as i32, a[2] as i32); let r = new_bitmap(vm, Bmp { w, h, src: None, crop: None, ops: vec![], ver: 1, sent: 0, pixels: Some(px.clone()), data: None })?; if let Some(b) = st(vm).bitmaps.get_mut(&r) { b.ops.push(json!(["pixels", w, h, px])) } r as u64 })),
        ("createScaledBitmap", h!(vm, a, { let mut b = bmp(vm, a[0])?; if b.ops.is_empty() { b.w = a[1] as i32; b.h = a[2] as i32; if b.crop.is_none() { b.crop = None } new_bitmap(vm, b)? as u64 } else { let src = bitmap_op(vm, a[0])?; let (ow, oh) = (b.w, b.h); new_bitmap(vm, Bmp { w: a[1] as i32, h: a[2] as i32, src: None, crop: None, ops: vec![json!(["bmp", src, [0, 0, ow, oh], [0, 0, a[1], a[2]], null])], ver: 1, sent: 0, pixels: None, data: None })? as u64 } })),
        ("getWidth", h!(vm, a, bmp(vm, a[0])?.w as u64)),
        ("getHeight", h!(vm, a, bmp(vm, a[0])?.h as u64)),
        ("getScaledWidth", h!(vm, a, bmp(vm, a[0])?.w as u64)),
        ("getScaledHeight", h!(vm, a, bmp(vm, a[0])?.h as u64)),
        ("getRowBytes", h!(vm, a, (bmp(vm, a[0])?.w * 4) as u64)),
        ("getByteCount", h!(vm, a, { let b = bmp(vm, a[0])?; (b.w * b.h * 4) as u64 })),
        ("getAllocationByteCount", h!(vm, a, { let b = bmp(vm, a[0])?; (b.w * b.h * 4) as u64 })),
        ("getConfig", h!(vm, a, { let c = vm.sym("Landroid/graphics/Bitmap$Config;"); let n = vm.sym("ARGB_8888"); vm.fw_static_get(c, n)? })),
        ("isRecycled", h!(vm, a, 0)),
        ("isMutable", h!(vm, a, 1)),
        ("hasAlpha", h!(vm, a, 1)),
        ("recycle", h!(vm, a, 0)),
        ("setDensity", h!(vm, a, 0)),
        ("getDensity", h!(vm, a, 160)),
        ("setHasAlpha", h!(vm, a, 0)),
        ("prepareToDraw", h!(vm, a, 0)),
        ("eraseColor", h!(vm, a, { if let Some(b) = st(vm).bitmaps.get_mut(&a[0]) { b.ops = vec![json!(["clear"]), json!(["color", css(a[1])])]; b.ver += 1; if let Some(p) = &mut b.pixels { p.fill(a[1]) } } 0 })),
        ("getPixel", h!(vm, a, { let b = bmp(vm, a[0])?; b.pixels.as_ref().and_then(|p| p.get((a[2] as i32 * b.w + a[1] as i32) as usize)).copied().unwrap_or(0) as u64 })),
        ("setPixel", h!(vm, a, { if let Some(b) = st(vm).bitmaps.get_mut(&a[0]) { let (w, h) = (b.w, b.h); let p = b.pixels.get_or_insert_with(|| vec![0; (w * h) as usize]); if let Some(c) = p.get_mut((a[2] as i32 * w + a[1] as i32) as usize) { *c = a[3] } b.ops.push(json!(["rect", a[1], a[2], a[1] + 1, a[2] + 1, {"c": css(a[3])}])); b.ver += 1; } 0 })),
        ("getPixels", h!(vm, a, { let b = bmp(vm, a[0])?; let (off, stride, x, y, w, h) = (a[2] as i32, a[3] as i32, a[4] as i32, a[5] as i32, a[6] as i32, a[7] as i32); let px = b.pixels.clone().unwrap_or_default(); let arr = vm.arr_mut(a[1])?; for j in 0..h { for i in 0..w { let v = px.get(((y + j) * b.w + x + i) as usize).copied().unwrap_or(0); arr.set((off + j * stride + i) as usize, v as u64); } } 0 })),
        ("setPixels", h!(vm, a, { let src: Vec<u32> = match vm.arr(a[1])? { Arr::I32(v) => v.iter().map(|x| *x as u32).collect(), _ => vec![] }; let (off, stride, x, y, w, h) = (a[2] as i32, a[3] as i32, a[4] as i32, a[5] as i32, a[6] as i32, a[7] as i32); if let Some(b) = st(vm).bitmaps.get_mut(&a[0]) { let (bw, bh) = (b.w, b.h); let p = b.pixels.get_or_insert_with(|| vec![0; (bw * bh) as usize]); for j in 0..h { for i in 0..w { if let (Some(s), Some(d)) = (src.get((off + j * stride + i) as usize), p.get_mut(((y + j) * bw + x + i) as usize)) { *d = *s } } } let snapshot = p.clone(); b.ops = vec![json!(["clear"]), json!(["pixels", bw, bh, snapshot])]; b.ver += 1; } 0 })),
        ("copy", h!(vm, a, { let b = bmp(vm, a[0])?; new_bitmap(vm, b)? as u64 })),
        ("extractAlpha", h!(vm, a, { let b = bmp(vm, a[0])?; new_bitmap(vm, b)? as u64 })),
        ("compress", h!(vm, a, { let data = bmp(vm, a[0])?.data.unwrap_or_default(); let _ = (&data, a[3]); 1 })),
        ("sameAs", h!(vm, a, (a[0] == a[1]) as u64)),
        ("copyPixelsToBuffer", h!(vm, a, 0)),
        ("copyPixelsFromBuffer", h!(vm, a, 0)),
    ]);
    vm.reg("Landroid/graphics/BitmapFactory;", &[
        ("decodeResource", h!(vm, a, { let r = bitmap_from_res(vm, a[1])?; if a.len() > 2 && a[2] != 0 && r != 0 { let b = bmp(vm, r)?; vm.xset(a[2], "outWidth", b.w as u64); vm.xset(a[2], "outHeight", b.h as u64); let ss = vm.xget(a[2], "inSampleSize") as i32; if ss > 1 { if let Some(x) = st(vm).bitmaps.get_mut(&r) { x.w /= ss; x.h /= ss; } } if vm.xget(a[2], "inJustDecodeBounds") != 0 { return Ok(0) } } r as u64 })),
        ("decodeStream", h!(vm, a, { let d = vm.vcall(a[0], "readAllBytes", "()[B", &[])? as Ref; let bytes = bytes_of(vm, d)?; let r = bitmap_from_bytes(vm, bytes)?; if a.len() > 2 && a[2] != 0 && r != 0 { let b = bmp(vm, r)?; vm.xset(a[2], "outWidth", b.w as u64); vm.xset(a[2], "outHeight", b.h as u64); if vm.xget(a[2], "inJustDecodeBounds") != 0 { return Ok(0) } } r as u64 })),
        ("decodeByteArray", h!(vm, a, { let b = bytes_of(vm, a[0])?; let (o, n) = (a[1] as usize, a[2] as usize); let slice = b.get(o..o + n).unwrap_or(&[]).to_vec(); bitmap_from_bytes(vm, slice)? as u64 })),
        ("decodeFile", h!(vm, a, { let p = sarg(vm, a[0])?; match super::jlib2::read_file(vm, &p) { Some(d) => bitmap_from_bytes(vm, d)? as u64, None => 0 } })),
    ]);
    vm.reg("Landroid/graphics/BitmapFactory$Options;", &[("<init>", h!(vm, a, { vm.xset(a[0], "inSampleSize", 1); 0 }))]);
    // drawables
    vm.reg("Landroid/graphics/drawable/Drawable;", &[
        ("setBounds(IIII)", h!(vm, a, { dd(vm, a[0])?.bounds = [a[1] as i32 as f32, a[2] as i32 as f32, a[3] as i32 as f32, a[4] as i32 as f32]; 0 })),
        ("setBounds(Landroid/graphics/Rect;)", h!(vm, a, { let r = rectf(vm, a[1]); dd(vm, a[0])?.bounds = r; 0 })),
        ("getBounds", h!(vm, a, { let b = dd(vm, a[0])?.bounds; new_rect(vm, false, b)? as u64 })),
        ("copyBounds", h!(vm, a, { let b = dd(vm, a[0])?.bounds; new_rect(vm, false, b)? as u64 })),
        ("getIntrinsicWidth", h!(vm, a, dd(vm, a[0])?.w as u32 as u64)),
        ("getIntrinsicHeight", h!(vm, a, dd(vm, a[0])?.h as u32 as u64)),
        ("getMinimumWidth", h!(vm, a, dd(vm, a[0])?.w.max(0) as u64)),
        ("getMinimumHeight", h!(vm, a, dd(vm, a[0])?.h.max(0) as u64)),
        ("draw", h!(vm, a, {
            let (src, color, b, bm, al, rad) = { let d = dd(vm, a[0])?; (d.src.clone(), d.color, d.bounds, d.bmp, d.alpha, d.radius) };
            if bm != 0 { let o = bitmap_op(vm, bm)?; op(vm, a[1], json!(["bmp", o, null, b, {"al": al}]))?; }
            else if let Some(s) = src { op(vm, a[1], json!(["bmp", {"src": s}, null, b, {"al": al}]))?; }
            else if let Some(c) = color { if rad > 0. { op(vm, a[1], json!(["rrect", b[0], b[1], b[2], b[3], rad, rad, {"c": css(c)}]))?; } else { op(vm, a[1], json!(["rect", b[0], b[1], b[2], b[3], {"c": css(c)}]))?; } }
            0
        })),
        ("setAlpha", h!(vm, a, { dd(vm, a[0])?.alpha = a[1] as u8; 0 })),
        ("getAlpha", h!(vm, a, dd(vm, a[0])?.alpha as u64)),
        ("setColorFilter", h!(vm, a, 0)),
        ("setTint", h!(vm, a, 0)),
        ("setTintList", h!(vm, a, 0)),
        ("setTintMode", h!(vm, a, 0)),
        ("mutate", h!(vm, a, a[0] as u64)),
        ("setCallback", h!(vm, a, 0)),
        ("invalidateSelf", h!(vm, a, 0)),
        ("setState", h!(vm, a, 0)),
        ("getState", h!(vm, a, vm.new_array("[I", 0)? as u64)),
        ("setLevel", h!(vm, a, 0)),
        ("setVisible", h!(vm, a, 0)),
        ("getOpacity", h!(vm, a, u32::MAX as u64 - 2)),
        ("getConstantState", h!(vm, a, 0)),
        ("setFilterBitmap", h!(vm, a, 0)),
        ("setDither", h!(vm, a, 0)),
        ("setAutoMirrored", h!(vm, a, 0)),
        ("getCurrent", h!(vm, a, a[0] as u64)),
        ("getPadding", h!(vm, a, 0)),
        ("createFromStream", h!(vm, a, 0)),
    ]);
    vm.reg("Landroid/graphics/drawable/ColorDrawable;", &[("<init>", h!(vm, a, { let c = if a.len() > 1 { Some(a[1]) } else { None }; vm.om(a[0])?.n = Native::Host(Box::new(DrawD { src: None, color: c, bounds: [0.; 4], w: -1, h: -1, bmp: 0, alpha: 255, radius: 0. })); 0 })), ("setColor", h!(vm, a, { dd(vm, a[0])?.color = Some(a[1]); 0 })), ("getColor", h!(vm, a, dd(vm, a[0])?.color.unwrap_or(0) as u64))]);
    vm.reg("Landroid/graphics/drawable/BitmapDrawable;", &[("<init>", h!(vm, a, { let b = *a.last().unwrap(); let (w, h) = if b != 0 && st(vm).bitmaps.contains_key(&b) { let x = bmp(vm, b)?; (x.w, x.h) } else { (-1, -1) }; vm.om(a[0])?.n = Native::Host(Box::new(DrawD { src: None, color: None, bounds: [0.; 4], w, h, bmp: if w > 0 { b } else { 0 }, alpha: 255, radius: 0. })); 0 })), ("getBitmap", h!(vm, a, { let b = dd(vm, a[0])?.bmp; if b != 0 { b as u64 } else { let src = dd(vm, a[0])?.src.clone(); let (w, h) = { let d = dd(vm, a[0])?; (d.w.max(1), d.h.max(1)) }; let r = new_bitmap(vm, Bmp { w, h, src, crop: None, ops: vec![], ver: 0, sent: 0, pixels: None, data: None })?; dd(vm, a[0])?.bmp = r; r as u64 } })), ("setAntiAlias", h!(vm, a, 0)), ("setTileModeXY", h!(vm, a, 0)), ("setGravity", h!(vm, a, 0))]);
    vm.reg("Landroid/graphics/drawable/GradientDrawable;", &[
        ("<init>", h!(vm, a, { dd(vm, a[0])?; if a.len() > 2 { let c = match vm.arr(a[2]) { Ok(Arr::I32(v)) => v.first().map(|x| *x as u32), _ => None }; dd(vm, a[0])?.color = c; } 0 })),
        ("setColor(I)", h!(vm, a, { dd(vm, a[0])?.color = Some(a[1]); vm.xset(a[0], "gcolor", a[1] as u64); 0 })),
        ("setColors", h!(vm, a, { let c = match vm.arr(a[1]) { Ok(Arr::I32(v)) => v.first().map(|x| *x as u32), _ => None }; dd(vm, a[0])?.color = c; 0 })),
        ("setCornerRadius", h!(vm, a, { dd(vm, a[0])?.radius = f(a, 1); 0 })),
        ("setCornerRadii", h!(vm, a, { let r = pts(vm, a[1], 0, 1)?.first().copied().unwrap_or(0.); dd(vm, a[0])?.radius = r; 0 })),
        ("setStroke", h!(vm, a, 0)),
        ("setShape", h!(vm, a, { if a[1] == 1 { dd(vm, a[0])?.radius = 9999.; } 0 })),
        ("setSize", h!(vm, a, { let d = dd(vm, a[0])?; d.w = a[1] as i32; d.h = a[2] as i32; 0 })),
        ("setGradientType", h!(vm, a, 0)),
        ("setOrientation", h!(vm, a, 0)),
        ("setGradientRadius", h!(vm, a, 0)),
    ]);
    vm.reg("Landroid/graphics/drawable/StateListDrawable;", &[("addState", h!(vm, a, { let src = vm.host::<DrawD>(a[2]).map(|x| (x.src.clone(), x.color)); if let Some((s, c)) = src { let d = dd(vm, a[0])?; if d.src.is_none() && d.color.is_none() { d.src = s; d.color = c; } } 0 }))]);
    vm.reg("Landroid/graphics/drawable/AnimationDrawable;", &[("start", h!(vm, a, 0)), ("stop", h!(vm, a, 0)), ("isRunning", h!(vm, a, 0)), ("addFrame", h!(vm, a, 0)), ("setOneShot", h!(vm, a, 0))]);
    // shaders, filters, effects
    vm.reg("Landroid/graphics/LinearGradient;", &[("<init>", h!(vm, a, {
        vm.xset(a[0], "kind", 1);
        for (i, k) in ["x0", "y0", "x1", "y1"].iter().enumerate() { vm.xset(a[0], k, a[1 + i] as u64) }
        let desc = vm.name(vm.cur.2).to_string();
        if desc.starts_with("(FFFF[I") { vm.xset(a[0], "colors", a[5] as u64); vm.xset(a[0], "pos", a[6] as u64); } else { vm.xset(a[0], "c0", a[5] as u64); vm.xset(a[0], "c1", a[6] as u64); }
        0
    }))]);
    vm.reg("Landroid/graphics/RadialGradient;", &[("<init>", h!(vm, a, {
        vm.xset(a[0], "kind", 2);
        for (i, k) in ["x0", "y0", "r"].iter().enumerate() { vm.xset(a[0], k, a[1 + i] as u64) }
        let desc = vm.name(vm.cur.2).to_string();
        if desc.starts_with("(FFF[I") { vm.xset(a[0], "colors", a[4] as u64); vm.xset(a[0], "pos", a[5] as u64); } else { vm.xset(a[0], "c0", a[4] as u64); vm.xset(a[0], "c1", a[5] as u64); }
        0
    }))]);
    vm.reg("Landroid/graphics/SweepGradient;", &[("<init>", h!(vm, a, { vm.xset(a[0], "kind", 4); vm.xset(a[0], "x0", a[1] as u64); vm.xset(a[0], "y0", a[2] as u64); if vm.name(vm.cur.2).starts_with("(FF[I") { vm.xset(a[0], "colors", a[3] as u64); } else { vm.xset(a[0], "c0", a[3] as u64); vm.xset(a[0], "c1", a[4] as u64); } 0 }))]);
    vm.reg("Landroid/graphics/BitmapShader;", &[("<init>", h!(vm, a, { vm.xset(a[0], "kind", 3); vm.xset(a[0], "bmp", a[1] as u64); 0 }))]);
    vm.reg("Landroid/graphics/Shader;", &[("setLocalMatrix", h!(vm, a, 0))]);
    vm.reg("Landroid/graphics/PorterDuffColorFilter;", &[("<init>", h!(vm, a, { vm.xset(a[0], "color", a[1] as u64); 0 }))]);
    vm.reg("Landroid/graphics/LightingColorFilter;", &[("<init>", h!(vm, a, 0))]);
    vm.reg("Landroid/graphics/ColorMatrixColorFilter;", &[("<init>", h!(vm, a, 0))]);
    vm.reg("Landroid/graphics/ColorMatrix;", &[("<init>", h!(vm, a, 0)), ("setSaturation", h!(vm, a, 0)), ("setScale", h!(vm, a, 0))]);
    vm.reg("Landroid/graphics/PorterDuffXfermode;", &[("<init>", h!(vm, a, { let n = vm.st(vm.xget(a[1], "name") as Ref); let m = match n.as_str() { "CLEAR" => 1, "SRC" => 2, "DST_OUT" => 3, "SRC_IN" => 4, "DST_IN" => 5, "XOR" => 6, "SRC_ATOP" => 7, "MULTIPLY" => 8, "SCREEN" => 9, "ADD" => 10, "DST_OVER" => 11, _ => 0 }; vm.xset(a[0], "mode", m); 0 }))]);
    vm.reg("Landroid/graphics/DashPathEffect;", &[("<init>", h!(vm, a, { vm.xset(a[0], "intervals", a[1] as u64); 0 }))]);
    vm.reg("Landroid/graphics/CornerPathEffect;", &[("<init>", h!(vm, a, 0))]);
    vm.reg("Landroid/graphics/BlurMaskFilter;", &[("<init>", h!(vm, a, 0))]);
    vm.reg("Landroid/graphics/Camera;", &[("<init>", h!(vm, a, 0)), ("save", h!(vm, a, 0)), ("restore", h!(vm, a, 0)), ("rotateX", h!(vm, a, 0)), ("rotateY", h!(vm, a, 0)), ("rotateZ", h!(vm, a, 0)), ("translate", h!(vm, a, 0)), ("getMatrix", h!(vm, a, { set_matrix(vm, a[1], [1., 0., 0., 0., 1., 0., 0., 0., 1.])?; 0 })), ("applyToCanvas", h!(vm, a, 0))]);
    // SurfaceView / SurfaceHolder
    vm.reg("Landroid/view/SurfaceView;", &[
        ("getHolder", h!(vm, a, surface_holder(vm, a[0])? as u64)),
        ("setZOrderOnTop", h!(vm, a, 0)),
        ("setZOrderMediaOverlay", h!(vm, a, 0)),
        ("setSecure", h!(vm, a, 0)),
    ]);
    vm.reg("Landroid/view/SurfaceHolder;", &[
        ("addCallback", h!(vm, a, { vm.xset(a[0], "cb", a[1] as u64); let view = vm.xget(a[0], "view") as Ref; if view != 0 { surface_ready(vm, view)?; } 0 })),
        ("removeCallback", h!(vm, a, { vm.xset(a[0], "cb", 0); 0 })),
        ("lockCanvas()", h!(vm, a, { let view = vm.xget(a[0], "view") as Ref; lock(vm, view)? as u64 })),
        ("lockCanvas(Landroid/graphics/Rect;)", h!(vm, a, { let view = vm.xget(a[0], "view") as Ref; lock(vm, view)? as u64 })),
        ("lockHardwareCanvas", h!(vm, a, { let view = vm.xget(a[0], "view") as Ref; lock(vm, view)? as u64 })),
        ("unlockCanvasAndPost", h!(vm, a, {
            let view = vm.xget(a[0], "view") as Ref;
            let ops = take_ops(vm, a[1]);
            if let Some(x) = st(vm).views.get_mut(&view) { x.draws = ops; x.dirty = false; }
            st(vm).frame = true;
            st(vm).frame_count += 1;
            if vm.can_yield() { vm.yield_req = true }
            0
        })),
        ("getSurface", h!(vm, a, { let r = vm.alloc("Landroid/view/Surface;")?; vm.xset(r, "view", vm.xget(a[0], "view")); r as u64 })),
        ("getSurfaceFrame", h!(vm, a, { let view = vm.xget(a[0], "view") as Ref; let (w, h) = vget(vm, view).map(|x| (x.rect[2], x.rect[3])).unwrap_or((0., 0.)); new_rect(vm, false, [0., 0., w, h])? as u64 })),
        ("setFormat", h!(vm, a, 0)),
        ("setFixedSize", h!(vm, a, 0)),
        ("setKeepScreenOn", h!(vm, a, 0)),
        ("setType", h!(vm, a, 0)),
        ("setSizeFromLayout", h!(vm, a, 0)),
        ("isCreating", h!(vm, a, 0)),
    ]);
    vm.reg("Landroid/view/Surface;", &[("isValid", h!(vm, a, { let view = vm.xget(a[0], "view") as Ref; vget(vm, view).is_some_and(|x| x.rect[2] > 0.) as u64 })), ("release", h!(vm, a, 0))]);
}
fn text_of(vm: &mut Vm, r: Ref) -> VR<String> {
    if r == 0 {
        return Ok("null".into());
    }
    tostring(vm, r)
}
fn text_width(s: &str, p: &PaintD) -> f32 {
    let mut wsum = 0.;
    for c in s.chars() {
        wsum += match c {
            'i' | 'l' | 'j' | '\'' | '|' | '.' | ',' | ':' | ';' | '!' => 0.28,
            'f' | 't' | 'r' | ' ' | 'I' | '(' | ')' | '[' | ']' => 0.36,
            'm' | 'w' | 'M' | 'W' => 0.84,
            '0'..='9' => 0.56,
            c if c.is_uppercase() => 0.66,
            c if (c as u32) > 0x2e80 => 1.0,
            _ => 0.54,
        };
    }
    wsum * p.size * if p.bold { 1.06 } else { 1. } * p.scale_x
}
fn hsv(alpha: u32, v: Vec<f32>) -> u32 {
    let (h, s, vv) = (v.first().copied().unwrap_or(0.).rem_euclid(360.) / 60., v.get(1).copied().unwrap_or(0.).clamp(0., 1.), v.get(2).copied().unwrap_or(0.).clamp(0., 1.));
    let ch = |n: f32| {
        let k = (n + h) % 6.;
        (255. * vv * (1. - s * k.min(4. - k).clamp(0., 1.))).round() as u32
    };
    (alpha << 24) | (ch(5.) << 16) | (ch(3.) << 8) | ch(1.)
}
fn offset_cmd(c: Value, dx: f32, dy: f32) -> Value {
    let Some(a) = c.as_array() else { return c };
    let k = a.first().and_then(|x| x.as_str()).unwrap_or("");
    let mut out = vec![json!(k)];
    let nums: Vec<f64> = a.iter().skip(1).filter_map(|x| x.as_f64()).collect();
    let n = match k {
        "M" | "L" | "Q" | "C" | "R" | "O" | "RR" | "A" => if k == "RR" { 4 } else if k == "A" { 4 } else { nums.len() },
        _ => 0,
    };
    for (i, x) in nums.iter().enumerate() {
        out.push(json!(if i < n { x + if i % 2 == 0 { dx as f64 } else { dy as f64 } } else { *x }));
    }
    if k == "A" {
        out.push(a.last().cloned().unwrap_or(json!(false)));
    }
    Value::Array(out)
}
fn transform_cmd(c: Value, m: &[f32; 9]) -> Value {
    let Some(a) = c.as_array() else { return c };
    let k = a.first().and_then(|x| x.as_str()).unwrap_or("");
    if !matches!(k, "M" | "L" | "Q" | "C") {
        return c;
    }
    let nums: Vec<f32> = a.iter().skip(1).filter_map(|x| x.as_f64()).map(|x| x as f32).collect();
    let mut out = vec![json!(k)];
    for p in nums.chunks(2) {
        if p.len() == 2 {
            out.push(json!(m[0] * p[0] + m[1] * p[1] + m[2]));
            out.push(json!(m[3] * p[0] + m[4] * p[1] + m[5]));
        }
    }
    Value::Array(out)
}
pub fn surface_holder(vm: &mut Vm, view: Ref) -> VR<Ref> {
    let x = v(vm, view)?;
    if x.surface != 0 {
        return Ok(x.surface);
    }
    x.custom = true;
    let hd = vm.alloc("Landroid/view/SurfaceHolder;")?;
    vm.xset(hd, "view", view as u64);
    v(vm, view)?.surface = hd;
    Ok(hd)
}
/// Deliver surfaceCreated/surfaceChanged once a surface view has a size.
pub fn surface_ready(vm: &mut Vm, view: Ref) -> VR<()> {
    let hd = v(vm, view)?.surface;
    let cb = vm.xget(hd, "cb") as Ref;
    let (w, h) = vget(vm, view).map(|x| (x.rect[2] as u32, x.rect[3] as u32)).unwrap_or((0, 0));
    if cb == 0 || w == 0 || vm.xget(hd, "created") == (w as u64) << 32 | h as u64 {
        return Ok(());
    }
    let first = vm.xget(hd, "created") == 0;
    vm.xset(hd, "created", (w as u64) << 32 | h as u64);
    if first {
        vm.vcall(cb, "surfaceCreated", "(Landroid/view/SurfaceHolder;)V", &[hd])?;
    }
    vm.vcall(cb, "surfaceChanged", "(Landroid/view/SurfaceHolder;III)V", &[hd, 1, w, h])?;
    Ok(())
}
fn lock(vm: &mut Vm, view: Ref) -> VR<Ref> {
    if vget(vm, view).is_none_or(|x| x.rect[2] <= 0.) {
        return Ok(0);
    }
    canvas_for(vm, view)
}
