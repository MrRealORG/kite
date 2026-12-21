//! A deliberately narrow Dalvik interpreter. The decoder accepts only the two
//! SHA-256-pinned classes.dex files selected by Game::open, never arbitrary input.
//! References are indices into a per-request heap. Wide values live in their
//! first register, with the trailing slot reserved by the DEX calling convention.
use std::collections::HashMap;
type R<T> = Result<T, &'static str>;
type Word = i64;
fn double(x: Word) -> f64 {
    f64::from_bits(x as u64)
}
fn bits(x: f64) -> Word {
    x.to_bits() as Word
}

struct Method {
    class: String,
    name: String,
    ins: usize,
    regs: usize,
    code: Vec<u16>,
}
pub(super) struct Dex {
    fields: HashMap<String, u16>,
    strings: Vec<String>,
    methods: Vec<Method>,
}
struct Reader<'a>(&'a [u8]);
impl Reader<'_> {
    fn half(&self, p: usize) -> usize {
        u16::from_le_bytes(self.0[p..p + 2].try_into().unwrap()) as usize
    }
    fn int(&self, p: usize) -> usize {
        self.half(p) | (self.half(p + 2) << 16)
    }
    fn leb(&self, p: &mut usize) -> usize {
        let mut x = 0;
        for i in 0..5 {
            let b = self.0[*p];
            *p += 1;
            x |= ((b & 127) as usize) << (7 * i);
            if b < 128 {
                break;
            }
        }
        x
    }
}
impl Dex {
    pub(super) fn parse(bytes: &[u8]) -> Self {
        let d = Reader(bytes);
        let strings: Vec<String> = (0..d.int(56))
            .map(|i| {
                let mut p = d.int(d.int(60) + i * 4);
                d.leb(&mut p);
                let s = bytes[p..].split(|x| *x == 0).next().unwrap();
                String::from_utf8_lossy(s).into_owned()
            })
            .collect();
        let mut methods: Vec<_> = (0..d.int(88))
            .map(|i| {
                let m = d.int(92) + 8 * i;
                Method {
                    class: strings[d.int(d.int(68) + 4 * d.half(m))].clone(),
                    name: strings[d.int(m + 4)].clone(),
                    ins: 0,
                    regs: 0,
                    code: vec![],
                }
            })
            .collect();
        for i in 0..d.int(96) {
            let mut p = d.int(d.int(100) + 32 * i + 24);
            if p == 0 {
                continue;
            }
            let fields = d.leb(&mut p) + d.leb(&mut p);
            let counts = [d.leb(&mut p), d.leb(&mut p)];
            for _ in 0..fields * 2 {
                d.leb(&mut p);
            }
            for count in counts {
                let mut id = 0;
                for _ in 0..count {
                    id += d.leb(&mut p);
                    d.leb(&mut p);
                    let c = d.leb(&mut p);
                    if c == 0 {
                        continue;
                    }
                    let m = &mut methods[id];
                    m.regs = d.half(c);
                    m.ins = d.half(c + 2);
                    m.code = (0..d.int(c + 12))
                        .map(|n| d.half(c + 16 + n * 2) as u16)
                        .collect();
                }
            }
        }
        let fields = (0..d.int(80))
            .map(|i| {
                let f = d.int(84) + i * 8;
                let class = &strings[d.int(d.int(68) + 4 * d.half(f))];
                let name = &strings[d.int(f + 4)];
                (format!("{class}.{name}"), i as u16)
            })
            .collect();
        Self {
            fields,
            strings,
            methods,
        }
    }
    pub(super) fn action(&self, package: &str, query: &str) -> R<String> {
        if query.len() > 96 || !query.is_ascii() {
            return Err("Input too long");
        }
        let mut vm = Vm {
            dex: self,
            heap: vec![Object::default()],
            fuel: 300000,
            color: None,
            input: 0,
        };
        let this = vm.alloc("")?;
        match package {
            "dudeofx.eval" => {
                if query.is_empty()
                    || !query
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b" +-*/().^,".contains(&b))
                {
                    return Err("Check expression");
                }
                let tree = vm.alloc("")?;
                let list = vm.alloc("")?;
                let input = vm.alloc(query)?;
                vm.input = input;
                vm.named("tParseTree;", "<init>", &[tree])?;
                // Bind the activity's parse tree, output list and EditText to desktop controls.
                let id = self
                    .methods
                    .iter()
                    .position(|m| m.class.ends_with("/EvalScreen;") && m.name == "onEditorAction")
                    .ok_or("Missing activity")?;
                let field = |name: &str| {
                    self.fields
                        .get(&format!("Ldudeofx/eval/EvalScreen;.{name}"))
                        .copied()
                        .ok_or("Missing field")
                };
                vm.heap[this as usize]
                    .fields
                    .extend([(field("pt")?, tree), (field("entry_list")?, list)]);
                vm.call(id, &[this, input, 6, 0], 0)?;
                let result = *vm.obj(list)?.array.first().ok_or("No output")?;
                let s = &vm.obj(result)?.text;
                Ok(s.split_once('\n').ok_or("Invalid expression")?.1.to_owned())
            }
            "tk.al54.dev.badpixels" => {
                let n = query.parse::<u8>().map_err(|_| "Invalid color index")?;
                vm.named("MainActivity;", "<init>", &[this])?;
                vm.named("MainActivity;", "changeColor", &[this])?;
                for _ in 0..n % 8 {
                    vm.named("MainActivity;", "onClick", &[this, 1])?;
                }
                Ok(format!("#{:06x}", vm.color.ok_or("No color")?))
            }
            _ => Err("No adapter"),
        }
    }
}
#[derive(Default)]
struct Object {
    text: String,
    fields: HashMap<u16, Word>,
    array: Vec<Word>,
    table: HashMap<String, Word>,
    number: Word,
}
struct Vm<'a> {
    dex: &'a Dex,
    heap: Vec<Object>,
    fuel: usize,
    color: Option<Word>,
    input: Word,
}
impl Vm<'_> {
    fn alloc(&mut self, s: &str) -> R<Word> {
        if self.heap.len() >= 8192 || s.len() > 2048 {
            return Err("Expression too complex");
        }
        self.heap.push(Object {
            text: s.into(),
            ..Default::default()
        });
        Ok(self.heap.len() as Word - 1)
    }
    fn obj(&self, id: Word) -> R<&Object> {
        self.heap.get(id as usize).ok_or("Invalid reference")
    }
    fn obj_mut(&mut self, id: Word) -> R<&mut Object> {
        self.heap.get_mut(id as usize).ok_or("Invalid reference")
    }
    fn named(&mut self, class: &str, name: &str, args: &[Word]) -> R<Word> {
        let id = self
            .dex
            .methods
            .iter()
            .position(|m| m.class.ends_with(class) && m.name == name && m.ins == args.len())
            .ok_or("Missing method")?;
        self.call(id, args, 0)
    }
    fn call(&mut self, id: usize, args: &[Word], depth: usize) -> R<Word> {
        if depth > 48 {
            return Err("Too many nested operations");
        }
        let m = &self.dex.methods[id];
        if m.code.is_empty() {
            return self.host(&m.class, &m.name, args);
        }
        if m.ins != args.len() {
            return Err("Wrong argument count");
        }
        let mut v = vec![0i64; m.regs];
        v[m.regs - m.ins..].copy_from_slice(args);
        let c = &m.code;
        let mut pc = 0;
        let mut ret = 0;
        let int = |p: usize| (c[p] as i32) | ((c[p + 1] as i32) << 16);
        loop {
            self.fuel = self.fuel.checked_sub(1).ok_or("Operation limit")?;
            let start = pc;
            let u = c[pc] as usize;
            pc += 1;
            let op = u & 255;
            let dst = u >> 8;
            let a = dst & 15;
            let b = dst >> 4;
            let jump = |offset: i32| (start as i32 + offset) as usize;
            match op {
                0 | 0x0e => {
                    if op == 0x0e {
                        return Ok(0);
                    }
                }
                1 | 4 | 7 | 0x81 => v[a] = v[b],
                2 | 5 | 8 => {
                    v[dst] = v[c[pc] as usize];
                    pc += 1
                }
                10..=12 => v[dst] = ret,
                15..=17 => return Ok(v[dst]),
                0x12 => v[a] = (u as i16 >> 12) as Word,
                0x13 | 0x16 => {
                    v[dst] = c[pc] as i16 as Word;
                    pc += 1
                }
                0x14 => {
                    v[dst] = int(pc) as Word;
                    pc += 2
                }
                0x15 | 0x19 => {
                    v[dst] = (c[pc] as i16 as Word) << if op == 0x15 { 16 } else { 48 };
                    pc += 1
                }
                0x18 => {
                    v[dst] = int(pc) as u32 as Word | ((int(pc + 2) as Word) << 32);
                    pc += 4
                }
                0x1a => {
                    v[dst] = self.alloc(&self.dex.strings[c[pc] as usize])?;
                    pc += 1
                }
                0x1f => pc += 1,
                0x21 => v[a] = self.obj(v[b])?.array.len() as Word,
                0x22 => {
                    v[dst] = self.alloc("")?;
                    pc += 1
                }
                0x23 => {
                    let n = v[b] as usize;
                    if n > 256 {
                        return Err("Array too large");
                    }
                    v[a] = self.alloc("")?;
                    self.obj_mut(v[a])?.array.resize(n, 0);
                    pc += 1
                }
                0x28 => pc = jump(dst as i8 as i32),
                0x29 => pc = jump(c[pc] as i16 as i32),
                0x2b | 0x2c => {
                    let t = jump(int(pc));
                    pc += 2;
                    let n = c[t + 1] as usize;
                    let sparse = op == 0x2c;
                    for i in 0..n {
                        let key = if sparse {
                            int(t + 2 + 2 * i)
                        } else {
                            int(t + 2) + i as i32
                        };
                        if v[dst] == key as Word {
                            pc = jump(int(t + 2 + 2 * (if sparse { n } else { 1 }) + 2 * i));
                            break;
                        }
                    }
                }
                0x32..=0x3d => {
                    let (x, y) = if op >= 0x38 {
                        (v[dst], 0)
                    } else {
                        (v[a], v[b])
                    };
                    if [x == y, x != y, x < y, x >= y, x > y, x <= y][(op - 0x32) % 6] {
                        pc = jump(c[pc] as i16 as i32)
                    } else {
                        pc += 1
                    }
                }
                0x52..=0x58 => {
                    v[a] = *self.obj(v[b])?.fields.get(&c[pc]).unwrap_or(&0);
                    pc += 1
                }
                0x59..=0x5f => {
                    self.obj_mut(v[b])?.fields.insert(c[pc], v[a]);
                    pc += 1
                }
                0x6e..=0x72 | 0x74..=0x78 => {
                    let method = c[pc] as usize;
                    let regs = c[pc + 1] as usize;
                    pc += 2;
                    let argv: Vec<_> = if op >= 0x74 {
                        v[regs..regs + dst].to_vec()
                    } else {
                        (0..b)
                            .map(|i| v[if i == 4 { a } else { (regs >> (i * 4)) & 15 }])
                            .collect()
                    };
                    ret = self.call(method, &argv, depth + 1)?;
                }
                0x86 => v[a] = bits(v[b] as f64),
                0xb0 => v[a] = (v[a] as i32).wrapping_add(v[b] as i32) as Word,
                0xd8 => {
                    let t = c[pc] as usize;
                    v[dst] = (v[t & 255] as i32).wrapping_add((t >> 8) as i8 as i32) as Word;
                    pc += 1
                }
                0x31 | 0x46 | 0x4d | 0x90 | 0x9b | 0x9d | 0xab..=0xae => {
                    let t = c[pc] as usize;
                    pc += 1;
                    let (x, y) = (v[t & 255], v[t >> 8]);
                    v[dst] = match op {
                        0x31 => x.cmp(&y) as Word,
                        0x46 => *self.obj(x)?.array.get(y as usize).ok_or("Array bounds")?,
                        0x4d => {
                            *self
                                .obj_mut(x)?
                                .array
                                .get_mut(y as usize)
                                .ok_or("Array bounds")? = v[dst];
                            continue;
                        }
                        0x90 => (x as i32).wrapping_add(y as i32) as Word,
                        0x9b => x.wrapping_add(y),
                        0x9d => x.wrapping_mul(y),
                        0xab => bits(double(x) + double(y)),
                        0xac => bits(double(x) - double(y)),
                        0xad => bits(double(x) * double(y)),
                        _ => bits(double(x) / double(y)),
                    }
                }
                _ => {
                    eprintln!("Unsupported opcode {op:x} in {}", m.name);
                    return Err("Unsupported instruction");
                }
            }
        }
    }
    fn host(&mut self, class: &str, name: &str, args: &[Word]) -> R<Word> {
        let arg = |i: usize| args.get(i).copied().unwrap_or(0);
        let (x, y, z) = (arg(0), arg(1), arg(2));
        if class == "Ljava/lang/Math;" {
            let a = double(x);
            return Ok(bits(match name {
                "sin" => a.sin(),
                "cos" => a.cos(),
                "tan" => a.tan(),
                "sqrt" => a.sqrt(),
                "abs" => a.abs(),
                "pow" => a.powf(double(z)),
                "asin" => a.asin(),
                "acos" => a.acos(),
                "atan" => a.atan(),
                "exp" => a.exp(),
                "expm1" => a.exp_m1(),
                "log" => a.ln(),
                "log10" => a.log10(),
                "cbrt" => a.cbrt(),
                "ceil" => a.ceil(),
                "floor" => a.floor(),
                "round" => return Ok((a + 0.5).floor() as Word),
                _ => return Err("Unsupported function"),
            }));
        }
        Ok(match name {
            "<init>" | "setText" | "setSelection" | "setVisibility" => 0,
            "getId" => 0x7f090000,
            "getResources" => x,
            // Resource entries 0..7 from Bad Pixel Detector 0.2, res/values/colors.
            "getColor" => *[
                0, 0xff, 0xffff, 0xff00, 0xff00ff, 0xff0000, 0xffffff, 0xffff00,
            ]
            .get((y - 0x7f070000) as usize)
            .ok_or("Unknown color")?,
            "setBackgroundColor" => {
                self.color = Some(y);
                0
            }
            "findViewById" | "getText" => self.input,
            "toString" if class == "Ljava/lang/Double;" => self.alloc(&double(x).to_string())?,
            "toString" => {
                let s = self.obj(x)?.text.clone();
                self.alloc(&s)?
            }
            "length" => self.obj(x)?.text.len() as Word,
            "trim" => {
                let s = self.obj(x)?.text.trim().to_string();
                self.alloc(&s)?
            }
            "substring" => {
                let s = self
                    .obj(x)?
                    .text
                    .get(y as usize..z as usize)
                    .ok_or("Check expression")?
                    .to_string();
                self.alloc(&s)?
            }
            "charAt" => *self
                .obj(x)?
                .text
                .as_bytes()
                .get(y as usize)
                .ok_or("Check expression")? as Word,
            "equals" => (y != 0 && self.obj(x)?.text == self.obj(y)?.text) as Word,
            "append" => {
                let s = self.obj(y)?.text.clone();
                let t = &mut self.obj_mut(x)?.text;
                if s.len() + t.len() > 2048 {
                    return Err("Output limit");
                }
                t.push_str(&s);
                x
            }
            "valueOf" => {
                let id = self.alloc("")?;
                self.obj_mut(id)?.number = x;
                id
            }
            "doubleValue" if class == "Ljava/lang/Long;" => bits(self.obj(x)?.number as f64),
            "longValue" | "doubleValue" => self.obj(x)?.number,
            "add" if class == "Ljava/util/List;" => {
                self.obj_mut(x)?.array.push(y);
                1
            }
            "put" | "add" | "remove" | "get" => {
                let key = self.obj(y)?.text.clone();
                let t = &mut self.obj_mut(x)?.table;
                match name {
                    "put" => t.insert(key, z).unwrap_or(0),
                    "add" => t.insert(key, y).is_none() as Word,
                    "remove" => t.remove(&key).is_some() as Word,
                    _ => *t.get(&key).unwrap_or(&0),
                }
            }
            "clear" => {
                self.obj_mut(x)?.table.clear();
                0
            }
            _ => {
                eprintln!("Missing {class}->{name}");
                return Err("Unsupported expression");
            }
        })
    }
}
