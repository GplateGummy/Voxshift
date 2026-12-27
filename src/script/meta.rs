//! Reads and edits Voices.luau and Sounds.luau as text.
//!
//! Names, descriptions and hotkeys live in the comment above each function:
//!
//! ```luau
//! --[[
//! @name Low Quality Mic
//! @description Sounds like a broken headset
//! ]]
//! Voices[1] = function(Stream) ... end
//! ```

use full_moon::ast::{Ast, Expression, Field, Index, LastStmt, Prefix, Stmt, Suffix, Var};
use full_moon::node::Node;
use full_moon::tokenizer::{TokenReference, TokenType};
use serde::{Deserialize, Serialize};
use std::fmt;

/// `Voices[1]` or `Voices["Name"]`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Key {
    Num(i64),
    Str(String),
}
impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Key::Num(n) => write!(f, "{n}"),
            Key::Str(s) => write!(f, "{s}"),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tags(pub Vec<(String, String)>);
impl Tags {
    pub fn get(&self, k: &str) -> Option<&str> {
        self.0.iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str()).filter(|v| !v.is_empty())
    }
    /// An empty value removes the tag.
    pub fn set(&mut self, k: &str, v: &str) {
        let v = v.replace(['\n', '\r'], " ").replace("]]", "").trim().to_string();
        if v.is_empty() {
            self.0.retain(|(a, _)| a != k);
        } else if let Some(e) = self.0.iter_mut().find(|(a, _)| a == k) {
            e.1 = v;
        } else {
            self.0.push((k.into(), v));
        }
    }
}

/// One voice, sound or speech effect found in a file.
#[derive(Clone, Debug)]
pub struct Entry {
    pub key: Key,
    pub tags: Tags,
    /// Comment lines that are not tags. They are kept when a tag changes.
    notes: Vec<String>,
    /// 1-based line of the function.
    pub line: usize,
    /// Where the comment starts, where the code starts, and where it ends.
    doc: usize,
    code: usize,
    end: usize,
}
impl Entry {
    pub fn name(&self) -> String {
        self.tags.get("name").map(String::from).unwrap_or_else(|| match &self.key {
            Key::Num(n) => format!("Untitled {n}"),
            Key::Str(s) => s.clone(),
        })
    }
}

#[derive(Clone, Debug, Default)]
pub struct Module {
    pub table: String,
    pub entries: Vec<Entry>,
    /// Where the final `return` starts.
    ret: usize,
}

fn parse(src: &str) -> Result<Ast, String> {
    full_moon::parse(src).map_err(|e| {
        e.first().map_or("could not read this file".into(), |e| {
            let (p, _) = e.range();
            format!("line {}: {}", p.line(), e.error_message())
        })
    })
}
fn text(t: &TokenReference) -> String {
    t.token().to_string()
}
fn string_value(t: &TokenReference) -> Option<String> {
    match t.token().token_type() {
        TokenType::StringLiteral { literal, .. } => Some(literal.replace("\\\"", "\"").replace("\\'", "'").replace("\\\\", "\\")),
        _ => None,
    }
}

/// Understands `@name Foo`, `--@name = "Foo"` and `--@name : Foo`.
fn read_tag(line: &str) -> Option<(String, String)> {
    let l = line.trim().trim_start_matches(['-', '*', ' ', '\t']);
    let l = l.strip_prefix('@')?;
    let n = l.find(|c: char| !c.is_ascii_alphanumeric() && c != '_').unwrap_or(l.len());
    if n == 0 {
        return None;
    }
    let mut v = l[n..].trim();
    if let Some(r) = v.strip_prefix(['=', ':']) {
        v = r.trim();
    }
    for q in ['"', '\'', '`'] {
        if v.len() >= 2 && v.starts_with(q) && v.ends_with(q) {
            v = &v[1..v.len() - 1];
            break;
        }
    }
    Some((l[..n].to_ascii_lowercase(), v.to_string()))
}

/// The comment right above a piece of code: its tags, other lines, and where it starts.
fn doc_of(first: Option<&TokenReference>) -> (Tags, Vec<String>, Option<usize>) {
    let mut lines: Vec<String> = vec![];
    let mut start = None;
    if let Some(t) = first {
        let mut newlines = 0;
        for tr in t.leading_trivia() {
            let fresh = |start: &mut Option<usize>, lines: &mut Vec<String>, newlines: &mut i32| {
                // An empty line ends the comment that came before it.
                if *newlines > 1 {
                    lines.clear();
                    *start = None;
                }
                *newlines = 0;
                start.get_or_insert(tr.start_position().bytes());
            };
            match tr.token_type() {
                TokenType::MultiLineComment { comment, .. } => {
                    fresh(&mut start, &mut lines, &mut newlines);
                    lines.extend(comment.lines().map(|l| l.trim_end().to_string()));
                }
                TokenType::SingleLineComment { comment } => {
                    fresh(&mut start, &mut lines, &mut newlines);
                    lines.push(comment.trim_end().to_string());
                }
                TokenType::Whitespace { characters } => newlines += characters.matches('\n').count() as i32,
                _ => {}
            }
        }
        if newlines > 1 && !lines.iter().any(|l| read_tag(l).is_some()) {
            return (Tags::default(), vec![], None);
        }
    }
    let mut tags = Tags::default();
    let mut notes = vec![];
    for l in lines {
        match read_tag(&l) {
            Some((k, v)) => tags.set(&k, &v),
            None if l.trim().is_empty() => {}
            None => notes.push(l.trim().to_string()),
        }
    }
    (tags, notes, start)
}

/// Reads `Table[1]`, `Table["x"]` or `Table.x`.
fn key_of(var: &Var, table: &str) -> Option<Key> {
    let Var::Expression(e) = var else { return None };
    if !matches!(e.prefix(), Prefix::Name(t) if text(t) == table) {
        return None;
    }
    let mut s = e.suffixes();
    let (Some(Suffix::Index(i)), None) = (s.next(), s.next()) else { return None };
    match i {
        Index::Dot { name, .. } => Some(Key::Str(text(name))),
        Index::Brackets { expression, .. } => key_expr(expression),
        _ => None,
    }
}
fn key_expr(e: &Expression) -> Option<Key> {
    match e {
        Expression::Number(t) => text(t).parse().ok().map(Key::Num),
        Expression::String(t) => string_value(t).map(Key::Str),
        _ => None,
    }
}
fn returned(ast: &Ast) -> Option<&Expression> {
    match ast.nodes().last_stmt()? {
        LastStmt::Return(r) => r.returns().iter().next(),
        _ => None,
    }
}
fn var_name(e: &Expression) -> Option<String> {
    match e {
        Expression::Var(Var::Name(t)) => Some(text(t)),
        _ => None,
    }
}
fn span(n: &impl Node) -> Option<(usize, usize)> {
    n.range().map(|(a, b)| (a.bytes(), b.bytes()))
}

/// Finds an entry in one statement: (key, where its value starts and ends).
fn entry_in(stmt: &Stmt, table: &str, src: &str) -> Option<(Key, String)> {
    match stmt {
        Stmt::Assignment(a) if a.variables().len() == 1 && a.expressions().len() == 1 => {
            let key = key_of(a.variables().iter().next()?, table)?;
            let (s, e) = span(a.expressions().iter().next()?)?;
            Some((key, src[s..e].to_string()))
        }
        Stmt::FunctionDeclaration(f) => {
            let mut names = f.name().names().iter();
            let (t, k) = (names.next()?, names.next()?);
            if text(t) != table || names.next().is_some() || f.name().method_name().is_some() {
                return None;
            }
            let (s, _) = span(f.body())?;
            let (_, e) = span(f)?;
            Some((Key::Str(text(k)), format!("function{}", &src[s..e])))
        }
        _ => None,
    }
}

pub fn read(src: &str) -> Result<Module, String> {
    let ast = parse(src)?;
    let table = returned(&ast).and_then(var_name).ok_or("the file must end with `return` and the name of its table")?;
    let ret = ast.nodes().last_stmt().and_then(span).map_or(src.len(), |s| s.0);
    let mut m = Module { table, entries: vec![], ret };
    let mut blocks = vec![ast.nodes()];
    while let Some(b) = blocks.pop() {
        for st in b.stmts() {
            if let Stmt::Do(d) = st {
                blocks.push(d.block());
            }
            let (Some((key, _)), Some((s, e))) = (entry_in(st, &m.table, src), span(st)) else { continue };
            let (tags, notes, doc) = doc_of(st.tokens().next());
            let line = st.start_position().map_or(1, |p| p.line());
            m.entries.push(Entry { key, tags, notes, line, doc: doc.unwrap_or(s), code: s, end: e });
        }
    }
    m.entries.sort_by_key(|e| e.code);
    Ok(m)
}

/// Entries that are overwritten by a later one with the same key.
pub fn hidden(list: &[Entry]) -> Vec<&Entry> {
    list.iter().enumerate().filter(|(i, e)| list[i + 1..].iter().any(|x| x.key == e.key)).map(|x| x.1).collect()
}

fn doc_text(tags: &Tags, notes: &[String]) -> String {
    if tags.0.is_empty() && notes.is_empty() {
        return String::new();
    }
    let mut s = String::from("--[[\n");
    for n in notes {
        s += &format!("{}\n", n.replace("]]", ""));
    }
    for (k, v) in &tags.0 {
        s += &format!("@{k} {v}\n");
    }
    s + "]]\n"
}

fn find<'a>(m: &'a Module, key: &Key) -> Result<&'a Entry, String> {
    // If a key is used twice, Luau keeps the last one.
    m.entries.iter().rev().find(|e| e.key == *key).ok_or_else(|| format!("{}[{key}] is not in the file any more", m.table))
}

/// Changes the comment above one entry and returns the new file.
pub fn edit_tags(src: &str, key: &Key, f: impl FnOnce(&mut Tags)) -> Result<String, String> {
    let m = read(src)?;
    let e = find(&m, key)?;
    let mut t = e.tags.clone();
    f(&mut t);
    Ok(format!("{}{}{}", &src[..e.doc], doc_text(&t, &e.notes), &src[e.code..]))
}

/// Changes the tags of many entries in one go. `f` says if it changed something.
pub fn edit_each(src: &str, mut f: impl FnMut(&Key, &mut Tags) -> bool) -> Result<String, String> {
    let m = read(src)?;
    let mut out = src.to_string();
    // From the end, so the positions of the others stay right.
    for e in m.entries.iter().rev() {
        let mut t = e.tags.clone();
        if f(&e.key, &mut t) { out.replace_range(e.doc..e.code, &doc_text(&t, &e.notes)); }
    }
    Ok(out)
}

/// Swaps the code of one entry and changes its tags.
pub fn replace(src: &str, key: &Key, code: &str, f: impl FnOnce(&mut Tags)) -> Result<String, String> {
    let m = read(src)?;
    let e = find(&m, key)?;
    let mut t = e.tags.clone();
    f(&mut t);
    let k = match key { Key::Num(n) => n.to_string(), Key::Str(s) => format!("{s:?}") };
    Ok(format!("{}{}{}[{k}] = {}{}", &src[..e.doc], doc_text(&t, &e.notes), m.table, code.trim(), &src[e.end..]))
}

pub fn remove(src: &str, key: &Key) -> Result<String, String> {
    let m = read(src)?;
    let e = find(&m, key)?;
    Ok(format!("{}\n\n{}", src[..e.doc].trim_end(), src[e.end..].trim_start_matches([';', ' ', '\t', '\r', '\n'])))
}

/// For copies made in the app: "Robot" becomes "Robot #2", then "Robot #3".
pub fn unique_name(taken: &[String], name: &str) -> String {
    let same = |n: &str| taken.iter().any(|t| t.eq_ignore_ascii_case(n));
    if !same(name) {
        return name.to_string();
    }
    let base = match name.rsplit_once(" #") {
        Some((b, n)) if n.parse::<u32>().is_ok() => b,
        _ => name,
    };
    (2..).map(|i| format!("{base} #{i}")).find(|n| !same(n)).unwrap()
}

/// Something ready to be added to a module file.
#[derive(Clone, Debug, PartialEq)]
pub struct NewEntry {
    pub tags: Tags,
    /// A Luau expression that gives a function.
    pub code: String,
}

/// Adds entries at the end with the next free numbers. Names are only labels, so
/// two entries may share one.
/// Returns the new file and the new keys.
pub fn add(src: &str, new: &[NewEntry]) -> Result<(String, Vec<Key>), String> {
    let m = read(src)?;
    let mut next = m.entries.iter().filter_map(|e| if let Key::Num(n) = e.key { Some(n) } else { None }).max().unwrap_or(0) + 1;
    let mut keys = vec![];
    let mut out = src[..m.ret].trim_end().to_string();
    for n in new {
        let mut tags = n.tags.clone();
        let name = tags.get("name").unwrap_or("Untitled").to_string();
        // Name always goes first.
        tags.0.retain(|(k, _)| k != "name");
        tags.0.insert(0, ("name".into(), name));
        out += &format!("\n\n{}{}[{next}] = {}", doc_text(&tags, &[]), m.table, n.code.trim());
        keys.push(Key::Num(next));
        next += 1;
    }
    out += "\n\n";
    out += &src[m.ret..];
    Ok((out, keys))
}

/// The code of one entry, for making a copy.
pub fn copy_of(src: &str, key: &Key) -> Result<NewEntry, String> {
    let m = read(src)?;
    let e = find(&m, key)?;
    let ast = parse(src)?;
    let mut blocks = vec![ast.nodes()];
    while let Some(b) = blocks.pop() {
        for st in b.stmts() {
            if let Stmt::Do(d) = st { blocks.push(d.block()); }
            if let Some((_, code)) = entry_in(st, &m.table, src) {
                if span(st).is_some_and(|x| x.0 == e.code) {
                    let mut tags = e.tags.clone();
                    tags.set("name", &e.name());
                    tags.set("hotkey", "");
                    return Ok(NewEntry { tags, code });
                }
            }
        }
    }
    Err(format!("{key} was not found"))
}

/// Turns a voice file into entries. The file may return one function or a table of them.
pub fn read_import(src: &str, file_name: &str) -> Result<Vec<NewEntry>, String> {
    let ast = parse(src)?;
    let ret = returned(&ast).ok_or("the file must `return` a function, or a table of functions")?;
    let ret_at = ast.nodes().last_stmt().and_then(span).map_or(src.len(), |s| s.0);
    let stem = file_name.rsplit_once('.').map_or(file_name, |s| s.0).to_string();

    // Helper code above the return must come along, or the function would break.
    let wrap = |helpers: &str, code: &str| -> String {
        let h = helpers.trim();
        if h.is_empty() { return code.to_string(); }
        let body: String = h.lines().map(|l| if l.is_empty() { "\n".into() } else { format!("\t{l}\n") }).collect();
        format!("(function()\n{body}\n\treturn {code}\nend)()")
    };
    let slice = |e: &Expression| span(e).map(|(a, b)| src[a..b].to_string()).unwrap_or_default();
    let is_fn = |e: &Expression| !matches!(e, Expression::Number(_) | Expression::String(_) | Expression::Symbol(_) | Expression::TableConstructor(_));
    let code_before = |stop: usize| -> String {
        // Everything before `stop` that is real code, without the file's header comment.
        let first = ast.nodes().stmts().next().and_then(span).map_or(ret_at, |s| s.0);
        if first >= stop { String::new() } else { src[first..stop].to_string() }
    };
    let head = || -> Tags {
        // Tags at the top of the file, or right above the return.
        let first = ast.nodes().tokens().next().or_else(|| ast.nodes().last_stmt().and_then(|l| l.tokens().next()));
        let mut t = doc_of(first).0;
        if let Some(l) = ast.nodes().last_stmt() {
            for (k, v) in doc_of(l.tokens().next()).0 .0 { t.set(&k, &v); }
        }
        t
    };
    let named = |mut t: Tags, fallback: &str| { if t.get("name").is_none() { t.set("name", fallback); } t };

    match ret {
        Expression::TableConstructor(t) => {
            let helpers = code_before(ret_at);
            let mut out = vec![];
            for f in t.fields() {
                let (tok, key, value) = match f {
                    Field::ExpressionKey { key, value, .. } => (f.tokens().next(), key_expr(key), value),
                    Field::NameKey { key, value, .. } => (f.tokens().next(), Some(Key::Str(text(key))), value),
                    Field::NoKey(value) => (f.tokens().next(), None, value),
                    _ => continue,
                };
                if !is_fn(value) { return Err("every item in the returned table must be a function".into()); }
                let fallback = match key { Some(Key::Str(s)) => s, _ => format!("{stem} {}", out.len() + 1) };
                out.push(NewEntry { tags: named(doc_of(tok).0, &fallback), code: wrap(&helpers, &slice(value)) });
            }
            if out.is_empty() { return Err("the returned table is empty".into()); }
            Ok(out)
        }
        Expression::Var(Var::Name(n)) => {
            let table = text(n);
            let m = read(src)?;
            let mut helpers = String::new();
            let mut found = vec![];
            let mut is_table = false;
            for st in ast.nodes().stmts() {
                if let Some((key, code)) = entry_in(st, &table, src) {
                    found.push((key, doc_of(st.tokens().next()).0, code));
                    continue;
                }
                if let Stmt::LocalAssignment(l) = st {
                    let only = l.names().len() == 1 && text(l.names().iter().next().unwrap()) == table;
                    if only && matches!(l.expressions().iter().next(), Some(Expression::TableConstructor(t)) if t.fields().is_empty()) {
                        is_table = true;
                        continue;
                    }
                }
                if let Some((a, b)) = span(st) { helpers += &src[a..b]; helpers.push('\n'); }
            }
            if is_table {
                if found.is_empty() { return Err(format!("the table `{}` has no functions in it", m.table)); }
                return Ok(found.into_iter().enumerate().map(|(i, (k, t, code))| {
                    let fb = match k { Key::Str(s) => s, _ => format!("{stem} {}", i + 1) };
                    NewEntry { tags: named(t, &fb), code: wrap(&helpers, &code) }
                }).collect());
            }
            // `local function MyVoice() end return MyVoice`
            Ok(vec![NewEntry { tags: named(head(), &stem), code: wrap(&code_before(ret_at), &table) }])
        }
        e if is_fn(e) => Ok(vec![NewEntry { tags: named(head(), &stem), code: wrap(&code_before(ret_at), &slice(e)) }]),
        _ => Err("the file must `return` a function, or a table of functions".into()),
    }
}
