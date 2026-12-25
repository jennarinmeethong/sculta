//! Module 04 — transactional bounded repair loop (ROADMAP Phase 2).
//!
//! A weld-only, deterministic strategy ladder that heals mesh defects inside a hard
//! iteration budget. Every candidate step is accepted only on STRICT improvement of the
//! defect signature below, so hard constraints are never traded for aesthetics: a failed
//! or non-improving repair leaves the caller's geometry untouched (rollback semantics).

use crate::invariants::MeshInvariants;
use crate::mesh::PolyMesh;
use std::collections::BTreeMap;

/// Budget for one bounded repair sweep. Iteration-only (no wall-clock) keeps results
/// deterministic across machines and inside WASM.
#[derive(Debug, Clone)]
pub struct WeldRepairOptions {
    /// Hard cap on candidate weld steps across the whole sweep. `0` is a hard no-op.
    pub max_iterations: usize,
}

/// Outcome of a bounded repair sweep over scene parts (BTreeMap order = deterministic).
#[derive(Debug, Clone, Default)]
pub struct WeldRepairReport {
    /// Parts healed by a committed step: name -> compact note.
    pub repaired: BTreeMap<String, String>,
    /// Invalid parts no ladder step could improve within budget: name -> honest reason.
    pub failed: BTreeMap<String, String>,
}

/// Defect signature used to decide strict improvement; lexicographically smaller is better.
pub(crate) fn defect_score(inv: &MeshInvariants) -> (usize, usize, usize) {
    (
        inv.boundary_edges,
        inv.non_manifold_edges + inv.non_manifold_verts,
        inv.degenerate_faces,
    )
}

/// True for the defects the weld-only ladder can plausibly heal. Empty meshes and semantic
/// defects (overlap / self-intersection) are NOT repair targets and are skipped silently.
pub(crate) fn mesh_needs_repair(inv: &MeshInvariants) -> bool {
    !inv.watertight || inv.non_manifold_edges > 0 || inv.non_manifold_verts > 0 || inv.nan_verts > 0
}

/// Compact human-readable defect signature for warning notes and report entries.
pub(crate) fn fmt_defects(score: (usize, usize, usize)) -> String {
    format!("B={} NM+NMV={} deg={}", score.0, score.1, score.2)
}

/// AABB diagonal — the model scale weld tolerances are sized against (import.rs convention).
fn aabb_scale(inv: &MeshInvariants) -> f64 {
    let dx = inv.bbox_max[0] - inv.bbox_min[0];
    let dy = inv.bbox_max[1] - inv.bbox_min[1];
    let dz = inv.bbox_max[2] - inv.bbox_min[2];
    (dx * dx + dy * dy + dz * dz).sqrt().max(1e-12)
}

/// Result of one bounded repair attempt on a single mesh.
pub(crate) struct HealOutcome {
    /// Healed mesh, or `None` when no ladder step strictly improved the defect score.
    pub mesh: Option<PolyMesh>,
    pub before: (usize, usize, usize),
    pub after: Option<(usize, usize, usize)>,
    /// Candidate steps consumed (each rung = 1 iteration).
    pub iterations_used: usize,
}

/// Weld-only ladder rungs as multiples of the AABB diagonal. Rung 1 matches exact
/// coincidences (import-cell scale); rung 2 is the boolean convention (`1e-4 * scale`) and
/// covers seam cracks straddling weld cells. `weld_remap`'s 3x3 cell neighborhood makes
/// within-tol pairing deterministic even across cell boundaries.
const RUNG_SCALES: [f64; 2] = [1e-5, 1e-4];

/// Run the bounded ladder on one mesh copy. Never mutates `mesh`; returns a healed clone
/// only when some rung strictly improves `defect_score`. Consumes at most `budget` steps.
pub(crate) fn weld_repair_mesh(
    mesh: &PolyMesh,
    inv: &MeshInvariants,
    budget: usize,
) -> HealOutcome {
    let scale = aabb_scale(inv);
    let before = defect_score(inv);
    let mut best_score = before;
    let mut best: Option<PolyMesh> = None;
    let mut used = 0usize;

    for &rung in &RUNG_SCALES {
        if used >= budget {
            break;
        }
        used += 1;
        let tol = rung * scale;
        let mut candidate = mesh.clone();
        candidate.weld_and_clean(tol);
        let score = defect_score(&MeshInvariants::compute(&candidate));
        if score < best_score {
            best_score = score;
            best = Some(candidate);
        }
    }

    HealOutcome {
        after: best.is_some().then_some(best_score),
        mesh: best,
        before,
        iterations_used: used,
    }
}
