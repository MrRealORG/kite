// Restricted Android API bridge with one consent-gated HTTPS endpoint. The UI receives JSON, never executable markup.
use super::{machine::Program, resources, HashMap, Serialize, Table, R};
use serde_json::{json, Value};
#[derive(Default)]
pub struct Object {
    pub position: usize,
    path: Vec<Value>,
    extras: HashMap<String, i32>,
    pub class: String,
    pub upper: HashMap<u16, i32>,
    runnable: i32,
    pub fields: HashMap<u16, i32>,
    pub array: Vec<i32>,
    text: String,
    view: Option<View>,
    color: i32,
    pub size: i32,
}
#[derive(Serialize, Default)]
struct View {
    #[serde(skip)]
    parent: i32,
    key: i32,
    kind: String,
    children: Vec<i32>,
    label: String,
    bg: String,
    fg: String,
    size: i32,
    row: bool,
    hidden: bool,
    disabled: bool,
    listener: i32,
    handler: String,
    id: i32,
}
pub struct State {
    pub internet: bool,
    pub consent: Option<fn(&str) -> bool>,
    click: bool,
    spent: bool,
    jobs: Vec<i32>,
    toast: String,
    clipboard: String,
    pub gl: super::gl::Scene,
    pub libraries: super::arm::Libraries,
    table: Table,
    layouts: HashMap<String, Vec<u8>>,
    class: String,
    package: String,
    heap: Vec<Object>,
    pub initialized: std::collections::HashSet<usize>,
    pub root: i32,
    pub activity: i32,
    pub high: i32,
    pub upper: HashMap<u16, i32>,
    pub custom: Vec<(i32, String)>,
    pub sensor_data: i32,
    sensor: i32,
    listener: i32,
    target: Option<String>,
    entry: String,
    down: [i32; 2],
    fling: i32,
    callback: i32,
    tilt: [i32; 2],
    timer: Option<(i32, std::time::Instant)>,
    textprefs: HashMap<String, String>,
    canvas: i32,
    touch: i32,
    coords: [i32; 3],
    pub fuel: usize,
    pub statics: HashMap<u16, i32>,
    left: usize,
    draw: Vec<Value>,
    again: bool,
    beep: bool,
    prefs: HashMap<String, i32>,
}
fn rgb(x: i32) -> String {
    format!("#{:06x}", x & 0xffffff)
}
fn float(x: i32) -> f32 {
    f32::from_bits(x as u32).clamp(-8192., 8192.)
}
fn decode(input: &str) -> R<String> {
    if !input.is_ascii() || input.len() > 16384 || input.len() % 2 != 0 {
        return Err("Invalid input".into());
    }
    let raw = (0..input.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&input[i..i + 2], 16).map_err(|_| "Bad input"))
        .collect::<Result<Vec<_>, _>>()?;
    String::from_utf8(raw).map_err(|_| "Invalid input text".into())
}
impl State {
    pub fn new(
        table: Table,
        layouts: HashMap<String, Vec<u8>>,
        package: String,
        class: String,
    ) -> Self {
        Self {
            internet: false,
            consent: None,
            click: false,
            spent: false,
            jobs: vec![],
            toast: String::new(),
            clipboard: String::new(),
            table,
            layouts,
            gl: Default::default(),
            libraries: Default::default(),
            package,
            class: class.clone(),
            heap: vec![Object::default()],
            initialized: Default::default(),
            high: 0,
            upper: HashMap::new(),
            custom: vec![],
            sensor_data: 0,
            sensor: 0,
            listener: 0,
            root: 0,
            activity: 0,
            entry: class.clone(),
            target: None,
            down: [0; 2],
            fling: 0,
            callback: 0,
            tilt: [0; 2],
            timer: None,
            textprefs: HashMap::new(),
            canvas: 0,
            touch: 0,
            coords: [0; 3],
            fuel: 100000,
            statics: HashMap::new(),
            left: 8 << 20,
            draw: vec![],
            again: false,
            beep: false,
            prefs: HashMap::new(),
        }
    }
    pub fn charge(&mut self, n: usize) -> R<()> {
        self.left = self
            .left
            .checked_sub(n)
            .ok_or("KITE guest allocation limit reached")?;
        Ok(())
    }
    pub fn alloc(&mut self, class: &str) -> R<i32> {
        if self.heap.len() >= 16384 {
            return Err("Guest object limit".into());
        }
        self.charge(class.len() + 160)?;
        let key = self.heap.len() as i32;
        self.heap.push(Object {
            class: class.to_string(),
            ..Default::default()
        });
        Ok(key)
    }
    pub fn string(&mut self, text: &str) -> R<i32> {
        if text.len() > 4096 {
            return Err("Guest text too long".into());
        }
        self.charge(text.len())?;
        let i = self.alloc("Ljava/lang/String;")?;
        self.object(i)?.text = text.into();
        Ok(i)
    }
    pub fn obj(&self, x: i32) -> R<&Object> {
        self.heap
            .get(x as usize)
            .ok_or("Invalid guest reference".into())
    }
    pub fn object(&mut self, x: i32) -> R<&mut Object> {
        self.heap
            .get_mut(x as usize)
            .ok_or("Invalid guest reference".into())
    }
    fn view(&mut self, key: i32) -> R<&mut View> {
        if key == 0 {
            return Err("Android view not found".into());
        }
        let o = self.object(key)?;
        let kind = o
            .class
            .trim_end_matches(';')
            .rsplit('/')
            .next()
            .unwrap_or("")
            .to_owned();
        Ok(o.view.get_or_insert_with(|| View {
            key,
            kind,
            ..Default::default()
        }))
    }
    fn text(&self, x: i32) -> R<String> {
        Ok(self.obj(x)?.text.clone())
    }
    fn resource(&self, id: i32) -> R<String> {
        let val = self
            .table
            .get(&(id as u32))
            .ok_or_else(|| format!("Missing Android resource 0x{id:x}"))?;
        Ok(resources::resolve(&self.table, val))
    }
    fn link(&mut self, x: i32, y: i32) -> R<()> {
        if x == y || self.view(y)?.parent != 0 {
            return Err("Invalid child view".into());
        }
        let mut current = x;
        for _ in 0..64 {
            if current == 0 {
                break;
            }
            if current == y {
                return Err("Cyclic view hierarchy".into());
            }
            current = self.view(current)?.parent;
        }
        if current != 0 {
            return Err("Layout nesting limit".into());
        }
        self.view(y)?.parent = x;

        let v = self.view(x)?;
        if v.children.len() >= 256 {
            return Err("View child limit".into());
        }
        v.children.push(y);
        Ok(())
    }
    pub fn result64(&mut self, v: i64) -> i32 {
        self.high = (v >> 32) as i32;
        v as i32
    }
    pub fn layout(&self, y: i32) -> bool {
        self.table
            .get(&(y as u32))
            .is_some_and(|s| s.starts_with("res/"))
    }
    pub fn create_layout(&mut self, y: i32) -> R<i32> {
        self.inflate(y)
    }
    fn inflate(&mut self, id: i32) -> R<i32> {
        let name = self.resource(id)?;
        self.fuel = self
            .fuel
            .checked_sub(1000)
            .ok_or("Layout budget exceeded")?;
        let tags = resources::xml(
            self.layouts
                .get(&name)
                .ok_or("Unsupported Android layout")?,
        )?;
        if tags.len() > 256 {
            return Err("Too many views in layout".into());
        }
        let mut stack = vec![];
        for (d, kind, attrs) in tags {
            let k = if kind.contains('.') {
                let cls = format!("L{};", kind.replace('.', "/"));
                let k = self.alloc(&cls)?;
                self.custom.push((k, cls));
                k
            } else {
                self.alloc(&kind)?
            };
            let value = |key: &str| {
                attrs
                    .get(key)
                    .map(|s| resources::resolve(&self.table, s))
                    .unwrap_or_default()
            };
            let label = value("text");
            let bg = value("background");
            let fg = value("textColor");
            let size = value("textSize").parse().unwrap_or_default();
            let handler = value("onClick");
            let row = value("orientation") == "0";
            let hidden = matches!(value("visibility").as_str(), "4" | "8");
            let id = attrs
                .get("id")
                .and_then(|s| s.strip_prefix('@'))
                .and_then(|s| s.parse().ok())
                .unwrap_or(0);
            self.charge(label.len() + handler.len() + fg.len() + bg.len() + 200)?;
            let v = self.view(k)?;
            v.label = label;
            v.bg = bg;
            v.fg = fg;
            v.size = size;
            v.handler = handler;
            v.row = row;
            v.hidden = hidden;
            v.id = id;
            stack.truncate(d);
            if let Some(parent) = stack.last() {
                self.link(*parent, k)?
            }
            stack.push(k);
        }
        stack.first().copied().ok_or("Empty layout".into())
    }
    pub fn start(&mut self, p: &Program) -> R<()> {
        p.initialize(self);
        self.launch(p, self.entry.clone(), 0)
    }
    fn launch(&mut self, p: &Program, target: String, depth: usize) -> R<()> {
        if depth >= 4 {
            return Err("Activity redirect limit".into());
        }
        self.root = 0;
        self.class = target;
        let first = self.heap.len();
        let class = self.class.clone();
        let a = self.alloc(&class)?;
        self.activity = a;
        self.canvas = self.alloc("Landroid/graphics/Canvas;")?;
        self.touch = self.alloc("Landroid/view/MotionEvent;")?;
        p.named(self, &class, "<clinit>", &[])?;
        p.named(self, &class, "<init>", &[a])?
            .ok_or("Unsupported activity constructor. KITE needs a simple Android Activity.")?;
        p.named(self, &class, "onCreate", &[a, 0])?;
        for method in ["onStart", "onResume"] {
            p.named(self, &class, method, &[a])?;
        }
        if let Some(next) = self.target.take() {
            return self.launch(p, next, depth + 1);
        }
        if self.root == 0 {
            return Err("The app created no supported content view.".into());
        }
        let nested = self.heap[first..]
            .iter()
            .filter_map(|o| o.view.as_ref().map(|v| (v.key, o.class.clone())))
            .collect::<Vec<_>>();
        for (k, cls) in nested {
            if k != self.root && cls.starts_with('L') && cls.ends_with(';') {
                p.named(self, &cls, "onMeasure", &[k, 0x400001e0, 0x400002f8])?;
                p.named(self, &cls, "onSizeChanged", &[k, 480, 760, 0, 0])?;
            }
        }
        let cls = self.obj(self.root)?.class.clone();
        p.named(
            self,
            &cls,
            "onMeasure",
            &[self.root, 0x400001e0, 0x400002f8],
        )?;
        p.named(self, &cls, "onSizeChanged", &[self.root, 480, 760, 0, 0])?;
        self.paint(p)?;
        Ok(())
    }
    fn paint(&mut self, p: &Program) -> R<()> {
        let root = self.root;
        let class = self.obj(root)?.class.clone();
        self.draw.clear();
        self.again = false;
        if self.callback != 0 {
            let k = std::mem::take(&mut self.callback);
            let cls = self.obj(k)?.class.clone();
            let t = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos() as i64;
            p.named(self, &cls, "doFrame", &[k, t as i32, (t >> 32) as i32])?;
            self.again |= self.callback != 0;
        }
        if self.listener != 0 {
            let cls = self.obj(self.listener)?.class.clone();
            let [x, y] = self.tilt;
            self.object(self.sensor_data)?.array[..2].copy_from_slice(&[x, y]);
            p.named(self, &cls, "onSensorChanged", &[self.listener, self.sensor])?
                .ok_or("Missing sensor callback")?;
        }
        if let Some((k, t)) = self.timer {
            let cls = self.obj(k)?.class.clone();
            if let Some(left) = t.checked_duration_since(std::time::Instant::now()) {
                let ms = left.as_millis() as i32;
                p.named(self, &cls, "onTick", &[k, ms, 0])?;
                self.again = true
            } else {
                self.timer = None;
                p.named(self, &cls, "onFinish", &[k])?;
            }
        }
        if self.gl.renderer != 0 {
            let renderer = self.gl.renderer;
            let cls = self.obj(renderer)?.class.clone();
            let handle = self.gl.handle;
            if !self.gl.initialized {
                p.named(self, &cls, "onSurfaceCreated", &[renderer, handle, 0])?;
                p.named(
                    self,
                    &cls,
                    "onSurfaceChanged",
                    &[renderer, handle, 480, 760],
                )?;
                self.gl.initialized = true;
            }
            p.named(self, &cls, "onDrawFrame", &[renderer, handle])?
                .ok_or("Missing GL10 renderer")?;
            self.view(root)?.kind = "Canvas".into();
            self.draw.push(self.gl.frame());
            self.again |= self.gl.continuous;
            return Ok(());
        }
        if p.named(self, &class, "onDraw", &[root, self.canvas])?
            .is_some()
        {
            self.view(root)?.kind = "Canvas".into()
        }
        let mut queue = self.view(root)?.children.clone();
        while let Some(id) = queue.pop() {
            let cls = self.obj(id)?.class.clone();
            if cls.starts_with('L')
                && cls.ends_with(';')
                && p.named(self, &cls, "onDraw", &[id, self.canvas])?.is_some()
            {
                self.view(id)?.kind = "Canvas".into();
                break;
            }
            queue.extend_from_slice(&self.view(id)?.children)
        }
        let v = self.view(root)?;
        if !matches!(
            v.kind.as_str(),
            "TextView"
                | "Button"
                | "EditText"
                | "Canvas"
                | "LinearLayout"
                | "FrameLayout"
                | "View"
                | "RelativeLayout"
                | "ScrollView"
        ) && v.children.is_empty()
            && v.bg.is_empty()
            && v.label.is_empty()
        {
            return Err(format!("Unsupported Android view {}", v.kind));
        }
        Ok(())
    }
    // Only release trailing temporaries when no guest register can still
    // refer to them. References in guest fields and arrays are conservative.
    fn trim_temps(&mut self, base: usize) {
        if self.heap.len() <= base {
            return;
        }
        let mut end = base;
        let len = self.heap.len();
        let mut keep = |i: i32| {
            let k = i as usize;
            if k < len {
                end = end.max(k + 1)
            }
        };
        keep(self.fling);
        keep(self.callback);
        keep(self.sensor);
        keep(self.sensor_data);
        keep(self.listener);
        if let Some((id, _)) = self.timer {
            keep(id)
        }
        keep(self.gl.renderer);
        keep(self.gl.handle);
        for obj in &self.heap {
            keep(obj.runnable);
            for i in obj.extras.values() {
                keep(*i)
            }
            for i in obj.fields.values().chain(&obj.array) {
                keep(*i)
            }
            if let Some(v) = &obj.view {
                keep(v.key);
                keep(v.listener)
            }
        }
        for k in self.statics.values() {
            keep(*k)
        }
        for object in self.heap.drain(end..) {
            self.left +=
                160 + object.class.len() + 4 * object.array.len() + 32 * object.fields.len();
            if object.class == "Ljava/lang/String;" {
                self.left += object.text.len()
            }
        }
        self.left = self.left.min(8 << 20);
    }
    pub fn event(&mut self, p: &Program, input: &str) -> R<Vec<u8>> {
        self.fuel = 75000;
        let base = self.heap.len();
        self.beep = false;
        self.click = false;
        self.jobs.clear();
        self.toast.clear();
        let mut args = input.split('/');
        let action = args.next().unwrap_or("");
        let mut number = || {
            args.next()
                .and_then(|v| v.parse::<i32>().ok())
                .ok_or("Missing input value")
        };
        match action {
            "state" => (),
            "restore" => {
                let data = decode(args.next().unwrap_or(""))?;
                let all: HashMap<String, Value> =
                    serde_json::from_str(&data).map_err(|_| "Invalid preferences")?;
                let mut prefs = HashMap::new();
                let mut text = HashMap::new();
                for (k, v) in all {
                    if let Some(s) = v.as_str() {
                        text.insert(k, s.to_owned());
                    } else if let Some(n) = v.as_i64() {
                        prefs.insert(k, n as i32);
                    }
                }
                if text.len() > 64 {
                    return Err("Preference limit".into());
                }
                if prefs.len() > 100 {
                    return Err("Preference limit".into());
                }
                let mut new = Self::new(
                    self.table.clone(),
                    self.layouts.clone(),
                    self.package.clone(),
                    self.entry.clone(),
                );
                new.libraries = self.libraries.reset();
                new.internet = self.internet;
                new.consent = self.consent;
                new.prefs = prefs;
                new.textprefs = text;
                new.start(p)?;
                *self = new;
            }
            "click" => {
                let key = number()?;
                let v = self.view(key)?;
                if v.hidden || v.disabled {
                    return Err("Control disabled".into());
                }
                let listener = v.listener;
                let handler = v.handler.clone();
                self.click = true;
                self.spent = false;
                if listener != 0 {
                    let class = self.obj(listener)?.class.clone();
                    p.named(self, &class, "onClick", &[listener, key])?
                        .ok_or("Unsupported click listener")?;
                } else if !handler.is_empty() {
                    let class = self.class.clone();
                    p.named(self, &class, &handler, &[self.activity, key])?
                        .ok_or("Unknown XML click handler")?;
                }
                for _ in 0..4 {
                    if self.jobs.is_empty() {
                        break;
                    }
                    let id = self.jobs.remove(0);
                    let c = self.obj(id)?.class.clone();
                    p.named(self, &c, "run", &[id])?
                        .ok_or("Runnable unavailable")?;
                }
                self.click = false;
                if !self.jobs.is_empty() {
                    return Err("Too many callbacks".into());
                }
                if let Some(next) = self.target.take() {
                    self.launch(p, next, 0)?
                } else {
                    self.paint(p)?
                }
            }
            "edit" => {
                let key = number()?;
                let s = decode(args.next().unwrap_or(""))?;
                if s.len() > 1024 || self.view(key)?.kind != "EditText" {
                    return Err("Invalid text field".into());
                }
                self.view(key)?.label = s.clone();
                let watcher = self.obj(key)?.runnable;
                if watcher != 0 {
                    let cls = self.obj(watcher)?.class.clone();
                    let text = self.string(&s)?;
                    p.named(
                        self,
                        &cls,
                        "onTextChanged",
                        &[watcher, text, 0, 0, s.encode_utf16().count() as i32],
                    )?;
                }
            }
            "progress" => {
                let key = number()?;
                let val = number()?.clamp(0, 100);
                if self.view(key)?.kind != "SeekBar" {
                    return Err("Expected SeekBar".into());
                }
                let id = self.obj(key)?.runnable;
                let cls = self.obj(id)?.class.clone();
                self.object(key)?.position = val as usize;
                self.view(key)?.label = val.to_string();
                p.named(self, &cls, "onProgressChanged", &[id, key, val, 1])?;
            }
            "key" => {
                let code = number()?;
                if self.listener != 0 {
                    let (x, y): (f32, f32) = match code {
                        19 => (0., -4.),
                        20 => (0., 4.),
                        21 => (4., 0.),
                        22 => (-4., 0.),
                        _ => (0., 0.),
                    };
                    self.tilt = [x.to_bits() as i32, y.to_bits() as i32]
                }

                let class = self.class.clone();
                p.named(self, &class, "onKeyDown", &[self.activity, code, 0])?;
                self.paint(p)?
            }
            "neutral" => {
                self.tilt = [0; 2];
                self.paint(p)?
            }
            "touch" => {
                self.tilt = [0; 2];
                self.coords = [number()?, number()?, number()?];
                let class = self.obj(self.root)?.class.clone();
                if self.coords[0] == 0 {
                    self.down = [self.coords[1], self.coords[2]]
                }
                if self.fling != 0 && self.coords[0] == 1 {
                    let [_, x, y] = self.coords;
                    let vx = (x.wrapping_sub(self.down[0]) as f32 * 6.).to_bits() as i32;
                    let vy = (y.wrapping_sub(self.down[1]) as f32 * 6.).to_bits() as i32;
                    let cls = self.obj(self.fling)?.class.clone();
                    p.named(
                        self,
                        &cls,
                        "onFling",
                        &[self.fling, self.touch, self.touch, vx, vy],
                    )?;
                }
                if p.named(self, &class, "dispatchTouchEvent", &[self.root, self.touch])?
                    .is_none()
                    && p.named(self, &class, "onTouchEvent", &[self.root, self.touch])?
                        .is_none()
                {
                    let c = self.class.clone();
                    p.named(self, &c, "onTouchEvent", &[self.activity, self.touch])?;
                }
                self.paint(p)?
            }
            "frame" => {
                if self.again {
                    self.paint(p)?
                }
            }
            "pause" | "resume" => {
                let c = self.class.clone();
                p.named(
                    self,
                    &c,
                    if action == "pause" {
                        "onPause"
                    } else {
                        "onResume"
                    },
                    &[self.activity],
                )?;
            }
            _ => return Err("Unknown player action".into()),
        }
        if action != "restore" {
            self.trim_temps(base)
        }
        let views: Vec<_> = self.heap.iter().filter_map(|o| o.view.as_ref()).collect();
        if views.len() > 512 {
            return Err("Too many views".into());
        }
        let mut saved = json!(self.prefs);
        for (k, v) in &self.textprefs {
            saved[k] = json!(v)
        }
        serde_json::to_vec(&json!({"toast":self.toast,"views":views,"root":self.root,"draw":self.draw,"frame":self.again,"beep":self.beep,"prefs":saved})).map_err(|e|e.to_string())
    }
    pub fn host(&mut self, class: &str, name: &str, shorty: &str, args: &[i32]) -> R<i32> {
        let arg = |i: usize| args.get(i).copied().unwrap_or(0);
        let (x, y, z) = (arg(0), arg(1), arg(2));
        if class == "Ljavax/microedition/khronos/opengles/GL10;" {
            return super::gl::call(self, name, args);
        }
        if !matches!(name, "resolveSizeAndState" | "requestWindowFeature")
            && !class.starts_with("Landroid/")
            && !class.starts_with("Ljava/")
            && class != self.class
            && !self.heap.get(x as usize).is_some_and(|o| o.class == class)
        {
            return Err(format!("Unsupported dependency {class}.{name}"));
        }
        Ok(match name {
            "<init>" if class == "Landroid/content/Intent;" && args.len() == 3 && z != 0 => {
                let s = self.text(z)?;
                if s.starts_with('L') && s.ends_with(';') {
                    self.object(x)?.text = s
                }
                0
            }
            "startActivity" => {
                let target = self.text(y)?;
                if !target.starts_with('L') || !target.ends_with(';') {
                    return Err("External activity unavailable".into());
                }
                self.target = Some(target);
                0
            }
            "getPackageManager" => self.alloc("Landroid/content/pm/PackageManager;")?,
            "queryIntentActivities" => self.alloc("Ljava/util/ArrayList;")?,
            "getMetrics"
            | "getRealMetrics"
            | "setAdapter"
            | "setOnItemClickListener"
            | "setOnItemLongClickListener"
            | "addAction"
            | "addDataScheme"
            | "registerReceiver"
            | "setStroke"
            | "setShape"
            | "setDivider"
            | "setDividerHeight"
            | "setOnScrollChangeListener"
            | "setOnCheckedChangeListener"
            | "setOnLongClickListener"
            | "setOnItemSelectedListener"
            | "setButtonDrawable" => 0,
            "create" if class == "Landroid/graphics/Typeface;" => self.alloc(class)?,
            "isPlaying" if class.starts_with("Landroid/media/") => 0,
            "<init>" if class == "Ljava/lang/Enum;" => {
                let s = self.text(y)?;
                let o = self.object(x)?;
                o.text = s;
                o.color = z;
                0
            }
            "ordinal" => self.obj(x)?.color,
            "isInEditMode" => 0,
            "getTag" => self.obj(x)?.runnable,
            "setTag" => {
                self.object(x)?.runnable = y;
                0
            }

            "set" if class.ends_with("List;") => {
                let elem = self
                    .object(x)?
                    .array
                    .get_mut(y as usize)
                    .ok_or("List index")?;
                std::mem::replace(elem, z)
            }
            "get" if class.ends_with("List;") => {
                *self.obj(x)?.array.get(y as usize).ok_or("List index")?
            }
            "setFillViewport"
            | "setVerticalGravity"
            | "setHorizontalGravity"
            | "setImportantForAccessibility"
            | "setAdjustViewBounds"
            | "notifyDataSetChanged"
            | "setNestedScrollingEnabled"
            | "setEnabledState"
            | "setOverScrollMode"
            | "setOrientationHint" => 0,
            "obtainTypedArray" => {
                let vals: Vec<String> = serde_json::from_str(&self.resource(y)?)
                    .map_err(|_| "Unsupported typed array")?;
                let id = self.alloc("Landroid/content/res/TypedArray;")?;
                for v in vals {
                    let s = resources::resolve(&self.table, &v);
                    let n = i32::from_str_radix(s.trim_start_matches('#'), 16).unwrap_or(0);
                    self.object(id)?.array.push(n)
                }
                id
            }
            "getColor" if class.ends_with("TypedArray;") => {
                *self.obj(x)?.array.get(y as usize).unwrap_or(&z)
            }
            "recycle" if class.ends_with("TypedArray;") => 0,
            "format" if class == "Ljava/lang/String;" && args.len() == 2 => {
                let fmt = self.text(x)?;
                let mut result = String::new();
                let mut parts = fmt.split('%');
                result.push_str(parts.next().unwrap_or(""));
                for (i, part) in parts.enumerate() {
                    let n = *self.obj(y)?.array.get(i).ok_or("String format arguments")?;
                    let obj = self.obj(n)?;
                    if let Some(s) = part.strip_prefix("02d") {
                        result += &format!("{:02}{s}", obj.color)
                    } else if let Some(s) = part.strip_prefix('d') {
                        result += &format!("{}{s}", obj.color)
                    } else if let Some(s) = part.strip_prefix('s') {
                        result += &obj.text;
                        result += s
                    } else {
                        return Err("Unsupported string format".into());
                    }
                    if result.len() > 4096 {
                        return Err("Long formatted string".into());
                    }
                }
                self.string(&result)?
            }

            "onTouchEvent" if class == "Landroid/view/GestureDetector;" => 1,
            "dispatchTouchEvent" if class == "Landroid/view/View;" => 0,
            "isNaN" if class == "Ljava/lang/Float;" => f32::from_bits(x as u32).is_nan() as i32,
            "setImageDrawable" | "setImageResource" | "setTranslationY" | "setTranslationX"
            | "setScaleType" | "setAlpha" | "setLayerType" | "setColorFilter"
            | "setLineSpacing" => 0,
            "getRingtone" if class == "Landroid/media/RingtoneManager;" => {
                self.alloc("Landroid/media/Ringtone;")?
            }
            "newPlainText" if class == "Landroid/content/ClipData;" => y,
            "setPrimaryClip" => {
                self.clipboard = self.text(y)?;
                self.toast = "Copied inside KITE only".into();
                0
            }

            "get" if class == "Ljava/lang/ThreadLocal;" => self.obj(x)?.runnable,
            "set" if class == "Ljava/lang/ThreadLocal;" => {
                self.object(x)?.runnable = y;
                0
            }
            "getBaseContext" | "from" if class.starts_with("Landroid/") || x == self.activity => {
                self.alloc(class)?
            }
            "mutate" => x,
            "setTint"
            | "setLetterSpacing"
            | "setIncludeFontPadding"
            | "setSingleLine"
            | "setMaxLines"
            | "setMinHeight"
            | "setMinWidth"
            | "setCompoundDrawablesWithIntrinsicBounds"
            | "setEllipsize"
            | "setBackgroundResource"
            | "setBackgroundTintList"
            | "setTextIsSelectable"
            | "setHorizontalScrollBarEnabled"
            | "setVerticalScrollBarEnabled" => 0,
            "getFontMetrics" => {
                let m = self.alloc("Landroid/graphics/Paint$FontMetrics;")?;
                self.object(m)?.size = self.obj(x)?.size;
                m
            }
            "getColor" if args.len() == 1 => self.obj(x)?.color,
            "measureText" => {
                ((self.text(y)?.chars().count() as f32 * self.obj(x)?.size as f32 * 0.55).to_bits())
                    as i32
            }
            "isSpaceChar" => char::from_u32(x as u32).is_some_and(char::is_whitespace) as i32,
            "HSVToColor" => {
                let hsv = &self.obj(*args.last().ok_or("HSV input")?)?.array;
                if hsv.len() < 3 {
                    return Err("HSV length".into());
                }
                let h = float(hsv[0]).rem_euclid(360.) / 60.;
                let s = float(hsv[1]).clamp(0., 1.);
                let v = float(hsv[2]).clamp(0., 1.);
                let channel = |n: f32| {
                    let k = (n + h) % 6.;
                    (255. * v * (1. - s * k.min(4. - k).clamp(0., 1.))).round() as i32
                };
                ((if args.len() == 2 { x } else { 255 }) << 24)
                    | (channel(5.) << 16)
                    | (channel(3.) << 8)
                    | channel(1.)
            }
            "getCanonicalName" if class == "Ljava/lang/Class;" => {
                self.string(&self.text(x)?.replace('/', "."))?
            }
            "getMeasuredWidth" => 480,
            "getMeasuredHeight" => 760,
            "getSystemWindowInsetBottom"
            | "getSystemWindowInsetTop"
            | "getSystemWindowInsetLeft"
            | "getSystemWindowInsetRight" => 0,

            "getActionIndex" | "getPointerId" => 0,
            "getPointerCount" => 1,
            "isEmpty" if class.starts_with("Ljava/util/") => self.obj(x)?.array.is_empty() as i32,
            "remove" if class.ends_with("List;") && shorty == "LI" => {
                if y as usize >= self.obj(x)?.array.len() {
                    return Err("List index".into());
                }
                self.object(x)?.array.remove(y as usize)
            }
            "put" | "get" | "remove" | "containsKey" | "containsValue"
                if class.ends_with("Map;") =>
            {
                let key = match self.obj(y)?.class.as_str() {
                    "Ljava/lang/Integer;" => format!("i{}", self.obj(y)?.color),
                    "Ljava/lang/String;" => format!("s{}", self.text(y)?),
                    _ => format!("o{y}"),
                };
                let obj = self.object(x)?;
                match name {
                    "containsKey" => obj.extras.contains_key(&key) as i32,
                    "containsValue" => obj.extras.values().any(|&v| v == y) as i32,
                    "put" => {
                        if key.len() > 128 || obj.extras.len() > 256 {
                            return Err("Map limit".into());
                        }
                        obj.extras.insert(key, z).unwrap_or(0)
                    }
                    "remove" => obj.extras.remove(&key).unwrap_or(0),
                    _ => *obj.extras.get(&key).unwrap_or(&0),
                }
            }
            "random" if class == "Ljava/lang/Math;" => {
                let n = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .subsec_nanos();
                self.result64(((n as f64 / 1e9 * 731.73).fract()).to_bits() as i64)
            }
            "setStrokeWidth" => {
                self.object(x)?.size = float(y) as i32;
                0
            }
            "reset" if class == "Landroid/graphics/Path;" => {
                self.object(x)?.path.clear();
                0
            }
            "moveTo" | "lineTo" | "quadTo" if class == "Landroid/graphics/Path;" => {
                if self.obj(x)?.path.len() >= 1024 {
                    return Err("Path limit".into());
                }
                let pt = if name == "quadTo" {
                    json!([name, float(y), float(z), float(arg(3)), float(arg(4))])
                } else {
                    json!([name, float(y), float(z)])
                };
                self.object(x)?.path.push(pt);
                0
            }
            "drawPath" => {
                let p = &self.heap.get(y as usize).ok_or("Path index")?;
                if self.draw.len() >= 256 {
                    return Err("Path count".into());
                }
                self.fuel = self
                    .fuel
                    .checked_sub(p.path.len() * 4)
                    .ok_or("Path budget")?;
                let paint = self.obj(z)?;
                self.draw
                    .push(json!(["path", rgb(paint.color), [], p.path, paint.size]));
                0
            }
            "argb" => (x << 24) | ((y & 255) << 16) | ((z & 255) << 8) | (arg(3) & 255),
            "red" => (x >> 16) & 255,
            "green" => (x >> 8) & 255,
            "blue" => x & 255,
            "round" if shorty == "IF" => (float(x) + 0.5).floor() as i32,
            "getLastNonConfigurationInstance"
            | "setStackTrace"
            | "getActionBar"
            | "onLayout"
            | "onWindowFocusChanged" => 0,
            "getDrawable" => self.alloc("Landroid/graphics/drawable/Drawable;")?,
            "startsWith" => self.text(x)?.starts_with(&self.text(y)?) as i32,
            "indexOf" if class == "Ljava/lang/String;" => {
                let s = self.text(x)?;
                let part = if shorty.starts_with("II") {
                    char::from_u32(y as u32).unwrap_or('�').to_string()
                } else {
                    self.text(y)?
                };
                s.find(&part)
                    .map_or(-1, |i| s[..i].encode_utf16().count() as i32)
            }
            "parse" if class == "Landroid/net/Uri;" => x,
            "isWhitespace" if class == "Ljava/lang/Character;" => {
                char::from_u32(x as u32).is_some_and(char::is_whitespace) as i32
            }
            "parseDouble" => {
                let v = self.text(x)?.parse::<f64>().map_err(|_| "Invalid double")?;
                self.result64(v.to_bits() as i64)
            }
            "valueOf" if class == "Ljava/lang/String;" && shorty == "LJ" => {
                self.string(&(x as u32 as i64 | ((y as i64) << 32)).to_string())?
            }

            "setOnSeekBarChangeListener" => {
                self.object(x)?.runnable = y;
                0
            }
            "<init>" if class == "Landroid/view/GestureDetector;" => {
                self.fling = z;
                0
            }
            "getInstance" if class == "Landroid/view/Choreographer;" => self.alloc(class)?,
            "postFrameCallback" => {
                self.callback = y;
                self.again = true;
                0
            }
            "getDecorView" if self.root == 0 => {
                let id = self.alloc("View")?;
                self.view(id)?.bg = "#000000".into();
                self.root = id;
                id
            }
            "getStackTrace" => {
                let id = self.alloc("[Ljava/lang/StackTraceElement;")?;
                let el = self.alloc("Ljava/lang/StackTraceElement;")?;
                self.object(id)?.array = vec![el; 8];
                id
            }
            "getClassName" => self.string(&self.class.clone())?,
            "getMethodName" => self.string("onCreate")?,
            "getBoolean" | "putBoolean" | "getFloat" | "putFloat" | "getInt" | "putInt"
                if class == "Landroid/os/Bundle;" =>
            {
                let key = self.text(y)?;
                if name.starts_with("get") {
                    *self.obj(x)?.extras.get(&key).unwrap_or(&z)
                } else {
                    if key.len() > 128 || self.obj(x)?.extras.len() > 128 {
                        return Err("Bundle limit".into());
                    }
                    self.object(x)?.extras.insert(key, z);
                    0
                }
            }
            "<init>" if class == "Landroid/os/CountDownTimer;" => {
                self.object(x)?.color = y;
                0
            }
            "start" if class == "Landroid/os/CountDownTimer;" => {
                self.timer = Some((
                    x,
                    std::time::Instant::now()
                        + std::time::Duration::from_millis(
                            self.obj(x)?.color.clamp(0, 86400000) as u64
                        ),
                ));
                x
            }
            "cancel" if class == "Landroid/os/CountDownTimer;" => {
                self.timer = None;
                0
            }
            "setCornerRadius"
            | "setBackground"
            | "setBackgroundDrawable"
            | "setTheme"
            | "requestApplyInsets"
            | "onSizeChanged"
            | "setOnTouchListener"
            | "setOnKeyListener"
            | "setDrawingCacheEnabled"
            | "setInputType" => 0,
            "putString" if class.ends_with("SharedPreferences$Editor;") => {
                let k = format!("{}:{}", self.text(x)?, self.text(y)?);
                let v = self.text(z)?;
                if self.textprefs.len() >= 64 || k.len() > 128 {
                    return Err("String preference limit".into());
                }
                self.textprefs.insert(k, v);
                x
            }
            "getString" if class.ends_with("SharedPreferences;") => {
                let k = format!("{}:{}", self.text(x)?, self.text(y)?);
                if let Some(s) = self.textprefs.get(&k).cloned() {
                    self.string(&s)?
                } else {
                    z
                }
            }
            "charAt" => self
                .text(x)?
                .encode_utf16()
                .nth(y as usize)
                .ok_or("String index")? as i32,
            "iterator" if class.starts_with("Ljava/util/") || class == "Ljava/lang/Iterable;" => {
                let id = self.alloc("Ljava/util/Iterator;")?;
                self.object(id)?.runnable = x;
                id
            }
            "hasNext" | "next" if class.ends_with("Iterator;") => {
                let it = self.obj(x)?;
                let a = &self.obj(it.runnable)?.array;
                if name == "hasNext" {
                    (it.position < a.len()) as i32
                } else {
                    let val = *a.get(it.position).ok_or("Iterator end")?;
                    self.object(x)?.position += 1;
                    val
                }
            }
            "getCacheDir" | "getFilesDir" => self.string(if name == "getCacheDir" {
                "/cache"
            } else {
                "/files"
            })?,
            "getPath" | "getAbsolutePath" if class == "Ljava/io/File;" => x,
            "fill" if class == "Ljava/util/Arrays;" && args.len() == 4 => {
                let range = self
                    .object(x)?
                    .array
                    .get_mut(y as usize..z as usize)
                    .ok_or("Array bounds")?;
                range.fill(arg(3));
                0
            }
            "copyOfRange" if class == "Ljava/util/Arrays;" => {
                let a = self
                    .obj(x)?
                    .array
                    .get(y as usize..z as usize)
                    .ok_or("Array bounds")?
                    .to_vec();
                self.charge(a.len() * 4)?;
                let id = self.alloc("array")?;
                self.object(id)?.array = a;
                id
            }

            "currentThread" => self.alloc("Ljava/lang/Thread;")?,
            "setOnApplyWindowInsetsListener"
            | "setStrokeJoin"
            | "setStrokeCap"
            | "setHapticFeedbackEnabled"
            | "setDefaultValues"
            | "setTextColorLink"
            | "setSoundEffectsEnabled"
            | "setOnFocusChangeListener"
            | "setOnEditorActionListener" => 0,
            "addTextChangedListener" => {
                self.object(x)?.runnable = y;
                0
            }
            "contains" if class == "Landroid/content/SharedPreferences;" => self
                .prefs
                .contains_key(&format!("{}:{}", self.text(x)?, self.text(y)?))
                as i32,
            "contains" | "indexOf" if class.starts_with("Ljava/util/") => {
                let pos = self.obj(x)?.array.iter().position(|v| *v == y);
                if name == "contains" {
                    pos.is_some() as i32
                } else {
                    pos.map_or(-1, |v| v as i32)
                }
            }
            "add" if class.starts_with("Ljava/util/") => {
                self.charge(4)?;
                self.object(x)?.array.push(y);
                1
            }
            "get" if class.ends_with("List;") => {
                *self.obj(x)?.array.get(y as usize).ok_or("List index")?
            }
            "size" if class.starts_with("Ljava/util/") => self.obj(x)?.array.len() as i32,
            "singletonList" => {
                let l = self.alloc("Ljava/util/List;")?;
                self.object(l)?.array.push(x);
                l
            }
            "get" if class == "Landroid/view/ViewConfiguration;" => self.alloc(class)?,
            "getScaledTouchSlop" => 8,
            "setUsage" | "setContentType" | "setAudioAttributes" | "setMaxStreams"
                if class.starts_with("Landroid/media/") =>
            {
                x
            }
            "build" if class.starts_with("Landroid/media/") => self.alloc(class)?,
            "load" if class == "Landroid/media/SoundPool;" => z,
            "d" | "i" | "e" | "w" | "v" if class == "Landroid/util/Log;" => 0,
            "newSingleThreadExecutor" => self.alloc("Ljava/util/concurrent/ExecutorService;")?,
            "fill" if class == "Ljava/util/Arrays;" && args.len() == 2 => {
                let n = self.obj(x)?.array.len();
                self.fuel = self.fuel.checked_sub(n).ok_or("Array budget")?;
                self.object(x)?.array.fill(y);
                0
            }

            "getDefaultSensor" if matches!(y, 1 | 9) => self.alloc("Landroid/hardware/Sensor;")?,
            "getDefaultSensor" => 0,
            "registerListener" if class == "Landroid/hardware/SensorManager;" => {
                self.listener = y;
                self.sensor = self.alloc("Landroid/hardware/SensorEvent;")?;
                self.sensor_data = self.alloc("[F")?;
                self.object(self.sensor_data)?.array = vec![0, 0, 9.81f32.to_bits() as i32];
                1
            }
            "unregisterListener" if class == "Landroid/hardware/SensorManager;" => {
                self.listener = 0;
                0
            }
            "getSize" if class.ends_with("$MeasureSpec;") => x & 0x3fffffff,
            "resolveSizeAndState" => y & 0x3fffffff,
            "setMeasuredDimension"
            | "getSuggestedMinimumWidth"
            | "getPaddingLeft"
            | "getPaddingRight"
            | "getPaddingTop"
            | "getPaddingBottom" => 0,
            "create" if class == "Landroid/media/MediaPlayer;" => self.alloc(class)?,
            "start" if class == "Landroid/media/MediaPlayer;" => {
                self.beep = true;
                0
            }
            "getClass" => self.string(&self.obj(x)?.class.clone())?,
            "getName" if class == "Ljava/lang/Class;" => self.string(
                &self
                    .text(x)?
                    .trim_start_matches('L')
                    .trim_end_matches(';')
                    .replace('/', "."),
            )?,
            "getMainLooper" | "myLooper" => {
                let id = self
                    .heap
                    .iter()
                    .position(|o| o.class == "Landroid/os/Looper;");
                if let Some(i) = id {
                    i as i32
                } else {
                    self.alloc("Landroid/os/Looper;")?
                }
            }
            "getDisplayMetrics"
            | "getLayoutInflater"
            | "getConfiguration"
            | "getWindowManager"
            | "getDefaultDisplay"
            | "getViewTreeObserver"
            | "getTheme" => self.alloc(class)?,
            "getDefaultSharedPreferences" => self.string("default")?,
            "applyDimension" if x <= 2 => y,
            "setAction" | "setType" | "addCategory" | "putExtra"
                if class == "Landroid/content/Intent;" =>
            {
                x
            }
            "setStatusBarColor"
            | "setNavigationBarColor"
            | "setOnSystemUiVisibilityChangeListener"
            | "setVolumeControlStream"
            | "clearFlags"
            | "setSelected"
            | "setTextAlignment"
            | "setElevation"
            | "setClipChildren"
            | "setClipToPadding"
            | "setWillNotDraw"
            | "setClickable" => 0,
            "numberOfLeadingZeros" if class == "Ljava/lang/Integer;" => x.leading_zeros() as i32,
            "valueOf"
                if matches!(
                    class,
                    "Ljava/lang/Integer;" | "Ljava/lang/Boolean;" | "Ljava/lang/Float;"
                ) =>
            {
                let id = self.alloc(class)?;
                self.object(id)?.color = x;
                id
            }
            "intValue" | "booleanValue" | "floatValue" => self.obj(x)?.color,
            "abs" if shorty == "II" => x.wrapping_abs(),
            "max" if shorty == "III" => x.max(y),
            "min" if shorty == "III" => x.min(y),
            "currentTimeMillis" | "nanoTime" | "uptimeMillis" | "elapsedRealtime" => {
                let t = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default();
                self.result64(if name == "nanoTime" {
                    t.as_nanos() as i64
                } else {
                    t.as_millis() as i64
                })
            }
            "<init>" if class == "Ljava/lang/Thread;" && args.len() == 2 => {
                self.object(x)?.runnable = y;
                0
            }
            "start" if class == "Ljava/lang/Thread;" && self.click => {
                let r = self.obj(x)?.runnable;
                self.jobs.push(r);
                0
            }
            "post" if self.click => {
                self.jobs.push(y);
                1
            }
            "<init>"
                if matches!(
                    class,
                    "Ljava/net/URL;" | "Ljava/io/InputStreamReader;" | "Ljava/io/BufferedReader;"
                ) && args.len() == 2 =>
            {
                let value = self.text(y)?;
                self.charge(value.len())?;
                self.object(x)?.text = value;
                0
            }
            "openStream" if class == "Ljava/net/URL;" => {
                let allowed = std::mem::take(&mut self.click);
                let data = super::network::read(
                    &self.text(x)?,
                    self.internet && allowed && !self.spent,
                    self.consent,
                )?;
                self.click = allowed;
                self.spent = true;
                self.string(&data)?
            }
            "readLine" if class == "Ljava/io/BufferedReader;" => {
                let data = self.text(x)?;
                if data.is_empty() {
                    0
                } else {
                    let (line, next) = data.split_once('\n').unwrap_or((&data, ""));
                    self.object(x)?.text = next.to_owned();
                    self.string(line.trim_end_matches('\r'))?
                }
            }
            "close" if class == "Ljava/io/BufferedReader;" => 0,
            "makeText" if class == "Landroid/widget/Toast;" => {
                let text = if self.table.contains_key(&(y as u32)) {
                    self.resource(y)?
                } else {
                    self.text(y)?
                };
                self.string(&text)?
            }
            "show" if class == "Landroid/widget/Toast;" => {
                self.toast = if self.clipboard.is_empty() {
                    self.text(x)?
                } else {
                    "Copied inside KITE only".into()
                };
                0
            }
            "loadLibrary" if class == "Ljava/lang/System;" => {
                let lib = self.text(x)?;
                self.libraries.load(&lib)?;
                0
            }
            "setRenderer" => {
                self.gl.renderer = y;
                self.gl.handle = self.alloc("GL10")?;
                0
            }
            "setRenderMode" => {
                self.gl.continuous = y != 0;
                0
            }
            "requestRender" => {
                self.again = true;
                0
            }
            "setEGLContextClientVersion" if y == 1 => 0,
            "allocateDirect" if class == "Ljava/nio/ByteBuffer;" => {
                if !(0..=8192).contains(&x) {
                    return Err("Buffer too large".into());
                }
                self.alloc("ByteBuffer")?
            }
            "order" | "asShortBuffer" | "asFloatBuffer" if class.starts_with("Ljava/nio/") => x,
            "nativeOrder" if class == "Ljava/nio/ByteOrder;" => self.alloc("ByteOrder")?,
            "put"
                if matches!(
                    class,
                    "Ljava/nio/ShortBuffer;" | "Ljava/nio/FloatBuffer;" | "Ljava/nio/ByteBuffer;"
                ) && shorty == "LL" =>
            {
                let data = self.obj(y)?.array.clone();
                self.charge(data.len() * 4)?;
                let buf = self.object(x)?;
                buf.position = data.len();
                buf.array = data;
                x
            }
            "position" if class.starts_with("Ljava/nio/") => {
                if args.len() == 1 {
                    self.obj(x)?.position as i32
                } else {
                    if y < 0 || y as usize > self.obj(x)?.array.len() {
                        return Err("Float buffer position".into());
                    }
                    self.object(x)?.position = y as usize;
                    x
                }
            }

            "<init>" if class.starts_with("Landroid/") || class.starts_with("Ljava/") => {
                if class == "Ljava/lang/StringBuilder;" && args.len() == 2 {
                    let s = self.text(y)?;
                    self.object(x)?.text = s
                }
                0
            }
            "onCreate"
            | "onResume"
            | "onStart"
            | "onPause"
            | "onStop"
            | "onDestroy"
            | "onDraw"
            | "setAttributes"
            | "setSystemUiVisibility"
            | "addFlags"
            | "setFlags"
            | "setTitle"
            | "setGravity"
            | "setPadding"
            | "setLayoutParams"
            | "setContentDescription"
            | "setKeepScreenOn"
            | "setAllCaps"
            | "setTypeface"
            | "setAntiAlias"
            | "setStyle"
            | "setFocusable"
            | "setFocusableInTouchMode"
            | "setRequestedOrientation"
            | "finish"
            | "acquire"
            | "release" => 0,
            "requestWindowFeature" | "requestFocus" => 1,
            "getWindow"
            | "getIntent"
            | "getAttributes"
            | "getResources"
            | "getApplicationContext"
            | "getContext"
            | "newWakeLock"
            | "getSystemService" => self.alloc(class)?,
            "getExtras" => 0,
            "getPackageName" => self.string(&self.package.clone())?,
            "setContentView" => {
                self.root = if self.table.contains_key(&(y as u32)) {
                    self.inflate(y)?
                } else {
                    self.view(y)?;
                    y
                };
                0
            }
            "getDecorView" => self.root,
            "findViewById" => {
                if y == 0x1020002 {
                    self.root
                } else {
                    self.heap
                        .iter()
                        .rev()
                        .filter_map(|o| o.view.as_ref())
                        .find(|v| v.id == y)
                        .map_or(0, |v| v.key)
                }
            }
            "setId" => {
                self.view(x)?.id = y;
                0
            }
            "getId" => self.view(x)?.id,
            "addView" => {
                self.link(x, y)?;
                0
            }
            "setOrientation" => {
                self.view(x)?.row = y == 0;
                0
            }
            "setOnClickListener" => {
                self.view(x)?.listener = y;
                0
            }
            "setEnabled" => {
                self.view(x)?.disabled = y == 0;
                0
            }
            "setVisibility" => {
                self.view(x)?.hidden = y != 0;
                0
            }
            "setText" if class == "Landroid/text/ClipboardManager;" => {
                self.clipboard = self.text(y)?;
                self.toast = "Copied inside KITE only".into();
                0
            }
            "getText" if class == "Landroid/text/ClipboardManager;" => {
                self.string(&self.clipboard.clone())?
            }
            "setText" | "setHint" => {
                let s = if self.table.contains_key(&(y as u32)) {
                    self.resource(y)?
                } else {
                    self.text(y)?
                };
                self.charge(s.len())?;
                let v = self.view(x)?;
                if name == "setText" {
                    v.label = s
                }
                0
            }
            "getText" => {
                let s = self.view(x)?.label.clone();
                self.string(&s)?
            }
            "getStringArray" => {
                let vals: Vec<String> =
                    serde_json::from_str(&self.resource(y)?).map_err(|_| "Missing string array")?;
                if vals.len() > 256 {
                    return Err("Array limit".into());
                }
                let arr = self.alloc("[Ljava/lang/String;")?;
                self.charge(vals.len() * 4)?;
                for v in vals {
                    let id = self.string(&resources::resolve(&self.table, &v))?;
                    self.object(arr)?.array.push(id);
                }
                arr
            }
            "nextInt" if class == "Ljava/util/Random;" && y > 0 => {
                (std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .subsec_nanos()
                    % y as u32) as i32
            }
            "getString" => {
                let mut s = self.resource(y)?;
                if args.len() == 3 {
                    if let Some(id) = self.obj(z)?.array.first() {
                        s = s.replacen("%1$s", &self.text(*id)?, 1);
                    }
                }
                self.string(&s)?
            }
            "getColor" => i32::from_str_radix(self.resource(y)?.trim_start_matches('#'), 16)
                .map_err(|_| "Invalid color")?,
            "setTextSize" => {
                let size = float(*args.last().ok_or("No text size")?) as i32;
                if class.ends_with("/Paint;") {
                    self.object(x)?.size = size
                } else {
                    self.view(x)?.size = size
                }
                0
            }
            "setTextColor" => {
                self.view(x)?.fg = rgb(y);
                0
            }
            "setBackgroundColor" => {
                self.view(x)?.bg = rgb(y);
                0
            }
            "parseColor" => {
                let s = self.text(x)?.to_lowercase();
                match s.as_str() {
                    "red" => 0xff0000,
                    "green" => 0xff00,
                    "blue" => 255,
                    "white" => 0xffffff,
                    "black" => 0,
                    "yellow" => 0xffff00,
                    "cyan" => 0xffff,
                    "magenta" => 0xff00ff,
                    _ => u32::from_str_radix(s.trim_start_matches('#'), 16)
                        .map_err(|_| "Unsupported color")? as i32,
                }
            }
            "rgb" => (x & 255) << 16 | (y & 255) << 8 | (z & 255),
            "toString" if class == "Ljava/lang/Integer;" => self.string(&x.to_string())?,
            "valueOf" if class == "Ljava/lang/String;" => self.string(&x.to_string())?,
            "toString" => self.string(&self.text(x)?)?,
            "length" => self.obj(x)?.text.chars().count() as i32,
            "parseInt" => self.obj(x)?.text.parse().map_err(|_| "Expected integer")?,
            "equals" => (self.obj(x)?.text == self.obj(y)?.text) as i32,
            "append" => {
                let part = match shorty.as_bytes().get(1) {
                    Some(b'L') => self.text(y)?,
                    Some(b'Z') => (y != 0).to_string(),
                    Some(b'C') => char::from_u32(y as u32).unwrap_or('�').to_string(),
                    Some(b'F') => float(y).to_string(),
                    _ => y.to_string(),
                };
                if part.len() + self.obj(x)?.text.len() > 4096 {
                    return Err("Text limit".into());
                }
                self.charge(part.len())?;
                self.object(x)?.text.push_str(&part);
                x
            }
            "getSharedPreferences" | "getPreferences" => {
                let key = if name == "getPreferences" {
                    String::new()
                } else {
                    self.text(y)?
                };
                self.string(&key)?
            }
            "edit" => x,
            "putInt" | "putBoolean" | "getInt" | "getBoolean" => {
                let key = format!("{}:{}", self.text(x)?, self.text(y)?);
                if key.len() > 64 {
                    return Err("Long preference key".into());
                }
                if name.starts_with("get") {
                    *self.prefs.get(&key).unwrap_or(&z)
                } else {
                    if self.prefs.len() >= 64 && !self.prefs.contains_key(&key) {
                        return Err("Preference limit".into());
                    }
                    self.prefs.insert(key, z);
                    x
                }
            }
            "apply" | "commit" => 1,
            "getWidth" => 480,
            "getHeight" => 760,
            "getAction" | "getActionMasked" => self.coords[0],
            "getX" => (self.coords[1] as f32).to_bits() as i32,
            "getY" => (self.coords[2] as f32).to_bits() as i32,
            "invalidate" | "postInvalidate" | "postInvalidateOnAnimation" => {
                self.again = true;
                0
            }
            "setColor" => {
                self.object(x)?.color = y;
                0
            }
            "startTone" => {
                self.beep = true;
                1
            }
            "drawColor" | "drawRect" | "drawCircle" | "drawText" | "drawLine" => {
                if self.draw.len() >= 512 {
                    return Err("Too many drawing operations".into());
                }
                let paint = if name == "drawColor" {
                    0
                } else {
                    *args.last().ok_or("Missing paint")?
                };
                let color = rgb(if name == "drawColor" {
                    y
                } else {
                    self.obj(paint)?.color
                });
                let text = if name == "drawText" {
                    self.text(y)?
                } else {
                    String::new()
                };
                let coords = [float(y), float(z), float(arg(3)), float(arg(4))];
                self.draw
                    .push(json!([name, color, coords, text, self.obj(paint)?.size]));
                0
            }
            "min" => x.min(y),
            "max" => x.max(y),
            "abs" => x.wrapping_abs(),
            "onKeyDown" | "onTouchEvent" => 0,
            _ => return Err(format!("KITE does not implement {class}.{name} yet.")),
        })
    }
}
