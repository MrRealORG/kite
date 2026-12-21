//! Views, layout inflation, widgets, adapters, menus, dialogs and input.
use super::droid::*;
use super::jlib::*;
use super::vm::{fatal, Arr, Native, Ref, Vm, VR};
use std::collections::HashMap;

pub struct AttrSet {
    pub attrs: Vec<(String, String)>,
}
crate::host_data!(AttrSet);
pub struct Typed {
    pub vals: Vec<Option<String>>,
}
crate::host_data!(Typed);
pub struct Adapter {
    pub items: Vec<Ref>,
    pub layout: i32,
    pub text_id: i32,
    pub listeners: Vec<Ref>,
}
crate::host_data!(Adapter, s, o, { o.extend(s.items.iter().copied()); o.extend(s.listeners.iter().copied()) });
pub struct Menu {
    pub items: Vec<Ref>,
}
crate::host_data!(Menu, s, o, { o.extend(s.items.iter().copied()) });

fn w(a: &[u32], i: usize) -> u64 {
    a[i] as u64 | ((*a.get(i + 1).unwrap_or(&0) as u64) << 32)
}
fn f(a: &[u32], i: usize) -> f32 {
    f32::from_bits(a[i])
}
pub fn text_arg(vm: &mut Vm, r: Ref) -> VR<String> {
    if r == 0 {
        return Ok(String::new());
    }
    tostring(vm, r)
}
fn android_attr(id: u32) -> Option<&'static str> {
    Some(match id {
        0x01010095 => "textSize",
        0x01010098 => "textColor",
        0x0101014f => "text",
        0x01010150 => "hint",
        0x010100d4 => "background",
        0x01010119 => "src",
        0x010100af => "gravity",
        0x010100c4 => "orientation",
        0x010100d5 => "padding",
        0x010100f4 => "layout_width",
        0x010100f5 => "layout_height",
        0x010100d0 => "id",
        0x01010097 => "textStyle",
        0x01010034 => "textAppearance",
        0x0101000e => "enabled",
        0x01010106 => "checked",
        0x01010136 => "max",
        0x01010137 => "progress",
        0x010100da => "focusable",
        0x01010033 => "alpha",
        _ => return None,
    })
}
pub fn attr_name(vm: &mut Vm, id: u32) -> Option<String> {
    if let Some(n) = android_attr(id) {
        return Some(n.into());
    }
    let d = st(vm);
    d.names.iter().find(|(k, v)| **v == id && k.starts_with("attr/")).map(|(k, _)| k[5..].to_string())
}

// ---------- attribute application ----------
fn dim(s: &str) -> i32 {
    match s {
        "-1" | "match_parent" | "fill_parent" => -1,
        "-2" | "wrap_content" => -2,
        _ => s.trim_end_matches(|c: char| c.is_alphabetic()).parse::<f32>().map(|x| x.round() as i32).unwrap_or(-2),
    }
}
pub fn drawable_css(vm: &mut Vm, s: &str) -> (Option<u32>, Option<String>, f32) {
    if let Some(c) = parse_color(s) {
        return (Some(c), None, 0.);
    }
    if s.starts_with("res/") && s.ends_with(".xml") {
        if let Some(tags) = xml_res(vm, s) {
            let root = tags.first().map(|t| t.1.clone()).unwrap_or_default();
            if root == "vector" {
                return (None, Some(format!("/res/{s}")), 0.);
            }
            // shapes, selectors and layer lists: take the first solid color and corner radius
            let mut color = None;
            let mut radius = 0.;
            for (_, n, a) in &tags {
                if n == "solid" || (n == "item" && a.contains_key("drawable") && color.is_none()) {
                    let c = a.get("color").or_else(|| a.get("drawable")).map(|c| resources_resolve(vm, c)).unwrap_or_default();
                    if let Some(x) = parse_color(&c) {
                        color = color.or(Some(x));
                    } else if c.ends_with(".xml") && color.is_none() && c != s {
                        let (cc, _, rr) = drawable_css(vm, &c);
                        color = cc;
                        radius = rr;
                    }
                }
                if n == "corners" {
                    radius = a.get("radius").and_then(|x| x.parse().ok()).unwrap_or(0.);
                }
                if n == "item" && color.is_none() {
                    if let Some(c) = a.get("color") {
                        let c = resources_resolve(vm, c);
                        color = parse_color(&c);
                    }
                }
            }
            return (color, None, radius);
        }
    }
    if s.starts_with("res/") {
        return (None, Some(format!("/res/{s}")), 0.);
    }
    (None, None, 0.)
}
pub fn resources_resolve(vm: &mut Vm, s: &str) -> String {
    super::resources::resolve(&st(vm).table, s)
}
pub fn image_path(vm: &mut Vm, id: u32) -> Option<String> {
    let v = res_value(vm, id)?;
    let (c, img, _) = drawable_css(vm, &v);
    img.or_else(|| c.map(|c| format!("color:{}", css(c))))
}
pub fn apply_attrs(vm: &mut Vm, view: Ref, attrs: &[(String, String)]) -> VR<()> {
    let get = |k: &str| attrs.iter().find(|(n, _)| n == k).map(|x| x.1.clone());
    let res = |vm: &mut Vm, s: String| resources_resolve(vm, &s);
    for (k, raw) in attrs {
        let val = res(vm, raw.clone());
        match k.as_str() {
            "id" => {
                let id = raw.strip_prefix('@').and_then(|x| x.parse::<u32>().ok()).unwrap_or(0) as i32;
                v(vm, view)?.id = id;
            }
            "text" => v(vm, view)?.text = unescape_res(&val),
            "hint" => v(vm, view)?.hint = unescape_res(&val),
            "textSize" => v(vm, view)?.size = val.parse().unwrap_or(14.),
            "textColor" => {
                let c = if raw.starts_with('@') && !val.starts_with('#') {
                    let id = raw[1..].parse::<u32>().unwrap_or(0);
                    Some(res_color(vm, id))
                } else {
                    parse_color(&val)
                };
                v(vm, view)?.fg = c;
            }
            "background" | "foreground" if k == "background" => {
                let (c, img, r) = drawable_css(vm, &val);
                let x = v(vm, view)?;
                x.bg = c;
                x.bgimg = img;
                x.radius = r;
            }
            "src" | "srcCompat" => {
                let (c, img, _) = drawable_css(vm, &val);
                v(vm, view)?.img = img.or(c.map(|c| format!("color:{}", css(c))));
            }
            "orientation" => v(vm, view)?.row = val == "0" || val == "horizontal",
            "gravity" => v(vm, view)?.gravity = parse_int_attr(&val),
            "layout_gravity" => v(vm, view)?.lgravity = parse_int_attr(&val),
            "layout_weight" => v(vm, view)?.weight = val.parse().unwrap_or(0.),
            "layout_width" => v(vm, view)?.lw = dim(&val),
            "layout_height" => v(vm, view)?.lh = dim(&val),
            "layout_margin" => {
                let m = dim(&val).max(0);
                v(vm, view)?.margin = [m; 4]
            }
            "layout_marginLeft" | "layout_marginStart" => v(vm, view)?.margin[0] = dim(&val).max(0),
            "layout_marginTop" => v(vm, view)?.margin[1] = dim(&val).max(0),
            "layout_marginRight" | "layout_marginEnd" => v(vm, view)?.margin[2] = dim(&val).max(0),
            "layout_marginBottom" => v(vm, view)?.margin[3] = dim(&val).max(0),
            "layout_marginHorizontal" => {
                let m = dim(&val).max(0);
                let x = v(vm, view)?;
                x.margin[0] = m;
                x.margin[2] = m
            }
            "layout_marginVertical" => {
                let m = dim(&val).max(0);
                let x = v(vm, view)?;
                x.margin[1] = m;
                x.margin[3] = m
            }
            "padding" => {
                let m = dim(&val).max(0);
                v(vm, view)?.pad = [m; 4]
            }
            "paddingLeft" | "paddingStart" => v(vm, view)?.pad[0] = dim(&val).max(0),
            "paddingTop" => v(vm, view)?.pad[1] = dim(&val).max(0),
            "paddingRight" | "paddingEnd" => v(vm, view)?.pad[2] = dim(&val).max(0),
            "paddingBottom" => v(vm, view)?.pad[3] = dim(&val).max(0),
            "paddingHorizontal" => {
                let m = dim(&val).max(0);
                let x = v(vm, view)?;
                x.pad[0] = m;
                x.pad[2] = m
            }
            "paddingVertical" => {
                let m = dim(&val).max(0);
                let x = v(vm, view)?;
                x.pad[1] = m;
                x.pad[3] = m
            }
            "visibility" => {
                v(vm, view)?.vis = match val.as_str() {
                    "1" | "4" | "invisible" => 4,
                    "2" | "8" | "gone" => 8,
                    _ => 0,
                }
            }
            "enabled" => v(vm, view)?.disabled = val == "false" || val == "0",
            "checked" => v(vm, view)?.checked = val == "true",
            "onClick" => v(vm, view)?.handler = val,
            "textStyle" => {
                let n = parse_int_attr(&val);
                let x = v(vm, view)?;
                x.bold = n & 1 != 0;
                x.italic = n & 2 != 0
            }
            "max" => v(vm, view)?.max = val.parse().unwrap_or(100),
            "progress" => v(vm, view)?.progress = val.parse().unwrap_or(0),
            "entries" => {
                if let Ok(list) = serde_json::from_str::<Vec<String>>(&val) {
                    let list = list.into_iter().map(|s| res(vm, s)).collect();
                    v(vm, view)?.entries = list;
                }
            }
            "inputType" => v(vm, view)?.input = parse_int_attr(&val),
            "singleLine" => {
                if val == "true" {
                    v(vm, view)?.lines = 1
                }
            }
            "lines" | "maxLines" => v(vm, view)?.lines = val.parse().unwrap_or(0),
            "alpha" => v(vm, view)?.alpha = val.parse().unwrap_or(1.),
            "elevation" => v(vm, view)?.elevation = val.parse().unwrap_or(0.),
            "textAlignment" => v(vm, view)?.align = val.parse().unwrap_or(0),
            "password" => {
                if val == "true" {
                    v(vm, view)?.input = 0x81
                }
            }
            "layout_alignParentBottom" | "layout_alignParentTop" | "layout_alignParentLeft" | "layout_alignParentRight" | "layout_centerInParent" | "layout_centerHorizontal" | "layout_centerVertical" | "layout_alignParentStart" | "layout_alignParentEnd" => {
                if val == "true" || val == "-1" {
                    let code = match k.as_str() {
                        "layout_alignParentBottom" => 12,
                        "layout_alignParentTop" => 10,
                        "layout_alignParentLeft" | "layout_alignParentStart" => 9,
                        "layout_alignParentRight" | "layout_alignParentEnd" => 11,
                        "layout_centerInParent" => 13,
                        "layout_centerHorizontal" => 14,
                        _ => 15,
                    };
                    v(vm, view)?.rules.push((code, -1));
                }
            }
            "layout_below" | "layout_above" | "layout_toRightOf" | "layout_toLeftOf" | "layout_toEndOf" | "layout_toStartOf" | "layout_alignTop" | "layout_alignBottom" | "layout_alignLeft" | "layout_alignRight" | "layout_alignBaseline" => {
                let id = raw.strip_prefix('@').and_then(|x| x.parse::<u32>().ok()).unwrap_or(0) as i32;
                let code = match k.as_str() {
                    "layout_below" => 3,
                    "layout_above" => 2,
                    "layout_toRightOf" | "layout_toEndOf" => 1,
                    "layout_toLeftOf" | "layout_toStartOf" => 0,
                    "layout_alignTop" => 6,
                    "layout_alignBottom" => 8,
                    "layout_alignLeft" => 5,
                    "layout_alignRight" => 7,
                    _ => 4,
                };
                v(vm, view)?.rules.push((code, id));
            }
            _ => (),
        }
    }
    let _ = get;
    // ConstraintLayout hints: approximate common constraints as parent alignment
    for (k, raw) in attrs {
        let parent = raw == "0" || raw == "parent";
        match k.as_str() {
            "layout_constraintBottom_toBottomOf" if parent => v(vm, view)?.rules.push((12, -1)),
            "layout_constraintTop_toTopOf" if parent => v(vm, view)?.rules.push((10, -1)),
            "layout_constraintEnd_toEndOf" | "layout_constraintRight_toRightOf" if parent => v(vm, view)?.rules.push((11, -1)),
            "layout_constraintStart_toStartOf" | "layout_constraintLeft_toLeftOf" if parent => v(vm, view)?.rules.push((9, -1)),
            "layout_constraintTop_toBottomOf" if !parent => {
                let id = raw.strip_prefix('@').and_then(|x| x.parse::<u32>().ok()).unwrap_or(0) as i32;
                v(vm, view)?.rules.push((3, id))
            }
            _ => (),
        }
    }
    Ok(())
}
fn unescape_res(s: &str) -> String {
    s.trim_matches('"').replace("\\n", "\n").replace("\\'", "'").replace("\\\"", "\"")
}
fn parse_int_attr(s: &str) -> i32 {
    if let Some(h) = s.strip_prefix("0x") {
        return u32::from_str_radix(h, 16).unwrap_or(0) as i32;
    }
    s.parse::<i64>().map(|x| x as i32).unwrap_or(match s {
        "center" => 17,
        "center_horizontal" => 1,
        "center_vertical" => 16,
        "left" | "start" => 3,
        "right" | "end" => 5,
        "top" => 48,
        "bottom" => 80,
        "bold" => 1,
        _ => 0,
    })
}

// ---------- inflation ----------
fn fw_class(tag: &str) -> String {
    if tag.contains('.') {
        return format!("L{};", tag.replace('.', "/"));
    }
    match tag {
        "View" | "ViewGroup" | "SurfaceView" | "TextureView" | "ViewStub" => format!("Landroid/view/{tag};"),
        "WebView" => "Landroid/webkit/WebView;".into(),
        _ => format!("Landroid/widget/{tag};"),
    }
}
/// Framework class to use for a tag naming a library class the APK does not contain.
fn fallback(tag: &str) -> Option<&'static str> {
    let t = tag.rsplit('.').next().unwrap_or(tag);
    Some(match t {
        "ConstraintLayout" | "CoordinatorLayout" | "MotionLayout" => "Landroid/widget/RelativeLayout;",
        "RecyclerView" => "Landroid/widget/ListView;",
        "NestedScrollView" => "Landroid/widget/ScrollView;",
        "CardView" | "MaterialCardView" | "AppBarLayout" | "CollapsingToolbarLayout" | "DrawerLayout" | "SwipeRefreshLayout" | "FragmentContainerView" => "Landroid/widget/FrameLayout;",
        "Toolbar" | "MaterialToolbar" => "Landroid/widget/Toolbar;",
        "FloatingActionButton" | "ExtendedFloatingActionButton" => "Landroid/widget/ImageButton;",
        "MaterialButton" | "AppCompatButton" => "Landroid/widget/Button;",
        "TextInputLayout" => "Landroid/widget/LinearLayout;",
        "TextInputEditText" | "AppCompatEditText" => "Landroid/widget/EditText;",
        "AppCompatTextView" | "MaterialTextView" => "Landroid/widget/TextView;",
        "AppCompatImageView" | "ShapeableImageView" => "Landroid/widget/ImageView;",
        "SwitchCompat" | "SwitchMaterial" | "MaterialSwitch" => "Landroid/widget/Switch;",
        "AppCompatCheckBox" | "MaterialCheckBox" => "Landroid/widget/CheckBox;",
        "AppCompatSpinner" => "Landroid/widget/Spinner;",
        "Slider" | "AppCompatSeekBar" => "Landroid/widget/SeekBar;",
        "BottomNavigationView" | "TabLayout" | "NavigationView" | "ChipGroup" => "Landroid/widget/LinearLayout;",
        "Chip" => "Landroid/widget/Button;",
        "ViewPager" | "ViewPager2" => "Landroid/widget/FrameLayout;",
        _ => return None,
    })
}
pub fn new_view(vm: &mut Vm, cls: &str, attrs: Vec<(String, String)>) -> VR<Ref> {
    let sym = vm.sym(cls);
    let guest = vm.defs.contains_key(&sym);
    let mut cls = cls.to_string();
    if !guest {
        let tag = cls.trim_start_matches('L').trim_end_matches(';').replace('/', ".");
        if !cls.starts_with("Landroid/") {
            cls = fallback(&tag).map(String::from).unwrap_or_else(|| "Landroid/widget/FrameLayout;".into());
        }
    }
    let c = vm.class_named(&cls)?;
    vm.init_class(c)?;
    let n = super::fw::new_native(vm, c);
    let r = vm.alloc_n(c, n)?;
    if guest {
        let aset = vm.new_host("Landroid/util/AttributeSet;", Box::new(AttrSet { attrs: attrs.clone() }))?;
        let ctx = cur_act(vm).map(|a| a.obj).unwrap_or(0);
        let ctors = [("(Landroid/content/Context;Landroid/util/AttributeSet;)V", vec![r, ctx, aset]), ("(Landroid/content/Context;Landroid/util/AttributeSet;I)V", vec![r, ctx, aset, 0]), ("(Landroid/content/Context;)V", vec![r, ctx])];
        let init = vm.sym("<init>");
        let mut done = false;
        for (desc, args) in ctors {
            let d = vm.sym(desc);
            if let Some(m) = vm.classes[c as usize].methods.get(&(init, d)).copied() {
                vm.call(m, &args)?;
                done = true;
                break;
            }
        }
        if !done {
            return fatal(format!("{cls} has no inflatable constructor"));
        }
        apply_attrs(vm, r, &attrs)?;
    } else {
        v(vm, r)?;
        default_style(vm, r);
        apply_attrs(vm, r, &attrs)?;
    }
    Ok(r)
}
pub fn default_style(vm: &mut Vm, r: Ref) {
    let Some(x) = st(vm).views.get_mut(&r) else { return };
    match x.kind.as_str() {
        "LinearLayout" | "RadioGroup" | "TableRow" | "NumberPicker" => x.row = x.kind != "RadioGroup",
        "TableLayout" => x.row = false,
        "ListView" | "GridView" | "ScrollView" | "RecyclerView" => x.lw = -1,
        _ => (),
    }
}
pub fn inflate(vm: &mut Vm, id: u32, parent: Ref, attach: bool) -> VR<Ref> {
    let path = res_value(vm, id).ok_or_else(|| vm.throw("Landroid/content/res/Resources$NotFoundException;", &format!("Resource ID #0x{id:x}")))?;
    let tags = xml_res(vm, &path).ok_or_else(|| super::vm::Ex::Fatal(format!("Unsupported layout {path}")))?;
    if parent == 0 && tags.first().is_some_and(|t| t.1 == "merge") {
        // a <merge> root needs a parent; give it a full-size frame like a window content view
        let frame = vm.alloc("Landroid/widget/FrameLayout;")?;
        let x = v(vm, frame)?;
        x.lw = -1;
        x.lh = -1;
        inflate_tags(vm, &tags, frame, true, 0)?;
        return Ok(frame);
    }
    inflate_tags(vm, &tags, parent, attach, 0)
}
fn inflate_tags(vm: &mut Vm, tags: &[(usize, String, HashMap<String, String>)], parent: Ref, attach: bool, depth: usize) -> VR<Ref> {
    if depth > 8 || tags.len() > 4000 {
        return fatal("Layout nesting limit");
    }
    let mut stack: Vec<Ref> = vec![];
    let mut first = 0;
    let mut skip_below: Option<usize> = None;
    for (d, tag, a) in tags {
        if let Some(s) = skip_below {
            if *d > s {
                continue;
            }
            skip_below = None;
        }
        stack.truncate(*d);
        let mut attrs: Vec<(String, String)> = a.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        attrs.sort();
        let container = stack.last().copied().unwrap_or(if attach || *d > 0 { parent } else { 0 });
        match tag.as_str() {
            "merge" => {
                stack.push(parent);
                first = parent;
                continue;
            }
            "requestFocus" | "tag" => {
                stack.push(0);
                skip_below = Some(*d);
                continue;
            }
            "include" => {
                let lay = a.get("layout").and_then(|x| x.strip_prefix('@')).and_then(|x| x.parse::<u32>().ok()).unwrap_or(0);
                let target = if *d == 0 { parent } else { container };
                let r = match res_value(vm, lay).and_then(|p| xml_res(vm, &p)) {
                    Some(t) => inflate_tags(vm, &t, target, target != 0, depth + 1)?,
                    None => 0,
                };
                let inc_root = if target != 0 { v(vm, target)?.children.last().copied().unwrap_or(0) } else { r };
                if inc_root != 0 && inc_root != target {
                    let overrides: Vec<(String, String)> = attrs.iter().filter(|(k, _)| k.starts_with("layout_") || k == "id" || k == "visibility").cloned().collect();
                    apply_attrs(vm, inc_root, &overrides)?;
                }
                if first == 0 {
                    first = r
                }
                stack.push(inc_root);
                skip_below = Some(*d);
                continue;
            }
            "fragment" => {
                let r = new_view(vm, "Landroid/widget/FrameLayout;", attrs.clone())?;
                if container != 0 {
                    add_child(vm, container, r, -1)?;
                }
                if first == 0 {
                    first = r
                }
                stack.push(r);
                continue;
            }
            _ => (),
        }
        let cls = if tag == "view" { a.get("class").map(|c| fw_class(c)).unwrap_or_else(|| "Landroid/view/View;".into()) } else { fw_class(tag) };
        let r = new_view(vm, &cls, attrs)?;
        if container != 0 {
            add_child(vm, container, r, -1)?;
        }
        if first == 0 {
            first = r
        }
        stack.push(r);
    }
    for r in stack.iter().copied().filter(|r| *r != 0) {
        let _ = r;
    }
    // onFinishInflate for guest views, deepest first
    let mut all = vec![];
    let mut q = vec![first];
    while let Some(r) = q.pop() {
        if r == 0 || all.len() > 4000 {
            continue;
        }
        all.push(r);
        if let Some(x) = vget(vm, r) {
            q.extend(x.children.iter().copied())
        }
    }
    for r in all.into_iter().rev() {
        if vm.guest_method(r, "onFinishInflate", "()V").is_some() {
            vm.vcall(r, "onFinishInflate", "()V", &[])?;
        }
    }
    Ok(if attach && parent != 0 { parent } else { first })
}

// ---------- content and layout ----------
/// The activity's window content frame (android.R.id.content), created on first use.
pub fn ensure_decor(vm: &mut Vm, i: usize) -> VR<Ref> {
    let d = st(vm).acts[i].decor;
    if d != 0 {
        return Ok(d);
    }
    let r = vm.alloc("Landroid/widget/FrameLayout;")?;
    let x = v(vm, r)?;
    x.lw = -1;
    x.lh = -1;
    x.id = 0x1020002;
    x.kind = "Decor".into();
    st(vm).acts[i].decor = r;
    Ok(r)
}
pub fn decor_of(vm: &mut Vm, act: Ref) -> VR<Ref> {
    match act_of(vm, act) {
        Some(i) => ensure_decor(vm, i),
        None => Ok(0),
    }
}
pub fn set_content(vm: &mut Vm, act: Ref, view: Ref) -> VR<()> {
    let Some(i) = act_of(vm, act) else { return Ok(()) };
    let decor = ensure_decor(vm, i)?;
    let old = st(vm).acts[i].root;
    if old != 0 {
        remove_child(vm, decor, old)?;
    }
    if v(vm, view)?.parent != 0 {
        let p = v(vm, view)?.parent;
        remove_child(vm, p, view)?;
    }
    let x = v(vm, view)?;
    if x.lw == -2 {
        x.lw = -1
    }
    if x.lh == -2 {
        x.lh = -1
    }
    add_child(vm, decor, view, -1)?;
    st(vm).acts[i].root = view;
    mark_custom(vm, view)?;
    Ok(())
}
/// Flag views whose class overrides onDraw so the player gives them a canvas.
pub fn mark_custom(vm: &mut Vm, root: Ref) -> VR<()> {
    let mut q = vec![root];
    let mut n = 0;
    while let Some(r) = q.pop() {
        n += 1;
        if n > 8000 {
            break;
        }
        let custom = vm.guest_method(r, "onDraw", "(Landroid/graphics/Canvas;)V").is_some() || vm.guest_method(r, "dispatchDraw", "(Landroid/graphics/Canvas;)V").is_some();
        let kids = {
            let x = v(vm, r)?;
            if custom && !x.custom {
                x.custom = true;
                x.dirty = true;
            }
            x.children.clone()
        };
        q.extend(kids);
    }
    Ok(())
}
pub fn relayout_all(vm: &mut Vm) -> VR<()> {
    for x in st(vm).views.values_mut() {
        if x.custom {
            x.dirty = true
        }
    }
    Ok(())
}
/// The player reports each element's box after it renders: [key, x, y, w, h].
pub fn layout_report(vm: &mut Vm, list: &[[f32; 5]]) -> VR<()> {
    let mut changed = vec![];
    for e in list.iter().take(6000) {
        let r = e[0] as Ref;
        let rect = [e[1], e[2], e[3], e[4]];
        let Some(x) = st(vm).views.get_mut(&r) else { continue };
        if x.abs {
            continue;
        }
        let old = x.rect;
        x.rect = rect;
        x.mw = rect[2] as i32;
        x.mh = rect[3] as i32;
        if (old[2] - rect[2]).abs() >= 1. || (old[3] - rect[3]).abs() >= 1. {
            changed.push((r, rect, old));
        }
    }
    for (r, rect, old) in changed {
        let (w, h, ow, oh) = (rect[2] as u32, rect[3] as u32, old[2] as u32, old[3] as u32);
        if vm.guest_method(r, "onSizeChanged", "(IIII)V").is_some() {
            guard(vm, |vm| vm.vcall(r, "onSizeChanged", "(IIII)V", &[w, h, ow, oh]))?;
        }
        if vm.guest_method(r, "onLayout", "(ZIIII)V").is_some() {
            // guest view groups lay out their own children
            guard(vm, |vm| vm.vcall(r, "measure", "(II)V", &[w | 0x40000000, h | 0x40000000]))?;
            guard(vm, |vm| vm.vcall(r, "onLayout", "(ZIIII)V", &[1, 0, 0, w, h]))?;
            let kids = v(vm, r)?.children.clone();
            for k in kids {
                if let Some(x) = st(vm).views.get_mut(&k) {
                    x.abs = true
                }
            }
        }
        if let Some(x) = st(vm).views.get_mut(&r) {
            x.dirty |= x.custom
        }
    }
    // global layout listeners
    let ls: Vec<Ref> = st(vm).views.values().flat_map(|x| x.tags.iter().filter(|t| t.0 == -77).map(|t| t.1)).collect();
    for l in ls {
        guard(vm, |vm| vm.vcall(l, "onGlobalLayout", "()V", &[]))?;
    }
    for x in st(vm).views.values_mut() {
        x.tags.retain(|t| t.0 != -78)
    }
    Ok(())
}
pub fn draw_dirty(vm: &mut Vm) -> VR<()> {
    let dirty: Vec<Ref> = st(vm).views.iter().filter(|(_, x)| x.custom && x.dirty && x.surface == 0).map(|(k, _)| *k).collect();
    for r in dirty {
        if !visible_in_tree(vm, r) {
            continue;
        }
        let canvas = super::gfx::canvas_for(vm, r)?;
        if let Some(x) = st(vm).views.get_mut(&r) {
            x.dirty = false;
        }
        guard(vm, |vm| {
            if vm.guest_method(r, "draw", "(Landroid/graphics/Canvas;)V").is_some() {
                vm.vcall(r, "draw", "(Landroid/graphics/Canvas;)V", &[canvas])
            } else {
                vm.vcall(r, "onDraw", "(Landroid/graphics/Canvas;)V", &[canvas])?;
                vm.vcall(r, "dispatchDraw", "(Landroid/graphics/Canvas;)V", &[canvas])
            }
        })?;
        let ops = super::gfx::take_ops(vm, canvas);
        if let Some(x) = st(vm).views.get_mut(&r) {
            x.draws = ops;
        }
        st(vm).frame_count += 1;
    }
    Ok(())
}
fn visible_in_tree(vm: &mut Vm, r: Ref) -> bool {
    let mut cur = r;
    for _ in 0..256 {
        let Some(x) = vget(vm, cur) else { return false };
        if x.vis != 0 {
            return false;
        }
        if x.parent == 0 {
            return st(vm).acts.iter().any(|a| a.decor == cur || a.root == cur);
        }
        cur = x.parent;
    }
    false
}
pub fn invalidate(vm: &mut Vm, r: Ref) {
    let d = st(vm);
    if let Some(x) = d.views.get_mut(&r) {
        if x.custom {
            x.dirty = true;
            d.frame = true;
        }
    }
}

// ---------- events ----------
pub fn click(vm: &mut Vm, r: Ref) -> VR<()> {
    let Some(x) = vget(vm, r) else { return fatal("Unknown view") };
    if x.disabled || x.vis != 0 {
        return Ok(());
    }
    let (l, handler, kind) = (x.click, x.handler.clone(), x.kind.clone());
    if matches!(kind.as_str(), "CheckBox" | "Switch" | "ToggleButton" | "RadioButton" | "CheckedTextView") {
        let now = !(kind == "RadioButton" && v(vm, r)?.checked) && !v(vm, r)?.checked || kind == "RadioButton";
        set_checked(vm, r, now)?;
    }
    if l != 0 {
        guard(vm, |vm| vm.vcall(l, "onClick", "(Landroid/view/View;)V", &[r]))?;
    } else if !handler.is_empty() {
        let a = cur_act(vm).map(|a| a.obj).unwrap_or(0);
        guard(vm, |vm| vm.vcall(a, &handler, "(Landroid/view/View;)V", &[r]))?;
    } else if vm.guest_method(r, "performClick", "()Z").is_some() {
        guard(vm, |vm| vm.vcall(r, "performClick", "()Z", &[]))?;
    }
    Ok(())
}
pub fn long_click(vm: &mut Vm, r: Ref) -> VR<()> {
    let l = vget(vm, r).map(|x| x.long).unwrap_or(0);
    if l != 0 {
        guard(vm, |vm| vm.vcall(l, "onLongClick", "(Landroid/view/View;)Z", &[r]))?;
    }
    Ok(())
}
pub fn set_checked(vm: &mut Vm, r: Ref, on: bool) -> VR<()> {
    let (old, l, parent, kind) = {
        let x = v(vm, r)?;
        let o = x.checked;
        x.checked = on;
        (o, x.checkl, x.parent, x.kind.clone())
    };
    if kind == "RadioButton" && on {
        let sibs = vget(vm, parent).map(|p| p.children.clone()).unwrap_or_default();
        for s in sibs {
            if s != r {
                if let Some(x) = st(vm).views.get_mut(&s) {
                    if x.kind == "RadioButton" {
                        x.checked = false
                    }
                }
            }
        }
        if let Some(pl) = vget(vm, parent).map(|p| p.checkl).filter(|x| *x != 0) {
            let id = v(vm, r)?.id;
            guard(vm, |vm| vm.vcall(pl, "onCheckedChanged", "(Landroid/widget/RadioGroup;I)V", &[parent, id as u32]))?;
        }
    }
    if old != on && l != 0 {
        guard(vm, |vm| vm.vcall(l, "onCheckedChanged", "(Landroid/widget/CompoundButton;Z)V", &[r, on as u32]))?;
    }
    Ok(())
}
pub fn set_checked_event(vm: &mut Vm, r: Ref, on: bool) -> VR<()> {
    set_checked(vm, r, on)?;
    let l = vget(vm, r).map(|x| x.click).unwrap_or(0);
    if l != 0 {
        guard(vm, |vm| vm.vcall(l, "onClick", "(Landroid/view/View;)V", &[r]))?;
    }
    Ok(())
}
pub fn item_click(vm: &mut Vm, r: Ref, pos: i32, long: bool) -> VR<()> {
    let (l, sel, kind, item) = {
        let x = v(vm, r)?;
        (if long { x.iteml } else { x.itemc }, x.items_sel, x.kind.clone(), x.list_items.get(pos as usize).copied().unwrap_or(0))
    };
    if kind == "Spinner" || kind == "AppCompatSpinner" {
        v(vm, r)?.sel = pos;
        if sel != 0 {
            guard(vm, |vm| vm.vcall(sel, "onItemSelected", "(Landroid/widget/AdapterView;Landroid/view/View;IJ)V", &[r, item, pos as u32, pos as u32, 0]))?;
        }
        return Ok(());
    }
    if l != 0 {
        if long {
            guard(vm, |vm| vm.vcall(l, "onItemLongClick", "(Landroid/widget/AdapterView;Landroid/view/View;IJ)Z", &[r, item, pos as u32, pos as u32, 0]))?;
        } else {
            guard(vm, |vm| vm.vcall(l, "onItemClick", "(Landroid/widget/AdapterView;Landroid/view/View;IJ)V", &[r, item, pos as u32, pos as u32, 0]))?;
        }
    } else if item != 0 {
        click(vm, item)?;
    }
    Ok(())
}
pub fn edit(vm: &mut Vm, r: Ref, text: &str) -> VR<()> {
    if text.len() > 1 << 16 {
        return fatal("Text too long");
    }
    let (old, watchers) = {
        let x = v(vm, r)?;
        let o = std::mem::replace(&mut x.text, text.to_string());
        (o, x.watchers.clone())
    };
    if old == text {
        return Ok(());
    }
    for wt in watchers {
        let s = vm.str(&old)?;
        let n = vm.str(text)?;
        let (ol, nl) = (jlen(&old) as u32, jlen(text) as u32);
        guard(vm, |vm| vm.vcall(wt, "beforeTextChanged", "(Ljava/lang/CharSequence;III)V", &[s, 0, ol, nl]))?;
        guard(vm, |vm| vm.vcall(wt, "onTextChanged", "(Ljava/lang/CharSequence;III)V", &[n, 0, ol, nl]))?;
        let ed = super::misc::editable(vm, r)?;
        guard(vm, |vm| vm.vcall(wt, "afterTextChanged", "(Landroid/text/Editable;)V", &[ed]))?;
    }
    Ok(())
}
pub fn editor_action(vm: &mut Vm, r: Ref) -> VR<()> {
    let (l, kl) = vget(vm, r).map(|x| (x.editor, x.keyl)).unwrap_or((0, 0));
    if l != 0 {
        guard(vm, |vm| vm.vcall(l, "onEditorAction", "(Landroid/widget/TextView;ILandroid/view/KeyEvent;)Z", &[r, 6, 0]))?;
    } else if kl != 0 {
        let ev = super::misc::key_event(vm, 0, 66)?;
        guard(vm, |vm| vm.vcall(kl, "onKey", "(Landroid/view/View;ILandroid/view/KeyEvent;)Z", &[r, 66, ev]))?;
    }
    Ok(())
}
pub fn progress_event(vm: &mut Vm, r: Ref, p: i32) -> VR<()> {
    let l = {
        let x = v(vm, r)?;
        x.progress = p.clamp(0, x.max.max(0));
        x.seekl
    };
    if l != 0 {
        guard(vm, |vm| vm.vcall(l, "onStartTrackingTouch", "(Landroid/widget/SeekBar;)V", &[r]))?;
        guard(vm, |vm| vm.vcall(l, "onProgressChanged", "(Landroid/widget/SeekBar;IZ)V", &[r, p as u32, 1]))?;
        guard(vm, |vm| vm.vcall(l, "onStopTrackingTouch", "(Landroid/widget/SeekBar;)V", &[r]))?;
    }
    Ok(())
}
pub fn touch(vm: &mut Vm, r: Ref, action: i32, x: f32, y: f32, pointer: i32) -> VR<()> {
    let ev = super::misc::motion_event(vm, action, x, y, pointer)?;
    // walk from the target up to the root, as Android dispatch would
    let mut cur = r;
    for _ in 0..64 {
        if cur == 0 {
            break;
        }
        let (tl, parent) = vget(vm, cur).map(|x| (x.touch, x.parent)).unwrap_or((0, 0));
        if tl != 0 {
            let used = guard(vm, |vm| vm.vcall(tl, "onTouch", "(Landroid/view/View;Landroid/view/MotionEvent;)Z", &[cur, ev]))?.unwrap_or(0);
            if used != 0 {
                return Ok(());
            }
        }
        if vm.guest_method(cur, "dispatchTouchEvent", "(Landroid/view/MotionEvent;)Z").is_some() {
            let used = guard(vm, |vm| vm.vcall(cur, "dispatchTouchEvent", "(Landroid/view/MotionEvent;)Z", &[ev]))?.unwrap_or(0);
            if used != 0 {
                return Ok(());
            }
        } else if vm.guest_method(cur, "onTouchEvent", "(Landroid/view/MotionEvent;)Z").is_some() {
            let used = guard(vm, |vm| vm.vcall(cur, "onTouchEvent", "(Landroid/view/MotionEvent;)Z", &[ev]))?.unwrap_or(0);
            if used != 0 {
                return Ok(());
            }
        }
        // translate to parent coordinates
        if let Some(xv) = vget(vm, cur) {
            let (dx, dy) = (xv.rect[0], xv.rect[1]);
            let px = vget(vm, parent).map(|p| (p.rect[0], p.rect[1])).unwrap_or((0., 0.));
            super::misc::offset_event(vm, ev, dx - px.0, dy - px.1);
        }
        cur = parent;
    }
    if let Some(a) = cur_act(vm).map(|a| a.obj) {
        if vm.guest_method(a, "dispatchTouchEvent", "(Landroid/view/MotionEvent;)Z").is_some() {
            guard(vm, |vm| vm.vcall(a, "dispatchTouchEvent", "(Landroid/view/MotionEvent;)Z", &[ev]))?;
        } else {
            guard(vm, |vm| vm.vcall(a, "onTouchEvent", "(Landroid/view/MotionEvent;)Z", &[ev]))?;
        }
    }
    Ok(())
}
pub fn key(vm: &mut Vm, code: i32, down: bool) -> VR<()> {
    {
        let d = st(vm);
        if down {
            if !d.keys_down.contains(&code) {
                d.keys_down.push(code)
            }
        } else {
            d.keys_down.retain(|k| *k != code)
        }
    }
    if code == 4 && down {
        return back(vm);
    }
    let ev = super::misc::key_event(vm, if down { 0 } else { 1 }, code)?;
    let Some(a) = cur_act(vm).map(|a| a.obj) else { return Ok(()) };
    if vm.guest_method(a, "dispatchKeyEvent", "(Landroid/view/KeyEvent;)Z").is_some() {
        guard(vm, |vm| vm.vcall(a, "dispatchKeyEvent", "(Landroid/view/KeyEvent;)Z", &[ev]))?;
        return Ok(());
    }
    let (m, d) = if down { ("onKeyDown", "(ILandroid/view/KeyEvent;)Z") } else { ("onKeyUp", "(ILandroid/view/KeyEvent;)Z") };
    // focused or custom views first
    let mut targets: Vec<Ref> = vec![];
    let f = st(vm).focused;
    if f != 0 {
        targets.push(f)
    }
    let root = cur_act(vm).map(|a| a.root).unwrap_or(0);
    let mut q = vec![root];
    while let Some(r) = q.pop() {
        if targets.len() > 64 {
            break;
        }
        if let Some(x) = vget(vm, r) {
            if x.custom || x.keyl != 0 {
                targets.push(r)
            }
            q.extend(x.children.iter().copied())
        }
    }
    for t in targets {
        let kl = vget(vm, t).map(|x| x.keyl).unwrap_or(0);
        if kl != 0 && guard(vm, |vm| vm.vcall(kl, "onKey", "(Landroid/view/View;ILandroid/view/KeyEvent;)Z", &[t, code as u32, ev]))?.unwrap_or(0) != 0 {
            return Ok(());
        }
        if vm.guest_method(t, m, d).is_some() && guard(vm, |vm| vm.vcall(t, m, d, &[code as u32, ev]))?.unwrap_or(0) != 0 {
            return Ok(());
        }
    }
    guard(vm, |vm| vm.vcall(a, m, d, &[code as u32, ev]))?;
    Ok(())
}
pub fn back(vm: &mut Vm) -> VR<()> {
    if !st(vm).dialogs.is_empty() {
        return dialog_cancel(vm);
    }
    let Some(a) = cur_act(vm).map(|a| a.obj) else { return Ok(()) };
    let ev = super::misc::key_event(vm, 0, 4)?;
    if vm.guest_method(a, "onKeyDown", "(ILandroid/view/KeyEvent;)Z").is_some() && guard(vm, |vm| vm.vcall(a, "onKeyDown", "(ILandroid/view/KeyEvent;)Z", &[4, ev]))?.unwrap_or(0) != 0 {
        return Ok(());
    }
    guard(vm, |vm| vm.vcall(a, "onBackPressed", "()V", &[]))?;
    Ok(())
}
pub fn sensors(vm: &mut Vm) -> VR<()> {
    let list = st(vm).sensors.clone();
    if list.is_empty() {
        return Ok(());
    }
    let t = st(vm).tilt;
    // keyboard arrows act as a tilt when the player sends none
    let keys = st(vm).keys_down.clone();
    let mut v3 = t;
    if t == [0.; 3] {
        for k in keys {
            match k {
                19 => v3[1] -= 4.,
                20 => v3[1] += 4.,
                21 => v3[0] += 4.,
                22 => v3[0] -= 4.,
                _ => (),
            }
        }
        v3[2] = 9.81;
    }
    for (l, kind) in list {
        let ev = super::misc::sensor_event(vm, kind, v3)?;
        guard(vm, |vm| vm.vcall(l, "onSensorChanged", "(Landroid/hardware/SensorEvent;)V", &[ev]))?;
    }
    st(vm).frame = true;
    Ok(())
}

// ---------- menus and dialogs ----------
pub fn build_menu(vm: &mut Vm, act: Ref) -> VR<()> {
    let menu = vm.new_host("Landroid/view/Menu;", Box::new(Menu { items: vec![] }))?;
    let shown = guard(vm, |vm| vm.vcall(act, "onCreateOptionsMenu", "(Landroid/view/Menu;)Z", &[menu]))?.unwrap_or(0);
    guard(vm, |vm| vm.vcall(act, "onPrepareOptionsMenu", "(Landroid/view/Menu;)Z", &[menu]))?;
    let n = vm.host::<Menu>(menu).map(|m| m.items.len()).unwrap_or(0);
    if let Some(i) = act_of(vm, act) {
        st(vm).acts[i].menu = if shown != 0 && n > 0 { menu } else { 0 };
    }
    Ok(())
}
pub fn menu_json(vm: &mut Vm, menu: Ref) -> serde_json::Value {
    let items = vm.host::<Menu>(menu).map(|m| m.items.clone()).unwrap_or_default();
    let mut out = vec![];
    for (i, it) in items.into_iter().enumerate() {
        if vm.xget(it, "hidden") != 0 {
            continue;
        }
        let t = vm.st(vm.xget(it, "title") as Ref);
        out.push(serde_json::json!([i, t, vm.xget(it, "checkable") != 0, vm.xget(it, "checked") != 0]));
    }
    serde_json::Value::Array(out)
}
pub fn menu_item(vm: &mut Vm, idx: i32) -> VR<()> {
    let Some(a) = cur_act(vm).map(|a| (a.obj, a.menu)) else { return Ok(()) };
    let item = vm.host::<Menu>(a.1).and_then(|m| m.items.get(idx as usize).copied()).unwrap_or(0);
    if item == 0 {
        return Ok(());
    }
    if vm.xget(item, "checkable") != 0 {
        let c = vm.xget(item, "checked");
        vm.xset(item, "checked", (c == 0) as u64);
    }
    let l = vm.xget(item, "listener") as Ref;
    if l != 0 {
        guard(vm, |vm| vm.vcall(l, "onMenuItemClick", "(Landroid/view/MenuItem;)Z", &[item]))?;
    } else {
        guard(vm, |vm| vm.vcall(a.0, "onOptionsItemSelected", "(Landroid/view/MenuItem;)Z", &[item]))?;
    }
    Ok(())
}
/// AlertDialog.getButton: a Button standing for one of the dialog's buttons. A click listener set on it
/// replaces the default handling, and the dialog then stays open, as on Android.
pub fn dialog_button_view(vm: &mut Vm, obj: Ref, which: i32) -> VR<Ref> {
    let key = match which { -1 => "posbtn", -2 => "negbtn", -3 => "neubtn", _ => return Ok(0) };
    let b = vm.xget(obj, key) as Ref;
    if b != 0 {
        return Ok(b);
    }
    let b = new_view(vm, "Landroid/widget/Button;", vec![])?;
    let t = vm.xget(obj, &format!("{}t", &key[..3])) as Ref;
    if t != 0 {
        let s = text_arg(vm, t)?;
        v(vm, b)?.text = s;
    }
    vm.xset(obj, key, b as u64);
    Ok(b)
}
pub fn dialog_button(vm: &mut Vm, di: i32, which: i32) -> VR<()> {
    let Some(dl) = st(vm).dialogs.get(di as usize) else { return Ok(()) };
    let (obj, l, view) = (dl.obj, dl.buttons.get(which as usize).map(|b| b.1).unwrap_or(0), dl.view);
    let _ = view;
    let code = [-1i32, -2, -3][which.clamp(0, 2) as usize];
    let btn = vm.xget(obj, ["posbtn", "negbtn", "neubtn"][which.clamp(0, 2) as usize]) as Ref;
    let bl = if btn != 0 { vget(vm, btn).map(|x| x.click).unwrap_or(0) } else { 0 };
    if bl != 0 {
        guard(vm, |vm| vm.vcall(bl, "onClick", "(Landroid/view/View;)V", &[btn]))?;
        return Ok(());
    }
    st(vm).dialogs.remove(di as usize);
    if l != 0 {
        guard(vm, |vm| vm.vcall(l, "onClick", "(Landroid/content/DialogInterface;I)V", &[obj, code as u32]))?;
    }
    dismissed(vm, obj)
}
pub fn dialog_item(vm: &mut Vm, di: i32, item: i32) -> VR<()> {
    let Some(dl) = st(vm).dialogs.get_mut(di as usize) else { return Ok(()) };
    let (obj, l, multi, single) = (dl.obj, dl.items_l, !dl.checked.is_empty(), dl.single >= -1 && dl.single != -2);
    if multi {
        let c = dl.checked.get(item as usize).copied().unwrap_or(false);
        if let Some(x) = dl.checked.get_mut(item as usize) {
            *x = !c
        }
        if l != 0 {
            guard(vm, |vm| vm.vcall(l, "onClick", "(Landroid/content/DialogInterface;IZ)V", &[obj, item as u32, (!c) as u32]))?;
        }
        return Ok(());
    }
    if single {
        dl.single = item;
    } else {
        st(vm).dialogs.remove(di as usize);
    }
    if l != 0 {
        guard(vm, |vm| vm.vcall(l, "onClick", "(Landroid/content/DialogInterface;I)V", &[obj, item as u32]))?;
    }
    if !single {
        dismissed(vm, obj)?;
    }
    Ok(())
}
pub fn dialog_cancel(vm: &mut Vm) -> VR<()> {
    let Some(dl) = st(vm).dialogs.last() else { return Ok(()) };
    if !dl.cancelable {
        return Ok(());
    }
    let (obj, cancel) = (dl.obj, dl.cancel);
    st(vm).dialogs.pop();
    if cancel != 0 {
        guard(vm, |vm| vm.vcall(cancel, "onCancel", "(Landroid/content/DialogInterface;)V", &[obj]))?;
    }
    dismissed(vm, obj)
}
fn dismissed(vm: &mut Vm, obj: Ref) -> VR<()> {
    let l = vm.xget(obj, "dismissl") as Ref;
    if l != 0 {
        guard(vm, |vm| vm.vcall(l, "onDismiss", "(Landroid/content/DialogInterface;)V", &[obj]))?;
    }
    Ok(())
}
pub fn show_dialog(vm: &mut Vm, obj: Ref) -> VR<()> {
    if st(vm).dialogs.iter().any(|d| d.obj == obj) {
        return Ok(());
    }
    let g = |vm: &mut Vm, k: &str| vm.xget(obj, k) as Ref;
    let title = { let r = g(vm, "title"); text_arg(vm, r)? };
    let msg = { let r = g(vm, "msg"); text_arg(vm, r)? };
    let mut buttons: [(String, Ref); 3] = Default::default();
    for (i, k) in ["pos", "neg", "neu"].iter().enumerate() {
        let t = g(vm, &format!("{k}t"));
        if t != 0 {
            buttons[i] = (text_arg(vm, t)?, g(vm, &format!("{k}l")));
        }
    }
    let items_r = g(vm, "items");
    let mut items = vec![];
    if items_r != 0 {
        let list = match vm.arr(items_r) {
            Ok(Arr::Ref(v)) => v.clone(),
            _ => super::jlib::items(vm, items_r).unwrap_or_default(),
        };
        for x in list {
            items.push(text_arg(vm, x)?)
        }
    }
    let ck = g(vm, "checked");
    let checked = if ck != 0 { match vm.arr(ck)? { Arr::I8(v) => v.iter().map(|x| *x != 0).collect(), _ => vec![] } } else if vm.xget(obj, "multi") != 0 { vec![false; items.len()] } else { vec![] };
    let single = if vm.xget(obj, "single") != 0 { vm.xget(obj, "singlesel") as i32 } else { -2 };
    let view = g(vm, "view");
    if view != 0 {
        mark_custom(vm, view)?;
    }
    let d = super::droid::Dialog {
        obj,
        title,
        msg,
        buttons,
        items,
        items_l: g(vm, "itemsl"),
        view,
        checked,
        single,
        cancel: g(vm, "cancell"),
        dismiss: g(vm, "dismissl"),
        cancelable: vm.xget(obj, "nocancel") == 0,
    };
    if view != 0 {
        // let the dialog's view tree render: attach under a detached holder
        v(vm, view)?;
    }
    st(vm).dialogs.push(d);
    Ok(())
}
pub fn dismiss_dialog(vm: &mut Vm, obj: Ref) -> VR<()> {
    let before = st(vm).dialogs.len();
    st(vm).dialogs.retain(|d| d.obj != obj);
    if st(vm).dialogs.len() != before {
        dismissed(vm, obj)?;
    }
    Ok(())
}

// ---------- adapters ----------
pub fn adapter_refresh(vm: &mut Vm, view: Ref) -> VR<()> {
    let ad = v(vm, view)?.adapter;
    if ad == 0 {
        v(vm, view)?.list_items.clear();
        return Ok(());
    }
    let n = vm.vcall(ad, "getCount", "()I", &[])? as i32;
    let n = n.clamp(0, 400);
    let kind = v(vm, view)?.kind.clone();
    let old = std::mem::take(&mut v(vm, view)?.list_items);
    let mut items = vec![];
    if kind == "Spinner" {
        let mut labels = vec![];
        for i in 0..n {
            let it = vm.vcall(ad, "getItem", "(I)Ljava/lang/Object;", &[i as u32])? as Ref;
            labels.push(text_arg(vm, it)?);
        }
        let x = v(vm, view)?;
        x.entries = labels;
        if x.sel >= n {
            x.sel = 0
        }
        return Ok(());
    }
    for i in 0..n {
        let convert = old.get(i as usize).copied().unwrap_or(0);
        let _ = convert;
        let item = vm.vcall(ad, "getView", "(ILandroid/view/View;Landroid/view/ViewGroup;)Landroid/view/View;", &[i as u32, 0, view])? as Ref;
        if item != 0 {
            v(vm, item)?;
            mark_custom(vm, item)?;
            items.push(item);
        }
    }
    for o in old {
        if !items.contains(&o) {
            if let Some(x) = st(vm).views.get_mut(&o) {
                x.parent = 0
            }
        }
    }
    for it in &items {
        if let Some(x) = st(vm).views.get_mut(it) {
            x.parent = view
        }
    }
    v(vm, view)?.list_items = items;
    Ok(())
}
pub fn adapter_changed(vm: &mut Vm, ad: Ref) -> VR<()> {
    let views: Vec<Ref> = st(vm).views.iter().filter(|(_, x)| x.adapter == ad).map(|(k, _)| *k).collect();
    for r in views {
        adapter_refresh(vm, r)?;
    }
    Ok(())
}
pub fn anim_step(vm: &mut Vm, a: Ref) -> VR<()> {
    super::misc::anim_step(vm, a)
}

fn view_of_ctx(vm: &mut Vm, r: Ref) -> Ref {
    if act_of(vm, r).is_some() {
        decor_of(vm, r).unwrap_or(0)
    } else {
        r
    }
}
pub fn kind_is(vm: &mut Vm, r: Ref, k: &str) -> bool {
    vget(vm, r).is_some_and(|x| x.kind == k)
}
fn measure_default(vm: &mut Vm, r: Ref, ws: u32, hs: u32) -> (i32, i32) {
    let x = v(vm, r).ok().cloned().unwrap_or_default();
    let resolve = |spec: u32, want: i32| -> i32 {
        let size = (spec & 0x3fffffff) as i32;
        match spec >> 30 {
            1 => size,
            2 => want.min(size),
            _ => want,
        }
    };
    let chars = x.text.chars().count() as f32;
    let tw = (chars * x.size * 0.55) as i32 + x.pad[0] + x.pad[2];
    let th = (x.size * 1.3) as i32 * x.text.lines().count().max(1) as i32 + x.pad[1] + x.pad[3];
    let (mut ww, mut wh) = match x.kind.as_str() {
        "TextView" | "Button" | "EditText" | "CheckBox" | "RadioButton" | "Switch" | "ToggleButton" => (tw + if x.kind == "Button" { 32 } else { 0 }, th.max(if x.kind == "Button" || x.kind == "EditText" { 48 } else { 0 })),
        "ImageView" | "ImageButton" => (48, 48),
        "ProgressBar" | "SeekBar" => (200, 24),
        _ => {
            let mut sw = 0;
            let mut sh = 0;
            for c in x.children.clone() {
                let (cw, ch) = measure_default(vm, c, ws, hs);
                if x.row {
                    sw += cw;
                    sh = sh.max(ch)
                } else {
                    sh += ch;
                    sw = sw.max(cw)
                }
            }
            (sw + x.pad[0] + x.pad[2], sh + x.pad[1] + x.pad[3])
        }
    };
    if x.lw >= 0 {
        ww = x.lw
    }
    if x.lh >= 0 {
        wh = x.lh
    }
    let (fw, fh) = (resolve(ws, if x.lw == -1 { (ws & 0x3fffffff) as i32 } else { ww }), resolve(hs, if x.lh == -1 { (hs & 0x3fffffff) as i32 } else { wh }));
    (fw, fh)
}

pub fn register(vm: &mut Vm) {
    vm.reg("Landroid/util/AttributeSet;", &[
        ("getAttributeValue(Ljava/lang/String;Ljava/lang/String;)", h!(vm, a, { let n = sarg(vm, a[2])?; let val = vm.host::<AttrSet>(a[0]).and_then(|s| s.attrs.iter().find(|x| x.0 == *n).map(|x| x.1.clone())); match val { Some(s) => vm.str(&s)? as u64, None => 0 } })),
        ("getAttributeValue(I)", h!(vm, a, { let val = vm.host::<AttrSet>(a[0]).and_then(|s| s.attrs.get(a[1] as usize).map(|x| x.1.clone())); match val { Some(s) => vm.str(&s)? as u64, None => 0 } })),
        ("getAttributeName", h!(vm, a, { let val = vm.host::<AttrSet>(a[0]).and_then(|s| s.attrs.get(a[1] as usize).map(|x| x.0.clone())); match val { Some(s) => vm.str(&s)? as u64, None => 0 } })),
        ("getAttributeCount", h!(vm, a, vm.host::<AttrSet>(a[0]).map_or(0, |s| s.attrs.len() as u64))),
        ("getAttributeIntValue", h!(vm, a, { let n = sarg(vm, a[2])?; vm.host::<AttrSet>(a[0]).and_then(|s| s.attrs.iter().find(|x| x.0 == *n).and_then(|x| x.1.parse::<i64>().ok())).map_or(a[3] as u64, |v| v as i32 as u32 as u64) })),
        ("getAttributeBooleanValue", h!(vm, a, { let n = sarg(vm, a[2])?; vm.host::<AttrSet>(a[0]).and_then(|s| s.attrs.iter().find(|x| x.0 == *n).map(|x| x.1 == "true")).map_or(a[3] as u64, |v| v as u64) })),
        ("getAttributeFloatValue", h!(vm, a, { let n = sarg(vm, a[2])?; vm.host::<AttrSet>(a[0]).and_then(|s| s.attrs.iter().find(|x| x.0 == *n).and_then(|x| x.1.parse::<f32>().ok())).map_or(a[3] as u64, |v| v.to_bits() as u64) })),
        ("getAttributeResourceValue", h!(vm, a, { let n = sarg(vm, a[2])?; vm.host::<AttrSet>(a[0]).and_then(|s| s.attrs.iter().find(|x| x.0 == *n).and_then(|x| x.1.strip_prefix('@').and_then(|v| v.parse::<u32>().ok()))).map_or(a[3] as u64, |v| v as u64) })),
        ("getIdAttribute", h!(vm, a, 0)),
        ("getStyleAttribute", h!(vm, a, 0)),
    ]);
    vm.reg("Landroid/content/res/TypedArray;", &[
        ("getString", h!(vm, a, { let s = vm.host::<Typed>(a[0]).and_then(|t| t.vals.get(a[1] as usize).cloned().flatten()); match s { Some(s) => { let s = resources_resolve(vm, &s); vm.str(&s)? as u64 } None => 0 } })),
        ("getText", h!(vm, a, { let s = vm.host::<Typed>(a[0]).and_then(|t| t.vals.get(a[1] as usize).cloned().flatten()); match s { Some(s) => { let s = resources_resolve(vm, &s); vm.str(&s)? as u64 } None => 0 } })),
        ("getInt", h!(vm, a, typed(vm, a[0], a[1]).and_then(|s| s.parse::<i64>().ok()).map_or(a[2] as u64, |v| v as u32 as u64))),
        ("getInteger", h!(vm, a, typed(vm, a[0], a[1]).and_then(|s| s.parse::<i64>().ok()).map_or(a[2] as u64, |v| v as u32 as u64))),
        ("getBoolean", h!(vm, a, typed(vm, a[0], a[1]).map_or(a[2] as u64, |s| (s == "true") as u64))),
        ("getFloat", h!(vm, a, typed(vm, a[0], a[1]).and_then(|s| s.parse::<f32>().ok()).map_or(a[2] as u64, |v| v.to_bits() as u64))),
        ("getDimension", h!(vm, a, typed(vm, a[0], a[1]).and_then(|s| s.parse::<f32>().ok()).map_or(a[2] as u64, |v| v.to_bits() as u64))),
        ("getDimensionPixelSize", h!(vm, a, typed(vm, a[0], a[1]).and_then(|s| s.parse::<f32>().ok()).map_or(a[2] as u64, |v| v as i32 as u32 as u64))),
        ("getDimensionPixelOffset", h!(vm, a, typed(vm, a[0], a[1]).and_then(|s| s.parse::<f32>().ok()).map_or(a[2] as u64, |v| v as i32 as u32 as u64))),
        ("getLayoutDimension", h!(vm, a, typed(vm, a[0], a[1]).map_or(a[2] as u64, |s| dim(&s) as u32 as u64))),
        ("getColor", h!(vm, a, typed(vm, a[0], a[1]).and_then(|s| parse_color(&s)).map_or(a[2] as u64, |v| v as u64))),
        ("getResourceId", h!(vm, a, vm.host::<Typed>(a[0]).and_then(|t| t.vals.get(a[1] as usize).cloned().flatten()).and_then(|s| s.strip_prefix('@').and_then(|x| x.parse::<u32>().ok())).filter(|v| *v != 0).map_or(a[2] as u64, |v| v as u64))),
        ("getDrawable", h!(vm, a, { let s = vm.host::<Typed>(a[0]).and_then(|t| t.vals.get(a[1] as usize).cloned().flatten()).and_then(|s| s.strip_prefix('@').and_then(|x| x.parse::<u32>().ok())); match s { Some(id) => super::gfx::drawable(vm, id)? as u64, None => 0 } })),
        ("getColorStateList", h!(vm, a, 0)),
        ("hasValue", h!(vm, a, vm.host::<Typed>(a[0]).is_some_and(|t| t.vals.get(a[1] as usize).is_some_and(|v| v.is_some())) as u64)),
        ("length", h!(vm, a, vm.host::<Typed>(a[0]).map_or(0, |t| t.vals.len() as u64))),
        ("getIndexCount", h!(vm, a, vm.host::<Typed>(a[0]).map_or(0, |t| t.vals.iter().filter(|x| x.is_some()).count() as u64))),
        ("getIndex", h!(vm, a, vm.host::<Typed>(a[0]).and_then(|t| t.vals.iter().enumerate().filter(|x| x.1.is_some()).nth(a[1] as usize).map(|x| x.0 as u64)).unwrap_or(0))),
        ("recycle", h!(vm, a, 0)),
        ("getType", h!(vm, a, 3)),
        ("peekValue", h!(vm, a, 0)),
    ]);
    vm.reg("Landroid/view/LayoutInflater;", &[
        ("from", h!(vm, a, vm.alloc("Landroid/view/LayoutInflater;")? as u64)),
        ("inflate(ILandroid/view/ViewGroup;)", h!(vm, a, inflate(vm, a[1], a[2], a[2] != 0)? as u64)),
        ("inflate(ILandroid/view/ViewGroup;Z)", h!(vm, a, inflate(vm, a[1], a[2], a[3] != 0)? as u64)),
        ("cloneInContext", h!(vm, a, a[0] as u64)),
        ("setFactory", h!(vm, a, 0)),
        ("setFactory2", h!(vm, a, 0)),
        ("getFactory", h!(vm, a, 0)),
        ("getContext", h!(vm, a, cur_act(vm).map(|a| a.obj).unwrap_or(0) as u64)),
    ]);
    let view_fns: Vec<(&str, super::vm::HostFn)> = vec![
        ("<init>", h!(vm, a, {
            v(vm, a[0])?;
            default_style(vm, a[0]);
            for &x in &a[1..] { if let Some(at) = vm.host::<AttrSet>(x).map(|s| s.attrs.clone()) { apply_attrs(vm, a[0], &at)?; } }
            if vm.guest_method(a[0], "onDraw", "(Landroid/graphics/Canvas;)V").is_some() { let x = v(vm, a[0])?; x.custom = true; x.dirty = true; }
            0
        })),
        ("findViewById", h!(vm, a, { let root = view_of_ctx(vm, a[0]); find_view(vm, root, a[1] as i32) as u64 })),
        ("requireViewById", h!(vm, a, { let root = view_of_ctx(vm, a[0]); find_view(vm, root, a[1] as i32) as u64 })),
        ("findViewWithTag", h!(vm, a, { let root = a[0]; let mut q = vec![root]; let mut out = 0; while let Some(r) = q.pop() { let Some(x) = vget(vm, r) else { continue }; let t = x.tag; let kids = x.children.clone(); if t != 0 && equals(vm, t, a[1])? { out = r; break } q.extend(kids); } out as u64 })),
        ("setOnClickListener", h!(vm, a, { v(vm, a[0])?.click = a[1]; 0 })),
        ("setOnLongClickListener", h!(vm, a, { v(vm, a[0])?.long = a[1]; 0 })),
        ("setOnTouchListener", h!(vm, a, { v(vm, a[0])?.touch = a[1]; 0 })),
        ("setOnKeyListener", h!(vm, a, { v(vm, a[0])?.keyl = a[1]; 0 })),
        ("setOnFocusChangeListener", h!(vm, a, 0)),
        ("setOnGenericMotionListener", h!(vm, a, 0)),
        ("performClick", h!(vm, a, { let l = v(vm, a[0])?.click; if l != 0 { vm.vcall(l, "onClick", "(Landroid/view/View;)V", &[a[0]])?; 1 } else { 0 } })),
        ("callOnClick", h!(vm, a, { let l = v(vm, a[0])?.click; if l != 0 { vm.vcall(l, "onClick", "(Landroid/view/View;)V", &[a[0]])?; 1 } else { 0 } })),
        ("performLongClick", h!(vm, a, { let l = v(vm, a[0])?.long; if l != 0 { vm.vcall(l, "onLongClick", "(Landroid/view/View;)Z", &[a[0]])? } else { 0 } })),
        ("setVisibility", h!(vm, a, { v(vm, a[0])?.vis = a[1] as u8; 0 })),
        ("getVisibility", h!(vm, a, v(vm, a[0])?.vis as u64)),
        ("isShown", h!(vm, a, (v(vm, a[0])?.vis == 0) as u64)),
        ("setEnabled", h!(vm, a, { v(vm, a[0])?.disabled = a[1] == 0; 0 })),
        ("isEnabled", h!(vm, a, (!v(vm, a[0])?.disabled) as u64)),
        ("setClickable", h!(vm, a, 0)),
        ("setLongClickable", h!(vm, a, 0)),
        ("isClickable", h!(vm, a, 1)),
        ("setFocusable", h!(vm, a, 0)),
        ("setFocusableInTouchMode", h!(vm, a, 0)),
        ("requestFocus", h!(vm, a, { st(vm).focused = a[0]; v(vm, a[0])?.focus = true; 1 })),
        ("clearFocus", h!(vm, a, { if st(vm).focused == a[0] { st(vm).focused = 0 } 0 })),
        ("hasFocus", h!(vm, a, (st(vm).focused == a[0]) as u64)),
        ("isFocused", h!(vm, a, (st(vm).focused == a[0]) as u64)),
        ("setId", h!(vm, a, { v(vm, a[0])?.id = a[1] as i32; 0 })),
        ("getId", h!(vm, a, v(vm, a[0])?.id as u32 as u64)),
        ("setTag(Ljava/lang/Object;)", h!(vm, a, { v(vm, a[0])?.tag = a[1]; 0 })),
        ("getTag()", h!(vm, a, v(vm, a[0])?.tag as u64)),
        ("setTag(ILjava/lang/Object;)", h!(vm, a, { let x = v(vm, a[0])?; x.tags.retain(|t| t.0 != a[1] as i32); x.tags.push((a[1] as i32, a[2])); 0 })),
        ("getTag(I)", h!(vm, a, v(vm, a[0])?.tags.iter().find(|t| t.0 == a[1] as i32).map_or(0, |t| t.1 as u64))),
        ("setBackgroundColor", h!(vm, a, { let x = v(vm, a[0])?; x.bg = Some(a[1]); x.bgimg = None; 0 })),
        ("setBackgroundResource", h!(vm, a, { let val = res_value(vm, a[1]).unwrap_or_default(); let (c, i, r) = drawable_css(vm, &val); let x = v(vm, a[0])?; x.bg = c; x.bgimg = i; x.radius = r; 0 })),
        ("setBackground", h!(vm, a, { super::gfx::apply_drawable_bg(vm, a[0], a[1])?; 0 })),
        ("setBackgroundDrawable", h!(vm, a, { super::gfx::apply_drawable_bg(vm, a[0], a[1])?; 0 })),
        ("getBackground", h!(vm, a, { let c = v(vm, a[0])?.bg; let d = vm.alloc("Landroid/graphics/drawable/ColorDrawable;")?; vm.xset(d, "color", c.unwrap_or(0) as u64); d as u64 })),
        ("setBackgroundTintList", h!(vm, a, 0)),
        ("setAlpha", h!(vm, a, { v(vm, a[0])?.alpha = f(a, 1).clamp(0., 1.); 0 })),
        ("getAlpha", h!(vm, a, v(vm, a[0])?.alpha.to_bits() as u64)),
        ("setTranslationX", h!(vm, a, { v(vm, a[0])?.tx = f(a, 1); 0 })),
        ("setTranslationY", h!(vm, a, { v(vm, a[0])?.ty = f(a, 1); 0 })),
        ("getTranslationX", h!(vm, a, v(vm, a[0])?.tx.to_bits() as u64)),
        ("getTranslationY", h!(vm, a, v(vm, a[0])?.ty.to_bits() as u64)),
        ("setX", h!(vm, a, { let x = v(vm, a[0])?; x.tx = f(a, 1) - x.rect[0]; 0 })),
        ("setY", h!(vm, a, { let x = v(vm, a[0])?; x.ty = f(a, 1) - x.rect[1]; 0 })),
        ("getX", h!(vm, a, { let x = v(vm, a[0])?; (x.rect[0] + x.tx).to_bits() as u64 })),
        ("getY", h!(vm, a, { let x = v(vm, a[0])?; (x.rect[1] + x.ty).to_bits() as u64 })),
        ("setRotation", h!(vm, a, { v(vm, a[0])?.rot = f(a, 1); 0 })),
        ("getRotation", h!(vm, a, v(vm, a[0])?.rot.to_bits() as u64)),
        ("setScaleX", h!(vm, a, { v(vm, a[0])?.scale[0] = f(a, 1); 0 })),
        ("setScaleY", h!(vm, a, { v(vm, a[0])?.scale[1] = f(a, 1); 0 })),
        ("getScaleX", h!(vm, a, v(vm, a[0])?.scale[0].to_bits() as u64)),
        ("getScaleY", h!(vm, a, v(vm, a[0])?.scale[1].to_bits() as u64)),
        ("setElevation", h!(vm, a, { v(vm, a[0])?.elevation = f(a, 1); 0 })),
        ("setPadding", h!(vm, a, { v(vm, a[0])?.pad = [a[1] as i32, a[2] as i32, a[3] as i32, a[4] as i32]; 0 })),
        ("setPaddingRelative", h!(vm, a, { v(vm, a[0])?.pad = [a[1] as i32, a[2] as i32, a[3] as i32, a[4] as i32]; 0 })),
        ("getPaddingLeft", h!(vm, a, v(vm, a[0])?.pad[0] as u64)),
        ("getPaddingTop", h!(vm, a, v(vm, a[0])?.pad[1] as u64)),
        ("getPaddingRight", h!(vm, a, v(vm, a[0])?.pad[2] as u64)),
        ("getPaddingBottom", h!(vm, a, v(vm, a[0])?.pad[3] as u64)),
        ("getPaddingStart", h!(vm, a, v(vm, a[0])?.pad[0] as u64)),
        ("getPaddingEnd", h!(vm, a, v(vm, a[0])?.pad[2] as u64)),
        ("getWidth", h!(vm, a, { let x = v(vm, a[0])?; (if x.rect[2] > 0. { x.rect[2] as i32 } else { x.mw }) as u32 as u64 })),
        ("getHeight", h!(vm, a, { let x = v(vm, a[0])?; (if x.rect[3] > 0. { x.rect[3] as i32 } else { x.mh }) as u32 as u64 })),
        ("getMeasuredWidth", h!(vm, a, { let x = v(vm, a[0])?; (if x.mw > 0 { x.mw } else { x.rect[2] as i32 }) as u32 as u64 })),
        ("getMeasuredHeight", h!(vm, a, { let x = v(vm, a[0])?; (if x.mh > 0 { x.mh } else { x.rect[3] as i32 }) as u32 as u64 })),
        ("getMeasuredWidthAndState", h!(vm, a, v(vm, a[0])?.mw as u32 as u64)),
        ("getMeasuredHeightAndState", h!(vm, a, v(vm, a[0])?.mh as u32 as u64)),
        ("getMeasuredState", h!(vm, a, 0)),
        ("getLeft", h!(vm, a, v(vm, a[0])?.rect[0] as i32 as u32 as u64)),
        ("getTop", h!(vm, a, v(vm, a[0])?.rect[1] as i32 as u32 as u64)),
        ("getRight", h!(vm, a, { let x = v(vm, a[0])?; (x.rect[0] + x.rect[2]) as i32 as u32 as u64 })),
        ("getBottom", h!(vm, a, { let x = v(vm, a[0])?; (x.rect[1] + x.rect[3]) as i32 as u32 as u64 })),
        ("getLocationOnScreen", h!(vm, a, { let (x0, y0) = { let x = v(vm, a[0])?; (x.rect[0], x.rect[1]) }; let arr = vm.arr_mut(a[1])?; arr.set(0, x0 as i32 as u32 as u64); arr.set(1, y0 as i32 as u32 as u64); 0 })),
        ("getLocationInWindow", h!(vm, a, { let (x0, y0) = { let x = v(vm, a[0])?; (x.rect[0], x.rect[1]) }; let arr = vm.arr_mut(a[1])?; arr.set(0, x0 as i32 as u32 as u64); arr.set(1, y0 as i32 as u32 as u64); 0 })),
        ("getGlobalVisibleRect", h!(vm, a, 1)),
        ("getHitRect", h!(vm, a, 0)),
        ("getDrawingRect", h!(vm, a, { let (w0, h0) = { let x = v(vm, a[0])?; (x.rect[2], x.rect[3]) }; super::gfx::set_rect(vm, a[1], 0., 0., w0, h0); 0 })),
        ("measure", h!(vm, a, {
            if vm.guest_method(a[0], "onMeasure", "(II)V").is_some() { vm.vcall(a[0], "onMeasure", "(II)V", &[a[1], a[2]])?; }
            else { let (mw, mh) = measure_default(vm, a[0], a[1], a[2]); let x = v(vm, a[0])?; x.mw = mw; x.mh = mh; }
            0
        })),
        ("onMeasure", h!(vm, a, { let (mw, mh) = measure_default(vm, a[0], a[1], a[2]); let x = v(vm, a[0])?; x.mw = mw; x.mh = mh; 0 })),
        ("setMeasuredDimension", h!(vm, a, { let x = v(vm, a[0])?; x.mw = a[1] as i32 & 0xffffff; x.mh = a[2] as i32 & 0xffffff; 0 })),
        ("layout", h!(vm, a, {
            let (l, t, r, b) = (a[1] as i32 as f32, a[2] as i32 as f32, a[3] as i32 as f32, a[4] as i32 as f32);
            let old = v(vm, a[0])?.rect;
            v(vm, a[0])?.rect = [l, t, r - l, b - t];
            let changed = old[2] != r - l || old[3] != b - t;
            if changed && vm.guest_method(a[0], "onSizeChanged", "(IIII)V").is_some() { vm.vcall(a[0], "onSizeChanged", "(IIII)V", &[(r - l) as u32, (b - t) as u32, old[2] as u32, old[3] as u32])?; }
            if vm.guest_method(a[0], "onLayout", "(ZIIII)V").is_some() { vm.vcall(a[0], "onLayout", "(ZIIII)V", &[changed as u32, a[1], a[2], a[3], a[4]])?; let kids = v(vm, a[0])?.children.clone(); for k in kids { if let Some(x) = st(vm).views.get_mut(&k) { x.abs = true } } }
            invalidate(vm, a[0]);
            0
        })),
        ("onLayout", h!(vm, a, 0)),
        ("onSizeChanged", h!(vm, a, 0)),
        ("onDraw", h!(vm, a, 0)),
        ("dispatchDraw", h!(vm, a, 0)),
        ("draw", h!(vm, a, {
            // drawing a view into a canvas: ask custom views to paint there
            if vm.guest_method(a[0], "onDraw", "(Landroid/graphics/Canvas;)V").is_some() { vm.vcall(a[0], "onDraw", "(Landroid/graphics/Canvas;)V", &[a[1]])?; }
            0
        })),
        ("onFinishInflate", h!(vm, a, 0)),
        ("onAttachedToWindow", h!(vm, a, 0)),
        ("onDetachedFromWindow", h!(vm, a, 0)),
        ("onTouchEvent", h!(vm, a, 0)),
        ("dispatchTouchEvent", h!(vm, a, 0)),
        ("onKeyDown", h!(vm, a, 0)),
        ("onKeyUp", h!(vm, a, 0)),
        ("onWindowFocusChanged", h!(vm, a, 0)),
        ("onVisibilityChanged", h!(vm, a, 0)),
        ("invalidate", h!(vm, a, { invalidate(vm, a[0]); 0 })),
        ("postInvalidate", h!(vm, a, { invalidate(vm, a[0]); 0 })),
        ("postInvalidateOnAnimation", h!(vm, a, { invalidate(vm, a[0]); 0 })),
        ("postInvalidateDelayed", h!(vm, a, { invalidate(vm, a[0]); 0 })),
        ("requestLayout", h!(vm, a, { invalidate(vm, a[0]); 0 })),
        ("forceLayout", h!(vm, a, 0)),
        ("isLayoutRequested", h!(vm, a, 0)),
        ("isInLayout", h!(vm, a, 0)),
        ("post", h!(vm, a, { add_task(vm, TaskKind::Run(a[1]), 0, None, a[0]); 1 })),
        ("postDelayed", h!(vm, a, { add_task(vm, TaskKind::Run(a[1]), w(a, 2), None, a[0]); 1 })),
        ("postOnAnimation", h!(vm, a, { add_task(vm, TaskKind::Run(a[1]), 16, None, a[0]); 0 })),
        ("removeCallbacks", h!(vm, a, { cancel_task(vm, a[1]); 1 })),
        ("getContext", h!(vm, a, cur_act(vm).map(|a| a.obj).unwrap_or(0) as u64)),
        ("getResources", h!(vm, a, super::misc::resources_obj(vm)? as u64)),
        ("getParent", h!(vm, a, v(vm, a[0])?.parent as u64)),
        ("getRootView", h!(vm, a, { let mut r = a[0]; for _ in 0..256 { let p = vget(vm, r).map(|x| x.parent).unwrap_or(0); if p == 0 { break } r = p } r as u64 })),
        ("getLayoutParams", h!(vm, a, { let (lw, lh, wt, m, g) = { let x = v(vm, a[0])?; (x.lw, x.lh, x.weight, x.margin, x.lgravity) }; let p = vm.alloc("Landroid/widget/LinearLayout$LayoutParams;")?; for (k, val) in [("width", lw as u32 as u64), ("height", lh as u32 as u64), ("weight", wt.to_bits() as u64), ("leftMargin", m[0] as u64), ("topMargin", m[1] as u64), ("rightMargin", m[2] as u64), ("bottomMargin", m[3] as u64), ("gravity", g as u64)] { vm.xset(p, k, val) } vm.xset(p, "__view", a[0] as u64); p as u64 })),
        ("setLayoutParams", h!(vm, a, { super::misc::apply_params(vm, a[0], a[1])?; 0 })),
        ("setMinimumWidth", h!(vm, a, 0)),
        ("setMinimumHeight", h!(vm, a, 0)),
        ("setKeepScreenOn", h!(vm, a, 0)),
        ("setSystemUiVisibility", h!(vm, a, 0)),
        ("getSystemUiVisibility", h!(vm, a, 0)),
        ("setOnSystemUiVisibilityChangeListener", h!(vm, a, 0)),
        ("setHapticFeedbackEnabled", h!(vm, a, 0)),
        ("performHapticFeedback", h!(vm, a, 0)),
        ("playSoundEffect", h!(vm, a, 0)),
        ("setSoundEffectsEnabled", h!(vm, a, 0)),
        ("setContentDescription", h!(vm, a, 0)),
        ("setLayerType", h!(vm, a, 0)),
        ("setWillNotDraw", h!(vm, a, 0)),
        ("setDrawingCacheEnabled", h!(vm, a, 0)),
        ("setSaveEnabled", h!(vm, a, 0)),
        ("setScrollContainer", h!(vm, a, 0)),
        ("setVerticalScrollBarEnabled", h!(vm, a, 0)),
        ("setHorizontalScrollBarEnabled", h!(vm, a, 0)),
        ("setOverScrollMode", h!(vm, a, 0)),
        ("setNestedScrollingEnabled", h!(vm, a, 0)),
        ("setImportantForAccessibility", h!(vm, a, 0)),
        ("setAccessibilityDelegate", h!(vm, a, 0)),
        ("setForeground", h!(vm, a, 0)),
        ("setClipToOutline", h!(vm, a, 0)),
        ("setOutlineProvider", h!(vm, a, 0)),
        ("setFitsSystemWindows", h!(vm, a, 0)),
        ("setSelected", h!(vm, a, { v(vm, a[0])?.checked = a[1] != 0; 0 })),
        ("isSelected", h!(vm, a, v(vm, a[0])?.checked as u64)),
        ("setActivated", h!(vm, a, 0)),
        ("setPressed", h!(vm, a, 0)),
        ("isPressed", h!(vm, a, 0)),
        ("isAttachedToWindow", h!(vm, a, super::droid::is_attached(vm, a[0]) as u64)),
        ("addOnAttachStateChangeListener", h!(vm, a, { let mut l = vm.xget(a[0], "__attach_listeners") as Ref; if l == 0 { l = vm.alloc("Ljava/util/ArrayList;")?; vm.xset(a[0], "__attach_listeners", l as u64); } super::jlib::list(vm, l)?.push(a[1]); 0 })),
        ("removeOnAttachStateChangeListener", h!(vm, a, { let l = vm.xget(a[0], "__attach_listeners") as Ref; if l != 0 { super::jlib::list(vm, l)?.retain(|x| *x != a[1]); } 0 })),
        ("isInEditMode", h!(vm, a, 0)),
        ("isHardwareAccelerated", h!(vm, a, 0)),
        ("getViewTreeObserver", h!(vm, a, { let r = vm.alloc("Landroid/view/ViewTreeObserver;")?; vm.xset(r, "view", a[0] as u64); r as u64 })),
        ("getHandler", h!(vm, a, vm.alloc("Landroid/os/Handler;")? as u64)),
        ("getWindowToken", h!(vm, a, vm.alloc("Landroid/os/IBinder;")? as u64)),
        ("getDisplay", h!(vm, a, vm.alloc("Landroid/view/Display;")? as u64)),
        ("startAnimation", h!(vm, a, { super::misc::start_view_anim(vm, a[0], a[1])?; 0 })),
        ("clearAnimation", h!(vm, a, 0)),
        ("animate", h!(vm, a, super::misc::view_animator(vm, a[0])? as u64)),
        ("bringToFront", h!(vm, a, 0)),
        ("scrollTo", h!(vm, a, { v(vm, a[0])?.scroll_to = Some(a[2] as i32); 0 })),
        ("scrollBy", h!(vm, a, 0)),
        ("smoothScrollTo", h!(vm, a, { v(vm, a[0])?.scroll_to = Some(a[2] as i32); 0 })),
        ("fullScroll", h!(vm, a, { v(vm, a[0])?.scroll_to = Some(if a[1] == 130 { 1 << 30 } else { 0 }); 1 })),
        ("getScrollY", h!(vm, a, v(vm, a[0])?.sy as u32 as u64)),
        ("getScrollX", h!(vm, a, 0)),
        ("setOnScrollChangeListener", h!(vm, a, 0)),
        ("setOnDragListener", h!(vm, a, 0)),
        ("setOnCreateContextMenuListener", h!(vm, a, 0)),
        ("setLayoutDirection", h!(vm, a, 0)),
        ("setTextDirection", h!(vm, a, 0)),
        ("setTooltipText", h!(vm, a, 0)),
        ("setTransitionName", h!(vm, a, 0)),
        ("setPivotX", h!(vm, a, 0)),
        ("setPivotY", h!(vm, a, 0)),
        ("setCameraDistance", h!(vm, a, 0)),
        ("setRotationX", h!(vm, a, 0)),
        ("setRotationY", h!(vm, a, 0)),
        ("setZ", h!(vm, a, 0)),
        ("computeScroll", h!(vm, a, 0)),
        ("getDrawableState", h!(vm, a, vm.new_array("[I", 0)? as u64)),
        ("refreshDrawableState", h!(vm, a, 0)),
        ("drawableStateChanged", h!(vm, a, 0)),
        ("getSuggestedMinimumWidth", h!(vm, a, 0)),
        ("getSuggestedMinimumHeight", h!(vm, a, 0)),
        ("getMinimumWidth", h!(vm, a, 0)),
        ("getMinimumHeight", h!(vm, a, 0)),
        ("resolveSize", h!(vm, a, { let (size, spec) = (a[0] as i32, a[1]); let sz = (spec & 0x3fffffff) as i32; (match spec >> 30 { 1 => sz, 2 => size.min(sz), _ => size }) as u32 as u64 })),
        ("resolveSizeAndState", h!(vm, a, { let (size, spec) = (a[0] as i32, a[1]); let sz = (spec & 0x3fffffff) as i32; (match spec >> 30 { 1 => sz, 2 => size.min(sz), _ => size }) as u32 as u64 })),
        ("getDefaultSize", h!(vm, a, { let (size, spec) = (a[0] as i32, a[1]); let sz = (spec & 0x3fffffff) as i32; (match spec >> 30 { 0 => size, _ => sz }) as u32 as u64 })),
        ("combineMeasuredStates", h!(vm, a, (a[0] | a[1]) as u64)),
        ("generateViewId", h!(vm, a, { let n = st(vm).next_task; st(vm).next_task += 1; (0x00ff0000 + n) as u32 as u64 })),
        ("inflate", h!(vm, a, inflate(vm, a[1], a[2], a[2] != 0)? as u64)),
        ("hasOnClickListeners", h!(vm, a, (v(vm, a[0])?.click != 0) as u64)),
        ("toString", h!(vm, a, { let c = vm.class_name_of(a[0]); vm.str(&format!("{c}@{:x}", a[0]))? as u64 })),
        ("hashCode", h!(vm, a, a[0] as u64)),
        ("equals", h!(vm, a, (a[0] == a[1]) as u64)),
    ];
    vm.reg("Landroid/view/View;", &view_fns);
    vm.reg("Landroid/view/View$MeasureSpec;", &[
        ("makeMeasureSpec", h!(vm, a, ((a[0] & 0x3fffffff) | (a[1] & 0xc0000000)) as u64)),
        ("getSize", h!(vm, a, (a[0] & 0x3fffffff) as u64)),
        ("getMode", h!(vm, a, (a[0] & 0xc0000000) as u64)),
        ("toString", h!(vm, a, vm.intern("MeasureSpec")? as u64)),
    ]);
    vm.reg("Landroid/view/ViewTreeObserver;", &[
        ("addOnGlobalLayoutListener", h!(vm, a, { let view = vm.xget(a[0], "view") as Ref; if view != 0 { v(vm, view)?.tags.push((-77, a[1])); } 0 })),
        ("removeOnGlobalLayoutListener", h!(vm, a, { for x in st(vm).views.values_mut() { x.tags.retain(|t| !(t.0 == -77 && t.1 == a[1])) } 0 })),
        ("removeGlobalOnLayoutListener", h!(vm, a, { for x in st(vm).views.values_mut() { x.tags.retain(|t| !(t.0 == -77 && t.1 == a[1])) } 0 })),
        ("addOnPreDrawListener", h!(vm, a, 0)),
        ("removeOnPreDrawListener", h!(vm, a, 0)),
        ("isAlive", h!(vm, a, 1)),
    ]);
    vm.reg("Landroid/view/ViewGroup;", &[
        ("addView(Landroid/view/View;)", h!(vm, a, { add_child(vm, a[0], a[1], -1)?; mark_custom(vm, a[1])?; 0 })),
        ("addView(Landroid/view/View;I)", h!(vm, a, { add_child(vm, a[0], a[1], a[2] as i32)?; mark_custom(vm, a[1])?; 0 })),
        ("addView(Landroid/view/View;II)", h!(vm, a, { add_child(vm, a[0], a[1], -1)?; let x = v(vm, a[1])?; x.lw = a[2] as i32; x.lh = a[3] as i32; mark_custom(vm, a[1])?; 0 })),
        ("addView(Landroid/view/View;Landroid/view/ViewGroup$LayoutParams;)", h!(vm, a, { add_child(vm, a[0], a[1], -1)?; super::misc::apply_params(vm, a[1], a[2])?; mark_custom(vm, a[1])?; 0 })),
        ("addView(Landroid/view/View;ILandroid/view/ViewGroup$LayoutParams;)", h!(vm, a, { add_child(vm, a[0], a[1], a[2] as i32)?; super::misc::apply_params(vm, a[1], a[3])?; mark_custom(vm, a[1])?; 0 })),
        ("addViewInLayout", h!(vm, a, { add_child(vm, a[0], a[1], a[2] as i32)?; 1 })),
        ("removeView", h!(vm, a, { remove_child(vm, a[0], a[1])?; 0 })),
        ("removeViewInLayout", h!(vm, a, { remove_child(vm, a[0], a[1])?; 0 })),
        ("removeViewAt", h!(vm, a, { let c = v(vm, a[0])?.children.get(a[1] as usize).copied(); if let Some(c) = c { remove_child(vm, a[0], c)?; } 0 })),
        ("removeAllViews", h!(vm, a, { let kids = std::mem::take(&mut v(vm, a[0])?.children); for k in kids { if let Some(x) = st(vm).views.get_mut(&k) { x.parent = 0 } } 0 })),
        ("removeAllViewsInLayout", h!(vm, a, { let kids = std::mem::take(&mut v(vm, a[0])?.children); for k in kids { if let Some(x) = st(vm).views.get_mut(&k) { x.parent = 0 } } 0 })),
        ("detachAllViewsFromParent", h!(vm, a, 0)),
        ("getChildCount", h!(vm, a, v(vm, a[0])?.children.len() as u64)),
        ("getChildAt", h!(vm, a, v(vm, a[0])?.children.get(a[1] as usize).copied().unwrap_or(0) as u64)),
        ("indexOfChild", h!(vm, a, v(vm, a[0])?.children.iter().position(|c| *c == a[1]).map_or(u32::MAX as u64, |i| i as u64))),
        ("measureChild", h!(vm, a, { vm.vcall(a[1], "measure", "(II)V", &[a[2], a[3]])?; 0 })),
        ("measureChildWithMargins", h!(vm, a, { vm.vcall(a[1], "measure", "(II)V", &[a[2], a[4]])?; 0 })),
        ("measureChildren", h!(vm, a, { let kids = v(vm, a[0])?.children.clone(); for k in kids { vm.vcall(k, "measure", "(II)V", &[a[1], a[2]])?; } 0 })),
        ("getChildMeasureSpec", h!(vm, a, { let (spec, pad, want) = (a[0], a[1] as i32, a[2] as i32); let size = ((spec & 0x3fffffff) as i32 - pad).max(0) as u32; (match want { -1 => size | (spec & 0xc0000000), -2 => size | 0x80000000, n => n as u32 | 0x40000000 }) as u64 })),
        ("setClipChildren", h!(vm, a, 0)),
        ("setClipToPadding", h!(vm, a, 0)),
        ("setDescendantFocusability", h!(vm, a, 0)),
        ("setLayoutTransition", h!(vm, a, 0)),
        ("setMotionEventSplittingEnabled", h!(vm, a, 0)),
        ("onInterceptTouchEvent", h!(vm, a, 0)),
        ("requestDisallowInterceptTouchEvent", h!(vm, a, 0)),
        ("generateDefaultLayoutParams", h!(vm, a, vm.alloc("Landroid/view/ViewGroup$LayoutParams;")? as u64)),
        ("generateLayoutParams", h!(vm, a, vm.alloc("Landroid/view/ViewGroup$LayoutParams;")? as u64)),
        ("checkLayoutParams", h!(vm, a, 1)),
        ("shouldDelayChildPressedState", h!(vm, a, 0)),
        ("setOnHierarchyChangeListener", h!(vm, a, 0)),
        ("setAddStatesFromChildren", h!(vm, a, 0)),
        ("focusableViewAvailable", h!(vm, a, 0)),
        ("startViewTransition", h!(vm, a, 0)),
        ("endViewTransition", h!(vm, a, 0)),
    ]);
    // layout params
    for cls in ["Landroid/view/ViewGroup$LayoutParams;", "Landroid/view/ViewGroup$MarginLayoutParams;", "Landroid/widget/LinearLayout$LayoutParams;", "Landroid/widget/FrameLayout$LayoutParams;", "Landroid/widget/RelativeLayout$LayoutParams;", "Landroid/widget/AbsListView$LayoutParams;", "Landroid/widget/TableLayout$LayoutParams;", "Landroid/widget/TableRow$LayoutParams;", "Landroid/view/WindowManager$LayoutParams;", "Landroid/widget/GridLayout$LayoutParams;", "Landroid/widget/RadioGroup$LayoutParams;"] {
        vm.reg(cls, &[
            ("<init>", h!(vm, a, {
                let desc = vm.name(vm.cur.2).to_string();
                if desc.starts_with("(II") { vm.xset(a[0], "width", a[1] as u64); vm.xset(a[0], "height", a[2] as u64); if desc.starts_with("(IIF") { vm.xset(a[0], "weight", a[3] as u64); } if desc == "(III)V" { vm.xset(a[0], "gravity", a[3] as u64); } }
                else if a.len() > 1 && desc.contains("LayoutParams") { for k in ["width", "height", "weight", "leftMargin", "topMargin", "rightMargin", "bottomMargin", "gravity"] { let val = vm.xget(a[1], k); vm.xset(a[0], k, val); } }
                else { vm.xset(a[0], "width", u32::MAX as u64 - 1); vm.xset(a[0], "height", u32::MAX as u64 - 1); }
                0
            })),
            ("setMargins", h!(vm, a, { for (i, k) in ["leftMargin", "topMargin", "rightMargin", "bottomMargin"].iter().enumerate() { vm.xset(a[0], k, a[1 + i] as u64); } super::misc::params_sync(vm, a[0])?; 0 })),
            ("setMarginStart", h!(vm, a, { vm.xset(a[0], "leftMargin", a[1] as u64); super::misc::params_sync(vm, a[0])?; 0 })),
            ("setMarginEnd", h!(vm, a, { vm.xset(a[0], "rightMargin", a[1] as u64); super::misc::params_sync(vm, a[0])?; 0 })),
            ("addRule", h!(vm, a, { let rules = vm.xget(a[0], "rules") as Ref; let rules = if rules == 0 { let r = vm.alloc("Ljava/util/ArrayList;")?; vm.xset(a[0], "rules", r as u64); r } else { rules }; let x = boxed(vm, "Ljava/lang/Integer;", ((a[1] as u64) << 16) | (if a.len() > 2 { a[2] as u64 & 0xffff } else { 0xffff }))?; list(vm, rules)?.push(x); 0 })),
            ("removeRule", h!(vm, a, 0)),
            ("getMarginStart", h!(vm, a, vm.xget(a[0], "leftMargin"))),
            ("getMarginEnd", h!(vm, a, vm.xget(a[0], "rightMargin"))),
        ]);
    }
    vm.reg("Landroid/widget/TextView;", &[
        ("setText(Ljava/lang/CharSequence;)", h!(vm, a, { let s = text_arg(vm, a[1])?; v(vm, a[0])?.text = s; 0 })),
        ("setText(Ljava/lang/CharSequence;Landroid/widget/TextView$BufferType;)", h!(vm, a, { let s = text_arg(vm, a[1])?; v(vm, a[0])?.text = s; 0 })),
        ("setText(I)", h!(vm, a, { let s = res_string(vm, a[1])?; v(vm, a[0])?.text = s; 0 })),
        ("setText([CII)", h!(vm, a, { let s = match vm.arr(a[1])? { Arr::U16(x) => String::from_utf16_lossy(x.get(a[2] as usize..(a[2] + a[3]) as usize).unwrap_or(&[])), _ => String::new() }; v(vm, a[0])?.text = s; 0 })),
        ("append", h!(vm, a, { let s = text_arg(vm, a[1])?; v(vm, a[0])?.text.push_str(&s); 0 })),
        ("getText", h!(vm, a, { if kind_is(vm, a[0], "EditText") { super::misc::editable(vm, a[0])? as u64 } else { let s = v(vm, a[0])?.text.clone(); vm.str(&s)? as u64 } })),
        ("getEditableText", h!(vm, a, super::misc::editable(vm, a[0])? as u64)),
        ("length", h!(vm, a, jlen(&v(vm, a[0])?.text) as u64)),
        ("setHint(Ljava/lang/CharSequence;)", h!(vm, a, { let s = text_arg(vm, a[1])?; v(vm, a[0])?.hint = s; 0 })),
        ("setHint(I)", h!(vm, a, { let s = res_string(vm, a[1])?; v(vm, a[0])?.hint = s; 0 })),
        ("getHint", h!(vm, a, { let s = v(vm, a[0])?.hint.clone(); vm.str(&s)? as u64 })),
        ("setTextColor(I)", h!(vm, a, { v(vm, a[0])?.fg = Some(a[1]); 0 })),
        ("setTextColor(Landroid/content/res/ColorStateList;)", h!(vm, a, { let c = vm.xget(a[1], "color") as u32; v(vm, a[0])?.fg = Some(c); 0 })),
        ("getCurrentTextColor", h!(vm, a, v(vm, a[0])?.fg.unwrap_or(0xff000000) as u64)),
        ("getTextColors", h!(vm, a, { let c = v(vm, a[0])?.fg.unwrap_or(0xff000000); let r = vm.alloc("Landroid/content/res/ColorStateList;")?; vm.xset(r, "color", c as u64); r as u64 })),
        ("setHintTextColor", h!(vm, a, 0)),
        ("setLinkTextColor", h!(vm, a, 0)),
        ("setHighlightColor", h!(vm, a, 0)),
        ("setTextSize(F)", h!(vm, a, { v(vm, a[0])?.size = f(a, 1); 0 })),
        ("setTextSize(IF)", h!(vm, a, { v(vm, a[0])?.size = f(a, 2); 0 })),
        ("getTextSize", h!(vm, a, v(vm, a[0])?.size.to_bits() as u64)),
        ("setTypeface(Landroid/graphics/Typeface;)", h!(vm, a, { let b = vm.xget(a[1], "style"); let x = v(vm, a[0])?; x.bold = b & 1 != 0; x.italic = b & 2 != 0; 0 })),
        ("setTypeface(Landroid/graphics/Typeface;I)", h!(vm, a, { let x = v(vm, a[0])?; x.bold = a[2] & 1 != 0; x.italic = a[2] & 2 != 0; 0 })),
        ("getTypeface", h!(vm, a, vm.alloc("Landroid/graphics/Typeface;")? as u64)),
        ("setGravity", h!(vm, a, { v(vm, a[0])?.gravity = a[1] as i32; 0 })),
        ("getGravity", h!(vm, a, v(vm, a[0])?.gravity as u64)),
        ("setTextAlignment", h!(vm, a, { v(vm, a[0])?.align = a[1] as u8; 0 })),
        ("setSingleLine()", h!(vm, a, { v(vm, a[0])?.lines = 1; 0 })),
        ("setSingleLine(Z)", h!(vm, a, { v(vm, a[0])?.lines = if a[1] != 0 { 1 } else { 0 }; 0 })),
        ("setMaxLines", h!(vm, a, { v(vm, a[0])?.lines = a[1] as i32; 0 })),
        ("setLines", h!(vm, a, { v(vm, a[0])?.lines = a[1] as i32; 0 })),
        ("setMinLines", h!(vm, a, 0)),
        ("getLineCount", h!(vm, a, v(vm, a[0])?.text.lines().count().max(1) as u64)),
        ("getLineHeight", h!(vm, a, (v(vm, a[0])?.size * 1.2) as u64)),
        ("setInputType", h!(vm, a, { v(vm, a[0])?.input = a[1] as i32; 0 })),
        ("getInputType", h!(vm, a, v(vm, a[0])?.input as u64)),
        ("setImeOptions", h!(vm, a, 0)),
        ("setRawInputType", h!(vm, a, 0)),
        ("setKeyListener", h!(vm, a, 0)),
        ("setFilters", h!(vm, a, 0)),
        ("setEms", h!(vm, a, 0)),
        ("setMaxEms", h!(vm, a, 0)),
        ("setMinEms", h!(vm, a, 0)),
        ("setMaxWidth", h!(vm, a, 0)),
        ("setWidth", h!(vm, a, { v(vm, a[0])?.lw = a[1] as i32; 0 })),
        ("setHeight", h!(vm, a, { v(vm, a[0])?.lh = a[1] as i32; 0 })),
        ("setLineSpacing", h!(vm, a, 0)),
        ("setLetterSpacing", h!(vm, a, 0)),
        ("setShadowLayer", h!(vm, a, 0)),
        ("setPaintFlags", h!(vm, a, 0)),
        ("getPaintFlags", h!(vm, a, 0)),
        ("getPaint", h!(vm, a, { let p = vm.alloc("Landroid/graphics/Paint;")?; let s = v(vm, a[0])?.size; super::gfx::paint_set_size(vm, p, s); p as u64 })),
        ("setEllipsize", h!(vm, a, 0)),
        ("setAllCaps", h!(vm, a, 0)),
        ("setCursorVisible", h!(vm, a, 0)),
        ("setSelection", h!(vm, a, 0)),
        ("selectAll", h!(vm, a, 0)),
        ("getSelectionStart", h!(vm, a, jlen(&v(vm, a[0])?.text) as u64)),
        ("getSelectionEnd", h!(vm, a, jlen(&v(vm, a[0])?.text) as u64)),
        ("setTextIsSelectable", h!(vm, a, 0)),
        ("setMovementMethod", h!(vm, a, 0)),
        ("setCompoundDrawables", h!(vm, a, { set_compound(vm, a)?; 0 })),
        ("setCompoundDrawablesRelative", h!(vm, a, { set_compound(vm, a)?; 0 })),
        ("setCompoundDrawablesWithIntrinsicBounds(Landroid/graphics/drawable/Drawable;Landroid/graphics/drawable/Drawable;Landroid/graphics/drawable/Drawable;Landroid/graphics/drawable/Drawable;)", h!(vm, a, { set_compound(vm, a)?; 0 })),
        ("setCompoundDrawablesRelativeWithIntrinsicBounds(Landroid/graphics/drawable/Drawable;Landroid/graphics/drawable/Drawable;Landroid/graphics/drawable/Drawable;Landroid/graphics/drawable/Drawable;)", h!(vm, a, { set_compound(vm, a)?; 0 })),
        ("setCompoundDrawablesWithIntrinsicBounds", h!(vm, a, 0)),
        ("setCompoundDrawablesRelativeWithIntrinsicBounds", h!(vm, a, 0)),
        ("getCompoundDrawables", h!(vm, a, compound(vm, a[0])? as u64)),
        ("getCompoundDrawablesRelative", h!(vm, a, compound(vm, a[0])? as u64)),
        ("getCompoundDrawablePadding", h!(vm, a, 0)),
        ("setCompoundDrawablePadding", h!(vm, a, 0)),
        ("setCompoundDrawablePadding", h!(vm, a, 0)),
        ("setTextAppearance", h!(vm, a, 0)),
        ("setIncludeFontPadding", h!(vm, a, 0)),
        ("setHorizontallyScrolling", h!(vm, a, 0)),
        ("setAutoSizeTextTypeWithDefaults", h!(vm, a, 0)),
        ("setAutoSizeTextTypeUniformWithConfiguration", h!(vm, a, 0)),
        ("setError", h!(vm, a, { if a[1] != 0 { let s = text_arg(vm, a[1])?; toast(vm, &s); } 0 })),
        ("addTextChangedListener", h!(vm, a, { v(vm, a[0])?.watchers.push(a[1]); 0 })),
        ("removeTextChangedListener", h!(vm, a, { v(vm, a[0])?.watchers.retain(|x| *x != a[1]); 0 })),
        ("setOnEditorActionListener", h!(vm, a, { v(vm, a[0])?.editor = a[1]; 0 })),
        ("getLayout", h!(vm, a, 0)),
        ("onTextChanged", h!(vm, a, 0)),
        ("setTransformationMethod", h!(vm, a, { let pw = a[1] != 0 && vm.class_name_of(a[1]).contains("Password"); let x = v(vm, a[0])?; if pw { x.input = 0x81 } else if x.input == 0x81 { x.input = 1 } 0 })),
        ("setTextLocale", h!(vm, a, 0)),
    ]);
    vm.reg("Landroid/widget/CompoundButton;", &[
        ("setChecked", h!(vm, a, { set_checked(vm, a[0], a[1] != 0)?; 0 })),
        ("isChecked", h!(vm, a, v(vm, a[0])?.checked as u64)),
        ("toggle", h!(vm, a, { let c = v(vm, a[0])?.checked; set_checked(vm, a[0], !c)?; 0 })),
        ("setOnCheckedChangeListener", h!(vm, a, { v(vm, a[0])?.checkl = a[1]; 0 })),
        ("setButtonDrawable", h!(vm, a, 0)),
        ("setButtonTintList", h!(vm, a, 0)),
        ("setTextOn", h!(vm, a, 0)),
        ("setTextOff", h!(vm, a, 0)),
    ]);
    vm.reg("Landroid/widget/CheckedTextView;", &[("setChecked", h!(vm, a, { v(vm, a[0])?.checked = a[1] != 0; 0 })), ("isChecked", h!(vm, a, v(vm, a[0])?.checked as u64)), ("toggle", h!(vm, a, { let x = v(vm, a[0])?; x.checked = !x.checked; 0 })), ("setCheckMarkDrawable", h!(vm, a, 0))]);
    vm.reg("Landroid/widget/RadioGroup;", &[
        ("setOnCheckedChangeListener", h!(vm, a, { v(vm, a[0])?.checkl = a[1]; 0 })),
        ("getCheckedRadioButtonId", h!(vm, a, { let kids = v(vm, a[0])?.children.clone(); let mut id = -1i32; let mut q = kids; while let Some(k) = q.pop() { if let Some(x) = vget(vm, k) { if x.kind == "RadioButton" && x.checked { id = x.id } q.extend(x.children.iter().copied()); } } id as u32 as u64 })),
        ("check", h!(vm, a, { let r = find_view(vm, a[0], a[1] as i32); if r != 0 { set_checked(vm, r, true)?; } 0 })),
        ("clearCheck", h!(vm, a, { let kids = v(vm, a[0])?.children.clone(); for k in kids { if let Some(x) = st(vm).views.get_mut(&k) { x.checked = false } } 0 })),
    ]);
    vm.reg("Landroid/widget/ImageView;", &[
        ("setImageResource", h!(vm, a, { let p = image_path(vm, a[1]); v(vm, a[0])?.img = p; 0 })),
        ("setImageDrawable", h!(vm, a, { let p = super::gfx::drawable_src(vm, a[1]); v(vm, a[0])?.img = p; 0 })),
        ("setImageBitmap", h!(vm, a, { let p = super::gfx::bitmap_src(vm, a[1])?; v(vm, a[0])?.img = Some(p); 0 })),
        ("setImageURI", h!(vm, a, 0)),
        ("setImageTintList", h!(vm, a, 0)),
        ("setColorFilter", h!(vm, a, 0)),
        ("clearColorFilter", h!(vm, a, 0)),
        ("setScaleType", h!(vm, a, 0)),
        ("setAdjustViewBounds", h!(vm, a, 0)),
        ("setImageAlpha", h!(vm, a, 0)),
        ("setImageLevel", h!(vm, a, 0)),
        ("setMaxHeight", h!(vm, a, 0)),
        ("setMaxWidth", h!(vm, a, 0)),
        ("getDrawable", h!(vm, a, vm.alloc("Landroid/graphics/drawable/Drawable;")? as u64)),
        ("setImageMatrix", h!(vm, a, 0)),
    ]);
    vm.reg("Landroid/widget/ProgressBar;", &[
        ("setProgress(I)", h!(vm, a, { let x = v(vm, a[0])?; x.progress = (a[1] as i32).clamp(0, x.max.max(0)); 0 })),
        ("setProgress(IZ)", h!(vm, a, { let x = v(vm, a[0])?; x.progress = (a[1] as i32).clamp(0, x.max.max(0)); 0 })),
        ("getProgress", h!(vm, a, v(vm, a[0])?.progress as u64)),
        ("setMax", h!(vm, a, { v(vm, a[0])?.max = a[1] as i32; 0 })),
        ("getMax", h!(vm, a, v(vm, a[0])?.max as u64)),
        ("setMin", h!(vm, a, 0)),
        ("incrementProgressBy", h!(vm, a, { let x = v(vm, a[0])?; x.progress = (x.progress + a[1] as i32).clamp(0, x.max); 0 })),
        ("setIndeterminate", h!(vm, a, 0)),
        ("setSecondaryProgress", h!(vm, a, 0)),
        ("setProgressDrawable", h!(vm, a, 0)),
        ("setProgressTintList", h!(vm, a, 0)),
        ("setOnSeekBarChangeListener", h!(vm, a, { v(vm, a[0])?.seekl = a[1]; 0 })),
        ("setKeyProgressIncrement", h!(vm, a, 0)),
        ("setThumb", h!(vm, a, 0)),
        ("setRating", h!(vm, a, { v(vm, a[0])?.progress = f(a, 1) as i32; 0 })),
        ("getRating", h!(vm, a, (v(vm, a[0])?.progress as f32).to_bits() as u64)),
        ("setNumStars", h!(vm, a, { v(vm, a[0])?.max = a[1] as i32; 0 })),
        ("setOnRatingBarChangeListener", h!(vm, a, 0)),
    ]);
    for cls in ["Landroid/widget/AdapterView;", "Landroid/widget/AbsListView;", "Landroid/widget/ListView;", "Landroid/widget/GridView;", "Landroid/widget/Spinner;", "Landroid/widget/AbsSpinner;", "Landroid/widget/ExpandableListView;"] {
        vm.reg(cls, &[
            ("setAdapter", h!(vm, a, { v(vm, a[0])?.adapter = a[1]; if a[1] != 0 { let wrap = vm.host::<Adapter>(a[1]).is_some(); if wrap { if let Some(ad) = vm.host_mut::<Adapter>(a[1]) { ad.listeners.push(a[0]) } } } adapter_refresh(vm, a[0])?; 0 })),
            ("getAdapter", h!(vm, a, v(vm, a[0])?.adapter as u64)),
            ("setOnItemClickListener", h!(vm, a, { v(vm, a[0])?.itemc = a[1]; 0 })),
            ("setOnItemLongClickListener", h!(vm, a, { v(vm, a[0])?.iteml = a[1]; 0 })),
            ("setOnItemSelectedListener", h!(vm, a, { v(vm, a[0])?.items_sel = a[1]; 0 })),
            ("getSelectedItemPosition", h!(vm, a, v(vm, a[0])?.sel as u32 as u64)),
            ("getSelectedItemId", h!(vm, a, v(vm, a[0])?.sel as u64)),
            ("getSelectedItem", h!(vm, a, { let (ad, sel) = { let x = v(vm, a[0])?; (x.adapter, x.sel) }; if ad != 0 { vm.vcall(ad, "getItem", "(I)Ljava/lang/Object;", &[sel as u32])? } else { let e = v(vm, a[0])?.entries.get(sel as usize).cloned(); match e { Some(s) => vm.str(&s)? as u64, None => 0 } } })),
            ("setSelection(I)", h!(vm, a, { v(vm, a[0])?.sel = a[1] as i32; let l = v(vm, a[0])?.items_sel; if l != 0 { vm.vcall(l, "onItemSelected", "(Landroid/widget/AdapterView;Landroid/view/View;IJ)V", &[a[0], 0, a[1], a[1], 0])?; } 0 })),
            ("setSelection(IZ)", h!(vm, a, { v(vm, a[0])?.sel = a[1] as i32; 0 })),
            ("getItemAtPosition", h!(vm, a, { let ad = v(vm, a[0])?.adapter; if ad != 0 { vm.vcall(ad, "getItem", "(I)Ljava/lang/Object;", &[a[1]])? } else { 0 } })),
            ("getCount", h!(vm, a, { let ad = v(vm, a[0])?.adapter; if ad != 0 { vm.vcall(ad, "getCount", "()I", &[])? } else { 0 } })),
            ("getFirstVisiblePosition", h!(vm, a, 0)),
            ("getLastVisiblePosition", h!(vm, a, v(vm, a[0])?.list_items.len().saturating_sub(1) as u64)),
            ("getChildCount", h!(vm, a, { let x = v(vm, a[0])?; (x.list_items.len() + x.children.len()) as u64 })),
            ("getChildAt", h!(vm, a, { let x = v(vm, a[0])?; x.list_items.get(a[1] as usize).or(x.children.get(a[1] as usize)).copied().unwrap_or(0) as u64 })),
            ("setEmptyView", h!(vm, a, 0)),
            ("setChoiceMode", h!(vm, a, 0)),
            ("setItemChecked", h!(vm, a, 0)),
            ("getCheckedItemPosition", h!(vm, a, v(vm, a[0])?.sel as u32 as u64)),
            ("smoothScrollToPosition", h!(vm, a, 0)),
            ("setSelectionFromTop", h!(vm, a, 0)),
            ("setNumColumns", h!(vm, a, 0)),
            ("setStretchMode", h!(vm, a, 0)),
            ("setColumnWidth", h!(vm, a, 0)),
            ("setDivider", h!(vm, a, 0)),
            ("setDividerHeight", h!(vm, a, 0)),
            ("setSelector", h!(vm, a, 0)),
            ("setCacheColorHint", h!(vm, a, 0)),
            ("setFastScrollEnabled", h!(vm, a, 0)),
            ("setTextFilterEnabled", h!(vm, a, 0)),
            ("setOnScrollListener", h!(vm, a, 0)),
            ("addHeaderView", h!(vm, a, { add_child(vm, a[0], a[1], 0)?; 0 })),
            ("addFooterView", h!(vm, a, { add_child(vm, a[0], a[1], -1)?; 0 })),
            ("setDropDownViewResource", h!(vm, a, 0)),
            ("setPrompt", h!(vm, a, 0)),
            ("invalidateViews", h!(vm, a, { adapter_refresh(vm, a[0])?; 0 })),
            ("setStackFromBottom", h!(vm, a, 0)),
            ("setTranscriptMode", h!(vm, a, 0)),
        ]);
    }
    for cls in ["Landroid/widget/ArrayAdapter;", "Landroid/widget/BaseAdapter;", "Landroid/widget/SimpleAdapter;", "Landroid/widget/CursorAdapter;"] {
        vm.reg(cls, &[
            ("<init>", h!(vm, a, {
                let desc = vm.name(vm.cur.2).to_string();
                let mut ad = Adapter { items: vec![], layout: 0, text_id: 0, listeners: vec![] };
                if a.len() > 2 { ad.layout = a[2] as i32; }
                if desc.starts_with("(Landroid/content/Context;II") { ad.text_id = a[3] as i32; }
                let last = *a.last().unwrap();
                if desc.ends_with("Ljava/util/List;)V") || desc.ends_with("[Ljava/lang/Object;)V") { ad.items = if vm.class_name_of(last).starts_with('[') { match vm.arr(last)? { Arr::Ref(x) => x.clone(), _ => vec![] } } else { items(vm, last)? }; if desc.ends_with("Ljava/util/List;)V") { vm.xset(a[0], "list", last as u64); } }
                if vm.classes[vm.cls_of(a[0]).unwrap() as usize].fw || vm.host::<Adapter>(a[0]).is_none() { vm.om(a[0])?.n = Native::Host(Box::new(ad)); }
                0
            })),
            ("getCount", h!(vm, a, adapter_items(vm, a[0])?.len() as u64)),
            ("getItem", h!(vm, a, adapter_items(vm, a[0])?.get(a[1] as usize).copied().unwrap_or(0) as u64)),
            ("getItemId", h!(vm, a, a[1] as u64)),
            ("getPosition", h!(vm, a, { let its = adapter_items(vm, a[0])?; let mut p = -1i32; for (i, x) in its.into_iter().enumerate() { if equals(vm, x, a[1])? { p = i as i32; break } } p as u32 as u64 })),
            ("hasStableIds", h!(vm, a, 0)),
            ("getViewTypeCount", h!(vm, a, 1)),
            ("getItemViewType", h!(vm, a, 0)),
            ("isEmpty", h!(vm, a, adapter_items(vm, a[0])?.is_empty() as u64)),
            ("areAllItemsEnabled", h!(vm, a, 1)),
            ("isEnabled", h!(vm, a, 1)),
            ("add", h!(vm, a, { adapter_mut(vm, a[0], |v, _| v.push(a[1]))?; adapter_changed(vm, a[0])?; 0 })),
            ("addAll", h!(vm, a, { let its = if vm.class_name_of(a[1]).starts_with('[') { match vm.arr(a[1])? { Arr::Ref(x) => x.clone(), _ => vec![] } } else { items(vm, a[1])? }; adapter_mut(vm, a[0], |v, _| v.extend(its))?; adapter_changed(vm, a[0])?; 0 })),
            ("insert", h!(vm, a, { adapter_mut(vm, a[0], |v, _| { let i = (a[2] as usize).min(v.len()); v.insert(i, a[1]) })?; adapter_changed(vm, a[0])?; 0 })),
            ("remove", h!(vm, a, { adapter_mut(vm, a[0], |v, _| v.retain(|x| *x != a[1]))?; adapter_changed(vm, a[0])?; 0 })),
            ("clear", h!(vm, a, { adapter_mut(vm, a[0], |v, _| v.clear())?; adapter_changed(vm, a[0])?; 0 })),
            ("sort", h!(vm, a, { let mut its = adapter_items(vm, a[0])?; sort(vm, &mut its, a[1])?; adapter_mut(vm, a[0], |v, _| *v = its)?; adapter_changed(vm, a[0])?; 0 })),
            ("setNotifyOnChange", h!(vm, a, 0)),
            ("setDropDownViewResource", h!(vm, a, 0)),
            ("getContext", h!(vm, a, cur_act(vm).map(|a| a.obj).unwrap_or(0) as u64)),
            ("getFilter", h!(vm, a, vm.alloc("Landroid/widget/Filter;")? as u64)),
            ("notifyDataSetChanged", h!(vm, a, { adapter_changed(vm, a[0])?; 0 })),
            ("notifyDataSetInvalidated", h!(vm, a, { adapter_changed(vm, a[0])?; 0 })),
            ("registerDataSetObserver", h!(vm, a, 0)),
            ("unregisterDataSetObserver", h!(vm, a, 0)),
            ("getDropDownView", h!(vm, a, vm.vcall(a[0], "getView", "(ILandroid/view/View;Landroid/view/ViewGroup;)Landroid/view/View;", &[a[1], a[2], a[3]])?)),
            ("getView", h!(vm, a, {
                let its = adapter_items(vm, a[0])?;
                let it = its.get(a[1] as usize).copied().unwrap_or(0);
                let (lay, tid) = vm.host::<Adapter>(a[0]).map(|x| (x.layout, x.text_id)).unwrap_or((0, 0));
                let view = if lay != 0 && res_value(vm, lay as u32).is_some() { inflate(vm, lay as u32, 0, false)? } else { let r = vm.alloc("Landroid/widget/TextView;")?; v(vm, r)?.size = 18.; v(vm, r)?.pad = [16, 12, 16, 12]; r };
                let tv = if tid != 0 { find_view(vm, view, tid) } else { view };
                let tv = if tv == 0 || !vget(vm, tv).is_some_and(|x| !x.kind.contains("Layout")) { first_text(vm, view) } else { tv };
                let s = text_arg(vm, it)?;
                if tv != 0 { v(vm, tv)?.text = s; }
                view as u64
            })),
        ]);
    }
    vm.reg("Landroid/widget/ScrollView;", &[("fullScroll", h!(vm, a, { v(vm, a[0])?.scroll_to = Some(if a[1] == 130 { 1 << 30 } else { 0 }); 1 })), ("smoothScrollTo", h!(vm, a, { v(vm, a[0])?.scroll_to = Some(a[2] as i32); 0 })), ("scrollTo", h!(vm, a, { v(vm, a[0])?.scroll_to = Some(a[2] as i32); 0 })), ("setFillViewport", h!(vm, a, 0)), ("setSmoothScrollingEnabled", h!(vm, a, 0))]);
    vm.reg("Landroid/widget/LinearLayout;", &[("setOrientation", h!(vm, a, { v(vm, a[0])?.row = a[1] == 0; 0 })), ("getOrientation", h!(vm, a, (!v(vm, a[0])?.row) as u64)), ("setGravity", h!(vm, a, { v(vm, a[0])?.gravity = a[1] as i32; 0 })), ("setWeightSum", h!(vm, a, 0)), ("setBaselineAligned", h!(vm, a, 0)), ("setShowDividers", h!(vm, a, 0)), ("setDividerDrawable", h!(vm, a, 0)), ("setHorizontalGravity", h!(vm, a, 0)), ("setVerticalGravity", h!(vm, a, 0))]);
    vm.reg("Landroid/widget/RelativeLayout;", &[("setGravity", h!(vm, a, { v(vm, a[0])?.gravity = a[1] as i32; 0 }))]);
    vm.reg("Landroid/widget/FrameLayout;", &[("setForegroundGravity", h!(vm, a, 0)), ("setMeasureAllChildren", h!(vm, a, 0))]);
    vm.reg("Landroid/widget/TableLayout;", &[("setStretchAllColumns", h!(vm, a, 0)), ("setColumnStretchable", h!(vm, a, 0)), ("setShrinkAllColumns", h!(vm, a, 0))]);
    vm.reg("Landroid/widget/GridLayout;", &[("setColumnCount", h!(vm, a, { vm.xset(a[0], "cols", a[1] as u64); 0 })), ("setRowCount", h!(vm, a, 0)), ("getColumnCount", h!(vm, a, vm.xget(a[0], "cols")))]);
    vm.reg("Landroid/widget/NumberPicker;", &[("setMinValue", h!(vm, a, { vm.xset(a[0], "min", a[1] as u64); 0 })), ("setMaxValue", h!(vm, a, { v(vm, a[0])?.max = a[1] as i32; 0 })), ("setValue", h!(vm, a, { let x = v(vm, a[0])?; x.progress = a[1] as i32; x.text = (a[1] as i32).to_string(); 0 })), ("getValue", h!(vm, a, v(vm, a[0])?.progress as u64)), ("setOnValueChangedListener", h!(vm, a, 0)), ("setWrapSelectorWheel", h!(vm, a, 0)), ("setDisplayedValues", h!(vm, a, 0))]);
    vm.reg("Landroid/webkit/WebView;", &[
        ("loadUrl", h!(vm, a, { let u = sarg(vm, a[1])?.to_string(); let p = u.strip_prefix("file:///android_asset/").map(|x| format!("/asset/{x}")).unwrap_or(u); v(vm, a[0])?.web = Some(p); 0 })),
        ("loadData", h!(vm, a, { let s = sarg(vm, a[1])?; v(vm, a[0])?.web = Some(format!("data:{s}")); 0 })),
        ("loadDataWithBaseURL", h!(vm, a, { let s = sarg(vm, a[2])?; v(vm, a[0])?.web = Some(format!("data:{s}")); 0 })),
        ("getSettings", h!(vm, a, vm.alloc("Landroid/webkit/WebSettings;")? as u64)),
        ("setWebViewClient", h!(vm, a, 0)),
        ("setWebChromeClient", h!(vm, a, 0)),
        ("addJavascriptInterface", h!(vm, a, 0)),
        ("canGoBack", h!(vm, a, 0)),
        ("evaluateJavascript", h!(vm, a, 0)),
    ]);
    vm.reg("Landroid/view/Menu;", &[
        ("add", h!(vm, a, {
            let desc = vm.name(vm.cur.2).to_string();
            let (gid, id, title) = if desc.starts_with("(IIILjava") || desc.starts_with("(IIII") { (a[1], a[2], a[4]) } else { (0, 0, a[1]) };
            let t = if desc.ends_with("I)Landroid/view/MenuItem;") && !desc.starts_with("(IIILjava") { res_string(vm, title).unwrap_or_default() } else { text_arg(vm, title)? };
            let it = vm.alloc("Landroid/view/MenuItem;")?; let ts = vm.str(&t)?; vm.xset(it, "title", ts as u64); vm.xset(it, "id", id as u64); vm.xset(it, "group", gid as u64);
            if let Some(m) = vm.host_mut::<Menu>(a[0]) { m.items.push(it) }
            it as u64
        })),
        ("addSubMenu", h!(vm, a, a[0] as u64)),
        ("findItem", h!(vm, a, { let its = vm.host::<Menu>(a[0]).map(|m| m.items.clone()).unwrap_or_default(); its.into_iter().find(|i| vm.xget(*i, "id") == a[1] as u64).unwrap_or(0) as u64 })),
        ("size", h!(vm, a, vm.host::<Menu>(a[0]).map_or(0, |m| m.items.len() as u64))),
        ("getItem", h!(vm, a, vm.host::<Menu>(a[0]).and_then(|m| m.items.get(a[1] as usize).copied()).unwrap_or(0) as u64)),
        ("clear", h!(vm, a, { if let Some(m) = vm.host_mut::<Menu>(a[0]) { m.items.clear() } 0 })),
        ("removeItem", h!(vm, a, { let its = vm.host::<Menu>(a[0]).map(|m| m.items.clone()).unwrap_or_default(); let keep: Vec<Ref> = its.into_iter().filter(|i| vm.xget(*i, "id") != a[1] as u64).collect(); if let Some(m) = vm.host_mut::<Menu>(a[0]) { m.items = keep } 0 })),
        ("setGroupVisible", h!(vm, a, 0)),
        ("setGroupCheckable", h!(vm, a, 0)),
        ("hasVisibleItems", h!(vm, a, 1)),
    ]);
    vm.reg("Landroid/view/MenuItem;", &[
        ("getItemId", h!(vm, a, vm.xget(a[0], "id"))),
        ("getGroupId", h!(vm, a, vm.xget(a[0], "group"))),
        ("getTitle", h!(vm, a, vm.xget(a[0], "title"))),
        ("setTitle", h!(vm, a, { let desc = vm.name(vm.cur.2).to_string(); let s = if desc.starts_with("(I") { res_string(vm, a[1])? } else { text_arg(vm, a[1])? }; let r = vm.str(&s)?; vm.xset(a[0], "title", r as u64); a[0] as u64 })),
        ("setVisible", h!(vm, a, { vm.xset(a[0], "hidden", (a[1] == 0) as u64); a[0] as u64 })),
        ("isVisible", h!(vm, a, (vm.xget(a[0], "hidden") == 0) as u64)),
        ("setEnabled", h!(vm, a, a[0] as u64)),
        ("setCheckable", h!(vm, a, { vm.xset(a[0], "checkable", a[1] as u64); a[0] as u64 })),
        ("setChecked", h!(vm, a, { vm.xset(a[0], "checked", a[1] as u64); a[0] as u64 })),
        ("isChecked", h!(vm, a, vm.xget(a[0], "checked"))),
        ("setIcon", h!(vm, a, a[0] as u64)),
        ("setShowAsAction", h!(vm, a, 0)),
        ("setShowAsActionFlags", h!(vm, a, a[0] as u64)),
        ("setOnMenuItemClickListener", h!(vm, a, { vm.xset(a[0], "listener", a[1] as u64); a[0] as u64 })),
        ("setActionView", h!(vm, a, {
            let desc = vm.name(vm.cur.2).to_string();
            let r = if desc.starts_with("(I") { if a[1] != 0 { inflate(vm, a[1], 0, false)? } else { 0 } } else { a[1] };
            vm.xset(a[0], "av", r as u64);
            a[0] as u64
        })),
        ("getActionView", h!(vm, a, action_view(vm, a[0])? as u64)),
        ("hasSubMenu", h!(vm, a, 0)),
        ("getSubMenu", h!(vm, a, 0)),
        ("setAlphabeticShortcut", h!(vm, a, a[0] as u64)),
        ("setNumericShortcut", h!(vm, a, a[0] as u64)),
        ("setIntent", h!(vm, a, a[0] as u64)),
        ("getMenuInfo", h!(vm, a, 0)),
    ]);
    vm.reg("Landroid/view/MenuInflater;", &[("inflate", h!(vm, a, { inflate_menu(vm, a[1], a[2])?; 0 }))]);
}
fn first_text(vm: &mut Vm, r: Ref) -> Ref {
    let mut q = vec![r];
    while let Some(x) = q.pop() {
        if let Some(vv) = vget(vm, x) {
            if matches!(vv.kind.as_str(), "TextView" | "CheckedTextView" | "Button") {
                return x;
            }
            q.extend(vv.children.iter().rev().copied())
        }
    }
    0
}
fn typed(vm: &mut Vm, t: Ref, i: u32) -> Option<String> {
    let s = vm.host::<Typed>(t)?.vals.get(i as usize)?.clone()?;
    Some(resources_resolve(vm, &s))
}
pub fn adapter_items(vm: &mut Vm, ad: Ref) -> VR<Vec<Ref>> {
    let l = vm.xget(ad, "list") as Ref;
    if l != 0 {
        return items(vm, l);
    }
    Ok(vm.host::<Adapter>(ad).map(|a| a.items.clone()).unwrap_or_default())
}
fn adapter_mut(vm: &mut Vm, ad: Ref, f: impl FnOnce(&mut Vec<Ref>, ())) -> VR<()> {
    let l = vm.xget(ad, "list") as Ref;
    if l != 0 {
        let lst = list(vm, l)?;
        f(lst, ());
        return Ok(());
    }
    if vm.host::<Adapter>(ad).is_none() {
        vm.om(ad)?.n = Native::Host(Box::new(Adapter { items: vec![], layout: 0, text_id: 0, listeners: vec![] }));
    }
    let a = vm.host_mut::<Adapter>(ad).unwrap();
    f(&mut a.items, ());
    Ok(())
}
/// MenuItem.getActionView: the view from setActionView, or one made once from android:actionViewClass
/// or android:actionLayout. KITE shows it nowhere, but apps can configure it without failing.
fn action_view(vm: &mut Vm, it: Ref) -> VR<Ref> {
    let r = vm.xget(it, "av") as Ref;
    if r != 0 {
        return Ok(r);
    }
    let lay = vm.xget(it, "avlay") as u32;
    let cls = vm.xget(it, "avcls") as Ref;
    let r = if lay != 0 {
        inflate(vm, lay, 0, false)?
    } else if cls != 0 {
        let c = vm.st(cls);
        new_view(vm, &format!("L{};", c.replace('.', "/")), vec![])?
    } else {
        return Ok(0);
    };
    vm.xset(it, "av", r as u64);
    Ok(r)
}
pub fn inflate_menu(vm: &mut Vm, id: u32, menu: Ref) -> VR<()> {
    let Some(path) = res_value(vm, id) else { return Ok(()) };
    let Some(tags) = xml_res(vm, &path) else { return Ok(()) };
    for (_, n, a) in tags {
        if n != "item" {
            continue;
        }
        let title = a.get("title").map(|t| resources_resolve(vm, t)).unwrap_or_default();
        let iid = a.get("id").and_then(|x| x.strip_prefix('@')).and_then(|x| x.parse::<u32>().ok()).unwrap_or(0);
        let it = vm.alloc("Landroid/view/MenuItem;")?;
        let ts = vm.str(&unescape_res(&title))?;
        vm.xset(it, "title", ts as u64);
        vm.xset(it, "id", iid as u64);
        if a.get("checkable").is_some_and(|x| x == "true") {
            vm.xset(it, "checkable", 1)
        }
        if a.get("checked").is_some_and(|x| x == "true") {
            vm.xset(it, "checked", 1)
        }
        if a.get("visible").is_some_and(|x| x == "false") {
            vm.xset(it, "hidden", 1)
        }
        if let Some(c) = a.get("actionViewClass") {
            let r = vm.str(c)?;
            vm.xset(it, "avcls", r as u64);
        }
        if let Some(l) = a.get("actionLayout").and_then(|x| x.strip_prefix('@')).and_then(|x| x.parse::<u32>().ok()) {
            vm.xset(it, "avlay", l as u64);
        }
        if let Some(m) = vm.host_mut::<Menu>(menu) {
            m.items.push(it)
        }
    }
    Ok(())
}
pub fn typed_array(vm: &mut Vm, attrs: Ref, styleable: Ref) -> VR<Ref> {
    let ids: Vec<u32> = match vm.arr(styleable) {
        Ok(Arr::I32(v)) => v.iter().map(|x| *x as u32).collect(),
        _ => vec![],
    };
    let set: Vec<(String, String)> = vm.host::<AttrSet>(attrs).map(|s| s.attrs.clone()).unwrap_or_default();
    let style = set.iter().find(|x| x.0 == "style").and_then(|x| x.1.strip_prefix('@')).and_then(|x| x.parse::<u32>().ok()).unwrap_or(0);
    let mut vals = vec![];
    for id in ids {
        let name = attr_name(vm, id);
        let mut v = name.and_then(|n| set.iter().find(|x| x.0 == n).map(|x| x.1.clone()));
        if let Some(a) = v.as_ref().and_then(|x| x.strip_prefix('?')).and_then(|x| x.parse::<u32>().ok()) {
            v = theme_value(vm, a);
        }
        if v.is_none() && style != 0 {
            v = style_value(vm, style, id);
        }
        if v.is_none() {
            v = theme_value(vm, id);
        }
        vals.push(v);
    }
    vm.new_host("Landroid/content/res/TypedArray;", Box::new(Typed { vals }))
}

fn set_compound(vm: &mut Vm, a: &[u32]) -> VR<()> {
    for (i, k) in ["cd0", "cd1", "cd2", "cd3"].iter().enumerate() {
        vm.xset(a[0], k, *a.get(i + 1).unwrap_or(&0) as u64);
    }
    Ok(())
}
/// The four compound drawables (start, top, end, bottom), null where unset.
fn compound(vm: &mut Vm, view: u32) -> VR<Ref> {
    let v: Vec<Ref> = ["cd0", "cd1", "cd2", "cd3"].iter().map(|k| vm.xget(view, k) as Ref).collect();
    vm.ref_array("[Landroid/graphics/drawable/Drawable;", v)
}
