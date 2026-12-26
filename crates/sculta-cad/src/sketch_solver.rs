//! Pure-Rust 2D parametric sketch constraint solver for `sculta-cad` (#883).
//!
//! Solves named 2D entities (points, circles, centred rectangles) under driving and reference
//! constraints (`fix_x`, `fix_y`, `horizontal`, `vertical`, `coincident`, `distance`,
//! `distance_x`, `distance_y`, `symmetric_x`, `symmetric_y`, `equal_radius`, `radius`,
//! `tangent`), reporting:
//! - solved coordinates and radii,
//! - exact remaining `degrees_of_freedom` (`free_vars - jacobian_rank`),
//! - `conflicting_constraints` when over-constrained, leaving prior valid profiles untouched,
//! - `redundant_constraints` that repeat what earlier constraints already impose,
//! - measured values of non-driving (`driving = false`) reference dimensions.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Reference to a scalar coordinate or derived edge/center of a named 2D entity.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EntityRef {
    pub entity: String,
    /// Optional anchor on a `Rect` (`"left"`, `"right"`, `"bottom"`, `"top"`, `"center"`),
    /// or `"center"` for `Circle`/`Point`.
    #[serde(default)]
    pub anchor: Option<String>,
}

/// Named 2D sketch entity with initial guess and fixed flags.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SketchEntity {
    Point {
        id: String,
        x: f64,
        y: f64,
        #[serde(default)]
        fixed: bool,
    },
    Circle {
        id: String,
        x: f64,
        y: f64,
        r: f64,
        #[serde(default)]
        fixed_center: bool,
        #[serde(default)]
        fixed_radius: bool,
    },
    Rect {
        id: String,
        cx: f64,
        cy: f64,
        w: f64,
        h: f64,
        #[serde(default)]
        fixed_center: bool,
        #[serde(default)]
        fixed_size: bool,
    },
}

impl SketchEntity {
    pub fn id(&self) -> &str {
        match self {
            Self::Point { id, .. } | Self::Circle { id, .. } | Self::Rect { id, .. } => id,
        }
    }
}

fn default_true() -> bool {
    true
}

/// Named 2D geometric or dimensional constraint.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SketchConstraint {
    FixX {
        name: String,
        target: EntityRef,
        value: f64,
        #[serde(default = "default_true")]
        driving: bool,
    },
    FixY {
        name: String,
        target: EntityRef,
        value: f64,
        #[serde(default = "default_true")]
        driving: bool,
    },
    Horizontal {
        name: String,
        a: EntityRef,
        b: EntityRef,
        #[serde(default = "default_true")]
        driving: bool,
    },
    Vertical {
        name: String,
        a: EntityRef,
        b: EntityRef,
        #[serde(default = "default_true")]
        driving: bool,
    },
    Coincident {
        name: String,
        a: EntityRef,
        b: EntityRef,
        #[serde(default = "default_true")]
        driving: bool,
    },
    Distance {
        name: String,
        a: EntityRef,
        b: EntityRef,
        value: f64,
        #[serde(default = "default_true")]
        driving: bool,
    },
    DistanceX {
        name: String,
        a: EntityRef,
        b: EntityRef,
        /// Signed `x(b) - x(a) == value` when `signed = true`, or `|x(b) - x(a)| == value` otherwise.
        value: f64,
        #[serde(default = "default_true")]
        signed: bool,
        #[serde(default = "default_true")]
        driving: bool,
    },
    DistanceY {
        name: String,
        a: EntityRef,
        b: EntityRef,
        value: f64,
        #[serde(default = "default_true")]
        signed: bool,
        #[serde(default = "default_true")]
        driving: bool,
    },
    SymmetricX {
        name: String,
        a: EntityRef,
        b: EntityRef,
        #[serde(default)]
        axis_x: f64,
        #[serde(default = "default_true")]
        driving: bool,
    },
    SymmetricY {
        name: String,
        a: EntityRef,
        b: EntityRef,
        #[serde(default)]
        axis_y: f64,
        #[serde(default = "default_true")]
        driving: bool,
    },
    EqualRadius {
        name: String,
        a: String,
        b: String,
        #[serde(default = "default_true")]
        driving: bool,
    },
    Radius {
        name: String,
        circle: String,
        value: f64,
        #[serde(default = "default_true")]
        driving: bool,
    },
    TangentCircles {
        name: String,
        a: String,
        b: String,
        #[serde(default)]
        internal: bool,
        #[serde(default = "default_true")]
        driving: bool,
    },
}

impl SketchConstraint {
    pub fn name(&self) -> &str {
        match self {
            Self::FixX { name, .. }
            | Self::FixY { name, .. }
            | Self::Horizontal { name, .. }
            | Self::Vertical { name, .. }
            | Self::Coincident { name, .. }
            | Self::Distance { name, .. }
            | Self::DistanceX { name, .. }
            | Self::DistanceY { name, .. }
            | Self::SymmetricX { name, .. }
            | Self::SymmetricY { name, .. }
            | Self::EqualRadius { name, .. }
            | Self::Radius { name, .. }
            | Self::TangentCircles { name, .. } => name,
        }
    }

    pub fn is_driving(&self) -> bool {
        match self {
            Self::FixX { driving, .. }
            | Self::FixY { driving, .. }
            | Self::Horizontal { driving, .. }
            | Self::Vertical { driving, .. }
            | Self::Coincident { driving, .. }
            | Self::Distance { driving, .. }
            | Self::DistanceX { driving, .. }
            | Self::DistanceY { driving, .. }
            | Self::SymmetricX { driving, .. }
            | Self::SymmetricY { driving, .. }
            | Self::EqualRadius { driving, .. }
            | Self::Radius { driving, .. }
            | Self::TangentCircles { driving, .. } => *driving,
        }
    }
}

/// Complete 2D sketch specification passed to [`solve_sketch`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SketchSpec {
    pub entities: Vec<SketchEntity>,
    pub constraints: Vec<SketchConstraint>,
}

/// Constraint satisfaction status of a solved sketch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SketchStatus {
    FullyConstrained,
    UnderConstrained,
    Conflicting,
}

/// Structured result of [`solve_sketch`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SketchSolveResult {
    pub status: SketchStatus,
    pub converged: bool,
    pub degrees_of_freedom: usize,
    pub free_variables: usize,
    pub jacobian_rank: usize,
    pub max_residual: f64,
    pub iterations: usize,
    pub entities: Vec<SketchEntity>,
    pub reference_dimensions: BTreeMap<String, f64>,
    pub conflicting_constraints: Vec<String>,
    /// Driving constraints already implied by the ones listed before them.
    #[serde(default)]
    pub redundant_constraints: Vec<String>,
}

#[derive(Clone, Copy)]
enum Slot {
    Fixed(f64),
    Var(usize),
}

impl Slot {
    fn get(self, vars: &[f64]) -> f64 {
        match self {
            Self::Fixed(v) => v,
            Self::Var(i) => vars[i],
        }
    }
}

enum EntitySlots {
    Point {
        x: Slot,
        y: Slot,
    },
    Circle {
        x: Slot,
        y: Slot,
        r: Slot,
    },
    Rect {
        cx: Slot,
        cy: Slot,
        w: Slot,
        h: Slot,
    },
}

fn eval_ref_xy(
    map: &BTreeMap<String, EntitySlots>,
    r: &EntityRef,
    vars: &[f64],
) -> std::result::Result<(f64, f64), String> {
    let ent = map
        .get(&r.entity)
        .ok_or_else(|| format!("unknown sketch entity '{}'", r.entity))?;
    match ent {
        EntitySlots::Point { x, y } | EntitySlots::Circle { x, y, .. } => {
            match r.anchor.as_deref() {
                None | Some("center") => Ok((x.get(vars), y.get(vars))),
                Some(other) => Err(format!(
                    "unknown anchor '{other}' on '{}' (points and circles only have center)",
                    r.entity
                )),
            }
        }
        EntitySlots::Rect { cx, cy, w, h } => {
            let (cxv, cyv, wv, hv) = (cx.get(vars), cy.get(vars), w.get(vars), h.get(vars));
            match r.anchor.as_deref().unwrap_or("center") {
                "center" => Ok((cxv, cyv)),
                "left" => Ok((cxv - 0.5 * wv, cyv)),
                "right" => Ok((cxv + 0.5 * wv, cyv)),
                "bottom" => Ok((cxv, cyv - 0.5 * hv)),
                "top" => Ok((cxv, cyv + 0.5 * hv)),
                "bottom_left" => Ok((cxv - 0.5 * wv, cyv - 0.5 * hv)),
                "bottom_right" => Ok((cxv + 0.5 * wv, cyv - 0.5 * hv)),
                "top_left" => Ok((cxv - 0.5 * wv, cyv + 0.5 * hv)),
                "top_right" => Ok((cxv + 0.5 * wv, cyv + 0.5 * hv)),
                other => Err(format!(
                    "unknown anchor '{other}' on rect '{}' (expected center, left, right, bottom, top)",
                    r.entity
                )),
            }
        }
    }
}

fn eval_circle_r(
    map: &BTreeMap<String, EntitySlots>,
    id: &str,
    vars: &[f64],
) -> std::result::Result<f64, String> {
    match map.get(id) {
        Some(EntitySlots::Circle { r, .. }) => Ok(r.get(vars)),
        Some(_) => Err(format!("entity '{id}' is not a circle")),
        None => Err(format!("unknown circle entity '{id}'")),
    }
}

fn eval_constraint_residuals(
    c: &SketchConstraint,
    map: &BTreeMap<String, EntitySlots>,
    vars: &[f64],
    out: &mut Vec<f64>,
) -> std::result::Result<(), String> {
    match c {
        SketchConstraint::FixX { target, value, .. } => {
            let (x, _) = eval_ref_xy(map, target, vars)?;
            out.push(x - value);
        }
        SketchConstraint::FixY { target, value, .. } => {
            let (_, y) = eval_ref_xy(map, target, vars)?;
            out.push(y - value);
        }
        SketchConstraint::Horizontal { a, b, .. } => {
            let (_, ya) = eval_ref_xy(map, a, vars)?;
            let (_, yb) = eval_ref_xy(map, b, vars)?;
            out.push(ya - yb);
        }
        SketchConstraint::Vertical { a, b, .. } => {
            let (xa, _) = eval_ref_xy(map, a, vars)?;
            let (xb, _) = eval_ref_xy(map, b, vars)?;
            out.push(xa - xb);
        }
        SketchConstraint::Coincident { a, b, .. } => {
            let (xa, ya) = eval_ref_xy(map, a, vars)?;
            let (xb, yb) = eval_ref_xy(map, b, vars)?;
            out.push(xa - xb);
            out.push(ya - yb);
        }
        SketchConstraint::Distance { a, b, value, .. } => {
            let (xa, ya) = eval_ref_xy(map, a, vars)?;
            let (xb, yb) = eval_ref_xy(map, b, vars)?;
            out.push((xb - xa).hypot(yb - ya) - value);
        }
        SketchConstraint::DistanceX {
            a,
            b,
            value,
            signed,
            ..
        } => {
            let (xa, _) = eval_ref_xy(map, a, vars)?;
            let (xb, _) = eval_ref_xy(map, b, vars)?;
            if *signed {
                out.push((xb - xa) - value);
            } else {
                out.push((xb - xa).abs() - value);
            }
        }
        SketchConstraint::DistanceY {
            a,
            b,
            value,
            signed,
            ..
        } => {
            let (_, ya) = eval_ref_xy(map, a, vars)?;
            let (_, yb) = eval_ref_xy(map, b, vars)?;
            if *signed {
                out.push((yb - ya) - value);
            } else {
                out.push((yb - ya).abs() - value);
            }
        }
        SketchConstraint::SymmetricX { a, b, axis_x, .. } => {
            let (xa, ya) = eval_ref_xy(map, a, vars)?;
            let (xb, yb) = eval_ref_xy(map, b, vars)?;
            out.push(0.5 * (xa + xb) - axis_x);
            out.push(ya - yb);
        }
        SketchConstraint::SymmetricY { a, b, axis_y, .. } => {
            let (xa, ya) = eval_ref_xy(map, a, vars)?;
            let (xb, yb) = eval_ref_xy(map, b, vars)?;
            out.push(0.5 * (ya + yb) - axis_y);
            out.push(xa - xb);
        }
        SketchConstraint::EqualRadius { a, b, .. } => {
            let ra = eval_circle_r(map, a, vars)?;
            let rb = eval_circle_r(map, b, vars)?;
            out.push(ra - rb);
        }
        SketchConstraint::Radius { circle, value, .. } => {
            let r = eval_circle_r(map, circle, vars)?;
            out.push(r - value);
        }
        SketchConstraint::TangentCircles { a, b, internal, .. } => {
            let ra_ref = EntityRef {
                entity: a.clone(),
                anchor: None,
            };
            let rb_ref = EntityRef {
                entity: b.clone(),
                anchor: None,
            };
            let (xa, ya) = eval_ref_xy(map, &ra_ref, vars)?;
            let (xb, yb) = eval_ref_xy(map, &rb_ref, vars)?;
            let ra = eval_circle_r(map, a, vars)?;
            let rb = eval_circle_r(map, b, vars)?;
            let target = if *internal { (ra - rb).abs() } else { ra + rb };
            out.push((xb - xa).hypot(yb - ya) - target);
        }
    }
    Ok(())
}

fn measure_reference_value(
    c: &SketchConstraint,
    map: &BTreeMap<String, EntitySlots>,
    vars: &[f64],
) -> std::result::Result<f64, String> {
    match c {
        SketchConstraint::FixX { target, .. } => Ok(eval_ref_xy(map, target, vars)?.0),
        SketchConstraint::FixY { target, .. } => Ok(eval_ref_xy(map, target, vars)?.1),
        SketchConstraint::Distance { a, b, .. } => {
            let (xa, ya) = eval_ref_xy(map, a, vars)?;
            let (xb, yb) = eval_ref_xy(map, b, vars)?;
            Ok((xb - xa).hypot(yb - ya))
        }
        SketchConstraint::DistanceX { a, b, signed, .. } => {
            let (xa, _) = eval_ref_xy(map, a, vars)?;
            let (xb, _) = eval_ref_xy(map, b, vars)?;
            Ok(if *signed { xb - xa } else { (xb - xa).abs() })
        }
        SketchConstraint::DistanceY { a, b, signed, .. } => {
            let (_, ya) = eval_ref_xy(map, a, vars)?;
            let (_, yb) = eval_ref_xy(map, b, vars)?;
            Ok(if *signed { yb - ya } else { (yb - ya).abs() })
        }
        SketchConstraint::Radius { circle, .. } => eval_circle_r(map, circle, vars),
        _ => {
            let mut r = Vec::new();
            eval_constraint_residuals(c, map, vars, &mut r)?;
            Ok(r.into_iter().map(f64::abs).fold(0.0_f64, f64::max))
        }
    }
}

fn solve_linear_system(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    for col in 0..n {
        let mut piv = col;
        let mut best = a[col][col].abs();
        for (row, r_vals) in a.iter().enumerate().skip(col + 1) {
            let v = r_vals[col].abs();
            if v > best {
                best = v;
                piv = row;
            }
        }
        if best < 1e-14 {
            return None;
        }
        if piv != col {
            a.swap(col, piv);
            b.swap(col, piv);
        }
        let diag = a[col][col];
        for row in (col + 1)..n {
            let f = a[row][col] / diag;
            if f == 0.0 {
                continue;
            }
            for k in col..n {
                a[row][k] -= f * a[col][k];
            }
            b[row] -= f * b[col];
        }
    }
    let mut x = vec![0.0; n];
    for row in (0..n).rev() {
        let mut s = b[row];
        for k in (row + 1)..n {
            s -= a[row][k] * x[k];
        }
        x[row] = s / a[row][row];
    }
    Some(x)
}

/// Compute numerical rank of an `m x n` Jacobian via column-pivoted Gaussian elimination.
fn matrix_rank(mut mat: Vec<Vec<f64>>, tol: f64) -> usize {
    if mat.is_empty() || mat[0].is_empty() {
        return 0;
    }
    let m = mat.len();
    let n = mat[0].len();
    let mut rank = 0usize;
    for col in 0..n {
        if rank >= m {
            break;
        }
        let mut piv = rank;
        let mut best = mat[rank][col].abs();
        for (r, row) in mat.iter().enumerate().skip(rank + 1) {
            let v = row[col].abs();
            if v > best {
                best = v;
                piv = r;
            }
        }
        if best <= tol {
            continue;
        }
        mat.swap(rank, piv);
        let diag = mat[rank][col];
        for r in (rank + 1)..m {
            let f = mat[r][col] / diag;
            for k in col..n {
                mat[r][k] -= f * mat[rank][k];
            }
        }
        rank += 1;
    }
    rank
}

/// Residuals above this mean a constraint is not met.
const RESIDUAL_TOL: f64 = 1e-5;
/// Other starting points tried when the caller's guess does not lead to a usable solution.
const RESTARTS: usize = 6;

type Slots = BTreeMap<String, EntitySlots>;

fn residuals(
    constraints: &[&SketchConstraint],
    slots: &Slots,
    x: &[f64],
) -> std::result::Result<Vec<f64>, String> {
    let mut out = Vec::new();
    for c in constraints {
        eval_constraint_residuals(c, slots, x, &mut out)?;
    }
    if out.iter().any(|v| !v.is_finite()) {
        return Err("sketch values must be finite".into());
    }
    Ok(out)
}

fn max_abs(values: &[f64]) -> f64 {
    values.iter().map(|v| v.abs()).fold(0.0_f64, f64::max)
}

/// Central-difference Jacobian, one row per residual.
fn jacobian(
    constraints: &[&SketchConstraint],
    slots: &Slots,
    x: &[f64],
    rows: usize,
) -> std::result::Result<Vec<Vec<f64>>, String> {
    let mut jac = vec![vec![0.0; x.len()]; rows];
    let mut probe = x.to_vec();
    for j in 0..x.len() {
        let h = 1e-6 * (1.0 + x[j].abs());
        probe[j] = x[j] + h;
        let rp = residuals(constraints, slots, &probe)?;
        probe[j] = x[j] - h;
        let rm = residuals(constraints, slots, &probe)?;
        probe[j] = x[j];
        for (row, (p, m)) in jac.iter_mut().zip(rp.iter().zip(&rm)) {
            row[j] = (p - m) / (2.0 * h);
        }
    }
    Ok(jac)
}

struct Attempt {
    vars: Vec<f64>,
    res: Vec<f64>,
    iterations: usize,
}

impl Attempt {
    fn converged(&self) -> bool {
        max_abs(&self.res) <= RESIDUAL_TOL
    }

    fn cost(&self) -> f64 {
        self.res.iter().map(|v| v * v).sum()
    }
}

/// Levenberg-Marquardt from one starting point.
fn descend(
    constraints: &[&SketchConstraint],
    slots: &Slots,
    mut vars: Vec<f64>,
) -> std::result::Result<Attempt, String> {
    let mut res = residuals(constraints, slots, &vars)?;
    let (n, m) = (vars.len(), res.len());
    let mut lambda = 1e-6_f64;
    let mut iterations = 0usize;
    if n > 0 && m > 0 {
        for iter in 1..=80 {
            iterations = iter;
            if max_abs(&res) < 1e-7 {
                break;
            }
            let jac = jacobian(constraints, slots, &vars, m)?;
            // Normal equations: (J^T J + lambda I) dx = -J^T r
            let mut jtj = vec![vec![0.0; n]; n];
            let mut jtr = vec![0.0; n];
            for i in 0..m {
                for j in 0..n {
                    let jij = jac[i][j];
                    jtr[j] -= jij * res[i];
                    for k in j..n {
                        jtj[j][k] += jij * jac[i][k];
                    }
                }
            }
            for j in 0..n {
                for k in 0..j {
                    jtj[j][k] = jtj[k][j];
                }
                jtj[j][j] += lambda * (1.0 + jtj[j][j]);
            }
            let cur_cost: f64 = res.iter().map(|v| v * v).sum();
            if let Some(dx) = solve_linear_system(jtj, jtr) {
                let step_norm: f64 = dx.iter().map(|v| v * v).sum::<f64>().sqrt();
                let cand: Vec<f64> = vars.iter().zip(&dx).map(|(v, d)| v + d).collect();
                let cand_res = residuals(constraints, slots, &cand)?;
                let cand_cost: f64 = cand_res.iter().map(|v| v * v).sum();
                if cand_cost < cur_cost {
                    vars = cand;
                    res = cand_res;
                    lambda = (lambda * 0.3).max(1e-12);
                    if step_norm < 1e-11 {
                        break;
                    }
                } else {
                    lambda = (lambda * 5.0).min(1e6);
                }
            } else {
                lambda = (lambda * 10.0).min(1e6);
            }
        }
    }
    Ok(Attempt {
        vars,
        res,
        iterations,
    })
}

/// `vars` moved by up to `reach` each, spread by the golden ratio so that no two variables move
/// alike. Depends only on its arguments: the same sketch always solves the same way.
fn nudged(vars: &[f64], reach: f64, round: usize) -> Vec<f64> {
    const GOLDEN: f64 = 0.618_033_988_749_894_9;
    vars.iter()
        .enumerate()
        .map(|(j, v)| {
            let t = ((j + 1 + round * vars.len()) as f64 * GOLDEN).fract();
            v + reach * (2.0 * t - 1.0)
        })
        .collect()
}

/// Name of an entity whose size came out negative.
fn negative_size<'a>(slots: &'a Slots, vars: &[f64]) -> Option<&'a str> {
    let bad = |s: &Slot| s.get(vars) < -1e-7;
    slots.iter().find_map(|(id, e)| {
        let negative = match e {
            EntitySlots::Point { .. } => false,
            EntitySlots::Circle { r, .. } => bad(r),
            EntitySlots::Rect { w, h, .. } => bad(w) || bad(h),
        };
        negative.then_some(id.as_str())
    })
}

/// Constraints whose every equation repeats earlier ones.
///
/// Dependent gradients alone prove nothing: at a tangency two necessary distances have parallel
/// ones. So each candidate is dropped, the sketch is moved and solved again, and only a
/// constraint that holds anyway is reported.
fn find_redundant(
    driving: &[&SketchConstraint],
    slots: &Slots,
    vars: &[f64],
    jac: &[Vec<f64>],
    scale: f64,
) -> std::result::Result<Vec<String>, String> {
    let mut kept: Vec<&SketchConstraint> = driving.to_vec();
    let mut names = Vec::new();
    let mut basis: Vec<(usize, Vec<f64>)> = Vec::new();
    let mut rows = jac.iter();
    let tol = (RESIDUAL_TOL * scale).clamp(2e-7, RESIDUAL_TOL);
    for c in driving {
        let count = residuals(&[*c], slots, vars)?.len();
        let mut independent = false;
        for row in rows.by_ref().take(count) {
            let mut row = row.clone();
            for (piv, b) in &basis {
                let f = row[*piv];
                row.iter_mut().zip(b).for_each(|(v, bv)| *v -= f * bv);
            }
            let piv = (0..row.len()).max_by(|&a, &b| row[a].abs().total_cmp(&row[b].abs()));
            if let Some(piv) = piv.filter(|&p| row[p].abs() > 1e-6) {
                let lead = row[piv];
                row.iter_mut().for_each(|v| *v /= lead);
                basis.push((piv, row));
                independent = true;
            }
        }
        if independent {
            continue;
        }
        let rest: Vec<&SketchConstraint> = kept
            .iter()
            .copied()
            .filter(|k| !std::ptr::eq(*k, *c))
            .collect();
        let mut implied = true;
        for round in 0..2 {
            let moved = descend(&rest, slots, nudged(vars, 0.05 * scale, round))?;
            implied &= moved.converged() && max_abs(&residuals(&[*c], slots, &moved.vars)?) <= tol;
        }
        if implied {
            names.push(c.name().to_string());
            kept = rest;
        }
    }
    Ok(names)
}

/// Solve a 2D parametric sketch, returning solved entities, DOF count, and any conflicts (#883).
///
/// # Errors
/// Unknown entities or anchors, non-finite values, and sketches that can only be met with a
/// negative radius, width or height.
pub fn solve_sketch(spec: &SketchSpec) -> crate::Result<SketchSolveResult> {
    let mut vars: Vec<f64> = Vec::new();
    let mut slots: BTreeMap<String, EntitySlots> = BTreeMap::new();
    let mut alloc = |val: f64, fixed: bool| -> Slot {
        if fixed {
            Slot::Fixed(val)
        } else {
            let idx = vars.len();
            vars.push(val);
            Slot::Var(idx)
        }
    };

    for ent in &spec.entities {
        if slots.contains_key(ent.id()) {
            return Err(crate::CadError::InvalidOption(format!(
                "duplicate sketch entity id '{}'",
                ent.id()
            )));
        }
        let es = match ent {
            SketchEntity::Point { x, y, fixed, .. } => EntitySlots::Point {
                x: alloc(*x, *fixed),
                y: alloc(*y, *fixed),
            },
            SketchEntity::Circle {
                x,
                y,
                r,
                fixed_center,
                fixed_radius,
                ..
            } => EntitySlots::Circle {
                x: alloc(*x, *fixed_center),
                y: alloc(*y, *fixed_center),
                r: alloc(*r, *fixed_radius),
            },
            SketchEntity::Rect {
                cx,
                cy,
                w,
                h,
                fixed_center,
                fixed_size,
                ..
            } => EntitySlots::Rect {
                cx: alloc(*cx, *fixed_center),
                cy: alloc(*cy, *fixed_center),
                w: alloc(*w, *fixed_size),
                h: alloc(*h, *fixed_size),
            },
        };
        slots.insert(ent.id().to_string(), es);
    }

    let driving: Vec<&SketchConstraint> =
        spec.constraints.iter().filter(|c| c.is_driving()).collect();

    let invalid = crate::CadError::InvalidOption;
    if let Some(id) = negative_size(&slots, &vars) {
        return Err(invalid(format!("sketch entity '{id}' has a negative size")));
    }

    let n = vars.len();
    let mut best = descend(&driving, &slots, vars.clone()).map_err(invalid)?;
    let mut iterations = best.iterations;
    let start_res = residuals(&driving, &slots, &vars).map_err(invalid)?;
    let scale = match max_abs(&vars).max(max_abs(&start_res)) {
        s if s > 0.0 => s,
        _ => 1.0,
    };
    let usable = |a: &Attempt| a.converged() && negative_size(&slots, &a.vars).is_none();
    // A guess with coincident points gives no direction to move in, and one on the wrong side
    // leads to a negative size. Neither means the sketch has no solution.
    if n > 0 && !usable(&best) {
        for round in 0..RESTARTS {
            let start = nudged(&vars, scale, round);
            let next = descend(&driving, &slots, start).map_err(invalid)?;
            iterations += next.iterations;
            if usable(&next) {
                best = next;
                break;
            }
            if !best.converged() && (next.converged() || next.cost() < 0.99 * best.cost()) {
                best = next;
            }
        }
    }
    let converged = best.converged();
    if converged {
        if let Some(id) = negative_size(&slots, &best.vars) {
            return Err(invalid(format!(
                "sketch entity '{id}' would need a negative size to meet its constraints"
            )));
        }
    }
    let Attempt { vars, res, .. } = best;

    let max_residual = max_abs(&res);
    let jac = jacobian(&driving, &slots, &vars, res.len()).map_err(invalid)?;
    let redundant_constraints = if converged {
        find_redundant(&driving, &slots, &vars, &jac, scale).map_err(invalid)?
    } else {
        Vec::new()
    };
    let jacobian_rank = matrix_rank(jac, 1e-6);
    let degrees_of_freedom = n.saturating_sub(jacobian_rank);

    let mut conflicting_constraints = Vec::new();
    if !converged {
        for c in &driving {
            let own = residuals(&[*c], &slots, &vars).map_err(invalid)?;
            let name = c.name().to_string();
            if max_abs(&own) > RESIDUAL_TOL && !conflicting_constraints.contains(&name) {
                conflicting_constraints.push(name);
            }
        }
    }

    let status = if !converged {
        SketchStatus::Conflicting
    } else if degrees_of_freedom == 0 {
        SketchStatus::FullyConstrained
    } else {
        SketchStatus::UnderConstrained
    };

    let mut reference_dimensions = BTreeMap::new();
    for c in &spec.constraints {
        if !c.is_driving() {
            let v = measure_reference_value(c, &slots, &vars)
                .map_err(crate::CadError::InvalidOption)?;
            reference_dimensions.insert(c.name().to_string(), v);
        }
    }

    // Reconstruct solved entities (if conflicting, keep the caller's original entities intact).
    let solved_entities = if converged {
        spec.entities
            .iter()
            .map(|ent| match (ent, slots.get(ent.id())) {
                (SketchEntity::Point { id, fixed, .. }, Some(EntitySlots::Point { x, y })) => {
                    SketchEntity::Point {
                        id: id.clone(),
                        x: x.get(&vars),
                        y: y.get(&vars),
                        fixed: *fixed,
                    }
                }
                (
                    SketchEntity::Circle {
                        id,
                        fixed_center,
                        fixed_radius,
                        ..
                    },
                    Some(EntitySlots::Circle { x, y, r }),
                ) => SketchEntity::Circle {
                    id: id.clone(),
                    x: x.get(&vars),
                    y: y.get(&vars),
                    r: r.get(&vars),
                    fixed_center: *fixed_center,
                    fixed_radius: *fixed_radius,
                },
                (
                    SketchEntity::Rect {
                        id,
                        fixed_center,
                        fixed_size,
                        ..
                    },
                    Some(EntitySlots::Rect { cx, cy, w, h }),
                ) => SketchEntity::Rect {
                    id: id.clone(),
                    cx: cx.get(&vars),
                    cy: cy.get(&vars),
                    w: w.get(&vars),
                    h: h.get(&vars),
                    fixed_center: *fixed_center,
                    fixed_size: *fixed_size,
                },
                (orig, _) => orig.clone(),
            })
            .collect()
    } else {
        spec.entities.clone()
    };

    Ok(SketchSolveResult {
        status,
        converged,
        degrees_of_freedom,
        free_variables: n,
        jacobian_rank,
        max_residual,
        iterations,
        entities: solved_entities,
        reference_dimensions,
        conflicting_constraints,
        redundant_constraints,
    })
}
