//! Small backtracking regular expressions for java.util.regex and String
//! helpers: classes, quantifiers (greedy and lazy), groups, alternation,
//! anchors and back-references. Step-bounded to stop runaway patterns.
#[derive(Debug, Clone)]
enum Node {
    Char(char),
    Any,
    Class(Vec<(char, char)>, bool),
    Start,
    End,
    WordB,
    Group(Box<Node>, Option<usize>),
    Alt(Vec<Node>),
    Seq(Vec<Node>),
    Rep(Box<Node>, usize, usize, bool),
    Back(usize),
}
pub struct Regex {
    node: Node,
    pub groups: usize,
    ci: bool,
}
struct P<'a> {
    s: &'a [char],
    i: usize,
    groups: usize,
}
fn class_esc(c: char) -> Option<(Vec<(char, char)>, bool)> {
    Some(match c {
        'd' => (vec![('0', '9')], false),
        'D' => (vec![('0', '9')], true),
        'w' => (vec![('a', 'z'), ('A', 'Z'), ('0', '9'), ('_', '_')], false),
        'W' => (vec![('a', 'z'), ('A', 'Z'), ('0', '9'), ('_', '_')], true),
        's' => (vec![(' ', ' '), ('\t', '\r')], false),
        'S' => (vec![(' ', ' '), ('\t', '\r')], true),
        _ => return None,
    })
}
fn lit_esc(c: char) -> char {
    match c {
        'n' => '\n',
        't' => '\t',
        'r' => '\r',
        'f' => '\x0c',
        '0' => '\0',
        _ => c,
    }
}
impl<'a> P<'a> {
    fn peek(&self) -> Option<char> {
        self.s.get(self.i).copied()
    }
    fn alt(&mut self) -> Result<Node, String> {
        let mut v = vec![self.seq()?];
        while self.peek() == Some('|') {
            self.i += 1;
            v.push(self.seq()?);
        }
        Ok(if v.len() == 1 { v.pop().unwrap() } else { Node::Alt(v) })
    }
    fn seq(&mut self) -> Result<Node, String> {
        let mut v = vec![];
        while let Some(c) = self.peek() {
            if c == '|' || c == ')' {
                break;
            }
            let atom = self.atom()?;
            v.push(self.quant(atom)?);
        }
        Ok(Node::Seq(v))
    }
    fn quant(&mut self, n: Node) -> Result<Node, String> {
        let (lo, hi) = match self.peek() {
            Some('*') => (0, usize::MAX),
            Some('+') => (1, usize::MAX),
            Some('?') => (0, 1),
            Some('{') => {
                let start = self.i;
                self.i += 1;
                let mut a = String::new();
                while let Some(c) = self.peek().filter(|c| c.is_ascii_digit()) {
                    a.push(c);
                    self.i += 1
                }
                let lo: usize = match a.parse() {
                    Ok(v) => v,
                    Err(_) => {
                        self.i = start;
                        return Ok(n);
                    }
                };
                let hi = if self.peek() == Some(',') {
                    self.i += 1;
                    let mut b = String::new();
                    while let Some(c) = self.peek().filter(|c| c.is_ascii_digit()) {
                        b.push(c);
                        self.i += 1
                    }
                    if b.is_empty() { usize::MAX } else { b.parse().map_err(|_| "Bad regex")? }
                } else {
                    lo
                };
                if self.peek() != Some('}') {
                    return Err("Bad regex quantifier".into());
                }
                (lo, hi)
            }
            _ => return Ok(n),
        };
        self.i += 1;
        let mut lazy = false;
        if self.peek() == Some('?') {
            lazy = true;
            self.i += 1
        } else if self.peek() == Some('+') {
            self.i += 1
        }
        Ok(Node::Rep(Box::new(n), lo, hi, lazy))
    }
    fn atom(&mut self) -> Result<Node, String> {
        let c = self.peek().ok_or("Bad regex")?;
        self.i += 1;
        Ok(match c {
            '.' => Node::Any,
            '^' => Node::Start,
            '$' => Node::End,
            '(' => {
                let mut cap = true;
                if self.peek() == Some('?') {
                    self.i += 1;
                    match self.peek() {
                        Some(':') => {
                            self.i += 1;
                            cap = false
                        }
                        Some('i') => {
                            // inline flags like (?i) are handled by the caller
                            while self.peek().is_some_and(|c| c != ')') {
                                self.i += 1
                            }
                            self.i += 1;
                            return Ok(Node::Seq(vec![]));
                        }
                        _ => return Err("Unsupported regex group".into()),
                    }
                }
                let id = if cap {
                    self.groups += 1;
                    Some(self.groups)
                } else {
                    None
                };
                let inner = self.alt()?;
                if self.peek() != Some(')') {
                    return Err("Unclosed regex group".into());
                }
                self.i += 1;
                Node::Group(Box::new(inner), id)
            }
            '[' => {
                let mut neg = false;
                if self.peek() == Some('^') {
                    neg = true;
                    self.i += 1
                }
                let mut set = vec![];
                let mut first = true;
                loop {
                    let c = self.peek().ok_or("Unclosed regex class")?;
                    self.i += 1;
                    if c == ']' && !first {
                        break;
                    }
                    first = false;
                    let lo = if c == '\\' {
                        let e = self.peek().ok_or("Bad regex")?;
                        self.i += 1;
                        if let Some((v, n)) = class_esc(e) {
                            if !n {
                                set.extend(v)
                            } else {
                                // negated escapes inside classes: approximate as non-word
                                set.push(('\0', '/'));
                                set.push((':', '@'));
                                set.push(('[', '^'));
                                set.push(('`', '`'));
                                set.push(('{', '\u{10ffff}'));
                            }
                            continue;
                        }
                        lit_esc(e)
                    } else {
                        c
                    };
                    if self.peek() == Some('-') && self.s.get(self.i + 1).is_some_and(|c| *c != ']') {
                        self.i += 1;
                        let mut hi = self.peek().unwrap();
                        self.i += 1;
                        if hi == '\\' {
                            hi = lit_esc(self.peek().ok_or("Bad regex")?);
                            self.i += 1
                        }
                        set.push((lo, hi))
                    } else {
                        set.push((lo, lo))
                    }
                }
                Node::Class(set, neg)
            }
            '\\' => {
                let e = self.peek().ok_or("Bad regex escape")?;
                self.i += 1;
                if let Some((v, n)) = class_esc(e) {
                    Node::Class(v, n)
                } else if e == 'b' {
                    Node::WordB
                } else if e.is_ascii_digit() && e != '0' {
                    Node::Back(e as usize - '0' as usize)
                } else if e == 'Q' {
                    let mut v = vec![];
                    while self.i < self.s.len() {
                        if self.s[self.i] == '\\' && self.s.get(self.i + 1) == Some(&'E') {
                            self.i += 2;
                            break;
                        }
                        v.push(Node::Char(self.s[self.i]));
                        self.i += 1
                    }
                    Node::Seq(v)
                } else if e == 'p' || e == 'P' {
                    // \p{Alpha} style; approximate common classes
                    let mut name = String::new();
                    if self.peek() == Some('{') {
                        self.i += 1;
                        while let Some(c) = self.peek() {
                            self.i += 1;
                            if c == '}' {
                                break;
                            }
                            name.push(c)
                        }
                    }
                    let v = match name.as_str() {
                        "Digit" | "Nd" => vec![('0', '9')],
                        "Upper" | "Lu" => vec![('A', 'Z')],
                        "Lower" | "Ll" => vec![('a', 'z')],
                        "Punct" | "P" => vec![('!', '/'), (':', '@'), ('[', '`'), ('{', '~')],
                        "Space" => vec![(' ', ' '), ('\t', '\r')],
                        _ => vec![('a', 'z'), ('A', 'Z'), ('\u{c0}', '\u{10ffff}')],
                    };
                    Node::Class(v, e == 'P')
                } else {
                    Node::Char(lit_esc(e))
                }
            }
            c => Node::Char(c),
        })
    }
}
impl Regex {
    pub fn new(p: &str) -> Result<Self, String> {
        let mut ci = false;
        let mut src = p;
        if let Some(rest) = src.strip_prefix("(?i)") {
            ci = true;
            src = rest
        }
        let chars: Vec<char> = src.chars().collect();
        let mut parser = P { s: &chars, i: 0, groups: 0 };
        let node = parser.alt()?;
        if parser.i != chars.len() {
            return Err("Unbalanced regex".into());
        }
        Ok(Regex { node, groups: parser.groups, ci })
    }
    /// Match starting exactly at `at`. Returns end and group spans.
    pub fn match_at(&self, s: &[char], at: usize) -> Option<(usize, Vec<Option<(usize, usize)>>)> {
        let mut caps = vec![None; self.groups + 1];
                let mut end = None;
        let mut got: Vec<Option<(usize, usize)>> = vec![];
        let ok = m(&self.node, s, at, &mut caps, self.ci, &mut |e, c| {
            end = Some(e);
            got = c.to_vec();
            true
        });
        if ok {
            let e = end?;
            if got.len() == caps.len() {
                caps = got;
            }
            caps[0] = Some((at, e));
            Some((e, caps))
        } else {
            None
        }
    }
    pub fn find(&self, s: &[char], from: usize) -> Option<(usize, usize, Vec<Option<(usize, usize)>>)> {
        for i in from..=s.len() {
            if let Some((e, c)) = self.match_at(s, i) {
                return Some((i, e, c));
            }
        }
        None
    }
    pub fn full(&self, s: &[char]) -> Option<Vec<Option<(usize, usize)>>> {
        let mut caps = vec![None; self.groups + 1];
                let n = s.len();
        let mut snapshot = None;
        let ok = m(&self.node, s, 0, &mut caps, self.ci, &mut |e, c| {
            if e == n {
                snapshot = Some(c.to_vec());
                true
            } else {
                false
            }
        });
        if ok {
            let mut c = snapshot.unwrap_or(caps);
            c[0] = Some((0, n));
            Some(c)
        } else {
            None
        }
    }
}
type K<'a> = &'a mut dyn FnMut(usize, &[Option<(usize, usize)>]) -> bool;
fn eqc(a: char, b: char, ci: bool) -> bool {
    a == b || (ci && a.to_lowercase().eq(b.to_lowercase()))
}
fn word(c: Option<&char>) -> bool {
    c.is_some_and(|c| c.is_alphanumeric() || *c == '_')
}
fn m(n: &Node, s: &[char], i: usize, caps: &mut Vec<Option<(usize, usize)>>, ci: bool, k: K) -> bool {
    if !tick() {
        return false;
    }
    match n {
        Node::Char(c) => i < s.len() && eqc(s[i], *c, ci) && k(i + 1, caps),
        Node::Any => i < s.len() && s[i] != '\n' && k(i + 1, caps),
        Node::Class(set, neg) => {
            if i >= s.len() {
                return false;
            }
            let c = s[i];
            let mut hit = set.iter().any(|(a, b)| *a <= c && c <= *b);
            if ci && !hit {
                let l = c.to_ascii_lowercase();
                let u = c.to_ascii_uppercase();
                hit = set.iter().any(|(a, b)| (*a <= l && l <= *b) || (*a <= u && u <= *b));
            }
            hit != *neg && k(i + 1, caps)
        }
        Node::Start => i == 0 && k(i, caps),
        Node::End => (i == s.len() || (i + 1 == s.len() && s[i] == '\n')) && k(i, caps),
        Node::WordB => (word(i.checked_sub(1).and_then(|j| s.get(j))) != word(s.get(i))) && k(i, caps),
        Node::Back(g) => {
            let Some(Some((a, b))) = caps.get(*g).copied() else { return k(i, caps) };
            let len = b - a;
            i + len <= s.len() && (0..len).all(|j| eqc(s[i + j], s[a + j], ci)) && k(i + len, caps)
        }
        Node::Group(inner, id) => {
            let id = *id;
            m(inner, s, i, caps, ci, &mut |e, c| {
                let mut c2 = c.to_vec();
                if let Some(g) = id {
                    c2[g] = Some((i, e))
                }
                k(e, &c2)
            }) || false
        }
        Node::Alt(v) => v.iter().any(|x| m(x, s, i, caps, ci, k)),
        Node::Seq(v) => seq(v, s, i, caps, ci, k),
        Node::Rep(inner, lo, hi, lazy) => rep(inner, *lo, *hi, *lazy, s, i, caps, ci, k, 0),
    }
}
fn seq(v: &[Node], s: &[char], i: usize, caps: &mut Vec<Option<(usize, usize)>>, ci: bool, k: K) -> bool {
    if v.is_empty() {
        return k(i, caps);
    }
    let (first, rest) = (&v[0], &v[1..]);
    m(first, s, i, caps, ci, &mut |e, c| {
        let mut c2 = c.to_vec();
        seq(rest, s, e, &mut c2, ci, k)
    })
}
thread_local! {static STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };}
fn tick() -> bool {
    STEPS.with(|c| {
        let n = c.get() + 1;
        c.set(n);
        n < 2_000_000
    })
}
#[allow(clippy::too_many_arguments)]
fn rep(n: &Node, lo: usize, hi: usize, lazy: bool, s: &[char], i: usize, caps: &mut Vec<Option<(usize, usize)>>, ci: bool, k: K, count: usize) -> bool {
    if !tick() {
        return false;
    }
    let more = |caps: &mut Vec<Option<(usize, usize)>>, k: K| {
        count < hi
            && m(n, s, i, caps, ci, &mut |e, c| {
                if e == i && count >= lo {
                    return false;
                }
                let mut c2 = c.to_vec();
                rep(n, lo, hi, lazy, s, e, &mut c2, ci, k, count + 1)
            })
    };
    if count < lo {
        return more(caps, k);
    }
    if lazy {
        k(i, caps) || more(caps, k)
    } else {
        more(caps, k) || k(i, caps)
    }
}
pub fn reset_steps() {
    STEPS.with(|c| c.set(0));
}

fn chars(s: &str) -> Vec<char> {
    s.chars().collect()
}
fn literal(p: &str) -> Option<String> {
    if p.chars().any(|c| ".[]{}()*+?^$|\\".contains(c)) {
        let mut out = String::new();
        let mut it = p.chars();
        while let Some(c) = it.next() {
            if c == '\\' {
                let e = it.next()?;
                if e.is_ascii_alphanumeric() {
                    return None;
                }
                out.push(e)
            } else if ".[]{}()*+?^$|".contains(c) {
                return None;
            } else {
                out.push(c)
            }
        }
        Some(out)
    } else {
        Some(p.to_string())
    }
}
pub fn split(s: &str, p: &str, limit: i32) -> Vec<String> {
    reset_steps();
    let mut out: Vec<String> = vec![];
    if s.is_empty() {
        return vec![String::new()];
    }
    if let Some(l) = literal(p).filter(|l| !l.is_empty()) {
        if limit > 0 {
            out = s.splitn(limit as usize, l.as_str()).map(String::from).collect();
        } else {
            out = s.split(l.as_str()).map(String::from).collect();
        }
    } else if let Ok(re) = Regex::new(p) {
        let c = chars(s);
        let mut start = 0;
        let mut from = 0;
        while from <= c.len() {
            if limit > 0 && out.len() + 1 >= limit as usize {
                break;
            }
            match re.find(&c, from) {
                Some((a, b, _)) => {
                    if b == a {
                        if a >= c.len() {
                            break;
                        }
                        if a == 0 {
                            from = 1;
                            continue;
                        }
                    }
                    out.push(c[start..a].iter().collect());
                    start = b;
                    from = if b == a { b + 1 } else { b };
                }
                None => break,
            }
        }
        out.push(c[start..].iter().collect());
    } else {
        out.push(s.to_string())
    }
    if limit == 0 {
        while out.len() > 1 && out.last().is_some_and(|x| x.is_empty()) {
            out.pop();
        }
        if out.len() == 1 && out[0].is_empty() && !s.is_empty() {
            out.clear()
        }
    }
    out
}
pub fn expand(rep: &str, s: &[char], caps: &[Option<(usize, usize)>]) -> String {
    let mut out = String::new();
    let mut it = rep.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\\' {
            if let Some(n) = it.next() {
                out.push(n)
            }
        } else if c == '$' && it.peek().is_some_and(|d| d.is_ascii_digit()) {
            let g = it.next().unwrap() as usize - '0' as usize;
            if let Some(Some((a, b))) = caps.get(g) {
                out.extend(&s[*a..*b])
            }
        } else {
            out.push(c)
        }
    }
    out
}
fn replace(s: &str, p: &str, r: &str, all: bool) -> String {
    reset_steps();
    let Ok(re) = Regex::new(p) else { return s.to_string() };
    let c = chars(s);
    let mut out = String::new();
    let mut from = 0;
    let mut last = 0;
    while from <= c.len() {
        let Some((a, b, caps)) = re.find(&c, from) else { break };
        out.extend(&c[last..a]);
        out += &expand(r, &c, &caps);
        last = b;
        if b == a {
            if a < c.len() {
                out.push(c[a]);
            }
            last = a + 1;
            from = a + 1
        } else {
            from = b
        }
        if !all {
            break;
        }
    }
    if last <= c.len() {
        out.extend(&c[last.min(c.len())..]);
    }
    out
}
pub fn replace_all(s: &str, p: &str, r: &str) -> String {
    replace(s, p, r, true)
}
pub fn replace_first(s: &str, p: &str, r: &str) -> String {
    replace(s, p, r, false)
}
pub fn full_match(s: &str, p: &str) -> bool {
    reset_steps();
    Regex::new(p).ok().and_then(|re| re.full(&chars(s))).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn basics() {
        assert!(full_match("abc123", "[a-z]+\\d+"));
        assert!(!full_match("abc", "\\d+"));
        assert!(full_match("2048", "\\d{2,4}"));
        assert_eq!(split("a, b,c", ",\\s*", 0), vec!["a", "b", "c"]);
        assert_eq!(split("a.b.c", "\\.", 0), vec!["a", "b", "c"]);
        assert_eq!(replace_all("hello world", "o", "0"), "hell0 w0rld");
        assert_eq!(replace_all("a1b22", "(\\d+)", "<$1>"), "a<1>b<22>");
        assert!(full_match("foo.png", ".*\\.(png|jpg)"));
        assert!(full_match("ABC", "(?i)abc"));
        assert_eq!(split("x  y", " ", 0), vec!["x", "", "y"]);
    }
}
