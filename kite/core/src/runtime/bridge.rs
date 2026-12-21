// Restricted Android API bridge with one consent-gated HTTPS endpoint. The UI receives JSON, never executable markup.
use super::{machine::Program, resources, HashMap, Serialize, Table, R};
use serde_json::{json, Value};
#[derive(Default)]
pub struct Object {
    pub position: usize,
    runnable: i32,
    class: String,
    pub fields: HashMap<u16, i32>,
    pub array: Vec<i32>,
    text: String,
    view: Option<View>,
    color: i32,
    size: i32,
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
    root: i32,
    activity: i32,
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
            class,
            heap: vec![Object::default()],
            root: 0,
            activity: 0,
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
            let k = self.alloc(&kind)?;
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
        let class = self.class.clone();
        let a = self.alloc(&class)?;
        self.activity = a;
        self.canvas = self.alloc("Landroid/graphics/Canvas;")?;
        self.touch = self.alloc("Landroid/view/MotionEvent;")?;
        p.named(self, &class, "<clinit>", &[])?;
        p.named(self, &class, "<init>", &[a])?
            .ok_or("Unsupported activity constructor. KITE needs a simple Android Activity.")?;
        p.named(self, &class, "onCreate", &[a, 0])?
            .ok_or("No supported onCreate method")?;
        for method in ["onStart", "onResume"] {
            p.named(self, &class, method, &[a])?;
        }
        if self.root == 0 {
            return Err("The app created no supported content view.".into());
        }
        self.paint(p)?;
        Ok(())
    }
    fn paint(&mut self, p: &Program) -> R<()> {
        let root = self.root;
        let class = self.obj(root)?.class.clone();
        self.draw.clear();
        self.again = false;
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
        keep(self.gl.renderer);
        keep(self.gl.handle);
        for obj in &self.heap {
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
                let prefs: HashMap<String, i32> =
                    serde_json::from_str(&data).map_err(|_| "Invalid preferences")?;
                if prefs.len() > 100 {
                    return Err("Preference limit".into());
                }
                let mut new = Self::new(
                    self.table.clone(),
                    self.layouts.clone(),
                    self.package.clone(),
                    self.class.clone(),
                );
                new.libraries = self.libraries.reset();
                new.internet = self.internet;
                new.consent = self.consent;
                new.prefs = prefs;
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
                self.paint(p)?
            }
            "edit" => {
                let key = number()?;
                let s = decode(args.next().unwrap_or(""))?;
                if s.len() > 1024 || self.view(key)?.kind != "EditText" {
                    return Err("Invalid text field".into());
                }
                self.view(key)?.label = s;
            }
            "key" => {
                let code = number()?;
                let class = self.class.clone();
                p.named(self, &class, "onKeyDown", &[self.activity, code, 0])?;
                self.paint(p)?
            }
            "touch" => {
                self.coords = [number()?, number()?, number()?];
                let class = self.obj(self.root)?.class.clone();
                if p.named(self, &class, "onTouchEvent", &[self.root, self.touch])?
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
        serde_json::to_vec(&json!({"toast":self.toast,"views":views,"root":self.root,"draw":self.draw,"frame":self.again,"beep":self.beep,"prefs":self.prefs})).map_err(|e|e.to_string())
    }
    pub fn host(&mut self, class: &str, name: &str, shorty: &str, args: &[i32]) -> R<i32> {
        let arg = |i: usize| args.get(i).copied().unwrap_or(0);
        let (x, y, z) = (arg(0), arg(1), arg(2));
        if class == "Ljavax/microedition/khronos/opengles/GL10;" {
            return super::gl::call(self, name, args);
        }
        if !class.starts_with("Landroid/")
            && !class.starts_with("Ljava/")
            && class != self.class
            && !self.heap.get(x as usize).is_some_and(|o| o.class == class)
        {
            return Err(format!("Unsupported dependency {class}.{name}"));
        }
        Ok(match name {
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
            "order" | "asFloatBuffer" if class.starts_with("Ljava/nio/") => x,
            "nativeOrder" if class == "Ljava/nio/ByteOrder;" => self.alloc("ByteOrder")?,
            "put" if class == "Ljava/nio/FloatBuffer;" && shorty == "LL" => {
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
            | "setStrokeWidth"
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
