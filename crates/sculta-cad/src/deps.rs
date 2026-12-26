//! Which statements of a `.sculta` script depend on which, for reporting only.
//!
//! The graph answers "what does this parameter affect?" and explains names that are read before
//! they are assigned, including cycles. Regeneration always runs the whole script, so a gap in
//! the graph can make a report incomplete but never the geometry wrong.

use sculta_lang::analysis::{
    is_selector_word, statements, Effect, Read, ReadKind, Statement, StatementKind,
};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashSet, VecDeque};

/// Function bodies followed per statement before the statement counts as not analyzable.
const MAX_EXPANSIONS: usize = 4096;

/// One top-level statement and the statements whose results it uses.
#[derive(Debug, Clone, Serialize)]
pub struct StatementDeps {
    pub line: usize,
    /// `assign`, `def`, `assert` or `expr`.
    pub kind: &'static str,
    /// Name this statement gives a value.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Names of instances placed by `inst(...)`, when written as text.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub instances: Vec<String>,
    /// Indices into [`DependencyReport::statements`].
    pub depends_on: BTreeSet<usize>,
}

/// A name read before the script assigns it. In a fresh scene the script fails here; in a
/// session that still holds an older value it silently uses that value.
#[derive(Debug, Clone, Serialize)]
pub struct OrderProblem {
    pub name: String,
    pub read_line: usize,
    pub assigned_line: usize,
    /// False when evaluation may skip the read, such as in an untaken branch.
    pub certain: bool,
    /// Names from the reader back to itself, such as `a, b, a`; empty if only the order is wrong.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cycle: Vec<String>,
}

impl std::fmt::Display for OrderProblem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self {
            name,
            read_line,
            assigned_line,
            cycle,
            ..
        } = self;
        write!(
            f,
            "line {read_line} reads '{name}', which is not assigned until line {assigned_line}"
        )?;
        if cycle.is_empty() {
            write!(f, "; move the assignment up")
        } else {
            write!(
                f,
                "; the values depend on each other: {}",
                cycle.join(" -> ")
            )
        }
    }
}

/// A name or statement the report wants to point at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Located {
    pub line: usize,
    pub text: String,
}

/// Dependency graph of a script; see [`analyze_dependencies`].
#[derive(Debug, Clone, Serialize)]
pub struct DependencyReport {
    pub statements: Vec<StatementDeps>,
    pub order_problems: Vec<OrderProblem>,
    /// Names that are always read but that no statement assigns.
    pub undefined: Vec<Located>,
    /// Statements that may read or change anything, such as `include(...)`. Each one counts as
    /// depending on everything before it, and everything after it depends on it.
    pub not_analyzed: Vec<Located>,
    /// Statement that gives each name its last value.
    #[serde(skip)]
    last: BTreeMap<String, usize>,
}

/// What changes when a named value changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Impact {
    /// Other names whose last value is affected, and all affected instances. Types are unknown here, so keep
    /// only those in `scene.part_names()` to get parts.
    pub names: BTreeSet<String>,
    /// Lines of the affected statements.
    pub lines: BTreeSet<usize>,
    /// False when a statement that cannot be analyzed is affected, so names may be missing.
    pub complete: bool,
}

impl DependencyReport {
    /// Everything that depends on `name`, or `None` if the script never assigns it.
    pub fn affected_by(&self, name: &str) -> Option<Impact> {
        let mut users = vec![Vec::new(); self.statements.len()];
        for (i, s) in self.statements.iter().enumerate() {
            for &d in &s.depends_on {
                users[d].push(i);
            }
        }
        let seeds: Vec<usize> = (0..self.statements.len())
            .filter(|&i| self.statements[i].name.as_deref() == Some(name))
            .collect();
        if seeds.is_empty() {
            return None;
        }
        let mut hit: BTreeSet<usize> = seeds.iter().copied().collect();
        let mut queue = seeds;
        while let Some(i) = queue.pop() {
            queue.extend(users[i].iter().copied().filter(|&u| hit.insert(u)));
        }
        let lines: BTreeSet<usize> = hit.iter().map(|&i| self.statements[i].line).collect();
        let assigned = self.last.iter().filter(|(_, i)| hit.contains(i));
        let placed = hit.iter().flat_map(|&i| &self.statements[i].instances);
        Some(Impact {
            names: assigned
                .map(|(n, _)| n)
                .filter(|n| *n != name)
                .chain(placed)
                .cloned()
                .collect(),
            complete: !self.not_analyzed.iter().any(|n| lines.contains(&n.line)),
            lines,
        })
    }

    /// First name that is always read before it is assigned.
    pub fn first_error(&self) -> Option<&OrderProblem> {
        self.order_problems.iter().find(|p| p.certain)
    }
}

/// Build the dependency graph of a Sculta-Pipe script without evaluating it.
///
/// `Err` carries a syntax error that evaluation reports too.
pub fn analyze_dependencies(script: &str) -> Result<DependencyReport, String> {
    let stmts = statements(script)?;
    let mut graph = Graph {
        stmts: &stmts,
        values: BTreeMap::new(),
        defs: BTreeMap::new(),
        barrier: None,
        global: None,
        links: vec![BTreeSet::new(); stmts.len()],
        early: Vec::new(),
        undefined: Vec::new(),
        not_analyzed: Vec::new(),
        holds: vec![BTreeSet::new(); stmts.len()],
    };
    let mut out = Vec::with_capacity(stmts.len());
    for i in 0..stmts.len() {
        out.push(graph.add(i));
    }
    Ok(DependencyReport {
        order_problems: graph.order_problems(),
        statements: out,
        undefined: graph.undefined,
        not_analyzed: graph.not_analyzed,
        last: graph.values,
    })
}

/// A read of a name whose first assignment comes later (or is this same statement).
struct EarlyRead {
    reader: usize,
    line: usize,
    assigned: usize,
    name: String,
    certain: bool,
}

struct Graph<'a> {
    stmts: &'a [Statement],
    /// Statement that last assigned each variable or part.
    values: BTreeMap<String, usize>,
    /// Statement that last defined each `def`, which has its own namespace.
    defs: BTreeMap<String, usize>,
    /// Last statement that could not be analyzed.
    barrier: Option<usize>,
    /// Last statement that changes how later geometry is built.
    global: Option<usize>,
    /// Dependencies that come from a name, used to describe cycles.
    links: Vec<BTreeSet<usize>>,
    early: Vec<EarlyRead>,
    undefined: Vec<Located>,
    not_analyzed: Vec<Located>,
    /// Statements whose function bodies the value of each statement may contain.
    holds: Vec<BTreeSet<usize>>,
}

/// Work on one statement.
struct Visit {
    stmt: usize,
    line: usize,
    effects: Vec<Effect>,
    expanded: HashSet<(usize, BTreeSet<String>, bool)>,
}

impl Graph<'_> {
    fn add(&mut self, i: usize) -> StatementDeps {
        let stmts = self.stmts;
        let stmt = &stmts[i];
        let mut visit = Visit {
            stmt: i,
            line: stmt.line,
            effects: stmt.now.effects.clone(),
            expanded: HashSet::new(),
        };
        for read in &stmt.now.reads {
            self.resolve(read, &BTreeSet::new(), true, &mut visit);
        }
        if visit.expanded.len() >= MAX_EXPANSIONS {
            let why = "too many nested function calls".to_string();
            visit.effects.push(Effect::Unknown(why));
        }

        let changes_scene = !visit.effects.is_empty();
        let mut deps = self.links[i].clone();
        deps.extend(self.barrier);
        deps.extend(self.global);
        let mut instances = Vec::new();
        let mut unknown = None;
        for effect in visit.effects {
            match effect {
                Effect::Delete(name) => {
                    if let Some(d) = self.values.remove(&name) {
                        deps.insert(d);
                    }
                }
                Effect::Instance(name) => instances.push(name),
                // Statements before the last barrier are already behind it.
                Effect::ReadsAll => deps.extend(self.barrier.unwrap_or(0)..i),
                Effect::Global => self.global = Some(i),
                Effect::Unknown(why) => {
                    deps.extend(self.barrier.unwrap_or(0)..i);
                    unknown.get_or_insert(why);
                }
            }
        }
        if let Some(text) = unknown {
            self.barrier = Some(i);
            let line = stmt.line;
            self.not_analyzed.push(Located { line, text });
        }

        let kind = match stmt.kind {
            StatementKind::Assign => "assign",
            StatementKind::Def => "def",
            StatementKind::Assert => "assert",
            StatementKind::Expr => "expr",
        };
        if !stmt.later.reads.is_empty() || !stmt.later.effects.is_empty() {
            self.holds[i].insert(i);
        }
        match (&stmt.target, stmt.kind) {
            (Some(name), StatementKind::Def) => {
                self.defs.insert(name.clone(), i);
            }
            (Some(name), _) => {
                self.values.insert(name.clone(), i);
            }
            // A lone mesh expression becomes the part `result` if the scene has no part yet.
            (None, StatementKind::Expr) if !changes_scene => {
                self.values.entry("result".into()).or_insert(i);
            }
            (None, _) => {}
        }
        StatementDeps {
            line: stmt.line,
            kind,
            name: stmt.target.clone(),
            instances,
            depends_on: deps,
        }
    }

    /// Follow one read made by the visited statement, directly or inside a function it calls.
    fn resolve(&mut self, read: &Read, outer: &BTreeSet<String>, certain: bool, v: &mut Visit) {
        let certain = certain && read.certain;
        let name = &read.name;
        // Functions see the loop variables and parameters of whoever calls them.
        let scope = || outer.iter().chain(&read.bound).cloned().collect();
        let found = match read.kind {
            ReadKind::Value if outer.contains(name) || read.bound.contains(name) => return,
            ReadKind::Value => self.values.get(name).or_else(|| self.defs.get(name)),
            ReadKind::Call | ReadKind::Text => self.defs.get(name),
        };
        let Some(&dep) = found else {
            self.unresolved(read, certain, v);
            return;
        };
        self.links[v.stmt].insert(dep);
        if read.kind == ReadKind::Call {
            self.expand(dep, scope(), certain, v);
            return;
        }
        // The value may be a function, or a list of them, that this statement calls.
        for body in self.holds[dep].clone() {
            self.expand(body, scope(), false, v);
            if self.stmts[v.stmt].kind == StatementKind::Assign {
                self.holds[v.stmt].insert(body);
            }
        }
    }

    fn expand(&mut self, body: usize, scope: BTreeSet<String>, certain: bool, v: &mut Visit) {
        if v.expanded.len() >= MAX_EXPANSIONS || !v.expanded.insert((body, scope.clone(), certain))
        {
            return;
        }
        let stmts = self.stmts;
        let later = &stmts[body].later;
        for effect in &later.effects {
            v.effects.push(match effect {
                Effect::Delete(name) => Effect::Unknown(format!("a function deletes '{name}'")),
                other => other.clone(),
            });
        }
        for read in &later.reads {
            self.resolve(read, &scope, certain, v);
        }
    }

    fn unresolved(&mut self, read: &Read, certain: bool, v: &Visit) {
        // `top` or `x` means itself here, and a statement such as `include` may define anything.
        if self.barrier.is_some() || read.kind == ReadKind::Text || is_selector_word(&read.name) {
            return;
        }
        let assigned = self.stmts[v.stmt..].iter().position(|s| {
            s.target.as_ref() == Some(&read.name)
                && (read.kind == ReadKind::Value || s.kind == StatementKind::Def)
        });
        if let Some(offset) = assigned {
            self.early.push(EarlyRead {
                reader: v.stmt,
                line: v.line,
                assigned: v.stmt + offset,
                name: read.name.clone(),
                certain,
            });
        } else if certain && read.kind == ReadKind::Value {
            let found = Located {
                line: v.line,
                text: read.name.clone(),
            };
            if !self.undefined.contains(&found) {
                self.undefined.push(found);
            }
        }
    }

    fn order_problems(&self) -> Vec<OrderProblem> {
        let mut links = self.links.clone();
        for e in &self.early {
            links[e.reader].insert(e.assigned);
        }
        let mut out: Vec<OrderProblem> = Vec::new();
        for e in &self.early {
            let assigned_line = self.stmts[e.assigned].line;
            let same = |p: &&mut OrderProblem| {
                p.name == e.name && p.read_line == e.line && p.assigned_line == assigned_line
            };
            if let Some(known) = out.iter_mut().find(same) {
                known.certain |= e.certain;
                continue;
            }
            out.push(OrderProblem {
                name: e.name.clone(),
                read_line: e.line,
                assigned_line,
                certain: e.certain,
                cycle: self.cycle(&links, e),
            });
        }
        out
    }

    /// Shortest way from the assignment back to the statement that read it too early.
    fn cycle(&self, links: &[BTreeSet<usize>], e: &EarlyRead) -> Vec<String> {
        let mut from = BTreeMap::from([(e.assigned, e.assigned)]);
        let mut queue = VecDeque::from([e.assigned]);
        while let Some(i) = queue.pop_front() {
            if i == e.reader {
                break;
            }
            for &d in &links[i] {
                from.entry(d).or_insert_with(|| {
                    queue.push_back(d);
                    i
                });
            }
        }
        if !from.contains_key(&e.reader) {
            return Vec::new();
        }
        let mut path = vec![e.reader];
        let mut at = e.reader;
        while at != e.assigned {
            at = from[&at];
            path.push(at);
        }
        path.push(e.reader);
        path.reverse();
        path.iter()
            .map(|&i| self.stmts[i].target.clone().unwrap_or_default())
            .collect()
    }
}
