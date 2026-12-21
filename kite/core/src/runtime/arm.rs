//! Translate a restricted class of AArch64 leaf functions into register
//! operations and private stack offsets. No host pointers or system calls.
use super::{HashMap, Reader, R};
use std::sync::Arc;

#[derive(Clone, Copy, Debug)]
enum Op {
    Imm(u32),
    AddImm(u32, bool),
    AddReg(u8, bool),
    MulAdd(usize, bool),
    LogicImm(u32, u32),
    LogicReg(u32),
    MovKeep(u32, u32),
    Adjust(usize, bool),
    Stack {
        offset: i32,
        width: usize,
        load: bool,
    },
    Ret,
    Nop,
}
#[derive(Debug)]
struct Ins {
    op: Op,
    d: usize,
    n: usize,
    m: usize,
}
type Block = Vec<Ins>;

fn decode(w: u32) -> R<Ins> {
    let d = (w & 31) as usize;
    let n = ((w >> 5) & 31) as usize;
    let m = ((w >> 16) & 31) as usize;
    let imm = ((w >> 10) & 4095) << if w & (1 << 22) != 0 { 12 } else { 0 };
    let shift = ((w >> 21) & 1) * 16;
    let val = ((w >> 5) & 65535) << shift;
    let sub = w & (1 << 30) != 0;
    let op = match w {
        _ if w & 0xbf8003ff == 0x910003ff => Op::Adjust(imm as usize, sub),
        _ if n == 31
            && w >> 30 < 3
            && (w & 0x3f800000 == 0x39000000 || w & 0x3f800c00 == 0x38000000) =>
        {
            let width = 1usize << (w >> 30);
            let offset = if w & (1 << 24) != 0 {
                (((w >> 10) & 4095) as usize * width) as i32
            } else {
                ((w << 11) as i32) >> 23
            };
            Op::Stack {
                offset,
                width,
                load: w & (1 << 22) != 0,
            }
        }
        0xd65f03c0 => Op::Ret,
        0xd503201f | 0xd503245f => Op::Nop,
        _ if w & 0xff800000 == 0x52800000 => Op::Imm(val),
        _ if w & 0xff800000 == 0x12800000 => Op::Imm(!val),
        _ if w & 0xff800000 == 0x72800000 => Op::MovKeep(!(65535 << shift), val),
        _ if w & 0xbf800000 == 0x11000000 && n != 31 && d != 31 => Op::AddImm(imm, sub),
        _ if w & 0xbfe08000 == 0x0b000000 => Op::AddReg(((w >> 10) & 31) as u8, sub),
        _ if w & 0xffe00000 == 0x1b000000 => Op::MulAdd(((w >> 10) & 31) as usize, w & 0x8000 != 0),
        _ if w & 0x9fe0fc00 == 0x0a000000 && w >> 29 != 3 => Op::LogicReg(w >> 29),
        _ if w & 0x9fc00000 == 0x12000000 && w >> 29 != 3 => {
            let s = (w >> 10) & 63;
            let rot = (w >> 16) & 63;
            if s >= 31 {
                return Err("Unsupported replicated ARM mask".into());
            }
            Op::LogicImm(((1u32 << (s + 1)) - 1).rotate_right(rot & 31), w >> 29)
        }
        _ => return Err(format!("Unsupported AArch64 instruction 0x{w:08x}")),
    };
    Ok(Ins { op, d, n, m })
}
fn translate(code: &[u8]) -> R<Block> {
    if code.is_empty() || code.len() > 4096 || code.len() % 4 != 0 {
        return Err("Expected a small ARM64 leaf function".into());
    }
    let mut block = vec![];
    for p in (0..code.len()).step_by(4) {
        let ins = decode(Reader(code).u32(p)?)?;
        let done = matches!(ins.op, Op::Ret);
        block.push(ins);
        if done {
            return Ok(block);
        }
    }
    Err("Missing ARM64 return".into())
}
fn run(block: &Block, args: &[i32]) -> R<i32> {
    if args.len() > 6 {
        return Err("ARM argument limit".into());
    }
    let mut regs = [None; 32];
    regs[31] = Some(0u32);
    for (i, &x) in args.iter().enumerate() {
        regs[2 + i] = Some(x as u32)
    }
    let logic = |a: u32, b: u32, kind| match kind {
        0 => a & b,
        1 => a | b,
        _ => a ^ b,
    };
    let sum = |x: u32, y: u32, subtract| {
        if subtract {
            x.wrapping_sub(y)
        } else {
            x.wrapping_add(y)
        }
    };
    let mut stack = [0u8; 4096];
    let mut valid = [false; 4096];
    let mut sp = stack.len();
    for ins in block {
        let read = |i: usize| regs[i].ok_or("ARM function depends on an unavailable register");
        let a = || read(ins.n);
        let b = || read(ins.m);
        let value = match ins.op {
            Op::Nop => continue,
            Op::Adjust(n, down) => {
                let next = if down {
                    sp.checked_sub(n)
                } else {
                    sp.checked_add(n)
                }
                .filter(|&p| p <= stack.len())
                .ok_or("ARM stack limit")?;
                if next < sp {
                    valid[next..sp].fill(false)
                }
                sp = next;
                continue;
            }
            Op::Stack {
                offset,
                width,
                load,
            } => {
                let p = sp
                    .checked_add_signed(offset as isize)
                    .filter(|&p| p >= sp && p <= stack.len() - width && sp % 16 == 0)
                    .ok_or("ARM stack bounds")?;
                let range = p..p + width;
                if load {
                    if !valid[range.clone()].iter().all(|b| *b) {
                        return Err("Uninitialized ARM stack".into());
                    }
                    let mut bytes = [0; 4];
                    bytes[..width].copy_from_slice(&stack[range]);
                    u32::from_le_bytes(bytes)
                } else {
                    stack[range.clone()].copy_from_slice(&read(ins.d)?.to_le_bytes()[..width]);
                    valid[range].fill(true);
                    continue;
                }
            }
            Op::Ret if sp != stack.len() => return Err("Unbalanced ARM stack".into()),
            Op::Ret => return Ok(read(0)? as i32),
            Op::Imm(v) => v,
            Op::MovKeep(mask, v) => (read(ins.d)? & mask) | v,
            Op::AddImm(v, sub) => sum(a()?, v, sub),
            Op::AddReg(shift, sub) => sum(a()?, b()? << shift, sub),
            Op::MulAdd(r, sub) => sum(read(r)?, a()?.wrapping_mul(b()?), sub),
            Op::LogicReg(k) => logic(a()?, b()?, k),
            Op::LogicImm(v, k) => logic(a()?, v, k),
        };
        if ins.d != 31 {
            regs[ins.d] = Some(value)
        }
    }
    Err("No ARM result".into())
}
fn offset(d: Reader, p: usize) -> R<usize> {
    let v = u64::from_le_bytes(d.slice(p, 8)?.try_into().map_err(|_| "Bad ELF word")?);
    if v > u32::MAX as u64 {
        return Err("ELF offset too large".into());
    }
    Ok(v as usize)
}
#[derive(Default)]
pub struct Libraries {
    images: HashMap<String, Arc<[u8]>>,
    functions: HashMap<String, R<Block>>,
}
impl Libraries {
    pub fn add(&mut self, name: String, bytes: Vec<u8>) {
        self.images.insert(name, bytes.into());
    }
    pub fn reset(&self) -> Self {
        Self {
            images: self.images.clone(),
            functions: HashMap::new(),
        }
    }
    pub fn load(&mut self, name: &str) -> R<()> {
        let bytes = self
            .images
            .get(&format!("lib/arm64-v8a/lib{name}.so"))
            .ok_or_else(|| format!("No supported ARM64 library for {name}"))?;
        let d = Reader(bytes);
        if d.slice(0, 6)? != b"\x7fELF\x02\x01"
            || d.u16(16)? != 3
            || d.u16(18)? != 183
            || d.u16(58)? != 64
        {
            return Err("Expected an ARM64 shared object".into());
        }
        let base = offset(d, 40)?;
        let count = d.u16(60)? as usize;
        if count > 1024 {
            return Err("Too many ELF sections".into());
        }
        let section = |i: usize| -> R<Reader> {
            if i >= count {
                return Err("ELF section index".into());
            }
            Ok(Reader(d.slice(base + i * 64, 64)?))
        };
        let data = |s: Reader| d.slice(offset(s, 24)?, offset(s, 32)?);
        let mut symbols = 0;
        let mut size = 0;
        for i in 0..count {
            let sec = section(i)?;
            if sec.u32(4)? != 11 {
                continue;
            }
            let names = data(section(sec.u32(40)? as usize)?)?;
            let table = data(sec)?;
            symbols += table.len() / 24;
            if symbols > 4096 || offset(sec, 56)? != 24 {
                return Err("Unsupported ELF symbols".into());
            }
            for sym in table.chunks_exact(24) {
                let s = Reader(sym);
                let idx = s.u16(6)? as usize;
                if idx == 0 || s.byte(4)? & 15 != 2 {
                    continue;
                }
                let start = s.u32(0)? as usize;
                let Some(rest) = names.get(start..) else {
                    continue;
                };
                let Some(end) = rest.iter().take(512).position(|b| *b == 0) else {
                    continue;
                };
                let Ok(key) = std::str::from_utf8(&rest[..end]) else {
                    continue;
                };
                if !key.starts_with("Java_") {
                    continue;
                }
                let text = section(idx)?;
                if text.u32(4)? != 1 || text.u32(8)? & 4 == 0 {
                    continue;
                }
                let p = offset(s, 8)?
                    .checked_sub(offset(text, 16)?)
                    .ok_or("ELF address outside section")?;
                let n = offset(s, 16)?;
                size += n;
                if size > 262144 || self.functions.len() > 256 {
                    return Err("ARM translation limit".into());
                }
                let code = Reader(data(text)?).slice(p, n)?;
                self.functions.insert(key.into(), translate(code));
            }
        }
        Ok(())
    }
    pub fn invoke(
        &self,
        class: &str,
        name: &str,
        shorty: &str,
        args: &[i32],
        is_static: bool,
        fuel: &mut usize,
    ) -> R<i32> {
        if !shorty.starts_with('I') || !shorty.bytes().all(|b| b == b'I') {
            return Err("ARM64 bridge only supports integer JNI signatures".into());
        }
        let args = args
            .get(if is_static { 0 } else { 1 }..)
            .ok_or("Missing JNI receiver")?;
        if args.len() + 1 != shorty.len() {
            return Err("Invalid JNI signature".into());
        }
        let escape = |s: &str| s.replace('_', "_1").replace('/', "_");
        let key = format!(
            "Java_{}_{}",
            escape(class.trim_start_matches('L').trim_end_matches(';')),
            escape(name)
        );
        let block = self
            .functions
            .get(&key)
            .ok_or_else(|| format!("No translated JNI export {key}"))?
            .as_ref()
            .map_err(Clone::clone)?;
        *fuel = fuel
            .checked_sub(block.len())
            .ok_or("ARM instruction budget exhausted")?;
        run(block, args)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stack_operations() {
        let exec = |words: &[u32]| {
            run(
                &translate(
                    &words
                        .iter()
                        .flat_map(|x| x.to_le_bytes())
                        .collect::<Vec<_>>(),
                )?,
                &[0x12345678],
            )
        };
        for (store, load, result) in [
            (0x390003e2, 0x394003e0, 0x78),
            (0x790003e2, 0x794003e0, 0x5678),
            (0xb9000fe2, 0xb9400fe0, 0x12345678),
            (0xb80043e2, 0xb84043e0, 0x12345678),
        ] {
            assert_eq!(
                exec(&[0xd10043ff, store, load, 0x910043ff, 0xd65f03c0]),
                Ok(result)
            );
        }
        for w in [0xb94003e0, 0xb90013e2, 0xb85fc3e0] {
            assert!(exec(&[0xd10043ff, w, 0x910043ff, 0xd65f03c0]).is_err());
        }
        assert!(exec(&[0xb9400040, 0xd65f03c0]).is_err());
    }
    #[test]
    fn translate_sum() {
        let bytes = [0x0b020068u32, 0x12002500, 0xd65f03c0]
            .map(u32::to_le_bytes)
            .concat();
        let code = translate(&bytes).unwrap();
        assert_eq!(run(&code, &[1023, 8]).unwrap(), 7);
        assert!(run(&code, &[]).is_err());
    }
    #[test]
    fn decline_unknown() {
        assert!(translate(&[0; 4]).is_err());
        assert!(translate(&[1, 2, 3]).is_err());
    }
}
