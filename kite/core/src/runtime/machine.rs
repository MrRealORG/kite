use super::{bridge::State, HashMap, Reader, R};
#[derive(Default)]
struct Method {
    flags: usize,
    class: usize,
    name: usize,
    shorty: usize,
    regs: usize,
    ins: usize,
    code: Vec<u16>,
}
fn wide(r: &[i32], i: usize) -> i64 {
    r[i] as u32 as i64 | ((r[i + 1] as i64) << 32)
}
fn store64(r: &mut [i32], i: usize, v: i64) {
    r[i] = v as i32;
    r[i + 1] = (v >> 32) as i32
}
fn double(r: &[i32], i: usize) -> f64 {
    f64::from_bits(wide(r, i) as u64)
}
pub struct Program {
    init: HashMap<usize, usize>,
    fields: Vec<(usize, usize)>,
    strings: Vec<String>,
    types: Vec<usize>,
    methods: Vec<Method>,
    statics: HashMap<u16, i32>,
}
fn index(s: &[usize], i: usize) -> R<usize> {
    s.get(i).copied().ok_or("Bad DEX type".into())
}
impl Program {
    pub fn parse(bytes: &[u8]) -> R<Self> {
        let d = Reader(bytes);
        if d.slice(0, 4)? != b"dex\n"
            || !matches!(
                d.slice(4, 4)?,
                b"035\0" | b"037\0" | b"038\0" | b"039\0" | b"040\0"
            )
            || d.u32(32)? as usize != bytes.len()
        {
            return Err("Unsupported or invalid DEX header".into());
        }
        let table = |p: usize, size: usize| -> R<Vec<usize>> {
            let n = d.u32(p)? as usize;
            let off = d.u32(p + 4)? as usize;
            if n > 65536 {
                return Err("This DEX exceeds KITE's table limit".into());
            }
            d.slice(off, n * size)?;
            Ok((0..n).map(|i| off + i * size).collect())
        };
        let mut strings = vec![];
        let mut budget = 8usize << 20;
        for off in table(56, 4)? {
            let mut p = d.u32(off)? as usize;
            d.leb(&mut p)?;
            let bytes = bytes.get(p..).ok_or("Bad DEX string")?;
            let n = bytes
                .iter()
                .take(65536)
                .position(|x| *x == 0)
                .ok_or("Long DEX string")?;
            budget = budget.checked_sub(n).ok_or("Too much DEX text")?;
            strings.push(String::from_utf8_lossy(&bytes[..n]).into_owned());
        }
        let mut types = vec![];
        for p in table(64, 4)? {
            let i = d.u32(p)? as usize;
            if strings.get(i).is_none_or(|v| v.len() > 512) {
                return Err("Invalid DEX type".into());
            }
            types.push(i)
        }
        let mut fields = vec![];
        for p in table(80, 8)? {
            let name = d.u32(p + 4)? as usize;
            if name >= strings.len() {
                return Err("Invalid field name".into());
            }
            fields.push((index(&types, d.u16(p)? as usize)?, name));
        }
        let protos = table(72, 12)?;
        let mut methods = vec![];
        for p in table(88, 8)? {
            let class = index(&types, d.u16(p)? as usize)?;
            let name = d.u32(p + 4)? as usize;
            let proto = d.u16(p + 2)? as usize;
            if strings.get(name).is_none_or(|s| s.len() > 256) || proto >= protos.len() {
                return Err("Invalid method descriptor".into());
            }
            let shorty = d.u32(protos[proto])? as usize;
            if strings
                .get(shorty)
                .is_none_or(|s| s.is_empty() || s.len() > 256)
            {
                return Err("Invalid DEX prototype".into());
            }
            methods.push(Method {
                shorty,
                class,
                name,
                ..Default::default()
            })
        }
        let mut statics = HashMap::new();
        let mut total = 0;
        let mut words = 0;
        for c in table(96, 32)? {
            let mut p = d.u32(c + 24)? as usize;
            if p == 0 {
                continue;
            }
            let sf = d.leb(&mut p)?;
            let nf = d.leb(&mut p)?;
            let counts = [d.leb(&mut p)?, d.leb(&mut p)?];
            total += sf + nf + counts[0] + counts[1];
            if total > 200000 {
                return Err("Too many class members".into());
            }
            let mut field = 0;
            let mut values = d.u32(c + 28)? as usize;
            let n = if values == 0 { 0 } else { d.leb(&mut values)? };
            for i in 0..sf + nf {
                if i == sf {
                    field = 0
                }
                field += d.leb(&mut p)?;
                d.leb(&mut p)?;
                if i < n && i < sf {
                    let tag = d.byte(values)?;
                    values += 1;
                    let k = tag & 31;
                    let size = (tag >> 5) as usize + 1;
                    if k == 31 {
                        statics.insert(field as u16, (tag >> 5) as i32);
                    } else if k == 28 || k == 29 {
                        return Err("Complex static DEX initializer".into());
                    } else if k != 30 {
                        let mut val = 0u64;
                        for j in 0..size {
                            val |= (d.byte(values + j)? as u64) << (8 * j)
                        }
                        values += size;
                        if matches!(k, 0 | 2 | 3 | 4) {
                            let shift = (8 - size) * 8;
                            statics.insert(field as u16, ((val << shift) as i64 >> shift) as i32);
                        }
                    }
                }
            }
            for count in counts {
                let mut id = 0;
                for _ in 0..count {
                    id += d.leb(&mut p)?;
                    let flags = d.leb(&mut p)?;
                    methods.get_mut(id).ok_or("Invalid DEX method index")?.flags = flags;
                    let off = d.leb(&mut p)?;
                    if off == 0 {
                        continue;
                    }
                    let m = methods.get_mut(id).ok_or("Invalid method index")?;
                    m.regs = d.u16(off)? as usize;
                    m.ins = d.u16(off + 2)? as usize;
                    let n = d.u32(off + 12)? as usize;
                    words += n;
                    if words > 3000000 || m.regs > 512 || m.ins > m.regs {
                        return Err("DEX method exceeds runtime limits".into());
                    }
                    m.code = d
                        .slice(off + 16, n * 2)?
                        .chunks_exact(2)
                        .map(|s| u16::from_le_bytes([s[0], s[1]]))
                        .collect()
                }
            }
        }
        Ok(Self {
            types,
            init: methods
                .iter()
                .enumerate()
                .filter(|(_, m)| strings[m.name] == "<clinit>" && !m.code.is_empty())
                .map(|(i, m)| (m.class, i))
                .collect(),
            strings,
            fields,
            methods,
            statics,
        })
    }
    pub fn initialize(&self, state: &mut State) {
        state.statics = self.statics.clone();
        for (i, &(c, k)) in self.fields.iter().enumerate() {
            if self.strings[c] == "Landroid/os/Build$VERSION;" && self.strings[k] == "SDK_INT" {
                state.statics.insert(i as u16, 16);
            }
        }
    }
    pub fn named(
        &self,
        state: &mut State,
        class: &str,
        name: &str,
        args: &[i32],
    ) -> R<Option<i32>> {
        let i = self.methods.iter().position(|m| {
            self.strings[m.class] == class
                && self.strings[m.name] == name
                && m.ins == args.len()
                && !m.code.is_empty()
        });
        i.map(|i| self.call(state, i, args, 0)).transpose()
    }
    fn initialize_class(&self, state: &mut State, cls: usize, depth: usize) -> R<()> {
        if let Some(id) = self.init.get(&cls) {
            if state.initialized.insert(cls) {
                self.call(state, *id, &[], depth + 1)?;
            }
        }
        Ok(())
    }
    fn call(&self, state: &mut State, id: usize, args: &[i32], depth: usize) -> R<i32> {
        if depth >= 32 {
            return Err("DEX call depth exceeded".into());
        }
        let m = self.methods.get(id).ok_or("Invalid invoke target")?;
        if self.strings[m.name] == "<clinit>" {
            state.initialized.insert(m.class);
        } else if m.flags & 8 != 0 {
            self.initialize_class(state, m.class, depth)?;
        }
        if m.flags & 0x100 != 0 {
            return state.libraries.invoke(
                &self.strings[m.class],
                &self.strings[m.name],
                &self.strings[m.shorty],
                args,
                m.flags & 8 != 0,
                &mut state.fuel,
            );
        }
        if m.code.is_empty() {
            let name = self.strings[m.name].as_str();
            let class = self.strings[m.class].as_str();
            if class == "Ljava/lang/Math;"
                && args.len() >= 2
                && self.strings[m.shorty].starts_with("DD")
            {
                let a = double(args, 0);
                let v = match name {
                    "sqrt" => a.sqrt(),
                    "pow" if args.len() == 4 => a.powf(double(args, 2)),
                    "sin" => a.sin(),
                    "cos" => a.cos(),
                    "abs" => a.abs(),
                    "exp" => a.exp(),
                    "floor" => a.floor(),
                    "ceil" => a.ceil(),
                    "toRadians" => a.to_radians(),
                    "toDegrees" => a.to_degrees(),
                    _ => return Err(format!("Unsupported math {name}")),
                };
                return Ok(state.result64(v.to_bits() as i64));
            }
            if name == "isNaN" && class == "Ljava/lang/Double;" && args.len() == 2 {
                return Ok(double(args, 0).is_nan() as i32);
            }
            if matches!(name, "setContentView" | "inflate")
                && args.len() > 1
                && state.layout(args[1])
            {
                let root = state.create_layout(args[1])?;
                for (k, cls) in state.custom.drain(..).collect::<Vec<_>>() {
                    if let Some((id, _)) = self.methods.iter().enumerate().find(|(_, m)| {
                        self.strings[m.class] == cls
                            && self.strings[m.name] == "<init>"
                            && m.ins == 3
                            && !m.code.is_empty()
                    }) {
                        let attrs = state.alloc("Landroid/util/AttributeSet;")?;
                        self.call(state, id, &[k, state.activity, attrs], depth + 1)?;
                    }
                }
                if name == "setContentView" {
                    state.root = root;
                    return Ok(0);
                }
                return Ok(root);
            }
            return state.host(
                &self.strings[m.class],
                &self.strings[m.name],
                &self.strings[m.shorty],
                args,
            );
        }
        if args.len() != m.ins {
            return Err("Bad DEX argument count".into());
        }
        let mut regs = vec![0i32; 512];
        regs[m.regs - m.ins..m.regs].copy_from_slice(args);
        let mut pc = 0;
        let mut ret = 0;
        let word = |p: usize| m.code.get(p).copied().ok_or("Invalid DEX address");
        let int = |p: usize| -> R<i32> { Ok(word(p)? as i32 | ((word(p + 1)? as i32) << 16)) };
        loop {
            state.fuel = state
                .fuel
                .checked_sub(1)
                .ok_or("DEX instruction budget exhausted")?;
            let at = pc;
            let u = word(pc)? as usize;
            pc += 1;
            let op = u & 255;
            let dst = u >> 8;
            let a = dst & 15;
            let b = dst >> 4;
            let jump = |diff: i32| -> R<usize> {
                let t = at as i64 + diff as i64;
                if t < 0 || t >= m.code.len() as i64 {
                    Err("Invalid DEX branch".into())
                } else {
                    Ok(t as usize)
                }
            };
            match op {
                0 => (),
                1 | 7 => regs[a] = regs[b],
                2 | 8 => {
                    regs[dst] = *regs.get(word(pc)? as usize).ok_or("Bad register")?;
                    pc += 1
                }
                3 | 9 => {
                    let x = word(pc)? as usize;
                    let y = word(pc + 1)? as usize;
                    pc += 2;
                    let value = *regs.get(y).ok_or("Bad register")?;
                    *regs.get_mut(x).ok_or("Bad register")? = value
                }
                4 => {
                    let v = wide(&regs, b);
                    store64(&mut regs, a, v)
                }
                5 | 6 => {
                    let (x, y) = if op == 5 {
                        (dst, word(pc)? as usize)
                    } else {
                        pc += 1;
                        (word(pc - 1)? as usize, word(pc)? as usize)
                    };
                    pc += 1;
                    if x >= 511 || y >= 511 {
                        return Err("Invalid wide register".into());
                    }
                    let v = wide(&regs, y);
                    store64(&mut regs, x, v)
                }
                11 => {
                    regs[dst] = ret;
                    regs[dst + 1] = state.high
                }
                16 => return Ok(state.result64(wide(&regs, dst))),
                10 | 12 => regs[dst] = ret,
                14 => return Ok(0),
                15 | 17 => return Ok(regs[dst]),
                0x12 => regs[a] = (u as i16 >> 12) as i32,
                0x13 => {
                    regs[dst] = word(pc)? as i16 as i32;
                    pc += 1
                }
                0x14 => {
                    regs[dst] = int(pc)?;
                    pc += 2
                }
                0x15 => {
                    regs[dst] = (word(pc)? as i32) << 16;
                    pc += 1
                }
                0x16..=0x19 => {
                    let v = match op {
                        0x16 => word(pc)? as i16 as i64,
                        0x17 => int(pc)? as i64,
                        0x18 => int(pc)? as u32 as i64 | ((int(pc + 2)? as i64) << 32),
                        _ => (word(pc)? as i64) << 48,
                    };
                    pc += [1, 2, 4, 1][op - 0x16];
                    store64(&mut regs, dst, v)
                }
                0x1c => {
                    regs[dst] =
                        state.string(&self.strings[index(&self.types, word(pc)? as usize)?])?;
                    pc += 1
                }
                0x20 => {
                    let class = &self.strings[index(&self.types, word(pc)? as usize)?];
                    regs[a] = (regs[b] != 0
                        && (class == "Ljava/lang/Object;" || state.obj(regs[b])?.class == *class))
                        as i32;
                    pc += 1
                }
                0x1a | 0x1b => {
                    let i = if op == 0x1b {
                        let i = int(pc)? as usize;
                        pc += 2;
                        i
                    } else {
                        pc += 1;
                        word(pc - 1)? as usize
                    };
                    regs[dst] = state.string(self.strings.get(i).ok_or("Invalid string index")?)?
                }
                0x1d | 0x1e => {
                    state.obj(regs[dst])?;
                }
                0x1f => pc += 1,
                0x21 => regs[a] = state.obj(regs[b])?.array.len() as i32,
                0x22 => {
                    let cls = index(&self.types, word(pc)? as usize)?;
                    self.initialize_class(state, cls, depth)?;
                    let class = &self.strings[cls];
                    regs[dst] = state.alloc(class)?;
                    pc += 1
                }
                0x23 => {
                    let n = regs[b] as usize;
                    if n > 2048 {
                        return Err("Array exceeds capacity".into());
                    }
                    state.charge(n * 4)?;
                    regs[a] = state.alloc("array")?;
                    state.object(regs[a])?.array.resize(n, 0);
                    pc += 1
                }
                0x24 | 0x25 => {
                    let packed = word(pc + 1)? as usize;
                    pc += 2;
                    if op == 0x24 && b > 5 {
                        return Err("Bad filled array".into());
                    }
                    let vals: Vec<i32> = if op == 0x25 {
                        regs.get(packed..packed + dst)
                            .ok_or("Invalid filled-array range")?
                            .to_vec()
                    } else {
                        (0..b)
                            .map(|i| regs[if i == 4 { a } else { (packed >> (4 * i)) & 15 }])
                            .collect()
                    };
                    state.charge(vals.len() * 4)?;
                    ret = state.alloc("array")?;
                    state.object(ret)?.array = vals;
                }
                0x26 => {
                    let t = jump(int(pc)?)?;
                    pc += 2;
                    if word(t)? != 0x300 {
                        return Err("Bad DEX array payload".into());
                    }
                    let width = word(t + 1)?;
                    let n = int(t + 2)? as usize;
                    if !matches!(width, 1 | 2 | 4) || n > 2048 {
                        return Err("Unsupported DEX array payload".into());
                    }
                    state.fuel = state.fuel.checked_sub(n).ok_or("Array budget")?;
                    let dest = state
                        .object(regs[dst])?
                        .array
                        .get_mut(..n)
                        .ok_or("Array bounds")?;
                    for (i, x) in dest.iter_mut().enumerate() {
                        *x = match width {
                            1 => (word(t + 4 + i / 2)? >> (8 * (i % 2))) as u8 as i32,
                            2 => word(t + 4 + i)? as i16 as i32,
                            _ => int(t + 4 + 2 * i)?,
                        }
                    }
                }
                0x27 => {
                    return Err(format!(
                        "Guest exception in {}.{}",
                        self.strings[m.class], self.strings[m.name]
                    ))
                }
                0x28 => pc = jump(dst as i8 as i32)?,
                0x29 => pc = jump(word(pc)? as i16 as i32)?,
                0x2a => pc = jump(int(pc)?)?,
                0x2b | 0x2c => {
                    let t = jump(int(pc)?)?;
                    pc += 2;
                    let n = word(t + 1)? as usize;
                    let sparse = op == 0x2c;
                    state.fuel = state.fuel.checked_sub(n).ok_or("Switch limit")?;
                    for i in 0..n {
                        let key = if sparse {
                            int(t + 2 + 2 * i)?
                        } else {
                            int(t + 2)?.wrapping_add(i as i32)
                        };
                        if regs[dst] == key {
                            pc = jump(int(t + 2 + 2 * (if sparse { n } else { 1 }) + 2 * i)?)?;
                            break;
                        }
                    }
                }
                0x2d..=0x31 => {
                    let p = word(pc)? as usize;
                    pc += 1;
                    let (i, j) = (p & 255, p >> 8);
                    let cmp = match op {
                        0x31 => Some(wide(&regs, i).cmp(&wide(&regs, j))),
                        0x2f | 0x30 => double(&regs, i).partial_cmp(&double(&regs, j)),
                        _ => f32::from_bits(regs[i] as u32)
                            .partial_cmp(&f32::from_bits(regs[j] as u32)),
                    };
                    regs[dst] = cmp
                        .map(|x| x as i32)
                        .unwrap_or(if op & 1 == 1 { -1 } else { 1 })
                }
                0x32..=0x3d => {
                    let (x, y) = if op >= 0x38 {
                        (regs[dst], 0)
                    } else {
                        (regs[a], regs[b])
                    };
                    if [x == y, x != y, x < y, x >= y, x > y, x <= y][(op - 0x32) % 6] {
                        pc = jump(word(pc)? as i16 as i32)?
                    } else {
                        pc += 1
                    }
                }
                0x44..=0x51 => {
                    let t = word(pc)? as usize;
                    pc += 1;
                    let (x, y) = (regs[t & 255], regs[t >> 8] as usize);
                    let cell = state.object(x)?.array.get_mut(y).ok_or("Array bounds")?;
                    if op < 0x4b {
                        regs[dst] = *cell
                    } else {
                        *cell = regs[dst]
                    }
                }
                0x52..=0x58 => {
                    let id = word(pc)?;
                    let (c, k) = *self.fields.get(id as usize).ok_or("Field index")?;
                    let obj = state.obj(regs[b])?;
                    if op == 0x53 {
                        regs[a + 1] = *obj.upper.get(&id).unwrap_or(&0)
                    }
                    regs[a] = match (self.strings[c].as_str(), self.strings[k].as_str()) {
                        ("Landroid/util/DisplayMetrics;", "density" | "scaledDensity") => {
                            1f32.to_bits() as i32
                        }
                        ("Landroid/util/DisplayMetrics;", "densityDpi") => 160,
                        ("Landroid/util/DisplayMetrics;", "widthPixels") => 480,
                        ("Landroid/util/DisplayMetrics;", "heightPixels") => 760,
                        ("Landroid/graphics/Paint$FontMetrics;", "ascent" | "top") => {
                            (-0.8 * obj.size as f32).to_bits() as i32
                        }
                        ("Landroid/graphics/Paint$FontMetrics;", "descent" | "bottom") => {
                            (0.2 * obj.size as f32).to_bits() as i32
                        }
                        ("Landroid/hardware/SensorEvent;", "values") => state.sensor_data,
                        _ => *obj.fields.get(&id).unwrap_or(&0),
                    };
                    pc += 1
                }
                0x59..=0x5f => {
                    let field = word(pc)?;
                    if !state.obj(regs[b])?.fields.contains_key(&field) {
                        state.charge(32)?
                    }
                    if op == 0x5a {
                        state.object(regs[b])?.upper.insert(field, regs[a + 1]);
                    }
                    state.object(regs[b])?.fields.insert(field, regs[a]);
                    pc += 1
                }
                0x60..=0x66 => {
                    self.initialize_class(
                        state,
                        self.fields.get(word(pc)? as usize).ok_or("Static field")?.0,
                        depth,
                    )?;
                    if op == 0x61 {
                        regs[dst + 1] = *state.upper.get(&word(pc)?).unwrap_or(&0)
                    }
                    regs[dst] = *state.statics.get(&word(pc)?).unwrap_or(&0);
                    pc += 1
                }
                0x67..=0x6d => {
                    if op == 0x68 {
                        state.upper.insert(word(pc)?, regs[dst + 1]);
                    }
                    state.statics.insert(word(pc)?, regs[dst]);
                    pc += 1
                }
                0x6e..=0x72 | 0x74..=0x78 => {
                    let method = word(pc)? as usize;
                    let packed = word(pc + 1)? as usize;
                    pc += 2;
                    if op < 0x74 && b > 5 {
                        return Err("Invalid call arity".into());
                    }
                    let argv: Vec<_> = if op >= 0x74 {
                        regs.get(packed..packed + dst)
                            .ok_or("Invalid register range")?
                            .to_vec()
                    } else {
                        (0..b)
                            .map(|i| regs[if i == 4 { a } else { (packed >> (i * 4)) & 15 }])
                            .collect()
                    };
                    ret = self.call(state, method, &argv, depth + 1)?;
                }
                0x7b => regs[a] = regs[b].wrapping_neg(),
                0x7c => regs[a] = !regs[b],
                0x7f => regs[a] = regs[b] ^ i32::MIN,
                0x81 | 0x83 | 0x89 => {
                    let v = match op {
                        0x81 => regs[b] as i64,
                        0x83 => (regs[b] as f64).to_bits() as i64,
                        _ => (f32::from_bits(regs[b] as u32) as f64).to_bits() as i64,
                    };
                    store64(&mut regs, a, v)
                }
                0x84 => regs[a] = regs[b],
                0x85 => regs[a] = (wide(&regs, b) as f32).to_bits() as i32,
                0x8a => regs[a] = double(&regs, b) as i32,
                0x8c => regs[a] = (double(&regs, b) as f32).to_bits() as i32,
                0xab..=0xaf | 0xcb..=0xcf | 0x9b..=0xa5 | 0xbb..=0xc5 => {
                    let (d, i, j, k) = if op < 0xb0 {
                        let p = word(pc)? as usize;
                        pc += 1;
                        (dst, p & 255, p >> 8, op)
                    } else {
                        (a, a, b, op - 32)
                    };
                    let v = if k >= 0xab {
                        let (x, y) = (double(&regs, i), double(&regs, j));
                        (match k {
                            0xab => x + y,
                            0xac => x - y,
                            0xad => x * y,
                            0xae => x / y,
                            _ => x % y,
                        })
                        .to_bits() as i64
                    } else {
                        let (x, y) = (wide(&regs, i), wide(&regs, j));
                        match k {
                            0x9b => x.wrapping_add(y),
                            0x9c => x.wrapping_sub(y),
                            0x9d => x.wrapping_mul(y),
                            0x9e if y != 0 => x.wrapping_div(y),
                            0x9f if y != 0 => x.wrapping_rem(y),
                            0xa0 => x & y,
                            0xa1 => x | y,
                            0xa2 => x ^ y,
                            0xa3 => x.wrapping_shl(y as u32),
                            0xa4 => x.wrapping_shr(y as u32),
                            0xa5 => (x as u64).wrapping_shr(y as u32) as i64,
                            _ => return Err("Division by zero".into()),
                        }
                    };
                    store64(&mut regs, d, v)
                }
                0x82 => regs[a] = (regs[b] as f32).to_bits() as i32,
                0x87 => regs[a] = f32::from_bits(regs[b] as u32) as i32,
                0x8d => regs[a] = regs[b] as i8 as i32,
                0x8e => regs[a] = regs[b] as u16 as i32,
                0x8f => regs[a] = regs[b] as i16 as i32,
                0x90..=0x9a | 0xa6..=0xaa | 0xb0..=0xba | 0xc6..=0xca | 0xd0..=0xe2 => {
                    let (target, kind, x, y) = match op {
                        0x90..=0xaa => {
                            let w = word(pc)? as usize;
                            pc += 1;
                            (dst, op - 0x90, regs[w & 255], regs[w >> 8])
                        }
                        0xb0..=0xca => (a, op - 0xb0, regs[a], regs[b]),
                        0xd0..=0xd7 => {
                            pc += 1;
                            (a, op - 0xd0, regs[b], word(pc - 1)? as i16 as i32)
                        }
                        _ => {
                            let w = word(pc)? as usize;
                            pc += 1;
                            (dst, op - 0xd8, regs[w & 255], (w >> 8) as i8 as i32)
                        }
                    };
                    regs[target] = match kind {
                        0 => x.wrapping_add(y),
                        1 if op >= 0xd0 => y.wrapping_sub(x),
                        1 => x.wrapping_sub(y),
                        2 => x.wrapping_mul(y),
                        3 | 4 if y == 0 => return Err("Division by zero".into()),
                        3 => x.wrapping_div(y),
                        4 => x.wrapping_rem(y),
                        5 => x & y,
                        6 => x | y,
                        7 => x ^ y,
                        8 => x.wrapping_shl(y as u32),
                        9 => x.wrapping_shr(y as u32),
                        10 => (x as u32).wrapping_shr(y as u32) as i32,
                        _ => {
                            let x = f32::from_bits(x as u32);
                            let y = f32::from_bits(y as u32);
                            (match kind {
                                22 => x + y,
                                23 => x - y,
                                24 => x * y,
                                25 => x / y,
                                _ => x % y,
                            })
                            .to_bits() as i32
                        }
                    }
                }
                _ => {
                    return Err(format!(
                        "Unsupported DEX opcode 0x{op:02x} in {}",
                        self.strings[m.name]
                    ))
                }
            }
        }
    }
}
