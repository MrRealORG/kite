//! DEX file parser. Every table index and offset is bounds-checked; nothing
//! here executes code. Supports DEX 035-041 and multiple classesN.dex files.
use super::{Reader, R};
use std::rc::Rc;

pub struct Proto {
    pub shorty: u32,
    pub ret: u32,
    pub params: Vec<u32>,
}
pub struct FieldId {
    pub class: u32,
    pub ty: u32,
    pub name: u32,
}
pub struct MethodId {
    pub class: u32,
    pub proto: u32,
    pub name: u32,
}
#[derive(Default)]
pub struct Handler {
    pub catches: Vec<(u32, u32)>,
    pub all: Option<u32>,
}
pub struct Try {
    pub start: u32,
    pub count: u32,
    pub handler: usize,
}
#[derive(Default)]
pub struct Code {
    pub regs: usize,
    pub ins: usize,
    pub insns: Vec<u16>,
    pub tries: Vec<Try>,
    pub handlers: Vec<Handler>,
}
pub struct EncMethod {
    pub idx: u32,
    pub flags: u32,
    pub code: Option<Rc<Code>>,
}
#[derive(Clone, Debug)]
pub enum Value {
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    Str(u32),
    Type(u32),
    Bool(bool),
    Null,
    Array(Vec<Value>),
    Enum(u32),
    Other,
}
pub struct ClassDef {
    pub ty: u32,
    pub flags: u32,
    pub sup: Option<u32>,
    pub ifaces: Vec<u32>,
    pub sfields: Vec<(u32, u32)>,
    pub ifields: Vec<(u32, u32)>,
    pub methods: Vec<EncMethod>,
    pub statics: Vec<Value>,
}
pub struct Dex {
    pub strings: Vec<Rc<str>>,
    pub types: Vec<u32>,
    pub protos: Vec<Proto>,
    pub fields: Vec<FieldId>,
    pub methods: Vec<MethodId>,
    pub classes: Vec<ClassDef>,
}

fn mutf8(b: &[u8]) -> String {
    let mut out: Vec<u16> = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let c = b[i] as u32;
        let (v, n) = if c < 0x80 {
            (c, 1)
        } else if c & 0xe0 == 0xc0 && i + 1 < b.len() {
            (((c & 0x1f) << 6) | (b[i + 1] as u32 & 0x3f), 2)
        } else if c & 0xf0 == 0xe0 && i + 2 < b.len() {
            (
                ((c & 0x0f) << 12) | ((b[i + 1] as u32 & 0x3f) << 6) | (b[i + 2] as u32 & 0x3f),
                3,
            )
        } else {
            (0xfffd, 1)
        };
        out.push(v as u16);
        i += n;
    }
    String::from_utf16_lossy(&out)
}

impl Dex {
    pub fn parse(bytes: &[u8]) -> R<Self> {
        let d = Reader(bytes);
        if bytes.len() < 112
            || d.slice(0, 4)? != b"dex\n"
            || !matches!(
                d.slice(4, 4)?,
                b"035\0" | b"037\0" | b"038\0" | b"039\0" | b"040\0" | b"041\0"
            )
        {
            return Err("Unsupported or invalid DEX header".into());
        }
        if d.u32(36)? != 0x70 || (d.u32(32)? as usize) < 112 || d.u32(32)? as usize > bytes.len() {
            return Err("Truncated DEX file".into());
        }
        let table = |p: usize, size: usize| -> R<(usize, usize)> {
            let n = d.u32(p)? as usize;
            let off = d.u32(p + 4)? as usize;
            if n > 1 << 20 {
                return Err("This DEX exceeds KITE's table limit".into());
            }
            d.slice(off, n * size)?;
            Ok((n, off))
        };
        let (ns, so) = table(56, 4)?;
        let mut strings = Vec::with_capacity(ns);
        for i in 0..ns {
            let mut p = d.u32(so + 4 * i)? as usize;
            d.leb(&mut p)?;
            let rest = bytes.get(p..).ok_or("Bad DEX string")?;
            let n = rest
                .iter()
                .take(1 << 20)
                .position(|x| *x == 0)
                .ok_or("Long DEX string")?;
            let s = &rest[..n];
            strings.push(if s.is_ascii() {
                Rc::from(std::str::from_utf8(s).unwrap_or(""))
            } else {
                Rc::from(mutf8(s).as_str())
            });
        }
        let (nt, to) = table(64, 4)?;
        let mut types = Vec::with_capacity(nt);
        for i in 0..nt {
            let s = d.u32(to + 4 * i)?;
            if s as usize >= ns {
                return Err("Invalid DEX type".into());
            }
            types.push(s);
        }
        let ty = |i: u32| -> R<u32> {
            if (i as usize) < nt {
                Ok(i)
            } else {
                Err("Bad DEX type index".into())
            }
        };
        let type_list = |off: usize| -> R<Vec<u32>> {
            if off == 0 {
                return Ok(vec![]);
            }
            let n = d.u32(off)? as usize;
            if n > 255 {
                return Err("Long type list".into());
            }
            (0..n).map(|i| ty(d.u16(off + 4 + 2 * i)? as u32)).collect()
        };
        let (np, po) = table(72, 12)?;
        let mut protos = Vec::with_capacity(np);
        for i in 0..np {
            let p = po + 12 * i;
            protos.push(Proto {
                shorty: d.u32(p)?,
                ret: ty(d.u32(p + 4)?)?,
                params: type_list(d.u32(p + 8)? as usize)?,
            });
        }
        let (nf, fo) = table(80, 8)?;
        let mut fields = Vec::with_capacity(nf);
        for i in 0..nf {
            let p = fo + 8 * i;
            let name = d.u32(p + 4)?;
            if name as usize >= ns {
                return Err("Invalid field name".into());
            }
            fields.push(FieldId {
                class: ty(d.u16(p)? as u32)?,
                ty: ty(d.u16(p + 2)? as u32)?,
                name,
            });
        }
        let (nm, mo) = table(88, 8)?;
        let mut methods = Vec::with_capacity(nm);
        for i in 0..nm {
            let p = mo + 8 * i;
            let proto = d.u16(p + 2)? as u32;
            let name = d.u32(p + 4)?;
            if proto as usize >= np || name as usize >= ns {
                return Err("Invalid method descriptor".into());
            }
            methods.push(MethodId {
                class: ty(d.u16(p)? as u32)?,
                proto,
                name,
            });
        }
        let (nc, co) = table(96, 32)?;
        let mut classes = Vec::with_capacity(nc);
        let mut words = 0usize;
        for i in 0..nc {
            let c = co + 32 * i;
            let sup = d.u32(c + 8)?;
            let mut def = ClassDef {
                ty: ty(d.u32(c)?)?,
                flags: d.u32(c + 4)?,
                sup: if sup == u32::MAX { None } else { Some(ty(sup)?) },
                ifaces: type_list(d.u32(c + 12)? as usize)?,
                sfields: vec![],
                ifields: vec![],
                methods: vec![],
                statics: vec![],
            };
            let mut p = d.u32(c + 24)? as usize;
            if p != 0 {
                let counts = [d.leb(&mut p)?, d.leb(&mut p)?, d.leb(&mut p)?, d.leb(&mut p)?];
                if counts.iter().sum::<usize>() > 65536 * 4 {
                    return Err("Too many class members".into());
                }
                for (k, &n) in counts.iter().enumerate() {
                    let mut id = 0usize;
                    for _ in 0..n {
                        id += d.leb(&mut p)?;
                        let flags = d.leb(&mut p)? as u32;
                        if k < 2 {
                            if id >= nf {
                                return Err("Invalid DEX field index".into());
                            }
                            if k == 0 {
                                def.sfields.push((id as u32, flags))
                            } else {
                                def.ifields.push((id as u32, flags))
                            }
                            continue;
                        }
                        if id >= nm {
                            return Err("Invalid DEX method index".into());
                        }
                        let off = d.leb(&mut p)?;
                        let code = if off == 0 {
                            None
                        } else {
                            let code = parse_code(d, off)?;
                            words += code.insns.len();
                            if words > 40_000_000 {
                                return Err("DEX code exceeds runtime limits".into());
                            }
                            Some(Rc::new(code))
                        };
                        def.methods.push(EncMethod {
                            idx: id as u32,
                            flags,
                            code,
                        });
                    }
                    if k == 2 || k == 3 {
                        // direct and virtual ids restart their delta encoding
                    }
                }
            }
            let mut v = d.u32(c + 28)? as usize;
            if v != 0 {
                let n = d.leb(&mut v)?;
                if n > 65536 {
                    return Err("Too many static values".into());
                }
                for _ in 0..n {
                    def.statics.push(value(d, &mut v, 0)?)
                }
            }
            classes.push(def);
        }
        Ok(Self {
            strings,
            types,
            protos,
            fields,
            methods,
            classes,
        })
    }
    pub fn ty(&self, t: u32) -> &str {
        &self.strings[self.types[t as usize] as usize]
    }
    pub fn desc(&self, proto: u32) -> String {
        let p = &self.protos[proto as usize];
        let mut s = String::from("(");
        for &t in &p.params {
            s += self.ty(t)
        }
        s.push(')');
        s += self.ty(p.ret);
        s
    }
}

fn parse_code(d: Reader, off: usize) -> R<Code> {
    let regs = d.u16(off)? as usize;
    let ins = d.u16(off + 2)? as usize;
    let tries_n = d.u16(off + 6)? as usize;
    let n = d.u32(off + 12)? as usize;
    if ins > regs || n > 1 << 22 {
        return Err("DEX method exceeds runtime limits".into());
    }
    let insns = d
        .slice(off + 16, n * 2)?
        .chunks_exact(2)
        .map(|s| u16::from_le_bytes([s[0], s[1]]))
        .collect();
    let mut code = Code {
        regs,
        ins,
        insns,
        ..Default::default()
    };
    if tries_n > 0 {
        let mut t = off + 16 + n * 2;
        if n % 2 == 1 {
            t += 2
        }
        let hbase = t + tries_n * 8;
        let mut offsets = vec![];
        for i in 0..tries_n {
            let p = t + 8 * i;
            offsets.push((d.u32(p)?, d.u16(p + 4)? as u32, d.u16(p + 6)? as usize));
        }
        let mut hp = hbase;
        let count = d.leb(&mut hp)?;
        let mut by_off = std::collections::HashMap::new();
        for _ in 0..count.min(65536) {
            let rel = hp - hbase;
            let size = sleb(d, &mut hp)?;
            let mut h = Handler::default();
            for _ in 0..size.unsigned_abs().min(1024) {
                let t = d.leb(&mut hp)? as u32;
                let addr = d.leb(&mut hp)? as u32;
                h.catches.push((t, addr));
            }
            if size <= 0 {
                h.all = Some(d.leb(&mut hp)? as u32);
            }
            by_off.insert(rel, code.handlers.len());
            code.handlers.push(h);
        }
        for (start, count, h) in offsets {
            let handler = *by_off.get(&h).ok_or("Invalid DEX handler")?;
            code.tries.push(Try {
                start,
                count,
                handler,
            });
        }
    }
    Ok(code)
}
fn sleb(d: Reader, p: &mut usize) -> R<i32> {
    let mut x: i32 = 0;
    let mut shift = 0;
    loop {
        let b = d.byte(*p)?;
        *p += 1;
        x |= ((b & 127) as i32) << shift;
        shift += 7;
        if b < 128 {
            if shift < 32 && b & 0x40 != 0 {
                x |= -1 << shift
            }
            return Ok(x);
        }
        if shift >= 35 {
            return Err("Invalid DEX integer".into());
        }
    }
}
fn value(d: Reader, p: &mut usize, depth: usize) -> R<Value> {
    if depth > 8 {
        return Err("Nested DEX value".into());
    }
    let tag = d.byte(*p)?;
    *p += 1;
    let kind = tag & 31;
    let arg = (tag >> 5) as usize;
    let mut raw = |signed: bool| -> R<u64> {
        let n = arg + 1;
        let mut v = 0u64;
        for i in 0..n {
            v |= (d.byte(*p + i)? as u64) << (8 * i)
        }
        *p += n;
        if signed && n < 8 {
            let s = 64 - 8 * n as u32;
            v = ((v << s) as i64 >> s) as u64
        }
        Ok(v)
    };
    Ok(match kind {
        0 | 2 | 4 => Value::Int(raw(true)? as i32),
        3 => Value::Int(raw(false)? as i32),
        6 => Value::Long(raw(true)? as i64),
        0x10 => Value::Float(f32::from_bits(((raw(false)? << (8 * (3 - arg.min(3)))) & 0xffff_ffff) as u32)),
        0x11 => Value::Double(f64::from_bits(raw(false)? << (8 * (7 - arg.min(7))))),
        0x17 => Value::Str(raw(false)? as u32),
        0x18 => Value::Type(raw(false)? as u32),
        0x1b => Value::Enum(raw(false)? as u32),
        0x15 | 0x16 | 0x19 | 0x1a => {
            raw(false)?;
            Value::Other
        }
        0x1c => {
            let n = d.leb(p)?;
            if n > 65536 {
                return Err("Long DEX array value".into());
            }
            Value::Array((0..n).map(|_| value(d, p, depth + 1)).collect::<R<_>>()?)
        }
        0x1d => {
            d.leb(p)?;
            let n = d.leb(p)?;
            for _ in 0..n.min(4096) {
                d.leb(p)?;
                value(d, p, depth + 1)?;
            }
            Value::Other
        }
        0x1e => Value::Null,
        0x1f => Value::Bool(arg != 0),
        _ => return Err("Invalid DEX value".into()),
    })
}
