//! A small backtracking regular-expression matcher (std only) with the same semantics as the part of Python's `re` the engine uses:
//! literals, `.`, classes, `\d \w \s \b` (ASCII), groups (capturing, `(?:)`), alternation, `* + ? {n,m}` (greedy and lazy), `^ $`,
//! lookahead `(?=) (?!)` and lookbehind `(?<=) (?<!)`. Matching is on `char` slices; positions are char indices.
use std::collections::HashMap;

#[derive(Debug, Clone)]
enum Item { Ch(char), Range(char, char), Digit(bool), Word(bool), Space(bool) }
#[derive(Debug, Clone)]
enum Node {
    Ch(char), Any, Class(bool, Vec<Item>), Digit(bool), Word(bool), Space(bool), WordB(bool), Start, End,
    Group(Box<Node>, Option<usize>), Alt(Vec<Node>), Cat(Vec<Node>),
    Rep(Box<Node>, usize, usize, bool),
    Look(bool, bool, Box<Node>), // ahead?, negative?
}
#[derive(Debug, Clone)]
pub struct Regex { root: Node, ngroups: usize, icase: bool }
pub type Caps = Vec<Option<(usize, usize)>>;
#[derive(Debug, Clone)]
pub struct Match { pub caps: Caps, chars: Vec<char> }
impl Match {
    pub fn start(&self) -> usize { self.caps[0].unwrap().0 }
    pub fn end(&self) -> usize { self.caps[0].unwrap().1 }
    pub fn group(&self, n: usize) -> Option<String> { self.caps.get(n).copied().flatten().map(|(a, b)| self.chars[a..b].iter().collect()) }
    pub fn all(&self) -> String { self.group(0).unwrap() }
}

struct P<'a> { s: &'a [char], i: usize, ng: usize }
impl<'a> P<'a> {
    fn peek(&self) -> Option<char> { self.s.get(self.i).copied() }
    fn alt(&mut self) -> Result<Node, String> {
        let mut alts = vec![self.cat()?];
        while self.peek() == Some('|') { self.i += 1; alts.push(self.cat()?); }
        Ok(if alts.len() == 1 { alts.pop().unwrap() } else { Node::Alt(alts) })
    }
    fn cat(&mut self) -> Result<Node, String> {
        let mut v = vec![];
        while let Some(c) = self.peek() { if c == '|' || c == ')' { break; } let a = self.atom()?; v.push(self.quant(a)?); }
        Ok(Node::Cat(v))
    }
    fn quant(&mut self, a: Node) -> Result<Node, String> {
        let (min, max) = match self.peek() {
            Some('*') => { self.i += 1; (0, usize::MAX) }
            Some('+') => { self.i += 1; (1, usize::MAX) }
            Some('?') => { self.i += 1; (0, 1) }
            Some('{') => {
                let mut j = self.i + 1; let mut a1 = String::new(); let mut b1 = String::new(); let mut comma = false;
                while j < self.s.len() && self.s[j] != '}' { let c = self.s[j]; if c == ',' && !comma { comma = true; } else if c.is_ascii_digit() { if comma { b1.push(c) } else { a1.push(c) } } else { j = usize::MAX - 1; break; } j += 1; }
                if j >= self.s.len() || a1.is_empty() && !comma { return Ok(a); }
                self.i = j + 1;
                let lo = if a1.is_empty() { 0 } else { a1.parse().unwrap() };
                let hi = if !comma { lo } else if b1.is_empty() { usize::MAX } else { b1.parse().unwrap() };
                (lo, hi)
            }
            _ => return Ok(a),
        };
        let mut greedy = true; if self.peek() == Some('?') { self.i += 1; greedy = false; }
        let r = Node::Rep(Box::new(a), min, max, greedy);
        Ok(r)
    }
    fn esc_class(c: char) -> Option<Item> { Some(match c { 'd' => Item::Digit(true), 'D' => Item::Digit(false), 'w' => Item::Word(true), 'W' => Item::Word(false), 's' => Item::Space(true), 'S' => Item::Space(false), _ => return None }) }
    fn esc_char(c: char) -> char { match c { 'n' => '\n', 't' => '\t', 'r' => '\r', 'f' => '\x0c', 'v' => '\x0b', '0' => '\0', _ => c } }
    fn atom(&mut self) -> Result<Node, String> {
        let c = self.peek().ok_or("unexpected end")?; self.i += 1;
        Ok(match c {
            '.' => Node::Any, '^' => Node::Start, '$' => Node::End,
            '(' => {
                let mut cap = true; let mut look: Option<(bool, bool)> = None;
                if self.peek() == Some('?') {
                    self.i += 1;
                    match self.peek() {
                        Some(':') => { self.i += 1; cap = false; }
                        Some('=') => { self.i += 1; look = Some((true, false)); }
                        Some('!') => { self.i += 1; look = Some((true, true)); }
                        Some('<') => { self.i += 1; match self.peek() { Some('=') => { self.i += 1; look = Some((false, false)); } Some('!') => { self.i += 1; look = Some((false, true)); } _ => return Err("bad group".into()) } }
                        _ => return Err("unsupported group".into()),
                    }
                }
                let idx = if cap && look.is_none() { self.ng += 1; Some(self.ng) } else { None };
                let inner = self.alt()?;
                if self.peek() != Some(')') { return Err("missing )".into()); } self.i += 1;
                match look { Some((ahead, neg)) => Node::Look(ahead, neg, Box::new(inner)), None => Node::Group(Box::new(inner), idx) }
            }
            '[' => {
                let mut neg = false; if self.peek() == Some('^') { neg = true; self.i += 1; }
                let mut items = vec![]; let mut first = true;
                loop {
                    let c = self.peek().ok_or("missing ]")?; self.i += 1;
                    if c == ']' && !first { break; } first = false;
                    let lo = if c == '\\' { let e = self.peek().ok_or("bad escape")?; self.i += 1; if let Some(it) = Self::esc_class(e) { items.push(it); continue; } Self::esc_char(e) } else { c };
                    if self.peek() == Some('-') && self.s.get(self.i + 1).map_or(false, |&x| x != ']') {
                        self.i += 1; let mut hi = self.peek().unwrap(); self.i += 1;
                        if hi == '\\' { hi = Self::esc_char(self.peek().ok_or("bad escape")?); self.i += 1; }
                        items.push(Item::Range(lo, hi));
                    } else { items.push(Item::Ch(lo)); }
                }
                Node::Class(neg, items)
            }
            '\\' => {
                let e = self.peek().ok_or("bad escape")?; self.i += 1;
                match e { 'd' => Node::Digit(true), 'D' => Node::Digit(false), 'w' => Node::Word(true), 'W' => Node::Word(false), 's' => Node::Space(true), 'S' => Node::Space(false), 'b' => Node::WordB(true), 'B' => Node::WordB(false), _ => Node::Ch(Self::esc_char(e)) }
            }
            c => Node::Ch(c),
        })
    }
}

fn isw(c: char) -> bool { c.is_alphanumeric() || c == '_' }
fn fold(c: char) -> char { c.to_lowercase().next().unwrap_or(c) }

impl Regex {
    pub fn new(pat: &str) -> Regex { Self::build(pat, false) }
    pub fn new_i(pat: &str) -> Regex { Self::build(pat, true) }
    fn build(pat: &str, icase: bool) -> Regex {
        let s: Vec<char> = pat.chars().collect(); let mut p = P { s: &s, i: 0, ng: 0 };
        let root = p.alt().unwrap_or_else(|e| panic!("bad regex {pat:?}: {e}"));
        if p.i != s.len() { panic!("bad regex {pat:?}: unbalanced )"); }
        Regex { root, ngroups: p.ng, icase }
    }
    fn item_ok(&self, it: &Item, c: char) -> bool {
        match it { Item::Ch(x) => *x == c || self.icase && fold(*x) == fold(c), Item::Range(a, b) => (*a <= c && c <= *b) || self.icase && { let l = fold(c); let u = c.to_uppercase().next().unwrap_or(c); (*a <= l && l <= *b) || (*a <= u && u <= *b) },
            Item::Digit(p) => c.is_ascii_digit() == *p, Item::Word(p) => isw(c) == *p, Item::Space(p) => c.is_whitespace() == *p }
    }
    fn m(&self, n: &Node, s: &[char], i: usize, caps: &mut Caps, k: &mut dyn FnMut(usize, &mut Caps) -> bool) -> bool {
        match n {
            Node::Ch(c) => i < s.len() && (s[i] == *c || self.icase && fold(s[i]) == fold(*c)) && k(i + 1, caps),
            Node::Any => i < s.len() && s[i] != '\n' && k(i + 1, caps),
            Node::Class(neg, items) => i < s.len() && (items.iter().any(|it| self.item_ok(it, s[i])) != *neg) && k(i + 1, caps),
            Node::Digit(p) => i < s.len() && s[i].is_ascii_digit() == *p && k(i + 1, caps),
            Node::Word(p) => i < s.len() && isw(s[i]) == *p && k(i + 1, caps),
            Node::Space(p) => i < s.len() && s[i].is_whitespace() == *p && k(i + 1, caps),
            Node::WordB(p) => { let a = i > 0 && isw(s[i - 1]); let b = i < s.len() && isw(s[i]); ((a != b) == *p) && k(i, caps) }
            Node::Start => i == 0 && k(i, caps),
            Node::End => (i == s.len() || (i + 1 == s.len() && s[i] == '\n')) && k(i, caps),
            Node::Group(inner, idx) => match idx {
                None => self.m(inner, s, i, caps, k),
                Some(g) => { let g = *g; let old = caps[g];
                    let r = self.m(inner, s, i, caps, &mut |e, c: &mut Caps| { let prev = c[g]; c[g] = Some((i, e)); if k(e, c) { true } else { c[g] = prev; false } });
                    if !r { caps[g] = old; } r }
            },
            Node::Alt(v) => { for a in v { if self.m(a, s, i, caps, k) { return true; } } false }
            Node::Cat(v) => self.cat(v, s, i, caps, k),
            Node::Rep(inner, min, max, greedy) => self.rep(inner, *min, *max, *greedy, 0, s, i, caps, k),
            Node::Look(ahead, neg, inner) => {
                let mut c2 = caps.clone();
                let found = if *ahead { self.m(inner, s, i, &mut c2, &mut |_, _| true) }
                    else { (0..=i).rev().any(|st| { let mut c3 = caps.clone(); self.m(inner, s, st, &mut c3, &mut |e, _| e == i) }) };
                if found != *neg { if found && !*neg && *ahead { *caps = c2; } k(i, caps) } else { false }
            }
        }
    }
    fn cat(&self, v: &[Node], s: &[char], i: usize, caps: &mut Caps, k: &mut dyn FnMut(usize, &mut Caps) -> bool) -> bool {
        match v.split_first() { None => k(i, caps), Some((h, t)) => self.m(h, s, i, caps, &mut |e, c: &mut Caps| self.cat(t, s, e, c, k)) }
    }
    fn rep(&self, n: &Node, min: usize, max: usize, greedy: bool, cnt: usize, s: &[char], i: usize, caps: &mut Caps, k: &mut dyn FnMut(usize, &mut Caps) -> bool) -> bool {
        if cnt < min { return self.m(n, s, i, caps, &mut |e, c: &mut Caps| self.rep(n, min, max, greedy, cnt + 1, s, e, c, k)); }
        let more = |this: &Self, caps: &mut Caps, k: &mut dyn FnMut(usize, &mut Caps) -> bool| -> bool {
            cnt < max && this.m(n, s, i, caps, &mut |e, c: &mut Caps| e != i && this.rep(n, min, max, greedy, cnt + 1, s, e, c, k))
        };
        if greedy { more(self, caps, k) || k(i, caps) } else { k(i, caps) || more(self, caps, k) }
    }
    /// first match starting at or after `from` (char index)
    pub fn search_chars(&self, s: &[char], from: usize) -> Option<Match> {
        for st in from..=s.len() { if let Some(m) = self.at(s, st, false) { return Some(m); } }
        None
    }
    fn at(&self, s: &[char], st: usize, full: bool) -> Option<Match> {
        let mut caps: Caps = vec![None; self.ngroups + 1]; let mut end = None;
        let ok = self.m(&self.root, s, st, &mut caps, &mut |e, c: &mut Caps| { if full && e != s.len() { return false; } c[0] = Some((st, e)); end = Some(e); true });
        if ok { caps[0] = Some((st, end.unwrap())); Some(Match { caps, chars: s.to_vec() }) } else { None }
    }
    pub fn search(&self, t: &str) -> Option<Match> { let s: Vec<char> = t.chars().collect(); self.search_chars(&s, 0) }
    /// anchored at the start (Python re.match)
    pub fn match_(&self, t: &str) -> Option<Match> { let s: Vec<char> = t.chars().collect(); self.at(&s, 0, false) }
    pub fn fullmatch(&self, t: &str) -> Option<Match> { let s: Vec<char> = t.chars().collect(); self.at(&s, 0, true) }
    pub fn is_match(&self, t: &str) -> bool { self.search(t).is_some() }
    pub fn find_iter(&self, t: &str) -> Vec<Match> {
        let s: Vec<char> = t.chars().collect(); let mut out = vec![]; let mut pos = 0;
        while pos <= s.len() { match self.search_chars(&s, pos) { Some(m) => { pos = if m.end() == m.start() { m.end() + 1 } else { m.end() }; out.push(m); } None => break } }
        out
    }
    /// Python re.sub with a function replacement
    pub fn sub<F: FnMut(&Match) -> String>(&self, t: &str, mut f: F) -> String {
        let s: Vec<char> = t.chars().collect(); let mut out = String::new(); let mut pos = 0; let mut last = 0;
        while pos <= s.len() {
            match self.search_chars(&s, pos) {
                Some(m) => { out.extend(&s[last..m.start()]); out.push_str(&f(&m)); last = m.end(); if m.end() == m.start() { if m.end() < s.len() { out.push(s[m.end()]); } last = (m.end() + 1).min(s.len()); pos = m.end() + 1; } else { pos = m.end(); } }
                None => break,
            }
        }
        if last < s.len() { out.extend(&s[last..]); }
        out
    }
}
/// Python re.escape
pub fn escape(s: &str) -> String { let mut o = String::new(); for c in s.chars() { if "()[]{}?*+-|^$\\.&~# \t\n\r\x0b\x0c".contains(c) { o.push('\\'); } o.push(c); } o }
/// a tiny cache so hot loops do not recompile
#[derive(Default)] pub struct Cache(HashMap<String, Regex>);
impl Cache { pub fn get(&mut self, p: &str) -> &Regex { self.0.entry(p.to_string()).or_insert_with(|| Regex::new(p)) } }
