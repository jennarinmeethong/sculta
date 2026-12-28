//! What each top-level Sculta-Pipe statement reads and changes, found from its tokens alone.
//!
//! Nothing is evaluated, so types are unknown: a [`Read`] is a name that the evaluator may look
//! up, and [`Read::certain`] tells whether it always does. Scoping, lazy operands (`and`, `or`,
//! `a if c else b`) and keyword arguments follow `pipeline::Parser`.

use crate::pipeline::{is_bare_selector_kw, is_reserved_constant, tokenize, Tok, MAX_PARSE_DEPTH};
use std::collections::HashSet;

/// How a statement refers to a name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReadKind {
    /// `name`: a variable, part or `def`.
    Value,
    /// `name(...)` or `| name(...)`: a `def`, else a built-in.
    Call,
    /// `"name"`: a `def` when passed as `fn="name"`, else plain text.
    Text,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Read {
    pub name: String,
    pub line: usize,
    pub kind: ReadKind,
    /// False when evaluation can skip this read, such as an untaken branch or an empty loop.
    pub certain: bool,
    /// Loop variables and parameters in scope, which hide variables with the same name.
    pub bound: Vec<String>,
}

/// A change or lookup that names alone do not show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// `del("name")`.
    Delete(String),
    /// `inst(...)` places instances under this name.
    Instance(String),
    /// The result depends on every part made so far, such as `connected()`.
    ReadsAll,
    /// Later geometry depends on this statement, such as `chord_tol(...)`.
    Global,
    /// May read or change anything; the text says why.
    Unknown(String),
}

#[derive(Debug, Clone, Default)]
pub struct Body {
    pub reads: Vec<Read>,
    pub effects: Vec<Effect>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatementKind {
    Assign,
    Def,
    Assert,
    Expr,
}

#[derive(Debug, Clone)]
pub struct Statement {
    pub kind: StatementKind,
    pub line: usize,
    /// Name given a value by `name = ...` or `def name(...) = ...`.
    pub target: Option<String>,
    /// Happens when the statement runs.
    pub now: Body,
    /// Happens when a function made here is called, with the values of that moment.
    pub later: Body,
}

/// Bare words such as `top` or `x` that mean themselves unless a variable has the name.
pub fn is_selector_word(name: &str) -> bool {
    is_bare_selector_kw(name)
}

/// Describe every top-level statement of a Sculta-Pipe script, in order.
///
/// Fails only on text the evaluator also rejects, such as an unclosed bracket.
pub fn statements(src: &str) -> Result<Vec<Statement>, String> {
    let toks = tokenize(src.strip_prefix('\u{feff}').unwrap_or(src))?;
    let mut out = Vec::new();
    for stmt in toks.split(|(t, _)| matches!(t, Tok::Newline | Tok::Eof)) {
        if !stmt.is_empty() {
            out.push(Walker::new(stmt).statement()?);
        }
    }
    Ok(out)
}

fn is_keyword(id: &str) -> bool {
    matches!(id, "if" | "else" | "for" | "in" | "and" | "or" | "not")
}

#[derive(Clone)]
struct Scope {
    bound: Vec<String>,
    certain: bool,
    in_lambda: bool,
}

impl Scope {
    fn maybe(&self) -> Self {
        Self {
            certain: false,
            ..self.clone()
        }
    }
}

type ReadKey = (String, ReadKind, bool, Vec<String>, bool);

struct Walker<'a> {
    toks: &'a [(Tok, usize)],
    depth: usize,
    now: Body,
    later: Body,
    seen: HashSet<ReadKey>,
}

/// One call argument: its keyword, if any, and its token range.
struct Arg<'a> {
    key: Option<&'a str>,
    lo: usize,
    hi: usize,
}

impl<'a> Walker<'a> {
    fn new(toks: &'a [(Tok, usize)]) -> Self {
        Self {
            toks,
            depth: 0,
            now: Body::default(),
            later: Body::default(),
            seen: HashSet::new(),
        }
    }

    fn tok(&self, i: usize) -> Option<&'a Tok> {
        self.toks.get(i).map(|(t, _)| t)
    }

    fn ident(&self, i: usize) -> Option<&'a str> {
        match self.tok(i) {
            Some(Tok::Ident(s)) => Some(s),
            _ => None,
        }
    }

    fn statement(mut self) -> Result<Statement, String> {
        let line = self.toks[0].1;
        let end = self.toks.len();
        let scope = Scope {
            bound: Vec::new(),
            certain: true,
            in_lambda: false,
        };
        let assigns = matches!(self.tok(1), Some(Tok::Eq));
        let (kind, target) = match self.ident(0) {
            Some("def") if !assigns => {
                let name = self.def(&scope)?;
                // The body runs at each call, not here.
                let body = std::mem::take(&mut self.now);
                self.later.reads.extend(body.reads);
                self.later.effects.extend(body.effects);
                (StatementKind::Def, Some(name))
            }
            Some("assert") if !assigns => {
                self.list(1, end, &scope)?;
                (StatementKind::Assert, None)
            }
            Some(name) if assigns => {
                self.expr(2, end, &scope)?;
                if is_keyword(name) {
                    let why = format!("'{name}' is also a keyword");
                    self.now.effects.push(Effect::Unknown(why));
                }
                (StatementKind::Assign, Some(name.to_string()))
            }
            _ => {
                self.expr(0, end, &scope)?;
                (StatementKind::Expr, None)
            }
        };
        Ok(Statement {
            kind,
            line,
            target,
            now: self.now,
            later: self.later,
        })
    }

    /// `def name(p, q=default) = body`; returns the name.
    fn def(&mut self, scope: &Scope) -> Result<String, String> {
        let line = self.toks[0].1;
        let bad = || format!("line {line}: expected 'def name(...) = ...'");
        let name = self.ident(1).ok_or_else(bad)?.to_string();
        if !matches!(self.tok(2), Some(Tok::LParen)) {
            return Err(bad());
        }
        let close = self.closing(2, self.toks.len())?;
        if !matches!(self.tok(close + 1), Some(Tok::Eq)) {
            return Err(bad());
        }
        let mut inner = scope.clone();
        for (lo, hi) in self.split(3, close) {
            let param = self.ident(lo).ok_or_else(bad)?;
            if matches!(self.tok(lo + 1), Some(Tok::Eq)) {
                self.expr(lo + 2, hi, &inner.maybe())?;
            }
            inner.bound.push(param.to_string());
        }
        self.expr(close + 2, self.toks.len(), &inner)?;
        Ok(name)
    }

    /// Index of the bracket that closes the one at `open`.
    fn closing(&self, open: usize, hi: usize) -> Result<usize, String> {
        let mut depth = 0usize;
        for (i, (t, _)) in self.toks.iter().enumerate().take(hi).skip(open) {
            match t {
                Tok::LParen | Tok::LBracket => depth += 1,
                Tok::RParen | Tok::RBracket => {
                    depth -= 1;
                    if depth == 0 {
                        return Ok(i);
                    }
                }
                _ => {}
            }
        }
        Err(format!("line {}: unclosed bracket", self.toks[open].1))
    }

    /// First index in `lo..hi` outside nested brackets that satisfies `stop`.
    fn find(&self, lo: usize, hi: usize, stop: impl Fn(&Tok) -> bool) -> Option<usize> {
        let mut depth = 0usize;
        for (i, (t, _)) in self.toks.iter().enumerate().take(hi).skip(lo) {
            if depth == 0 && stop(t) {
                return Some(i);
            }
            match t {
                Tok::LParen | Tok::LBracket => depth += 1,
                Tok::RParen | Tok::RBracket => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
        None
    }

    /// Non-empty ranges between the commas and slice colons of `lo..hi`.
    fn split(&self, mut lo: usize, hi: usize) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        while lo < hi {
            let end = self
                .find(lo, hi, |t| matches!(t, Tok::Comma | Tok::Colon))
                .unwrap_or(hi);
            if end > lo {
                out.push((lo, end));
            }
            lo = end + 1;
        }
        out
    }

    fn args(&self, lo: usize, hi: usize) -> Vec<Arg<'a>> {
        self.split(lo, hi)
            .into_iter()
            .map(|(lo, hi)| match self.ident(lo) {
                Some(k) if matches!(self.tok(lo + 1), Some(Tok::Eq)) => Arg {
                    key: Some(k),
                    lo: lo + 2,
                    hi,
                },
                _ => Arg { key: None, lo, hi },
            })
            .collect()
    }

    fn list(&mut self, lo: usize, hi: usize, scope: &Scope) -> Result<(), String> {
        for arg in self.args(lo, hi) {
            self.expr(arg.lo, arg.hi, scope)?;
        }
        Ok(())
    }

    fn read(&mut self, name: &str, line: usize, kind: ReadKind, scope: &Scope) {
        let mut push = |body: &mut Body, certain: bool, later: bool| {
            let key = (name.into(), kind, certain, scope.bound.clone(), later);
            if self.seen.insert(key) {
                body.reads.push(Read {
                    name: name.into(),
                    line,
                    kind,
                    certain,
                    bound: scope.bound.clone(),
                });
            }
        };
        // The call that receives a lambda may run it at once, or the statement may only store it.
        push(&mut self.now, scope.certain && !scope.in_lambda, false);
        if scope.in_lambda {
            push(&mut self.later, scope.certain, true);
        }
    }

    fn effect(&mut self, effect: Effect, scope: &Scope) {
        let effect = match effect {
            Effect::Delete(name) if !scope.certain || scope.in_lambda => {
                Effect::Unknown(format!("may delete '{name}'"))
            }
            other => other,
        };
        if scope.in_lambda {
            self.later.effects.push(effect.clone());
        }
        self.now.effects.push(effect);
    }

    /// Walk one expression that has no top-level commas.
    fn expr(&mut self, lo: usize, hi: usize, scope: &Scope) -> Result<(), String> {
        self.depth += 1;
        if self.depth > MAX_PARSE_DEPTH {
            return Err(format!(
                "line {}: expression nesting exceeds limit ({MAX_PARSE_DEPTH})",
                self.toks[lo.min(self.toks.len() - 1)].1
            ));
        }
        let word = |w: &'static str| move |t: &Tok| matches!(t, Tok::Ident(s) if s == w);
        let ternary = self.find(lo, hi, word("if")).filter(|&i| i > lo);
        let res = match ternary.and_then(|i| Some((i, self.find(i, hi, word("else"))?))) {
            Some((if_pos, else_pos)) => {
                let maybe = scope.maybe();
                self.expr(if_pos + 1, else_pos, scope)
                    .and_then(|()| self.expr(lo, if_pos, &maybe))
                    .and_then(|()| self.expr(else_pos + 1, hi, &maybe))
            }
            None => self.operands(lo, hi, scope),
        };
        self.depth -= 1;
        res
    }

    fn operands(&mut self, lo: usize, hi: usize, scope: &Scope) -> Result<(), String> {
        let mut scope = scope.clone();
        let mut i = lo;
        while i < hi {
            let line = self.toks[i].1;
            match &self.toks[i].0 {
                Tok::LParen => {
                    if let Some((params, body)) = self.paren_lambda(i + 1, hi) {
                        i = self.lambda(params, body, hi, &scope)?;
                        continue;
                    }
                    let close = self.closing(i, hi)?;
                    self.list(i + 1, close, &scope)?;
                    i = close;
                }
                Tok::LBracket => {
                    let close = self.closing(i, hi)?;
                    let stop = |t: &Tok| matches!(t, Tok::Comma) || is_word(t, "for");
                    match self.find(i + 1, close, stop) {
                        Some(f) if is_word(&self.toks[f].0, "for") => {
                            self.comprehension(i + 1, f, close, &scope)?;
                        }
                        _ => self.list(i + 1, close, &scope)?,
                    }
                    i = close;
                }
                Tok::Str(s) => self.read(s, line, ReadKind::Text, &scope),
                Tok::Ident(id) => {
                    let called = matches!(self.tok(i + 1), Some(Tok::LParen)) && i + 1 < hi;
                    let piped = i > 0 && matches!(self.tok(i - 1), Some(Tok::Pipe));
                    if matches!(self.tok(i + 1), Some(Tok::Arrow)) {
                        i = self.lambda(vec![id.clone()], i + 2, hi, &scope)?;
                        continue;
                    } else if piped || called {
                        self.read(id, line, ReadKind::Call, &scope);
                        if called {
                            let close = self.closing(i + 1, hi)?;
                            self.list(i + 2, close, &scope)?;
                            if !piped {
                                self.call_effects(id, i + 2, close, line, &scope);
                            }
                            i = close;
                        }
                    } else if matches!(id.as_str(), "and" | "or") {
                        scope.certain = false;
                    } else if !is_keyword(id) && !is_reserved_constant(id) {
                        self.read(id, line, ReadKind::Value, &scope);
                    }
                }
                _ => {}
            }
            i += 1;
        }
        Ok(())
    }

    /// `p, q) -> body` right after an opening parenthesis: the parameters and the body's start.
    fn paren_lambda(&self, start: usize, hi: usize) -> Option<(Vec<String>, usize)> {
        let close = (start..hi).find(|&i| !matches!(self.toks[i].0, Tok::Ident(_) | Tok::Comma))?;
        if !matches!(self.toks[close].0, Tok::RParen)
            || !matches!(self.tok(close + 1), Some(Tok::Arrow))
        {
            return None;
        }
        let params = (start..close).filter_map(|i| self.ident(i).map(str::to_string));
        Some((params.collect(), close + 2))
    }

    /// Walk a lambda body and return the index after it.
    fn lambda(
        &mut self,
        params: Vec<String>,
        body: usize,
        hi: usize,
        scope: &Scope,
    ) -> Result<usize, String> {
        let end = self
            .find(body, hi, |t| matches!(t, Tok::Comma | Tok::Pipe))
            .unwrap_or(hi);
        let mut inner = scope.clone();
        inner.bound.extend(params);
        inner.in_lambda = true;
        self.expr(body, end, &inner)?;
        Ok(end)
    }

    /// `body for a, b in iter if cond for ...` up to the closing bracket.
    fn comprehension(
        &mut self,
        body: usize,
        first_for: usize,
        close: usize,
        scope: &Scope,
    ) -> Result<(), String> {
        let clause = |t: &Tok| is_word(t, "for") || is_word(t, "if");
        let mut inner = scope.clone();
        let mut pos = first_for;
        while pos < close {
            let end = self.find(pos + 1, close, clause).unwrap_or(close);
            if is_word(&self.toks[pos].0, "for") {
                let line = self.toks[pos].1;
                let in_pos = self
                    .find(pos + 1, end, |t| is_word(t, "in"))
                    .ok_or_else(|| format!("line {line}: expected 'in' after 'for'"))?;
                self.expr(in_pos + 1, end, &inner)?;
                let targets = (pos + 1..in_pos).filter_map(|i| self.ident(i).map(str::to_string));
                inner.bound.extend(targets);
                // Everything after the first iterable is skipped when it is empty.
                inner.certain = false;
            } else {
                self.expr(pos + 1, end, &inner)?;
            }
            pos = end;
        }
        self.expr(body, first_for, &inner)
    }

    fn call_effects(&mut self, name: &str, lo: usize, hi: usize, line: usize, scope: &Scope) {
        let args = self.args(lo, hi);
        let positional = |n: usize| args.iter().filter(|a| a.key.is_none()).nth(n);
        let arg = |keys: &[&str], n: usize| {
            args.iter()
                .find(|a| a.key.is_some_and(|k| keys.contains(&k)))
                .or_else(|| positional(n))
        };
        let single = |a: &Arg| (a.hi == a.lo + 1).then(|| &self.toks[a.lo].0);
        let text = |a: Option<&Arg>| match a.and_then(single) {
            Some(Tok::Str(s)) => Some(s.clone()),
            _ => None,
        };
        let mut parts = Vec::new();
        let effect = match name {
            "include" | "undo" | "rollback" => Some(Effect::Unknown(format!("{name}()"))),
            "chord_tol" => Some(Effect::Global),
            "del" | "remove" => Some(match text(arg(&["name", "tag"], 0)) {
                Some(part) => Effect::Delete(part),
                None => Effect::Unknown(format!("{name}() with a computed name")),
            }),
            "connected" if arg(&["part", "p"], 0).is_none() => Some(Effect::ReadsAll),
            "group" => {
                let list = arg(&["parts", "children"], 1);
                let toks = list.map_or(&[][..], |a| &self.toks[a.lo..a.hi]);
                let literal = toks.iter().all(|(t, _)| {
                    matches!(
                        t,
                        Tok::Str(_)
                            | Tok::Comma
                            | Tok::LBracket
                            | Tok::RBracket
                            | Tok::LParen
                            | Tok::RParen
                    )
                });
                parts.extend(toks.iter().filter_map(|(t, _)| match t {
                    Tok::Str(s) => Some(s.clone()),
                    _ => None,
                }));
                (!literal).then_some(Effect::ReadsAll)
            }
            "anchor" | "decal_anchor" => {
                let on_mesh =
                    positional(0).is_some_and(|a| !matches!(single(a), Some(Tok::Str(_))));
                let part = text(args.iter().find(|a| a.key == Some("part")));
                let known = on_mesh || part.is_some();
                parts.extend(part);
                (!known).then_some(Effect::ReadsAll)
            }
            "inst" | "instance" => match args.iter().find(|a| a.key == Some("name")) {
                Some(a) => text(Some(a)).map(Effect::Instance),
                None => {
                    let proto = positional(0)
                        .or_else(|| args.iter().find(|a| a.key == Some("part")))
                        .or_else(|| args.iter().find(|a| a.key == Some("proto")));
                    let name = match proto.and_then(single) {
                        Some(Tok::Ident(id)) => id.trim_start_matches('_'),
                        _ => "",
                    };
                    let name = if name.is_empty() { "inst" } else { name };
                    Some(Effect::Instance(name.to_string()))
                }
            },
            _ => None,
        };
        // Parts named by text are looked up in the scene, so loop variables cannot hide them.
        let scene = Scope {
            bound: Vec::new(),
            ..scope.maybe()
        };
        for part in parts {
            self.read(&part, line, ReadKind::Value, &scene);
        }
        if let Some(effect) = effect {
            self.effect(effect, scope);
        }
    }
}

fn is_word(t: &Tok, word: &str) -> bool {
    matches!(t, Tok::Ident(s) if s == word)
}
