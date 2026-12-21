//! Android framework state: activity stack, resources, view tree, tasks
//! (Handler, Timer, executors), and the JSON protocol the player renders.
use super::jlib::*;
use super::jlib2::Files;
use super::resources::{self, Table};
use super::vm::{fatal, Native, Ref, Vm, VR};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Default, Clone)]
pub struct V {
    pub parent: Ref,
    pub children: Vec<Ref>,
    pub kind: String,
    pub id: i32,
    pub text: String,
    pub hint: String,
    pub fg: Option<u32>,
    pub bg: Option<u32>,
    pub bgimg: Option<String>,
    pub radius: f32,
    pub size: f32,
    pub vis: u8,
    pub disabled: bool,
    pub checked: bool,
    pub progress: i32,
    pub max: i32,
    pub row: bool,
    pub gravity: i32,
    pub lgravity: i32,
    pub weight: f32,
    pub lw: i32,
    pub lh: i32,
    pub margin: [i32; 4],
    pub pad: [i32; 4],
    pub click: Ref,
    pub long: Ref,
    pub touch: Ref,
    pub checkl: Ref,
    pub seekl: Ref,
    pub keyl: Ref,
    pub watchers: Vec<Ref>,
    pub itemc: Ref,
    pub iteml: Ref,
    pub items_sel: Ref,
    pub editor: Ref,
    pub adapter: Ref,
    pub img: Option<String>,
    pub tag: Ref,
    pub tags: Vec<(i32, Ref)>,
    pub alpha: f32,
    pub tx: f32,
    pub ty: f32,
    pub rot: f32,
    pub scale: [f32; 2],
    pub rect: [f32; 4],
    pub mw: i32,
    pub mh: i32,
    pub sy: i32,
    pub input: i32,
    pub bold: bool,
    pub custom: bool,
    pub dirty: bool,
    pub draws: Vec<Value>,
    pub handler: String,
    pub entries: Vec<String>,
    pub sel: i32,
    pub abs: bool,
    pub lines: i32,
    pub rules: Vec<(u8, i32)>,
    pub focus: bool,
    pub scroll_to: Option<i32>,
    pub web: Option<String>,
    pub gl: bool,
    pub surface: Ref,
    pub italic: bool,
    pub align: u8,
    pub elevation: f32,
    pub list_items: Vec<Ref>,
}
#[derive(Clone)]
pub enum PVal {
    I(i32),
    L(i64),
    F(f32),
    B(bool),
    S(String),
    Set(Vec<String>),
}
pub struct Act {
    pub obj: Ref,
    pub root: Ref,
    pub class: String,
    pub req: i32,
    pub result: (i32, Ref),
    pub menu: Ref,
    pub title: String,
    pub finished: bool,
    pub decor: Ref,
    pub fullscreen: bool,
    /// Set once the window is shown after onResume; views report attached only then.
    pub attached: bool,
}
#[derive(Clone)]
pub enum TaskKind {
    Run(Ref),
    Msg(Ref, Ref),
    Future(Ref, Ref),
    Timer(Ref),
    Choreo(Ref),
    Anim(Ref),
}
pub struct Task {
    pub id: u64,
    pub due: Instant,
    pub kind: TaskKind,
    pub period: Option<u64>,
    pub owner: Ref,
}
pub struct Dialog {
    pub obj: Ref,
    pub title: String,
    pub msg: String,
    pub buttons: [(String, Ref); 3],
    pub items: Vec<String>,
    pub items_l: Ref,
    pub view: Ref,
    pub checked: Vec<bool>,
    pub single: i32,
    pub cancel: Ref,
    pub dismiss: Ref,
    pub cancelable: bool,
}
pub struct Droid {
    pub files: Files,
    pub apk: Arc<[u8]>,
    pub package: String,
    pub label: String,
    pub table: Table,
    pub names: HashMap<String, u32>,
    pub xml: HashMap<String, Vec<Vec<(usize, String, HashMap<String, String>)>>>,
    pub entry: String,
    pub w: i32,
    pub h: i32,
    pub views: HashMap<Ref, V>,
    pub acts: Vec<Act>,
    pub prefs: BTreeMap<String, BTreeMap<String, PVal>>,
    pub prefs_dirty: bool,
    pub tasks: Vec<Task>,
    pub next_task: u64,
    pub toasts: Vec<String>,
    pub dialogs: Vec<Dialog>,
    pub audio: Vec<Value>,
    pub sensors: Vec<(Ref, i32)>,
    pub tilt: [f32; 3],
    pub frame: bool,
    pub app: Ref,
    pub ctx_res: Ref,
    pub internet: bool,
    pub consent: Option<fn(&str) -> bool>,
    pub log: Vec<String>,
    pub keys_down: Vec<i32>,
    pub open_url: Option<String>,
    pub clip: String,
    pub dbs: HashMap<String, super::sqlite::Db>,
    pub bitmaps: HashMap<Ref, super::gfx::Bmp>,
    pub gl: super::gles::Gl,
    pub sounds: HashMap<i32, String>,
    pub next_sound: i32,
    pub perms: Vec<String>,
    /// Manifest components: (tag, class descriptor, meta-data name/value pairs). The application itself uses an empty descriptor.
    pub components: Vec<(String, String, Vec<(String, String)>)>,
    pub wake: Option<Instant>,
    pub receivers: Vec<(Ref, Ref)>,
    pub layout_gen: u64,
    pub last_layout: HashMap<Ref, [f32; 4]>,
    pub title_bar: bool,
    pub orientation: i32,
    pub pending_results: Vec<(Ref, i32, i32, Ref)>,
    pub focused: Ref,
    pub ime: bool,
    pub statics_saved: bool,
    pub frame_count: u64,
    pub anims: Vec<Ref>,
    pub native: Option<std::rc::Rc<std::cell::RefCell<super::nativelib::NativeState>>>,
    pub app_class: Option<String>,
    pub unsafe_fields: Vec<(u32, String, bool)>,
    pub looper: Ref,
    pub styles: resources::Styles,
    pub theme: u32,
    pub theme_cache: Option<HashMap<u32, String>>,
}
impl Droid {
    pub fn new(apk: Arc<[u8]>, package: String, label: String, entry: String, table: Table, names: HashMap<String, u32>) -> Self {
        Droid {
            files: Files::default(),
            apk,
            package,
            label,
            table,
            names,
            xml: HashMap::new(),
            entry,
            w: 480,
            h: 760,
            views: HashMap::new(),
            acts: vec![],
            prefs: BTreeMap::new(),
            prefs_dirty: false,
            tasks: vec![],
            next_task: 1,
            toasts: vec![],
            dialogs: vec![],
            audio: vec![],
            sensors: vec![],
            tilt: [0.; 3],
            frame: false,
            app: 0,
            ctx_res: 0,
            internet: false,
            consent: None,
            log: vec![],
            keys_down: vec![],
            open_url: None,
            clip: String::new(),
            dbs: HashMap::new(),
            bitmaps: HashMap::new(),
            gl: Default::default(),
            sounds: HashMap::new(),
            next_sound: 1,
            perms: vec![],
            components: vec![],
            wake: None,
            receivers: vec![],
            layout_gen: 0,
            last_layout: HashMap::new(),
            title_bar: true,
            orientation: -1,
            pending_results: vec![],
            focused: 0,
            ime: false,
            statics_saved: false,
            frame_count: 0,
            anims: vec![],
            native: None,
            app_class: None,
            unsafe_fields: vec![],
            looper: 0,
            styles: Default::default(),
            theme: 0,
            theme_cache: None,
        }
    }
}
pub fn st(vm: &mut Vm) -> &mut Droid {
    vm.ext.as_mut().and_then(|e| e.downcast_mut::<Droid>()).expect("Android state")
}
pub fn files(vm: &mut Vm) -> &mut Files {
    &mut st(vm).files
}
pub fn roots(d: &Droid) -> Vec<Ref> {
    let mut out = vec![d.app, d.ctx_res, d.looper];
    for (k, v) in &d.views {
        out.push(*k);
        out.extend(v.children.iter().copied());
        out.extend([v.click, v.long, v.touch, v.checkl, v.seekl, v.keyl, v.itemc, v.iteml, v.items_sel, v.editor, v.adapter, v.tag, v.parent, v.surface]);
        out.extend(v.watchers.iter().copied());
        out.extend(v.tags.iter().map(|t| t.1));
        out.extend(v.list_items.iter().copied());
    }
    for a in &d.acts {
        out.extend([a.obj, a.root, a.result.1, a.menu, a.decor]);
    }
    for t in &d.tasks {
        out.push(t.owner);
        match t.kind {
            TaskKind::Run(r) | TaskKind::Timer(r) | TaskKind::Choreo(r) | TaskKind::Anim(r) => out.push(r),
            TaskKind::Msg(a, b) | TaskKind::Future(a, b) => out.extend([a, b]),
        }
    }
    for dl in &d.dialogs {
        out.extend([dl.obj, dl.items_l, dl.view, dl.cancel, dl.dismiss]);
        out.extend(dl.buttons.iter().map(|b| b.1));
    }
    for s in &d.sensors {
        out.push(s.0)
    }
    for r in &d.receivers {
        out.extend([r.0, r.1])
    }
    for p in &d.pending_results {
        out.extend([p.0, p.3])
    }
    out.extend(d.bitmaps.keys().copied());
    out.extend(d.anims.iter().copied());
    out.extend(d.gl.refs());
    if let Some(n) = &d.native {
        out.extend(n.borrow().globals.iter().copied());
    }
    out
}

// ---------- resources ----------
pub fn res_value(vm: &mut Vm, id: u32) -> Option<String> {
    let d = st(vm);
    d.table.get(&id).map(|v| resources::resolve(&d.table, v))
}
pub fn res_string(vm: &mut Vm, id: u32) -> VR<String> {
    match res_value(vm, id) {
        Some(s) => Ok(unescape(&s)),
        None => Err(vm.throw("Landroid/content/res/Resources$NotFoundException;", &format!("String resource ID #0x{id:x}"))),
    }
}
fn unescape(s: &str) -> String {
    let t = s.trim_matches('"');
    t.replace("\\n", "\n").replace("\\'", "'").replace("\\\"", "\"").replace("\\t", "\t")
}
pub fn parse_color(s: &str) -> Option<u32> {
    let h = s.strip_prefix('#')?;
    let v = u32::from_str_radix(h, 16).ok()?;
    Some(match h.len() {
        8 => v,
        6 => 0xff000000 | v,
        4 => {
            let (a, r, g, b) = ((v >> 12) & 15, (v >> 8) & 15, (v >> 4) & 15, v & 15);
            (a * 17) << 24 | (r * 17) << 16 | (g * 17) << 8 | b * 17
        }
        3 => {
            let (r, g, b) = ((v >> 8) & 15, (v >> 4) & 15, v & 15);
            0xff000000 | (r * 17) << 16 | (g * 17) << 8 | b * 17
        }
        _ => return None,
    })
}
pub fn res_color(vm: &mut Vm, id: u32) -> u32 {
    let Some(v) = res_value(vm, id) else {
        return match id {
            0x0106000b => 0xffffffff,
            0x0106000d => 0,
            _ => 0xff000000,
        };
    };
    if let Some(c) = parse_color(&v) {
        return c;
    }
    if v.starts_with("res/") && v.ends_with(".xml") {
        // color state list: use the default item
        if let Some(tags) = xml_res(vm, &v) {
            for (_, n, a) in tags.iter().rev() {
                if n == "item" {
                    if let Some(c) = a.get("color") {
                        let c = resources::resolve(&st(vm).table, c);
                        if let Some(x) = parse_color(&c) {
                            let alpha = a.get("alpha").and_then(|x| x.parse::<f32>().ok()).unwrap_or(1.);
                            return ((((x >> 24) as f32 * alpha) as u32) << 24) | (x & 0xffffff);
                        }
                    }
                }
            }
        }
    }
    0xff000000
}
pub fn res_dimen(vm: &mut Vm, id: u32) -> f32 {
    res_value(vm, id).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.)
}
pub fn xml_res(vm: &mut Vm, path: &str) -> Option<Vec<(usize, String, HashMap<String, String>)>> {
    if let Some(v) = st(vm).xml.get(path) {
        return v.first().cloned();
    }
    let bytes = zip_entry(vm, path, 1 << 20)?;
    let tags = resources::xml(&bytes).ok()?;
    st(vm).xml.insert(path.to_string(), vec![tags.clone()]);
    Some(tags)
}
pub fn zip_entry(vm: &mut Vm, name: &str, max: u64) -> Option<Vec<u8>> {
    use std::io::Read;
    let apk = st(vm).apk.clone();
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(&apk[..])).ok()?;
    let f = z.by_name(name).ok()?;
    if f.size() > max {
        return None;
    }
    let mut out = vec![];
    f.take(max).read_to_end(&mut out).ok()?;
    Some(out)
}
pub fn zip_names(vm: &mut Vm, prefix: &str) -> Vec<String> {
    let apk = st(vm).apk.clone();
    let Ok(z) = zip::ZipArchive::new(std::io::Cursor::new(&apk[..])) else { return vec![] };
    z.file_names().filter(|n| n.starts_with(prefix)).map(String::from).collect()
}

// ---------- views ----------
/// Nearest framework class of an object (an app's LinearLayout subclass is a LinearLayout).
pub fn fw_kind(vm: &mut Vm, r: Ref) -> String {
    let Some(c) = vm.cls_of(r) else { return String::new() };
    let mut cur = Some(c);
    while let Some(x) = cur {
        let k = &vm.classes[x as usize];
        if k.fw {
            return vm.name(k.name).to_string();
        }
        cur = k.sup;
    }
    String::new()
}
pub fn v(vm: &mut Vm, r: Ref) -> VR<&mut V> {
    if r == 0 {
        return Err(vm.npe("view is null"));
    }
    let kind = vm.class_name_of(r);
    let fw = fw_kind(vm, r);
    let d = st(vm);
    Ok(d.views.entry(r).or_insert_with(|| V {
        kind: if fw.is_empty() { kind } else { fw },
        alpha: 1.,
        scale: [1., 1.],
        lw: -2,
        lh: -2,
        max: 100,
        size: 14.,
        ..Default::default()
    }))
}
pub fn vget(vm: &Vm, r: Ref) -> Option<&V> {
    vm.ext.as_ref()?.downcast_ref::<Droid>()?.views.get(&r)
}
pub fn add_child(vm: &mut Vm, parent: Ref, child: Ref, index: i32) -> VR<()> {
    if parent == child || child == 0 {
        return fatal("Invalid child view");
    }
    let old = v(vm, child)?.parent;
    if old != 0 {
        if old == parent {
            return Ok(());
        }
        return Err(vm.throw("Ljava/lang/IllegalStateException;", "The specified child already has a parent. You must call removeView() on the child's parent first."));
    }
    v(vm, child)?.parent = parent;
    let p = v(vm, parent)?;
    if index < 0 || index as usize >= p.children.len() {
        p.children.push(child)
    } else {
        p.children.insert(index as usize, child)
    }
    p.dirty = true;
    if is_attached(vm, parent) {
        dispatch_attach(vm, child, true)?;
    }
    Ok(())
}
pub fn remove_child(vm: &mut Vm, parent: Ref, child: Ref) -> VR<()> {
    let was = st(vm).views.get(&parent).is_some_and(|p| p.children.contains(&child)) && is_attached(vm, parent);
    v(vm, parent)?.children.retain(|c| *c != child);
    if let Some(c) = st(vm).views.get_mut(&child) {
        c.parent = 0
    }
    if was {
        dispatch_attach(vm, child, false)?;
    }
    Ok(())
}
/// True when the view's top ancestor is the decor of a shown activity window.
pub fn is_attached(vm: &mut Vm, view: Ref) -> bool {
    let mut cur = view;
    for _ in 0..512 {
        let Some(p) = st(vm).views.get(&cur).map(|x| x.parent) else { return false };
        if p == 0 {
            return st(vm).acts.iter().any(|a| a.decor == cur && a.attached && !a.finished);
        }
        cur = p;
    }
    false
}
/// Deliver onAttachedToWindow / onDetachedFromWindow and attach-state listeners to a subtree, parents first.
pub fn dispatch_attach(vm: &mut Vm, root: Ref, attach: bool) -> VR<()> {
    let mut order = vec![];
    let mut stack = vec![root];
    while let Some(r) = stack.pop() {
        if order.len() > 20000 {
            break;
        }
        order.push(r);
        if let Some(x) = st(vm).views.get(&r) {
            stack.extend(x.children.iter().rev().copied());
        }
    }
    for r in order {
        let (m, l) = if attach { ("onAttachedToWindow", "onViewAttachedToWindow") } else { ("onDetachedFromWindow", "onViewDetachedFromWindow") };
        // Attach callbacks run against a partly emulated window; an exception in one
        // view's callback is logged and does not stop the app or the remaining views.
        attach_call(vm, |vm| vm.vcall(r, m, "()V", &[]).map(|_| ()))?;
        let list = vm.xget(r, "__attach_listeners") as Ref;
        if list != 0 {
            let ls = super::jlib::list(vm, list)?.clone();
            for li in ls {
                if li != 0 {
                    attach_call(vm, |vm| vm.vcall(li, l, "(Landroid/view/View;)V", &[r]).map(|_| ()))?;
                }
            }
        }
    }
    Ok(())
}
fn attach_call(vm: &mut Vm, f: impl FnOnce(&mut Vm) -> VR<()>) -> VR<()> {
    match f(vm) {
        Err(super::vm::Ex::Throw(t)) => {
            let msg = vm.describe(t);
            let d = st(vm);
            if d.log.len() < 500 {
                d.log.push(format!("KITE: attach callback threw {msg}"));
            }
            Ok(())
        }
        r => r,
    }
}
pub fn find_view(vm: &mut Vm, root: Ref, id: i32) -> Ref {
    // View.NO_ID never names a view.
    if id == -1 {
        return 0;
    }
    let mut stack = vec![root];
    let mut n = 0;
    while let Some(r) = stack.pop() {
        n += 1;
        if n > 20000 {
            break;
        }
        let Some(x) = vget(vm, r) else { continue };
        if x.id == id && r != 0 {
            return r;
        }
        stack.extend(x.children.iter().rev());
    }
    0
}
pub fn cur_act(vm: &mut Vm) -> Option<&mut Act> {
    st(vm).acts.iter_mut().rev().find(|a| !a.finished)
}
pub fn act_of(vm: &mut Vm, r: Ref) -> Option<usize> {
    st(vm).acts.iter().position(|a| a.obj == r)
}

// ---------- tasks ----------
pub fn add_task(vm: &mut Vm, kind: TaskKind, delay: u64, period: Option<u64>, owner: Ref) -> u64 {
    let d = st(vm);
    let id = d.next_task;
    d.next_task += 1;
    if d.tasks.len() > 20000 {
        d.tasks.remove(0);
    }
    d.tasks.push(Task { id, due: Instant::now() + Duration::from_millis(delay.min(86_400_000 * 30)), kind, period, owner });
    id
}
pub fn delay_task(vm: &mut Vm, r: Ref, ms: u64) -> VR<u64> {
    Ok(add_task(vm, TaskKind::Timer(r), ms, None, 0))
}
pub fn repeat_task(vm: &mut Vm, r: Ref, delay: u64, period: u64) -> VR<u64> {
    Ok(add_task(vm, TaskKind::Timer(r), delay, Some(period.max(1)), 0))
}
pub fn future_task(vm: &mut Vm, r: Ref, fut: Ref, delay: u64) -> VR<u64> {
    Ok(add_task(vm, TaskKind::Future(r, fut), delay, None, 0))
}
pub fn cancel_task(vm: &mut Vm, r: Ref) {
    st(vm).tasks.retain(|t| !matches!(t.kind, TaskKind::Timer(x) | TaskKind::Run(x) | TaskKind::Future(x, _) if x == r));
}
pub fn cancel_timer(vm: &mut Vm, timer: Ref) {
    let owned: Vec<Ref> = st(vm).tasks.iter().filter_map(|t| match t.kind { TaskKind::Timer(x) => Some(x), _ => None }).collect();
    for x in owned {
        if vm.xget(x, "timer") == timer as u64 {
            cancel_task(vm, x)
        }
    }
}
fn run_task(vm: &mut Vm, t: &Task) -> VR<()> {
    match t.kind {
        TaskKind::Run(r) | TaskKind::Timer(r) => {
            vm.vcall(r, "run", "()V", &[])?;
        }
        TaskKind::Msg(h, m) => {
            let cb = vm.xget(m, "callback") as Ref;
            if cb != 0 {
                vm.vcall(cb, "run", "()V", &[])?;
            } else {
                let hcb = vm.xget(h, "cb") as Ref;
                let handled = if hcb != 0 { vm.vcall(hcb, "handleMessage", "(Landroid/os/Message;)Z", &[m])? != 0 } else { false };
                if !handled {
                    vm.vcall(h, "handleMessage", "(Landroid/os/Message;)V", &[m])?;
                }
            }
        }
        TaskKind::Future(r, f) => {
            if vm.xget(f, "cancelled") == 0 {
                let res = if vm.guest_method(r, "call", "()Ljava/lang/Object;").is_some() {
                    vm.vcall(r, "call", "()Ljava/lang/Object;", &[])?
                } else {
                    vm.vcall(r, "run", "()V", &[])?;
                    0
                };
                vm.xset(f, "result", res);
                vm.xset(f, "done", 1);
            }
        }
        TaskKind::Choreo(cb) => {
            let ns = vm.started.elapsed().as_nanos() as u64 + 1_000_000_000;
            vm.vcall(cb, "doFrame", "(J)V", &[ns as u32, (ns >> 32) as u32])?;
        }
        TaskKind::Anim(a) => super::views::anim_step(vm, a)?,
    }
    Ok(())
}
pub fn run_due(vm: &mut Vm, budget: Duration) -> VR<()> {
    let start = Instant::now();
    let mut n = 0;
    loop {
        if start.elapsed() > budget || n > 2000 {
            break;
        }
        let now = Instant::now();
        let d = st(vm);
        let Some(i) = d.tasks.iter().enumerate().filter(|(_, t)| t.due <= now).min_by_key(|(_, t)| (t.due, t.id)).map(|(i, _)| i) else { break };
        let t = d.tasks.remove(i);
        if let Some(p) = t.period {
            let next = (t.due + Duration::from_millis(p)).max(now);
            d.tasks.push(Task { id: t.id, due: next, kind: t.kind.clone(), period: t.period, owner: t.owner });
        }
        n += 1;
        guard(vm, |vm| run_task(vm, &t))?;
    }
    Ok(())
}
/// Run guest code from the event loop; an uncaught guest exception ends the app the way Android would.
pub fn guard<T>(vm: &mut Vm, f: impl FnOnce(&mut Vm) -> VR<T>) -> VR<Option<T>> {
    match f(vm) {
        Ok(v) => Ok(Some(v)),
        Err(super::vm::Ex::Throw(t)) => {
            let msg = vm.describe(t);
            let at = vm.traces.get(&t).map(|s| format!(" [at {s}]")).unwrap_or_default();
            Err(super::vm::Ex::Fatal(format!("The app stopped: {msg}{at}")))
        }
        Err(e) => Err(e),
    }
}

// ---------- activities ----------
pub fn launch(vm: &mut Vm, class: &str, intent: Ref, req: i32) -> VR<()> {
    let sym = vm.sym(class);
    if !vm.defs.contains_key(&sym) {
        return Err(vm.throw("Landroid/content/ActivityNotFoundException;", &format!("Unable to find explicit activity class {class}")));
    }
    if st(vm).acts.len() >= 16 {
        return fatal("Too many open activities");
    }
    let c = vm.class(sym)?;
    vm.init_class(c)?;
    let obj = vm.alloc_n(c, Native::None)?;
    let intent = if intent == 0 { super::misc::new_intent(vm, class)? } else { intent };
    vm.xset(obj, "__intent", intent as u64);
    if let Some(a) = cur_act(vm) {
        let prev = a.obj;
        guard(vm, |vm| vm.vcall(prev, "onPause", "()V", &[]))?;
    }
    st(vm).acts.push(Act { obj, root: 0, class: class.into(), req, result: (0, 0), menu: 0, title: String::new(), finished: false, decor: 0, fullscreen: false, attached: false });
    let (n, d) = (vm.sym("<init>"), vm.sym("()V"));
    if let Some(m) = vm.find_method(c, n, d) {
        if vm.methods[m as usize].code.is_some() {
            guard(vm, |vm| vm.call(m, &[obj]))?;
        }
    }
    guard(vm, |vm| vm.vcall(obj, "attachBaseContext", "(Landroid/content/Context;)V", &[obj]))?;
    guard(vm, |vm| vm.vcall(obj, "onCreate", "(Landroid/os/Bundle;)V", &[0]))?;
    if st(vm).acts.iter().any(|a| a.obj == obj && a.finished) {
        return Ok(());
    }
    for m in ["onStart", "onPostCreate", "onResume", "onPostResume"] {
        let desc = if m == "onPostCreate" { "(Landroid/os/Bundle;)V" } else { "()V" };
        let args: &[u32] = if m == "onPostCreate" { &[0] } else { &[] };
        guard(vm, |vm| vm.vcall(obj, m, desc, args))?;
    }
    if let Some(i) = act_of(vm, obj) {
        let decor = super::views::ensure_decor(vm, i)?;
        st(vm).acts[i].attached = true;
        guard(vm, |vm| dispatch_attach(vm, decor, true))?;
    }
    guard(vm, |vm| vm.vcall(obj, "onWindowFocusChanged", "(Z)V", &[1]))?;
    super::views::build_menu(vm, obj)?;
    Ok(())
}
pub fn finish(vm: &mut Vm, obj: Ref) -> VR<()> {
    let Some(i) = act_of(vm, obj) else { return Ok(()) };
    if st(vm).acts[i].finished {
        return Ok(());
    }
    st(vm).acts[i].finished = true;
    Ok(())
}
/// Tear down finished activities and resume the one below, delivering results.
pub fn settle(vm: &mut Vm) -> VR<()> {
    for _ in 0..8 {
        let Some(i) = st(vm).acts.iter().rposition(|a| a.finished) else { return Ok(()) };
        let a = st(vm).acts.remove(i);
        let top = i == st(vm).acts.len();
        guard(vm, |vm| vm.vcall(a.obj, "onPause", "()V", &[]))?;
        guard(vm, |vm| vm.vcall(a.obj, "onStop", "()V", &[]))?;
        guard(vm, |vm| vm.vcall(a.obj, "onDestroy", "()V", &[]))?;
        if top {
            if let Some(prev) = st(vm).acts.last().map(|p| p.obj) {
                if a.req >= 0 {
                    let (code, data) = a.result;
                    guard(vm, |vm| vm.vcall(prev, "onActivityResult", "(IILandroid/content/Intent;)V", &[a.req as u32, code as u32, data]))?;
                }
                guard(vm, |vm| vm.vcall(prev, "onRestart", "()V", &[]))?;
                guard(vm, |vm| vm.vcall(prev, "onStart", "()V", &[]))?;
                guard(vm, |vm| vm.vcall(prev, "onResume", "()V", &[]))?;
            }
        }
    }
    Ok(())
}

// ---------- startup ----------
pub fn start(vm: &mut Vm) -> VR<()> {
    super::views::register(vm);
    super::gfx::register(vm);
    super::misc::register(vm);
    super::sqlite::register(vm);
    super::gles::register(vm);
    // Application subclass
    let app_cls = st(vm).package.clone();
    let _ = app_cls;
    let appname = vm.xget(0, "");
    let _ = appname;
    let app = match std::env::var("__never").ok() {
        Some(_) => 0,
        None => 0,
    };
    let _ = app;
    let entry = st(vm).entry.clone();
    let app_class = st(vm).app_class.clone();
    let app = match app_class {
        Some(c) => {
            let sym = vm.sym(&c);
            let cid = vm.class(sym)?;
            vm.init_class(cid)?;
            let r = vm.alloc_n(cid, Native::None)?;
            let (n, d) = (vm.sym("<init>"), vm.sym("()V"));
            if let Some(m) = vm.find_method(cid, n, d) {
                if vm.methods[m as usize].code.is_some() {
                    guard(vm, |vm| vm.call(m, &[r]))?;
                }
            }
            st(vm).app = r;
            guard(vm, |vm| vm.vcall(r, "attachBaseContext", "(Landroid/content/Context;)V", &[r]))?;
            guard(vm, |vm| vm.vcall(r, "onCreate", "()V", &[]))?;
            r
        }
        None => {
            let r = vm.alloc("Landroid/app/Application;")?;
            st(vm).app = r;
            r
        }
    };
    let _ = app;
    // The home screen starts the launcher activity with ACTION_MAIN.
    let intent = super::misc::new_intent(vm, &entry)?;
    let action = vm.intern("android.intent.action.MAIN")?;
    vm.xset(intent, "action", action as u64);
    launch(vm, &entry, intent, -1)?;
    settle(vm)?;
    Ok(())
}

// ---------- events ----------
fn hex(input: &str) -> Option<String> {
    if !input.is_ascii() || input.len() % 2 != 0 || input.len() > 1 << 20 {
        return None;
    }
    let raw = (0..input.len()).step_by(2).map(|i| u8::from_str_radix(&input[i..i + 2], 16).ok()).collect::<Option<Vec<_>>>()?;
    String::from_utf8(raw).ok()
}
pub fn event(vm: &mut Vm, input: &str) -> VR<Value> {
    let mut parts = input.split('/');
    let action = parts.next().unwrap_or("");
    let nums: Vec<f32> = input.split('/').skip(1).filter_map(|x| x.parse().ok()).collect();
    let n = |i: usize| nums.get(i).copied().unwrap_or(0.);
    vm.fuel = 400_000_000;
    match action {
        "state" | "frame" | "tick" => (),
        "screen" => {
            let (w, h) = (n(0) as i32, n(1) as i32);
            if w >= 200 && h >= 200 && w <= 8192 && h <= 8192 && (w, h) != (st(vm).w, st(vm).h) {
                st(vm).w = w;
                st(vm).h = h;
                super::views::relayout_all(vm)?;
            }
        }
        "click" => super::views::click(vm, n(0) as Ref)?,
        "longclick" => super::views::long_click(vm, n(0) as Ref)?,
        "check" => super::views::set_checked_event(vm, n(0) as Ref, n(1) != 0.)?,
        "item" => super::views::item_click(vm, n(0) as Ref, n(1) as i32, false)?,
        "itemlong" => super::views::item_click(vm, n(0) as Ref, n(1) as i32, true)?,
        "select" => super::views::item_click(vm, n(0) as Ref, n(1) as i32, false)?,
        "edit" => {
            let key = n(0) as Ref;
            let text = hex(input.split('/').nth(2).unwrap_or("")).unwrap_or_default();
            super::views::edit(vm, key, &text)?;
        }
        "enter" => super::views::editor_action(vm, n(0) as Ref)?,
        "focus" => {
            st(vm).focused = n(0) as Ref;
        }
        "progress" => super::views::progress_event(vm, n(0) as Ref, n(1) as i32)?,
        "scroll" => {
            if let Some(x) = st(vm).views.get_mut(&(n(0) as Ref)) {
                x.sy = n(1) as i32
            }
        }
        "touch" => super::views::touch(vm, n(0) as Ref, n(1) as i32, n(2), n(3), n(4) as i32)?,
        "key" | "keyup" => super::views::key(vm, n(0) as i32, action == "key")?,
        "back" => super::views::back(vm)?,
        "menu" => super::views::menu_item(vm, n(0) as i32)?,
        "dialog" => super::views::dialog_button(vm, n(0) as i32, n(1) as i32)?,
        "dialogitem" => super::views::dialog_item(vm, n(0) as i32, n(1) as i32)?,
        "dialogcancel" => super::views::dialog_cancel(vm)?,
        "layout" => {
            let text = hex(input.split('/').nth(1).unwrap_or("")).unwrap_or_default();
            let list: Vec<[f32; 5]> = serde_json::from_str(&text).unwrap_or_default();
            super::views::layout_report(vm, &list)?;
        }
        "sensor" => {
            st(vm).tilt = [n(0), n(1), n(2)];
        }
        "pause" | "resume" => {
            if let Some(a) = cur_act(vm).map(|a| a.obj) {
                let m = if action == "pause" { "onPause" } else { "onResume" };
                guard(vm, |vm| vm.vcall(a, m, "()V", &[]))?;
                if action == "pause" {
                    guard(vm, |vm| vm.vcall(a, "onSaveInstanceState", "(Landroid/os/Bundle;)V", &[0]))?;
                    guard(vm, |vm| vm.vcall(a, "onStop", "()V", &[]))?;
                } else {
                    guard(vm, |vm| vm.vcall(a, "onStart", "()V", &[]))?;
                }
            }
        }
        "restore" => {
            let text = hex(parts.next().unwrap_or("")).unwrap_or_default();
            super::misc::restore_saved(vm, &text);
        }
        "net" => {}
        _ => return fatal("Unknown player action"),
    }
    settle(vm)?;
    run_due(vm, Duration::from_millis(12))?;
    vm.schedule(Duration::from_millis(10))?;
    run_due(vm, Duration::from_millis(4))?;
    settle(vm)?;
    super::views::sensors(vm)?;
    super::views::draw_dirty(vm)?;
    super::gles::frame(vm)?;
    let roots_now = roots(st(vm));
    vm.maybe_gc(&roots_now);
    if st(vm).acts.is_empty() {
        return Ok(json!({"closed": true, "toast": st(vm).toasts.join("\n")}));
    }
    let mut out = serialize(vm)?;
    let menu = cur_act(vm).map(|a| a.menu).unwrap_or(0);
    if menu != 0 {
        out["mi"] = super::views::menu_json(vm, menu);
    }
    Ok(out)
}
pub fn next_wake_ms(vm: &mut Vm) -> Option<u64> {
    let now = Instant::now();
    let mut best = vm.next_wake();
    for t in &st(vm).tasks {
        best = Some(best.map_or(t.due, |b: Instant| b.min(t.due)))
    }
    best.map(|b| b.saturating_duration_since(now).as_millis() as u64)
}
pub fn serialize(vm: &mut Vm) -> VR<Value> {
    let wake = next_wake_ms(vm);
    let d = st(vm);
    let act = d.acts.iter().rev().find(|a| !a.finished);
    let root = act.map(|a| if a.decor != 0 { a.decor } else { a.root }).unwrap_or(0);
    let mut views = vec![];
    let mut stack = vec![root];
    let mut seen = std::collections::HashSet::new();
    while let Some(r) = stack.pop() {
        if !seen.insert(r) || seen.len() > 6000 {
            continue;
        }
        let Some(x) = d.views.get(&r) else { continue };
        stack.extend(x.children.iter().copied());
        stack.extend(x.list_items.iter().copied());
        let mut o = serde_json::Map::new();
        o.insert("k".into(), json!(r));
        o.insert("t".into(), json!(x.kind));
        if !x.children.is_empty() {
            o.insert("c".into(), json!(x.children));
        }
        if !x.list_items.is_empty() {
            o.insert("li".into(), json!(x.list_items));
        }
        if !x.text.is_empty() {
            o.insert("x".into(), json!(x.text));
        }
        if !x.hint.is_empty() {
            o.insert("h".into(), json!(x.hint));
        }
        if let Some(c) = x.fg {
            o.insert("fg".into(), json!(css(c)));
        }
        if let Some(c) = x.bg {
            o.insert("bg".into(), json!(css(c)));
        }
        if let Some(i) = &x.bgimg {
            o.insert("bi".into(), json!(i));
        }
        if x.radius > 0. {
            o.insert("rd".into(), json!(x.radius));
        }
        o.insert("sz".into(), json!(x.size));
        if x.vis != 0 {
            o.insert("v".into(), json!(x.vis));
        }
        if x.disabled {
            o.insert("dis".into(), json!(true));
        }
        if x.checked {
            o.insert("ck".into(), json!(true));
        }
        if matches!(x.kind.as_str(), "SeekBar" | "ProgressBar" | "RatingBar") {
            o.insert("p".into(), json!(x.progress));
            o.insert("mx".into(), json!(x.max));
        }
        if x.row {
            o.insert("row".into(), json!(true));
        }
        if x.gravity != 0 {
            o.insert("g".into(), json!(x.gravity));
        }
        if x.lgravity != 0 {
            o.insert("lg".into(), json!(x.lgravity));
        }
        if x.weight > 0. {
            o.insert("wt".into(), json!(x.weight));
        }
        o.insert("lw".into(), json!(x.lw));
        o.insert("lh".into(), json!(x.lh));
        if x.margin != [0; 4] {
            o.insert("m".into(), json!(x.margin));
        }
        if x.pad != [0; 4] {
            o.insert("pd".into(), json!(x.pad));
        }
        if x.click != 0 || !x.handler.is_empty() {
            o.insert("clk".into(), json!(true));
        }
        if x.long != 0 {
            o.insert("lng".into(), json!(true));
        }
        if x.touch != 0 || x.custom {
            o.insert("tch".into(), json!(true));
        }
        if let Some(i) = &x.img {
            o.insert("img".into(), json!(i));
        }
        if x.alpha < 1. {
            o.insert("al".into(), json!(x.alpha));
        }
        if x.tx != 0. || x.ty != 0. || x.rot != 0. || x.scale != [1., 1.] {
            o.insert("tf".into(), json!([x.tx, x.ty, x.rot, x.scale[0], x.scale[1]]));
        }
        if x.bold {
            o.insert("b".into(), json!(true));
        }
        if x.italic {
            o.insert("it".into(), json!(true));
        }
        if x.align != 0 {
            o.insert("ta".into(), json!(x.align));
        }
        if x.custom {
            o.insert("cv".into(), json!(true));
            o.insert("d".into(), Value::Array(x.draws.clone()));
        }
        if x.gl {
            o.insert("gl".into(), json!(true));
        }
        if !x.entries.is_empty() {
            o.insert("en".into(), json!(x.entries));
            o.insert("sel".into(), json!(x.sel));
        }
        if x.abs {
            o.insert("abs".into(), json!(x.rect));
        }
        if x.input != 0 {
            o.insert("in".into(), json!(x.input));
        }
        if x.lines != 0 {
            o.insert("ln".into(), json!(x.lines));
        }
        if let Some(s) = x.scroll_to {
            o.insert("st".into(), json!(s));
        }
        if let Some(w) = &x.web {
            o.insert("web".into(), json!(w));
        }
        if x.elevation > 0. {
            o.insert("el".into(), json!(x.elevation));
        }
        if !x.rules.is_empty() {
            o.insert("rl".into(), json!(x.rules));
        }
        views.push(Value::Object(o));
    }
    for x in d.views.values_mut() {
        x.scroll_to = None;
    }
    let dialogs: Vec<Value> = d
        .dialogs
        .iter()
        .map(|dl| json!({"t": dl.title, "m": dl.msg, "b": dl.buttons.iter().map(|b| b.0.clone()).collect::<Vec<_>>(), "i": dl.items, "ck": dl.checked, "s": dl.single, "v": dl.view, "c": dl.cancelable}))
        .collect();
    let menu = act.map(|a| a.menu).unwrap_or(0);
    let title = act.map(|a| if a.title.is_empty() { d.label.clone() } else { a.title.clone() }).unwrap_or_default();
    let bar = act.is_some_and(|a| !a.fullscreen) && d.title_bar;
    let mut saved = None;
    if d.prefs_dirty || d.files.dirty {
        d.prefs_dirty = false;
        d.files.dirty = false;
        saved = Some(super::misc::save_blob(d));
    }
    let gl = std::mem::take(&mut d.gl.out);
    let out = json!({
        "root": root,
        "views": views,
        "toast": std::mem::take(&mut d.toasts).join("\n"),
        "dialogs": dialogs,
        "audio": std::mem::take(&mut d.audio),
        "menu": menu,
        "title": title,
        "bar": bar,
        "frame": d.frame || wake.is_some_and(|w| w < 20),
        "wake": wake,
        "save": saved,
        "url": d.open_url.take(),
        "gl": gl,
        "orient": d.orientation,
        "sensors": !d.sensors.is_empty(),
        "depth": d.acts.len(),
    });
    d.frame = false;
    let _ = menu;
    Ok(out)
}
pub fn css(c: u32) -> String {
    format!("#{:06x}{:02x}", c & 0xffffff, c >> 24)
}
pub fn static_field(vm: &mut Vm, cls: &str, name: &str) -> VR<u64> {
    super::misc::static_field(vm, cls, name)
}
pub fn field_default(vm: &mut Vm, o: Ref, cls: &str, name: &str) -> VR<u64> {
    super::misc::field_default(vm, o, cls, name)
}
pub fn field_written(vm: &mut Vm, o: Ref, name: &str) -> VR<()> {
    let _ = (vm, o, name);
    Ok(())
}
pub fn toast(vm: &mut Vm, s: &str) {
    let d = st(vm);
    if d.toasts.len() < 8 {
        d.toasts.push(s.chars().take(400).collect())
    }
}
pub fn json_hex(v: &Value) -> String {
    serde_json::to_string(v).unwrap_or_default()
}
pub fn throwable_msg(vm: &mut Vm, t: Ref) -> String {
    vm.describe(t)
}
pub fn dummy(_: &mut Vm) -> VR<u64> {
    Ok(0)
}
pub fn str_of(vm: &mut Vm, r: Ref) -> VR<String> {
    if r == 0 {
        return Ok(String::new());
    }
    tostring(vm, r)
}

/// Attribute values of the current theme, children overriding parents.
pub fn theme_attrs(vm: &mut Vm) -> HashMap<u32, String> {
    if let Some(c) = &st(vm).theme_cache {
        return c.clone();
    }
    let d = st(vm);
    let mut chain = vec![];
    let mut cur = d.theme;
    let mut guard = 0;
    while cur != 0 && guard < 32 {
        guard += 1;
        chain.push(cur);
        let explicit = d.styles.get(&cur).map(|s| s.0).unwrap_or(0);
        cur = if explicit != 0 {
            explicit
        } else {
            // implicit parent by name: Theme.AppCompat.Light -> Theme.AppCompat
            let name = d.names.iter().find(|(_, v)| **v == cur).map(|(k, _)| k.clone()).unwrap_or_default();
            match name.rsplit_once('.') {
                Some((p, _)) => d.names.get(p).copied().unwrap_or(0),
                None => 0,
            }
        };
    }
    let mut out = HashMap::new();
    for sid in chain.into_iter().rev() {
        if let Some((_, list)) = d.styles.get(&sid) {
            for (k, v) in list {
                out.insert(*k, v.clone());
            }
        }
    }
    d.theme_cache = Some(out.clone());
    out
}
/// A theme or style attribute value with ?attr indirections followed.
pub fn theme_value(vm: &mut Vm, attr: u32) -> Option<String> {
    let t = theme_attrs(vm);
    let mut v = t.get(&attr)?.clone();
    for _ in 0..6 {
        match v.strip_prefix('?').and_then(|x| x.parse::<u32>().ok()) {
            Some(a) => v = t.get(&a)?.clone(),
            None => break,
        }
    }
    Some(v)
}
pub fn style_value(vm: &mut Vm, style: u32, attr: u32) -> Option<String> {
    let mut cur = style;
    for _ in 0..16 {
        let (parent, list) = st(vm).styles.get(&cur)?.clone();
        if let Some(v) = list.iter().find(|x| x.0 == attr).map(|x| x.1.clone()) {
            return match v.strip_prefix('?').and_then(|x| x.parse::<u32>().ok()) {
                Some(a) => theme_value(vm, a),
                None => Some(v),
            };
        }
        if parent == 0 {
            return None;
        }
        cur = parent;
    }
    None
}
