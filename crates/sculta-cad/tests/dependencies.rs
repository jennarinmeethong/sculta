//! Dependency graph of parametric scripts: what a parameter affects, and values that need
//! each other.

use sculta_cad::{analyze_dependencies, eval_with_params, DependencyReport};
use sculta_core::Scene;
use sculta_lang::{eval_script, Dialect};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn graph(script: &str) -> DependencyReport {
    analyze_dependencies(script).expect("analyzable script")
}

/// Names affected by `name`, space separated.
fn affected(script: &str, name: &str) -> String {
    let impact = graph(script).affected_by(name).expect("assigned name");
    impact.names.into_iter().collect::<Vec<_>>().join(" ")
}

/// `name:certain:cycle` for each order problem.
fn problems(script: &str) -> Vec<String> {
    let list = graph(script).order_problems;
    list.iter()
        .map(|p| format!("{}:{}:{}", p.name, p.certain, p.cycle.join(">")))
        .collect()
}

#[test]
fn values_that_need_each_other_are_a_cycle() {
    let script = "a = b + 1\nb = a + 1\np = box(a, b, 1)";
    assert_eq!(problems(script), ["b:true:a>b>a"]);
    let first = graph(script).first_error().expect("problem").to_string();
    assert_eq!(
        first,
        "line 1 reads 'b', which is not assigned until line 2; \
         the values depend on each other: a -> b -> a"
    );
    assert_eq!(
        problems("a = b + 1\nb = c + 1\nc = a + 1"),
        ["b:true:a>b>c>a", "c:true:b>c>a>b"]
    );
    assert_eq!(problems("a = a + 1"), ["a:true:a>a"]);
}

#[test]
fn wrong_order_without_a_cycle_is_reported_as_order() {
    assert_eq!(problems("a = b + 1\nb = 2"), ["b:true:"]);
    // The later include depends on everything, which is not a cycle through names.
    assert_eq!(
        problems("a = b + 1\ninclude(\"l.sculta\")\nb = 2"),
        ["b:true:"]
    );
}

#[test]
fn failed_parametric_evaluation_explains_the_cycle() {
    let script = "w = 5\na = b + w\nb = a + 1\np = box(a, b, 1)\n";
    let overrides = BTreeMap::from([("w".to_string(), 6.0)]);
    let err = eval_with_params(script, &overrides, true, false)
        .expect_err("cycle")
        .to_string();
    assert!(err.contains("a -> b -> a"), "{err}");
}

#[test]
fn reassignment_uses_the_value_of_that_moment() {
    let script = "w = 1\nh = 2\na = box(w, 1, 1)\nb = a | move(5, 0, 0)\n\
                  a = a | cut(box(h, 1, 1))\nc = a | move(9, 0, 0)";
    assert!(problems(script).is_empty());
    assert_eq!(affected(script, "w"), "a b c");
    assert_eq!(affected(script, "h"), "a c");
    // A value that is replaced outright no longer matters.
    assert_eq!(
        affected("w = 1\np = box(w, 1, 1)\np = box(2, 2, 2)", "w"),
        ""
    );
}

#[test]
fn def_reads_its_free_names_where_it_is_called() {
    let script = "def post(x, r=rad0) = cyl(r, high, at=(x, 0, 0))\n\
                  rad0 = 1\nhigh = 5\nother = 3\np = post(other)\nq = box(1, 1, 1)";
    assert!(problems(script).is_empty());
    assert_eq!(affected(script, "high"), "p");
    assert_eq!(affected(script, "rad0"), "p");
    assert_eq!(affected(script, "other"), "p");
    // Called too early, through another def.
    let early = "def f() = w\ndef g() = f() + 1\na = g()\nw = 2";
    assert_eq!(problems(early), ["w:true:"]);
    // A default that the call replaces is never read.
    assert_eq!(problems("def f(r=w) = r\na = f(1)\nw = 2"), ["w:false:"]);
    // Recursion must end.
    assert_eq!(affected("w = 1\ndef f(n) = f(n - w)\na = f(3)", "w"), "a");
}

#[test]
fn loop_variables_and_parameters_hide_variables() {
    let script = "i = 7\nn = 3\nstep = 2\n\
                  p = union([box(1, 1, 1, at=(i * step, 0, 0)) for i in range(n)])";
    assert_eq!(affected(script, "i"), "");
    assert_eq!(affected(script, "n"), "p");
    assert_eq!(affected(script, "step"), "p");
    // The first iterable is read outside the loop, later ones inside it.
    let nested = "i = 3\nj = 2\np = [i + j for i in range(i) for j in range(i)]";
    assert_eq!(affected(nested, "i"), "p");
    assert_eq!(affected(nested, "j"), "");
    // A def sees the loop variable of its caller.
    let caller = "i = 7\ndef f() = i\na = [f() for i in range(2)]\nb = f()";
    assert_eq!(affected(caller, "i"), "b");
}

#[test]
fn keyword_names_and_selectors_are_not_reads() {
    let script = "segs = 8\ntop = 2\nr = 1\np = cyl(r, 1, segs=32) | bevel(rim, 0.1)";
    assert_eq!(affected(script, "segs"), "");
    assert_eq!(affected(script, "top"), "");
    assert!(problems("p = box(1, 1, 1) | bevel(top, 0.1)\ntop = 2").is_empty());
    assert!(graph(script).undefined.is_empty());
}

#[test]
fn skipped_operands_are_only_possible_problems() {
    assert_eq!(problems("a = 1 if true else b\nb = 2"), ["b:false:"]);
    assert_eq!(problems("a = false and b\nb = a"), ["b:false:a>b>a"]);
    assert_eq!(problems("a = [b for i in range(0)]\nb = 2"), ["b:false:"]);
    // The condition itself always runs.
    assert_eq!(problems("a = 1 if b > 0 else 2\nb = 2"), ["b:true:"]);
}

#[test]
fn stored_functions_use_values_of_the_moment_they_run() {
    let script = "k = 1\nf = (p, n) -> (p[0] * k, p[1], p[2])\nk = 5\ng = f\n\
                  m = box(1, 1, 1) | deform(fn=g)\nz = 3";
    let report = graph(script);
    let on = |i: usize| report.statements[i].depends_on.clone();
    assert!(on(4).contains(&2), "deform runs with k = 5: {:?}", on(4));
    // A function named by text.
    let named = "k = 1\ndef f(p, n) = (p[0] * k, 0, 0)\nm = box(1, 1, 1) | deform(fn=\"f\")";
    assert_eq!(affected(named, "k"), "m");
}

#[test]
fn scene_calls_show_their_effect() {
    let script = "tol = 0.1\nw = 2\n_p = box(w, 1, 1)\na = box(1, 1, 1)\nchord_tol(tol)\n\
                  b = cyl(1, 1)\ninst(_p, at=(5, 0, 0))\ninst(_p, at=(9, 0, 0), name=\"far\")\n\
                  assert connected()";
    let tol = graph(script).affected_by("tol").expect("tol");
    assert!(tol.names.contains("b") && !tol.names.contains("a"));
    let w = graph(script).affected_by("w").expect("w");
    assert_eq!(w.names, ["_p", "far", "p"].map(String::from).into());
    assert_eq!(w.lines, [2, 3, 7, 8, 9].into());
    // Instances may share the name of their prototype.
    assert_eq!(
        affected("p = box(1, 1, 1)\ninst(p, at=(5, 0, 0))", "p"),
        "p"
    );
    // A deleted part is no longer a result.
    assert_eq!(affected("w = 1\np = box(w, 1, 1)\ndel(\"p\")", "w"), "");
}

#[test]
fn statements_that_cannot_be_analyzed_are_named_and_affect_everything_after() {
    let script = "w = 1\na = box(w, 1, 1)\ninclude(\"lib.sculta\")\nb = from_lib(2)\nc = lib_part";
    let report = graph(script);
    assert_eq!(report.not_analyzed.len(), 1);
    assert_eq!(report.not_analyzed[0].line, 3);
    assert!(report.undefined.is_empty() && report.order_problems.is_empty());
    let impact = report.affected_by("w").expect("w");
    assert!(!impact.complete);
    assert_eq!(impact.names, ["a", "b", "c"].map(String::from).into());
    let computed = graph("n = \"a\"\na = box(1, 1, 1)\ndel(n)");
    assert_eq!(computed.not_analyzed[0].line, 3);
}

#[test]
fn undefined_names_and_syntax_errors_are_reported() {
    let report = graph("a = nope + 1\nb = sin(a)");
    assert_eq!(report.undefined.len(), 1);
    assert_eq!(report.undefined[0].text, "nope");
    assert!(report.affected_by("nope").is_none());
    for bad in ["a = box(1, 2", "a = $", "def f(x = 2", "a = [x for y]"] {
        assert!(analyze_dependencies(bad).is_err(), "{bad}");
    }
    // Unfinished text is an error or a report, never a panic.
    let whole = "def f(x, r=w) = cyl(r, x) if x > 1 else (p, n) -> p[0:1]; \
                 a = [f(i)[-1] for (i, j) in xs if i for k in j] | cut(b, at=(1, 2)); \
                 del(\"a\"); group(\"g\", [\"a\"]); assert a == 1, \"no\"";
    for end in 0..whole.len() {
        let _ = analyze_dependencies(&whole[..end]);
        let _ = analyze_dependencies(&whole[end..]);
    }
    let deep = format!("a = {}1{}", "(".repeat(50_000), ")".repeat(50_000));
    assert!(analyze_dependencies(&deep).is_err());
}

#[test]
fn many_nested_defs_finish_quickly() {
    let mut script = String::from("w = 1\ndef f0(a) = a + w\n");
    for i in 1..200 {
        let (p, q) = (i - 1, i.max(2) - 2);
        script += &format!("def f{i}(a{i}) = f{p}(a{i}) + f{q}(a{i})\n");
    }
    script += "x = f199(1)\n";
    let start = Instant::now();
    assert!(affected(&script, "w").contains('x'));
    assert!(start.elapsed() < Duration::from_secs(10));
}

// --- Scripts from this repository ------------------------------------------

/// Candidate scripts in `dir`: whole `.sculta` files and the text blocks of other files.
fn collect(dir: &Path, out: &mut BTreeSet<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for path in entries.flatten().map(|e| e.path()) {
        if path.is_dir() {
            collect(&path, out);
            continue;
        }
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        if !matches!(ext, "sculta" | "md" | "py" | "rs") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let text = text.replace("\r\n", "\n");
        let (open, close) = match ext {
            "sculta" => {
                out.insert(text);
                continue;
            }
            "md" => ("```", "```"),
            "py" => ("\"\"\"", "\"\"\""),
            _ => ("r#\"", "\"#"),
        };
        let mut rest = text.as_str();
        while let Some((_, tail)) = rest.split_once(open) {
            let Some((block, after)) = tail.split_once(close) else {
                break;
            };
            // The first line of a Markdown block names its language.
            let skip = if ext == "md" { block.find('\n') } else { None };
            out.insert(block[skip.unwrap_or(0)..].to_string());
            rest = after;
        }
    }
}

fn run(script: &str) -> Option<Scene> {
    let mut scene = Scene::new();
    scene.allow_fs_import = false;
    eval_script(&mut scene, Dialect::Pipe, script).ok()?;
    Some(scene)
}

/// Shape of every node and value of every scalar, by name.
fn shapes(scene: &Scene) -> BTreeMap<String, String> {
    let mut out: BTreeMap<String, String> = BTreeMap::new();
    for node in scene.placed_nodes() {
        let text = out.entry(node.name.to_string()).or_default();
        *text += &format!("{:?}{:?}", node.mesh.verts, node.mesh.faces.len());
    }
    for (name, value) in scene.scalars() {
        *out.entry(name.clone()).or_default() += &format!("={value}");
    }
    out
}

/// Every script that runs must analyze cleanly, and changing a parameter must change only
/// what the graph says it affects.
#[test]
fn graph_agrees_with_evaluation_on_repository_scripts() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut scripts = BTreeSet::new();
    match std::env::var_os("SCULTA_DEPS_CORPUS") {
        Some(dir) => collect(Path::new(&dir), &mut scripts),
        None => {
            for dir in ["docs", "bench", "examples", "tests", "crates"] {
                collect(&root.join(dir), &mut scripts);
            }
        }
    }
    let scripts: Vec<String> = scripts.into_iter().collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let totals = std::sync::Mutex::new((0usize, 0usize, 0usize, Vec::new()));
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(2, |n| n.get().min(8)) {
            // Deeply nested scripts need more stack in unoptimized builds.
            let work = || loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(script) = scripts.get(i) else { break };
                let (ran, edits, changed, errors) = check(script);
                let mut t = totals.lock().expect("totals");
                t.0 += usize::from(ran);
                t.1 += edits;
                t.2 += changed;
                t.3.extend(errors);
            };
            std::thread::Builder::new()
                .stack_size(16 << 20)
                .spawn_scoped(s, work)
                .expect("thread");
        }
    });
    let (ran, edits, changed, errors) = totals.into_inner().expect("totals");
    println!("{ran} scripts ran, {edits} parameter edits, {changed} changed names");
    assert!(errors.is_empty(), "{}", errors.join("\n---\n"));
    assert!(
        ran >= 100 && changed >= 400,
        "corpus not found: {ran} {changed}"
    );
}

/// The script with the first number on one line raised, and the name that line assigns.
fn edit_line(script: &str, index: usize) -> Option<(String, String)> {
    let lines: Vec<&str> = script.lines().collect();
    let line = lines[index];
    let (lhs, rhs) = line.split_once('=')?;
    let name = lhs
        .split('(')
        .next()?
        .trim()
        .trim_start_matches("def ")
        .trim();
    let word = |c: char| c.is_ascii_alphanumeric() || "_.#\"'".contains(c);
    let at = rhs
        .char_indices()
        .find(|&(i, c)| c.is_ascii_digit() && !rhs[..i].ends_with(word))?
        .0;
    let tail = &rhs[at..];
    let end = tail
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(tail.len());
    let value: f64 = tail[..end].parse().ok()?;
    let edited = format!("{lhs}={}{}{}", &rhs[..at], value * 1.25 + 1.0, &tail[end..]);
    let mut lines = lines;
    lines[index] = &edited;
    Some((name.to_string(), lines.join("\n")))
}

/// Whether the script runs, edits tried, names those edits changed, and disagreements.
fn check(script: &str) -> (bool, usize, usize, Vec<String>) {
    let mut errors = Vec::new();
    let start = Instant::now();
    let Some(scene) = run(script) else {
        return (false, 0, 0, errors);
    };
    let slow = start.elapsed() > Duration::from_millis(100);
    let report = match analyze_dependencies(script) {
        Ok(report) => report,
        Err(e) => return (true, 0, 0, vec![format!("{e}\n{script}")]),
    };
    if report.first_error().is_some() || !report.undefined.is_empty() {
        errors.push(format!(
            "{:?} {:?}\n{script}",
            report.order_problems, report.undefined
        ));
    }
    let before = shapes(&scene);
    // Some operations give different vertices on each run; ignore those names.
    let again = run(script).map(|s| shapes(&s)).unwrap_or_default();
    let unstable = |name: &String| before.get(name) != again.get(name);
    let (mut edits, mut changes) = (0, 0);
    let lines = if slow {
        0
    } else {
        script.lines().count().min(40)
    };
    for (target, edited) in (0..lines).filter_map(|i| edit_line(script, i)) {
        // Skip lines that only continue a statement.
        let Some(impact) = report.affected_by(&target) else {
            continue;
        };
        let Some(scene) = run(&edited) else { continue };
        let after = shapes(&scene);
        edits += 1;
        for name in before.keys().chain(after.keys()).collect::<BTreeSet<_>>() {
            if name == &target || before.get(name) == after.get(name) || unstable(name) {
                continue;
            }
            changes += 1;
            // Several instances under one name are exported as `name_0`, `name_1` and so on.
            let base = name.trim_end_matches(|c: char| c.is_ascii_digit());
            let base = base.strip_suffix('_').unwrap_or(name);
            let known = impact.names.contains(name) || impact.names.contains(base);
            if impact.complete && !known {
                errors.push(format!("'{target}' changed '{name}'\n{script}"));
            }
        }
    }
    (true, edits, changes, errors)
}
