// java.time subset: Instant, LocalDate, LocalTime, LocalDateTime, ZonedDateTime, Duration,
// YearMonth, Month, DayOfWeek, ChronoUnit and DateTimeFormatter. Every zone is treated as UTC.
use super::jlib::*;
use super::vm::{Ref, Vm, VR};

const DAY_NS: i64 = 86_400_000_000_000;
const MONTHS: [&str; 12] = ["JANUARY", "FEBRUARY", "MARCH", "APRIL", "MAY", "JUNE", "JULY", "AUGUST", "SEPTEMBER", "OCTOBER", "NOVEMBER", "DECEMBER"];
const DAYS: [&str; 7] = ["MONDAY", "TUESDAY", "WEDNESDAY", "THURSDAY", "FRIDAY", "SATURDAY", "SUNDAY"];
const UNITS: [&str; 11] = ["NANOS", "MICROS", "MILLIS", "SECONDS", "MINUTES", "HOURS", "HALF_DAYS", "DAYS", "WEEKS", "MONTHS", "YEARS"];
const UNIT_NS: [i64; 9] = [1, 1_000, 1_000_000, 1_000_000_000, 60_000_000_000, 3_600_000_000_000, 43_200_000_000_000, DAY_NS, 7 * DAY_NS];

fn w(a: &[u32], i: usize) -> u64 {
    a[i] as u64 | ((a[i + 1] as u64) << 32)
}
fn g(vm: &Vm, r: Ref, f: &str) -> i64 {
    vm.xget(r, f) as i64
}

/// Days since 1970-01-01 for a proleptic Gregorian date.
pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}
pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + (m <= 2) as i64, m, d)
}
fn leap(y: i64) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}
fn month_len(y: i64, m: u32) -> u32 {
    match m {
        2 if leap(y) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}
fn plus_months(d: i64, n: i64) -> i64 {
    let (y, m, dd) = civil_from_days(d);
    let t = y * 12 + (m as i64 - 1) + n;
    let (ny, nm) = (t.div_euclid(12), (t.rem_euclid(12) + 1) as u32);
    days_from_civil(ny, nm, dd.min(month_len(ny, nm)))
}
fn now_ns() -> (i64, i64) {
    let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    (d.as_secs() as i64, d.subsec_nanos() as i64)
}

fn mk(vm: &mut Vm, cls: &str, f: &[(&str, i64)]) -> VR<Ref> {
    let r = vm.alloc(cls)?;
    for (k, v) in f {
        vm.xset(r, k, *v as u64);
    }
    Ok(r)
}
fn date(vm: &mut Vm, d: i64) -> VR<u64> {
    Ok(mk(vm, "Ljava/time/LocalDate;", &[("d", d)])? as u64)
}
fn time(vm: &mut Vm, t: i64) -> VR<u64> {
    Ok(mk(vm, "Ljava/time/LocalTime;", &[("t", t.rem_euclid(DAY_NS))])? as u64)
}
fn ldt(vm: &mut Vm, cls: &str, total: i128) -> VR<u64> {
    let d = total.div_euclid(DAY_NS as i128) as i64;
    let t = total.rem_euclid(DAY_NS as i128) as i64;
    let r = mk(vm, cls, &[("d", d), ("t", t)])?;
    if cls == "Ljava/time/ZonedDateTime;" {
        let z = zone(vm)?;
        vm.xset(r, "z", z as u64);
    }
    Ok(r as u64)
}
fn instant(vm: &mut Vm, s: i64, n: i64) -> VR<u64> {
    let total = s as i128 * 1_000_000_000 + n as i128;
    Ok(mk(vm, "Ljava/time/Instant;", &[("s", total.div_euclid(1_000_000_000) as i64), ("n", total.rem_euclid(1_000_000_000) as i64)])? as u64)
}
fn duration(vm: &mut Vm, total: i128) -> VR<u64> {
    let total = total.clamp(i64::MIN as i128 * 1_000_000_000, i64::MAX as i128 * 1_000_000_000);
    Ok(mk(vm, "Ljava/time/Duration;", &[("s", total.div_euclid(1_000_000_000) as i64), ("n", total.rem_euclid(1_000_000_000) as i64)])? as u64)
}
fn zone(vm: &mut Vm) -> VR<Ref> {
    let c = vm.sym("Ljava/time/ZoneOffset;");
    let n = vm.sym("UTC");
    Ok(vm.fw_static_get(c, n)? as Ref)
}
fn enum_of(vm: &mut Vm, cls: &str, name: &str) -> VR<u64> {
    let c = vm.sym(cls);
    let n = vm.sym(name);
    vm.fw_static_get(c, n)
}
/// Nanoseconds since the epoch (or since midnight for LocalTime) of any supported temporal.
fn nanos(vm: &mut Vm, r: Ref) -> i128 {
    match vm.class_name_of(r).as_str() {
        "Ljava/time/Instant;" | "Ljava/time/Duration;" => g(vm, r, "s") as i128 * 1_000_000_000 + g(vm, r, "n") as i128,
        "Ljava/time/LocalDate;" => g(vm, r, "d") as i128 * DAY_NS as i128,
        "Ljava/time/LocalTime;" => g(vm, r, "t") as i128,
        _ => g(vm, r, "d") as i128 * DAY_NS as i128 + g(vm, r, "t") as i128,
    }
}
/// Epoch day of a temporal that carries a date.
fn epoch_day(vm: &mut Vm, r: Ref) -> i64 {
    match vm.class_name_of(r).as_str() {
        "Ljava/time/Instant;" => g(vm, r, "s").div_euclid(86_400),
        "Ljava/time/YearMonth;" => days_from_civil(g(vm, r, "y"), g(vm, r, "m") as u32, 1),
        _ => g(vm, r, "d"),
    }
}
fn same(vm: &mut Vm, a: Ref, b: Ref) -> bool {
    b != 0 && vm.class_name_of(a) == vm.class_name_of(b) && nanos(vm, a) == nanos(vm, b) && g(vm, a, "y") == g(vm, b, "y") && g(vm, a, "m") == g(vm, b, "m")
}
fn cmp(vm: &mut Vm, a: Ref, b: Ref) -> i64 {
    let (x, y) = (nanos(vm, a) + (g(vm, a, "y") * 12 + g(vm, a, "m")) as i128, nanos(vm, b) + (g(vm, b, "y") * 12 + g(vm, b, "m")) as i128);
    x.cmp(&y) as i64
}
fn unit_between(vm: &mut Vm, unit: i64, a: Ref, b: Ref) -> i64 {
    if unit >= 9 {
        let (ya, ma, da) = civil_from_days(epoch_day(vm, a));
        let (yb, mb, db) = civil_from_days(epoch_day(vm, b));
        let mut months = (yb * 12 + mb as i64) - (ya * 12 + ma as i64);
        let tail = (db as i64, nanos(vm, b).rem_euclid(DAY_NS as i128)) < (da as i64, nanos(vm, a).rem_euclid(DAY_NS as i128));
        if months > 0 && tail {
            months -= 1;
        } else if months < 0 && !tail && (db, 0) != (da, 0) {
            months += 1;
        }
        return if unit == 10 { months / 12 } else { months };
    }
    let diff = nanos(vm, b) - nanos(vm, a);
    (diff / UNIT_NS[unit as usize] as i128) as i64
}

// ---- formatting ----
fn fields(vm: &mut Vm, r: Ref) -> (i64, u32, u32, i64, usize) {
    let cls = vm.class_name_of(r);
    let (d, t) = match cls.as_str() {
        "Ljava/time/Instant;" => {
            let n = nanos(vm, r);
            (n.div_euclid(DAY_NS as i128) as i64, n.rem_euclid(DAY_NS as i128) as i64)
        }
        "Ljava/time/LocalTime;" => (0, g(vm, r, "t")),
        "Ljava/time/LocalDate;" => (g(vm, r, "d"), 0),
        "Ljava/time/YearMonth;" => (days_from_civil(g(vm, r, "y"), g(vm, r, "m") as u32, 1), 0),
        _ => (g(vm, r, "d"), g(vm, r, "t")),
    };
    let (y, m, dd) = civil_from_days(d);
    (y, m, dd, t, (d + 3).rem_euclid(7) as usize)
}
pub fn format_pattern(p: &str, y: i64, m: u32, d: u32, nod: i64, dow: usize) -> String {
    let (h, mi, s, ns) = (nod / 3_600_000_000_000, nod / 60_000_000_000 % 60, nod / 1_000_000_000 % 60, nod % 1_000_000_000);
    let mut out = String::new();
    let c: Vec<char> = p.chars().collect();
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        if ch == '\'' {
            let mut j = i + 1;
            if j < c.len() && c[j] == '\'' {
                out.push('\'');
                i += 2;
                continue;
            }
            while j < c.len() && c[j] != '\'' {
                out.push(c[j]);
                j += 1;
            }
            i = j + 1;
            continue;
        }
        let mut n = 1;
        while i + n < c.len() && c[i + n] == ch {
            n += 1;
        }
        let num = |v: i64, n: usize| format!("{:0width$}", v, width = n);
        let cap = |s: &str| {
            let mut x = s[..1].to_string();
            x.push_str(&s[1..].to_lowercase());
            x
        };
        match ch {
            'y' | 'u' => out.push_str(&if n == 2 { num(y.rem_euclid(100), 2) } else { num(y, n) }),
            'M' | 'L' => out.push_str(&match n {
                1 | 2 => num(m as i64, n),
                3 => cap(&MONTHS[m as usize - 1][..3]),
                _ => cap(MONTHS[m as usize - 1]),
            }),
            'd' => out.push_str(&num(d as i64, n)),
            'E' | 'e' | 'c' => out.push_str(&if n >= 4 { cap(DAYS[dow]) } else { cap(&DAYS[dow][..3]) }),
            'H' => out.push_str(&num(h, n)),
            'k' => out.push_str(&num(if h == 0 { 24 } else { h }, n)),
            'h' => out.push_str(&num(if h % 12 == 0 { 12 } else { h % 12 }, n)),
            'K' => out.push_str(&num(h % 12, n)),
            'm' => out.push_str(&num(mi, n)),
            's' => out.push_str(&num(s, n)),
            'S' => out.push_str(&format!("{:09}", ns)[..n.min(9)]),
            'a' => out.push_str(if h < 12 { "AM" } else { "PM" }),
            'X' | 'x' | 'Z' => out.push_str(if ch == 'X' { "Z" } else { "+0000" }),
            'z' | 'V' | 'O' => out.push_str("UTC"),
            _ => {
                for _ in 0..n {
                    out.push(ch)
                }
            }
        }
        i += n;
    }
    out
}
fn fmt_with(vm: &mut Vm, f: Ref, t: Ref) -> VR<u64> {
    let p = vm.xget(f, "p") as Ref;
    let p = if p == 0 { "yyyy-MM-dd'T'HH:mm:ss".to_string() } else { vm.st(p) };
    let (y, m, d, nod, dow) = fields(vm, t);
    let s = format_pattern(&p, y, m, d, nod, dow);
    Ok(vm.str(&s)? as u64)
}
fn iso(vm: &mut Vm, r: Ref) -> VR<u64> {
    let cls = vm.class_name_of(r);
    let (y, m, d, nod, _) = fields(vm, r);
    let tm = |nod: i64| {
        let base = format_pattern("HH:mm", 0, 1, 1, nod, 0);
        let (s, ns) = (nod / 1_000_000_000 % 60, nod % 1_000_000_000);
        if ns != 0 {
            format!("{base}:{s:02}.{}", format!("{ns:09}").trim_end_matches("000"))
        } else if s != 0 {
            format!("{base}:{s:02}")
        } else {
            base
        }
    };
    let date = format!("{y:04}-{m:02}-{d:02}");
    let s = match cls.as_str() {
        "Ljava/time/LocalDate;" => date,
        "Ljava/time/LocalTime;" => tm(nod),
        "Ljava/time/YearMonth;" => format!("{y:04}-{m:02}"),
        "Ljava/time/Instant;" => {
            let t = tm(nod);
            format!("{date}T{}Z", if t.len() == 5 { format!("{t}:00") } else { t })
        }
        "Ljava/time/ZonedDateTime;" => format!("{date}T{}Z", tm(nod)),
        "Ljava/time/Duration;" => {
            let n = nanos(vm, r);
            let secs = n as f64 / 1e9;
            if n == 0 { "PT0S".into() } else { format!("PT{}S", secs) }
        }
        _ => format!("{date}T{}", tm(nod)),
    };
    Ok(vm.str(&s)? as u64)
}
fn parse_time(s: &str) -> Option<i64> {
    let mut p = s.split(':');
    let h: i64 = p.next()?.parse().ok()?;
    let m: i64 = p.next()?.parse().ok()?;
    let (sec, ns) = match p.next() {
        Some(x) => {
            let (a, b) = x.split_once('.').unwrap_or((x, "0"));
            (a.parse::<i64>().ok()?, format!("{:0<9}", &b[..b.len().min(9)]).parse::<i64>().ok()?)
        }
        None => (0, 0),
    };
    (h < 24 && m < 60 && sec < 60).then_some(h * 3_600_000_000_000 + m * 60_000_000_000 + sec * 1_000_000_000 + ns)
}
fn parse_date(s: &str) -> Option<i64> {
    let mut p = s.splitn(3, '-');
    let y: i64 = p.next()?.parse().ok()?;
    let m: u32 = p.next()?.parse().ok()?;
    let d: u32 = p.next()?.get(..2)?.parse().ok()?;
    (m >= 1 && m <= 12 && d >= 1 && d <= month_len(y, m)).then(|| days_from_civil(y, m, d))
}
fn bad_parse(vm: &mut Vm, s: &str) -> super::vm::Ex {
    vm.throw("Ljava/time/format/DateTimeParseException;", &format!("Text '{s}' could not be parsed"))
}

pub fn static_field(vm: &mut Vm, cls: &str, name: &str) -> VR<Option<u64>> {
    let idx = |l: &[&str]| l.iter().position(|x| *x == name);
    let e = |vm: &mut Vm, c: &str, i: usize| -> VR<u64> {
        let r = mk(vm, c, &[("ordinal", i as i64), ("u", i as i64)])?;
        let s = vm.str(name)?;
        vm.xset(r, "name", s as u64);
        Ok(r as u64)
    };
    Ok(Some(match cls {
        "Ljava/time/Month;" => match idx(&MONTHS) { Some(i) => e(vm, cls, i)?, None => return Ok(None) },
        "Ljava/time/DayOfWeek;" => match idx(&DAYS) { Some(i) => e(vm, cls, i)?, None => return Ok(None) },
        "Ljava/time/temporal/ChronoUnit;" => match idx(&UNITS) { Some(i) => e(vm, cls, i)?, None => return Ok(None) },
        "Ljava/time/format/FormatStyle;" => match idx(&["FULL", "LONG", "MEDIUM", "SHORT"]) { Some(i) => e(vm, cls, i)?, None => return Ok(None) },
        "Ljava/time/format/TextStyle;" => match idx(&["FULL", "FULL_STANDALONE", "SHORT", "SHORT_STANDALONE", "NARROW", "NARROW_STANDALONE"]) { Some(i) => e(vm, cls, i)?, None => return Ok(None) },
        "Ljava/time/ZoneOffset;" if name == "UTC" => {
            let r = vm.alloc("Ljava/time/ZoneOffset;")?;
            let s = vm.str("Z")?;
            vm.xset(r, "id", s as u64);
            r as u64
        }
        "Ljava/time/LocalTime;" => match name {
            "MIDNIGHT" | "MIN" => time(vm, 0)?,
            "NOON" => time(vm, DAY_NS / 2)?,
            "MAX" => time(vm, DAY_NS - 1)?,
            _ => return Ok(None),
        },
        "Ljava/time/LocalDate;" if name == "EPOCH" => date(vm, 0)?,
        "Ljava/time/Instant;" if name == "EPOCH" => instant(vm, 0, 0)?,
        "Ljava/time/Duration;" if name == "ZERO" => duration(vm, 0)?,
        "Ljava/time/format/DateTimeFormatter;" => {
            let p = match name {
                "ISO_LOCAL_DATE" | "ISO_DATE" => "yyyy-MM-dd",
                "ISO_LOCAL_TIME" | "ISO_TIME" => "HH:mm:ss",
                "ISO_INSTANT" | "ISO_OFFSET_DATE_TIME" | "ISO_ZONED_DATE_TIME" | "ISO_DATE_TIME" => "yyyy-MM-dd'T'HH:mm:ss'Z'",
                "BASIC_ISO_DATE" => "yyyyMMdd",
                _ => "yyyy-MM-dd'T'HH:mm:ss",
            };
            formatter(vm, p)?
        }
        _ => return Ok(None),
    }))
}
fn formatter(vm: &mut Vm, p: &str) -> VR<u64> {
    let r = vm.alloc("Ljava/time/format/DateTimeFormatter;")?;
    let s = vm.str(p)?;
    vm.xset(r, "p", s as u64);
    Ok(r as u64)
}
fn style_pattern(date: Option<i64>, time: Option<i64>) -> String {
    let d = date.map(|s| match s {
        0 => "EEEE, MMMM d, yyyy",
        1 => "MMMM d, yyyy",
        2 => "MMM d, yyyy",
        _ => "M/d/yy",
    });
    let t = time.map(|s| if s >= 3 { "h:mm a" } else { "h:mm:ss a" });
    match (d, t) {
        (Some(d), Some(t)) => format!("{d}, {t}"),
        (Some(d), None) => d.into(),
        (None, Some(t)) => t.into(),
        _ => String::new(),
    }
}
fn month_obj(vm: &mut Vm, m: u32) -> VR<u64> {
    enum_of(vm, "Ljava/time/Month;", MONTHS[m as usize - 1])
}

pub fn register(vm: &mut Vm) {
    vm.reg("Ljava/time/Clock;", &[
        ("systemDefaultZone", h!(vm, a, vm.alloc("Ljava/time/Clock;")? as u64)),
        ("systemUTC", h!(vm, a, vm.alloc("Ljava/time/Clock;")? as u64)),
        ("millis", h!(vm, a, { let (s, n) = now_ns(); (s * 1000 + n / 1_000_000) as u64 })),
        ("instant", h!(vm, a, { let (s, n) = now_ns(); instant(vm, s, n)? })),
        ("getZone", h!(vm, a, zone(vm)? as u64)),
    ]);
    for z in ["Ljava/time/ZoneId;", "Ljava/time/ZoneOffset;", "Ljava/time/ZoneRegion;"] {
        vm.reg(z, &[
            ("systemDefault", h!(vm, a, zone(vm)? as u64)),
            ("of", h!(vm, a, zone(vm)? as u64)),
            ("ofHours", h!(vm, a, zone(vm)? as u64)),
            ("ofOffset", h!(vm, a, zone(vm)? as u64)),
            ("getId", h!(vm, a, { let i = vm.xget(a[0], "id"); if i != 0 { i } else { vm.intern("Z")? as u64 } })),
            ("toString", h!(vm, a, { let i = vm.xget(a[0], "id"); if i != 0 { i } else { vm.intern("Z")? as u64 } })),
            ("getRules", h!(vm, a, vm.alloc("Ljava/time/zone/ZoneRules;")? as u64)),
            ("normalized", h!(vm, a, a[0] as u64)),
            ("getTotalSeconds", h!(vm, a, 0)),
            ("hashCode", h!(vm, a, 90)),
            ("equals", h!(vm, a, (a[1] != 0 && vm.class_name_of(a[1]).starts_with("Ljava/time/Zone")) as u64)),
        ]);
    }
    vm.reg("Ljava/time/zone/ZoneRules;", &[
        ("getValidOffsets", h!(vm, a, { let l = vm.alloc("Ljava/util/ArrayList;")?; let z = zone(vm)?; vm.invoke_host("Ljava/util/ArrayList;", "add", "(Ljava/lang/Object;)Z", &[l, z])?; l as u64 })),
        ("getOffset", h!(vm, a, zone(vm)? as u64)),
        ("isDaylightSavings", h!(vm, a, 0)),
        ("isFixedOffset", h!(vm, a, 1)),
    ]);
    vm.reg("Ljava/time/Instant;", &[
        ("now", h!(vm, a, { let (s, n) = now_ns(); instant(vm, s, n)? })),
        ("ofEpochMilli", h!(vm, a, { let ms = w(a, 0) as i64; instant(vm, ms.div_euclid(1000), ms.rem_euclid(1000) * 1_000_000)? })),
        ("ofEpochSecond", h!(vm, a, { let n = if a.len() >= 4 { w(a, 2) as i64 } else { 0 }; instant(vm, w(a, 0) as i64, n)? })),
        ("parse", h!(vm, a, {
            let s = sarg(vm, a[0])?.to_string();
            let (dp, tp) = s.trim_end_matches('Z').split_once('T').unwrap_or((&s, "00:00"));
            match (parse_date(dp), parse_time(tp)) {
                (Some(d), Some(t)) => { let total = d as i128 * DAY_NS as i128 + t as i128; instant(vm, total.div_euclid(1_000_000_000) as i64, total.rem_euclid(1_000_000_000) as i64)? }
                _ => return Err(bad_parse(vm, &s)),
            }
        })),
        ("toEpochMilli", h!(vm, a, (g(vm, a[0], "s") * 1000 + g(vm, a[0], "n") / 1_000_000) as u64)),
        ("getEpochSecond", h!(vm, a, g(vm, a[0], "s") as u64)),
        ("getNano", h!(vm, a, g(vm, a[0], "n") as u64)),
        ("plusSeconds", h!(vm, a, { let (s, n) = (g(vm, a[0], "s"), g(vm, a[0], "n")); instant(vm, s + w(a, 1) as i64, n)? })),
        ("minusSeconds", h!(vm, a, { let (s, n) = (g(vm, a[0], "s"), g(vm, a[0], "n")); instant(vm, s - w(a, 1) as i64, n)? })),
        ("plusMillis", h!(vm, a, { let (s, n) = (g(vm, a[0], "s"), g(vm, a[0], "n")); instant(vm, s, n + w(a, 1) as i64 * 1_000_000)? })),
        ("plus(Ljava/time/temporal/TemporalAmount;)", h!(vm, a, { let t = nanos(vm, a[0]) + nanos(vm, a[1]); instant(vm, t.div_euclid(1_000_000_000) as i64, t.rem_euclid(1_000_000_000) as i64)? })),
        ("minus(Ljava/time/temporal/TemporalAmount;)", h!(vm, a, { let t = nanos(vm, a[0]) - nanos(vm, a[1]); instant(vm, t.div_euclid(1_000_000_000) as i64, t.rem_euclid(1_000_000_000) as i64)? })),
        ("truncatedTo", h!(vm, a, { let u = g(vm, a[1], "u").min(8) as usize; let t = nanos(vm, a[0]); let t = t - t.rem_euclid(UNIT_NS[u] as i128); instant(vm, t.div_euclid(1_000_000_000) as i64, t.rem_euclid(1_000_000_000) as i64)? })),
        ("atZone", h!(vm, a, { let t = nanos(vm, a[0]); ldt(vm, "Ljava/time/ZonedDateTime;", t)? })),
    ]);
    // Shared comparison, equality and string forms for all value types.
    for c in ["Ljava/time/Instant;", "Ljava/time/LocalDate;", "Ljava/time/LocalTime;", "Ljava/time/LocalDateTime;", "Ljava/time/ZonedDateTime;", "Ljava/time/Duration;", "Ljava/time/YearMonth;"] {
        vm.reg(c, &[
            ("isBefore", h!(vm, a, (cmp(vm, a[0], a[1]) < 0) as u64)),
            ("isAfter", h!(vm, a, (cmp(vm, a[0], a[1]) > 0) as u64)),
            ("isEqual", h!(vm, a, (cmp(vm, a[0], a[1]) == 0) as u64)),
            ("compareTo", h!(vm, a, cmp(vm, a[0], a[1]) as i32 as u32 as u64)),
            ("equals", h!(vm, a, same(vm, a[0], a[1]) as u64)),
            ("hashCode", h!(vm, a, { let n = nanos(vm, a[0]) + (g(vm, a[0], "y") * 12 + g(vm, a[0], "m")) as i128; ((n ^ (n >> 32)) as i32) as u32 as u64 })),
            ("toString", h!(vm, a, iso(vm, a[0])?)),
            ("format", h!(vm, a, fmt_with(vm, a[1], a[0])?)),
            ("until(Ljava/time/temporal/Temporal;Ljava/time/temporal/TemporalUnit;)", h!(vm, a, { let u = g(vm, a[2], "u"); unit_between(vm, u, a[0], a[1]) as u64 })),
        ]);
    }
    vm.reg("Ljava/time/LocalDate;", &[
        ("now", h!(vm, a, { let (s, _) = now_ns(); date(vm, s.div_euclid(86_400))? })),
        ("of(III)", h!(vm, a, { let (y, m, d) = (a[0] as i32 as i64, a[1], a[2]); if m < 1 || m > 12 || d < 1 || d > month_len(y, m) { return Err(vm.throw("Ljava/time/DateTimeException;", "Invalid date")); } date(vm, days_from_civil(y, m, d))? })),
        ("of(ILjava/time/Month;I)", h!(vm, a, { let m = g(vm, a[1], "ordinal") as u32 + 1; let y = a[0] as i32 as i64; date(vm, days_from_civil(y, m, a[2].min(month_len(y, m))))? })),
        ("ofEpochDay", h!(vm, a, date(vm, w(a, 0) as i64)?)),
        ("parse", h!(vm, a, { let s = sarg(vm, a[0])?.to_string(); match parse_date(&s) { Some(d) => date(vm, d)?, None => return Err(bad_parse(vm, &s)) } })),
        ("plusDays", h!(vm, a, { let d = g(vm, a[0], "d") + w(a, 1) as i64; date(vm, d)? })),
        ("minusDays", h!(vm, a, { let d = g(vm, a[0], "d") - w(a, 1) as i64; date(vm, d)? })),
        ("plusWeeks", h!(vm, a, { let d = g(vm, a[0], "d") + 7 * w(a, 1) as i64; date(vm, d)? })),
        ("minusWeeks", h!(vm, a, { let d = g(vm, a[0], "d") - 7 * w(a, 1) as i64; date(vm, d)? })),
        ("plusMonths", h!(vm, a, { let d = plus_months(g(vm, a[0], "d"), w(a, 1) as i64); date(vm, d)? })),
        ("minusMonths", h!(vm, a, { let d = plus_months(g(vm, a[0], "d"), -(w(a, 1) as i64)); date(vm, d)? })),
        ("plusYears", h!(vm, a, { let d = plus_months(g(vm, a[0], "d"), 12 * w(a, 1) as i64); date(vm, d)? })),
        ("minusYears", h!(vm, a, { let d = plus_months(g(vm, a[0], "d"), -12 * w(a, 1) as i64); date(vm, d)? })),
        ("withDayOfMonth", h!(vm, a, { let (y, m, _) = civil_from_days(g(vm, a[0], "d")); date(vm, days_from_civil(y, m, a[1].clamp(1, month_len(y, m))))? })),
        ("getYear", h!(vm, a, civil_from_days(g(vm, a[0], "d")).0 as u32 as u64)),
        ("getMonthValue", h!(vm, a, civil_from_days(g(vm, a[0], "d")).1 as u64)),
        ("getMonth", h!(vm, a, { let m = civil_from_days(g(vm, a[0], "d")).1; month_obj(vm, m)? })),
        ("getDayOfMonth", h!(vm, a, civil_from_days(g(vm, a[0], "d")).2 as u64)),
        ("getDayOfYear", h!(vm, a, { let d = g(vm, a[0], "d"); let y = civil_from_days(d).0; (d - days_from_civil(y, 1, 1) + 1) as u64 })),
        ("getDayOfWeek", h!(vm, a, { let i = (g(vm, a[0], "d") + 3).rem_euclid(7) as usize; enum_of(vm, "Ljava/time/DayOfWeek;", DAYS[i])? })),
        ("lengthOfMonth", h!(vm, a, { let (y, m, _) = civil_from_days(g(vm, a[0], "d")); month_len(y, m) as u64 })),
        ("isLeapYear", h!(vm, a, leap(civil_from_days(g(vm, a[0], "d")).0) as u64)),
        ("toEpochDay", h!(vm, a, g(vm, a[0], "d") as u64)),
        ("atStartOfDay()", h!(vm, a, { let d = g(vm, a[0], "d") as i128 * DAY_NS as i128; ldt(vm, "Ljava/time/LocalDateTime;", d)? })),
        ("atStartOfDay(Ljava/time/ZoneId;)", h!(vm, a, { let d = g(vm, a[0], "d") as i128 * DAY_NS as i128; ldt(vm, "Ljava/time/ZonedDateTime;", d)? })),
        ("atTime(Ljava/time/LocalTime;)", h!(vm, a, { let d = g(vm, a[0], "d") as i128 * DAY_NS as i128 + g(vm, a[1], "t") as i128; ldt(vm, "Ljava/time/LocalDateTime;", d)? })),
        ("atTime(II)", h!(vm, a, { let d = g(vm, a[0], "d") as i128 * DAY_NS as i128 + a[1] as i128 * 3_600_000_000_000 + a[2] as i128 * 60_000_000_000; ldt(vm, "Ljava/time/LocalDateTime;", d)? })),
    ]);
    vm.reg("Ljava/time/LocalTime;", &[
        ("now", h!(vm, a, { let t = nanos_now(); time(vm, (t % DAY_NS as i128) as i64)? })),
        ("of(II)", h!(vm, a, time(vm, a[0] as i64 * 3_600_000_000_000 + a[1] as i64 * 60_000_000_000)?)),
        ("of(III)", h!(vm, a, time(vm, a[0] as i64 * 3_600_000_000_000 + a[1] as i64 * 60_000_000_000 + a[2] as i64 * 1_000_000_000)?)),
        ("of(IIII)", h!(vm, a, time(vm, a[0] as i64 * 3_600_000_000_000 + a[1] as i64 * 60_000_000_000 + a[2] as i64 * 1_000_000_000 + a[3] as i64)?)),
        ("ofSecondOfDay", h!(vm, a, time(vm, w(a, 0) as i64 * 1_000_000_000)?)),
        ("parse", h!(vm, a, { let s = sarg(vm, a[0])?.to_string(); match parse_time(&s) { Some(t) => time(vm, t)?, None => return Err(bad_parse(vm, &s)) } })),
        ("getHour", h!(vm, a, (g(vm, a[0], "t") / 3_600_000_000_000) as u64)),
        ("getMinute", h!(vm, a, (g(vm, a[0], "t") / 60_000_000_000 % 60) as u64)),
        ("getSecond", h!(vm, a, (g(vm, a[0], "t") / 1_000_000_000 % 60) as u64)),
        ("getNano", h!(vm, a, (g(vm, a[0], "t") % 1_000_000_000) as u64)),
        ("toSecondOfDay", h!(vm, a, (g(vm, a[0], "t") / 1_000_000_000) as u64)),
        ("withSecond", h!(vm, a, { let t = g(vm, a[0], "t"); time(vm, t - t / 1_000_000_000 % 60 * 1_000_000_000 + a[1] as i64 * 1_000_000_000)? })),
        ("withNano", h!(vm, a, { let t = g(vm, a[0], "t"); time(vm, t - t % 1_000_000_000 + a[1] as i64)? })),
        ("withHour", h!(vm, a, { let t = g(vm, a[0], "t"); time(vm, t % 3_600_000_000_000 + a[1] as i64 * 3_600_000_000_000)? })),
        ("withMinute", h!(vm, a, { let t = g(vm, a[0], "t"); time(vm, t - t / 60_000_000_000 % 60 * 60_000_000_000 + a[1] as i64 * 60_000_000_000)? })),
        ("plusMinutes", h!(vm, a, { let t = g(vm, a[0], "t") + w(a, 1) as i64 * 60_000_000_000; time(vm, t)? })),
        ("plusHours", h!(vm, a, { let t = g(vm, a[0], "t") + w(a, 1) as i64 * 3_600_000_000_000; time(vm, t)? })),
        ("plusSeconds", h!(vm, a, { let t = g(vm, a[0], "t") + w(a, 1) as i64 * 1_000_000_000; time(vm, t)? })),
        ("minusMinutes", h!(vm, a, { let t = g(vm, a[0], "t") - w(a, 1) as i64 * 60_000_000_000; time(vm, t)? })),
    ]);
    for c in ["Ljava/time/LocalDateTime;", "Ljava/time/ZonedDateTime;"] {
        vm.reg(c, &[
            ("toLocalDate", h!(vm, a, { let d = g(vm, a[0], "d"); date(vm, d)? })),
            ("toLocalTime", h!(vm, a, { let t = g(vm, a[0], "t"); time(vm, t)? })),
            ("toLocalDateTime", h!(vm, a, { let t = nanos(vm, a[0]); ldt(vm, "Ljava/time/LocalDateTime;", t)? })),
            ("atZone", h!(vm, a, { let t = nanos(vm, a[0]); ldt(vm, "Ljava/time/ZonedDateTime;", t)? })),
            ("withZoneSameInstant", h!(vm, a, { let t = nanos(vm, a[0]); ldt(vm, "Ljava/time/ZonedDateTime;", t)? })),
            ("withZoneSameLocal", h!(vm, a, { let t = nanos(vm, a[0]); ldt(vm, "Ljava/time/ZonedDateTime;", t)? })),
            ("toInstant", h!(vm, a, { let t = nanos(vm, a[0]); instant(vm, t.div_euclid(1_000_000_000) as i64, t.rem_euclid(1_000_000_000) as i64)? })),
            ("toEpochSecond", h!(vm, a, (nanos(vm, a[0]).div_euclid(1_000_000_000)) as i64 as u64)),
            ("getZone", h!(vm, a, zone(vm)? as u64)),
            ("getOffset", h!(vm, a, zone(vm)? as u64)),
            ("getYear", h!(vm, a, civil_from_days(g(vm, a[0], "d")).0 as u32 as u64)),
            ("getMonthValue", h!(vm, a, civil_from_days(g(vm, a[0], "d")).1 as u64)),
            ("getMonth", h!(vm, a, { let m = civil_from_days(g(vm, a[0], "d")).1; month_obj(vm, m)? })),
            ("getDayOfMonth", h!(vm, a, civil_from_days(g(vm, a[0], "d")).2 as u64)),
            ("getDayOfWeek", h!(vm, a, { let i = (g(vm, a[0], "d") + 3).rem_euclid(7) as usize; enum_of(vm, "Ljava/time/DayOfWeek;", DAYS[i])? })),
            ("getHour", h!(vm, a, (g(vm, a[0], "t") / 3_600_000_000_000) as u64)),
            ("getMinute", h!(vm, a, (g(vm, a[0], "t") / 60_000_000_000 % 60) as u64)),
            ("getSecond", h!(vm, a, (g(vm, a[0], "t") / 1_000_000_000 % 60) as u64)),
            ("getNano", h!(vm, a, (g(vm, a[0], "t") % 1_000_000_000) as u64)),
            ("plusSeconds", h!(vm, a, shift(vm, a, 1_000_000_000)?)),
            ("plusMinutes", h!(vm, a, shift(vm, a, 60_000_000_000)?)),
            ("plusHours", h!(vm, a, shift(vm, a, 3_600_000_000_000)?)),
            ("plusDays", h!(vm, a, shift(vm, a, DAY_NS)?)),
            ("plusWeeks", h!(vm, a, shift(vm, a, 7 * DAY_NS)?)),
            ("minusSeconds", h!(vm, a, shift(vm, a, -1_000_000_000)?)),
            ("minusMinutes", h!(vm, a, shift(vm, a, -60_000_000_000)?)),
            ("minusHours", h!(vm, a, shift(vm, a, -3_600_000_000_000)?)),
            ("minusDays", h!(vm, a, shift(vm, a, -DAY_NS)?)),
            ("plusMonths", h!(vm, a, { let c = vm.class_name_of(a[0]); let d = plus_months(g(vm, a[0], "d"), w(a, 1) as i64); let t = g(vm, a[0], "t"); ldt(vm, &c, d as i128 * DAY_NS as i128 + t as i128)? })),
            ("plusYears", h!(vm, a, { let c = vm.class_name_of(a[0]); let d = plus_months(g(vm, a[0], "d"), 12 * w(a, 1) as i64); let t = g(vm, a[0], "t"); ldt(vm, &c, d as i128 * DAY_NS as i128 + t as i128)? })),
            ("minusMonths", h!(vm, a, { let c = vm.class_name_of(a[0]); let d = plus_months(g(vm, a[0], "d"), -(w(a, 1) as i64)); let t = g(vm, a[0], "t"); ldt(vm, &c, d as i128 * DAY_NS as i128 + t as i128)? })),
            ("withHour", h!(vm, a, { let c = vm.class_name_of(a[0]); let (d, t) = (g(vm, a[0], "d"), g(vm, a[0], "t")); ldt(vm, &c, d as i128 * DAY_NS as i128 + (t % 3_600_000_000_000 + a[1] as i64 * 3_600_000_000_000) as i128)? })),
            ("withMinute", h!(vm, a, { let c = vm.class_name_of(a[0]); let (d, t) = (g(vm, a[0], "d"), g(vm, a[0], "t")); ldt(vm, &c, d as i128 * DAY_NS as i128 + (t - t / 60_000_000_000 % 60 * 60_000_000_000 + a[1] as i64 * 60_000_000_000) as i128)? })),
            ("withSecond", h!(vm, a, { let c = vm.class_name_of(a[0]); let (d, t) = (g(vm, a[0], "d"), g(vm, a[0], "t")); ldt(vm, &c, d as i128 * DAY_NS as i128 + (t - t / 1_000_000_000 % 60 * 1_000_000_000 + a[1] as i64 * 1_000_000_000) as i128)? })),
            ("withNano", h!(vm, a, { let c = vm.class_name_of(a[0]); let (d, t) = (g(vm, a[0], "d"), g(vm, a[0], "t")); ldt(vm, &c, d as i128 * DAY_NS as i128 + (t - t % 1_000_000_000 + a[1] as i64) as i128)? })),
            ("truncatedTo", h!(vm, a, { let c = vm.class_name_of(a[0]); let u = g(vm, a[1], "u").min(8) as usize; let t = nanos(vm, a[0]); ldt(vm, &c, t - t.rem_euclid(UNIT_NS[u] as i128))? })),
        ]);
    }
    vm.reg("Ljava/time/LocalDateTime;", &[
        ("now", h!(vm, a, ldt(vm, "Ljava/time/LocalDateTime;", nanos_now())?)),
        ("of(Ljava/time/LocalDate;Ljava/time/LocalTime;)", h!(vm, a, { let t = g(vm, a[0], "d") as i128 * DAY_NS as i128 + g(vm, a[1], "t") as i128; ldt(vm, "Ljava/time/LocalDateTime;", t)? })),
        ("of(IIIII)", h!(vm, a, { let d = days_from_civil(a[0] as i32 as i64, a[1], a[2]); ldt(vm, "Ljava/time/LocalDateTime;", d as i128 * DAY_NS as i128 + a[3] as i128 * 3_600_000_000_000 + a[4] as i128 * 60_000_000_000)? })),
        ("of(IIIIII)", h!(vm, a, { let d = days_from_civil(a[0] as i32 as i64, a[1], a[2]); ldt(vm, "Ljava/time/LocalDateTime;", d as i128 * DAY_NS as i128 + a[3] as i128 * 3_600_000_000_000 + a[4] as i128 * 60_000_000_000 + a[5] as i128 * 1_000_000_000)? })),
        ("ofInstant", h!(vm, a, { let t = nanos(vm, a[0]); ldt(vm, "Ljava/time/LocalDateTime;", t)? })),
        ("parse", h!(vm, a, { let s = sarg(vm, a[0])?.to_string(); let (dp, tp) = s.split_once('T').unwrap_or((&s, "")); match (parse_date(dp), parse_time(tp)) { (Some(d), Some(t)) => ldt(vm, "Ljava/time/LocalDateTime;", d as i128 * DAY_NS as i128 + t as i128)?, _ => return Err(bad_parse(vm, &s)) } })),
    ]);
    vm.reg("Ljava/time/ZonedDateTime;", &[
        ("now", h!(vm, a, ldt(vm, "Ljava/time/ZonedDateTime;", nanos_now())?)),
        ("of(Ljava/time/LocalDateTime;Ljava/time/ZoneId;)", h!(vm, a, { let t = nanos(vm, a[0]); ldt(vm, "Ljava/time/ZonedDateTime;", t)? })),
        ("of(Ljava/time/LocalDate;Ljava/time/LocalTime;Ljava/time/ZoneId;)", h!(vm, a, { let t = g(vm, a[0], "d") as i128 * DAY_NS as i128 + g(vm, a[1], "t") as i128; ldt(vm, "Ljava/time/ZonedDateTime;", t)? })),
        ("ofInstant", h!(vm, a, { let t = nanos(vm, a[0]); ldt(vm, "Ljava/time/ZonedDateTime;", t)? })),
    ]);
    vm.reg("Ljava/time/Duration;", &[
        ("between", h!(vm, a, { let t = nanos(vm, a[1]) - nanos(vm, a[0]); duration(vm, t)? })),
        ("ofDays", h!(vm, a, duration(vm, w(a, 0) as i64 as i128 * DAY_NS as i128)?)),
        ("ofHours", h!(vm, a, duration(vm, w(a, 0) as i64 as i128 * 3_600_000_000_000)?)),
        ("ofMinutes", h!(vm, a, duration(vm, w(a, 0) as i64 as i128 * 60_000_000_000)?)),
        ("ofSeconds(J)", h!(vm, a, duration(vm, w(a, 0) as i64 as i128 * 1_000_000_000)?)),
        ("ofSeconds(JJ)", h!(vm, a, duration(vm, w(a, 0) as i64 as i128 * 1_000_000_000 + w(a, 2) as i64 as i128)?)),
        ("ofMillis", h!(vm, a, duration(vm, w(a, 0) as i64 as i128 * 1_000_000)?)),
        ("ofNanos", h!(vm, a, duration(vm, w(a, 0) as i64 as i128)?)),
        ("toMillis", h!(vm, a, (nanos(vm, a[0]) / 1_000_000) as i64 as u64)),
        ("toNanos", h!(vm, a, nanos(vm, a[0]) as i64 as u64)),
        ("toSeconds", h!(vm, a, g(vm, a[0], "s") as u64)),
        ("getSeconds", h!(vm, a, g(vm, a[0], "s") as u64)),
        ("getNano", h!(vm, a, g(vm, a[0], "n") as u64)),
        ("toMinutes", h!(vm, a, (g(vm, a[0], "s") / 60) as u64)),
        ("toHours", h!(vm, a, (g(vm, a[0], "s") / 3600) as u64)),
        ("toDays", h!(vm, a, (g(vm, a[0], "s") / 86400) as u64)),
        ("toMinutesPart", h!(vm, a, (g(vm, a[0], "s") / 60 % 60) as u64)),
        ("toSecondsPart", h!(vm, a, (g(vm, a[0], "s") % 60) as u64)),
        ("toHoursPart", h!(vm, a, (g(vm, a[0], "s") / 3600 % 24) as u64)),
        ("isZero", h!(vm, a, (nanos(vm, a[0]) == 0) as u64)),
        ("isNegative", h!(vm, a, (nanos(vm, a[0]) < 0) as u64)),
        ("negated", h!(vm, a, { let t = -nanos(vm, a[0]); duration(vm, t)? })),
        ("abs", h!(vm, a, { let t = nanos(vm, a[0]).abs(); duration(vm, t)? })),
        ("plus(Ljava/time/Duration;)", h!(vm, a, { let t = nanos(vm, a[0]) + nanos(vm, a[1]); duration(vm, t)? })),
        ("minus(Ljava/time/Duration;)", h!(vm, a, { let t = nanos(vm, a[0]) - nanos(vm, a[1]); duration(vm, t)? })),
        ("plusSeconds", h!(vm, a, { let t = nanos(vm, a[0]) + w(a, 1) as i64 as i128 * 1_000_000_000; duration(vm, t)? })),
        ("plusMillis", h!(vm, a, { let t = nanos(vm, a[0]) + w(a, 1) as i64 as i128 * 1_000_000; duration(vm, t)? })),
        ("multipliedBy", h!(vm, a, { let t = nanos(vm, a[0]) * w(a, 1) as i64 as i128; duration(vm, t)? })),
        ("dividedBy(J)", h!(vm, a, { let n = w(a, 1) as i64 as i128; if n == 0 { return Err(vm.throw("Ljava/lang/ArithmeticException;", "Cannot divide by zero")); } let t = nanos(vm, a[0]) / n; duration(vm, t)? })),
    ]);
    vm.reg("Ljava/time/YearMonth;", &[
        ("now", h!(vm, a, { let (y, m, _) = civil_from_days(now_ns().0.div_euclid(86_400)); mk(vm, "Ljava/time/YearMonth;", &[("y", y), ("m", m as i64)])? as u64 })),
        ("of(II)", h!(vm, a, mk(vm, "Ljava/time/YearMonth;", &[("y", a[0] as i32 as i64), ("m", a[1] as i64)])? as u64)),
        ("of(ILjava/time/Month;)", h!(vm, a, { let m = g(vm, a[1], "ordinal") + 1; mk(vm, "Ljava/time/YearMonth;", &[("y", a[0] as i32 as i64), ("m", m)])? as u64 })),
        ("from", h!(vm, a, { let d = epoch_day(vm, a[0]); let (y, m, _) = civil_from_days(d); mk(vm, "Ljava/time/YearMonth;", &[("y", y), ("m", m as i64)])? as u64 })),
        ("lengthOfMonth", h!(vm, a, month_len(g(vm, a[0], "y"), g(vm, a[0], "m") as u32) as u64)),
        ("atDay", h!(vm, a, { let d = days_from_civil(g(vm, a[0], "y"), g(vm, a[0], "m") as u32, a[1]); date(vm, d)? })),
        ("atEndOfMonth", h!(vm, a, { let (y, m) = (g(vm, a[0], "y"), g(vm, a[0], "m") as u32); date(vm, days_from_civil(y, m, month_len(y, m)))? })),
        ("getYear", h!(vm, a, g(vm, a[0], "y") as u32 as u64)),
        ("getMonthValue", h!(vm, a, g(vm, a[0], "m") as u64)),
        ("getMonth", h!(vm, a, { let m = g(vm, a[0], "m") as u32; month_obj(vm, m)? })),
        ("plusMonths", h!(vm, a, { let t = g(vm, a[0], "y") * 12 + g(vm, a[0], "m") - 1 + w(a, 1) as i64; mk(vm, "Ljava/time/YearMonth;", &[("y", t.div_euclid(12)), ("m", t.rem_euclid(12) + 1)])? as u64 })),
        ("minusMonths", h!(vm, a, { let t = g(vm, a[0], "y") * 12 + g(vm, a[0], "m") - 1 - w(a, 1) as i64; mk(vm, "Ljava/time/YearMonth;", &[("y", t.div_euclid(12)), ("m", t.rem_euclid(12) + 1)])? as u64 })),
    ]);
    for c in ["Ljava/time/Month;", "Ljava/time/DayOfWeek;"] {
        vm.reg(c, &[
            ("getValue", h!(vm, a, vm.xget(a[0], "ordinal") + 1)),
            ("of", h!(vm, a, { let c = vm.class_name_of(a[0]); let _ = c; 0 })),
            ("getDisplayName", h!(vm, a, {
                let n = vm.st(vm.xget(a[0], "name") as Ref);
                let short = g(vm, a[1], "ordinal") >= 2;
                let mut s = n[..1].to_string();
                s.push_str(&n[1..].to_lowercase());
                if short { s.truncate(3); }
                vm.str(&s)? as u64
            })),
            ("plus", h!(vm, a, { let c = vm.class_name_of(a[0]); let (list, n): (&[&str], i64) = if c == "Ljava/time/Month;" { (&MONTHS, 12) } else { (&DAYS, 7) }; let i = (g(vm, a[0], "ordinal") + w(a, 1) as i64).rem_euclid(n) as usize; enum_of(vm, &c, list[i])? })),
            ("length", h!(vm, a, month_len(if a[1] != 0 { 2000 } else { 2001 }, g(vm, a[0], "ordinal") as u32 + 1) as u64)),
            ("maxLength", h!(vm, a, month_len(2000, g(vm, a[0], "ordinal") as u32 + 1) as u64)),
        ]);
    }
    vm.reg("Ljava/time/Month;", &[("of", h!(vm, a, { let m = (a[0] as u32).clamp(1, 12); month_obj(vm, m)? }))]);
    vm.reg("Ljava/time/DayOfWeek;", &[("of", h!(vm, a, { let i = (a[0] as usize).clamp(1, 7) - 1; enum_of(vm, "Ljava/time/DayOfWeek;", DAYS[i])? }))]);
    vm.reg("Ljava/time/temporal/ChronoUnit;", &[
        ("between", h!(vm, a, { let u = g(vm, a[0], "u"); unit_between(vm, u, a[1], a[2]) as u64 })),
        ("getDuration", h!(vm, a, { let u = g(vm, a[0], "u") as usize; let ns = match u { 9 => 2_629_746_000_000_000i128, 10 => 31_556_952_000_000_000, _ => UNIT_NS[u] as i128 }; duration(vm, ns)? })),
    ]);
    vm.reg("Ljava/time/format/DateTimeFormatter;", &[
        ("ofPattern", h!(vm, a, { let p = sarg(vm, a[0])?.to_string(); formatter(vm, &p)? })),
        ("ofLocalizedDate", h!(vm, a, { let s = g(vm, a[0], "ordinal"); formatter(vm, &style_pattern(Some(s), None))? })),
        ("ofLocalizedTime", h!(vm, a, { let s = g(vm, a[0], "ordinal"); formatter(vm, &style_pattern(None, Some(s)))? })),
        ("ofLocalizedDateTime(Ljava/time/format/FormatStyle;)", h!(vm, a, { let s = g(vm, a[0], "ordinal"); formatter(vm, &style_pattern(Some(s), Some(s)))? })),
        ("ofLocalizedDateTime(Ljava/time/format/FormatStyle;Ljava/time/format/FormatStyle;)", h!(vm, a, { let (d, t) = (g(vm, a[0], "ordinal"), g(vm, a[1], "ordinal")); formatter(vm, &style_pattern(Some(d), Some(t)))? })),
        ("withLocale", h!(vm, a, a[0] as u64)),
        ("withZone", h!(vm, a, a[0] as u64)),
        ("format", h!(vm, a, fmt_with(vm, a[0], a[1])?)),
        ("toString", h!(vm, a, vm.xget(a[0], "p"))),
    ]);
}
fn nanos_now() -> i128 {
    let (s, n) = now_ns();
    s as i128 * 1_000_000_000 + n as i128
}
fn shift(vm: &mut Vm, a: &[u32], unit: i64) -> VR<u64> {
    let c = vm.class_name_of(a[0]);
    let t = nanos(vm, a[0]) + w(a, 1) as i64 as i128 * unit as i128;
    ldt(vm, &c, t)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn civil_roundtrip() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2000, 3, 1), 11017);
        assert_eq!(civil_from_days(-1), (1969, 12, 31));
        for d in (-800_000..800_000).step_by(997) {
            let (y, m, dd) = civil_from_days(d);
            assert_eq!(days_from_civil(y, m, dd), d);
        }
        assert_eq!(plus_months(days_from_civil(2024, 1, 31), 1), days_from_civil(2024, 2, 29));
    }
    #[test]
    fn patterns() {
        let d = days_from_civil(2026, 12, 22);
        let dow = ((d + 3).rem_euclid(7)) as usize;
        let t = 15 * 3_600_000_000_000 + 4 * 60_000_000_000 + 5_000_000_000;
        assert_eq!(format_pattern("EEE, MMM d yyyy 'at' hh:mm:ss a", 2026, 12, 22, t, dow), "Tue, Dec 22 2026 at 03:04:05 PM");
        assert_eq!(format_pattern("dd/MM/yy HH:mm", 2026, 12, 22, t, dow), "22/12/26 15:04");
        assert_eq!(parse_time("07:30:15.5"), Some(7 * 3_600_000_000_000 + 30 * 60_000_000_000 + 15_500_000_000));
        assert_eq!(parse_date("2026-02-30"), None);
    }
}
