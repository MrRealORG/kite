//! A small in-memory SQL engine behind SQLiteDatabase, SQLiteOpenHelper,
//! Cursor and ContentValues. Supports CREATE/DROP TABLE, INSERT, SELECT
//! (WHERE, ORDER BY, LIMIT, COUNT/MAX/MIN/SUM), UPDATE and DELETE.
use super::droid::*;
use super::jlib::*;
use super::vm::{Arr, Native, Ref, Vm, VR};
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, PartialOrd)]
pub enum Sv {
    Null,
    I(i64),
    F(f64),
    S(String),
}
impl Sv {
    fn text(&self) -> String {
        match self {
            Sv::Null => String::new(),
            Sv::I(i) => i.to_string(),
            Sv::F(f) => f.to_string(),
            Sv::S(s) => s.clone(),
        }
    }
    fn num(&self) -> f64 {
        match self {
            Sv::I(i) => *i as f64,
            Sv::F(f) => *f,
            Sv::S(s) => s.trim().parse().unwrap_or(0.),
            Sv::Null => 0.,
        }
    }
    fn truthy(&self) -> bool {
        match self {
            Sv::Null => false,
            Sv::S(s) => s.trim().parse::<f64>().is_ok_and(|x| x != 0.),
            _ => self.num() != 0.,
        }
    }
    fn json(&self) -> Value {
        match self {
            Sv::Null => Value::Null,
            Sv::I(i) => json!({"i": i.to_string()}),
            Sv::F(f) => json!(f),
            Sv::S(s) => json!(s),
        }
    }
    fn from_json(v: &Value) -> Sv {
        match v {
            Value::Null => Sv::Null,
            Value::Number(n) => Sv::F(n.as_f64().unwrap_or(0.)),
            Value::String(s) => Sv::S(s.clone()),
            Value::Object(o) => Sv::I(o.get("i").and_then(|x| x.as_str()).and_then(|s| s.parse().ok()).unwrap_or(0)),
            _ => Sv::Null,
        }
    }
}
fn cmp(a: &Sv, b: &Sv) -> std::cmp::Ordering {
    use std::cmp::Ordering::*;
    match (a, b) {
        (Sv::Null, Sv::Null) => Equal,
        (Sv::Null, _) => Less,
        (_, Sv::Null) => Greater,
        (Sv::S(x), Sv::S(y)) => x.cmp(y),
        (Sv::S(_), _) => Greater,
        (_, Sv::S(_)) => Less,
        _ => a.num().partial_cmp(&b.num()).unwrap_or(Equal),
    }
}
#[derive(Clone, Default)]
pub struct Table {
    pub cols: Vec<String>,
    pub key: Option<usize>,
    pub rows: Vec<Vec<Sv>>,
    pub next: i64,
}
#[derive(Clone, Default)]
pub struct Db {
    pub tables: BTreeMap<String, Table>,
    pub version: i32,
}
impl Db {
    pub fn dump(&self) -> Value {
        let t: serde_json::Map<String, Value> = self
            .tables
            .iter()
            .map(|(k, t)| (k.clone(), json!({"c": t.cols, "k": t.key, "n": t.next, "r": t.rows.iter().map(|r| r.iter().map(Sv::json).collect::<Vec<_>>()).collect::<Vec<_>>()})))
            .collect();
        json!({"v": self.version, "t": t})
    }
    pub fn load(v: &Value) -> Option<Db> {
        let mut db = Db { version: v.get("v")?.as_i64()? as i32, ..Default::default() };
        for (k, t) in v.get("t")?.as_object()? {
            let cols: Vec<String> = t.get("c")?.as_array()?.iter().filter_map(|x| x.as_str().map(String::from)).collect();
            let rows = t.get("r")?.as_array()?.iter().map(|r| r.as_array().map(|r| r.iter().map(Sv::from_json).collect()).unwrap_or_default()).collect();
            db.tables.insert(k.clone(), Table { cols, key: t.get("k").and_then(|x| x.as_u64()).map(|x| x as usize), rows, next: t.get("n").and_then(|x| x.as_i64()).unwrap_or(1) });
        }
        Some(db)
    }
}

// ---------- tokenizer and parser ----------
#[derive(Clone, Debug, PartialEq)]
enum Tok {
    W(String),
    S(String),
    N(f64, bool),
    P(String),
    Q,
}
fn lex(s: &str) -> Result<Vec<Tok>, String> {
    let c: Vec<char> = s.chars().collect();
    let mut i = 0;
    let mut out = vec![];
    while i < c.len() {
        let ch = c[i];
        if ch.is_whitespace() {
            i += 1;
        } else if ch == '\'' || ch == '"' && false {
            let mut t = String::new();
            i += 1;
            while i < c.len() {
                if c[i] == '\'' {
                    if c.get(i + 1) == Some(&'\'') {
                        t.push('\'');
                        i += 2;
                        continue;
                    }
                    break;
                }
                t.push(c[i]);
                i += 1
            }
            i += 1;
            out.push(Tok::S(t));
        } else if ch == '"' || ch == '`' || ch == '[' {
            let end = if ch == '[' { ']' } else { ch };
            let mut t = String::new();
            i += 1;
            while i < c.len() && c[i] != end {
                t.push(c[i]);
                i += 1
            }
            i += 1;
            out.push(Tok::W(t));
        } else if ch.is_ascii_digit() || (ch == '.' && c.get(i + 1).is_some_and(|x| x.is_ascii_digit())) {
            let mut t = String::new();
            while i < c.len() && (c[i].is_ascii_alphanumeric() || c[i] == '.') {
                t.push(c[i]);
                i += 1
            }
            let int = !t.contains('.') && !t.contains('e');
            out.push(Tok::N(t.parse().map_err(|_| format!("bad number {t}"))?, int));
        } else if ch.is_alphanumeric() || ch == '_' {
            let mut t = String::new();
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_' || c[i] == '.') {
                t.push(c[i]);
                i += 1
            }
            out.push(Tok::W(t));
        } else if ch == '?' {
            out.push(Tok::Q);
            i += 1
        } else {
            let two: String = c[i..(i + 2).min(c.len())].iter().collect();
            if ["<=", ">=", "!=", "<>", "==", "||"].contains(&two.as_str()) {
                out.push(Tok::P(two));
                i += 2
            } else {
                out.push(Tok::P(ch.to_string()));
                i += 1
            }
        }
    }
    Ok(out)
}
#[derive(Clone, Debug)]
enum Ex {
    Col(String),
    Lit(Sv),
    Arg(usize),
    Bin(String, Box<Ex>, Box<Ex>),
    Not(Box<Ex>),
    IsNull(Box<Ex>, bool),
    In(Box<Ex>, Vec<Ex>),
    Fun(String, Vec<Ex>),
    Star,
}
struct P {
    t: Vec<Tok>,
    i: usize,
    args: usize,
}
impl P {
    fn peek(&self) -> Option<&Tok> {
        self.t.get(self.i)
    }
    fn kw(&self, k: &str) -> bool {
        matches!(self.peek(), Some(Tok::W(w)) if w.eq_ignore_ascii_case(k))
    }
    fn eat(&mut self, k: &str) -> bool {
        if self.kw(k) || matches!(self.peek(), Some(Tok::P(p)) if p == k) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn need(&mut self, k: &str) -> Result<(), String> {
        if self.eat(k) {
            Ok(())
        } else {
            Err(format!("expected {k}"))
        }
    }
    fn word(&mut self) -> Result<String, String> {
        match self.t.get(self.i).cloned() {
            Some(Tok::W(w)) => {
                self.i += 1;
                Ok(w)
            }
            Some(Tok::S(s)) => {
                self.i += 1;
                Ok(s)
            }
            t => Err(format!("expected a name, found {t:?}")),
        }
    }
    fn expr(&mut self) -> Result<Ex, String> {
        let mut l = self.and()?;
        while self.eat("OR") {
            let r = self.and()?;
            l = Ex::Bin("OR".into(), Box::new(l), Box::new(r));
        }
        Ok(l)
    }
    fn and(&mut self) -> Result<Ex, String> {
        let mut l = self.not()?;
        while self.eat("AND") {
            let r = self.not()?;
            l = Ex::Bin("AND".into(), Box::new(l), Box::new(r));
        }
        Ok(l)
    }
    fn not(&mut self) -> Result<Ex, String> {
        if self.eat("NOT") {
            return Ok(Ex::Not(Box::new(self.not()?)));
        }
        self.cmp()
    }
    fn cmp(&mut self) -> Result<Ex, String> {
        let l = self.add()?;
        if self.eat("IS") {
            let neg = self.eat("NOT");
            self.need("NULL")?;
            return Ok(Ex::IsNull(Box::new(l), neg));
        }
        let neg = self.eat("NOT");
        if self.eat("IN") {
            self.need("(")?;
            let mut v = vec![];
            loop {
                v.push(self.add()?);
                if !self.eat(",") {
                    break;
                }
            }
            self.need(")")?;
            let e = Ex::In(Box::new(l), v);
            return Ok(if neg { Ex::Not(Box::new(e)) } else { e });
        }
        if self.eat("LIKE") {
            let r = self.add()?;
            let e = Ex::Bin("LIKE".into(), Box::new(l), Box::new(r));
            return Ok(if neg { Ex::Not(Box::new(e)) } else { e });
        }
        if self.eat("BETWEEN") {
            let lo = self.add()?;
            self.need("AND")?;
            let hi = self.add()?;
            let e = Ex::Bin("AND".into(), Box::new(Ex::Bin(">=".into(), Box::new(l.clone()), Box::new(lo))), Box::new(Ex::Bin("<=".into(), Box::new(l), Box::new(hi))));
            return Ok(if neg { Ex::Not(Box::new(e)) } else { e });
        }
        for op in ["=", "==", "!=", "<>", "<=", ">=", "<", ">"] {
            if matches!(self.peek(), Some(Tok::P(p)) if p == op) {
                self.i += 1;
                let r = self.add()?;
                return Ok(Ex::Bin(op.into(), Box::new(l), Box::new(r)));
            }
        }
        Ok(l)
    }
    fn add(&mut self) -> Result<Ex, String> {
        let mut l = self.mul()?;
        loop {
            let op = match self.peek() {
                Some(Tok::P(p)) if p == "+" || p == "-" || p == "||" => p.clone(),
                _ => break,
            };
            self.i += 1;
            let r = self.mul()?;
            l = Ex::Bin(op, Box::new(l), Box::new(r));
        }
        Ok(l)
    }
    fn mul(&mut self) -> Result<Ex, String> {
        let mut l = self.atom()?;
        loop {
            let op = match self.peek() {
                Some(Tok::P(p)) if p == "*" || p == "/" || p == "%" => p.clone(),
                _ => break,
            };
            self.i += 1;
            let r = self.atom()?;
            l = Ex::Bin(op, Box::new(l), Box::new(r));
        }
        Ok(l)
    }
    fn atom(&mut self) -> Result<Ex, String> {
        match self.t.get(self.i).cloned() {
            Some(Tok::Q) => {
                self.i += 1;
                self.args += 1;
                Ok(Ex::Arg(self.args - 1))
            }
            Some(Tok::S(s)) => {
                self.i += 1;
                Ok(Ex::Lit(Sv::S(s)))
            }
            Some(Tok::N(n, int)) => {
                self.i += 1;
                Ok(Ex::Lit(if int { Sv::I(n as i64) } else { Sv::F(n) }))
            }
            Some(Tok::P(p)) if p == "(" => {
                self.i += 1;
                let e = self.expr()?;
                self.need(")")?;
                Ok(e)
            }
            Some(Tok::P(p)) if p == "-" => {
                self.i += 1;
                let e = self.atom()?;
                Ok(Ex::Bin("-".into(), Box::new(Ex::Lit(Sv::I(0))), Box::new(e)))
            }
            Some(Tok::P(p)) if p == "*" => {
                self.i += 1;
                Ok(Ex::Star)
            }
            Some(Tok::W(w)) => {
                self.i += 1;
                if w.eq_ignore_ascii_case("NULL") {
                    return Ok(Ex::Lit(Sv::Null));
                }
                if matches!(self.peek(), Some(Tok::P(p)) if p == "(") {
                    self.i += 1;
                    let mut args = vec![];
                    self.eat("DISTINCT");
                    if !self.eat(")") {
                        loop {
                            args.push(self.expr()?);
                            if !self.eat(",") {
                                break;
                            }
                        }
                        self.need(")")?;
                    }
                    return Ok(Ex::Fun(w.to_uppercase(), args));
                }
                let name = w.rsplit('.').next().unwrap_or(&w).to_string();
                Ok(Ex::Col(name))
            }
            t => Err(format!("unexpected {t:?}")),
        }
    }
}
fn like(s: &str, p: &str) -> bool {
    let s: Vec<char> = s.to_lowercase().chars().collect();
    let p: Vec<char> = p.to_lowercase().chars().collect();
    fn go(s: &[char], p: &[char]) -> bool {
        match p.first() {
            None => s.is_empty(),
            Some('%') => (0..=s.len()).any(|i| go(&s[i..], &p[1..])),
            Some('_') => !s.is_empty() && go(&s[1..], &p[1..]),
            Some(c) => s.first() == Some(c) && go(&s[1..], &p[1..]),
        }
    }
    go(&s, &p)
}
fn eval(e: &Ex, cols: &[String], row: &[Sv], args: &[Sv]) -> Sv {
    match e {
        Ex::Col(c) => cols.iter().position(|x| x.eq_ignore_ascii_case(c)).map(|i| row[i].clone()).unwrap_or(if c.eq_ignore_ascii_case("rowid") || c == "_id" { row.first().cloned().unwrap_or(Sv::Null) } else { Sv::S(c.clone()) }),
        Ex::Lit(v) => v.clone(),
        Ex::Arg(i) => args.get(*i).cloned().unwrap_or(Sv::Null),
        Ex::Star => Sv::Null,
        Ex::Not(x) => Sv::I(!eval(x, cols, row, args).truthy() as i64),
        Ex::IsNull(x, neg) => Sv::I(((eval(x, cols, row, args) == Sv::Null) != *neg) as i64),
        Ex::In(x, list) => {
            let v = eval(x, cols, row, args);
            Sv::I(list.iter().any(|y| cmp(&v, &eval(y, cols, row, args)).is_eq() || v.text() == eval(y, cols, row, args).text()) as i64)
        }
        Ex::Fun(f, a) => {
            let v: Vec<Sv> = a.iter().map(|x| eval(x, cols, row, args)).collect();
            match f.as_str() {
                "LOWER" => Sv::S(v.first().map(|x| x.text().to_lowercase()).unwrap_or_default()),
                "UPPER" => Sv::S(v.first().map(|x| x.text().to_uppercase()).unwrap_or_default()),
                "LENGTH" => Sv::I(v.first().map(|x| x.text().chars().count() as i64).unwrap_or(0)),
                "ABS" => Sv::F(v.first().map(|x| x.num().abs()).unwrap_or(0.)),
                "IFNULL" | "COALESCE" => v.into_iter().find(|x| *x != Sv::Null).unwrap_or(Sv::Null),
                "TRIM" => Sv::S(v.first().map(|x| x.text().trim().to_string()).unwrap_or_default()),
                _ => v.into_iter().next().unwrap_or(Sv::Null),
            }
        }
        Ex::Bin(op, l, r) => {
            let (a, b) = (eval(l, cols, row, args), eval(r, cols, row, args));
            let eqv = |a: &Sv, b: &Sv| {
                if matches!((a, b), (Sv::S(_), Sv::I(_) | Sv::F(_)) | (Sv::I(_) | Sv::F(_), Sv::S(_))) {
                    a.text() == b.text() || (a.num() == b.num() && a.text().parse::<f64>().is_ok() && b.text().parse::<f64>().is_ok())
                } else {
                    cmp(a, b).is_eq()
                }
            };
            match op.as_str() {
                "AND" => Sv::I((a.truthy() && b.truthy()) as i64),
                "OR" => Sv::I((a.truthy() || b.truthy()) as i64),
                "=" | "==" => Sv::I((a != Sv::Null && eqv(&a, &b)) as i64),
                "!=" | "<>" => Sv::I((!eqv(&a, &b)) as i64),
                "<" => Sv::I(cmp(&a, &b).is_lt() as i64),
                ">" => Sv::I(cmp(&a, &b).is_gt() as i64),
                "<=" => Sv::I(cmp(&a, &b).is_le() as i64),
                ">=" => Sv::I(cmp(&a, &b).is_ge() as i64),
                "LIKE" => Sv::I(like(&a.text(), &b.text()) as i64),
                "||" => Sv::S(a.text() + &b.text()),
                "+" | "-" | "*" | "/" | "%" => match (&a, &b) {
                    (Sv::I(x), Sv::I(y)) => match op.as_str() {
                        "+" => Sv::I(x.wrapping_add(*y)),
                        "-" => Sv::I(x.wrapping_sub(*y)),
                        "*" => Sv::I(x.wrapping_mul(*y)),
                        "/" if *y != 0 => Sv::I(x / y),
                        "%" if *y != 0 => Sv::I(x % y),
                        _ => Sv::Null,
                    },
                    _ => {
                        let (x, y) = (a.num(), b.num());
                        Sv::F(match op.as_str() {
                            "+" => x + y,
                            "-" => x - y,
                            "*" => x * y,
                            "/" => x / y,
                            _ => x % y,
                        })
                    }
                },
                _ => Sv::Null,
            }
        }
    }
}
pub struct ResultSet {
    pub cols: Vec<String>,
    pub rows: Vec<Vec<Sv>>,
}
fn select(db: &Db, p: &mut P, args: &[Sv]) -> Result<ResultSet, String> {
    let distinct = p.eat("DISTINCT");
    let mut proj: Vec<(Ex, String)> = vec![];
    loop {
        let start = p.i;
        let e = p.expr()?;
        let mut name = match &e {
            Ex::Col(c) => c.clone(),
            Ex::Star => "*".into(),
            _ => p.t[start..p.i].iter().map(|t| match t { Tok::W(w) => w.clone(), Tok::P(x) => x.clone(), Tok::N(n, _) => n.to_string(), Tok::S(s) => format!("'{s}'"), Tok::Q => "?".into() }).collect::<Vec<_>>().join(""),
        };
        if p.eat("AS") || matches!(p.peek(), Some(Tok::W(w)) if !["FROM", "WHERE", "ORDER", "LIMIT", "GROUP"].iter().any(|k| w.eq_ignore_ascii_case(k))) {
            name = p.word()?;
        }
        proj.push((e, name));
        if !p.eat(",") {
            break;
        }
    }
    let (cols, rows) = if p.eat("FROM") {
        let t = p.word()?;
        if t.eq_ignore_ascii_case("sqlite_master") || t.eq_ignore_ascii_case("sqlite_schema") {
            // Schema view: one row per table; the original CREATE text is not kept.
            let cols = ["type", "name", "tbl_name", "rootpage", "sql"].map(String::from).to_vec();
            let rows = db.tables.keys().enumerate().map(|(i, n)| vec![Sv::S("table".into()), Sv::S(n.clone()), Sv::S(n.clone()), Sv::I(i as i64 + 2), Sv::Null]).collect();
            (cols, rows)
        } else {
            let tab = db.tables.get(&t.to_lowercase()).ok_or_else(|| format!("no such table: {t}"))?;
            (tab.cols.clone(), tab.rows.clone())
        }
    } else {
        (vec![], vec![vec![]])
    };
    let mut rows: Vec<Vec<Sv>> = if p.eat("WHERE") {
        let w = p.expr()?;
        rows.into_iter().filter(|r| eval(&w, &cols, r, args).truthy()).collect()
    } else {
        rows
    };
    if p.eat("GROUP") {
        p.need("BY")?;
        p.expr()?;
    }
    let mut order: Vec<(Ex, bool)> = vec![];
    if p.eat("ORDER") {
        p.need("BY")?;
        loop {
            let e = p.expr()?;
            p.eat("COLLATE").then(|| p.word());
            let desc = if p.eat("DESC") { true } else { p.eat("ASC"); false };
            order.push((e, desc));
            if !p.eat(",") {
                break;
            }
        }
    }
    let mut limit = usize::MAX;
    let mut offset = 0;
    if p.eat("LIMIT") {
        limit = eval(&p.expr()?, &[], &[], args).num() as usize;
        if p.eat("OFFSET") || p.eat(",") {
            offset = eval(&p.expr()?, &[], &[], args).num() as usize;
        }
    }
    if !order.is_empty() {
        // allow ordering by projected aliases too
        rows.sort_by(|a, b| {
            for (e, desc) in &order {
                let resolve = |r: &Vec<Sv>| {
                    if let Ex::Col(c) = e {
                        if !cols.iter().any(|x| x.eq_ignore_ascii_case(c)) {
                            if let Some((pe, _)) = proj.iter().find(|(_, n)| n.eq_ignore_ascii_case(c)) {
                                return eval(pe, &cols, r, args);
                            }
                        }
                    }
                    eval(e, &cols, r, args)
                };
                let o = cmp(&resolve(a), &resolve(b));
                let o = if *desc { o.reverse() } else { o };
                if !o.is_eq() {
                    return o;
                }
            }
            std::cmp::Ordering::Equal
        });
    }
    let aggregate = proj.iter().any(|(e, _)| matches!(e, Ex::Fun(f, _) if ["COUNT", "MAX", "MIN", "SUM", "AVG", "TOTAL"].contains(&f.as_str())));
    let mut out_cols = vec![];
    for (e, n) in &proj {
        if matches!(e, Ex::Star) {
            out_cols.extend(cols.iter().cloned())
        } else {
            out_cols.push(n.clone())
        }
    }
    let mut out = vec![];
    if aggregate {
        let mut r = vec![];
        for (e, _) in &proj {
            r.push(match e {
                Ex::Fun(f, a) => {
                    let vals: Vec<Sv> = rows.iter().map(|row| a.first().map(|x| if matches!(x, Ex::Star) { Sv::I(1) } else { eval(x, &cols, row, args) }).unwrap_or(Sv::I(1))).filter(|v| *v != Sv::Null).collect();
                    match f.as_str() {
                        "COUNT" => Sv::I(vals.len() as i64),
                        "SUM" | "TOTAL" => {
                            if vals.iter().all(|v| matches!(v, Sv::I(_))) && f == "SUM" {
                                if vals.is_empty() { Sv::Null } else { Sv::I(vals.iter().map(|v| v.num() as i64).sum()) }
                            } else {
                                Sv::F(vals.iter().map(Sv::num).sum())
                            }
                        }
                        "AVG" => if vals.is_empty() { Sv::Null } else { Sv::F(vals.iter().map(Sv::num).sum::<f64>() / vals.len() as f64) },
                        "MAX" => vals.into_iter().max_by(cmp).unwrap_or(Sv::Null),
                        _ => vals.into_iter().min_by(cmp).unwrap_or(Sv::Null),
                    }
                }
                other => rows.first().map(|row| eval(other, &cols, row, args)).unwrap_or(Sv::Null),
            });
        }
        out.push(r);
    } else {
        for row in rows.iter().skip(offset).take(limit) {
            let mut r = vec![];
            for (e, _) in &proj {
                if matches!(e, Ex::Star) {
                    r.extend(row.iter().cloned())
                } else {
                    r.push(eval(e, &cols, row, args))
                }
            }
            if distinct && out.contains(&r) {
                continue;
            }
            out.push(r);
        }
    }
    Ok(ResultSet { cols: out_cols, rows: out })
}
/// Execute one statement. Returns a result set for queries, and (changes, last row id) otherwise.
pub fn exec(db: &mut Db, sql: &str, args: &[Sv]) -> Result<(Option<ResultSet>, usize, i64), String> {
    let mut p = P { t: lex(sql)?, i: 0, args: 0 };
    if p.eat("SELECT") {
        return Ok((Some(select(db, &mut p, args)?), 0, 0));
    }
    if p.eat("PRAGMA") || p.eat("BEGIN") || p.eat("COMMIT") || p.eat("END") || p.eat("ROLLBACK") || p.eat("ANALYZE") || p.eat("VACUUM") {
        return Ok((None, 0, 0));
    }
    if p.eat("CREATE") {
        if p.eat("INDEX") || p.eat("UNIQUE") || p.eat("TRIGGER") || p.eat("VIEW") {
            return Ok((None, 0, 0));
        }
        p.eat("TEMP");
        p.eat("TEMPORARY");
        p.need("TABLE")?;
        let ine = if p.eat("IF") {
            p.need("NOT")?;
            p.need("EXISTS")?;
            true
        } else {
            false
        };
        let name = p.word()?.to_lowercase();
        if db.tables.contains_key(&name) {
            return if ine { Ok((None, 0, 0)) } else { Err(format!("table {name} already exists")) };
        }
        p.need("(")?;
        let mut t = Table { next: 1, ..Default::default() };
        let mut depth = 0;
        let mut expect_col = true;
        while p.i < p.t.len() {
            match p.peek().cloned() {
                Some(Tok::P(x)) if x == "(" => {
                    depth += 1;
                    p.i += 1
                }
                Some(Tok::P(x)) if x == ")" => {
                    if depth == 0 {
                        break;
                    }
                    depth -= 1;
                    p.i += 1
                }
                Some(Tok::P(x)) if x == "," && depth == 0 => {
                    expect_col = true;
                    p.i += 1
                }
                Some(Tok::W(w)) if expect_col && depth == 0 => {
                    p.i += 1;
                    expect_col = false;
                    if ["PRIMARY", "UNIQUE", "FOREIGN", "CHECK", "CONSTRAINT"].iter().any(|k| w.eq_ignore_ascii_case(k)) {
                        continue;
                    }
                    t.cols.push(w.clone());
                }
                Some(Tok::W(w)) if w.eq_ignore_ascii_case("PRIMARY") && depth == 0 => {
                    p.i += 1;
                    if t.key.is_none() {
                        t.key = Some(t.cols.len().saturating_sub(1))
                    }
                }
                _ => p.i += 1,
            }
        }
        db.tables.insert(name, t);
        return Ok((None, 0, 0));
    }
    if p.eat("DROP") {
        if p.eat("INDEX") || p.eat("TRIGGER") || p.eat("VIEW") {
            return Ok((None, 0, 0));
        }
        p.need("TABLE")?;
        if p.eat("IF") {
            p.need("EXISTS")?;
        }
        let name = p.word()?.to_lowercase();
        db.tables.remove(&name);
        return Ok((None, 0, 0));
    }
    if p.eat("ALTER") {
        p.need("TABLE")?;
        let name = p.word()?.to_lowercase();
        if p.eat("ADD") {
            p.eat("COLUMN");
            let c = p.word()?;
            if let Some(t) = db.tables.get_mut(&name) {
                t.cols.push(c);
                for r in &mut t.rows {
                    r.push(Sv::Null)
                }
            }
        }
        return Ok((None, 0, 0));
    }
    if p.eat("INSERT") || p.eat("REPLACE") {
        let replace = p.eat("OR") && (p.eat("REPLACE") || { p.eat("IGNORE"); false });
        p.need("INTO")?;
        let name = p.word()?.to_lowercase();
        let mut names = vec![];
        if p.eat("(") {
            loop {
                names.push(p.word()?);
                if !p.eat(",") {
                    break;
                }
            }
            p.need(")")?;
        }
        p.need("VALUES")?;
        let mut last = 0;
        let mut n = 0;
        loop {
            p.need("(")?;
            let mut vals = vec![];
            loop {
                vals.push(eval(&p.expr()?, &[], &[], args));
                if !p.eat(",") {
                    break;
                }
            }
            p.need(")")?;
            let t = db.tables.get_mut(&name).ok_or_else(|| format!("no such table: {name}"))?;
            let names = if names.is_empty() { t.cols.clone() } else { names.clone() };
            let mut row = vec![Sv::Null; t.cols.len()];
            for (k, v) in names.iter().zip(vals) {
                if let Some(i) = t.cols.iter().position(|c| c.eq_ignore_ascii_case(k)) {
                    row[i] = v
                }
            }
            last = insert_row(t, row, replace);
            n += 1;
            if !p.eat(",") {
                break;
            }
        }
        return Ok((None, n, last));
    }
    if p.eat("UPDATE") {
        p.eat("OR");
        p.eat("REPLACE");
        p.eat("IGNORE");
        let name = p.word()?.to_lowercase();
        p.need("SET")?;
        let mut sets = vec![];
        loop {
            let c = p.word()?;
            p.need("=")?;
            sets.push((c, p.expr()?));
            if !p.eat(",") {
                break;
            }
        }
        let w = if p.eat("WHERE") { Some(p.expr()?) } else { None };
        let t = db.tables.get_mut(&name).ok_or_else(|| format!("no such table: {name}"))?;
        let cols = t.cols.clone();
        let mut n = 0;
        for r in &mut t.rows {
            if w.as_ref().is_none_or(|w| eval(w, &cols, r, args).truthy()) {
                let new: Vec<(usize, Sv)> = sets.iter().filter_map(|(c, e)| cols.iter().position(|x| x.eq_ignore_ascii_case(c)).map(|i| (i, eval(e, &cols, r, args)))).collect();
                for (i, v) in new {
                    r[i] = v
                }
                n += 1
            }
        }
        return Ok((None, n, 0));
    }
    if p.eat("DELETE") {
        p.need("FROM")?;
        let name = p.word()?.to_lowercase();
        let w = if p.eat("WHERE") { Some(p.expr()?) } else { None };
        let t = db.tables.get_mut(&name).ok_or_else(|| format!("no such table: {name}"))?;
        let cols = t.cols.clone();
        let before = t.rows.len();
        t.rows.retain(|r| !w.as_ref().is_none_or(|w| eval(w, &cols, r, args).truthy()));
        return Ok((None, before - t.rows.len(), 0));
    }
    Err(format!("Unsupported SQL: {}", sql.chars().take(60).collect::<String>()))
}
fn insert_row(t: &mut Table, mut row: Vec<Sv>, replace: bool) -> i64 {
    let key = t.key.unwrap_or(usize::MAX);
    let id = if key < row.len() {
        if row[key] == Sv::Null {
            row[key] = Sv::I(t.next);
        }
        let id = row[key].num() as i64;
        if replace {
            let k = row[key].clone();
            t.rows.retain(|r| r[key] != k);
        }
        id
    } else {
        t.next
    };
    t.next = t.next.max(id + 1);
    if t.rows.len() < 200_000 {
        t.rows.push(row);
    }
    id
}

// ---------- Android API ----------
pub struct Cursor {
    pub rs: ResultSet,
    pub pos: i64,
}
crate::host_data!(Cursor);
fn db_name(vm: &mut Vm, db: Ref) -> String {
    vm.st(vm.xget(db, "name") as Ref)
}
pub fn open_db(vm: &mut Vm, name: &str) -> VR<Ref> {
    st(vm).dbs.entry(name.to_string()).or_default();
    let r = vm.alloc("Landroid/database/sqlite/SQLiteDatabase;")?;
    let s = vm.str(name)?;
    vm.xset(r, "name", s as u64);
    Ok(r)
}
fn sql_args(vm: &mut Vm, arr: Ref) -> VR<Vec<Sv>> {
    if arr == 0 {
        return Ok(vec![]);
    }
    let v = match vm.arr(arr)? {
        Arr::Ref(v) => v.clone(),
        _ => vec![],
    };
    let mut out = vec![];
    for x in v {
        out.push(to_sv(vm, x)?)
    }
    Ok(out)
}
fn to_sv(vm: &mut Vm, x: Ref) -> VR<Sv> {
    if x == 0 {
        return Ok(Sv::Null);
    }
    if let Some(p) = prim(vm, x) {
        return Ok(match vm.class_name_of(x).as_str() {
            "Ljava/lang/Double;" => Sv::F(f64::from_bits(p)),
            "Ljava/lang/Float;" => Sv::F(f32::from_bits(p as u32) as f64),
            "Ljava/lang/Long;" => Sv::I(p as i64),
            "Ljava/lang/Boolean;" => Sv::I((p != 0) as i64),
            _ => Sv::I(p as u32 as i32 as i64),
        });
    }
    if vm.class_name_of(x) == "[B" {
        return Ok(Sv::S(String::from_utf8_lossy(&bytes_of(vm, x)?).to_string()));
    }
    Ok(Sv::S(tostring(vm, x)?))
}
fn run(vm: &mut Vm, db: Ref, sql: &str, args: Vec<Sv>) -> VR<(Option<ResultSet>, usize, i64)> {
    let name = db_name(vm, db);
    if std::env::var_os("KITE_SQL_TRACE").is_some() {
        eprintln!("sql[{name}]: {sql}");
    }
    let d = st(vm).dbs.entry(name).or_default();
    let r = exec(d, sql, &args);
    if std::env::var_os("KITE_SQL_TRACE").is_some() {
        eprintln!("  -> {:?}", r.as_ref().map(|x| x.0.as_ref().map(|rs| rs.rows.len())));
    }
    st(vm).prefs_dirty = true;
    r.map_err(|e| vm.throw("Landroid/database/sqlite/SQLiteException;", &e))
}
fn cursor(vm: &mut Vm, rs: ResultSet) -> VR<Ref> {
    vm.new_host("Landroid/database/sqlite/SQLiteCursor;", Box::new(Cursor { rs, pos: -1 }))
}
fn cv_pairs(vm: &mut Vm, cv: Ref) -> VR<Vec<(String, Sv)>> {
    if cv == 0 {
        return Ok(vec![]);
    }
    let items = map_items(vm, cv)?;
    let mut out = vec![];
    for (k, v) in items {
        out.push((vm.st(k), to_sv(vm, v)?));
    }
    Ok(out)
}
fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('"', ""))
}
fn cur(vm: &mut Vm, c: Ref) -> VR<&mut Cursor> {
    if vm.host::<Cursor>(c).is_none() {
        return Err(vm.throw("Landroid/database/CursorIndexOutOfBoundsException;", "closed cursor"));
    }
    Ok(vm.host_mut::<Cursor>(c).unwrap())
}
fn cell(vm: &mut Vm, c: Ref, i: u32) -> VR<Sv> {
    let k = cur(vm, c)?;
    let pos = k.pos;
    if pos < 0 || pos as usize >= k.rs.rows.len() {
        let n = k.rs.rows.len();
        return Err(vm.throw("Landroid/database/CursorIndexOutOfBoundsException;", &format!("Index {pos} requested, with a size of {n}")));
    }
    Ok(k.rs.rows[pos as usize].get(i as usize).cloned().unwrap_or(Sv::Null))
}
pub fn register(vm: &mut Vm) {
    vm.reg("Landroid/database/sqlite/SQLiteOpenHelper;", &[
        ("<init>", h!(vm, a, { let name = if a.len() > 2 && a[2] != 0 { vm.st(a[2]) } else { ":memory:".into() }; let s = vm.str(&name)?; vm.xset(a[0], "name", s as u64); vm.xset(a[0], "version", *a.get(4).unwrap_or(&1) as u64); 0 })),
        ("getWritableDatabase", h!(vm, a, open_helper(vm, a[0])? as u64)),
        ("getReadableDatabase", h!(vm, a, open_helper(vm, a[0])? as u64)),
        ("close", h!(vm, a, 0)),
        ("getDatabaseName", h!(vm, a, vm.xget(a[0], "name"))),
        ("onOpen", h!(vm, a, 0)),
        ("onConfigure", h!(vm, a, 0)),
        ("onDowngrade", h!(vm, a, 0)),
        ("setWriteAheadLoggingEnabled", h!(vm, a, 0)),
    ]);
    vm.reg("Landroid/database/sqlite/SQLiteDatabase;", &[
        ("execSQL", h!(vm, a, { let s = sarg(vm, a[1])?; let args = if a.len() > 2 { sql_args(vm, a[2])? } else { vec![] }; for stmt in s.split(';').filter(|x| !x.trim().is_empty()) { run(vm, a[0], stmt, args.clone())?; } 0 })),
        ("rawQuery", h!(vm, a, { let s = sarg(vm, a[1])?; let args = sql_args(vm, a[2])?; let (rs, _, _) = run(vm, a[0], &s, args)?; cursor(vm, rs.unwrap_or(ResultSet { cols: vec![], rows: vec![] }))? as u64 })),
        ("insert", h!(vm, a, insert(vm, a, false)? as u64)),
        ("insertOrThrow", h!(vm, a, insert(vm, a, false)? as u64)),
        ("replace", h!(vm, a, insert(vm, a, true)? as u64)),
        ("insertWithOnConflict", h!(vm, a, insert(vm, a, a[4] == 5)? as u64)),
        ("update", h!(vm, a, {
            let t = sarg(vm, a[1])?; let pairs = cv_pairs(vm, a[2])?;
            if pairs.is_empty() { return Ok(0) }
            let sets: Vec<String> = pairs.iter().map(|(k, _)| format!("{} = ?", quote(k))).collect();
            let mut args: Vec<Sv> = pairs.into_iter().map(|x| x.1).collect();
            let w = if a[3] != 0 { format!(" WHERE {}", sarg(vm, a[3])?) } else { String::new() };
            args.extend(sql_args(vm, a[4])?);
            run(vm, a[0], &format!("UPDATE {} SET {}{w}", quote(&t), sets.join(", ")), args)?.1 as u64
        })),
        ("updateWithOnConflict", h!(vm, a, {
            let t = sarg(vm, a[1])?; let pairs = cv_pairs(vm, a[2])?;
            let sets: Vec<String> = pairs.iter().map(|(k, _)| format!("{} = ?", quote(k))).collect();
            let mut args: Vec<Sv> = pairs.into_iter().map(|x| x.1).collect();
            let w = if a[3] != 0 { format!(" WHERE {}", sarg(vm, a[3])?) } else { String::new() };
            args.extend(sql_args(vm, a[4])?);
            run(vm, a[0], &format!("UPDATE {} SET {}{w}", quote(&t), sets.join(", ")), args)?.1 as u64
        })),
        ("delete", h!(vm, a, { let t = sarg(vm, a[1])?; let w = if a[2] != 0 { format!(" WHERE {}", sarg(vm, a[2])?) } else { String::new() }; let args = sql_args(vm, a[3])?; run(vm, a[0], &format!("DELETE FROM {}{w}", quote(&t)), args)?.1 as u64 })),
        ("query", h!(vm, a, {
            let desc = vm.name(vm.cur.2).to_string();
            let o = if desc.starts_with("(Z") { 1 } else { 0 };
            let distinct = o == 1 && a[1] != 0;
            let t = sarg(vm, a[1 + o])?;
            let cols = if a[2 + o] != 0 { match vm.arr(a[2 + o])? { Arr::Ref(v) => v.clone(), _ => vec![] } } else { vec![] };
            let mut cs = vec![]; for c in cols { cs.push(vm.st(c)) }
            let projection = if cs.is_empty() { "*".to_string() } else { cs.join(", ") };
            let w = if a[3 + o] != 0 { format!(" WHERE {}", sarg(vm, a[3 + o])?) } else { String::new() };
            let args = sql_args(vm, a[4 + o])?;
            let order = if a.get(7 + o).copied().unwrap_or(0) != 0 { format!(" ORDER BY {}", sarg(vm, a[7 + o])?) } else { String::new() };
            let limit = if a.get(8 + o).copied().unwrap_or(0) != 0 { format!(" LIMIT {}", sarg(vm, a[8 + o])?) } else { String::new() };
            let sql = format!("SELECT {}{projection} FROM {}{w}{order}{limit}", if distinct { "DISTINCT " } else { "" }, quote(&t));
            let (rs, _, _) = run(vm, a[0], &sql, args)?;
            cursor(vm, rs.unwrap_or(ResultSet { cols: vec![], rows: vec![] }))? as u64
        })),
        ("beginTransaction", h!(vm, a, 0)),
        ("beginTransactionNonExclusive", h!(vm, a, 0)),
        ("setTransactionSuccessful", h!(vm, a, 0)),
        ("endTransaction", h!(vm, a, 0)),
        ("inTransaction", h!(vm, a, 0)),
        ("close", h!(vm, a, 0)),
        ("isOpen", h!(vm, a, 1)),
        ("isReadOnly", h!(vm, a, 0)),
        ("getVersion", h!(vm, a, { let n = db_name(vm, a[0]); st(vm).dbs.get(&n).map_or(0, |d| d.version as u64) })),
        ("setVersion", h!(vm, a, { let n = db_name(vm, a[0]); st(vm).dbs.entry(n).or_default().version = a[1] as i32; 0 })),
        ("compileStatement", h!(vm, a, { let r = vm.alloc("Landroid/database/sqlite/SQLiteStatement;")?; vm.xset(r, "db", a[0] as u64); vm.xset(r, "sql", a[1] as u64); r as u64 })),
        ("openOrCreateDatabase", h!(vm, a, { let n = tostring(vm, a[0])?; open_db(vm, &n)? as u64 })),
        ("openDatabase", h!(vm, a, { let n = tostring(vm, a[0])?; open_db(vm, &n)? as u64 })),
        ("getPath", h!(vm, a, vm.xget(a[0], "name"))),
        ("enableWriteAheadLogging", h!(vm, a, 1)),
        ("setForeignKeyConstraintsEnabled", h!(vm, a, 0)),
        ("setLocale", h!(vm, a, 0)),
        ("yieldIfContendedSafely", h!(vm, a, 0)),
    ]);
    vm.reg("Landroid/database/sqlite/SQLiteStatement;", &[
        ("bindString", h!(vm, a, { bind(vm, a[0], a[1], a[2])?; 0 })),
        ("bindLong", h!(vm, a, { let b = boxed(vm, "Ljava/lang/Long;", a[2] as u64 | ((a[3] as u64) << 32))?; bind(vm, a[0], a[1], b)?; 0 })),
        ("bindDouble", h!(vm, a, { let b = boxed(vm, "Ljava/lang/Double;", a[2] as u64 | ((a[3] as u64) << 32))?; bind(vm, a[0], a[1], b)?; 0 })),
        ("bindNull", h!(vm, a, { bind(vm, a[0], a[1], 0)?; 0 })),
        ("clearBindings", h!(vm, a, { vm.xset(a[0], "args", 0); 0 })),
        ("execute", h!(vm, a, { stmt_run(vm, a[0])?; 0 })),
        ("executeInsert", h!(vm, a, stmt_run(vm, a[0])?.2 as u64)),
        ("executeUpdateDelete", h!(vm, a, stmt_run(vm, a[0])?.1 as u64)),
        ("simpleQueryForLong", h!(vm, a, stmt_run(vm, a[0])?.0.and_then(|r| r.rows.first().and_then(|x| x.first().map(|v| v.num() as i64))).unwrap_or(0) as u64)),
        ("simpleQueryForString", h!(vm, a, { let s = stmt_run(vm, a[0])?.0.and_then(|r| r.rows.first().and_then(|x| x.first().map(Sv::text))); match s { Some(s) => vm.str(&s)? as u64, None => 0 } })),
        ("close", h!(vm, a, 0)),
    ]);
    for cls in ["Landroid/database/Cursor;", "Landroid/database/sqlite/SQLiteCursor;", "Landroid/database/AbstractCursor;"] {
        vm.reg(cls, &[
            ("getCount", h!(vm, a, cur(vm, a[0])?.rs.rows.len() as u64)),
            ("getPosition", h!(vm, a, cur(vm, a[0])?.pos as u32 as u64)),
            ("moveToFirst", h!(vm, a, { let c = cur(vm, a[0])?; c.pos = 0; (!c.rs.rows.is_empty()) as u64 })),
            ("moveToLast", h!(vm, a, { let c = cur(vm, a[0])?; c.pos = c.rs.rows.len() as i64 - 1; (!c.rs.rows.is_empty()) as u64 })),
            ("moveToNext", h!(vm, a, { let c = cur(vm, a[0])?; c.pos = (c.pos + 1).min(c.rs.rows.len() as i64); (c.pos < c.rs.rows.len() as i64) as u64 })),
            ("moveToPrevious", h!(vm, a, { let c = cur(vm, a[0])?; c.pos = (c.pos - 1).max(-1); (c.pos >= 0) as u64 })),
            ("moveToPosition", h!(vm, a, { let c = cur(vm, a[0])?; c.pos = (a[1] as i32 as i64).clamp(-1, c.rs.rows.len() as i64); (c.pos >= 0 && c.pos < c.rs.rows.len() as i64) as u64 })),
            ("move", h!(vm, a, { let c = cur(vm, a[0])?; c.pos = (c.pos + a[1] as i32 as i64).clamp(-1, c.rs.rows.len() as i64); (c.pos >= 0 && c.pos < c.rs.rows.len() as i64) as u64 })),
            ("isAfterLast", h!(vm, a, { let c = cur(vm, a[0])?; (c.pos >= c.rs.rows.len() as i64) as u64 })),
            ("isBeforeFirst", h!(vm, a, (cur(vm, a[0])?.pos < 0) as u64)),
            ("isFirst", h!(vm, a, (cur(vm, a[0])?.pos == 0) as u64)),
            ("isLast", h!(vm, a, { let c = cur(vm, a[0])?; (c.pos == c.rs.rows.len() as i64 - 1) as u64 })),
            ("getColumnCount", h!(vm, a, cur(vm, a[0])?.rs.cols.len() as u64)),
            ("getColumnIndex", h!(vm, a, { let n = sarg(vm, a[1])?; cur(vm, a[0])?.rs.cols.iter().position(|c| c.eq_ignore_ascii_case(&n)).map_or(u32::MAX as u64, |i| i as u64) })),
            ("getColumnIndexOrThrow", h!(vm, a, { let n = sarg(vm, a[1])?; match cur(vm, a[0])?.rs.cols.iter().position(|c| c.eq_ignore_ascii_case(&n)) { Some(i) => i as u64, None => return Err(vm.throw("Ljava/lang/IllegalArgumentException;", &format!("column '{n}' does not exist"))) } })),
            ("getColumnName", h!(vm, a, { let n = cur(vm, a[0])?.rs.cols.get(a[1] as usize).cloned().unwrap_or_default(); vm.str(&n)? as u64 })),
            ("getColumnNames", h!(vm, a, { let cols = cur(vm, a[0])?.rs.cols.clone(); let mut v = vec![]; for c in cols { v.push(vm.str(&c)?) } vm.ref_array("[Ljava/lang/String;", v)? as u64 })),
            ("getString", h!(vm, a, match cell(vm, a[0], a[1])? { Sv::Null => 0, v => vm.str(&v.text())? as u64 })),
            ("getInt", h!(vm, a, cell(vm, a[0], a[1])?.num() as i64 as i32 as u32 as u64)),
            ("getLong", h!(vm, a, cell(vm, a[0], a[1])?.num() as i64 as u64)),
            ("getShort", h!(vm, a, cell(vm, a[0], a[1])?.num() as i64 as i16 as i32 as u32 as u64)),
            ("getFloat", h!(vm, a, (cell(vm, a[0], a[1])?.num() as f32).to_bits() as u64)),
            ("getDouble", h!(vm, a, cell(vm, a[0], a[1])?.num().to_bits())),
            ("getBlob", h!(vm, a, { let t = cell(vm, a[0], a[1])?.text(); vm.byte_array(t.as_bytes())? as u64 })),
            ("getType", h!(vm, a, match cell(vm, a[0], a[1])? { Sv::Null => 0, Sv::I(_) => 1, Sv::F(_) => 2, Sv::S(_) => 3 })),
            ("isNull", h!(vm, a, (cell(vm, a[0], a[1])? == Sv::Null) as u64)),
            ("close", h!(vm, a, 0)),
            ("isClosed", h!(vm, a, 0)),
            ("requery", h!(vm, a, 1)),
            ("deactivate", h!(vm, a, 0)),
            ("registerContentObserver", h!(vm, a, 0)),
            ("registerDataSetObserver", h!(vm, a, 0)),
            ("setNotificationUri", h!(vm, a, 0)),
            ("getExtras", h!(vm, a, vm.alloc("Landroid/os/Bundle;")? as u64)),
        ]);
    }
    vm.reg("Landroid/content/ContentValues;", &[
        ("<init>", h!(vm, a, { jmap(vm, a[0])?; 0 })),
        ("put", h!(vm, a, {
            let desc = vm.name(vm.cur.2).to_string();
            let v = match desc.as_str() { "(Ljava/lang/String;I)V" => boxed(vm, "Ljava/lang/Integer;", a[2] as u64)?, "(Ljava/lang/String;J)V" => boxed(vm, "Ljava/lang/Long;", a[2] as u64 | ((a[3] as u64) << 32))?, "(Ljava/lang/String;D)V" => boxed(vm, "Ljava/lang/Double;", a[2] as u64 | ((a[3] as u64) << 32))?, "(Ljava/lang/String;F)V" => boxed(vm, "Ljava/lang/Float;", a[2] as u64)?, "(Ljava/lang/String;Z)V" => boxed(vm, "Ljava/lang/Boolean;", a[2] as u64)?, _ => a[2] };
            map_put(vm, a[0], a[1], v)?; 0
        })),
        ("putNull", h!(vm, a, { map_put(vm, a[0], a[1], 0)?; 0 })),
        ("get", h!(vm, a, match map_find(vm, a[0], a[1])? { Some(i) => jmap(vm, a[0])?.entries[i].unwrap().1 as u64, None => 0 })),
        ("getAsString", h!(vm, a, match map_find(vm, a[0], a[1])? { Some(i) => { let v = jmap(vm, a[0])?.entries[i].unwrap().1; if v == 0 { 0 } else { let s = tostring(vm, v)?; vm.str(&s)? as u64 } } None => 0 })),
        ("getAsInteger", h!(vm, a, match map_find(vm, a[0], a[1])? { Some(i) => jmap(vm, a[0])?.entries[i].unwrap().1 as u64, None => 0 })),
        ("getAsLong", h!(vm, a, match map_find(vm, a[0], a[1])? { Some(i) => jmap(vm, a[0])?.entries[i].unwrap().1 as u64, None => 0 })),
        ("containsKey", h!(vm, a, map_find(vm, a[0], a[1])?.is_some() as u64)),
        ("remove", h!(vm, a, { map_remove(vm, a[0], a[1])?; 0 })),
        ("size", h!(vm, a, jmap(vm, a[0])?.len as u64)),
        ("clear", h!(vm, a, { let m = jmap(vm, a[0])?; m.entries.clear(); m.buckets.clear(); m.len = 0; 0 })),
        ("keySet", h!(vm, a, { let v: Vec<Ref> = map_items(vm, a[0])?.iter().map(|e| e.0).collect(); let r = vm.alloc("Ljava/util/HashSet;")?; for x in v { map_put(vm, r, x, x)?; } r as u64 })),
        ("putAll", h!(vm, a, { let all = map_items(vm, a[1])?; for (k, v) in all { map_put(vm, a[0], k, v)?; } 0 })),
    ]);
    vm.reg("Landroid/database/DatabaseUtils;", &[("queryNumEntries", h!(vm, a, { let t = sarg(vm, a[1])?; run(vm, a[0], &format!("SELECT COUNT(*) FROM {}", quote(&t)), vec![])?.0.and_then(|r| r.rows.first().and_then(|x| x.first().map(|v| v.num() as i64))).unwrap_or(0) as u64 })), ("sqlEscapeString", h!(vm, a, { let s = sarg(vm, a[0])?; vm.str(&format!("'{}'", s.replace('\'', "''")))? as u64 }))]);
    vm.reg("Landroid/database/MatrixCursor;", &[
        ("<init>", h!(vm, a, { let cols = match vm.arr(a[1])? { Arr::Ref(v) => v.clone(), _ => vec![] }; let mut cs = vec![]; for c in cols { cs.push(vm.st(c)) } vm.om(a[0])?.n = Native::Host(Box::new(Cursor { rs: ResultSet { cols: cs, rows: vec![] }, pos: -1 })); 0 })),
        ("addRow", h!(vm, a, { let vals = if vm.class_name_of(a[1]).starts_with('[') { match vm.arr(a[1])? { Arr::Ref(v) => v.clone(), _ => vec![] } } else { items(vm, a[1])? }; let mut row = vec![]; for v in vals { row.push(to_sv(vm, v)?) } cur(vm, a[0])?.rs.rows.push(row); 0 })),
    ]);
    register_factory(vm);
}
fn insert(vm: &mut Vm, a: &[u32], replace: bool) -> VR<i64> {
    let t = sarg(vm, a[1])?;
    let pairs = cv_pairs(vm, a[3])?;
    let (names, vals): (Vec<String>, Vec<Sv>) = pairs.into_iter().unzip();
    let sql = if names.is_empty() {
        format!("INSERT INTO {} VALUES (NULL)", quote(&t))
    } else {
        format!("INSERT {}INTO {} ({}) VALUES ({})", if replace { "OR REPLACE " } else { "" }, quote(&t), names.iter().map(|n| quote(n)).collect::<Vec<_>>().join(", "), vec!["?"; names.len()].join(", "))
    };
    let name = db_name(vm, a[0]);
    let d = st(vm).dbs.entry(name).or_default();
    let r = exec(d, &sql, &vals);
    st(vm).prefs_dirty = true;
    Ok(r.map(|x| x.2).unwrap_or(-1))
}
fn open_helper(vm: &mut Vm, h: Ref) -> VR<Ref> {
    let name = vm.st(vm.xget(h, "name") as Ref);
    let existing = st(vm).dbs.contains_key(&name);
    let db = open_db(vm, &name)?;
    if vm.xget(h, "opened") != 0 {
        return Ok(db);
    }
    vm.xset(h, "opened", 1);
    let want = vm.xget(h, "version") as i32;
    vm.vcall(h, "onConfigure", "(Landroid/database/sqlite/SQLiteDatabase;)V", &[db])?;
    let have = st(vm).dbs.get(&name).map(|d| d.version).unwrap_or(0);
    if !existing || have == 0 {
        vm.vcall(h, "onCreate", "(Landroid/database/sqlite/SQLiteDatabase;)V", &[db])?;
    } else if have < want {
        vm.vcall(h, "onUpgrade", "(Landroid/database/sqlite/SQLiteDatabase;II)V", &[db, have as u32, want as u32])?;
    }
    if let Some(d) = st(vm).dbs.get_mut(&name) {
        d.version = want.max(1)
    }
    vm.vcall(h, "onOpen", "(Landroid/database/sqlite/SQLiteDatabase;)V", &[db])?;
    Ok(db)
}
fn bind(vm: &mut Vm, s: Ref, idx: u32, v: Ref) -> VR<()> {
    let mut l = vm.xget(s, "args") as Ref;
    if l == 0 {
        l = vm.alloc("Ljava/util/ArrayList;")?;
        vm.xset(s, "args", l as u64);
    }
    let lst = list(vm, l)?;
    let i = (idx as usize).saturating_sub(1);
    if lst.len() <= i {
        lst.resize(i + 1, 0)
    }
    lst[i] = v;
    Ok(())
}
fn stmt_run(vm: &mut Vm, s: Ref) -> VR<(Option<ResultSet>, usize, i64)> {
    let db = vm.xget(s, "db") as Ref;
    let sql = vm.st(vm.xget(s, "sql") as Ref);
    let l = vm.xget(s, "args") as Ref;
    let vals = if l == 0 { vec![] } else { list(vm, l)?.clone() };
    let mut args = vec![];
    for v in vals {
        args.push(to_sv(vm, v)?)
    }
    run(vm, db, &sql, args)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sql_roundtrip() {
        let mut db = Db::default();
        exec(&mut db, "CREATE TABLE notes (_id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT, body TEXT, n INTEGER)", &[]).unwrap();
        for i in 0..5 {
            exec(&mut db, "INSERT INTO notes (title, body, n) VALUES (?, ?, ?)", &[Sv::S(format!("t{i}")), Sv::S("b".into()), Sv::I(i)]).unwrap();
        }
        let (rs, _, _) = exec(&mut db, "SELECT _id, title FROM notes WHERE n >= 2 ORDER BY n DESC LIMIT 2", &[]).unwrap();
        let rs = rs.unwrap();
        assert_eq!(rs.rows.len(), 2);
        assert_eq!(rs.rows[0][1], Sv::S("t4".into()));
        assert_eq!(rs.rows[0][0], Sv::I(5));
        exec(&mut db, "UPDATE notes SET title = 'x' WHERE _id = ?", &[Sv::I(1)]).unwrap();
        let (rs, _, _) = exec(&mut db, "SELECT COUNT(*), MAX(n) FROM notes WHERE title LIKE 'x%'", &[]).unwrap();
        assert_eq!(rs.unwrap().rows[0][0], Sv::I(1));
        let (_, n, _) = exec(&mut db, "DELETE FROM notes WHERE n < 3", &[]).unwrap();
        assert_eq!(n, 3);
        let restored = Db::load(&db.dump()).unwrap();
        assert_eq!(restored.tables["notes"].rows.len(), 2);
    }
}

// ---------- SQLiteQuery / CursorFactory (used by Room and SupportSQLite) ----------
pub struct Binds(pub Vec<Sv>);
crate::host_data!(Binds);
fn bind_at(vm: &mut Vm, q: Ref, i: u32, v: Sv) -> VR<()> {
    if vm.host::<Binds>(q).is_none() {
        vm.om(q)?.n = super::vm::Native::Host(Box::new(Binds(vec![])));
    }
    let b = &mut vm.host_mut::<Binds>(q).unwrap().0;
    let i = (i as usize).saturating_sub(1);
    if b.len() <= i {
        b.resize(i + 1, Sv::Null);
    }
    b[i] = v;
    Ok(())
}
fn query_cursor(vm: &mut Vm, target: Ref, q: Ref) -> VR<()> {
    let db = vm.xget(q, "db") as Ref;
    let sql = vm.st(vm.xget(q, "sql") as Ref);
    let args = vm.host::<Binds>(q).map(|b| b.0.clone()).unwrap_or_default();
    let (rs, _, _) = run(vm, db, &sql, args)?;
    vm.om(target)?.n = super::vm::Native::Host(Box::new(Cursor { rs: rs.unwrap_or(ResultSet { cols: vec![], rows: vec![] }), pos: -1 }));
    Ok(())
}
pub fn register_factory(vm: &mut Vm) {
    vm.reg("Landroid/database/sqlite/SQLiteDatabase;", &[
        ("rawQueryWithFactory", h!(vm, a, {
            let (factory, sql, args, edit) = (a[1], a[2], a[3], a[4]);
            let bv = sql_args(vm, args)?;
            let q = vm.new_host("Landroid/database/sqlite/SQLiteQuery;", Box::new(Binds(bv)))?;
            vm.xset(q, "db", a[0] as u64);
            vm.xset(q, "sql", sql as u64);
            if factory != 0 {
                vm.vcall(factory, "newCursor", "(Landroid/database/sqlite/SQLiteDatabase;Landroid/database/sqlite/SQLiteCursorDriver;Ljava/lang/String;Landroid/database/sqlite/SQLiteQuery;)Landroid/database/Cursor;", &[a[0], 0, edit, q])?
            } else {
                let c = vm.alloc("Landroid/database/sqlite/SQLiteCursor;")?;
                query_cursor(vm, c, q)?;
                c as u64
            }
        })),
    ]);
    for cls in ["Landroid/database/sqlite/SQLiteQuery;", "Landroid/database/sqlite/SQLiteProgram;"] {
        vm.reg(cls, &[
            ("bindLong", h!(vm, a, { bind_at(vm, a[0], a[1], Sv::I((a[2] as u64 | ((a[3] as u64) << 32)) as i64))?; 0 })),
            ("bindDouble", h!(vm, a, { bind_at(vm, a[0], a[1], Sv::F(f64::from_bits(a[2] as u64 | ((a[3] as u64) << 32))))?; 0 })),
            ("bindString", h!(vm, a, { let s = sarg(vm, a[2])?.to_string(); bind_at(vm, a[0], a[1], Sv::S(s))?; 0 })),
            ("bindBlob", h!(vm, a, { let s = String::from_utf8_lossy(&bytes_of(vm, a[2])?).to_string(); bind_at(vm, a[0], a[1], Sv::S(s))?; 0 })),
            ("bindNull", h!(vm, a, { bind_at(vm, a[0], a[1], Sv::Null)?; 0 })),
            ("bindAllArgsAsStrings", h!(vm, a, { let v = sql_args(vm, a[1])?; vm.om(a[0])?.n = super::vm::Native::Host(Box::new(Binds(v))); 0 })),
            ("clearBindings", h!(vm, a, { if let Some(b) = vm.host_mut::<Binds>(a[0]) { b.0.clear() } 0 })),
            ("close", h!(vm, a, 0)),
            ("toString", h!(vm, a, vm.xget(a[0], "sql"))),
        ]);
    }
    vm.reg("Landroid/database/sqlite/SQLiteCursor;", &[
        ("<init>(Landroid/database/sqlite/SQLiteCursorDriver;Ljava/lang/String;Landroid/database/sqlite/SQLiteQuery;)", h!(vm, a, { query_cursor(vm, a[0], a[3])?; 0 })),
        ("<init>(Landroid/database/sqlite/SQLiteDatabase;Landroid/database/sqlite/SQLiteCursorDriver;Ljava/lang/String;Landroid/database/sqlite/SQLiteQuery;)", h!(vm, a, { query_cursor(vm, a[0], a[4])?; 0 })),
    ]);
}
