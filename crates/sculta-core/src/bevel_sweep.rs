//! Bevel by sweeping a tool along whole edge chains and applying it with the exact boolean.
//!
//! The vertex-splitting bevel in [`crate::ops`] slides every vertex of a selected edge inside
//! its incident triangles. Next to a boolean seam those triangles are slivers, so the narrowest
//! one limits the width of the whole bevel. Here the setback is walked along the surface instead,
//! across as many facets as it takes, and the strip between the two rails becomes one face of a
//! closed tool that is cut from a convex edge or added to a concave one.
//!
//! Each chain has its own width, so a tight spot does not shrink the others. Every step is proven
//! before it is kept: a valid solid with the input's topology, no self-intersection, no larger
//! bounds, and the change of volume the profile predicts. A step that fails is retried with a
//! smaller width; if a chain ends up no better than the caller's result, the caller keeps its own.

use crate::boolean::{
    boolean_op, check_self_intersections, with_tool_nudge_report, BoolOp, OverlapCheck,
    SELF_INTERSECTION_BUDGET,
};
use crate::invariants::MeshInvariants;
use crate::math::Vec3;
use crate::mesh::{edge_key, PolyMesh};
use crate::ops::{bevel_general_polyhedron_multi, eval_conic_arc};
use crate::AnalyticSurface;
use std::collections::{BTreeMap, HashMap, HashSet};

type Edge = (usize, usize);

/// Dihedral angle in degrees from which an edge stops the walk along the surface and continues
/// an open chain (the same limit as the `vertical` selector).
const SHARP_DEG: f64 = 20.0;
/// How far the tool reaches past each rail, in widths, to leave the surface cleanly.
const REACH: f64 = 0.5;
/// Least height of that end above the surface, in widths.
const END_LIFT: f64 = 0.05;
/// Height of the tool's outer side above the edge, in widths.
const LIFT: f64 = 0.3;
/// Fractions of the requested width that are tried in turn on each chain.
const WIDTH_STEPS: [f64; 10] = [1.0, 0.8, 0.6, 0.45, 0.3, 0.2, 0.12, 0.07, 0.04, 0.02];
/// Allowed relative difference between the measured and the predicted change of volume.
const VOLUME_TOL: f64 = 0.25;
/// Tags of tool faces that must not survive: the outer side, and the walls beyond the rails.
const BACK_TAG: &str = "bevel_tool_back";
const WALL_TAG: &str = "bevel_tool_wall";

pub(crate) struct SweptBevel {
    pub mesh: PolyMesh,
    /// Smallest width used on any selected edge.
    pub width: f64,
    /// Runs of connected edges narrower than requested, and all runs.
    pub clamped_runs: (usize, usize),
    /// Selected edges left alone because they only separate facets of one curved surface.
    pub facet_edges: usize,
    /// Edges meeting at corners got a chamfer because a fillet did not fit.
    pub fell_back: bool,
}

/// A run of selected edges. Closed chains do not repeat the first vertex. Open chains carry the
/// next vertex of the unselected sharp edge that continues them at each end.
struct Chain {
    verts: Vec<usize>,
    closed: bool,
    before: usize,
    after: usize,
}

impl Chain {
    fn edges(&self) -> Vec<Edge> {
        let n = self.verts.len();
        (0..if self.closed { n } else { n - 1 })
            .map(|i| edge_key(self.verts[i], self.verts[(i + 1) % n]))
            .collect()
    }
}

/// Triangulated input with half-edge lookup.
struct Surface {
    mesh: PolyMesh,
    normals: Vec<Vec3>,
    half_edges: HashMap<Edge, usize>,
}

/// Bevel `edges` at `width`, less on the chains without enough room but never below `min_width`.
/// `None` means this method cannot improve on the caller's result.
pub(crate) fn bevel_by_sweep(
    mesh: &PolyMesh,
    edges: &[Edge],
    width: f64,
    min_width: f64,
    segments: usize,
    op_id: u32,
) -> Option<SweptBevel> {
    let before = MeshInvariants::compute(mesh);
    if !before.is_valid_solid() {
        return None;
    }
    let surface = Surface::new(mesh)?;
    let real: Vec<Edge> = edges
        .iter()
        .copied()
        .filter(|&e| !surface.is_facet_edge(e))
        .collect();
    let (mut chains, mut rest) = surface.chains(&real)?;
    if chains.is_empty()
        || check_self_intersections(mesh, SELF_INTERSECTION_BUDGET) != OverlapCheck::Clear
    {
        return None;
    }

    // Edges that meet at corners, and chains that cannot be swept, keep the vertex-splitting bevel.
    loop {
        let mut widths = Vec::with_capacity(chains.len() + 1);
        let mut fell_back = false;
        let mut out = mesh.clone();
        if !rest.is_empty() {
            let (m, clamped, chamfered) =
                bevel_general_polyhedron_multi(mesh, &rest, width, segments, op_id).ok()?;
            let used = clamped.unwrap_or(width);
            if used < min_width || !is_sound(&m, &before) {
                return None;
            }
            out = m;
            widths.push(used);
            fell_back = chamfered;
        }
        // Just checked, on the input or by `is_sound`: the booleans then only check what they change.
        out.add_certificates(true, false);
        let mut stuck = Vec::new();
        for (i, chain) in chains.iter().enumerate() {
            match surface.bevel_chain(chain, &out, &before, width, min_width, segments, op_id) {
                Some((m, w)) => {
                    out = m;
                    widths.push(w);
                }
                None => stuck.push(i),
            }
        }
        if !stuck.is_empty() {
            for i in stuck.into_iter().rev() {
                rest.extend(chains.remove(i).edges());
            }
            rest.sort_unstable();
            continue;
        }
        if chains.is_empty() || widths.iter().all(|&w| w <= min_width * 1.05) {
            return None;
        }
        return Some(SweptBevel {
            mesh: out,
            width: widths.iter().copied().fold(width, f64::min),
            clamped_runs: (widths.iter().filter(|&&w| w < width).count(), widths.len()),
            facet_edges: edges.len() - real.len(),
            fell_back,
        });
    }
}

/// Still a closed solid with the input's topology, inside its bounds, that never passes through
/// itself.
fn is_sound(mesh: &PolyMesh, before: &MeshInvariants) -> bool {
    let after = MeshInvariants::compute(mesh);
    let eps = 1e-9 * Vec3::from_array(before.size).len();
    (0..3).all(|k| {
        after.bbox_min[k] >= before.bbox_min[k] - eps
            && after.bbox_max[k] <= before.bbox_max[k] + eps
    }) && after.is_valid_solid()
        && after.components == before.components
        && after.euler == before.euler
        && check_self_intersections(mesh, SELF_INTERSECTION_BUDGET) == OverlapCheck::Clear
}

/// Closed solid that is cut from or added to the part along one chain.
struct Tool {
    mesh: PolyMesh,
    convex: bool,
    /// Volume between the edge and the bevel strip, from the profile areas.
    volume: f64,
    strip_area: f64,
}

impl Tool {
    /// Cut the tool from `part` or add it. `Err` carries an upper limit for the next width, which
    /// is infinite because a failure here does not tell how much room there is.
    fn apply(&self, part: &PolyMesh, before: &MeshInvariants, op_id: u32) -> Result<PolyMesh, f64> {
        let unknown = f64::INFINITY;
        let (op, expected) = if self.convex {
            (BoolOp::Difference, -self.volume)
        } else {
            (BoolOp::Union, self.volume)
        };
        let (mut out, nudges) =
            with_tool_nudge_report(|| boolean_op(part, &self.mesh, op, None, op_id))
                .map_err(|_| unknown)?;
        let gained = out.signed_volume() - part.signed_volume();
        if !nudges.is_empty() || (gained - expected).abs() > VOLUME_TOL * self.volume {
            return Err(unknown);
        }
        let mut wall_area = 0.0;
        for fi in crate::cancel::watch(0..out.faces.len()) {
            if out.faces[fi].has_tag(BACK_TAG) {
                // The outer side of the tool met another part of the solid.
                return Err(unknown);
            }
            if out.faces[fi].has_tag(WALL_TAG) {
                wall_area += out.face_area(fi);
                out.faces[fi].tags.retain(|t| t != WALL_TAG);
                out.faces[fi].add_tag("bevel");
            }
        }
        if wall_area > 0.02 * self.strip_area || !is_sound(&out, before) {
            return Err(unknown);
        }
        Ok(out)
    }
}

/// Cross-section of the tool at one chain vertex.
struct Section {
    /// Ring of points: past the first rail, the inner arc points, past the second rail, then the
    /// outer side.
    ring: Vec<Vec3>,
    area: f64,
    centroid: Vec3,
}

impl Surface {
    /// `None` if the mesh is not a consistently oriented closed surface.
    fn new(mesh: &PolyMesh) -> Option<Self> {
        let mesh = mesh.triangulated();
        let mut half_edges = HashMap::with_capacity(mesh.faces.len() * 3);
        for (fi, f) in crate::cancel::watch(mesh.faces.iter().enumerate()) {
            for i in 0..3 {
                if half_edges
                    .insert((f.verts[i], f.verts[(i + 1) % 3]), fi)
                    .is_some()
                {
                    return None;
                }
            }
        }
        let normals = (0..mesh.faces.len()).map(|f| mesh.face_normal(f)).collect();
        Some(Self {
            mesh,
            normals,
            half_edges,
        })
    }

    fn faces_of(&self, (u, v): Edge) -> Option<(usize, usize)> {
        Some((
            *self.half_edges.get(&(u, v))?,
            *self.half_edges.get(&(v, u))?,
        ))
    }

    fn is_sharp(&self, e: Edge) -> bool {
        self.faces_of(e).is_some_and(|(l, r)| {
            self.normals[l].dot(self.normals[r]) < SHARP_DEG.to_radians().cos()
        })
    }

    /// Both sides are facets of one curved surface, so this is not an edge of the ideal solid.
    fn is_facet_edge(&self, e: Edge) -> bool {
        let Some((l, r)) = self.faces_of(e) else {
            return false;
        };
        let (Some(a), Some(b)) = (self.mesh.faces[l].surface, self.mesh.faces[r].surface) else {
            return false;
        };
        a == b
            && self
                .mesh
                .surfaces
                .get(a.id as usize)
                .is_some_and(|s| !matches!(s, AnalyticSurface::Plane { .. }))
    }

    /// Corner of the triangle left of `(u, v)` that is on neither end.
    fn opposite(&self, u: usize, v: usize) -> Option<usize> {
        let f = &self.mesh.faces[*self.half_edges.get(&(u, v))?];
        f.verts.iter().copied().find(|&x| x != u && x != v)
    }

    /// Split `edges` into simple chains and the edges that meet others at corners. `None` if an
    /// open chain ends anywhere but on a continuing sharp edge.
    fn chains(&self, edges: &[Edge]) -> Option<(Vec<Chain>, Vec<Edge>)> {
        let mut next: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for &(u, v) in edges {
            self.faces_of((u, v))?;
            next.entry(u).or_default().push(v);
            next.entry(v).or_default().push(u);
        }
        let (mut chains, mut rest) = (Vec::new(), Vec::new());
        let mut seen: HashSet<usize> = HashSet::new();
        for &start in crate::cancel::watch(next.keys()) {
            if !seen.insert(start) {
                continue;
            }
            let mut component = vec![start];
            let mut i = 0;
            while i < component.len() {
                for &x in &next[&component[i]] {
                    if seen.insert(x) {
                        component.push(x);
                    }
                }
                i += 1;
            }
            if component.iter().any(|v| next[v].len() > 2) {
                for &v in &component {
                    rest.extend(next[&v].iter().filter(|&&x| v < x).map(|&x| (v, x)));
                }
                continue;
            }
            let end = component.iter().copied().find(|v| next[v].len() == 1);
            let closed = end.is_none();
            let mut verts = vec![end.unwrap_or(start)];
            while let Some(&v) = verts.last() {
                let prev = verts.len().checked_sub(2).map(|k| verts[k]);
                match next[&v].iter().copied().find(|&x| Some(x) != prev) {
                    Some(x) if x != verts[0] => verts.push(x),
                    _ => break,
                }
            }
            if closed && verts.len() < 3 {
                return None;
            }
            let n = verts.len();
            let (before, after) = if closed {
                (verts[n - 1], verts[0])
            } else {
                (
                    self.continuation(verts[1], verts[0])?,
                    self.continuation(verts[n - 2], verts[n - 1])?,
                )
            };
            chains.push(Chain {
                verts,
                closed,
                before,
                after,
            });
        }
        rest.sort_unstable();
        Some((chains, rest))
    }

    /// End of the sharp edge that carries `from -> at` on within 45 degrees.
    fn continuation(&self, from: usize, at: usize) -> Option<usize> {
        let p = &self.mesh.verts;
        let dir = (p[at] - p[from]).normalized();
        let mut best: Option<(f64, usize)> = None;
        let mut x = from;
        loop {
            x = self.opposite(at, x)?;
            if x == from {
                break;
            }
            let along = (p[x] - p[at]).normalized().dot(dir);
            if along > best.map_or(std::f64::consts::FRAC_1_SQRT_2, |b| b.0)
                && self.is_sharp((at, x))
            {
                best = Some((along, x));
            }
        }
        best.map(|b| b.1)
    }

    /// Walk from vertex `at` along the surface in the plane with normal `plane`, through the
    /// triangles between the edges to `prev` and `next` on one side of the chain, until the
    /// distance from the line `(at, axis)` is `width`. `Err` is the room if a sharp edge comes
    /// first.
    #[expect(
        clippy::too_many_arguments,
        reason = "a walk is defined by its corner, its plane and its length"
    )]
    fn walk(
        &self,
        at: usize,
        prev: usize,
        next: usize,
        left: bool,
        plane: Vec3,
        axis: Vec3,
        width: f64,
    ) -> Result<Vec3, f64> {
        let verts = &self.mesh.verts;
        let p = verts[at];
        let ahead = |v: usize| (verts[v] - p).dot(plane) >= 0.0;
        let distance = |q: Vec3| (q - p).cross(axis).len();
        let blocked = 0.0;

        // The first triangle whose far edge crosses the plane.
        let (mut x, end) = if left { (next, prev) } else { (prev, next) };
        let (mut a, mut b) = loop {
            let y = self.opposite(at, x).ok_or(blocked)?;
            if ahead(x) != ahead(y) {
                break (x, y);
            }
            if y == end {
                return Err(blocked);
            }
            x = y;
        };
        // Always leaves the current triangle over its half-edge `(a, b)`.
        let mut from = p;
        for _ in 0..self.mesh.faces.len() {
            let (da, db) = ((verts[a] - p).dot(plane), (verts[b] - p).dot(plane));
            let to = verts[a].lerp(verts[b], (da / (da - db)).clamp(0.0, 1.0));
            if distance(to) >= width {
                let (mut lo, mut hi) = (0.0, 1.0);
                for _ in 0..60 {
                    let mid = 0.5 * (lo + hi);
                    if distance(from.lerp(to, mid)) < width {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                return Ok(from.lerp(to, hi));
            }
            if self.is_sharp((a, b)) {
                return Err(0.9 * distance(to));
            }
            from = to;
            let c = self.opposite(b, a).ok_or(blocked)?;
            if ahead(c) == ahead(a) {
                a = c;
            } else {
                b = c;
            }
        }
        Err(blocked)
    }

    /// Bevel one chain of `part` at the largest step of `width` that works.
    #[expect(
        clippy::too_many_arguments,
        reason = "one step over state prepared once by bevel_by_sweep"
    )]
    fn bevel_chain(
        &self,
        chain: &Chain,
        part: &PolyMesh,
        before: &MeshInvariants,
        width: f64,
        min_width: f64,
        segments: usize,
        op_id: u32,
    ) -> Option<(PolyMesh, f64)> {
        let mut limit = width;
        for step in WIDTH_STEPS {
            crate::cancel::check();
            let w = (width * step).min(limit);
            if w < min_width || w <= 0.0 {
                break;
            }
            match self
                .tool(chain, w, segments, op_id)
                .and_then(|tool| tool.apply(part, before, op_id))
            {
                Ok(m) => return Some((m, w)),
                Err(room) => limit = limit.min(room),
            }
        }
        None
    }

    fn tool(&self, chain: &Chain, width: f64, segments: usize, op_id: u32) -> Result<Tool, f64> {
        let pos = |v: usize| self.mesh.verts[v];
        let n = chain.verts.len();
        let edge_count = if chain.closed { n } else { n - 1 };

        // One side of the edge must be the solid all along the chain.
        let mut convex = None;
        for i in 0..edge_count {
            let (u, v) = (chain.verts[i], chain.verts[(i + 1) % n]);
            let (l, r) = self.faces_of((u, v)).ok_or(0.0)?;
            let into_left = self.normals[l].cross(pos(v) - pos(u));
            let is_convex = into_left.dot(self.normals[r]) < 0.0;
            if *convex.get_or_insert(is_convex) != is_convex {
                return Err(0.0);
            }
        }
        let convex = convex.ok_or(0.0)?;

        // Boolean seams have edges far shorter than the width. Where the sections of close
        // vertices would cross, drop the vertex with the smaller turn.
        let mut keep: Vec<usize> = (0..n).collect();
        let sections = loop {
            crate::cancel::check();
            let m = keep.len();
            if m < if chain.closed { 3 } else { 2 } {
                return Err(f64::INFINITY);
            }
            let at = |k: usize| pos(chain.verts[keep[k]]);
            let dirs = |k: usize| -> (Vec3, Vec3) {
                let p = at(k);
                let from = match (k, chain.closed) {
                    (0, false) => pos(chain.before),
                    _ => at((k + m - 1) % m),
                };
                let to = match (k + 1 == m, chain.closed) {
                    (true, false) => pos(chain.after),
                    _ => at((k + 1) % m),
                };
                ((p - from).normalized(), (to - p).normalized())
            };
            let mut sections = Vec::with_capacity(m);
            for (k, &i) in crate::cancel::watch(keep.iter().enumerate()) {
                let (d_in, d_out) = dirs(k);
                let prev = if i > 0 {
                    chain.verts[i - 1]
                } else {
                    chain.before
                };
                let next = chain.verts.get(i + 1).copied().unwrap_or(chain.after);
                let plane = (d_in + d_out).normalized();
                let rail = |left| self.walk(chain.verts[i], prev, next, left, plane, d_out, width);
                sections.push(section(
                    at(k),
                    rail(true)?,
                    rail(false)?,
                    d_out,
                    width,
                    segments,
                )?);
            }
            let mut drop = vec![false; m];
            for k in 0..if chain.closed { m } else { m - 1 } {
                let j = (k + 1) % m;
                let step = at(j) - at(k);
                let crossing = sections[k]
                    .ring
                    .iter()
                    .zip(&sections[j].ring)
                    .any(|(a, b)| (*b - *a).dot(step) < 0.2 * step.len_sq());
                if crossing {
                    let turn = |q: usize| {
                        if !chain.closed && (q == 0 || q + 1 == m) {
                            return -1.0;
                        }
                        let (a, b) = dirs(q);
                        a.dot(b)
                    };
                    let q = if turn(k) > turn(j) { k } else { j };
                    let clear = |x: usize| !drop[x % m];
                    if clear(q + m - 1) && clear(q + 1) {
                        drop[q] = true;
                    }
                }
            }
            if !drop.contains(&true) {
                break sections;
            }
            let mut dropped = drop.iter();
            keep.retain(|_| !dropped.next().is_some_and(|d| *d));
        };
        // The strip may only cut corners that are small against its width.
        let m = keep.len();
        for k in 0..if chain.closed { m } else { m - 1 } {
            let a = pos(chain.verts[keep[k]]);
            let b = pos(chain.verts[keep[(k + 1) % m]]);
            let dir = (b - a).normalized();
            let mut i = (keep[k] + 1) % n;
            while i != keep[(k + 1) % m] {
                if (pos(chain.verts[i]) - a).cross(dir).len() > 0.15 * width {
                    return Err(f64::INFINITY);
                }
                i = (i + 1) % n;
            }
        }
        self.sweep(chain, &keep, &sections, convex, segments, op_id)
    }

    /// Join the sections into a closed mesh.
    fn sweep(
        &self,
        chain: &Chain,
        keep: &[usize],
        sections: &[Section],
        convex: bool,
        segments: usize,
        op_id: u32,
    ) -> Result<Tool, f64> {
        let m = sections.len();
        let ring = sections[0].ring.len();
        let mut mesh = PolyMesh::new();
        mesh.materials = self.mesh.materials.clone();
        let mut volume = 0.0;
        for s in sections {
            for &p in &s.ring {
                mesh.add_vert(p);
            }
        }
        for k in 0..if chain.closed { m } else { m - 1 } {
            let j = (k + 1) % m;
            volume += 0.5
                * (sections[k].area + sections[j].area)
                * (sections[j].centroid - sections[k].centroid).len();
            let edge = (
                chain.verts[keep[k]],
                chain.verts[(keep[k] + 1) % chain.verts.len()],
            );
            let (face, _) = self.faces_of(edge).ok_or(0.0)?;
            let mat_id = self.mesh.faces[face].mat_id;
            for r in 0..ring {
                let q = (r + 1) % ring;
                let tag = if r < segments {
                    "bevel"
                } else if r == segments || r + 1 == ring {
                    WALL_TAG
                } else {
                    BACK_TAG
                };
                let (a, b) = (k * ring + r, k * ring + q);
                let (c, d) = (j * ring + q, j * ring + r);
                for tri in [[a, b, c], [a, c, d]] {
                    let fi = mesh.add_face(&tri[..], op_id, Some(tag));
                    mesh.faces[fi].mat_id = mat_id;
                }
            }
        }
        if !chain.closed {
            for (k, flip) in [(0, true), (m - 1, false)] {
                let centre = mesh.add_vert(self.mesh.verts[chain.verts[keep[k]]]);
                for r in 0..ring {
                    let (a, b) = (k * ring + r, k * ring + (r + 1) % ring);
                    let tri = if flip { [centre, b, a] } else { [centre, a, b] };
                    mesh.add_face(&tri[..], op_id, Some("bevel"));
                }
            }
        }
        mesh.ensure_outward_winding();
        if !MeshInvariants::compute(&mesh).is_valid_solid()
            || check_self_intersections(&mesh, SELF_INTERSECTION_BUDGET) != OverlapCheck::Clear
        {
            return Err(f64::INFINITY);
        }
        let strip_area = (0..mesh.faces.len())
            .filter(|&f| mesh.faces[f].has_tag("bevel"))
            .map(|f| mesh.face_area(f))
            .sum();
        Ok(Tool {
            mesh,
            convex,
            volume,
            strip_area,
        })
    }
}

/// Tool profile at `p` between the rails `r0` and `r1`, in the plane that holds the three points.
/// The arc touches the lines from `p` to the rails, so it is circular across the edge `axis`.
fn section(
    p: Vec3,
    r0: Vec3,
    r1: Vec3,
    axis: Vec3,
    width: f64,
    segments: usize,
) -> Result<Section, f64> {
    let (v0, v1) = (r0 - p, r1 - p);
    // Seen along the edge, both rails are `width` away.
    let across = |v: Vec3| v - axis * v.dot(axis);
    let cos = (across(v0).normalized().dot(across(v1).normalized())).clamp(-1.0, 1.0);
    let sin = (1.0 - cos * cos).sqrt();
    if sin < 0.05 {
        return Err(0.0);
    }
    let weight = (0.5 * (1.0 - cos)).sqrt();
    let arc: Vec<Vec3> = (0..=segments)
        .map(|s| match s {
            0 => r0,
            s if s == segments => r1,
            s if segments > 1 => eval_conic_arc(r0, r1, p, weight, s as f64 / segments as f64),
            _ => p,
        })
        .collect();

    let mut area = 0.0;
    for pair in arc.windows(2) {
        area += 0.5 * across(pair[0] - p).cross(across(pair[1] - p)).len();
    }
    let past = |rail: Vec3, inner: Vec3| {
        let chord = rail - inner;
        rail + chord * (REACH * width / across(chord).len().max(1e-300))
    };
    // Away from the surface on each side, and away from both at the edge itself. The last arc
    // piece can be almost parallel to the surface, so lift its end if it does not climb enough.
    let (up0, up1) = ((v0 * cos - v1) / sin, (v1 * cos - v0) / sin);
    let lifted = |end: Vec3, up: Vec3| {
        let height = across(end - p).dot(across(up).normalized()) / width;
        end + up * (END_LIFT - height).max(0.0)
    };
    let mut ring = arc.clone();
    ring[0] = lifted(past(r0, arc[1]), up0);
    ring[segments] = lifted(past(r1, arc[segments - 1]), up1);
    let half = (0.5 * (1.0 + cos)).sqrt();
    ring.push(ring[segments] + up1 * LIFT);
    ring.push(p - (v0 + v1) * (LIFT / (2.0 * half)));
    ring.push(ring[0] + up0 * LIFT);
    Ok(Section {
        ring,
        area,
        centroid: (p + r0 + r1) / 3.0,
    })
}
