//! Context, Activity, Intent, preferences, Handler/Looper, Toast, dialogs,
//! sensors, audio, animations, assets and the consent-gated network layer.
use super::droid::*;
use super::jlib::*;
use super::vm::{Arr, Native, Ref, Vm, VR};
use serde_json::{json, Value};
use std::collections::BTreeMap;

fn w(a: &[u32], i: usize) -> u64 {
    a[i] as u64 | ((*a.get(i + 1).unwrap_or(&0) as u64) << 32)
}
fn f(a: &[u32], i: usize) -> f32 {
    f32::from_bits(a[i])
}
fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

// ---------- preferences ----------
fn prefs_name(vm: &mut Vm, r: Ref) -> String {
    let n = vm.xget(r, "prefname") as Ref;
    if n != 0 {
        vm.st(n)
    } else {
        format!("{}_preferences", st(vm).package)
    }
}
pub fn prefs_get<'a>(vm: &'a mut Vm, file: &str) -> &'a mut BTreeMap<String, PVal> {
    st(vm).prefs.entry(file.to_string()).or_default()
}
pub fn save_blob(d: &mut Droid) -> Value {
    let mut prefs = serde_json::Map::new();
    for (file, m) in &d.prefs {
        let mut o = serde_json::Map::new();
        for (k, v) in m {
            o.insert(
                k.clone(),
                match v {
                    PVal::I(x) => json!({"i": x}),
                    PVal::L(x) => json!({"l": x.to_string()}),
                    PVal::F(x) => json!({"f": x}),
                    PVal::B(x) => json!({"b": x}),
                    PVal::S(x) => json!({"s": x}),
                    PVal::Set(x) => json!({"t": x}),
                },
            );
        }
        prefs.insert(file.clone(), Value::Object(o));
    }
    let files: serde_json::Map<String, Value> = d.files.map.iter().filter(|(_, v)| v.len() < 1 << 20).map(|(k, v)| (k.clone(), json!(b64(v)))).collect();
    let dbs: serde_json::Map<String, Value> = d.dbs.iter().map(|(k, v)| (k.clone(), v.dump())).collect();
    json!({"p": prefs, "f": files, "d": dbs})
}
pub fn restore_saved(vm: &mut Vm, text: &str) {
    let Ok(v): Result<Value, _> = serde_json::from_str(text) else { return };
    let d = st(vm);
    if let Some(p) = v.get("p").and_then(|x| x.as_object()) {
        for (file, m) in p.iter().take(64) {
            let mut out = BTreeMap::new();
            for (k, val) in m.as_object().into_iter().flatten().take(4000) {
                let pv = if let Some(x) = val.get("i").and_then(|x| x.as_i64()) {
                    PVal::I(x as i32)
                } else if let Some(x) = val.get("l").and_then(|x| x.as_str()) {
                    PVal::L(x.parse().unwrap_or(0))
                } else if let Some(x) = val.get("f").and_then(|x| x.as_f64()) {
                    PVal::F(x as f32)
                } else if let Some(x) = val.get("b").and_then(|x| x.as_bool()) {
                    PVal::B(x)
                } else if let Some(x) = val.get("s").and_then(|x| x.as_str()) {
                    PVal::S(x.to_string())
                } else if let Some(x) = val.get("t").and_then(|x| x.as_array()) {
                    PVal::Set(x.iter().filter_map(|y| y.as_str().map(String::from)).collect())
                } else {
                    continue;
                };
                out.insert(k.clone(), pv);
            }
            d.prefs.insert(file.clone(), out);
        }
    }
    if let Some(fs) = v.get("f").and_then(|x| x.as_object()) {
        for (k, val) in fs.iter().take(2000) {
            if let Some(s) = val.as_str() {
                d.files.map.insert(k.clone(), unb64(s));
            }
        }
    }
    if let Some(dbs) = v.get("d").and_then(|x| x.as_object()) {
        for (k, val) in dbs.iter().take(16) {
            if let Some(db) = super::sqlite::Db::load(val) {
                d.dbs.insert(k.clone(), db);
            }
        }
    }
}
fn b64(v: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(v.len().div_ceil(3) * 4);
    for c in v.chunks(3) {
        let b = [c[0], *c.get(1).unwrap_or(&0), *c.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        for i in 0..4 {
            if i <= c.len() {
                out.push(T[((n >> (18 - 6 * i)) & 63) as usize] as char)
            } else {
                out.push('=')
            }
        }
    }
    out
}
fn unb64(s: &str) -> Vec<u8> {
    let val = |c: u8| -> i32 {
        match c {
            b'A'..=b'Z' => (c - b'A') as i32,
            b'a'..=b'z' => (c - b'a' + 26) as i32,
            b'0'..=b'9' => (c - b'0' + 52) as i32,
            b'+' => 62,
            b'/' => 63,
            _ => -1,
        }
    };
    let bytes: Vec<i32> = s.bytes().map(val).filter(|x| *x >= 0).collect();
    let mut out = vec![];
    for c in bytes.chunks(4) {
        let n = c.iter().enumerate().fold(0u32, |acc, (i, x)| acc | ((*x as u32) << (18 - 6 * i)));
        for i in 0..c.len().saturating_sub(1) {
            out.push((n >> (16 - 8 * i)) as u8)
        }
    }
    out
}

pub fn new_intent(vm: &mut Vm, class: &str) -> VR<Ref> {
    let r = vm.alloc("Landroid/content/Intent;")?;
    let s = vm.str(class)?;
    vm.xset(r, "cls", s as u64);
    Ok(r)
}
pub fn resources_obj(vm: &mut Vm) -> VR<Ref> {
    let d = st(vm);
    if d.ctx_res != 0 {
        return Ok(d.ctx_res);
    }
    let r = vm.alloc("Landroid/content/res/Resources;")?;
    st(vm).ctx_res = r;
    Ok(r)
}
pub fn editable(vm: &mut Vm, view: Ref) -> VR<Ref> {
    let text = v(vm, view)?.text.clone();
    let r = vm.alloc("Landroid/text/SpannableStringBuilder;")?;
    vm.om(r)?.n = Native::Sb(text);
    vm.xset(r, "view", view as u64);
    Ok(r)
}
fn sync_editable(vm: &mut Vm, r: Ref) -> VR<()> {
    let view = vm.xget(r, "view") as Ref;
    if view == 0 {
        return Ok(());
    }
    let s = vm.st(r);
    v(vm, view)?.text = s;
    Ok(())
}
pub fn motion_event(vm: &mut Vm, action: i32, x: f32, y: f32, pointer: i32) -> VR<Ref> {
    let r = vm.alloc("Landroid/view/MotionEvent;")?;
    vm.xset(r, "action", action as u32 as u64);
    vm.xset(r, "x", x.to_bits() as u64);
    vm.xset(r, "y", y.to_bits() as u64);
    vm.xset(r, "rx", x.to_bits() as u64);
    vm.xset(r, "ry", y.to_bits() as u64);
    vm.xset(r, "p", pointer as u64);
    vm.xset(r, "t", now() as u64);
    Ok(r)
}
pub fn offset_event(vm: &mut Vm, ev: Ref, dx: f32, dy: f32) {
    for (k, d) in [("x", dx), ("y", dy)] {
        let v = f32::from_bits(vm.xget(ev, k) as u32) + d;
        vm.xset(ev, k, v.to_bits() as u64);
    }
}
pub fn key_event(vm: &mut Vm, action: i32, code: i32) -> VR<Ref> {
    let r = vm.alloc("Landroid/view/KeyEvent;")?;
    vm.xset(r, "action", action as u32 as u64);
    vm.xset(r, "code", code as u32 as u64);
    vm.xset(r, "t", now() as u64);
    Ok(r)
}
pub fn sensor_event(vm: &mut Vm, kind: i32, v3: [f32; 3]) -> VR<Ref> {
    let r = vm.alloc("Landroid/hardware/SensorEvent;")?;
    let arr = vm.new_array("[F", 3)?;
    {
        let a = vm.arr_mut(arr)?;
        for (i, x) in v3.iter().enumerate() {
            a.set(i, x.to_bits() as u64);
        }
    }
    vm.xset(r, "values", arr as u64);
    let s = vm.alloc("Landroid/hardware/Sensor;")?;
    vm.xset(s, "type", kind as u32 as u64);
    vm.xset(r, "sensor", s as u64);
    vm.xset(r, "timestamp", (now() * 1_000_000) as u64);
    vm.xset(r, "accuracy", 3);
    Ok(r)
}
pub fn apply_params(vm: &mut Vm, view: Ref, p: Ref) -> VR<()> {
    if p == 0 {
        return Ok(());
    }
    let g = |vm: &mut Vm, k: &str| vm.xget(p, k) as u32 as i32;
    let (wd, ht) = (g(vm, "width"), g(vm, "height"));
    let x = v(vm, view)?;
    if wd != 0 {
        x.lw = if wd == -2 { -2 } else { wd }
    }
    if ht != 0 {
        x.lh = if ht == -2 { -2 } else { ht }
    }
    let wt = f32::from_bits(vm.xget(p, "weight") as u32);
    if wt.is_finite() && wt > 0. {
        v(vm, view)?.weight = wt
    }
    let m = ["leftMargin", "topMargin", "rightMargin", "bottomMargin"].map(|k| vm.xget(p, k) as u32 as i32);
    if m != [0; 4] {
        v(vm, view)?.margin = m
    }
    let grav = vm.xget(p, "gravity") as u32 as i32;
    if grav != 0 {
        v(vm, view)?.lgravity = grav
    }
    let rules = vm.xget(p, "rules") as Ref;
    if rules != 0 {
        let items = list(vm, rules)?.clone();
        let mut out = vec![];
        for it in items {
            let packed = prim(vm, it).unwrap_or(0);
            let verb = (packed >> 16) as u8;
            let anchor = (packed & 0xffff) as u16;
            out.push((verb, if anchor == 0xffff { -1 } else { anchor as i32 }));
        }
        v(vm, view)?.rules = out;
    }
    vm.xset(p, "__view", view as u64);
    Ok(())
}
pub fn params_sync(vm: &mut Vm, p: Ref) -> VR<()> {
    let view = vm.xget(p, "__view") as Ref;
    if view != 0 {
        apply_params(vm, view, p)?;
    }
    Ok(())
}
pub fn start_view_anim(vm: &mut Vm, view: Ref, anim: Ref) -> VR<()> {
    if anim == 0 {
        return Ok(());
    }
    vm.xset(anim, "view", view as u64);
    vm.xset(anim, "start", now() as u64);
    st(vm).anims.push(anim);
    add_task(vm, TaskKind::Anim(anim), 16, Some(16), view);
    let l = vm.xget(anim, "listener") as Ref;
    if l != 0 {
        vm.vcall(l, "onAnimationStart", "(Landroid/view/animation/Animation;)V", &[anim])?;
    }
    Ok(())
}
pub fn view_animator(vm: &mut Vm, view: Ref) -> VR<Ref> {
    let r = vm.alloc("Landroid/view/ViewPropertyAnimator;")?;
    vm.xset(r, "view", view as u64);
    vm.xset(r, "dur", 300);
    Ok(r)
}
struct Snap([f32; 6]);
impl Snap {
    fn get(&self, k: &str) -> f32 {
        let i = ["from", "to", "fx", "tx", "fy", "ty"].iter().position(|x| *x == k).unwrap_or(0);
        self.0[i]
    }
}
pub fn anim_step(vm: &mut Vm, a: Ref) -> VR<()> {
    let view = vm.xget(a, "view") as Ref;
    let start = vm.xget(a, "start") as i64;
    let dur = (vm.xget(a, "dur") as i64).max(1);
    let t = ((now() - start) as f32 / dur as f32).clamp(0., 1.);
    let cls = vm.class_name_of(a);
    let g = |vm: &Vm, k: &str| f32::from_bits(vm.xget(a, k) as u32);
    if view != 0 {
        let snap = Snap(["from", "to", "fx", "tx", "fy", "ty"].map(|k| g(vm, k)));
        let x = v(vm, view)?;
        let g = |_: &(), k: &str| snap.get(k);
        let vm = &();
        if cls.contains("Alpha") {
            x.alpha = g(vm, "from") + (g(vm, "to") - g(vm, "from")) * t
        } else if cls.contains("Translate") {
            x.tx = g(vm, "fx") + (g(vm, "tx") - g(vm, "fx")) * t;
            x.ty = g(vm, "fy") + (g(vm, "ty") - g(vm, "fy")) * t;
        } else if cls.contains("Rotate") {
            x.rot = g(vm, "from") + (g(vm, "to") - g(vm, "from")) * t
        } else if cls.contains("Scale") {
            x.scale = [g(vm, "fx") + (g(vm, "tx") - g(vm, "fx")) * t, g(vm, "fy") + (g(vm, "ty") - g(vm, "fy")) * t]
        }
    }
    // ValueAnimator updates
    if vm.xget(a, "isvalue") != 0 {
        let (from, to) = (g(vm, "from"), g(vm, "to"));
        let cur = from + (to - from) * t;
        vm.xset(a, "cur", cur.to_bits() as u64);
        let l = vm.xget(a, "update") as Ref;
        if l != 0 {
            vm.vcall(l, "onAnimationUpdate", "(Landroid/animation/ValueAnimator;)V", &[a])?;
        }
    }
    if t >= 1. {
        cancel_task(vm, a);
        st(vm).anims.retain(|x| *x != a);
        let rep = vm.xget(a, "repeat") as i32;
        if rep != 0 {
            vm.xset(a, "start", now() as u64);
            add_task(vm, TaskKind::Anim(a), 16, Some(16), view);
            if rep > 0 {
                vm.xset(a, "repeat", (rep - 1) as u32 as u64)
            }
            let l = vm.xget(a, "listener") as Ref;
            if l != 0 {
                vm.vcall(l, "onAnimationRepeat", "(Landroid/view/animation/Animation;)V", &[a])?;
            }
            return Ok(());
        }
        for key in ["listener", "alistener"] {
            let l = vm.xget(a, key) as Ref;
            if l != 0 {
                let m = if key == "listener" { "onAnimationEnd" } else { "onAnimationEnd" };
                let d = if vm.guest_method(l, m, "(Landroid/animation/Animator;)V").is_some() { "(Landroid/animation/Animator;)V" } else { "(Landroid/view/animation/Animation;)V" };
                vm.vcall(l, m, d, &[a])?;
            }
        }
        let end = vm.xget(a, "endaction") as Ref;
        if end != 0 {
            vm.vcall(end, "run", "()V", &[])?;
        }
    }
    st(vm).frame = true;
    Ok(())
}
pub fn static_field(vm: &mut Vm, cls: &str, name: &str) -> VR<u64> {
    Ok(match (cls, name) {
        ("Landroid/os/Environment;", _) => 0,
        ("Landroid/view/ViewGroup$LayoutParams;", "MATCH_PARENT" | "FILL_PARENT") => (-1i32) as u32 as u64,
        ("Landroid/view/ViewGroup$LayoutParams;", "WRAP_CONTENT") => (-2i32) as u32 as u64,
        ("Landroid/graphics/Color;", _) => match name {
            "BLACK" => 0xff000000,
            "WHITE" => 0xffffffff,
            "RED" => 0xffff0000,
            "GREEN" => 0xff00ff00,
            "BLUE" => 0xff0000ff,
            "YELLOW" => 0xffffff00,
            "CYAN" => 0xff00ffff,
            "MAGENTA" => 0xffff00ff,
            "GRAY" => 0xff888888,
            "LTGRAY" => 0xffcccccc,
            "DKGRAY" => 0xff444444,
            "TRANSPARENT" => 0,
            _ => 0xff000000,
        },
        _ => 0,
    })
}
pub fn field_default(vm: &mut Vm, o: Ref, cls: &str, name: &str) -> VR<u64> {
    Ok(match (cls, name) {
        ("Landroid/util/DisplayMetrics;", "density" | "scaledDensity") => 1f32.to_bits() as u64,
        ("Landroid/util/DisplayMetrics;", "densityDpi") => 160,
        ("Landroid/util/DisplayMetrics;", "widthPixels") => st(vm).w as u64,
        ("Landroid/util/DisplayMetrics;", "heightPixels") => st(vm).h as u64,
        ("Landroid/util/DisplayMetrics;", "xdpi" | "ydpi") => 160f32.to_bits() as u64,
        ("Landroid/content/res/Configuration;", "orientation") => if st(vm).w > st(vm).h { 2 } else { 1 },
        ("Landroid/content/res/Configuration;", "screenWidthDp") => st(vm).w as u64,
        ("Landroid/content/res/Configuration;", "screenHeightDp") => st(vm).h as u64,
        ("Landroid/content/res/Configuration;", "densityDpi") => 160,
        ("Landroid/content/res/Configuration;", "fontScale") => 1f32.to_bits() as u64,
        ("Landroid/content/res/Configuration;", "uiMode") => 0x11,
        ("Landroid/content/res/Configuration;", "smallestScreenWidthDp") => st(vm).w.min(st(vm).h) as u64,
        ("Landroid/content/res/Configuration;", "screenLayout") => 0x12,
        ("Landroid/content/res/Configuration;", "keyboard") => 2,
        ("Landroid/content/res/Configuration;", "touchscreen") => 3,
        ("Landroid/content/res/Configuration;", "locale") => {
            let l = default_locale(vm)?;
            vm.xset(o, "locale", l as u64);
            l as u64
        }
        ("Landroid/hardware/SensorEvent;", "values") => {
            let arr = vm.new_array("[F", 3)?;
            vm.xset(o, "values", arr as u64);
            arr as u64
        }
        _ => 0,
    })
}

pub fn register(vm: &mut Vm) {
    register_xml(vm);
    register_text(vm);
    register_locales(vm);
    let ctx: Vec<(&str, super::vm::HostFn)> = vec![
        ("<init>", h!(vm, a, 0)),
        ("getApplicationContext", h!(vm, a, { let app = st(vm).app; (if app != 0 { app } else { a[0] }) as u64 })),
        ("getApplication", h!(vm, a, st(vm).app as u64)),
        ("getBaseContext", h!(vm, a, a[0] as u64)),
        ("attachBaseContext", h!(vm, a, 0)),
        ("getPackageName", h!(vm, a, { let p = st(vm).package.clone(); vm.str(&p)? as u64 })),
        ("getApplicationInfo", h!(vm, a, { let r = vm.alloc("Landroid/content/pm/ApplicationInfo;")?; let p = st(vm).package.clone(); let s = vm.str(&p)?; vm.xset(r, "packageName", s as u64); vm.xset(r, "targetSdkVersion", 30); r as u64 })),
        ("getPackageManager", h!(vm, a, vm.alloc("Landroid/content/pm/PackageManager;")? as u64)),
        ("getResources", h!(vm, a, resources_obj(vm)? as u64)),
        ("getAssets", h!(vm, a, vm.alloc("Landroid/content/res/AssetManager;")? as u64)),
        ("getContentResolver", h!(vm, a, vm.alloc("Landroid/content/ContentResolver;")? as u64)),
        ("getTheme", h!(vm, a, vm.alloc("Landroid/content/res/Resources$Theme;")? as u64)),
        ("setTheme", h!(vm, a, { if a[1] != 0 { st(vm).theme = a[1]; st(vm).theme_cache = None; } 0 })),
        ("getString", h!(vm, a, {
            let s = res_string(vm, a[1])?;
            if a.len() > 2 { let args = if vm.class_name_of(a[2]).starts_with('[') { a[2] } else { 0 }; let fs = vm.str(&s)?; format(vm, fs, args)? as u64 } else { vm.str(&s)? as u64 }
        })),
        ("getText", h!(vm, a, { let s = res_string(vm, a[1])?; vm.str(&s)? as u64 })),
        ("getColor", h!(vm, a, res_color(vm, a[1]) as u64)),
        ("getDrawable", h!(vm, a, super::gfx::drawable(vm, a[1])? as u64)),
        ("getSharedPreferences", h!(vm, a, { let r = vm.alloc("Landroid/content/SharedPreferences;")?; vm.xset(r, "prefname", a[1] as u64); r as u64 })),
        ("getPreferences", h!(vm, a, { let r = vm.alloc("Landroid/content/SharedPreferences;")?; let cls = cur_act(vm).map(|x| x.class.clone()).unwrap_or_default(); let s = vm.str(&cls)?; vm.xset(r, "prefname", s as u64); r as u64 })),
        ("getSystemService", h!(vm, a, {
            if a[1] != 0 && vm.class_name_of(a[1]) == "Ljava/lang/Class;" {
                let c = super::jlib::class_cid(vm, a[1])?;
                let name = vm.cname(c).to_string();
                return Ok(vm.alloc(&name)? as u64);
            }
            let n = if vm.s(a[1]).is_some() { vm.st(a[1]) } else { String::new() };
            let cls = match n.as_str() {
                "sensor" => "Landroid/hardware/SensorManager;",
                "audio" => "Landroid/media/AudioManager;",
                "vibrator" => "Landroid/os/Vibrator;",
                "window" => "Landroid/view/WindowManager;",
                "layout_inflater" => "Landroid/view/LayoutInflater;",
                "input_method" => "Landroid/view/inputmethod/InputMethodManager;",
                "notification" => "Landroid/app/NotificationManager;",
                "connectivity" => "Landroid/net/ConnectivityManager;",
                "power" => "Landroid/os/PowerManager;",
                "alarm" => "Landroid/app/AlarmManager;",
                "clipboard" => "Landroid/content/ClipboardManager;",
                "activity" => "Landroid/app/ActivityManager;",
                "location" => "Landroid/location/LocationManager;",
                "wifi" => "Landroid/net/wifi/WifiManager;",
                "keyguard" => "Landroid/app/KeyguardManager;",
                "uimode" => "Landroid/app/UiModeManager;",
                "jobscheduler" => "Landroid/app/job/JobScheduler;",
                "accessibility" => "Landroid/view/accessibility/AccessibilityManager;",
                "display" => "Landroid/hardware/display/DisplayManager;",
                _ => "Ljava/lang/Object;",
            };
            vm.alloc(cls)? as u64
        })),
        ("getFilesDir", h!(vm, a, file_obj(vm, "/data/data/app/files")? as u64)),
        ("getCacheDir", h!(vm, a, file_obj(vm, "/data/data/app/cache")? as u64)),
        ("getExternalFilesDir", h!(vm, a, file_obj(vm, "/sdcard/Android/data/app/files")? as u64)),
        ("getExternalCacheDir", h!(vm, a, file_obj(vm, "/sdcard/Android/data/app/cache")? as u64)),
        ("getDir", h!(vm, a, { let n = sarg(vm, a[1])?; file_obj(vm, &format!("/data/data/app/{n}"))? as u64 })),
        ("getDatabasePath", h!(vm, a, { let n = sarg(vm, a[1])?; file_obj(vm, &format!("/data/data/app/databases/{n}"))? as u64 })),
        ("getNoBackupFilesDir", h!(vm, a, file_obj(vm, "/data/data/app/nobackup")? as u64)),
        ("getCodeCacheDir", h!(vm, a, file_obj(vm, "/data/data/app/code_cache")? as u64)),
        ("getFileStreamPath", h!(vm, a, { let n = sarg(vm, a[1])?; file_obj(vm, &format!("/data/data/app/files/{n}"))? as u64 })),
        ("openFileInput", h!(vm, a, { let n = sarg(vm, a[1])?; let p = format!("/data/data/app/files/{n}"); match super::jlib2::read_file(vm, &p) { Some(d) => super::jlib2::in_stream(vm, "Ljava/io/FileInputStream;", d)? as u64, None => return Err(vm.throw("Ljava/io/FileNotFoundException;", &n)) } })),
        ("openFileOutput", h!(vm, a, { let n = sarg(vm, a[1])?; let p = format!("/data/data/app/files/{n}"); let append = a[2] & 0x8000 != 0; if !append { super::jlib2::write_file(vm, &p, vec![], false)?; } let r = vm.alloc("Ljava/io/FileOutputStream;")?; let fr = file_obj(vm, &p)?; vm.vcall(r, "<init>", "(Ljava/io/File;Z)V", &[fr, 1])?; r as u64 })),
        ("deleteFile", h!(vm, a, { let n = sarg(vm, a[1])?; let p = format!("/data/data/app/files/{n}"); let fs = super::droid::files(vm); fs.dirty = true; fs.map.remove(&p).is_some() as u64 })),
        ("fileList", h!(vm, a, { let names: Vec<String> = super::droid::files(vm).map.keys().filter_map(|k| k.strip_prefix("/data/data/app/files/").map(String::from)).collect(); let mut v = vec![]; for n in names { v.push(vm.str(&n)?) } vm.ref_array("[Ljava/lang/String;", v)? as u64 })),
        ("startActivity", h!(vm, a, { start_activity(vm, a[1], -1)?; 0 })),
        ("startService", h!(vm, a, 0)),
        ("stopService", h!(vm, a, 1)),
        ("bindService", h!(vm, a, 0)),
        ("unbindService", h!(vm, a, 0)),
        ("sendBroadcast", h!(vm, a, { let rs = st(vm).receivers.clone(); for (r, _) in rs { vm.vcall(r, "onReceive", "(Landroid/content/Context;Landroid/content/Intent;)V", &[a[0], a[1]])?; } 0 })),
        ("registerReceiver", h!(vm, a, { st(vm).receivers.push((a[1], a[2])); 0 })),
        ("unregisterReceiver", h!(vm, a, { st(vm).receivers.retain(|r| r.0 != a[1]); 0 })),
        ("checkSelfPermission", h!(vm, a, { let p = sarg(vm, a[1])?; (if st(vm).perms.contains(&p.to_string()) { 0 } else { -1i32 as u32 }) as u64 })),
        ("checkCallingOrSelfPermission", h!(vm, a, 0)),
        ("obtainStyledAttributes", h!(vm, a, styled(vm, a)? as u64)),
        ("getMainLooper", h!(vm, a, main_looper(vm)? as u64)),
        ("getClassLoader", h!(vm, a, vm.alloc("Ljava/lang/ClassLoader;")? as u64)),
        ("createPackageContext", h!(vm, a, a[0] as u64)),
        ("createConfigurationContext", h!(vm, a, a[0] as u64)),
        ("getContentProvider", h!(vm, a, 0)),
        ("openOrCreateDatabase", h!(vm, a, { let n = sarg(vm, a[1])?; super::sqlite::open_db(vm, &n)? as u64 })),
        ("deleteDatabase", h!(vm, a, { let n = sarg(vm, a[1])?; st(vm).dbs.remove(&n.to_string()).is_some() as u64 })),
        ("databaseList", h!(vm, a, { let names: Vec<String> = st(vm).dbs.keys().cloned().collect(); let mut v = vec![]; for n in names { v.push(vm.str(&n)?) } vm.ref_array("[Ljava/lang/String;", v)? as u64 })),
        ("runOnUiThread", h!(vm, a, { vm.vcall(a[1], "run", "()V", &[])?; 0 })),
        ("getTitle", h!(vm, a, { let t = cur_act(vm).map(|x| x.title.clone()).unwrap_or_default(); vm.str(&t)? as u64 })),
    ];
    for cls in ["Landroid/content/Context;", "Landroid/content/ContextWrapper;", "Landroid/app/Application;", "Landroid/app/Service;"] {
        vm.reg(cls, &ctx);
    }
    vm.reg("Landroid/app/Activity;", &ctx);
    vm.reg("Landroid/app/Activity;", &[
        ("setContentView(I)", h!(vm, a, { let root = super::views::inflate(vm, a[1], 0, false)?; super::views::set_content(vm, a[0], root)?; 0 })),
        ("setContentView(Landroid/view/View;)", h!(vm, a, { super::views::set_content(vm, a[0], a[1])?; 0 })),
        ("setContentView(Landroid/view/View;Landroid/view/ViewGroup$LayoutParams;)", h!(vm, a, { super::views::set_content(vm, a[0], a[1])?; 0 })),
        ("addContentView", h!(vm, a, { let d = st(vm).acts.iter().find(|x| x.obj == a[0]).map(|x| x.decor).unwrap_or(0); if d != 0 { add_child(vm, d, a[1], -1)?; super::views::mark_custom(vm, a[1])?; } 0 })),
        ("findViewById", h!(vm, a, { let root = super::views::decor_of(vm, a[0])?; find_view(vm, root, a[1] as i32) as u64 })),
        ("getWindow", h!(vm, a, { let r = vm.alloc("Landroid/view/Window;")?; vm.xset(r, "act", a[0] as u64); r as u64 })),
        ("getWindowManager", h!(vm, a, vm.alloc("Landroid/view/WindowManager;")? as u64)),
        ("getLayoutInflater", h!(vm, a, vm.alloc("Landroid/view/LayoutInflater;")? as u64)),
        ("getMenuInflater", h!(vm, a, vm.alloc("Landroid/view/MenuInflater;")? as u64)),
        ("getIntent", h!(vm, a, { let i = vm.xget(a[0], "__intent") as Ref; if i != 0 { i as u64 } else { let cls = st(vm).acts.iter().find(|x| x.obj == a[0]).map(|x| x.class.clone()).unwrap_or_default(); let r = new_intent(vm, &cls)?; vm.xset(a[0], "__intent", r as u64); r as u64 } })),
        ("setIntent", h!(vm, a, { vm.xset(a[0], "__intent", a[1] as u64); 0 })),
        ("setTitle", h!(vm, a, { let s = if vm.s(a[1]).is_some() || a[1] == 0 { super::views::text_arg(vm, a[1])? } else { res_string(vm, a[1]).unwrap_or_default() }; if let Some(i) = act_of(vm, a[0]) { st(vm).acts[i].title = s } 0 })),
        ("finish", h!(vm, a, { finish(vm, a[0])?; 0 })),
        ("finishAffinity", h!(vm, a, { let objs: Vec<Ref> = st(vm).acts.iter().map(|x| x.obj).collect(); for o in objs { finish(vm, o)?; } 0 })),
        ("isFinishing", h!(vm, a, st(vm).acts.iter().any(|x| x.obj == a[0] && x.finished) as u64)),
        ("isDestroyed", h!(vm, a, (act_of(vm, a[0]).is_none()) as u64)),
        ("startActivity", h!(vm, a, { start_activity(vm, a[1], -1)?; 0 })),
        ("startActivityForResult", h!(vm, a, { start_activity(vm, a[1], a[2] as i32)?; 0 })),
        ("setResult", h!(vm, a, { if let Some(i) = act_of(vm, a[0]) { st(vm).acts[i].result = (a[1] as i32, *a.get(2).unwrap_or(&0)) } 0 })),
        ("onBackPressed", h!(vm, a, { finish(vm, a[0])?; 0 })),
        ("onCreate", h!(vm, a, 0)),
        ("onStart", h!(vm, a, 0)),
        ("onResume", h!(vm, a, 0)),
        ("onPause", h!(vm, a, 0)),
        ("onStop", h!(vm, a, 0)),
        ("onDestroy", h!(vm, a, 0)),
        ("onRestart", h!(vm, a, 0)),
        ("onPostCreate", h!(vm, a, 0)),
        ("onPostResume", h!(vm, a, 0)),
        ("onSaveInstanceState", h!(vm, a, 0)),
        ("onRestoreInstanceState", h!(vm, a, 0)),
        ("onConfigurationChanged", h!(vm, a, 0)),
        ("onActivityResult", h!(vm, a, 0)),
        ("onCreateOptionsMenu", h!(vm, a, 0)),
        ("onPrepareOptionsMenu", h!(vm, a, 1)),
        ("onOptionsItemSelected", h!(vm, a, 0)),
        ("onKeyDown", h!(vm, a, { if a[1] == 4 { finish(vm, a[0])?; 1 } else { 0 } })),
        ("onKeyUp", h!(vm, a, 0)),
        ("onTouchEvent", h!(vm, a, 0)),
        ("onWindowFocusChanged", h!(vm, a, 0)),
        ("onLowMemory", h!(vm, a, 0)),
        ("onTrimMemory", h!(vm, a, 0)),
        ("onRequestPermissionsResult", h!(vm, a, 0)),
        ("requestPermissions", h!(vm, a, {
            let names = match vm.arr(a[1]) { Ok(Arr::Ref(v)) => v.clone(), _ => vec![] };
            let mut granted = vec![];
            for n in &names { let s = vm.st(*n); st(vm).perms.push(s); granted.push(0u32) }
            let res = vm.new_array("[I", granted.len())?;
            vm.vcall(a[0], "onRequestPermissionsResult", "(I[Ljava/lang/String;[I)V", &[a[2], a[1], res])?;
            0
        })),
        ("shouldShowRequestPermissionRationale", h!(vm, a, 0)),
        ("requestWindowFeature", h!(vm, a, { if a[1] == 1 { st(vm).title_bar = false } 1 })),
        ("setRequestedOrientation", h!(vm, a, { st(vm).orientation = a[1] as i32; 0 })),
        ("getRequestedOrientation", h!(vm, a, st(vm).orientation as u32 as u64)),
        ("getActionBar", h!(vm, a, vm.alloc("Landroid/app/ActionBar;")? as u64)),
        ("getSupportActionBar", h!(vm, a, vm.alloc("Landroid/app/ActionBar;")? as u64)),
        ("invalidateOptionsMenu", h!(vm, a, { super::views::build_menu(vm, a[0])?; 0 })),
        ("openOptionsMenu", h!(vm, a, 0)),
        ("showDialog", h!(vm, a, 0)),
        ("dismissDialog", h!(vm, a, 0)),
        ("removeDialog", h!(vm, a, 0)),
        ("getCurrentFocus", h!(vm, a, st(vm).focused as u64)),
        ("getLastNonConfigurationInstance", h!(vm, a, 0)),
        ("getComponentName", h!(vm, a, { let cls = st(vm).acts.iter().find(|x| x.obj == a[0]).map(|x| x.class.clone()).unwrap_or_default(); let r = vm.alloc("Landroid/content/ComponentName;")?; let s = vm.str(&cls)?; vm.xset(r, "cls", s as u64); r as u64 })),
        ("getFragmentManager", h!(vm, a, vm.alloc("Landroid/app/FragmentManager;")? as u64)),
        ("getSupportFragmentManager", h!(vm, a, vm.alloc("Landroid/app/FragmentManager;")? as u64)),
        ("getLocalClassName", h!(vm, a, { let cls = st(vm).acts.iter().find(|x| x.obj == a[0]).map(|x| x.class.clone()).unwrap_or_default(); let n = cls.trim_start_matches('L').trim_end_matches(';').replace('/', "."); vm.str(&n)? as u64 })),
        ("moveTaskToBack", h!(vm, a, 1)),
        ("recreate", h!(vm, a, 0)),
        ("overridePendingTransition", h!(vm, a, 0)),
        ("registerForContextMenu", h!(vm, a, 0)),
        ("unregisterForContextMenu", h!(vm, a, 0)),
        ("openContextMenu", h!(vm, a, 0)),
        ("onCreateContextMenu", h!(vm, a, 0)),
        ("onContextItemSelected", h!(vm, a, 0)),
        ("closeOptionsMenu", h!(vm, a, 0)),
        ("setVolumeControlStream", h!(vm, a, 0)),
        ("isChangingConfigurations", h!(vm, a, 0)),
        ("isTaskRoot", h!(vm, a, (st(vm).acts.len() <= 1) as u64)),
        ("getPreferences", h!(vm, a, { let r = vm.alloc("Landroid/content/SharedPreferences;")?; let cls = st(vm).acts.iter().find(|x| x.obj == a[0]).map(|x| x.class.clone()).unwrap_or_default(); let s = vm.str(&cls)?; vm.xset(r, "prefname", s as u64); r as u64 })),
    ]);
    vm.reg("Landroid/app/ActionBar;", &[("setTitle", h!(vm, a, { let s = super::views::text_arg(vm, a[1])?; if let Some(x) = cur_act(vm) { x.title = s } 0 })), ("setSubtitle", h!(vm, a, 0)), ("hide", h!(vm, a, { st(vm).title_bar = false; 0 })), ("show", h!(vm, a, { st(vm).title_bar = true; 0 })), ("setDisplayHomeAsUpEnabled", h!(vm, a, 0)), ("setHomeButtonEnabled", h!(vm, a, 0)), ("setDisplayShowTitleEnabled", h!(vm, a, 0)), ("setElevation", h!(vm, a, 0)), ("setBackgroundDrawable", h!(vm, a, 0)), ("setDisplayShowHomeEnabled", h!(vm, a, 0))]);
    vm.reg("Landroid/view/Window;", &[
        ("setContentView", h!(vm, a, { let act = vm.xget(a[0], "act") as Ref; if vm.s(a[1]).is_none() && vm.cls_of(a[1]).is_some() { super::views::set_content(vm, act, a[1])?; } else { let root = super::views::inflate(vm, a[1], 0, false)?; super::views::set_content(vm, act, root)?; } 0 })),
        ("getDecorView", h!(vm, a, { let act = vm.xget(a[0], "act") as Ref; super::views::decor_of(vm, act)? as u64 })),
        ("addFlags", h!(vm, a, { if a[1] & 0x400 != 0 { if let Some(x) = cur_act(vm) { x.fullscreen = true } } 0 })),
        ("clearFlags", h!(vm, a, { if a[1] & 0x400 != 0 { if let Some(x) = cur_act(vm) { x.fullscreen = false } } 0 })),
        ("setFlags", h!(vm, a, { if a[1] & 0x400 != 0 { if let Some(x) = cur_act(vm) { x.fullscreen = true } } 0 })),
        ("requestFeature", h!(vm, a, { if a[1] == 1 { st(vm).title_bar = false } 1 })),
        ("setBackgroundDrawable", h!(vm, a, 0)),
        ("setBackgroundDrawableResource", h!(vm, a, 0)),
        ("setSoftInputMode", h!(vm, a, 0)),
        ("getAttributes", h!(vm, a, vm.alloc("Landroid/view/WindowManager$LayoutParams;")? as u64)),
        ("setAttributes", h!(vm, a, 0)),
        ("setStatusBarColor", h!(vm, a, 0)),
        ("setNavigationBarColor", h!(vm, a, 0)),
        ("setTitle", h!(vm, a, 0)),
        ("setFormat", h!(vm, a, 0)),
        ("setLayout", h!(vm, a, 0)),
        ("findViewById", h!(vm, a, { let act = vm.xget(a[0], "act") as Ref; let root = super::views::decor_of(vm, act)?; find_view(vm, root, a[1] as i32) as u64 })),
        ("takeSurface", h!(vm, a, 0)),
        ("getWindowManager", h!(vm, a, vm.alloc("Landroid/view/WindowManager;")? as u64)),
    ]);
    vm.reg("Landroid/view/WindowManager;", &[("getDefaultDisplay", h!(vm, a, vm.alloc("Landroid/view/Display;")? as u64)), ("addView", h!(vm, a, 0)), ("removeView", h!(vm, a, 0)), ("updateViewLayout", h!(vm, a, 0)), ("getCurrentWindowMetrics", h!(vm, a, vm.alloc("Landroid/view/WindowMetrics;")? as u64))]);
    vm.reg("Landroid/view/Display;", &[
        ("getWidth", h!(vm, a, st(vm).w as u64)),
        ("getHeight", h!(vm, a, st(vm).h as u64)),
        ("getSize", h!(vm, a, { let (w0, h0) = (st(vm).w, st(vm).h); vm.xset(a[1], "x", w0 as u64); vm.xset(a[1], "y", h0 as u64); 0 })),
        ("getRealSize", h!(vm, a, { let (w0, h0) = (st(vm).w, st(vm).h); vm.xset(a[1], "x", w0 as u64); vm.xset(a[1], "y", h0 as u64); 0 })),
        ("getMetrics", h!(vm, a, { let (w0, h0) = (st(vm).w, st(vm).h); vm.xset(a[1], "widthPixels", w0 as u64); vm.xset(a[1], "heightPixels", h0 as u64); vm.xset(a[1], "density", 1f32.to_bits() as u64); vm.xset(a[1], "scaledDensity", 1f32.to_bits() as u64); vm.xset(a[1], "densityDpi", 160); 0 })),
        ("getRealMetrics", h!(vm, a, { let (w0, h0) = (st(vm).w, st(vm).h); vm.xset(a[1], "widthPixels", w0 as u64); vm.xset(a[1], "heightPixels", h0 as u64); vm.xset(a[1], "density", 1f32.to_bits() as u64); vm.xset(a[1], "densityDpi", 160); 0 })),
        ("getRotation", h!(vm, a, 0)),
        ("getOrientation", h!(vm, a, 0)),
        ("getRefreshRate", h!(vm, a, 60f32.to_bits() as u64)),
        ("getDisplayId", h!(vm, a, 0)),
    ]);
    vm.reg("Landroid/util/DisplayMetrics;", &[("<init>", h!(vm, a, { vm.xset(a[0], "density", 1f32.to_bits() as u64); vm.xset(a[0], "scaledDensity", 1f32.to_bits() as u64); vm.xset(a[0], "densityDpi", 160); let (w0, h0) = (st(vm).w, st(vm).h); vm.xset(a[0], "widthPixels", w0 as u64); vm.xset(a[0], "heightPixels", h0 as u64); 0 }))]);
    vm.reg("Landroid/content/res/Resources;", &[
        ("getString", h!(vm, a, { let s = res_string(vm, a[1])?; if a.len() > 2 { let fs = vm.str(&s)?; format(vm, fs, a[2])? as u64 } else { vm.str(&s)? as u64 } })),
        ("getText", h!(vm, a, { let s = res_string(vm, a[1])?; vm.str(&s)? as u64 })),
        ("getQuantityString", h!(vm, a, { let s = res_string(vm, a[1]).unwrap_or_default(); let fs = vm.str(&s)?; if a.len() > 3 { format(vm, fs, a[3])? as u64 } else { fs as u64 } })),
        ("getStringArray", h!(vm, a, { let v = res_value(vm, a[1]).unwrap_or_default(); let list: Vec<String> = serde_json::from_str(&v).unwrap_or_default(); let mut out = vec![]; for s in list { let r = super::views::resources_resolve(vm, &s); out.push(vm.str(&r)?) } vm.ref_array("[Ljava/lang/String;", out)? as u64 })),
        ("getIntArray", h!(vm, a, { let v = res_value(vm, a[1]).unwrap_or_default(); let list: Vec<String> = serde_json::from_str(&v).unwrap_or_default(); let arr = vm.new_array("[I", list.len())?; for (i, s) in list.iter().enumerate() { let r = super::views::resources_resolve(vm, s); let n = parse_color(&r).map(|c| c as i32).or_else(|| r.parse().ok()).unwrap_or(0); vm.arr_mut(arr)?.set(i, n as u32 as u64); } arr as u64 })),
        ("obtainTypedArray", h!(vm, a, { let v = res_value(vm, a[1]).unwrap_or_default(); let list: Vec<String> = serde_json::from_str(&v).unwrap_or_default(); vm.new_host("Landroid/content/res/TypedArray;", Box::new(super::views::Typed { vals: list.into_iter().map(Some).collect() }))? as u64 })),
        ("getColor", h!(vm, a, res_color(vm, a[1]) as u64)),
        ("getColorStateList", h!(vm, a, { let c = res_color(vm, a[1]); let r = vm.alloc("Landroid/content/res/ColorStateList;")?; vm.xset(r, "color", c as u64); r as u64 })),
        ("getDimension", h!(vm, a, res_dimen(vm, a[1]).to_bits() as u64)),
        ("getDimensionPixelSize", h!(vm, a, res_dimen(vm, a[1]).round() as i32 as u32 as u64)),
        ("getDimensionPixelOffset", h!(vm, a, res_dimen(vm, a[1]) as i32 as u32 as u64)),
        ("getInteger", h!(vm, a, res_value(vm, a[1]).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0) as u32 as u64)),
        ("getBoolean", h!(vm, a, res_value(vm, a[1]).is_some_and(|v| v == "true" || v == "-1") as u64)),
        ("getDrawable", h!(vm, a, super::gfx::drawable(vm, a[1])? as u64)),
        ("getIdentifier", h!(vm, a, { let n = sarg(vm, a[1])?; let t = if a[2] != 0 { vm.st(a[2]) } else { String::new() }; let key = if n.contains('/') { n.to_string() } else { format!("{t}/{n}") }; st(vm).names.get(&key).copied().unwrap_or(0) as u64 })),
        ("getResourceName", h!(vm, a, { let id = a[1]; let n = st(vm).names.iter().find(|(_, v)| **v == id).map(|(k, _)| k.clone()); match n { Some(n) => { let p = st(vm).package.clone(); vm.str(&format!("{p}:{n}"))? as u64 } None => return Err(vm.throw("Landroid/content/res/Resources$NotFoundException;", &format!("{id}"))) } })),
        ("getResourceEntryName", h!(vm, a, { let id = a[1]; let n = st(vm).names.iter().find(|(_, v)| **v == id).map(|(k, _)| k.rsplit('/').next().unwrap_or("").to_string()); match n { Some(n) => vm.str(&n)? as u64, None => 0 } })),
        ("getResourceTypeName", h!(vm, a, { let id = a[1]; let n = st(vm).names.iter().find(|(_, v)| **v == id).map(|(k, _)| k.split('/').next().unwrap_or("").to_string()); match n { Some(n) => vm.str(&n)? as u64, None => 0 } })),
        ("getDisplayMetrics", h!(vm, a, { let r = vm.alloc("Landroid/util/DisplayMetrics;")?; vm.vcall(r, "<init>", "()V", &[])?; r as u64 })),
        ("getConfiguration", h!(vm, a, vm.alloc("Landroid/content/res/Configuration;")? as u64)),
        ("getAssets", h!(vm, a, vm.alloc("Landroid/content/res/AssetManager;")? as u64)),
        ("openRawResource", h!(vm, a, { let p = res_value(vm, a[1]).unwrap_or_default(); match zip_entry(vm, &p, 32 << 20) { Some(d) => super::jlib2::in_stream(vm, "Ljava/io/ByteArrayInputStream;", d)? as u64, None => return Err(vm.throw("Landroid/content/res/Resources$NotFoundException;", &p)) } })),
        ("getSystem", h!(vm, a, resources_obj(vm)? as u64)),
        ("updateConfiguration", h!(vm, a, 0)),
        ("newTheme", h!(vm, a, vm.alloc("Landroid/content/res/Resources$Theme;")? as u64)),
    ]);
    vm.reg("Landroid/content/res/Resources$Theme;", &[
        ("obtainStyledAttributes", h!(vm, a, styled(vm, a)? as u64)),
        ("resolveAttribute", h!(vm, a, resolve_attr(vm, a[1], a[2], a.get(3).copied().unwrap_or(1) != 0)?)),
        ("applyStyle", h!(vm, a, 0)),
        ("setTo", h!(vm, a, 0)),
        ("getResources", h!(vm, a, resources_obj(vm)? as u64)),
    ]);
    vm.reg("Landroid/content/res/ColorStateList;", &[("getDefaultColor", h!(vm, a, vm.xget(a[0], "color"))), ("valueOf", h!(vm, a, { let r = vm.alloc("Landroid/content/res/ColorStateList;")?; vm.xset(r, "color", a[0] as u64); r as u64 })), ("getColorForState", h!(vm, a, vm.xget(a[0], "color")))]);
    vm.reg("Landroid/content/res/AssetManager;", &[
        ("open", h!(vm, a, { let n = sarg(vm, a[1])?; match zip_entry(vm, &format!("assets/{n}"), 32 << 20) { Some(d) => super::jlib2::in_stream(vm, "Ljava/io/ByteArrayInputStream;", d)? as u64, None => return Err(vm.throw("Ljava/io/FileNotFoundException;", &n)) } })),
        ("openFd", h!(vm, a, { let n = sarg(vm, a[1])?; return Err(vm.throw("Ljava/io/FileNotFoundException;", &n)) })),
        ("list", h!(vm, a, {
            let n = sarg(vm, a[1])?;
            let prefix = if n.is_empty() { "assets/".to_string() } else { format!("assets/{n}/") };
            let names = zip_names(vm, &prefix);
            let mut set: Vec<String> = names.iter().filter_map(|x| x.strip_prefix(&prefix)).map(|r| r.split('/').next().unwrap_or("").to_string()).filter(|x| !x.is_empty()).collect();
            set.sort(); set.dedup();
            let mut out = vec![]; for s in set { out.push(vm.str(&s)?) }
            vm.ref_array("[Ljava/lang/String;", out)? as u64
        })),
        ("close", h!(vm, a, 0)),
    ]);
    vm.reg("Landroid/content/SharedPreferences;", &[
        ("edit", h!(vm, a, { let r = vm.alloc("Landroid/content/SharedPreferences$Editor;")?; let n = vm.xget(a[0], "prefname"); vm.xset(r, "prefname", n); r as u64 })),
        ("getString", h!(vm, a, { let (fname, k) = (prefs_name(vm, a[0]), sarg(vm, a[1])?.to_string()); match prefs_get(vm, &fname).get(&k) { Some(PVal::S(s)) => { let s = s.clone(); vm.str(&s)? as u64 } _ => a[2] as u64 } })),
        ("getInt", h!(vm, a, { let (fname, k) = (prefs_name(vm, a[0]), sarg(vm, a[1])?.to_string()); match prefs_get(vm, &fname).get(&k) { Some(PVal::I(x)) => *x as u32 as u64, _ => a[2] as u64 } })),
        ("getLong", h!(vm, a, { let (fname, k) = (prefs_name(vm, a[0]), sarg(vm, a[1])?.to_string()); match prefs_get(vm, &fname).get(&k) { Some(PVal::L(x)) => *x as u64, Some(PVal::I(x)) => *x as i64 as u64, _ => w(a, 2) } })),
        ("getFloat", h!(vm, a, { let (fname, k) = (prefs_name(vm, a[0]), sarg(vm, a[1])?.to_string()); match prefs_get(vm, &fname).get(&k) { Some(PVal::F(x)) => x.to_bits() as u64, _ => a[2] as u64 } })),
        ("getBoolean", h!(vm, a, { let (fname, k) = (prefs_name(vm, a[0]), sarg(vm, a[1])?.to_string()); match prefs_get(vm, &fname).get(&k) { Some(PVal::B(x)) => *x as u64, _ => a[2] as u64 } })),
        ("getStringSet", h!(vm, a, { let (fname, k) = (prefs_name(vm, a[0]), sarg(vm, a[1])?.to_string()); match prefs_get(vm, &fname).get(&k).cloned() { Some(PVal::Set(v)) => { let r = vm.alloc("Ljava/util/HashSet;")?; for s in v { let x = vm.str(&s)?; map_put(vm, r, x, x)?; } r as u64 } _ => a[2] as u64 } })),
        ("contains", h!(vm, a, { let (fname, k) = (prefs_name(vm, a[0]), sarg(vm, a[1])?.to_string()); prefs_get(vm, &fname).contains_key(&k) as u64 })),
        ("getAll", h!(vm, a, {
            let fname = prefs_name(vm, a[0]);
            let all: Vec<(String, PVal)> = prefs_get(vm, &fname).iter().map(|(k, v)| (k.clone(), v.clone())).collect();
            let m = vm.alloc("Ljava/util/HashMap;")?;
            for (k, v) in all { let kr = vm.str(&k)?; let vr = match v { PVal::S(s) => vm.str(&s)?, PVal::I(x) => boxed(vm, "Ljava/lang/Integer;", x as u32 as u64)?, PVal::L(x) => boxed(vm, "Ljava/lang/Long;", x as u64)?, PVal::F(x) => boxed(vm, "Ljava/lang/Float;", x.to_bits() as u64)?, PVal::B(x) => boxed(vm, "Ljava/lang/Boolean;", x as u64)?, PVal::Set(_) => 0 }; map_put(vm, m, kr, vr)?; }
            m as u64
        })),
        ("registerOnSharedPreferenceChangeListener", h!(vm, a, 0)),
        ("unregisterOnSharedPreferenceChangeListener", h!(vm, a, 0)),
    ]);
    vm.reg("Landroid/content/SharedPreferences$Editor;", &[
        ("putString", h!(vm, a, { let v = if a[2] == 0 { None } else { Some(PVal::S(vm.st(a[2]))) }; put_pref(vm, a[0], a[1], v)?; a[0] as u64 })),
        ("putInt", h!(vm, a, { put_pref(vm, a[0], a[1], Some(PVal::I(a[2] as i32)))?; a[0] as u64 })),
        ("putLong", h!(vm, a, { put_pref(vm, a[0], a[1], Some(PVal::L(w(a, 2) as i64)))?; a[0] as u64 })),
        ("putFloat", h!(vm, a, { put_pref(vm, a[0], a[1], Some(PVal::F(f(a, 2))))?; a[0] as u64 })),
        ("putBoolean", h!(vm, a, { put_pref(vm, a[0], a[1], Some(PVal::B(a[2] != 0)))?; a[0] as u64 })),
        ("putStringSet", h!(vm, a, { let its = if a[2] == 0 { vec![] } else { items(vm, a[2])? }; let mut v = vec![]; for x in its { v.push(vm.st(x)) } put_pref(vm, a[0], a[1], Some(PVal::Set(v)))?; a[0] as u64 })),
        ("remove", h!(vm, a, { put_pref(vm, a[0], a[1], None)?; a[0] as u64 })),
        ("clear", h!(vm, a, { let fname = prefs_name(vm, a[0]); prefs_get(vm, &fname).clear(); st(vm).prefs_dirty = true; a[0] as u64 })),
        ("commit", h!(vm, a, { st(vm).prefs_dirty = true; 1 })),
        ("apply", h!(vm, a, { st(vm).prefs_dirty = true; 0 })),
    ]);
    vm.reg("Landroid/preference/PreferenceManager;", &[("getDefaultSharedPreferences", h!(vm, a, vm.alloc("Landroid/content/SharedPreferences;")? as u64)), ("setDefaultValues", set_default_values), ("getDefaultSharedPreferencesName", h!(vm, a, { let p = st(vm).package.clone(); vm.str(&format!("{p}_preferences"))? as u64 }))]);
    // Intent
    vm.reg("Landroid/content/Intent;", &[
        ("<init>", h!(vm, a, {
            let desc = vm.name(vm.cur.2).to_string();
            if desc.contains("Ljava/lang/Class;") { let c = *a.last().unwrap(); if let Native::Class(cid) = vm.o(c)?.n { let n = vm.cname(cid).to_string(); let s = vm.str(&n)?; vm.xset(a[0], "cls", s as u64); } }
            else if desc.starts_with("(Ljava/lang/String;") { vm.xset(a[0], "action", a[1] as u64); if a.len() > 2 { vm.xset(a[0], "data", a[2] as u64); } }
            else if desc.starts_with("(Landroid/content/Intent;)") { for k in ["cls", "action", "data", "extras"] { let v = vm.xget(a[1], k); vm.xset(a[0], k, v) } }
            0
        })),
        ("setClass", h!(vm, a, { if let Native::Class(cid) = vm.o(a[2])?.n { let n = vm.cname(cid).to_string(); let s = vm.str(&n)?; vm.xset(a[0], "cls", s as u64); } a[0] as u64 })),
        ("setClassName", h!(vm, a, { let n = sarg(vm, a[2])?; let s = vm.str(&format!("L{};", n.replace('.', "/")))?; vm.xset(a[0], "cls", s as u64); a[0] as u64 })),
        ("setComponent", h!(vm, a, { let c = vm.xget(a[1], "cls"); vm.xset(a[0], "cls", c); a[0] as u64 })),
        ("setAction", h!(vm, a, { vm.xset(a[0], "action", a[1] as u64); a[0] as u64 })),
        ("getAction", h!(vm, a, vm.xget(a[0], "action"))),
        ("setData", h!(vm, a, { vm.xset(a[0], "data", a[1] as u64); a[0] as u64 })),
        ("setDataAndType", h!(vm, a, { vm.xset(a[0], "data", a[1] as u64); a[0] as u64 })),
        ("getData", h!(vm, a, vm.xget(a[0], "data"))),
        ("getDataString", h!(vm, a, { let d = vm.xget(a[0], "data") as Ref; if d == 0 { 0 } else { let s = tostring(vm, d)?; vm.str(&s)? as u64 } })),
        ("setType", h!(vm, a, a[0] as u64)),
        ("getType", h!(vm, a, 0)),
        ("addFlags", h!(vm, a, a[0] as u64)),
        ("setFlags", h!(vm, a, a[0] as u64)),
        ("getFlags", h!(vm, a, 0)),
        ("addCategory", h!(vm, a, a[0] as u64)),
        ("putExtra", h!(vm, a, { let e = extras(vm, a[0])?; let desc = vm.name(vm.cur.2).to_string(); let v = box_for(vm, &desc, a, 2)?; map_put(vm, e, a[1], v)?; a[0] as u64 })),
        ("putExtras", h!(vm, a, { let e = extras(vm, a[0])?; let src = if vm.class_name_of(a[1]) == "Landroid/content/Intent;" { extras(vm, a[1])? } else { a[1] }; let all = map_items(vm, src)?; for (k, v) in all { map_put(vm, e, k, v)?; } a[0] as u64 })),
        ("getExtras", h!(vm, a, { let e = extras(vm, a[0])?; if jmap(vm, e)?.len == 0 { 0 } else { e as u64 } })),
        ("hasExtra", h!(vm, a, { let e = extras(vm, a[0])?; map_find(vm, e, a[1])?.is_some() as u64 })),
        ("removeExtra", h!(vm, a, { let e = extras(vm, a[0])?; map_remove(vm, e, a[1])?; 0 })),
        ("getStringExtra", h!(vm, a, { let e = extras(vm, a[0])?; get_extra(vm, e, a[1])? })),
        ("getIntExtra", h!(vm, a, { let e = extras(vm, a[0])?; let v = get_extra(vm, e, a[1])? as Ref; if v == 0 { a[2] as u64 } else { prim(vm, v).unwrap_or(a[2] as u64) as u32 as u64 } })),
        ("getLongExtra", h!(vm, a, { let e = extras(vm, a[0])?; let v = get_extra(vm, e, a[1])? as Ref; if v == 0 { w(a, 2) } else { prim(vm, v).unwrap_or(w(a, 2)) } })),
        ("getFloatExtra", h!(vm, a, { let e = extras(vm, a[0])?; let v = get_extra(vm, e, a[1])? as Ref; if v == 0 { a[2] as u64 } else { prim(vm, v).unwrap_or(a[2] as u64) } })),
        ("getDoubleExtra", h!(vm, a, { let e = extras(vm, a[0])?; let v = get_extra(vm, e, a[1])? as Ref; if v == 0 { w(a, 2) } else { prim(vm, v).unwrap_or(w(a, 2)) } })),
        ("getBooleanExtra", h!(vm, a, { let e = extras(vm, a[0])?; let v = get_extra(vm, e, a[1])? as Ref; if v == 0 { a[2] as u64 } else { prim(vm, v).unwrap_or(a[2] as u64) } })),
        ("getSerializableExtra", h!(vm, a, { let e = extras(vm, a[0])?; get_extra(vm, e, a[1])? })),
        ("getParcelableExtra", h!(vm, a, { let e = extras(vm, a[0])?; get_extra(vm, e, a[1])? })),
        ("getStringArrayListExtra", h!(vm, a, { let e = extras(vm, a[0])?; get_extra(vm, e, a[1])? })),
        ("getIntegerArrayListExtra", h!(vm, a, { let e = extras(vm, a[0])?; get_extra(vm, e, a[1])? })),
        ("getIntArrayExtra", h!(vm, a, { let e = extras(vm, a[0])?; get_extra(vm, e, a[1])? })),
        ("getStringArrayExtra", h!(vm, a, { let e = extras(vm, a[0])?; get_extra(vm, e, a[1])? })),
        ("getBundleExtra", h!(vm, a, { let e = extras(vm, a[0])?; get_extra(vm, e, a[1])? })),
        ("resolveActivity", h!(vm, a, { let c = vm.xget(a[0], "cls") as Ref; if c != 0 { vm.alloc("Landroid/content/ComponentName;")? as u64 } else { 0 } })),
        ("createChooser", h!(vm, a, a[0] as u64)),
        ("getComponent", h!(vm, a, { let c = vm.xget(a[0], "cls") as Ref; if c == 0 { 0 } else { let r = vm.alloc("Landroid/content/ComponentName;")?; vm.xset(r, "cls", c as u64); r as u64 } })),
        ("toString", h!(vm, a, { let c = vm.st(vm.xget(a[0], "cls") as Ref); vm.str(&format!("Intent {{ cmp={c} }}"))? as u64 })),
    ]);
    vm.reg("Landroid/content/ComponentName;", &[("getClassName", h!(vm, a, { let c = vm.st(vm.xget(a[0], "cls") as Ref); let n = c.trim_start_matches('L').trim_end_matches(';').replace('/', "."); vm.str(&n)? as u64 })), ("getPackageName", h!(vm, a, { let p = st(vm).package.clone(); vm.str(&p)? as u64 })), ("<init>", h!(vm, a, { component_init(vm, a)?; 0 })), ("flattenToString", h!(vm, a, { let c = component_cls(vm, a[0]); let p = st(vm).package.clone(); let s = format!("{p}/{}", c.trim_start_matches('L').trim_end_matches(';').replace('/', ".")); vm.str(&s)? as u64 })), ("getShortClassName", h!(vm, a, { let c = component_cls(vm, a[0]); let s = c.trim_start_matches('L').trim_end_matches(';').replace('/', "."); vm.str(&s)? as u64 }))]);
    vm.reg("Landroid/os/Bundle;", &[
        ("<init>", h!(vm, a, { jmap(vm, a[0])?; 0 })),
        ("putString", h!(vm, a, { map_put(vm, a[0], a[1], a[2])?; 0 })),
        ("putInt", h!(vm, a, { let v = boxed(vm, "Ljava/lang/Integer;", a[2] as u64)?; map_put(vm, a[0], a[1], v)?; 0 })),
        ("putLong", h!(vm, a, { let v = boxed(vm, "Ljava/lang/Long;", w(a, 2))?; map_put(vm, a[0], a[1], v)?; 0 })),
        ("putFloat", h!(vm, a, { let v = boxed(vm, "Ljava/lang/Float;", a[2] as u64)?; map_put(vm, a[0], a[1], v)?; 0 })),
        ("putDouble", h!(vm, a, { let v = boxed(vm, "Ljava/lang/Double;", w(a, 2))?; map_put(vm, a[0], a[1], v)?; 0 })),
        ("putBoolean", h!(vm, a, { let v = boxed(vm, "Ljava/lang/Boolean;", a[2] as u64)?; map_put(vm, a[0], a[1], v)?; 0 })),
        ("putSerializable", h!(vm, a, { map_put(vm, a[0], a[1], a[2])?; 0 })),
        ("putParcelable", h!(vm, a, { map_put(vm, a[0], a[1], a[2])?; 0 })),
        ("putStringArrayList", h!(vm, a, { map_put(vm, a[0], a[1], a[2])?; 0 })),
        ("putIntegerArrayList", h!(vm, a, { map_put(vm, a[0], a[1], a[2])?; 0 })),
        ("putBundle", h!(vm, a, { map_put(vm, a[0], a[1], a[2])?; 0 })),
        ("putCharSequence", h!(vm, a, { map_put(vm, a[0], a[1], a[2])?; 0 })),
        ("putIntArray", h!(vm, a, { map_put(vm, a[0], a[1], a[2])?; 0 })),
        ("putStringArray", h!(vm, a, { map_put(vm, a[0], a[1], a[2])?; 0 })),
        ("getString", h!(vm, a, { let v = get_extra(vm, a[0], a[1])?; if v == 0 && a.len() > 2 { a[2] as u64 } else { v } })),
        ("getCharSequence", h!(vm, a, get_extra(vm, a[0], a[1])?)),
        ("getInt", h!(vm, a, { let v = get_extra(vm, a[0], a[1])? as Ref; if v == 0 { *a.get(2).unwrap_or(&0) as u64 } else { prim(vm, v).unwrap_or(0) as u32 as u64 } })),
        ("getLong", h!(vm, a, { let v = get_extra(vm, a[0], a[1])? as Ref; if v == 0 { if a.len() > 2 { w(a, 2) } else { 0 } } else { prim(vm, v).unwrap_or(0) } })),
        ("getFloat", h!(vm, a, { let v = get_extra(vm, a[0], a[1])? as Ref; if v == 0 { *a.get(2).unwrap_or(&0) as u64 } else { prim(vm, v).unwrap_or(0) } })),
        ("getDouble", h!(vm, a, { let v = get_extra(vm, a[0], a[1])? as Ref; if v == 0 { if a.len() > 2 { w(a, 2) } else { 0 } } else { prim(vm, v).unwrap_or(0) } })),
        ("getBoolean", h!(vm, a, { let v = get_extra(vm, a[0], a[1])? as Ref; if v == 0 { *a.get(2).unwrap_or(&0) as u64 } else { prim(vm, v).unwrap_or(0) } })),
        ("getSerializable", h!(vm, a, get_extra(vm, a[0], a[1])?)),
        ("getParcelable", h!(vm, a, get_extra(vm, a[0], a[1])?)),
        ("getBundle", h!(vm, a, get_extra(vm, a[0], a[1])?)),
        ("getStringArrayList", h!(vm, a, get_extra(vm, a[0], a[1])?)),
        ("getIntegerArrayList", h!(vm, a, get_extra(vm, a[0], a[1])?)),
        ("getIntArray", h!(vm, a, get_extra(vm, a[0], a[1])?)),
        ("getStringArray", h!(vm, a, get_extra(vm, a[0], a[1])?)),
        ("containsKey", h!(vm, a, map_find(vm, a[0], a[1])?.is_some() as u64)),
        ("keySet", h!(vm, a, { let v: Vec<Ref> = map_items(vm, a[0])?.iter().map(|e| e.0).collect(); let r = vm.alloc("Ljava/util/HashSet;")?; for x in v { map_put(vm, r, x, x)?; } r as u64 })),
        ("remove", h!(vm, a, { map_remove(vm, a[0], a[1])?; 0 })),
        ("size", h!(vm, a, jmap(vm, a[0])?.len as u64)),
        ("isEmpty", h!(vm, a, (jmap(vm, a[0])?.len == 0) as u64)),
        ("clear", h!(vm, a, { let m = jmap(vm, a[0])?; m.entries.clear(); m.buckets.clear(); m.len = 0; 0 })),
        ("putAll", h!(vm, a, { let all = map_items(vm, a[1])?; for (k, v) in all { map_put(vm, a[0], k, v)?; } 0 })),
    ]);
    // Handler / Looper / Message
    vm.reg("Landroid/os/Handler;", &[
        ("createAsync", h!(vm, a, { let r = vm.alloc("Landroid/os/Handler;")?; if a.len() > 1 && a[1] != 0 { vm.xset(r, "cb", a[1] as u64); } r as u64 })),
        ("<init>", h!(vm, a, { for &x in &a[1..] { if x != 0 && vm.class_name_of(x) != "Landroid/os/Looper;" { vm.xset(a[0], "cb", x as u64); } } 0 })),
        ("post", h!(vm, a, { add_task(vm, TaskKind::Run(a[1]), 0, None, a[0]); 1 })),
        ("postDelayed", h!(vm, a, { add_task(vm, TaskKind::Run(a[1]), w(a, 2), None, a[0]); 1 })),
        ("postAtTime", h!(vm, a, { add_task(vm, TaskKind::Run(a[1]), 0, None, a[0]); 1 })),
        ("postAtFrontOfQueue", h!(vm, a, { add_task(vm, TaskKind::Run(a[1]), 0, None, a[0]); 1 })),
        ("removeCallbacks", h!(vm, a, { cancel_task(vm, a[1]); 0 })),
        ("removeCallbacksAndMessages", h!(vm, a, { let h = a[0]; st(vm).tasks.retain(|t| t.owner != h); 0 })),
        ("sendMessage", h!(vm, a, { add_task(vm, TaskKind::Msg(a[0], a[1]), 0, None, a[0]); 1 })),
        ("sendMessageDelayed", h!(vm, a, { add_task(vm, TaskKind::Msg(a[0], a[1]), w(a, 2), None, a[0]); 1 })),
        ("sendMessageAtTime", h!(vm, a, { add_task(vm, TaskKind::Msg(a[0], a[1]), 0, None, a[0]); 1 })),
        ("sendEmptyMessage", h!(vm, a, { let m = vm.alloc("Landroid/os/Message;")?; vm.xset(m, "what", a[1] as u64); add_task(vm, TaskKind::Msg(a[0], m), 0, None, a[0]); 1 })),
        ("sendEmptyMessageDelayed", h!(vm, a, { let m = vm.alloc("Landroid/os/Message;")?; vm.xset(m, "what", a[1] as u64); add_task(vm, TaskKind::Msg(a[0], m), w(a, 2), None, a[0]); 1 })),
        ("removeMessages", h!(vm, a, { let what = a[1] as u64; let msgs: Vec<(u64, Ref)> = st(vm).tasks.iter().filter_map(|t| match t.kind { TaskKind::Msg(_, m) => Some((t.id, m)), _ => None }).collect(); let keep: Vec<u64> = msgs.into_iter().filter(|(_, m)| vm.xget(*m, "what") == what).map(|(i, _)| i).collect(); st(vm).tasks.retain(|t| !keep.contains(&t.id)); 0 })),
        ("hasMessages", h!(vm, a, { let what = a[1] as u64; let msgs: Vec<Ref> = st(vm).tasks.iter().filter_map(|t| match t.kind { TaskKind::Msg(_, m) => Some(m), _ => None }).collect(); msgs.into_iter().any(|m| vm.xget(m, "what") == what) as u64 })),
        ("obtainMessage", h!(vm, a, { let m = vm.alloc("Landroid/os/Message;")?; vm.xset(m, "target", a[0] as u64); if a.len() > 1 { vm.xset(m, "what", a[1] as u64) } if a.len() > 2 { vm.xset(m, "arg1", a[2] as u64) } if a.len() > 3 { vm.xset(m, "arg2", a[3] as u64) } if a.len() > 4 { vm.xset(m, "obj", a[4] as u64) } m as u64 })),
        ("handleMessage", h!(vm, a, 0)),
        ("getLooper", h!(vm, a, main_looper(vm)? as u64)),
        ("hasCallbacks", h!(vm, a, 0)),
    ]);
    vm.reg("Landroid/os/Message;", &[
        ("obtain", h!(vm, a, { let m = vm.alloc("Landroid/os/Message;")?; if !a.is_empty() && a[0] != 0 { vm.xset(m, "target", a[0] as u64); } if a.len() > 1 { vm.xset(m, "what", a[1] as u64) } m as u64 })),
        ("sendToTarget", h!(vm, a, { let t = vm.xget(a[0], "target") as Ref; if t != 0 { add_task(vm, TaskKind::Msg(t, a[0]), 0, None, t); } 0 })),
        ("setData", h!(vm, a, { vm.xset(a[0], "data", a[1] as u64); 0 })),
        ("getData", h!(vm, a, { let d = vm.xget(a[0], "data") as Ref; if d != 0 { d as u64 } else { let b = vm.alloc("Landroid/os/Bundle;")?; vm.xset(a[0], "data", b as u64); b as u64 } })),
        ("recycle", h!(vm, a, 0)),
        ("copyFrom", h!(vm, a, { for k in ["what", "arg1", "arg2", "obj", "data"] { let v = vm.xget(a[1], k); vm.xset(a[0], k, v) } 0 })),
    ]);
    vm.reg("Landroid/os/Looper;", &[("getMainLooper", h!(vm, a, main_looper(vm)? as u64)), ("myLooper", h!(vm, a, main_looper(vm)? as u64)), ("prepare", h!(vm, a, 0)), ("loop", h!(vm, a, 0)), ("quit", h!(vm, a, 0)), ("quitSafely", h!(vm, a, 0)), ("getThread", h!(vm, a, main_thread(vm)? as u64)), ("isCurrentThread", h!(vm, a, (vm.tid == 0) as u64))]);
    vm.reg("Landroid/os/HandlerThread;", &[("<init>", h!(vm, a, 0)), ("start", h!(vm, a, 0)), ("getLooper", h!(vm, a, main_looper(vm)? as u64)), ("quit", h!(vm, a, 1)), ("quitSafely", h!(vm, a, 1))]);
    vm.reg("Landroid/os/SystemClock;", &[("uptimeMillis", h!(vm, a, vm.started.elapsed().as_millis() as u64 + 10000)), ("elapsedRealtime", h!(vm, a, vm.started.elapsed().as_millis() as u64 + 10000)), ("elapsedRealtimeNanos", h!(vm, a, vm.started.elapsed().as_nanos() as u64)), ("currentThreadTimeMillis", h!(vm, a, vm.started.elapsed().as_millis() as u64)), ("sleep", h!(vm, a, { vm.sleep(w(a, 0)); 0 }))]);
    vm.reg("Landroid/os/CountDownTimer;", &[
        ("<init>", h!(vm, a, { vm.xset(a[0], "total", w(a, 1)); vm.xset(a[0], "interval", w(a, 3)); 0 })),
        ("start", h!(vm, a, {
            let (total, interval) = (vm.xget(a[0], "total"), vm.xget(a[0], "interval").max(1));
            vm.xset(a[0], "end", (now() as u64).wrapping_add(total));
            let r = vm.alloc("Lkite/Tick;")?;
            vm.xset(r, "timer", a[0] as u64);
            vm.xset(a[0], "tickobj", r as u64);
            add_task(vm, TaskKind::Timer(r), interval.min(total), Some(interval), a[0]);
            a[0] as u64
        })),
        ("cancel", h!(vm, a, { let r = vm.xget(a[0], "tickobj") as Ref; cancel_task(vm, r); 0 })),
        ("onTick", h!(vm, a, 0)),
        ("onFinish", h!(vm, a, 0)),
    ]);
    vm.reg("Lkite/Tick;", &[("run", h!(vm, a, {
        let t = vm.xget(a[0], "timer") as Ref;
        let left = vm.xget(t, "end") as i64 - now();
        if left <= 0 { cancel_task(vm, a[0]); vm.vcall(t, "onFinish", "()V", &[])?; }
        else { vm.vcall(t, "onTick", "(J)V", &[left as u32, (left >> 32) as u32])?; }
        0
    }))]);
    vm.reg("Landroid/os/AsyncTask;", &[
        ("<init>", h!(vm, a, 0)),
        ("execute", h!(vm, a, { run_async(vm, a[0], a.get(1).copied().unwrap_or(0))?; a[0] as u64 })),
        ("executeOnExecutor", h!(vm, a, { run_async(vm, a[0], a.get(2).copied().unwrap_or(0))?; a[0] as u64 })),
        ("cancel", h!(vm, a, { vm.xset(a[0], "cancelled", 1); 1 })),
        ("isCancelled", h!(vm, a, vm.xget(a[0], "cancelled"))),
        ("getStatus", h!(vm, a, { let c = vm.sym("Landroid/os/AsyncTask$Status;"); let n = vm.sym("FINISHED"); vm.fw_static_get(c, n)? })),
        ("publishProgress", h!(vm, a, { let p = a.get(1).copied().unwrap_or(0); vm.vcall(a[0], "onProgressUpdate", "([Ljava/lang/Object;)V", &[p])?; 0 })),
        ("onPreExecute", h!(vm, a, 0)),
        ("onPostExecute", h!(vm, a, 0)),
        ("onProgressUpdate", h!(vm, a, 0)),
        ("onCancelled", h!(vm, a, 0)),
        ("get", h!(vm, a, vm.xget(a[0], "result"))),
    ]);
    vm.reg("Landroid/view/Choreographer;", &[
        ("getInstance", h!(vm, a, vm.alloc("Landroid/view/Choreographer;")? as u64)),
        ("postFrameCallback", h!(vm, a, { add_task(vm, TaskKind::Choreo(a[1]), 16, None, a[0]); st(vm).frame = true; 0 })),
        ("postFrameCallbackDelayed", h!(vm, a, { add_task(vm, TaskKind::Choreo(a[1]), w(a, 2).max(16), None, a[0]); 0 })),
        ("removeFrameCallback", h!(vm, a, { st(vm).tasks.retain(|t| !matches!(t.kind, TaskKind::Choreo(x) if x == a[1])); 0 })),
    ]);
    // Toast / dialogs
    vm.reg("Landroid/widget/Toast;", &[
        ("makeText", h!(vm, a, { let s = if vm.s(a[1]).is_some() { vm.st(a[1]) } else { res_string(vm, a[1]).unwrap_or_default() }; let r = vm.alloc("Landroid/widget/Toast;")?; let sr = vm.str(&s)?; vm.xset(r, "text", sr as u64); r as u64 })),
        ("show", h!(vm, a, { let s = vm.st(vm.xget(a[0], "text") as Ref); toast(vm, &s); 0 })),
        ("setText", h!(vm, a, { let s = if vm.s(a[1]).is_some() { a[1] } else { let t = res_string(vm, a[1])?; vm.str(&t)? }; vm.xset(a[0], "text", s as u64); 0 })),
        ("cancel", h!(vm, a, 0)),
        ("setGravity", h!(vm, a, 0)),
        ("setDuration", h!(vm, a, 0)),
        ("setView", h!(vm, a, 0)),
        ("getView", h!(vm, a, 0)),
    ]);
    vm.reg("Landroid/app/AlertDialog$Builder;", &[
        ("<init>", h!(vm, a, { let d = vm.alloc("Landroid/app/AlertDialog;")?; vm.xset(a[0], "dialog", d as u64); 0 })),
        ("setTitle", h!(vm, a, { let d = dlg(vm, a[0]); let s = txt(vm, a[1])?; vm.xset(d, "title", s as u64); a[0] as u64 })),
        ("setMessage", h!(vm, a, { let d = dlg(vm, a[0]); let s = txt(vm, a[1])?; vm.xset(d, "msg", s as u64); a[0] as u64 })),
        ("setPositiveButton", h!(vm, a, { let d = dlg(vm, a[0]); let s = txt(vm, a[1])?; vm.xset(d, "post", s as u64); vm.xset(d, "posl", a[2] as u64); a[0] as u64 })),
        ("setNegativeButton", h!(vm, a, { let d = dlg(vm, a[0]); let s = txt(vm, a[1])?; vm.xset(d, "negt", s as u64); vm.xset(d, "negl", a[2] as u64); a[0] as u64 })),
        ("setNeutralButton", h!(vm, a, { let d = dlg(vm, a[0]); let s = txt(vm, a[1])?; vm.xset(d, "neut", s as u64); vm.xset(d, "neul", a[2] as u64); a[0] as u64 })),
        ("setItems", h!(vm, a, { let d = dlg(vm, a[0]); let its = res_items(vm, a[1])?; vm.xset(d, "items", its as u64); vm.xset(d, "itemsl", a[2] as u64); a[0] as u64 })),
        ("setSingleChoiceItems", h!(vm, a, { let d = dlg(vm, a[0]); let its = res_items(vm, a[1])?; vm.xset(d, "items", its as u64); vm.xset(d, "single", 1); vm.xset(d, "singlesel", a[2] as u64); vm.xset(d, "itemsl", a[3] as u64); a[0] as u64 })),
        ("setMultiChoiceItems", h!(vm, a, { let d = dlg(vm, a[0]); let its = res_items(vm, a[1])?; vm.xset(d, "items", its as u64); vm.xset(d, "multi", 1); vm.xset(d, "checked", a[2] as u64); vm.xset(d, "itemsl", a[3] as u64); a[0] as u64 })),
        ("setAdapter", h!(vm, a, { let d = dlg(vm, a[0]); let its = super::views::adapter_items(vm, a[1])?; let arr = vm.ref_array("[Ljava/lang/Object;", its)?; vm.xset(d, "items", arr as u64); vm.xset(d, "itemsl", a[2] as u64); a[0] as u64 })),
        ("setView", h!(vm, a, { let d = dlg(vm, a[0]); let v = if vm.s(a[1]).is_none() && vm.cls_of(a[1]).is_some_and(|c| !vm.cname(c).is_empty()) && a[1] != 0 { a[1] } else { 0 }; vm.xset(d, "view", v as u64); a[0] as u64 })),
        ("setCancelable", h!(vm, a, { let d = dlg(vm, a[0]); vm.xset(d, "nocancel", (a[1] == 0) as u64); a[0] as u64 })),
        ("setOnCancelListener", h!(vm, a, { let d = dlg(vm, a[0]); vm.xset(d, "cancell", a[1] as u64); a[0] as u64 })),
        ("setOnDismissListener", h!(vm, a, { let d = dlg(vm, a[0]); vm.xset(d, "dismissl", a[1] as u64); a[0] as u64 })),
        ("setOnKeyListener", h!(vm, a, a[0] as u64)),
        ("setIcon", h!(vm, a, a[0] as u64)),
        ("create", h!(vm, a, dlg(vm, a[0]) as u64)),
        ("show", h!(vm, a, { let d = dlg(vm, a[0]); super::views::show_dialog(vm, d)?; d as u64 })),
        ("getContext", h!(vm, a, cur_act(vm).map(|x| x.obj).unwrap_or(0) as u64)),
    ]);
    vm.reg("Landroid/app/Dialog;", &[
        ("<init>", h!(vm, a, 0)),
        ("show", h!(vm, a, { super::views::show_dialog(vm, a[0])?; 0 })),
        ("dismiss", h!(vm, a, { super::views::dismiss_dialog(vm, a[0])?; 0 })),
        ("cancel", h!(vm, a, { super::views::dismiss_dialog(vm, a[0])?; 0 })),
        ("hide", h!(vm, a, { super::views::dismiss_dialog(vm, a[0])?; 0 })),
        ("isShowing", h!(vm, a, st(vm).dialogs.iter().any(|d| d.obj == a[0]) as u64)),
        ("setContentView", h!(vm, a, { let v = if vm.cls_of(a[1]).is_some_and(|c| vm.cname(c).contains("View") || !vm.cname(c).starts_with("Ljava")) { a[1] } else { super::views::inflate(vm, a[1], 0, false)? }; vm.xset(a[0], "view", v as u64); super::views::mark_custom(vm, v)?; 0 })),
        ("setTitle", h!(vm, a, { let s = txt(vm, a[1])?; vm.xset(a[0], "title", s as u64); 0 })),
        ("setMessage", h!(vm, a, { let s = txt(vm, a[1])?; vm.xset(a[0], "msg", s as u64); 0 })),
        ("setCancelable", h!(vm, a, { vm.xset(a[0], "nocancel", (a[1] == 0) as u64); 0 })),
        ("setCanceledOnTouchOutside", h!(vm, a, 0)),
        ("setOnCancelListener", h!(vm, a, { vm.xset(a[0], "cancell", a[1] as u64); 0 })),
        ("setOnDismissListener", h!(vm, a, { vm.xset(a[0], "dismissl", a[1] as u64); 0 })),
        ("setOnShowListener", h!(vm, a, 0)),
        ("setButton", h!(vm, a, { let key = match a[1] as i32 { -1 => "pos", -2 => "neg", _ => "neu" }; let s = txt(vm, a[2])?; vm.xset(a[0], &format!("{key}t"), s as u64); vm.xset(a[0], &format!("{key}l"), a[3] as u64); 0 })),
        ("getButton", h!(vm, a, super::views::dialog_button_view(vm, a[0], a[1] as i32)? as u64)),
        ("findViewById", h!(vm, a, { let root = vm.xget(a[0], "view") as Ref; find_view(vm, root, a[1] as i32) as u64 })),
        ("getWindow", h!(vm, a, { let r = vm.alloc("Landroid/view/Window;")?; r as u64 })),
        ("getContext", h!(vm, a, cur_act(vm).map(|x| x.obj).unwrap_or(0) as u64)),
        ("getOwnerActivity", h!(vm, a, cur_act(vm).map(|x| x.obj).unwrap_or(0) as u64)),
        ("onCreate", h!(vm, a, 0)),
        ("onBackPressed", h!(vm, a, { super::views::dismiss_dialog(vm, a[0])?; 0 })),
        ("setProgress", h!(vm, a, 0)),
        ("setIndeterminate", h!(vm, a, 0)),
        ("setProgressStyle", h!(vm, a, 0)),
        ("setMax", h!(vm, a, 0)),
        ("setIcon", h!(vm, a, 0)),
        ("setView", h!(vm, a, { vm.xset(a[0], "view", a[1] as u64); 0 })),
    ]);
    vm.reg("Landroid/app/ProgressDialog;", &[("show", h!(vm, a, { let d = vm.alloc("Landroid/app/ProgressDialog;")?; if a.len() > 2 { let t = txt(vm, a[1])?; let m = txt(vm, a[2])?; vm.xset(d, "title", t as u64); vm.xset(d, "msg", m as u64); } super::views::show_dialog(vm, d)?; d as u64 }))]);
    // sensors, audio, vibration, clipboard
    vm.reg("Landroid/hardware/SensorManager;", &[
        ("getDefaultSensor", h!(vm, a, { let s = vm.alloc("Landroid/hardware/Sensor;")?; vm.xset(s, "type", a[1] as u64); s as u64 })),
        ("getSensorList", h!(vm, a, { let s = vm.alloc("Landroid/hardware/Sensor;")?; vm.xset(s, "type", a[1] as u64); let l = vm.alloc("Ljava/util/ArrayList;")?; list(vm, l)?.push(s); l as u64 })),
        ("registerListener", h!(vm, a, { let kind = if a.len() > 2 { vm.xget(a[2], "type") as i32 } else { 1 }; st(vm).sensors.push((a[1], kind)); 1 })),
        ("unregisterListener", h!(vm, a, { st(vm).sensors.retain(|s| s.0 != a[1]); 0 })),
        ("getOrientation", h!(vm, a, 0)),
        ("getRotationMatrix", h!(vm, a, 1)),
        ("remapCoordinateSystem", h!(vm, a, 1)),
    ]);
    vm.reg("Landroid/hardware/Sensor;", &[("getType", h!(vm, a, vm.xget(a[0], "type"))), ("getName", h!(vm, a, vm.intern("KITE sensor")? as u64)), ("getMaximumRange", h!(vm, a, 20f32.to_bits() as u64)), ("getResolution", h!(vm, a, 0.01f32.to_bits() as u64)), ("getVendor", h!(vm, a, vm.intern("KITE")? as u64))]);
    vm.reg("Landroid/hardware/SensorEvent;", &[]);
    vm.reg("Landroid/media/MediaPlayer;", &[
        ("<init>", h!(vm, a, 0)),
        ("create", h!(vm, a, { let r = vm.alloc("Landroid/media/MediaPlayer;")?; let p = res_value(vm, a[1]).unwrap_or_default(); let s = vm.str(&p)?; vm.xset(r, "src", s as u64); r as u64 })),
        ("setDataSource", h!(vm, a, 0)),
        ("prepare", h!(vm, a, 0)),
        ("prepareAsync", h!(vm, a, { let l = vm.xget(a[0], "preparedl") as Ref; if l != 0 { vm.vcall(l, "onPrepared", "(Landroid/media/MediaPlayer;)V", &[a[0]])?; } 0 })),
        ("start", h!(vm, a, { let s = vm.st(vm.xget(a[0], "src") as Ref); vm.xset(a[0], "playing", 1); let looping = vm.xget(a[0], "loop") != 0; let d = st(vm); if d.audio.len() < 32 { d.audio.push(json!({"a": "play", "src": format!("/res/{s}"), "id": a[0], "loop": looping})) } 0 })),
        ("pause", h!(vm, a, { vm.xset(a[0], "playing", 0); let d = st(vm); d.audio.push(json!({"a": "pause", "id": a[0]})); 0 })),
        ("stop", h!(vm, a, { vm.xset(a[0], "playing", 0); let d = st(vm); d.audio.push(json!({"a": "stop", "id": a[0]})); 0 })),
        ("release", h!(vm, a, { let d = st(vm); d.audio.push(json!({"a": "stop", "id": a[0]})); 0 })),
        ("reset", h!(vm, a, 0)),
        ("isPlaying", h!(vm, a, vm.xget(a[0], "playing"))),
        ("setLooping", h!(vm, a, { vm.xset(a[0], "loop", a[1] as u64); 0 })),
        ("isLooping", h!(vm, a, vm.xget(a[0], "loop"))),
        ("setVolume", h!(vm, a, { let d = st(vm); d.audio.push(json!({"a": "vol", "id": a[0], "v": f(a, 1)})); 0 })),
        ("seekTo", h!(vm, a, 0)),
        ("getCurrentPosition", h!(vm, a, 0)),
        ("getDuration", h!(vm, a, 0)),
        ("setOnCompletionListener", h!(vm, a, { vm.xset(a[0], "completel", a[1] as u64); 0 })),
        ("setOnPreparedListener", h!(vm, a, { vm.xset(a[0], "preparedl", a[1] as u64); 0 })),
        ("setOnErrorListener", h!(vm, a, 0)),
        ("setAudioStreamType", h!(vm, a, 0)),
        ("setAudioAttributes", h!(vm, a, 0)),
        ("setWakeMode", h!(vm, a, 0)),
    ]);
    vm.reg("Landroid/media/SoundPool;", &[
        ("<init>", h!(vm, a, 0)),
        ("load", h!(vm, a, { let p = res_value(vm, a[2]).unwrap_or_default(); let d = st(vm); let id = d.next_sound; d.next_sound += 1; d.sounds.insert(id, format!("/res/{p}")); id as u64 })),
        ("play", h!(vm, a, { let src = st(vm).sounds.get(&(a[1] as i32)).cloned(); if let Some(s) = src { let lp = a.get(6).copied().unwrap_or(0) != 0; let vol = f(a, 2); let d = st(vm); if d.audio.len() < 32 { d.audio.push(json!({"a": "play", "src": s, "id": 100000 + a[1], "loop": lp, "v": vol})) } } (a[1] + 1) as u64 })),
        ("stop", h!(vm, a, { let d = st(vm); d.audio.push(json!({"a": "stop", "id": 100000 + a[1].saturating_sub(1)})); 0 })),
        ("pause", h!(vm, a, 0)),
        ("resume", h!(vm, a, 0)),
        ("autoPause", h!(vm, a, 0)),
        ("release", h!(vm, a, 0)),
        ("unload", h!(vm, a, 1)),
        ("setVolume", h!(vm, a, 0)),
        ("setLoop", h!(vm, a, 0)),
        ("setRate", h!(vm, a, 0)),
        ("setOnLoadCompleteListener", h!(vm, a, { let ids: Vec<i32> = st(vm).sounds.keys().copied().collect(); for i in ids { vm.vcall(a[1], "onLoadComplete", "(Landroid/media/SoundPool;II)V", &[a[0], i as u32, 0])?; } 0 })),
    ]);
    vm.reg("Landroid/media/SoundPool$Builder;", &[("<init>", h!(vm, a, 0)), ("setMaxStreams", h!(vm, a, a[0] as u64)), ("setAudioAttributes", h!(vm, a, a[0] as u64)), ("build", h!(vm, a, vm.alloc("Landroid/media/SoundPool;")? as u64))]);
    vm.reg("Landroid/media/AudioAttributes$Builder;", &[("<init>", h!(vm, a, 0)), ("setUsage", h!(vm, a, a[0] as u64)), ("setContentType", h!(vm, a, a[0] as u64)), ("setLegacyStreamType", h!(vm, a, a[0] as u64)), ("build", h!(vm, a, vm.alloc("Landroid/media/AudioAttributes;")? as u64))]);
    vm.reg("Landroid/media/AudioManager;", &[("getStreamVolume", h!(vm, a, 7)), ("getStreamMaxVolume", h!(vm, a, 15)), ("setStreamVolume", h!(vm, a, 0)), ("playSoundEffect", h!(vm, a, 0)), ("requestAudioFocus", h!(vm, a, 1)), ("abandonAudioFocus", h!(vm, a, 1)), ("getRingerMode", h!(vm, a, 2)), ("setMode", h!(vm, a, 0)), ("loadSoundEffects", h!(vm, a, 0))]);
    vm.reg("Landroid/os/Vibrator;", &[("vibrate", h!(vm, a, { let d = st(vm); d.audio.push(json!({"a": "vibrate", "ms": if a.len() > 1 { w(a, 1).min(5000) } else { 50 }})); 0 })), ("cancel", h!(vm, a, 0)), ("hasVibrator", h!(vm, a, 1))]);
    vm.reg("Landroid/os/VibrationEffect;", &[("createOneShot", h!(vm, a, { let r = vm.alloc("Landroid/os/VibrationEffect;")?; vm.xset(r, "ms", w(a, 0)); r as u64 })), ("createWaveform", h!(vm, a, vm.alloc("Landroid/os/VibrationEffect;")? as u64)), ("createPredefined", h!(vm, a, vm.alloc("Landroid/os/VibrationEffect;")? as u64))]);
    vm.reg("Landroid/content/ClipboardManager;", &[
        ("setPrimaryClip", h!(vm, a, { let t = vm.st(vm.xget(a[1], "text") as Ref); st(vm).clip = t; toast(vm, "Copied"); 0 })),
        ("setText", h!(vm, a, { let t = super::views::text_arg(vm, a[1])?; st(vm).clip = t; 0 })),
        ("getText", h!(vm, a, { let t = st(vm).clip.clone(); vm.str(&t)? as u64 })),
        ("hasPrimaryClip", h!(vm, a, (!st(vm).clip.is_empty()) as u64)),
        ("getPrimaryClip", h!(vm, a, { let t = st(vm).clip.clone(); let r = vm.alloc("Landroid/content/ClipData;")?; let s = vm.str(&t)?; vm.xset(r, "text", s as u64); r as u64 })),
        ("addPrimaryClipChangedListener", h!(vm, a, 0)),
    ]);
    vm.reg("Landroid/content/ClipData;", &[("newPlainText", h!(vm, a, { let r = vm.alloc("Landroid/content/ClipData;")?; vm.xset(r, "text", a[1] as u64); r as u64 })), ("getItemAt", h!(vm, a, { let r = vm.alloc("Landroid/content/ClipData$Item;")?; let t = vm.xget(a[0], "text"); vm.xset(r, "text", t); r as u64 })), ("getItemCount", h!(vm, a, 1))]);
    vm.reg("Landroid/content/ClipData$Item;", &[("getText", h!(vm, a, vm.xget(a[0], "text"))), ("coerceToText", h!(vm, a, vm.xget(a[0], "text")))]);
    vm.reg("Landroid/view/inputmethod/InputMethodManager;", &[("hideSoftInputFromWindow", h!(vm, a, { st(vm).ime = false; 1 })), ("showSoftInput", h!(vm, a, { st(vm).ime = true; 1 })), ("toggleSoftInput", h!(vm, a, 0)), ("isAcceptingText", h!(vm, a, 1)), ("restartInput", h!(vm, a, 0))]);
    // events
    vm.reg("Landroid/view/MotionEvent;", &[
        ("getAction", h!(vm, a, vm.xget(a[0], "action"))),
        ("getActionMasked", h!(vm, a, vm.xget(a[0], "action") & 255)),
        ("getActionIndex", h!(vm, a, vm.xget(a[0], "p"))),
        ("getX", h!(vm, a, vm.xget(a[0], "x"))),
        ("getY", h!(vm, a, vm.xget(a[0], "y"))),
        ("getRawX", h!(vm, a, vm.xget(a[0], "rx"))),
        ("getRawY", h!(vm, a, vm.xget(a[0], "ry"))),
        ("getPointerCount", h!(vm, a, 1)),
        ("getPointerId", h!(vm, a, vm.xget(a[0], "p"))),
        ("findPointerIndex", h!(vm, a, 0)),
        ("getEventTime", h!(vm, a, vm.xget(a[0], "t"))),
        ("getDownTime", h!(vm, a, vm.xget(a[0], "t"))),
        ("getPressure", h!(vm, a, 1f32.to_bits() as u64)),
        ("getSize", h!(vm, a, 1f32.to_bits() as u64)),
        ("getHistorySize", h!(vm, a, 0)),
        ("recycle", h!(vm, a, 0)),
        ("obtain", h!(vm, a, motion_event(vm, 0, 0., 0., 0)? as u64)),
        ("offsetLocation", h!(vm, a, { offset_event(vm, a[0], f(a, 1), f(a, 2)); 0 })),
        ("setLocation", h!(vm, a, { vm.xset(a[0], "x", a[1] as u64); vm.xset(a[0], "y", a[2] as u64); 0 })),
        ("getToolType", h!(vm, a, 1)),
        ("getDeviceId", h!(vm, a, 0)),
        ("getSource", h!(vm, a, 4098)),
        ("getAxisValue", h!(vm, a, 0)),
    ]);
    vm.reg("Landroid/view/KeyEvent;", &[
        ("getAction", h!(vm, a, vm.xget(a[0], "action"))),
        ("getKeyCode", h!(vm, a, vm.xget(a[0], "code"))),
        ("getUnicodeChar", h!(vm, a, { let c = vm.xget(a[0], "code") as i32; (match c { 29..=54 => (b'a' + (c - 29) as u8) as u32, 7..=16 => (b'0' + (c - 7) as u8) as u32, 62 => 32, _ => 0 }) as u64 })),
        ("getRepeatCount", h!(vm, a, 0)),
        ("getEventTime", h!(vm, a, vm.xget(a[0], "t"))),
        ("getDownTime", h!(vm, a, vm.xget(a[0], "t"))),
        ("isShiftPressed", h!(vm, a, 0)),
        ("isCtrlPressed", h!(vm, a, 0)),
        ("isAltPressed", h!(vm, a, 0)),
        ("getMetaState", h!(vm, a, 0)),
        ("getDeviceId", h!(vm, a, 0)),
        ("getSource", h!(vm, a, 257)),
        ("startTracking", h!(vm, a, 0)),
        ("isTracking", h!(vm, a, 1)),
        ("isCanceled", h!(vm, a, 0)),
        ("isLongPress", h!(vm, a, 0)),
    ]);
    vm.reg("Landroid/view/GestureDetector;", &[
        ("<init>", h!(vm, a, { let l = *a.last().unwrap(); vm.xset(a[0], "l", l as u64); 0 })),
        ("onTouchEvent", h!(vm, a, {
            let l = vm.xget(a[0], "l") as Ref;
            if l == 0 { return Ok(0) }
            let action = vm.xget(a[1], "action") as i32;
            match action {
                0 => { vm.vcall(l, "onDown", "(Landroid/view/MotionEvent;)Z", &[a[1]])?; vm.xset(a[0], "dx", vm.xget(a[1], "x")); vm.xset(a[0], "dy", vm.xget(a[1], "y")); }
                2 => {
                    let (dx, dy) = (f32::from_bits(vm.xget(a[0], "dx") as u32) - f32::from_bits(vm.xget(a[1], "x") as u32), f32::from_bits(vm.xget(a[0], "dy") as u32) - f32::from_bits(vm.xget(a[1], "y") as u32));
                    vm.vcall(l, "onScroll", "(Landroid/view/MotionEvent;Landroid/view/MotionEvent;FF)Z", &[a[1], a[1], dx.to_bits(), dy.to_bits()])?;
                    vm.xset(a[0], "dx", vm.xget(a[1], "x")); vm.xset(a[0], "dy", vm.xget(a[1], "y"));
                }
                1 => {
                    let (dx, dy) = (f32::from_bits(vm.xget(a[1], "x") as u32) - f32::from_bits(vm.xget(a[0], "dx") as u32), f32::from_bits(vm.xget(a[1], "y") as u32) - f32::from_bits(vm.xget(a[0], "dy") as u32));
                    if dx.abs() > 24. || dy.abs() > 24. { vm.vcall(l, "onFling", "(Landroid/view/MotionEvent;Landroid/view/MotionEvent;FF)Z", &[a[1], a[1], (dx * 8.).to_bits(), (dy * 8.).to_bits()])?; }
                    else { vm.vcall(l, "onSingleTapUp", "(Landroid/view/MotionEvent;)Z", &[a[1]])?; vm.vcall(l, "onSingleTapConfirmed", "(Landroid/view/MotionEvent;)Z", &[a[1]])?; }
                }
                _ => (),
            }
            1
        })),
        ("setOnDoubleTapListener", h!(vm, a, 0)),
        ("setIsLongpressEnabled", h!(vm, a, 0)),
    ]);
    vm.reg("Landroid/view/ScaleGestureDetector;", &[("<init>", h!(vm, a, 0)), ("onTouchEvent", h!(vm, a, 1)), ("isInProgress", h!(vm, a, 0)), ("getScaleFactor", h!(vm, a, 1f32.to_bits() as u64))]);
    vm.reg("Landroid/view/VelocityTracker;", &[("obtain", h!(vm, a, vm.alloc("Landroid/view/VelocityTracker;")? as u64)), ("addMovement", h!(vm, a, 0)), ("computeCurrentVelocity", h!(vm, a, 0)), ("getXVelocity", h!(vm, a, 0)), ("getYVelocity", h!(vm, a, 0)), ("recycle", h!(vm, a, 0)), ("clear", h!(vm, a, 0))]);
    // animations
    for cls in ["Landroid/view/animation/Animation;", "Landroid/view/animation/AlphaAnimation;", "Landroid/view/animation/TranslateAnimation;", "Landroid/view/animation/ScaleAnimation;", "Landroid/view/animation/RotateAnimation;", "Landroid/view/animation/AnimationSet;"] {
        vm.reg(cls, &[
            ("<init>", h!(vm, a, {
                let cls = vm.class_name_of(a[0]);
                vm.xset(a[0], "dur", 300);
                if cls.contains("Alpha") || cls.contains("Rotate") { if a.len() > 2 { vm.xset(a[0], "from", a[1] as u64); vm.xset(a[0], "to", a[2] as u64); } }
                else if cls.contains("Translate") && a.len() > 4 { vm.xset(a[0], "fx", a[1] as u64); vm.xset(a[0], "tx", a[2] as u64); vm.xset(a[0], "fy", a[3] as u64); vm.xset(a[0], "ty", a[4] as u64); }
                else if cls.contains("Scale") && a.len() > 4 { vm.xset(a[0], "fx", a[1] as u64); vm.xset(a[0], "tx", a[2] as u64); vm.xset(a[0], "fy", a[3] as u64); vm.xset(a[0], "ty", a[4] as u64); }
                0
            })),
            ("setDuration", h!(vm, a, { vm.xset(a[0], "dur", w(a, 1).max(1)); 0 })),
            ("getDuration", h!(vm, a, vm.xget(a[0], "dur"))),
            ("setRepeatCount", h!(vm, a, { vm.xset(a[0], "repeat", a[1] as u64); 0 })),
            ("setRepeatMode", h!(vm, a, 0)),
            ("setFillAfter", h!(vm, a, 0)),
            ("setFillBefore", h!(vm, a, 0)),
            ("setInterpolator", h!(vm, a, 0)),
            ("setStartOffset", h!(vm, a, 0)),
            ("setAnimationListener", h!(vm, a, { vm.xset(a[0], "listener", a[1] as u64); 0 })),
            ("start", h!(vm, a, 0)),
            ("cancel", h!(vm, a, { cancel_task(vm, a[0]); 0 })),
            ("reset", h!(vm, a, 0)),
            ("hasEnded", h!(vm, a, 1)),
            ("addAnimation", h!(vm, a, 0)),
        ]);
    }
    vm.reg("Landroid/view/animation/AnimationUtils;", &[("loadAnimation", h!(vm, a, { let r = vm.alloc("Landroid/view/animation/AlphaAnimation;")?; vm.xset(r, "dur", 300); vm.xset(r, "from", 0f32.to_bits() as u64); vm.xset(r, "to", 1f32.to_bits() as u64); r as u64 })), ("currentAnimationTimeMillis", h!(vm, a, vm.started.elapsed().as_millis() as u64))]);
    for cls in ["Landroid/animation/ValueAnimator;", "Landroid/animation/ObjectAnimator;", "Landroid/animation/Animator;", "Landroid/animation/AnimatorSet;"] {
        vm.reg(cls, &[
            ("<init>", h!(vm, a, { vm.xset(a[0], "dur", 300); vm.xset(a[0], "isvalue", 1); 0 })),
            ("ofFloat", h!(vm, a, { let r = vm.alloc("Landroid/animation/ValueAnimator;")?; vm.xset(r, "dur", 300); vm.xset(r, "isvalue", 1); let vals = *a.last().unwrap(); if vm.class_name_of(vals).starts_with('[') { let p = match vm.arr(vals)? { Arr::I32(v) => v.clone(), _ => vec![] }; vm.xset(r, "from", p.first().copied().unwrap_or(0) as u32 as u64); vm.xset(r, "to", p.last().copied().unwrap_or(0) as u32 as u64); } r as u64 })),
            ("ofInt", h!(vm, a, { let r = vm.alloc("Landroid/animation/ValueAnimator;")?; vm.xset(r, "dur", 300); vm.xset(r, "isvalue", 1); r as u64 })),
            ("setDuration", h!(vm, a, { vm.xset(a[0], "dur", w(a, 1).max(1)); a[0] as u64 })),
            ("setRepeatCount", h!(vm, a, { vm.xset(a[0], "repeat", a[1] as u64); 0 })),
            ("setRepeatMode", h!(vm, a, 0)),
            ("setInterpolator", h!(vm, a, 0)),
            ("setStartDelay", h!(vm, a, 0)),
            ("addUpdateListener", h!(vm, a, { vm.xset(a[0], "update", a[1] as u64); 0 })),
            ("addListener", h!(vm, a, { vm.xset(a[0], "alistener", a[1] as u64); 0 })),
            ("removeAllUpdateListeners", h!(vm, a, { vm.xset(a[0], "update", 0); 0 })),
            ("removeAllListeners", h!(vm, a, 0)),
            ("start", h!(vm, a, { vm.xset(a[0], "start", now() as u64); st(vm).anims.push(a[0]); add_task(vm, TaskKind::Anim(a[0]), 16, Some(16), 0); 0 })),
            ("cancel", h!(vm, a, { cancel_task(vm, a[0]); st(vm).anims.retain(|x| *x != a[0]); 0 })),
            ("end", h!(vm, a, { cancel_task(vm, a[0]); 0 })),
            ("isRunning", h!(vm, a, st(vm).anims.contains(&a[0]) as u64)),
            ("isStarted", h!(vm, a, st(vm).anims.contains(&a[0]) as u64)),
            ("getAnimatedValue", h!(vm, a, { let c = vm.xget(a[0], "cur") as u32; boxed(vm, "Ljava/lang/Float;", c as u64)? as u64 })),
            ("getAnimatedFraction", h!(vm, a, { let (s, d) = (vm.xget(a[0], "start") as i64, vm.xget(a[0], "dur").max(1) as i64); (((now() - s) as f32 / d as f32).clamp(0., 1.)).to_bits() as u64 })),
            ("playTogether", h!(vm, a, 0)),
            ("play", h!(vm, a, a[0] as u64)),
            ("with", h!(vm, a, a[0] as u64)),
        ]);
    }
    vm.reg("Landroid/view/ViewPropertyAnimator;", &[
        ("alpha", h!(vm, a, { vm.xset(a[0], "kind", 1); vm.xset(a[0], "to", a[1] as u64); a[0] as u64 })),
        ("translationX", h!(vm, a, { vm.xset(a[0], "kind", 2); vm.xset(a[0], "tox", a[1] as u64); a[0] as u64 })),
        ("translationY", h!(vm, a, { vm.xset(a[0], "kind", 2); vm.xset(a[0], "toy", a[1] as u64); a[0] as u64 })),
        ("scaleX", h!(vm, a, a[0] as u64)),
        ("scaleY", h!(vm, a, a[0] as u64)),
        ("rotation", h!(vm, a, a[0] as u64)),
        ("setDuration", h!(vm, a, { vm.xset(a[0], "dur", w(a, 1)); a[0] as u64 })),
        ("setStartDelay", h!(vm, a, a[0] as u64)),
        ("setInterpolator", h!(vm, a, a[0] as u64)),
        ("setListener", h!(vm, a, { vm.xset(a[0], "alistener", a[1] as u64); a[0] as u64 })),
        ("withEndAction", h!(vm, a, { vm.xset(a[0], "endaction", a[1] as u64); a[0] as u64 })),
        ("start", h!(vm, a, {
            let view = vm.xget(a[0], "view") as Ref;
            let kind = vm.xget(a[0], "kind");
            let x = v(vm, view)?;
            let (from, to) = match kind { 1 => (x.alpha, f32::from_bits(vm.xget(a[0], "to") as u32)), _ => (0., 0.) };
            if kind == 1 { vm.xset(a[0], "from", from.to_bits() as u64); vm.xset(a[0], "to", to.to_bits() as u64); }
            else { let (tx, ty) = (vm.xget(a[0], "tox"), vm.xget(a[0], "toy")); let xx = v(vm, view)?; xx.tx = f32::from_bits(tx as u32); xx.ty = f32::from_bits(ty as u32); }
            if kind == 1 { let c = vm.class_named("Landroid/view/animation/AlphaAnimation;")?; let an = vm.alloc_n(c, Native::None)?; for k in ["from", "to", "dur"] { let val = vm.xget(a[0], k); vm.xset(an, k, val) } let l = vm.xget(a[0], "alistener"); vm.xset(an, "alistener", l); let e = vm.xget(a[0], "endaction"); vm.xset(an, "endaction", e); start_view_anim(vm, view, an)?; }
            else { let e = vm.xget(a[0], "endaction") as Ref; if e != 0 { add_task(vm, TaskKind::Run(e), vm.xget(a[0], "dur"), None, 0); } }
            0
        })),
        ("cancel", h!(vm, a, 0)),
    ]);
    for cls in ["Landroid/view/animation/LinearInterpolator;", "Landroid/view/animation/AccelerateDecelerateInterpolator;", "Landroid/view/animation/DecelerateInterpolator;", "Landroid/view/animation/AccelerateInterpolator;", "Landroid/view/animation/OvershootInterpolator;", "Landroid/view/animation/BounceInterpolator;", "Landroid/view/animation/AnticipateInterpolator;"] {
        vm.reg(cls, &[("<init>", h!(vm, a, 0)), ("getInterpolation", h!(vm, a, a[1] as u64))]);
    }
    // text helpers
    vm.reg("Landroid/text/TextUtils;", &[
        ("isEmpty", h!(vm, a, { (a[0] == 0 || tostring(vm, a[0])?.is_empty()) as u64 })),
        ("equals", h!(vm, a, { (a[0] == a[1] || (a[0] != 0 && a[1] != 0 && tostring(vm, a[0])? == tostring(vm, a[1])?)) as u64 })),
        ("join", h!(vm, a, { let sep = tostring(vm, a[0])?; let parts = if vm.class_name_of(a[1]).starts_with('[') { match vm.arr(a[1])? { Arr::Ref(v) => v.clone(), _ => vec![] } } else { items(vm, a[1])? }; let mut out = vec![]; for p in parts { out.push(tostring(vm, p)?) } vm.str(&out.join(&sep))? as u64 })),
        ("split", h!(vm, a, { let s = sarg(vm, a[0])?; let re = sarg(vm, a[1])?; let v = super::regex::split(&s, &re, 0); let mut rs = vec![]; for x in v { rs.push(vm.str(&x)?) } vm.ref_array("[Ljava/lang/String;", rs)? as u64 })),
        ("htmlEncode", h!(vm, a, { let s = sarg(vm, a[0])?.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;"); vm.str(&s)? as u64 })),
        ("ellipsize", h!(vm, a, a[0] as u64)),
        ("concat", h!(vm, a, { let mut out = String::new(); for x in a { out += &tostring(vm, *x)? } vm.str(&out)? as u64 })),
        ("getTrimmedLength", h!(vm, a, sarg(vm, a[0])?.trim().len() as u64)),
    ]);
    vm.reg("Landroid/text/Html;", &[("fromHtml", h!(vm, a, { let s = sarg(vm, a[0])?; let mut out = String::new(); let mut tag = false; for c in s.chars() { match c { '<' => tag = true, '>' => tag = false, c if !tag => out.push(c), _ => () } } let t = out.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&nbsp;", " "); vm.str(&t)? as u64 })), ("escapeHtml", h!(vm, a, a[0] as u64))]);
    for cls in ["Landroid/text/SpannableString;", "Landroid/text/SpannableStringBuilder;", "Landroid/text/Editable;", "Landroid/text/Spannable;"] {
        vm.reg(cls, &[
            ("<init>", h!(vm, a, { let s = if a.len() > 1 { tostring(vm, a[1])? } else { String::new() }; vm.om(a[0])?.n = Native::Sb(s); 0 })),
            ("setSpan", h!(vm, a, 0)),
            ("removeSpan", h!(vm, a, 0)),
            ("getSpans", h!(vm, a, vm.ref_array("[Ljava/lang/Object;", vec![])? as u64)),
            ("getSpanStart", h!(vm, a, (-1i32) as u32 as u64)),
            ("getSpanEnd", h!(vm, a, (-1i32) as u32 as u64)),
            ("toString", h!(vm, a, { let s = vm.st(a[0]); vm.str(&s)? as u64 })),
            ("length", h!(vm, a, jlen(&vm.st(a[0])) as u64)),
            ("charAt", h!(vm, a, { let s = vm.st(a[0]); u16s(&s).get(a[1] as usize).map_or(0, |c| *c as u64) })),
            ("append", h!(vm, a, { let t = tostring(vm, a[1])?; let s = vm.st(a[0]); vm.om(a[0])?.n = Native::Sb(s + &t); sync_editable(vm, a[0])?; a[0] as u64 })),
            ("clear", h!(vm, a, { vm.om(a[0])?.n = Native::Sb(String::new()); sync_editable(vm, a[0])?; 0 })),
            ("replace", h!(vm, a, { let s = vm.st(a[0]); let t = tostring(vm, a[3])?; let mut v16 = u16s(&s); let (b, e) = (a[1] as usize, (a[2] as usize).min(v16.len())); v16.splice(b.min(e)..e, u16s(&t)); vm.om(a[0])?.n = Native::Sb(String::from_utf16_lossy(&v16)); sync_editable(vm, a[0])?; a[0] as u64 })),
            ("delete", h!(vm, a, { let s = vm.st(a[0]); let mut v16 = u16s(&s); let e = (a[2] as usize).min(v16.len()); v16.drain((a[1] as usize).min(e)..e); vm.om(a[0])?.n = Native::Sb(String::from_utf16_lossy(&v16)); sync_editable(vm, a[0])?; a[0] as u64 })),
            ("insert", h!(vm, a, { let s = vm.st(a[0]); let t = tostring(vm, a[2])?; let mut v16 = u16s(&s); let p = (a[1] as usize).min(v16.len()); v16.splice(p..p, u16s(&t)); vm.om(a[0])?.n = Native::Sb(String::from_utf16_lossy(&v16)); sync_editable(vm, a[0])?; a[0] as u64 })),
            ("subSequence", h!(vm, a, { let s = vm.st(a[0]); let t = jsub(&s, a[1] as usize, a[2] as usize).unwrap_or_default(); vm.str(&t)? as u64 })),
        ]);
    }
    // logging, misc managers
    vm.reg("Landroid/util/Log;", &[
        ("d", log_fn), ("i", log_fn), ("w", log_fn), ("e", log_fn), ("v", log_fn), ("wtf", log_fn),
        ("getStackTraceString", h!(vm, a, { let s = if a[0] != 0 { vm.describe(a[0]) } else { String::new() }; vm.str(&s)? as u64 })),
        ("isLoggable", h!(vm, a, 0)),
        ("println", h!(vm, a, 0)),
    ]);
    vm.reg("Landroid/os/Build$VERSION;", &[]);
    vm.reg("Landroid/os/Process;", &[("myPid", h!(vm, a, 1234)), ("myTid", h!(vm, a, 1234)), ("myUid", h!(vm, a, 10100)), ("setThreadPriority", h!(vm, a, 0)), ("killProcess", h!(vm, a, return super::vm::fatal("The app called Process.killProcess()")))]);
    vm.reg("Landroid/os/Debug;", &[("isDebuggerConnected", h!(vm, a, 0)), ("getNativeHeapAllocatedSize", h!(vm, a, 1 << 20)), ("startMethodTracing", h!(vm, a, 0)), ("stopMethodTracing", h!(vm, a, 0))]);
    vm.reg("Landroid/os/Handler$Callback;", &[]);
    vm.reg("Landroid/app/ActivityManager;", &[("getMemoryInfo", h!(vm, a, 0)), ("getMemoryClass", h!(vm, a, 192)), ("getRunningAppProcesses", h!(vm, a, vm.alloc("Ljava/util/ArrayList;")? as u64)), ("getLargeMemoryClass", h!(vm, a, 512))]);
    vm.reg("Landroid/app/NotificationManager;", &[("notify", h!(vm, a, { toast(vm, "Notification"); 0 })), ("cancel", h!(vm, a, 0)), ("cancelAll", h!(vm, a, 0)), ("createNotificationChannel", h!(vm, a, 0)), ("areNotificationsEnabled", h!(vm, a, 1)), ("getNotificationChannel", h!(vm, a, 0)), ("getNotificationChannels", h!(vm, a, vm.alloc("Ljava/util/ArrayList;")? as u64)), ("deleteNotificationChannel", h!(vm, a, 0)), ("createNotificationChannelGroup", h!(vm, a, 0)), ("getActiveNotifications", h!(vm, a, vm.new_array("[Landroid/service/notification/StatusBarNotification;", 0)? as u64))]);
    vm.reg("Landroid/os/PowerManager;", &[("newWakeLock", h!(vm, a, vm.alloc("Landroid/os/PowerManager$WakeLock;")? as u64)), ("isScreenOn", h!(vm, a, 1)), ("isInteractive", h!(vm, a, 1)), ("isPowerSaveMode", h!(vm, a, 0))]);
    vm.reg("Landroid/os/PowerManager$WakeLock;", &[("acquire", h!(vm, a, 0)), ("release", h!(vm, a, 0)), ("isHeld", h!(vm, a, 0)), ("setReferenceCounted", h!(vm, a, 0))]);
    // No accessibility services run in KITE.
    vm.reg("Landroid/view/accessibility/AccessibilityManager;", &[
        ("isEnabled", h!(vm, a, 0)),
        ("isTouchExplorationEnabled", h!(vm, a, 0)),
        ("getEnabledAccessibilityServiceList", h!(vm, a, vm.alloc("Ljava/util/ArrayList;")? as u64)),
        ("getInstalledAccessibilityServiceList", h!(vm, a, vm.alloc("Ljava/util/ArrayList;")? as u64)),
        ("addAccessibilityStateChangeListener", h!(vm, a, 1)),
        ("removeAccessibilityStateChangeListener", h!(vm, a, 1)),
        ("addTouchExplorationStateChangeListener", h!(vm, a, 1)),
        ("removeTouchExplorationStateChangeListener", h!(vm, a, 1)),
        ("getRecommendedTimeoutMillis", h!(vm, a, a[1] as u64)),
        ("interrupt", h!(vm, a, 0)),
        ("sendAccessibilityEvent", h!(vm, a, 0)),
    ]);
    // Background jobs never run in KITE; scheduling succeeds and nothing is pending.
    vm.reg("Landroid/app/job/JobScheduler;", &[
        ("schedule", h!(vm, a, 1)),
        ("enqueue", h!(vm, a, 1)),
        ("cancel", h!(vm, a, 0)),
        ("cancelAll", h!(vm, a, 0)),
        ("getPendingJob", h!(vm, a, 0)),
        ("getAllPendingJobs", h!(vm, a, vm.alloc("Ljava/util/ArrayList;")? as u64)),
    ]);
    vm.reg("Landroid/app/job/JobInfo$Builder;", &[
        ("<init>", h!(vm, a, { vm.xset(a[0], "id", a[1] as u64); 0 })),
        ("build", h!(vm, a, { let r = vm.alloc("Landroid/app/job/JobInfo;")?; let id = vm.xget(a[0], "id"); vm.xset(r, "id", id); r as u64 })),
    ]);
    vm.reg("Landroid/app/job/JobInfo;", &[("getId", h!(vm, a, vm.xget(a[0], "id")))]);
    vm.reg("Landroid/content/pm/PackageManager;", &[
        ("getPackageInfo", h!(vm, a, { let r = vm.alloc("Landroid/content/pm/PackageInfo;")?; let v = vm.str("1.0")?; vm.xset(r, "versionName", v as u64); vm.xset(r, "versionCode", 1); let p = st(vm).package.clone(); let ps = vm.str(&p)?; vm.xset(r, "packageName", ps as u64); r as u64 })),
        ("getApplicationInfo", h!(vm, a, component_info(vm, "application", "", "Landroid/content/pm/ApplicationInfo;")? as u64)),
        ("getActivityInfo", h!(vm, a, { let c = component_cls(vm, a[1]); component_info(vm, "activity", &c, "Landroid/content/pm/ActivityInfo;")? as u64 })),
        ("getServiceInfo", h!(vm, a, { let c = component_cls(vm, a[1]); component_info(vm, "service", &c, "Landroid/content/pm/ServiceInfo;")? as u64 })),
        ("getReceiverInfo", h!(vm, a, { let c = component_cls(vm, a[1]); component_info(vm, "receiver", &c, "Landroid/content/pm/ActivityInfo;")? as u64 })),
        ("getProviderInfo", h!(vm, a, { let c = component_cls(vm, a[1]); component_info(vm, "provider", &c, "Landroid/content/pm/ProviderInfo;")? as u64 })),
        ("getApplicationLabel", h!(vm, a, { let l = st(vm).label.clone(); vm.str(&l)? as u64 })),
        ("queryIntentActivities", h!(vm, a, vm.alloc("Ljava/util/ArrayList;")? as u64)),
        ("resolveActivity", h!(vm, a, 0)),
        ("getLaunchIntentForPackage", h!(vm, a, 0)),
        ("hasSystemFeature", h!(vm, a, 0)),
        ("checkPermission", h!(vm, a, (-1i32) as u32 as u64)),
        ("getInstalledPackages", h!(vm, a, vm.alloc("Ljava/util/ArrayList;")? as u64)),
        ("getApplicationIcon", h!(vm, a, 0)),
        ("setComponentEnabledSetting", h!(vm, a, 0)),
    ]);
    vm.reg("Landroid/net/ConnectivityManager;", &[("getActiveNetworkInfo", h!(vm, a, vm.alloc("Landroid/net/NetworkInfo;")? as u64)), ("getActiveNetwork", h!(vm, a, vm.alloc("Landroid/net/Network;")? as u64)), ("getNetworkCapabilities", h!(vm, a, vm.alloc("Landroid/net/NetworkCapabilities;")? as u64)), ("registerDefaultNetworkCallback", h!(vm, a, 0))]);
    vm.reg("Landroid/net/NetworkInfo;", &[("isConnected", h!(vm, a, st(vm).internet as u64)), ("isConnectedOrConnecting", h!(vm, a, st(vm).internet as u64)), ("getType", h!(vm, a, 1)), ("isAvailable", h!(vm, a, 1))]);
    vm.reg("Landroid/net/NetworkCapabilities;", &[("hasTransport", h!(vm, a, (a[1] == 1) as u64)), ("hasCapability", h!(vm, a, st(vm).internet as u64))]);
    vm.reg("Landroid/net/Uri;", &[
        ("parse", h!(vm, a, { let r = vm.alloc("Landroid/net/Uri;")?; vm.xset(r, "s", a[0] as u64); r as u64 })),
        ("toString", h!(vm, a, vm.xget(a[0], "s"))),
        ("getScheme", h!(vm, a, { let s = vm.st(vm.xget(a[0], "s") as Ref); let p = s.split(':').next().unwrap_or("").to_string(); vm.str(&p)? as u64 })),
        ("getHost", h!(vm, a, { let s = vm.st(vm.xget(a[0], "s") as Ref); let h = s.split("//").nth(1).and_then(|x| x.split('/').next()).unwrap_or("").to_string(); vm.str(&h)? as u64 })),
        ("getPath", h!(vm, a, { let s = vm.st(vm.xget(a[0], "s") as Ref); let p = s.split("//").nth(1).and_then(|x| x.find('/').map(|i| x[i..].to_string())).unwrap_or_default(); vm.str(&p)? as u64 })),
        ("getLastPathSegment", h!(vm, a, { let s = vm.st(vm.xget(a[0], "s") as Ref); let p = s.rsplit('/').next().unwrap_or("").to_string(); vm.str(&p)? as u64 })),
        ("getQueryParameter", h!(vm, a, { let s = vm.st(vm.xget(a[0], "s") as Ref); let k = sarg(vm, a[1])?; let v = s.split('?').nth(1).and_then(|q| q.split('&').find_map(|p| p.strip_prefix(&format!("{k}=")))).map(String::from); match v { Some(v) => vm.str(&v)? as u64, None => 0 } })),
        ("fromFile", h!(vm, a, { let r = vm.alloc("Landroid/net/Uri;")?; let p = tostring(vm, a[0])?; let s = vm.str(&format!("file://{p}"))?; vm.xset(r, "s", s as u64); r as u64 })),
        ("withAppendedPath", h!(vm, a, a[0] as u64)),
        ("encode", h!(vm, a, a[0] as u64)),
        ("decode", h!(vm, a, a[0] as u64)),
        ("buildUpon", h!(vm, a, a[0] as u64)),
        ("equals", h!(vm, a, (vm.xget(a[0], "s") == vm.xget(a[1], "s")) as u64)),
    ]);
    vm.reg("Landroid/content/ContentResolver;", &[("query", h!(vm, a, 0)), ("insert", h!(vm, a, 0)), ("openInputStream", h!(vm, a, 0)), ("delete", h!(vm, a, 0))]);
    vm.reg("Landroid/app/AlarmManager;", &[("set", h!(vm, a, 0)), ("setExact", h!(vm, a, 0)), ("cancel", h!(vm, a, 0)), ("setRepeating", h!(vm, a, 0))]);
    vm.reg("Landroid/app/PendingIntent;", &[("getActivity", h!(vm, a, vm.alloc("Landroid/app/PendingIntent;")? as u64)), ("getBroadcast", h!(vm, a, vm.alloc("Landroid/app/PendingIntent;")? as u64)), ("getService", h!(vm, a, vm.alloc("Landroid/app/PendingIntent;")? as u64)), ("cancel", h!(vm, a, 0))]);
    vm.reg("Landroid/content/IntentFilter;", &[("<init>", h!(vm, a, 0)), ("addAction", h!(vm, a, 0)), ("addCategory", h!(vm, a, 0)), ("addDataScheme", h!(vm, a, 0))]);
    vm.reg("Landroid/content/BroadcastReceiver;", &[("<init>", h!(vm, a, 0)), ("onReceive", h!(vm, a, 0)), ("abortBroadcast", h!(vm, a, 0)), ("setResultCode", h!(vm, a, 0)), ("goAsync", h!(vm, a, 0))]);
    vm.reg("Landroid/app/Fragment;", &[("<init>", h!(vm, a, 0)), ("getActivity", h!(vm, a, cur_act(vm).map(|x| x.obj).unwrap_or(0) as u64)), ("getContext", h!(vm, a, cur_act(vm).map(|x| x.obj).unwrap_or(0) as u64)), ("getArguments", h!(vm, a, vm.xget(a[0], "args"))), ("setArguments", h!(vm, a, { vm.xset(a[0], "args", a[1] as u64); 0 })), ("getView", h!(vm, a, vm.xget(a[0], "view")))]);
    vm.reg("Landroid/app/FragmentManager;", &[("beginTransaction", h!(vm, a, vm.alloc("Landroid/app/FragmentTransaction;")? as u64)), ("findFragmentById", h!(vm, a, 0)), ("findFragmentByTag", h!(vm, a, 0)), ("popBackStack", h!(vm, a, 0)), ("getBackStackEntryCount", h!(vm, a, 0)), ("executePendingTransactions", h!(vm, a, 1))]);
    vm.reg("Landroid/app/FragmentTransaction;", &[("add", h!(vm, a, a[0] as u64)), ("replace", h!(vm, a, a[0] as u64)), ("remove", h!(vm, a, a[0] as u64)), ("commit", h!(vm, a, 0)), ("commitAllowingStateLoss", h!(vm, a, 0)), ("addToBackStack", h!(vm, a, a[0] as u64)), ("setTransition", h!(vm, a, a[0] as u64)), ("show", h!(vm, a, a[0] as u64)), ("hide", h!(vm, a, a[0] as u64))]);
    vm.reg("Landroid/util/TypedValue;", &[("applyDimension", h!(vm, a, { let v = f(a, 1); (match a[0] { 1 => v, 2 => v * 1.0, 3 => v * 160. / 72., 4 => v * 160., 5 => v * 160. / 25.4, _ => v }).to_bits() as u64 })), ("<init>", h!(vm, a, 0)), ("complexToDimensionPixelSize", h!(vm, a, 0)), ("getFloat", h!(vm, a, 0))]);
    vm.reg("Landroid/util/Pair;", &[("create", h!(vm, a, { let r = vm.alloc("Landroid/util/Pair;")?; vm.xset(r, "first", a[0] as u64); vm.xset(r, "second", a[1] as u64); r as u64 })), ("<init>", h!(vm, a, { vm.xset(a[0], "first", a[1] as u64); vm.xset(a[0], "second", a[2] as u64); 0 }))]);
    vm.reg("Landroid/util/Base64;", &[("encodeToString", h!(vm, a, { let b = bytes_of(vm, a[0])?; vm.str(&b64(&b))? as u64 })), ("decode", h!(vm, a, { let s = if vm.s(a[0]).is_some() { vm.st(a[0]) } else { String::from_utf8_lossy(&bytes_of(vm, a[0])?).to_string() }; let d = unb64(&s); vm.byte_array(&d)? as u64 })), ("encode", h!(vm, a, { let b = bytes_of(vm, a[0])?; let s = b64(&b); vm.byte_array(s.as_bytes())? as u64 }))]);
    vm.reg("Landroid/text/format/DateFormat;", &[("format", h!(vm, a, { let p = tostring(vm, a[0])?; let ms = if vm.class_name_of(a[1]).contains("Date") { vm.xget(a[1], "ms") as i64 } else { prim(vm, a[1]).unwrap_or(0) as i64 }; let s = super::jlib2::date_fmt(&p, ms); vm.str(&s)? as u64 })), ("getDateFormat", h!(vm, a, { let r = vm.alloc("Ljava/text/SimpleDateFormat;")?; let p = vm.intern("MMM d, yyyy")?; vm.xset(r, "p", p as u64); r as u64 })), ("getTimeFormat", h!(vm, a, { let r = vm.alloc("Ljava/text/SimpleDateFormat;")?; let p = vm.intern("h:mm a")?; vm.xset(r, "p", p as u64); r as u64 })), ("is24HourFormat", h!(vm, a, 0))]);
    vm.reg("Landroid/text/format/Formatter;", &[("formatFileSize", h!(vm, a, { let n = w(a, 1) as f64; let s = if n > 1e9 { format!("{:.2} GB", n / 1e9) } else if n > 1e6 { format!("{:.2} MB", n / 1e6) } else { format!("{:.2} kB", n / 1e3) }; vm.str(&s)? as u64 }))]);
    vm.reg("Landroid/os/Parcel;", &[("obtain", h!(vm, a, vm.alloc("Landroid/os/Parcel;")? as u64)), ("recycle", h!(vm, a, 0)), ("writeInt", h!(vm, a, 0)), ("readInt", h!(vm, a, 0)), ("writeString", h!(vm, a, 0)), ("readString", h!(vm, a, 0))]);
    super::net::register(vm);
}
fn log_fn(vm: &mut Vm, a: &[u32]) -> VR<u64> {
    let tag = if !a.is_empty() && a[0] != 0 { vm.st(a[0]) } else { String::new() };
    let msg = if a.len() > 1 && a[1] != 0 { tostring(vm, a[1])? } else { String::new() };
    let d = st(vm);
    if d.log.len() < 500 {
        d.log.push(format!("{tag}: {msg}"));
    }
    Ok(0)
}
fn dlg(vm: &mut Vm, builder: Ref) -> Ref {
    let d = vm.xget(builder, "dialog") as Ref;
    if d != 0 {
        return d;
    }
    let r = vm.alloc("Landroid/app/AlertDialog;").unwrap_or(0);
    vm.xset(builder, "dialog", r as u64);
    r
}
fn txt(vm: &mut Vm, r: Ref) -> VR<Ref> {
    if r == 0 {
        return Ok(0);
    }
    if vm.s(r).is_some() || vm.cls_of(r).is_some_and(|c| !vm.cname(c).is_empty() && vm.cname(c) != "I") {
        if vm.s(r).is_some() || matches!(vm.o(r)?.n, Native::Sb(_)) {
            let s = tostring(vm, r)?;
            return vm.str(&s);
        }
    }
    // integer resource id
    let s = res_string(vm, r).unwrap_or_default();
    vm.str(&s)
}
fn res_items(vm: &mut Vm, r: Ref) -> VR<Ref> {
    if r == 0 {
        return Ok(0);
    }
    if vm.class_name_of(r).starts_with('[') {
        return Ok(r);
    }
    if vm.cls_of(r).is_some_and(|c| vm.cname(c).contains("List")) {
        let its = items(vm, r)?;
        return vm.ref_array("[Ljava/lang/Object;", its);
    }
    let v = res_value(vm, r).unwrap_or_default();
    let list: Vec<String> = serde_json::from_str(&v).unwrap_or_default();
    let mut out = vec![];
    for s in list {
        let t = super::views::resources_resolve(vm, &s);
        out.push(vm.str(&t)?);
    }
    vm.ref_array("[Ljava/lang/String;", out)
}
/// PreferenceManager.setDefaultValues: copy android:defaultValue of each keyed preference in the XML
/// into the default (or named) preferences file, keeping values that are already set.
fn set_default_values(vm: &mut Vm, a: &[u32]) -> VR<u64> {
    let (file, id, read_again) = if a.len() >= 5 {
        let n = if a[1] != 0 { vm.st(a[1]) } else { format!("{}_preferences", st(vm).package) };
        (n, a[3], a[4] != 0)
    } else {
        (format!("{}_preferences", st(vm).package), a.get(1).copied().unwrap_or(0), a.get(2).is_some_and(|x| *x != 0))
    };
    if !read_again && prefs_get(vm, "_has_set_default_values").contains_key(&file) {
        return Ok(0);
    }
    let path = res_value(vm, id).unwrap_or_default();
    let Some(tags) = xml_res(vm, &path) else { return Ok(0) };
    let mut out = vec![];
    for (_, tag, at) in tags {
        let (Some(k), Some(dv)) = (at.get("key"), at.get("defaultValue")) else { continue };
        let k = super::resources::resolve(&st(vm).table, k);
        let dv = super::resources::resolve(&st(vm).table, dv);
        let short = tag.rsplit('.').next().unwrap_or("").to_string();
        let v = if short.contains("CheckBox") || short.contains("Switch") || short.contains("TwoState") {
            PVal::B(dv == "true")
        } else if short.contains("SeekBar") {
            PVal::I(dv.parse().unwrap_or(0))
        } else if short.contains("MultiSelect") {
            continue;
        } else {
            PVal::S(dv)
        };
        out.push((k, v));
    }
    let m = prefs_get(vm, &file);
    for (k, v) in out {
        m.entry(k).or_insert(v);
    }
    prefs_get(vm, "_has_set_default_values").insert(file, PVal::B(true));
    st(vm).prefs_dirty = true;
    Ok(0)
}
fn put_pref(vm: &mut Vm, ed: Ref, key: Ref, val: Option<PVal>) -> VR<()> {
    let fname = prefs_name(vm, ed);
    let k = sarg(vm, key)?.to_string();
    let m = prefs_get(vm, &fname);
    match val {
        Some(v) => {
            if m.len() < 20000 {
                m.insert(k, v);
            }
        }
        None => {
            m.remove(&k);
        }
    }
    st(vm).prefs_dirty = true;
    Ok(())
}
fn extras(vm: &mut Vm, intent: Ref) -> VR<Ref> {
    let e = vm.xget(intent, "extras") as Ref;
    if e != 0 {
        return Ok(e);
    }
    let r = vm.alloc("Landroid/os/Bundle;")?;
    jmap(vm, r)?;
    vm.xset(intent, "extras", r as u64);
    Ok(r)
}
fn get_extra(vm: &mut Vm, e: Ref, k: Ref) -> VR<u64> {
    Ok(match map_find(vm, e, k)? {
        Some(i) => jmap(vm, e)?.entries[i].unwrap().1 as u64,
        None => 0,
    })
}
fn box_for(vm: &mut Vm, desc: &str, a: &[u32], i: usize) -> VR<Ref> {
    let t = desc.as_bytes().get(desc.find(';').map(|x| x + 1).unwrap_or(1)).copied().unwrap_or(b'L');
    Ok(match t {
        b'I' => boxed(vm, "Ljava/lang/Integer;", a[i] as u64)?,
        b'J' => boxed(vm, "Ljava/lang/Long;", w(a, i))?,
        b'F' => boxed(vm, "Ljava/lang/Float;", a[i] as u64)?,
        b'D' => boxed(vm, "Ljava/lang/Double;", w(a, i))?,
        b'Z' => boxed(vm, "Ljava/lang/Boolean;", a[i] as u64)?,
        b'C' => boxed(vm, "Ljava/lang/Character;", a[i] as u64)?,
        _ => a[i],
    })
}
fn file_obj(vm: &mut Vm, path: &str) -> VR<Ref> {
    let r = vm.alloc("Ljava/io/File;")?;
    let s = vm.str(path)?;
    vm.xset(r, "path", s as u64);
    Ok(r)
}
fn start_activity(vm: &mut Vm, intent: Ref, req: i32) -> VR<()> {
    let cls = vm.xget(intent, "cls") as Ref;
    if cls == 0 {
        // implicit intent: hand the URL to the player when it is a web link
        let data = vm.xget(intent, "data") as Ref;
        let url = if data != 0 { tostring(vm, data)? } else { String::new() };
        if url.starts_with("http") {
            st(vm).open_url = Some(url);
            return Ok(());
        }
        toast(vm, "No app can handle this action inside KITE");
        return Ok(());
    }
    let name = vm.st(cls);
    launch(vm, &name, intent, req)
}
fn run_async(vm: &mut Vm, task: Ref, params: Ref) -> VR<()> {
    vm.vcall(task, "onPreExecute", "()V", &[])?;
    let r = vm.alloc("Lkite/Async;")?;
    vm.xset(r, "task", task as u64);
    vm.xset(r, "params", params as u64);
    add_task(vm, TaskKind::Run(r), 1, None, task);
    Ok(())
}
pub fn register_async(vm: &mut Vm) {
    vm.reg("Lkite/Async;", &[("run", h!(vm, a, {
        let (t, p) = (vm.xget(a[0], "task") as Ref, vm.xget(a[0], "params") as Ref);
        let res = vm.vcall(t, "doInBackground", "([Ljava/lang/Object;)Ljava/lang/Object;", &[p])?;
        vm.xset(t, "result", res);
        if vm.xget(t, "cancelled") == 0 { vm.vcall(t, "onPostExecute", "(Ljava/lang/Object;)V", &[res as Ref])?; }
        else { vm.vcall(t, "onCancelled", "()V", &[])?; }
        0
    }))]);
}

// ---------- XmlResourceParser over compiled XML resources ----------
pub struct XmlP {
    ev: Vec<(u32, usize, String, Vec<(String, String)>)>,
    pos: usize,
}
crate::host_data!(XmlP);
pub fn xml_parser(vm: &mut Vm, tags: &[(usize, String, std::collections::HashMap<String, String>)]) -> VR<Ref> {
    let mut ev = vec![(0u32, 0usize, String::new(), vec![])];
    let mut open: Vec<(usize, String)> = vec![];
    for (d, name, attrs) in tags {
        while open.last().is_some_and(|o| o.0 >= *d) {
            let (od, on) = open.pop().unwrap();
            ev.push((3, od + 1, on, vec![]));
        }
        let mut a: Vec<(String, String)> = attrs.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        a.sort();
        ev.push((2, d + 1, name.clone(), a));
        open.push((*d, name.clone()));
    }
    while let Some((od, on)) = open.pop() {
        ev.push((3, od + 1, on, vec![]));
    }
    ev.push((1, 0, String::new(), vec![]));
    vm.new_host("Landroid/content/res/XmlResourceParser;", Box::new(XmlP { ev, pos: 0 }))
}
fn xp(vm: &mut Vm, r: Ref) -> VR<&mut XmlP> {
    if vm.host::<XmlP>(r).is_none() {
        return Err(vm.npe("XmlPullParser"));
    }
    Ok(vm.host_mut::<XmlP>(r).unwrap())
}
fn xattr(vm: &mut Vm, r: Ref, name: Ref) -> VR<Option<String>> {
    let n = sarg(vm, name)?.to_string();
    let p = xp(vm, r)?;
    Ok(p.ev.get(p.pos).and_then(|e| e.3.iter().find(|(k, _)| *k == n).map(|x| x.1.clone())))
}
pub fn register_xml(vm: &mut Vm) {
    let list: Vec<(&str, super::vm::HostFn)> = vec![
        ("getEventType", h!(vm, a, { let p = xp(vm, a[0])?; p.ev.get(p.pos).map(|e| e.0).unwrap_or(1) as u64 })),
        ("next", h!(vm, a, { let p = xp(vm, a[0])?; if p.pos + 1 < p.ev.len() { p.pos += 1 } p.ev[p.pos].0 as u64 })),
        ("nextToken", h!(vm, a, { let p = xp(vm, a[0])?; if p.pos + 1 < p.ev.len() { p.pos += 1 } p.ev[p.pos].0 as u64 })),
        ("nextTag", h!(vm, a, { let p = xp(vm, a[0])?; while p.pos + 1 < p.ev.len() { p.pos += 1; if matches!(p.ev[p.pos].0, 2 | 3) { break } } p.ev[p.pos].0 as u64 })),
        ("nextText", h!(vm, a, { let p = xp(vm, a[0])?; if p.pos + 1 < p.ev.len() { p.pos += 1 } vm.intern("")? as u64 })),
        ("getName", h!(vm, a, { let n = { let p = xp(vm, a[0])?; p.ev.get(p.pos).map(|e| e.2.clone()).unwrap_or_default() }; if n.is_empty() { 0 } else { vm.str(&n)? as u64 } })),
        ("getDepth", h!(vm, a, { let p = xp(vm, a[0])?; p.ev.get(p.pos).map(|e| e.1).unwrap_or(0) as u64 })),
        ("getText", h!(vm, a, 0)),
        ("getNamespace", h!(vm, a, vm.intern("")? as u64)),
        ("getAttributeCount", h!(vm, a, { let p = xp(vm, a[0])?; p.ev.get(p.pos).map(|e| if e.0 == 2 { e.3.len() as i64 } else { -1 }).unwrap_or(-1) as u32 as u64 })),
        ("getAttributeName", h!(vm, a, { let n = { let p = xp(vm, a[0])?; p.ev.get(p.pos).and_then(|e| e.3.get(a[1] as usize)).map(|x| x.0.clone()) }; match n { Some(n) => vm.str(&n)? as u64, None => 0 } })),
        ("getAttributeNamespace", h!(vm, a, vm.intern("http://schemas.android.com/apk/res/android")? as u64)),
        ("getAttributeValue(I)", h!(vm, a, { let n = { let p = xp(vm, a[0])?; p.ev.get(p.pos).and_then(|e| e.3.get(a[1] as usize)).map(|x| x.1.clone()) }; match n { Some(n) => vm.str(&n)? as u64, None => 0 } })),
        ("getAttributeValue(Ljava/lang/String;Ljava/lang/String;)", h!(vm, a, { match xattr(vm, a[0], a[2])? { Some(s) => vm.str(&s)? as u64, None => 0 } })),
        ("getAttributeResourceValue(Ljava/lang/String;Ljava/lang/String;I)", h!(vm, a, { match xattr(vm, a[0], a[2])? { Some(s) => s.strip_prefix('@').and_then(|x| x.parse::<u32>().ok()).unwrap_or(a[3]) as u64, None => a[3] as u64 } })),
        ("getAttributeResourceValue(II)", h!(vm, a, { let n = { let p = xp(vm, a[0])?; p.ev.get(p.pos).and_then(|e| e.3.get(a[1] as usize)).map(|x| x.1.clone()) }; n.and_then(|s| s.strip_prefix('@').and_then(|x| x.parse::<u32>().ok())).unwrap_or(a[2]) as u64 })),
        ("getAttributeIntValue(Ljava/lang/String;Ljava/lang/String;I)", h!(vm, a, { match xattr(vm, a[0], a[2])? { Some(s) => { let t = s.trim(); (if let Some(h) = t.strip_prefix("0x") { i64::from_str_radix(h, 16).ok() } else { t.parse::<i64>().ok() }).map(|v| v as i32).unwrap_or(a[3] as i32) as u32 as u64 } None => a[3] as u64 } })),
        ("getAttributeBooleanValue(Ljava/lang/String;Ljava/lang/String;Z)", h!(vm, a, { match xattr(vm, a[0], a[2])? { Some(s) => (s == "true" || s == "1") as u64, None => a[3] as u64 } })),
        ("getAttributeFloatValue", h!(vm, a, { match xattr(vm, a[0], a[2])? { Some(s) => s.parse::<f32>().unwrap_or(f32::from_bits(a[3])).to_bits() as u64, None => a[3] as u64 } })),
        ("getPositionDescription", h!(vm, a, vm.intern("")? as u64)),
        ("getLineNumber", h!(vm, a, 0)),
        ("isEmptyElementTag", h!(vm, a, 0)),
        ("isWhitespace", h!(vm, a, 1)),
        ("require", h!(vm, a, 0)),
        ("setInput", h!(vm, a, 0)),
        ("setFeature", h!(vm, a, 0)),
        ("close", h!(vm, a, 0)),
    ];
    vm.reg("Landroid/content/res/XmlResourceParser;", &list);
    vm.reg("Lorg/xmlpull/v1/XmlPullParser;", &list);
    vm.reg("Landroid/content/res/Resources;", &[
        ("getXml", h!(vm, a, { let path = res_value(vm, a[1]).unwrap_or_default(); match xml_res(vm, &path) { Some(t) => xml_parser(vm, &t)? as u64, None => return Err(vm.throw("Landroid/content/res/Resources$NotFoundException;", &format!("Resource ID #0x{:x}", a[1]))) } })),
        ("getLayout", h!(vm, a, { let path = res_value(vm, a[1]).unwrap_or_default(); match xml_res(vm, &path) { Some(t) => xml_parser(vm, &t)? as u64, None => return Err(vm.throw("Landroid/content/res/Resources$NotFoundException;", &format!("Resource ID #0x{:x}", a[1]))) } })),
        ("getValue(ILandroid/util/TypedValue;Z)", h!(vm, a, { typed_value(vm, a[1], a[2])?; 0 })),
        ("getValueForDensity", h!(vm, a, { typed_value(vm, a[1], a[3])?; 0 })),
    ]);
}
/// Parse a resource value string into a TypedValue type and data word, like aapt2 compiled it.
pub fn typed_parts(val: &str) -> (u32, u32) {
    if let Some(hex) = val.strip_prefix('#') {
        let n = u32::from_str_radix(hex, 16).unwrap_or(0);
        return match hex.len() {
            8 => (0x1c, n),
            6 => (0x1d, n | 0xff00_0000),
            4 => (0x1e, n),
            _ => (0x1f, n),
        };
    }
    match val {
        "true" => return (0x12, u32::MAX),
        "false" => return (0x12, 0),
        _ => (),
    }
    if let Ok(i) = val.parse::<i32>() {
        return (0x10, i as u32);
    }
    let units = [("px", 0u32), ("dip", 1), ("dp", 1), ("sp", 2), ("pt", 3), ("in", 4), ("mm", 5)];
    for (u, code) in units {
        if let Some(num) = val.strip_suffix(u).and_then(|n| n.parse::<f32>().ok()) {
            let data = if num.fract() == 0.0 && num.abs() < (1 << 23) as f32 {
                ((num as i32 as u32) << 8) | code
            } else {
                let m = (num * 128.0).round() as i32 as u32;
                (m << 8) | (1 << 4) | code
            };
            return (5, data);
        }
    }
    if let Some(p) = val.strip_suffix('%').and_then(|n| n.parse::<f32>().ok()) {
        let m = (p / 100.0 * 128.0).round() as i32 as u32;
        return (6, (m << 8) | (1 << 4));
    }
    if let Ok(f) = val.parse::<f32>() {
        return (4, f.to_bits());
    }
    (3, 0)
}
fn typed_value(vm: &mut Vm, id: u32, tv: u32) -> VR<()> {
    let Some(val) = res_value(vm, id) else {
        return Err(vm.throw("Landroid/content/res/Resources$NotFoundException;", &format!("Resource ID #0x{id:x}")));
    };
    let (ty, data) = typed_parts(&val);
    vm.xset(tv, "type", ty as u64);
    vm.xset(tv, "data", data as u64);
    vm.xset(tv, "resourceId", id as u64);
    vm.xset(tv, "assetCookie", 1);
    if ty == 3 {
        let s = vm.str(&val)?;
        vm.xset(tv, "string", s as u64);
    } else {
        vm.xset(tv, "string", 0);
    }
    Ok(())
}

pub fn main_looper(vm: &mut Vm) -> VR<Ref> {
    if st(vm).looper == 0 {
        let r = vm.alloc("Landroid/os/Looper;")?;
        st(vm).looper = r;
    }
    Ok(st(vm).looper)
}
pub fn register_text(vm: &mut Vm) {
    vm.reg("Ljava/text/DecimalFormatSymbols;", &[
        ("getInstance", h!(vm, a, vm.alloc("Ljava/text/DecimalFormatSymbols;")? as u64)),
        ("<init>", h!(vm, a, 0)),
        ("getDecimalSeparator", h!(vm, a, { let v = vm.xget(a[0], "dec"); if v != 0 { v } else { '.' as u64 } })),
        ("getMonetaryDecimalSeparator", h!(vm, a, '.' as u64)),
        ("getGroupingSeparator", h!(vm, a, { let v = vm.xget(a[0], "grp"); if v != 0 { v } else { ',' as u64 } })),
        ("getMinusSign", h!(vm, a, '-' as u64)),
        ("getZeroDigit", h!(vm, a, '0' as u64)),
        ("getPercent", h!(vm, a, '%' as u64)),
        ("getPerMill", h!(vm, a, 0x2030)),
        ("getDigit", h!(vm, a, '#' as u64)),
        ("getPatternSeparator", h!(vm, a, ';' as u64)),
        ("getCurrencySymbol", h!(vm, a, vm.intern("$")? as u64)),
        ("getInternationalCurrencySymbol", h!(vm, a, vm.intern("USD")? as u64)),
        ("getInfinity", h!(vm, a, vm.intern("\u{221e}")? as u64)),
        ("getNaN", h!(vm, a, vm.intern("NaN")? as u64)),
        ("getExponentSeparator", h!(vm, a, vm.intern("E")? as u64)),
        ("setDecimalSeparator", h!(vm, a, { vm.xset(a[0], "dec", a[1] as u64); 0 })),
        ("setGroupingSeparator", h!(vm, a, { vm.xset(a[0], "grp", a[1] as u64); 0 })),
        ("setMinusSign", h!(vm, a, 0)),
        ("setZeroDigit", h!(vm, a, 0)),
        ("setCurrencySymbol", h!(vm, a, 0)),
        ("clone", h!(vm, a, a[0] as u64)),
    ]);
    vm.reg("Ljava/util/Collections;", &[
        ("newSetFromMap", h!(vm, a, { let c = vm.class_named("Ljava/util/LinkedHashSet;")?; let n = super::fw::new_native(vm, c); let r = vm.alloc_n(c, n)?; vm.vcall(r, "<init>", "()V", &[])?; r as u64 })),
    ]);
}

pub fn main_thread(vm: &mut Vm) -> VR<Ref> {
    if vm.tid == 0 {
        if vm.th.obj == 0 {
            let r = vm.alloc("Ljava/lang/Thread;")?;
            vm.th.obj = r;
            vm.roots.push(r);
        }
        return Ok(vm.th.obj);
    }
    Ok(vm.threads.first().and_then(|t| t.as_ref()).map(|t| t.obj).unwrap_or(0))
}

pub fn default_locale(vm: &mut Vm) -> VR<Ref> {
    let c = vm.sym("Ljava/util/Locale;");
    let n = vm.sym("US");
    Ok(vm.fw_static_get(c, n)? as Ref)
}
pub fn register_locales(vm: &mut Vm) {
    vm.reg("Landroid/content/res/Configuration;", &[
        ("getLocales", h!(vm, a, vm.alloc("Landroid/os/LocaleList;")? as u64)),
        ("setLocale", h!(vm, a, { vm.xset(a[0], "locale", a[1] as u64); 0 })),
        ("setLocales", h!(vm, a, 0)),
        ("getLayoutDirection", h!(vm, a, 0)),
        ("isNightModeActive", h!(vm, a, 0)),
        ("setTo", h!(vm, a, 0)),
        ("updateFrom", h!(vm, a, 0)),
        ("diff", h!(vm, a, 0)),
    ]);
    vm.reg("Landroid/os/LocaleList;", &[
        ("get", h!(vm, a, default_locale(vm)? as u64)),
        ("size", h!(vm, a, 1)),
        ("isEmpty", h!(vm, a, 0)),
        ("getDefault", h!(vm, a, vm.alloc("Landroid/os/LocaleList;")? as u64)),
        ("getAdjustedDefault", h!(vm, a, vm.alloc("Landroid/os/LocaleList;")? as u64)),
        ("getEmptyLocaleList", h!(vm, a, vm.alloc("Landroid/os/LocaleList;")? as u64)),
        ("forLanguageTags", h!(vm, a, vm.alloc("Landroid/os/LocaleList;")? as u64)),
        ("toLanguageTags", h!(vm, a, vm.intern("en-US")? as u64)),
        ("indexOf", h!(vm, a, 0)),
        ("<init>", h!(vm, a, 0)),
    ]);
}

/// obtainStyledAttributes in all its forms: ([I), (I[I), (AttributeSet,[I[,II]).
fn styled(vm: &mut Vm, a: &[u32]) -> VR<Ref> {
    let mut set = 0;
    let mut ids = 0;
    let mut style = 0u32;
    for (i, &x) in a.iter().enumerate().skip(1) {
        if x != 0 && vm.arr(x).is_ok() && ids == 0 {
            ids = x;
            if i == 2 && set == 0 {
                style = a[1];
            }
        } else if x != 0 && vm.host::<super::views::AttrSet>(x).is_some() {
            set = x
        }
    }
    let r = super::views::typed_array(vm, set, ids)?;
    if style != 0 {
        // values from an explicit style resource take precedence over the theme
        let list: Vec<u32> = match vm.arr(ids) { Ok(Arr::I32(v)) => v.iter().map(|x| *x as u32).collect(), _ => vec![] };
        let vals: Vec<Option<String>> = list.iter().map(|id| style_value(vm, style, *id)).collect();
        if let Some(t) = vm.host_mut::<super::views::Typed>(r) {
            for (i, v) in vals.into_iter().enumerate() {
                if v.is_some() {
                    t.vals[i] = v
                }
            }
        }
    }
    Ok(r)
}
fn resolve_attr(vm: &mut Vm, attr: u32, out: Ref, resolve_refs: bool) -> VR<u64> {
    let Some(mut v) = theme_value(vm, attr) else { return Ok(0) };
    let mut res_id = 0u32;
    if let Some(id) = v.strip_prefix('@').and_then(|x| x.parse::<u32>().ok()) {
        res_id = id;
        if resolve_refs {
            if let Some(x) = res_value(vm, id) {
                v = x
            }
        }
    }
    let (ty, data) = if let Some(c) = parse_color(&v) {
        (0x1c, c)
    } else if let Some(id) = v.strip_prefix('@').and_then(|x| x.parse::<u32>().ok()) {
        (1, id)
    } else if v == "true" || v == "false" {
        (0x12, (v == "true") as u32)
    } else if let Ok(n) = v.parse::<i32>() {
        (0x10, n as u32)
    } else if let Ok(f) = v.parse::<f32>() {
        (4, f.to_bits())
    } else {
        (3, 0)
    };
    if out != 0 {
        vm.xset(out, "type", ty);
        vm.xset(out, "data", data as u64);
        vm.xset(out, "resourceId", res_id as u64);
        if ty == 3 {
            let s = vm.str(&v)?;
            vm.xset(out, "string", s as u64);
        }
    }
    Ok(1)
}

/// Class descriptor of a ComponentName, such as "Lpkg/Cls;".
fn component_cls(vm: &mut Vm, cn: u32) -> String {
    if cn == 0 {
        return String::new();
    }
    let s = vm.xget(cn, "cls") as Ref;
    if s == 0 { String::new() } else { vm.st(s) }
}
fn component_init(vm: &mut Vm, a: &[u32]) -> VR<()> {
    // (Context, Class), (Context, String) or (String, String): the last argument names the class.
    let last = *a.last().unwrap_or(&0);
    if last == 0 || a.len() < 3 {
        return Ok(());
    }
    let desc = if vm.class_name_of(last) == "Ljava/lang/Class;" {
        let c = super::jlib::class_cid(vm, last)?;
        vm.cname(c).to_string()
    } else {
        let n = vm.st(last);
        let pkg = st(vm).package.clone();
        let full = if n.starts_with('.') { format!("{pkg}{n}") } else { n };
        format!("L{};", full.replace('.', "/"))
    };
    let s = vm.str(&desc)?;
    vm.xset(a[0], "cls", s as u64);
    Ok(())
}
/// PackageManager lookups of manifest components: missing ones throw NameNotFoundException like Android.
fn component_info(vm: &mut Vm, kind: &str, cls: &str, info_cls: &str) -> VR<Ref> {
    let found = st(vm).components.iter().find(|c| (c.0 == kind || (kind == "activity" && c.0 == "activity-alias")) && c.1 == cls).cloned();
    let Some((_, _, meta)) = found else {
        let n = cls.trim_start_matches('L').trim_end_matches(';').replace('/', ".");
        return Err(vm.throw("Landroid/content/pm/PackageManager$NameNotFoundException;", &n));
    };
    let r = vm.alloc(info_cls)?;
    let pkg = st(vm).package.clone();
    let ps = vm.str(&pkg)?;
    vm.xset(r, "packageName", ps as u64);
    if kind == "application" {
        vm.xset(r, "targetSdkVersion", 30);
    } else {
        let n = vm.str(&cls.trim_start_matches('L').trim_end_matches(';').replace('/', "."))?;
        vm.xset(r, "name", n as u64);
    }
    if !meta.is_empty() {
        let b = vm.alloc("Landroid/os/Bundle;")?;
        vm.invoke_host("Landroid/os/Bundle;", "<init>", "()V", &[b])?;
        for (k, v) in meta {
            let key = vm.str(&k)?;
            let val = match v.as_str() {
                "true" | "false" => boxed(vm, "Ljava/lang/Boolean;", (v == "true") as u64)?,
                _ => match v.parse::<i32>() {
                    Ok(i) if !v.starts_with('@') => boxed(vm, "Ljava/lang/Integer;", i as u32 as u64)?,
                    _ => vm.str(&v)?,
                },
            };
            map_put(vm, b, key, val)?;
        }
        vm.xset(r, "metaData", b as u64);
    }
    Ok(r)
}
