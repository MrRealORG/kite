//! AArch64 user-mode interpreter: integer, load/store (all addressing forms,
//! pairs, exclusives and LSE atomics), branches, scalar floating point and a
//! basic Advanced SIMD subset. Memory is a set of private regions; host
//! pointers are never exposed to guest code.
pub type R<T> = Result<T, String>;

pub struct Region {
    pub base: u64,
    pub data: Vec<u8>,
    pub write: bool,
}
pub struct Mem {
    pub regions: Vec<Region>,
    last: usize,
}
impl Mem {
    pub fn new() -> Self {
        Mem { regions: vec![], last: 0 }
    }
    pub fn map(&mut self, base: u64, size: usize, write: bool) {
        self.regions.push(Region { base, data: vec![0; size], write });
    }
    #[inline]
    fn find(&mut self, a: u64, n: usize) -> Option<(usize, usize)> {
        let l = self.last;
        if let Some(r) = self.regions.get(l) {
            if a >= r.base && a + n as u64 <= r.base + r.data.len() as u64 {
                return Some((l, (a - r.base) as usize));
            }
        }
        for (i, r) in self.regions.iter().enumerate() {
            if a >= r.base && a.checked_add(n as u64)? <= r.base + r.data.len() as u64 {
                self.last = i;
                return Some((i, (a - r.base) as usize));
            }
        }
        None
    }
    pub fn read(&mut self, a: u64, n: usize) -> R<&[u8]> {
        let (i, o) = self.find(a, n).ok_or_else(|| format!("Native code read unmapped memory at 0x{a:x}"))?;
        Ok(&self.regions[i].data[o..o + n])
    }
    pub fn write(&mut self, a: u64, b: &[u8]) -> R<()> {
        let (i, o) = self.find(a, b.len()).ok_or_else(|| format!("Native code wrote unmapped memory at 0x{a:x}"))?;
        self.regions[i].data[o..o + b.len()].copy_from_slice(b);
        Ok(())
    }
    pub fn rd(&mut self, a: u64, n: usize) -> R<u64> {
        let s = self.read(a, n)?;
        let mut v = [0u8; 8];
        v[..n].copy_from_slice(s);
        Ok(u64::from_le_bytes(v))
    }
    pub fn wr(&mut self, a: u64, n: usize, v: u64) -> R<()> {
        self.write(a, &v.to_le_bytes()[..n])
    }
    pub fn rd128(&mut self, a: u64) -> R<u128> {
        let s = self.read(a, 16)?;
        Ok(u128::from_le_bytes(s.try_into().unwrap()))
    }
    pub fn wr128(&mut self, a: u64, v: u128) -> R<()> {
        self.write(a, &v.to_le_bytes())
    }
    pub fn cstr(&mut self, a: u64, max: usize) -> R<String> {
        let mut out = vec![];
        for i in 0..max as u64 {
            let b = self.rd(a + i, 1)? as u8;
            if b == 0 {
                break;
            }
            out.push(b)
        }
        Ok(String::from_utf8_lossy(&out).into_owned())
    }
}
impl Default for Mem {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone)]
pub struct Cpu {
    pub x: [u64; 31],
    pub sp: u64,
    pub pc: u64,
    pub n: bool,
    pub z: bool,
    pub c: bool,
    pub v: bool,
    pub q: [u128; 32],
    pub tpidr: u64,
    pub excl: Option<u64>,
}
impl Default for Cpu {
    fn default() -> Self {
        Cpu { x: [0; 31], sp: 0, pc: 0, n: false, z: false, c: false, v: false, q: [0; 32], tpidr: 0, excl: None }
    }
}
pub enum Stop {
    /// Execution reached an address the host handles (import, return marker).
    Host(u64),
    Svc(u32),
}
fn sx(v: u64, bits: u32) -> i64 {
    ((v << (64 - bits)) as i64) >> (64 - bits)
}
fn ones(n: u32) -> u64 {
    if n >= 64 {
        u64::MAX
    } else {
        (1u64 << n) - 1
    }
}
fn ror(v: u64, r: u32, w: u32) -> u64 {
    let r = r % w;
    if r == 0 {
        return v & ones(w);
    }
    ((v >> r) | (v << (w - r))) & ones(w)
}
pub fn bitmask(n: u32, imms: u32, immr: u32, w: u32) -> Option<(u64, u64)> {
    let len = 31 - ((n << 6) | (!imms & 63)).leading_zeros();
    if len < 1 || len > 6 {
        return None;
    }
    let levels = ones(len) as u32;
    let s = imms & levels;
    let r = immr & levels;
    let d = (s.wrapping_sub(r)) & levels;
    let esize = 1u32 << len;
    let welem = ones(s + 1);
    let telem = ones(d + 1);
    let wv = ror(welem, r, esize);
    let mut wm = 0u64;
    let mut tm = 0u64;
    let mut i = 0;
    while i < w {
        wm |= wv << i;
        tm |= telem << i;
        i += esize;
    }
    Some((wm & ones(w), tm & ones(w)))
}
fn f32b(v: u128) -> f32 {
    f32::from_bits(v as u32)
}
fn f64b(v: u128) -> f64 {
    f64::from_bits(v as u64)
}
fn lane(v: u128, esz: u32, i: u32) -> u64 {
    ((v >> (i * esz)) as u64) & ones(esz)
}
fn set_lane(v: &mut u128, esz: u32, i: u32, x: u64) {
    let m = (ones(esz) as u128) << (i * esz);
    *v = (*v & !m) | (((x & ones(esz)) as u128) << (i * esz));
}
fn fp_round(x: f64, mode: u8) -> f64 {
    match mode {
        0 => x.round_ties_even(),
        1 => x.ceil(),
        2 => x.floor(),
        3 => x.trunc(),
        _ => x.round(),
    }
}
fn fp_to_int(x: f64, signed: bool, bits: u32) -> u64 {
    if x.is_nan() {
        return 0;
    }
    if signed {
        let (lo, hi) = if bits == 32 { (i32::MIN as f64, i32::MAX as f64) } else { (i64::MIN as f64, i64::MAX as f64) };
        let v = x.clamp(lo, hi);
        if bits == 32 { v as i32 as u32 as u64 } else { v as i64 as u64 }
    } else if bits == 32 {
        x.clamp(0., u32::MAX as f64) as u32 as u64
    } else {
        x.clamp(0., u64::MAX as f64) as u64
    }
}
impl Cpu {
    #[inline]
    fn r(&self, i: u32) -> u64 {
        if i == 31 { 0 } else { self.x[i as usize] }
    }
    #[inline]
    fn rsp(&self, i: u32) -> u64 {
        if i == 31 { self.sp } else { self.x[i as usize] }
    }
    #[inline]
    fn w(&mut self, i: u32, v: u64) {
        if i != 31 {
            self.x[i as usize] = v
        }
    }
    #[inline]
    fn wsp(&mut self, i: u32, v: u64) {
        if i == 31 { self.sp = v } else { self.x[i as usize] = v }
    }
    fn cond(&self, c: u32) -> bool {
        let r = match c >> 1 {
            0 => self.z,
            1 => self.c,
            2 => self.n,
            3 => self.v,
            4 => self.c && !self.z,
            5 => self.n == self.v,
            6 => self.n == self.v && !self.z,
            _ => true,
        };
        if c & 1 == 1 && c != 15 { !r } else { r }
    }
    fn addc(&mut self, a: u64, b: u64, carry: bool, sf: bool, set: bool) -> u64 {
        let w = if sf { 64 } else { 32 };
        let (a, b) = (a & ones(w), b & ones(w));
        let full = a as u128 + b as u128 + carry as u128;
        let res = (full as u64) & ones(w);
        if set {
            self.n = (res >> (w - 1)) & 1 == 1;
            self.z = res == 0;
            self.c = full >> w != 0;
            let (sa, sb, sr) = (sx(a, w), sx(b, w), sx(res, w));
            self.v = (sa >= 0) == (sb >= 0) && (sr >= 0) != (sa >= 0);
        }
        res
    }
    fn logic_flags(&mut self, r: u64, sf: bool) {
        let w = if sf { 64 } else { 32 };
        self.n = (r >> (w - 1)) & 1 == 1;
        self.z = r == 0;
        self.c = false;
        self.v = false;
    }
    fn shift(&self, v: u64, kind: u32, amt: u32, sf: bool) -> u64 {
        let w = if sf { 64 } else { 32 };
        let v = v & ones(w);
        let amt = amt % w;
        (match kind {
            0 => v << amt,
            1 => v >> amt,
            2 => (sx(v, w) >> amt) as u64,
            _ => ror(v, amt, w),
        }) & ones(w)
    }
    fn extend(&self, v: u64, opt: u32, sh: u32) -> u64 {
        let x = match opt {
            0 => v & 0xff,
            1 => v & 0xffff,
            2 => v & 0xffff_ffff,
            3 => v,
            4 => sx(v & 0xff, 8) as u64,
            5 => sx(v & 0xffff, 16) as u64,
            6 => sx(v & 0xffff_ffff, 32) as u64,
            _ => v,
        };
        x << sh
    }
    fn fcmp(&mut self, a: f64, b: f64) {
        match a.partial_cmp(&b) {
            None => (self.n, self.z, self.c, self.v) = (false, false, true, true),
            Some(std::cmp::Ordering::Equal) => (self.n, self.z, self.c, self.v) = (false, true, true, false),
            Some(std::cmp::Ordering::Less) => (self.n, self.z, self.c, self.v) = (true, false, false, false),
            Some(std::cmp::Ordering::Greater) => (self.n, self.z, self.c, self.v) = (false, false, true, false),
        }
    }
    fn fget(&self, i: u32, dbl: bool) -> f64 {
        if dbl { f64b(self.q[i as usize]) } else { f32b(self.q[i as usize]) as f64 }
    }
    fn fset(&mut self, i: u32, dbl: bool, x: f64) {
        self.q[i as usize] = if dbl { x.to_bits() as u128 } else { (x as f32).to_bits() as u128 };
    }

    /// Run until a host address is reached, a system call is made or fuel runs out.
    pub fn run(&mut self, m: &mut Mem, fuel: &mut u64, host: &dyn Fn(u64) -> bool) -> R<Stop> {
        loop {
            if host(self.pc) {
                return Ok(Stop::Host(self.pc));
            }
            if *fuel == 0 {
                return Err("Native code ran too long".into());
            }
            *fuel -= 1;
            let pc = self.pc;
            let w = m.rd(pc, 4).map_err(|_| format!("Native code jumped to unmapped address 0x{pc:x}"))? as u32;
            self.pc = pc + 4;
            if let Some(s) = self.step(m, w, pc)? {
                return Ok(s);
            }
        }
    }
    pub fn step(&mut self, m: &mut Mem, w: u32, pc: u64) -> R<Option<Stop>> {
        let rd = w & 31;
        let rn = (w >> 5) & 31;
        let rm = (w >> 16) & 31;
        let sf = w >> 31 == 1;
        let width = if sf { 64 } else { 32 };
        let mask = ones(width);
        let op0 = (w >> 25) & 15;
        let bad = || Err(format!("Unsupported AArch64 instruction 0x{w:08x} at 0x{pc:x}"));
        match op0 {
            // ---------------- data processing (immediate) ----------------
            8 | 9 => match (w >> 23) & 7 {
                0 | 1 => {
                    let imm = sx((((w >> 5) & 0x7ffff) << 2 | ((w >> 29) & 3)) as u64, 21);
                    let v = if w >> 31 == 1 { ((pc & !0xfff) as i64 + (imm << 12)) as u64 } else { (pc as i64 + imm) as u64 };
                    self.w(rd, v);
                }
                2 => {
                    let mut imm = ((w >> 10) & 0xfff) as u64;
                    if (w >> 22) & 1 == 1 {
                        imm <<= 12
                    }
                    let sub = (w >> 30) & 1 == 1;
                    let set = (w >> 29) & 1 == 1;
                    let a = self.rsp(rn);
                    let r = if sub { self.addc(a, !imm, true, sf, set) } else { self.addc(a, imm, false, sf, set) };
                    if set { self.w(rd, r) } else { self.wsp(rd, r) }
                }
                4 => {
                    let (imm, _) = bitmask((w >> 22) & 1, (w >> 10) & 63, (w >> 16) & 63, width).ok_or("Invalid AArch64 bitmask")?;
                    let a = self.r(rn) & mask;
                    let r = match (w >> 29) & 3 {
                        0 => a & imm,
                        1 => a | imm,
                        2 => a ^ imm,
                        _ => {
                            let r = a & imm;
                            self.logic_flags(r, sf);
                            r
                        }
                    };
                    if (w >> 29) & 3 == 3 { self.w(rd, r) } else { self.wsp(rd, r) }
                }
                5 => {
                    let hw = (w >> 21) & 3;
                    let imm = (((w >> 5) & 0xffff) as u64) << (hw * 16);
                    let v = match (w >> 29) & 3 {
                        0 => !imm & mask,
                        2 => imm,
                        3 => (self.r(rd) & !(0xffffu64 << (hw * 16))) | imm,
                        _ => return bad(),
                    };
                    self.w(rd, v & mask);
                }
                6 => {
                    let (immr, imms) = ((w >> 16) & 63, (w >> 10) & 63);
                    let (wm, tm) = bitmask((w >> 22) & 1, imms, immr, width).ok_or("Invalid bitfield")?;
                    let src = self.r(rn) & mask;
                    let dst = self.r(rd) & mask;
                    let rot = ror(src, immr, width);
                    let v = match (w >> 29) & 3 {
                        0 => {
                            let top = if (src >> imms) & 1 == 1 { mask } else { 0 };
                            (top & !tm) | (rot & wm & tm)
                        }
                        1 => (dst & !wm) | (rot & wm),
                        2 => rot & wm & tm,
                        _ => return bad(),
                    };
                    let v = if (w >> 29) & 3 == 1 { (dst & !(wm & tm)) | (rot & wm & tm) } else { v };
                    self.w(rd, v & mask);
                }
                7 => {
                    let lsb = (w >> 10) & 63;
                    let hi = self.r(rn) & mask;
                    let lo = self.r(rm) & mask;
                    let v = if lsb == 0 { lo } else { ((lo >> lsb) | (hi << (width - lsb))) & mask };
                    self.w(rd, v);
                }
                _ => return bad(),
            },
            // ---------------- branches and system ----------------
            10 | 11 => {
                if w & 0x7c000000 == 0x14000000 {
                    if w >> 31 == 1 {
                        self.x[30] = pc + 4
                    }
                    self.pc = (pc as i64 + (sx((w & 0x3ffffff) as u64, 26) << 2)) as u64;
                } else if w & 0xff000010 == 0x54000000 {
                    if self.cond(w & 15) {
                        self.pc = (pc as i64 + (sx(((w >> 5) & 0x7ffff) as u64, 19) << 2)) as u64
                    }
                } else if w & 0x7e000000 == 0x34000000 {
                    let v = self.r(rd) & mask;
                    if (v == 0) != ((w >> 24) & 1 == 1) {
                        self.pc = (pc as i64 + (sx(((w >> 5) & 0x7ffff) as u64, 19) << 2)) as u64
                    }
                } else if w & 0x7e000000 == 0x36000000 {
                    let bit = ((w >> 31) << 5) | ((w >> 19) & 31);
                    let set = (self.r(rd) >> bit) & 1 == 1;
                    if set == ((w >> 24) & 1 == 1) {
                        self.pc = (pc as i64 + (sx(((w >> 5) & 0x3fff) as u64, 14) << 2)) as u64
                    }
                } else if w & 0xfe000000 == 0xd6000000 {
                    let target = self.r(rn);
                    match (w >> 21) & 15 {
                        0 | 2 => self.pc = target,
                        1 => {
                            self.x[30] = pc + 4;
                            self.pc = target
                        }
                        _ => {
                            // pointer authentication variants (BRAA, RETAA...)
                            if w == 0xd65f0bff || w == 0xd65f0fff {
                                self.pc = self.x[30]
                            } else if w & 0xfffff800 == 0xd61f0800 || w & 0xfffff800 == 0xd63f0800 {
                                if (w >> 21) & 1 == 1 {
                                    self.x[30] = pc + 4
                                }
                                self.pc = target
                            } else {
                                return bad();
                            }
                        }
                    }
                } else if w & 0xffe0001f == 0xd4000001 {
                    return Ok(Some(Stop::Svc((w >> 5) & 0xffff)));
                } else if w & 0xffe0001f == 0xd4200000 {
                    return Err(format!("Native code hit a breakpoint (BRK) at 0x{pc:x}"));
                } else if w & 0xfff00000 == 0xd5300000 || w & 0xfff00000 == 0xd5100000 {
                    let sys = (w >> 5) & 0x7fff;
                    let read = (w >> 21) & 1 == 1;
                    const TPIDR: u32 = (1 << 14) | (3 << 11) | (13 << 7) | 2;
                    const CNTVCT: u32 = (1 << 14) | (3 << 11) | (14 << 7) | 2;
                    const CNTFRQ: u32 = (1 << 14) | (3 << 11) | (14 << 7);
                    if read {
                        let v = match sys {
                            TPIDR => self.tpidr,
                            CNTVCT => std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_micros() as u64 * 24 / 1).unwrap_or(0),
                            CNTFRQ => 24_000_000,
                            _ => 0,
                        };
                        self.w(rd, v);
                    } else if sys == TPIDR {
                        self.tpidr = self.r(rd);
                    }
                } else if w & 0xfffff01f == 0xd503201f || w & 0xfffff0ff == 0xd503309f || w & 0xfffff0ff == 0xd50330bf || w & 0xfffff0ff == 0xd50330df || w & 0xfffff0ff == 0xd503305f {
                    // hints, barriers and CLREX
                    if w & 0xfffff0ff == 0xd503305f {
                        self.excl = None
                    }
                } else {
                    return bad();
                }
            }
            // ---------------- loads and stores ----------------
            4 | 6 | 12 | 14 => return self.ldst(m, w, pc),
            // ---------------- data processing (register) ----------------
            5 | 13 => {
                if w & 0x1f000000 == 0x0a000000 {
                    let b = self.shift(self.r(rm), (w >> 22) & 3, (w >> 10) & 63, sf);
                    let b = if (w >> 21) & 1 == 1 { !b & mask } else { b };
                    let a = self.r(rn) & mask;
                    let r = match (w >> 29) & 3 {
                        0 => a & b,
                        1 => a | b,
                        2 => a ^ b,
                        _ => {
                            let r = a & b;
                            self.logic_flags(r, sf);
                            r
                        }
                    };
                    self.w(rd, r);
                } else if w & 0x1f200000 == 0x0b000000 || w & 0x1f200000 == 0x0b200000 {
                    let ext = (w >> 21) & 1 == 1;
                    let (a, b) = if ext {
                        (self.rsp(rn), self.extend(self.r(rm), (w >> 13) & 7, (w >> 10) & 7))
                    } else {
                        (self.r(rn), self.shift(self.r(rm), (w >> 22) & 3, (w >> 10) & 63, sf))
                    };
                    let sub = (w >> 30) & 1 == 1;
                    let set = (w >> 29) & 1 == 1;
                    let r = if sub { self.addc(a, !b, true, sf, set) } else { self.addc(a, b, false, sf, set) };
                    if ext && !set { self.wsp(rd, r) } else { self.w(rd, r) }
                } else if w & 0x1fe00000 == 0x1a000000 {
                    let sub = (w >> 30) & 1 == 1;
                    let set = (w >> 29) & 1 == 1;
                    let (a, b) = (self.r(rn), self.r(rm));
                    let c = self.c;
                    let r = if sub { self.addc(a, !b, c, sf, set) } else { self.addc(a, b, c, sf, set) };
                    self.w(rd, r);
                } else if w & 0x1fe00000 == 0x1a400000 {
                    let b = if (w >> 11) & 1 == 1 { rm as u64 } else { self.r(rm) };
                    if self.cond((w >> 12) & 15) {
                        let a = self.r(rn);
                        if (w >> 30) & 1 == 1 {
                            self.addc(a, !b, true, sf, true);
                        } else {
                            self.addc(a, b, false, sf, true);
                        }
                    } else {
                        let f = w & 15;
                        (self.n, self.z, self.c, self.v) = (f & 8 != 0, f & 4 != 0, f & 2 != 0, f & 1 != 0);
                    }
                } else if w & 0x1fe00000 == 0x1a800000 {
                    let r = if self.cond((w >> 12) & 15) {
                        self.r(rn)
                    } else {
                        let b = self.r(rm);
                        match (((w >> 30) & 1) << 1) | ((w >> 10) & 1) {
                            0 => b,
                            1 => b.wrapping_add(1),
                            2 => !b,
                            _ => b.wrapping_neg(),
                        }
                    };
                    self.w(rd, r & mask);
                } else if w & 0x5fe00000 == 0x1ac00000 {
                    let (a, b) = (self.r(rn) & mask, self.r(rm) & mask);
                    let r = match (w >> 10) & 63 {
                        2 => if b == 0 { 0 } else { a / b },
                        3 => {
                            if b == 0 {
                                0
                            } else if sf {
                                (a as i64).wrapping_div(b as i64) as u64
                            } else {
                                (a as u32 as i32).wrapping_div(b as u32 as i32) as u32 as u64
                            }
                        }
                        8..=11 => self.shift(a, ((w >> 10) & 3) as u32, (b % width as u64) as u32, sf),
                        _ => return bad(),
                    };
                    self.w(rd, r & mask);
                } else if w & 0x5fe00000 == 0x5ac00000 {
                    let a = self.r(rn) & mask;
                    let r = match (w >> 10) & 63 {
                        0 => if sf { a.reverse_bits() } else { (a as u32).reverse_bits() as u64 },
                        1 => {
                            let mut r = 0;
                            for i in 0..width / 16 {
                                let h = (a >> (16 * i)) & 0xffff;
                                r |= ((h >> 8) | ((h & 0xff) << 8)) << (16 * i)
                            }
                            r
                        }
                        2 => if sf { (((a >> 32) as u32).swap_bytes() as u64) << 32 | (a as u32).swap_bytes() as u64 } else { (a as u32).swap_bytes() as u64 },
                        3 => a.swap_bytes(),
                        4 => if sf { a.leading_zeros() as u64 } else { (a as u32).leading_zeros() as u64 },
                        5 => {
                            let s = sx(a, width);
                            let x = if s < 0 { !s } else { s } as u64 & mask;
                            (if sf { x.leading_zeros() } else { (x as u32).leading_zeros() }) as u64 - 1
                        }
                        _ => return bad(),
                    };
                    self.w(rd, r & mask);
                } else if w & 0x1f000000 == 0x1b000000 {
                    let ra = (w >> 10) & 31;
                    let o0 = (w >> 15) & 1 == 1;
                    let (a, b, c) = (self.r(rn), self.r(rm), self.r(ra));
                    let r = match (w >> 21) & 7 {
                        0 => {
                            let p = a.wrapping_mul(b);
                            if o0 { c.wrapping_sub(p) } else { c.wrapping_add(p) }
                        }
                        1 => {
                            let p = (a as u32 as i32 as i64).wrapping_mul(b as u32 as i32 as i64) as u64;
                            if o0 { c.wrapping_sub(p) } else { c.wrapping_add(p) }
                        }
                        5 => {
                            let p = (a as u32 as u64).wrapping_mul(b as u32 as u64);
                            if o0 { c.wrapping_sub(p) } else { c.wrapping_add(p) }
                        }
                        2 => ((a as i64 as i128 * b as i64 as i128) >> 64) as u64,
                        6 => ((a as u128 * b as u128) >> 64) as u64,
                        _ => return bad(),
                    };
                    self.w(rd, r & mask);
                } else {
                    return bad();
                }
            }
            // ---------------- floating point and SIMD ----------------
            7 | 15 => return self.fp(m, w, pc),
            _ => return bad(),
        }
        Ok(None)
    }

    fn ldst(&mut self, m: &mut Mem, w: u32, pc: u64) -> R<Option<Stop>> {
        let rt = w & 31;
        let rn = (w >> 5) & 31;
        let bad = || Err(format!("Unsupported AArch64 load/store 0x{w:08x} at 0x{pc:x}"));
        let vreg = (w >> 26) & 1 == 1;
        // exclusives, acquire/release and compare-and-swap
        if w & 0x3f000000 == 0x08000000 {
            let size = w >> 30;
            let n = 1usize << size;
            let addr = self.rsp(rn);
            let load = (w >> 22) & 1 == 1;
            let o2 = (w >> 23) & 1;
            let o1 = (w >> 21) & 1;
            let rs = (w >> 16) & 31;
            if o2 == 1 && o1 == 1 {
                // CAS
                let cur = m.rd(addr, n)?;
                let expect = self.r(rs) & ones(8 * n as u32);
                if cur == expect {
                    m.wr(addr, n, self.r(rt))?;
                }
                self.w(rs, cur);
                return Ok(None);
            }
            let pair = o1 == 1;
            if load {
                let v = m.rd(addr, n)?;
                self.w(rt, v);
                if pair {
                    let v2 = m.rd(addr + n as u64, n)?;
                    self.w((w >> 10) & 31, v2);
                }
                self.excl = Some(addr);
            } else {
                m.wr(addr, n, self.r(rt))?;
                if pair {
                    m.wr(addr + n as u64, n, self.r((w >> 10) & 31))?;
                }
                if o2 == 0 {
                    self.w(rs, 0)
                }
                self.excl = None;
            }
            return Ok(None);
        }
        // LSE atomic memory operations
        if w & 0x3f200c00 == 0x38200000 && !vreg {
            let n = 1usize << (w >> 30);
            let bits = 8 * n as u32;
            let addr = self.rsp(rn);
            let rs = (w >> 16) & 31;
            let old = m.rd(addr, n)?;
            let s = self.r(rs) & ones(bits);
            let new = if (w >> 15) & 1 == 1 {
                s
            } else {
                match (w >> 12) & 7 {
                    0 => old.wrapping_add(s),
                    1 => old & !s,
                    2 => old ^ s,
                    3 => old | s,
                    4 => if sx(old, bits) > sx(s, bits) { old } else { s },
                    5 => if sx(old, bits) < sx(s, bits) { old } else { s },
                    6 => old.max(s),
                    _ => old.min(s),
                }
            };
            m.wr(addr, n, new)?;
            self.w(rt, old);
            return Ok(None);
        }
        // load literal
        if w & 0x3b000000 == 0x18000000 {
            let addr = (pc as i64 + (sx(((w >> 5) & 0x7ffff) as u64, 19) << 2)) as u64;
            let opc = w >> 30;
            if vreg {
                let n = 4usize << opc;
                self.q[rt as usize] = if n == 16 { m.rd128(addr)? } else { m.rd(addr, n)? as u128 };
            } else {
                match opc {
                    0 => {
                        let v = m.rd(addr, 4)?;
                        self.w(rt, v)
                    }
                    1 => {
                        let v = m.rd(addr, 8)?;
                        self.w(rt, v)
                    }
                    2 => {
                        let v = sx(m.rd(addr, 4)?, 32) as u64;
                        self.w(rt, v)
                    }
                    _ => (),
                }
            }
            return Ok(None);
        }
        // load/store pair
        if w & 0x3a000000 == 0x28000000 {
            let opc = w >> 30;
            let load = (w >> 22) & 1 == 1;
            let idx = (w >> 23) & 3;
            let n: u64 = if vreg { 4 << opc } else if opc & 2 != 0 { 8 } else { 4 };
            let off = sx(((w >> 15) & 127) as u64, 7) * n as i64;
            let base = self.rsp(rn);
            let addr = if idx == 1 { base } else { (base as i64 + off) as u64 };
            let rt2 = (w >> 10) & 31;
            if load {
                if vreg {
                    for (k, r) in [rt, rt2].into_iter().enumerate() {
                        let a = addr + k as u64 * n;
                        self.q[r as usize] = if n == 16 { m.rd128(a)? } else { m.rd(a, n as usize)? as u128 };
                    }
                } else {
                    let signed = opc == 1;
                    let (a, b) = (m.rd(addr, n as usize)?, m.rd(addr + n, n as usize)?);
                    let (a, b) = if signed { (sx(a, 32) as u64, sx(b, 32) as u64) } else { (a, b) };
                    self.w(rt, a);
                    self.w(rt2, b);
                }
            } else if vreg {
                for (k, r) in [rt, rt2].into_iter().enumerate() {
                    let a = addr + k as u64 * n;
                    if n == 16 {
                        m.wr128(a, self.q[r as usize])?
                    } else {
                        m.wr(a, n as usize, self.q[r as usize] as u64)?
                    }
                }
            } else {
                let (a, b) = (self.r(rt), self.r(rt2));
                m.wr(addr, n as usize, a)?;
                m.wr(addr + n, n as usize, b)?;
            }
            if idx == 1 || idx == 3 {
                self.wsp(rn, (base as i64 + off) as u64)
            }
            return Ok(None);
        }
        // SIMD load/store multiple structures (LD1-LD4/ST1-ST4)
        if w & 0xbf000000 == 0x0c000000 && (w >> 22) & 0 == 0 {
            let post = (w >> 23) & 1 == 1;
            let load = (w >> 22) & 1 == 1;
            let q = (w >> 30) & 1;
            let esz = 8u32 << ((w >> 10) & 3);
            let bytes = if q == 1 { 16 } else { 8 };
            let (regs, inter) = match (w >> 12) & 15 {
                7 => (1, 1),
                10 => (2, 1),
                6 => (3, 1),
                2 => (4, 1),
                8 => (2, 2),
                4 => (3, 3),
                0 => (4, 4),
                _ => return bad(),
            };
            let base = self.rsp(rn);
            let lanes = bytes * 8 / esz;
            let total = (regs * bytes) as u64;
            if inter == 1 {
                for k in 0..regs {
                    let r = ((rt + k) % 32) as usize;
                    let a = base + (k * bytes) as u64;
                    if load {
                        self.q[r] = if bytes == 16 { m.rd128(a)? } else { m.rd(a, 8)? as u128 };
                    } else if bytes == 16 {
                        m.wr128(a, self.q[r])?
                    } else {
                        m.wr(a, 8, self.q[r] as u64)?
                    }
                }
            } else {
                let eb = (esz / 8) as u64;
                for e in 0..lanes {
                    for k in 0..inter {
                        let r = ((rt + k) % 32) as usize;
                        let a = base + (e as u64 * inter as u64 + k as u64) * eb;
                        if load {
                            let v = m.rd(a, eb as usize)?;
                            let mut reg = if e == 0 { 0 } else { self.q[r] };
                            set_lane(&mut reg, esz, e, v);
                            self.q[r] = reg;
                        } else {
                            m.wr(a, eb as usize, lane(self.q[r], esz, e))?;
                        }
                    }
                }
            }
            if post {
                let inc = if (w >> 16) & 31 == 31 { total } else { self.r((w >> 16) & 31) };
                self.wsp(rn, base.wrapping_add(inc));
            }
            return Ok(None);
        }
        // single register: unsigned immediate, unscaled, pre/post index and register offset
        let size = w >> 30;
        let opc = (w >> 22) & 3;
        let (addr, wb): (u64, Option<u64>) = if w & 0x3b000000 == 0x39000000 {
            let scale = if vreg { ((opc & 2) << 1) | size } else { size };
            (self.rsp(rn).wrapping_add((((w >> 10) & 0xfff) as u64) << scale), None)
        } else if w & 0x3b200000 == 0x38000000 {
            let imm = sx(((w >> 12) & 511) as u64, 9);
            let base = self.rsp(rn);
            match (w >> 10) & 3 {
                0 | 2 => ((base as i64 + imm) as u64, None),
                1 => (base, Some((base as i64 + imm) as u64)),
                _ => {
                    let a = (base as i64 + imm) as u64;
                    (a, Some(a))
                }
            }
        } else if w & 0x3b200c00 == 0x38200800 {
            let scale = if vreg { ((opc & 2) << 1) | size } else { size };
            let s = if (w >> 12) & 1 == 1 { scale } else { 0 };
            (self.rsp(rn).wrapping_add(self.extend(self.r((w >> 16) & 31), (w >> 13) & 7, s)), None)
        } else {
            return bad();
        };
        if vreg {
            let n = if opc & 2 != 0 { 16 } else { 1usize << size };
            if opc & 1 == 1 {
                self.q[rt as usize] = if n == 16 { m.rd128(addr)? } else { m.rd(addr, n)? as u128 };
            } else if n == 16 {
                m.wr128(addr, self.q[rt as usize])?
            } else {
                m.wr(addr, n, self.q[rt as usize] as u64)?
            }
        } else {
            let n = 1usize << size;
            match opc {
                0 => m.wr(addr, n, self.r(rt))?,
                1 => {
                    let v = m.rd(addr, n)?;
                    self.w(rt, v)
                }
                2 if size == 3 => (),
                2 => {
                    let v = sx(m.rd(addr, n)?, 8 * n as u32) as u64;
                    self.w(rt, v)
                }
                _ => {
                    let v = sx(m.rd(addr, n)?, 8 * n as u32) as u64 & 0xffff_ffff;
                    self.w(rt, v)
                }
            }
        }
        if let Some(a) = wb {
            self.wsp(rn, a)
        }
        Ok(None)
    }

    fn fp(&mut self, _m: &mut Mem, w: u32, pc: u64) -> R<Option<Stop>> {
        let rd = w & 31;
        let rn = (w >> 5) & 31;
        let rm = (w >> 16) & 31;
        let bad = || Err(format!("Unsupported AArch64 floating point or SIMD instruction 0x{w:08x} at 0x{pc:x}"));
        let ty = (w >> 22) & 3;
        let dbl = ty == 1;
        // scalar floating point
        if w & 0x5f000000 == 0x1e000000 && ty != 2 {
            if ty == 3 {
                return bad();
            }
            if w & 0x5f207c00 == 0x1e204000 {
                let a = self.fget(rn, dbl);
                let op = (w >> 15) & 63;
                match op {
                    0 => self.q[rd as usize] = if dbl { self.q[rn as usize] & u64::MAX as u128 } else { self.q[rn as usize] & u32::MAX as u128 },
                    1 => self.fset(rd, dbl, a.abs()),
                    2 => self.fset(rd, dbl, -a),
                    3 => self.fset(rd, dbl, a.sqrt()),
                    4 => self.fset(rd, false, a),
                    5 => self.fset(rd, true, a),
                    8..=15 => {
                        let mode = match op {
                            8 => 0,
                            9 => 1,
                            10 => 2,
                            11 => 3,
                            12 => 4,
                            _ => 0,
                        };
                        self.fset(rd, dbl, fp_round(a, mode))
                    }
                    _ => return bad(),
                }
                return Ok(None);
            }
            if w & 0x5f200c00 == 0x1e200800 {
                let (a, b) = (self.fget(rn, dbl), self.fget(rm, dbl));
                let r = match (w >> 12) & 15 {
                    0 => a * b,
                    1 => a / b,
                    2 => a + b,
                    3 => a - b,
                    4 => if a.is_nan() || b.is_nan() { f64::NAN } else { a.max(b) },
                    5 => if a.is_nan() || b.is_nan() { f64::NAN } else { a.min(b) },
                    6 => a.max(b),
                    7 => a.min(b),
                    8 => -(a * b),
                    _ => return bad(),
                };
                self.fset(rd, dbl, r);
                return Ok(None);
            }
            if w & 0x5f203c07 == 0x1e202000 {
                let a = self.fget(rn, dbl);
                let b = if (w >> 3) & 1 == 1 { 0. } else { self.fget(rm, dbl) };
                self.fcmp(a, b);
                return Ok(None);
            }
            if w & 0x5f200c00 == 0x1e200400 {
                if self.cond((w >> 12) & 15) {
                    let (a, b) = (self.fget(rn, dbl), self.fget(rm, dbl));
                    self.fcmp(a, b)
                } else {
                    let f = w & 15;
                    (self.n, self.z, self.c, self.v) = (f & 8 != 0, f & 4 != 0, f & 2 != 0, f & 1 != 0);
                }
                return Ok(None);
            }
            if w & 0x5f200c00 == 0x1e200c00 {
                let src = if self.cond((w >> 12) & 15) { rn } else { rm };
                self.q[rd as usize] = self.q[src as usize] & if dbl { u64::MAX as u128 } else { u32::MAX as u128 };
                return Ok(None);
            }
            if w & 0x5f201fe0 == 0x1e201000 {
                let imm8 = (w >> 13) & 255;
                let sign = if imm8 & 0x80 != 0 { -1. } else { 1. };
                let exp = ((imm8 >> 4) & 7) as i32;
                let exp = if exp & 4 != 0 { exp - 8 } else { exp } + 1;
                let frac = 1. + (imm8 & 15) as f64 / 16.;
                self.fset(rd, dbl, sign * frac * 2f64.powi(exp));
                return Ok(None);
            }
            if w & 0x5f20fc00 == 0x1e200000 {
                let sf = w >> 31 == 1;
                let bits = if sf { 64 } else { 32 };
                let rmode = (w >> 19) & 3;
                let op = (w >> 16) & 7;
                match (rmode, op) {
                    (0, 2) | (0, 3) => {
                        let v = self.r(rn) & ones(bits);
                        let x = if op == 2 { sx(v, bits) as f64 } else { v as f64 };
                        let x = if op == 2 && sf { (v as i64) as f64 } else if op == 3 && sf { v as f64 } else { x };
                        self.fset(rd, dbl, x)
                    }
                    (_, 0) | (_, 1) | (0, 4) | (0, 5) => {
                        let a = self.fget(rn, dbl);
                        let mode = match (rmode, op) {
                            (3, _) => 3,
                            (1, _) => 1,
                            (2, _) => 2,
                            (0, 4) | (0, 5) => 4,
                            _ => 0,
                        };
                        let signed = op == 0 || op == 4;
                        let v = fp_to_int(fp_round(a, mode), signed, bits);
                        self.w(rd, v)
                    }
                    (0, 6) => {
                        let v = self.q[rn as usize] as u64 & ones(bits);
                        self.w(rd, v)
                    }
                    (0, 7) => self.q[rd as usize] = (self.r(rn) & ones(bits)) as u128,
                    (1, 6) => {
                        let v = (self.q[rn as usize] >> 64) as u64;
                        self.w(rd, v)
                    }
                    (1, 7) => {
                        let lo = self.q[rd as usize] & u64::MAX as u128;
                        self.q[rd as usize] = lo | ((self.r(rn) as u128) << 64)
                    }
                    _ => return bad(),
                }
                return Ok(None);
            }
            return bad();
        }
        if w & 0x5f000000 == 0x1f000000 {
            let ra = (w >> 10) & 31;
            let (a, b, c) = (self.fget(rn, dbl), self.fget(rm, dbl), self.fget(ra, dbl));
            let r = match (((w >> 21) & 1) << 1) | ((w >> 15) & 1) {
                0 => a.mul_add(b, c),
                1 => (-a).mul_add(b, c),
                2 => -(a.mul_add(b, c)),
                _ => a.mul_add(b, -c),
            };
            self.fset(rd, dbl, r);
            return Ok(None);
        }
        // ---------------- Advanced SIMD ----------------
        let q = (w >> 30) & 1;
        let lanes_bytes = if q == 1 { 16 } else { 8 };
        let keep = |v: u128| if q == 1 { v } else { v & u64::MAX as u128 };
        let u = (w >> 29) & 1;
        let size = (w >> 22) & 3;
        // DUP (general), DUP (element), INS, UMOV, SMOV
        if w & 0x9fe08400 == 0x0e000400 {
            let imm5 = (w >> 16) & 31;
            let tz = imm5.trailing_zeros();
            if tz > 3 {
                return bad();
            }
            let esz = 8u32 << tz;
            let idx = imm5 >> (tz + 1);
            let imm4 = (w >> 11) & 15;
            if u == 1 {
                // INS (element)
                let src_idx = imm4 >> tz;
                let v = lane(self.q[rn as usize], esz, src_idx);
                set_lane(&mut self.q[rd as usize], esz, idx, v);
                return Ok(None);
            }
            match imm4 {
                0 => {
                    let v = lane(self.q[rn as usize], esz, idx);
                    let mut r = 0u128;
                    for i in 0..lanes_bytes * 8 / esz {
                        set_lane(&mut r, esz, i, v)
                    }
                    self.q[rd as usize] = r;
                }
                1 => {
                    let v = self.r(rn);
                    let mut r = 0u128;
                    for i in 0..lanes_bytes * 8 / esz {
                        set_lane(&mut r, esz, i, v)
                    }
                    self.q[rd as usize] = r;
                }
                3 => {
                    let v = self.r(rn);
                    set_lane(&mut self.q[rd as usize], esz, idx, v)
                }
                5 => {
                    let v = sx(lane(self.q[rn as usize], esz, idx), esz) as u64;
                    let v = if q == 1 { v } else { v & 0xffff_ffff };
                    self.w(rd, v)
                }
                7 => {
                    let v = lane(self.q[rn as usize], esz, idx);
                    self.w(rd, v)
                }
                _ => return bad(),
            }
            return Ok(None);
        }
        // MOVI / MVNI / ORR / BIC (vector immediate) and FMOV (vector)
        if w & 0x9ff80400 == 0x0f000400 {
            let abc = (w >> 16) & 7;
            let defgh = (w >> 5) & 31;
            let imm8 = ((abc << 5) | defgh) as u64;
            let cmode = (w >> 12) & 15;
            let op = (w >> 29) & 1;
            let (esz, mut val, kind) = match cmode {
                0..=7 => (32u32, imm8 << (8 * (cmode >> 1)), if cmode & 1 == 1 { 1 } else { 0 }),
                8..=11 => (16, imm8 << (8 * ((cmode >> 1) & 1)), if cmode & 1 == 1 { 1 } else { 0 }),
                12 => (32, (imm8 << 8) | 0xff, 0),
                13 => (32, (imm8 << 16) | 0xffff, 0),
                14 if op == 0 => (8, imm8, 0),
                14 => {
                    let mut v = 0u64;
                    for i in 0..8 {
                        if imm8 >> i & 1 == 1 {
                            v |= 0xff << (8 * i)
                        }
                    }
                    (64, v, 0)
                }
                _ => {
                    // FMOV vector immediate
                    let sign = (imm8 >> 7) & 1;
                    let b6 = (imm8 >> 6) & 1;
                    if op == 0 {
                        let e = ((1 - b6) << 7) | (if b6 == 1 { 0x7c } else { 0 }) | ((imm8 >> 4) & 3);
                        let bits = (sign << 31) | (e << 23) | ((imm8 & 15) << 19);
                        (32, bits, 0)
                    } else {
                        let e = ((1 - b6) << 10) | (if b6 == 1 { 0x3fc } else { 0 }) | ((imm8 >> 4) & 3);
                        let bits = (sign << 63) | (e << 52) | ((imm8 & 15) << 48);
                        (64, bits, 0)
                    }
                }
            };
            let inverted = op == 1 && cmode < 14 && !(cmode == 12 || cmode == 13) || (op == 1 && (cmode == 12 || cmode == 13));
            if inverted {
                val = !val & ones(esz)
            }
            let n = lanes_bytes * 8 / esz;
            if kind == 1 {
                // ORR / BIC immediate
                let mut r = self.q[rd as usize];
                for i in 0..n {
                    let l = lane(r, esz, i);
                    let x = if op == 1 { l & val } else { l | (val & ones(esz)) };
                    set_lane(&mut r, esz, i, x)
                }
                self.q[rd as usize] = keep(r);
            } else {
                let mut r = 0u128;
                for i in 0..n {
                    set_lane(&mut r, esz, i, val)
                }
                self.q[rd as usize] = r;
            }
            return Ok(None);
        }
        // three registers of the same type
        if w & 0x9f200400 == 0x0e200400 {
            let (a, b) = (self.q[rn as usize], self.q[rm as usize]);
            let opc = (w >> 11) & 31;
            let mut r = 0u128;
            let fdbl = size & 1 == 1;
            let fesz = if fdbl { 64 } else { 32 };
            let float_lanes = lanes_bytes * 8 / fesz;
            let fl = |v: u128, i: u32| if fdbl { f64::from_bits(lane(v, 64, i)) } else { f32::from_bits(lane(v, 32, i) as u32) as f64 };
            let fb = |x: f64| if fdbl { x.to_bits() } else { (x as f32).to_bits() as u64 };
            match opc {
                3 => {
                    r = match (u, size) {
                        (0, 0) => a & b,
                        (0, 1) => a & !b,
                        (0, 2) => a | b,
                        (0, 3) => a | !b,
                        (1, 0) => a ^ b,
                        (1, 1) => (self.q[rd as usize] & a) | (!self.q[rd as usize] & b),
                        (1, 2) => (self.q[rd as usize] & !b) | (a & b),
                        _ => (self.q[rd as usize] & b) | (a & !b),
                    }
                }
                16 | 19 | 17 | 6 | 7 | 12 | 13 => {
                    let esz = 8u32 << size;
                    let n = lanes_bytes * 8 / esz;
                    for i in 0..n {
                        let (x, y) = (lane(a, esz, i), lane(b, esz, i));
                        let (sxv, syv) = (sx(x, esz), sx(y, esz));
                        let v = match (opc, u) {
                            (16, 0) => x.wrapping_add(y),
                            (16, 1) => x.wrapping_sub(y),
                            (19, 0) => x.wrapping_mul(y),
                            (17, 0) => if x & y != 0 { u64::MAX } else { 0 },
                            (17, 1) => if x == y { u64::MAX } else { 0 },
                            (6, 0) => if sxv > syv { u64::MAX } else { 0 },
                            (6, 1) => if x > y { u64::MAX } else { 0 },
                            (7, 0) => if sxv >= syv { u64::MAX } else { 0 },
                            (7, 1) => if x >= y { u64::MAX } else { 0 },
                            (12, 0) => sxv.max(syv) as u64,
                            (12, 1) => x.max(y),
                            (13, 0) => sxv.min(syv) as u64,
                            (13, 1) => x.min(y),
                            _ => return bad(),
                        };
                        set_lane(&mut r, esz, i, v)
                    }
                }
                24..=31 => {
                    let neg = size >> 1 == 1;
                    for i in 0..float_lanes {
                        let (x, y) = (fl(a, i), fl(b, i));
                        let acc = fl(self.q[rd as usize], i);
                        let v = match (opc, u, neg) {
                            (26, 0, false) => fb(x + y),
                            (26, 0, true) => fb(x - y),
                            (27, 1, false) => fb(x * y),
                            (31, 1, false) => fb(x / y),
                            (25, 0, false) => fb(acc + x * y),
                            (25, 0, true) => fb(acc - x * y),
                            (30, 0, false) => fb(x.max(y)),
                            (30, 0, true) => fb(x.min(y)),
                            (24, 0, false) => fb(x.max(y)),
                            (24, 0, true) => fb(x.min(y)),
                            (28, 0, false) => if x == y { u64::MAX } else { 0 },
                            (28, 1, false) => if x >= y { u64::MAX } else { 0 },
                            (28, 1, true) => if x > y { u64::MAX } else { 0 },
                            (26, 1, false) => {
                                // FADDP
                                let half = float_lanes / 2;
                                let s = if i < half { fl(a, 2 * i) + fl(a, 2 * i + 1) } else { fl(b, 2 * (i - half)) + fl(b, 2 * (i - half) + 1) };
                                fb(s)
                            }
                            (26, 1, true) => fb((x - y).abs()),
                            _ => return bad(),
                        };
                        set_lane(&mut r, fesz, i, v)
                    }
                }
                _ => return bad(),
            }
            self.q[rd as usize] = keep(r);
            return Ok(None);
        }
        // two-register miscellaneous
        if w & 0x9f3e0c00 == 0x0e200800 {
            let a = self.q[rn as usize];
            let opc = (w >> 12) & 31;
            let mut r = 0u128;
            let fdbl = size & 1 == 1;
            let fesz = if fdbl { 64 } else { 32 };
            let fl = |i: u32| if fdbl { f64::from_bits(lane(a, 64, i)) } else { f32::from_bits(lane(a, 32, i) as u32) as f64 };
            let fb = |x: f64| if fdbl { x.to_bits() } else { (x as f32).to_bits() as u64 };
            let fn_ = lanes_bytes * 8 / fesz;
            match (opc, u) {
                (5, 1) if size == 0 => r = !a,
                (5, 0) => {
                    for i in 0..lanes_bytes {
                        set_lane(&mut r, 8, i, lane(a, 8, i).count_ones() as u64)
                    }
                }
                (11, _) => {
                    let esz = 8u32 << size;
                    for i in 0..lanes_bytes * 8 / esz {
                        let x = sx(lane(a, esz, i), esz);
                        set_lane(&mut r, esz, i, if u == 1 { x.wrapping_neg() as u64 } else { x.wrapping_abs() as u64 })
                    }
                }
                (15, _) if size >> 1 == 1 => {
                    for i in 0..fn_ {
                        set_lane(&mut r, fesz, i, fb(if u == 1 { -fl(i) } else { fl(i).abs() }))
                    }
                }
                (31, 1) if size >> 1 == 1 => {
                    for i in 0..fn_ {
                        set_lane(&mut r, fesz, i, fb(fl(i).sqrt()))
                    }
                }
                (29, _) if size >> 1 == 0 => {
                    for i in 0..fn_ {
                        let x = lane(a, fesz, i);
                        let v = if u == 1 { x as f64 } else { sx(x, fesz) as f64 };
                        set_lane(&mut r, fesz, i, fb(v))
                    }
                }
                (27, _) if size >> 1 == 1 => {
                    for i in 0..fn_ {
                        set_lane(&mut r, fesz, i, fp_to_int(fl(i).trunc(), u == 0, fesz))
                    }
                }
                _ => return bad(),
            }
            self.q[rd as usize] = keep(r);
            return Ok(None);
        }
        // shift by immediate
        if w & 0x9f800400 == 0x0f000400 {
            let immh = (w >> 19) & 15;
            let immb = (w >> 16) & 7;
            let esz = 8u32 << (31 - immh.leading_zeros() - 28);
            let sh_r = 2 * esz - ((immh << 3) | immb);
            let sh_l = ((immh << 3) | immb) - esz;
            let a = self.q[rn as usize];
            let mut r = 0u128;
            let opc = (w >> 11) & 31;
            let n = lanes_bytes * 8 / esz;
            match opc {
                0 => {
                    for i in 0..n {
                        let x = lane(a, esz, i);
                        set_lane(&mut r, esz, i, if u == 1 { if sh_r >= esz { 0 } else { x >> sh_r } } else { (sx(x, esz) >> sh_r.min(63)) as u64 })
                    }
                }
                10 => {
                    for i in 0..n {
                        set_lane(&mut r, esz, i, lane(a, esz, i) << sh_l)
                    }
                }
                20 => {
                    // SSHLL/USHLL (and SXTL/UXTL)
                    let half = 64 / esz;
                    let off = if q == 1 { half } else { 0 };
                    for i in 0..half {
                        let x = lane(a, esz, i + off);
                        let v = if u == 1 { x } else { sx(x, esz) as u64 };
                        set_lane(&mut r, esz * 2, i, v << sh_l)
                    }
                    self.q[rd as usize] = r;
                    return Ok(None);
                }
                16 => {
                    // SHRN
                    let out = esz / 2;
                    let src_esz = esz;
                    let base = if q == 1 { 64 / out } else { 0 };
                    let mut res = if q == 1 { self.q[rd as usize] & u64::MAX as u128 } else { 0 };
                    let shift = 2 * (esz / 2) - ((immh << 3) | immb);
                    for i in 0..64 / src_esz {
                        set_lane(&mut res, out, base + i, lane(a, src_esz, i) >> shift)
                    }
                    let _ = src_esz;
                    self.q[rd as usize] = res;
                    return Ok(None);
                }
                _ => return bad(),
            }
            self.q[rd as usize] = keep(r);
            return Ok(None);
        }
        // vector by element: FMUL / FMLA / FMLS
        if w & 0x9f000400 == 0x0f000000 {
            let fdbl = size & 1 == 1;
            let fesz = if fdbl { 64 } else { 32 };
            let h = (w >> 11) & 1;
            let l = (w >> 21) & 1;
            let idx = if fdbl { h } else { (h << 1) | l };
            let mreg = if fdbl || size == 2 { rm | (((w >> 20) & 1) << 4) } else { rm };
            let el = lane(self.q[mreg as usize], fesz, idx);
            let ev = if fdbl { f64::from_bits(el) } else { f32::from_bits(el as u32) as f64 };
            let a = self.q[rn as usize];
            let mut r = 0u128;
            let n = lanes_bytes * 8 / fesz;
            let opc = (w >> 12) & 15;
            for i in 0..n {
                let x = if fdbl { f64::from_bits(lane(a, 64, i)) } else { f32::from_bits(lane(a, 32, i) as u32) as f64 };
                let acc = if fdbl { f64::from_bits(lane(self.q[rd as usize], 64, i)) } else { f32::from_bits(lane(self.q[rd as usize], 32, i) as u32) as f64 };
                let v = match opc {
                    9 => x * ev,
                    1 => acc + x * ev,
                    5 => acc - x * ev,
                    _ => return bad(),
                };
                set_lane(&mut r, fesz, i, if fdbl { v.to_bits() } else { (v as f32).to_bits() as u64 })
            }
            self.q[rd as usize] = keep(r);
            return Ok(None);
        }
        // ZIP / UZP / TRN
        if w & 0xbf208c00 == 0x0e000800 {
            let esz = 8u32 << size;
            let n = lanes_bytes * 8 / esz;
            let (a, b) = (self.q[rn as usize], self.q[rm as usize]);
            let mut r = 0u128;
            let op = (w >> 12) & 7;
            for i in 0..n {
                let v = match op {
                    3 => if i % 2 == 0 { lane(a, esz, i / 2) } else { lane(b, esz, i / 2) },
                    7 => if i % 2 == 0 { lane(a, esz, n / 2 + i / 2) } else { lane(b, esz, n / 2 + i / 2) },
                    1 => if i < n / 2 { lane(a, esz, 2 * i) } else { lane(b, esz, 2 * (i - n / 2)) },
                    5 => if i < n / 2 { lane(a, esz, 2 * i + 1) } else { lane(b, esz, 2 * (i - n / 2) + 1) },
                    2 => if i % 2 == 0 { lane(a, esz, i) } else { lane(b, esz, i - 1) },
                    6 => if i % 2 == 0 { lane(a, esz, i + 1) } else { lane(b, esz, i) },
                    _ => return bad(),
                };
                set_lane(&mut r, esz, i, v)
            }
            self.q[rd as usize] = keep(r);
            return Ok(None);
        }
        // EXT
        if w & 0xbfe08400 == 0x2e000000 {
            let pos = ((w >> 11) & 15) * 8;
            let total = lanes_bytes * 8;
            let (a, b) = (self.q[rn as usize], self.q[rm as usize]);
            let combined: u128 = if pos == 0 { a } else { (a >> pos) | (b << (total - pos)) };
            self.q[rd as usize] = keep(combined);
            return Ok(None);
        }
        // across lanes: ADDV / UMAXV / UMINV / SMAXV / SMINV
        if w & 0x9f3e0c00 == 0x0e300800 {
            let esz = 8u32 << size;
            let n = lanes_bytes * 8 / esz;
            let a = self.q[rn as usize];
            let vals: Vec<u64> = (0..n).map(|i| lane(a, esz, i)).collect();
            let r = match ((w >> 12) & 31, u) {
                (27, 0) => vals.iter().fold(0u64, |s, x| s.wrapping_add(*x)),
                (10, 1) => *vals.iter().max().unwrap(),
                (26, 1) => *vals.iter().min().unwrap(),
                (10, 0) => vals.iter().map(|x| sx(*x, esz)).max().unwrap() as u64,
                (26, 0) => vals.iter().map(|x| sx(*x, esz)).min().unwrap() as u64,
                _ => return bad(),
            };
            self.q[rd as usize] = (r & ones(esz)) as u128;
            return Ok(None);
        }
        // scalar pairwise FADDP
        if w & 0xffbffc00 == 0x7e30d800 {
            let fdbl = (w >> 22) & 1 == 1;
            let a = self.q[rn as usize];
            let v = if fdbl { (f64::from_bits(lane(a, 64, 0)) + f64::from_bits(lane(a, 64, 1))).to_bits() as u128 } else { (f32::from_bits(lane(a, 32, 0) as u32) + f32::from_bits(lane(a, 32, 1) as u32)).to_bits() as u128 };
            self.q[rd as usize] = v;
            return Ok(None);
        }
        bad()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Run raw instruction words with integer arguments; returns x0.
    pub fn exec(words: &[u32], args: &[u64]) -> R<u64> {
        let mut m = Mem::new();
        m.map(0x1000, 0x1000, false);
        m.map(0x100000, 0x10000, true);
        for (i, w) in words.iter().enumerate() {
            m.regions[0].data[i * 4..i * 4 + 4].copy_from_slice(&w.to_le_bytes());
        }
        let mut c = Cpu { sp: 0x110000, pc: 0x1000, ..Default::default() };
        for (i, a) in args.iter().enumerate() {
            c.x[i] = *a
        }
        c.x[30] = 0xdead0000;
        let mut fuel = 1_000_000;
        match c.run(&mut m, &mut fuel, &|pc| pc == 0xdead0000)? {
            Stop::Host(_) => Ok(c.x[0]),
            Stop::Svc(_) => Err("svc".into()),
        }
    }
    #[test]
    fn bitmasks() {
        assert_eq!(bitmask(0, 0b111100, 0, 32).unwrap().0, 0x5555_5555 & 0x5555_5555 | 0);
        assert_eq!(bitmask(1, 0b000111, 0, 64).unwrap().0, 0xff);
        assert_eq!(bitmask(0, 0b000000, 0, 32).unwrap().0, 0x0000_0001);
    }
}
