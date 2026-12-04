//! The prototile: canonical edge shapes, the curves and the outline derived from them, and
//! the edits of the editor (grab, drag, remove) as pure functions.

use crate::geom::{Affine2, TSPI_S, TSPI_U, Vec2, catmull_rom, dist_to_segment, is_simple, vec2};
use crate::tactile::{EdgeShape, IsohedralTiling};
use rand::RngExt;

/// Canonical edge shapes, indexed by edge-shape id. Each is a list of knots from (0, 0) to
/// (1, 0); the first half of a U edge may end at (1, y). See `curves` for what is drawn.
pub type Edges = Vec<Vec<Vec2>>;

/// Segments per span between two knots of a curved edge, in the editor and at zoom 1.
pub const SEGMENTS: usize = 8;

/// How edges are drawn: as curves through their knots, or as straight lines between them,
/// the way they were drawn before curves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EdgeStyle {
    #[default]
    Curves,
    Lines,
}

impl EdgeStyle {
    /// Segments per span between two knots: `curved` for curves, one for straight lines.
    pub fn segments(self, curved: usize) -> usize {
        match self {
            Self::Curves => curved,
            Self::Lines => 1,
        }
    }

    pub fn toggled(self) -> Self {
        match self {
            Self::Curves => Self::Lines,
            Self::Lines => Self::Curves,
        }
    }
}
/// Largest offset of a knot from the straight edge in `curved_edges`, in edge lengths.
const BEND: f32 = 0.3;

/// Straight edges for every edge shape of `tiling`.
pub fn default_edges(tiling: &IsohedralTiling) -> Edges {
    vec![vec![Vec2::ZERO, Vec2::X]; tiling.num_edge_shapes()]
}

/// Curved edges for a fresh tiling type, after the autodemo of tactile-js but with knots
/// instead of Bézier control points: two knots on a J edge, one on the canonical half of an
/// S edge, one plus the height of the midpoint on a U edge; I edges stay straight. The bend
/// halves until the prototile is valid, unless it overlaps with straight edges as well.
pub fn curved_edges(tiling: &IsohedralTiling, rng: &mut impl RngExt) -> Edges {
    let shapes: Vec<[f32; 4]> = (0..tiling.num_edge_shapes())
        .map(|_| std::array::from_fn(|_| rng.random_range(-1.0..1.0)))
        .collect();
    let shaped = |bend: f32| -> Edges {
        (shapes.iter().enumerate())
            .map(|(id, r)| match tiling.edge_shape(id) {
                EdgeShape::I => vec![Vec2::ZERO, Vec2::X],
                EdgeShape::J => vec![
                    Vec2::ZERO,
                    vec2(0.33 + 0.1 * r[0], bend * r[1]),
                    vec2(0.67 + 0.1 * r[2], bend * r[3]),
                    Vec2::X,
                ],
                // a canonical half is drawn at half size
                EdgeShape::S => vec![
                    Vec2::ZERO,
                    vec2(0.5 + 0.2 * r[0], 2.0 * bend * r[1]),
                    Vec2::X,
                ],
                EdgeShape::U => vec![
                    Vec2::ZERO,
                    vec2(0.5 + 0.2 * r[0], 2.0 * bend * r[1]),
                    vec2(1.0, 2.0 * bend * r[2]),
                ],
            })
            .collect()
    };
    let straight = default_edges(tiling);
    if !is_valid(tiling, &outline(tiling, &straight, SEGMENTS)) {
        return shaped(BEND); // straighter edges would not help
    }
    let mut bend = BEND;
    while bend > 0.01 {
        let curved = shaped(bend);
        if is_valid(tiling, &outline(tiling, &curved, SEGMENTS)) {
            return curved;
        }
        bend *= 0.5;
    }
    straight
}

/// The edge shapes as drawn: a centripetal Catmull-Rom curve through the knots of every edge
/// shape that is not straight, flattened to `segments` per span between two knots. A U or S
/// shape is curved as a whole edge, both halves together, so it stays symmetric and smooth
/// through its midpoint; like `edges`, the result holds its canonical half.
pub fn curves(tiling: &IsohedralTiling, edges: &[Vec<Vec2>], segments: usize) -> Edges {
    let curve = |(id, knots): (usize, &Vec<Vec2>)| {
        let halves = match tiling.edge_shape(id) {
            EdgeShape::U => Some(&TSPI_U),
            EdgeShape::S => Some(&TSPI_S),
            _ => None,
        };
        let Some([first, second]) = halves else {
            return if straight(knots) {
                knots.clone()
            } else {
                catmull_rom(knots, segments)
            };
        };
        // the whole edge: the half, then its image in the second half back to (1, 0)
        let back = knots
            .iter()
            .rev()
            .skip(1)
            .map(|&p| second.transform_point2(p));
        let whole: Vec<Vec2> = knots
            .iter()
            .map(|&p| first.transform_point2(p))
            .chain(back)
            .collect();
        if straight(&whole) {
            return knots.clone();
        }
        let to_half = first.inverse();
        catmull_rom(&whole, segments)[..=(knots.len() - 1) * segments]
            .iter()
            .map(|&p| to_half.transform_point2(p))
            .collect()
    };
    edges.iter().enumerate().map(curve).collect()
}

/// Whether all knots lie on the line through the first and the last.
fn straight(knots: &[Vec2]) -> bool {
    let (a, b) = (knots[0], knots[knots.len() - 1]);
    (knots.iter()).all(|&p| (b - a).perp_dot(p - a).abs() < 1e-6)
}

/// The stretch of `curve` (from `curves` with `segments`) between knots `j` and `j + 1`.
fn span(curve: &[Vec2], knots: usize, j: usize, segments: usize) -> &[Vec2] {
    let step = if curve.len() == knots { 1 } else { segments };
    &curve[j * step..=(j + 1) * step]
}

/// `from` with every edge shape that has another number of knots than in `to` replaced by
/// knots spread evenly along its drawn curve, so that the two blend knot by knot.
pub fn conform(tiling: &IsohedralTiling, from: &[Vec<Vec2>], to: &[Vec<Vec2>]) -> Edges {
    let curves = curves(tiling, from, SEGMENTS);
    (from.iter().zip(to).zip(&curves))
        .map(|((from, to), curve)| {
            if from.len() == to.len() {
                from.clone()
            } else {
                resample(curve, to.len())
            }
        })
        .collect()
}

/// Knot by knot from `a` to `b`, which have the same shape (see `conform`).
pub fn blend(a: &[Vec<Vec2>], b: &[Vec<Vec2>], t: f32) -> Edges {
    (a.iter().zip(b))
        .map(|(a, b)| a.iter().zip(b).map(|(p, q)| p.lerp(*q, t)).collect())
        .collect()
}

/// `n` points (at least two) spread evenly along the polyline `line`, which keeps its ends.
fn resample(line: &[Vec2], n: usize) -> Vec<Vec2> {
    let lengths: Vec<f32> = line.windows(2).map(|s| s[0].distance(s[1])).collect();
    let total: f32 = lengths.iter().sum();
    let mut points = vec![line[0]];
    let (mut i, mut walked) = (0, 0.0);
    for k in 1..n - 1 {
        let goal = total * k as f32 / (n - 1) as f32;
        while i + 1 < lengths.len() && walked + lengths[i] < goal {
            walked += lengths[i];
            i += 1;
        }
        let t = ((goal - walked) / lengths[i].max(f32::EPSILON)).clamp(0.0, 1.0);
        points.push(line[i].lerp(line[i + 1], t));
    }
    points.push(line[line.len() - 1]);
    points
}

/// The prototile outline in tiling coordinates, with curved edges flattened to `segments` per
/// span (tactile-js: `cacheTileShape`).
///
/// Walks `parts()`, so U and S edges are built from their canonical half. Every part
/// contributes its points except the one it shares with the previous part.
pub fn outline(tiling: &IsohedralTiling, edges: &[Vec<Vec2>], segments: usize) -> Vec<Vec2> {
    let curves = curves(tiling, edges, segments);
    let mut out = Vec::new();
    for part in tiling.parts() {
        let (m, ej) = (part.transform(), &curves[part.id()]);
        let to_tile = |p: &Vec2| m.transform_point2(*p);
        if part.reversed() {
            out.extend(ej[..ej.len() - 1].iter().rev().map(to_tile));
        } else {
            out.extend(ej[1..].iter().map(to_tile));
        }
    }
    out
}

/// Whether copies of the prototile tile the plane without overlapping: the lattice does not
/// collapse and the outline neither crosses nor touches itself.
pub fn is_valid(tiling: &IsohedralTiling, outline: &[Vec2]) -> bool {
    tiling.t1().perp_dot(*tiling.t2()).abs() > 1e-6 && is_simple(outline)
}

/// An editable node of an edge shape, held through one of the parts the shape appears in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grip {
    /// Index of the part in `tiling.parts()`.
    pub part: usize,
    /// The node `edges[id][idx]`.
    pub id: usize,
    pub idx: usize,
    /// The midpoint of a U edge, which only moves along the perpendicular bisector.
    pub u_mid: bool,
}

// The functions below take a point `p` in the coordinates that `view` maps the tiling to
// (the editor canvas) and a grab distance `r` in the same units.

/// The editable node nearest to `p` within `r`.
pub fn node_at(
    tiling: &IsohedralTiling,
    edges: &[Vec<Vec2>],
    view: Affine2,
    p: Vec2,
    r: f32,
) -> Option<Grip> {
    let nodes = editable(tiling).flat_map(|(part, m, id, u)| {
        let (m, last) = (view * m, edges[id].len() - 1);
        (1..=last)
            .filter(move |&idx| idx < last || u)
            .map(move |idx| {
                let grip = Grip {
                    part,
                    id,
                    idx,
                    u_mid: idx == last,
                };
                (m.transform_point2(edges[id][idx]).distance(p), grip)
            })
    });
    nearest(nodes, r)
}

/// The stretch of drawn edge between two nodes nearest to `p` within `r`, as the grip a node
/// inserted there gets. Nothing near a fixed point (a tiling vertex or the midpoint of an S
/// edge).
pub fn segment_at(
    tiling: &IsohedralTiling,
    edges: &[Vec<Vec2>],
    view: Affine2,
    p: Vec2,
    r: f32,
    segments: usize,
) -> Option<Grip> {
    if fixed_points(tiling, edges, view).any(|q| q.distance(p) < r) {
        return None;
    }
    let curves = &curves(tiling, edges, segments);
    let spans = editable(tiling).flat_map(|(part, m, id, _)| {
        let (m, knots) = (view * m, edges[id].len());
        (0..knots - 1).map(move |j| {
            let grip = Grip {
                part,
                id,
                idx: j + 1,
                u_mid: false,
            };
            let d = (span(&curves[id], knots, j, segments).windows(2))
                .map(|s| dist_to_segment(p, m.transform_point2(s[0]), m.transform_point2(s[1])))
                .fold(f32::INFINITY, f32::min);
            (d, grip)
        })
    });
    nearest(spans, r)
}

/// Takes hold of the node at `p`, or inserts one on the edge at `p` (tactile-js: `startEdit`);
/// the edges are drawn with `segments` per span.
pub fn grab(
    tiling: &IsohedralTiling,
    edges: &mut [Vec<Vec2>],
    view: Affine2,
    p: Vec2,
    r: f32,
    segments: usize,
) -> Option<Grip> {
    if let Some(grip) = node_at(tiling, edges, view, p, r) {
        return Some(grip);
    }
    let grip = segment_at(tiling, edges, view, p, r, segments)?;
    let q = to_edge(tiling, view, grip)?.transform_point2(p);
    edges[grip.id].insert(grip.idx, q);
    Some(grip)
}

/// Moves the held node to `p`; a U midpoint stays on the perpendicular bisector
/// (tactile-js: `moveEdit`).
pub fn drag(tiling: &IsohedralTiling, edges: &mut [Vec<Vec2>], view: Affine2, grip: Grip, p: Vec2) {
    let Some(m) = to_edge(tiling, view, grip) else {
        return;
    };
    if let Some(node) = edges.get_mut(grip.id).and_then(|e| e.get_mut(grip.idx)) {
        let q = m.transform_point2(p);
        *node = if grip.u_mid { vec2(1.0, q.y) } else { q };
    }
}

/// Removes the inner node at `p`; returns whether there was one. A U midpoint stays.
pub fn remove(
    tiling: &IsohedralTiling,
    edges: &mut [Vec<Vec2>],
    view: Affine2,
    p: Vec2,
    r: f32,
) -> bool {
    match node_at(tiling, edges, view, p, r) {
        Some(grip) if !grip.u_mid => {
            edges[grip.id].remove(grip.idx);
            true
        }
        _ => false,
    }
}

/// The parts with an editable edge shape (not I): index, transform, edge-shape id, and
/// whether the part is the first half of a U edge, whose end point is the movable midpoint.
fn editable(tiling: &IsohedralTiling) -> impl Iterator<Item = (usize, Affine2, usize, bool)> + '_ {
    tiling
        .parts()
        .enumerate()
        .filter(|(_, s)| s.shape() != EdgeShape::I)
        .map(|(i, s)| {
            (
                i,
                s.transform(),
                s.id(),
                s.shape() == EdgeShape::U && !s.second(),
            )
        })
}

/// Points that never move: the tiling vertices and the midpoints of S edges.
fn fixed_points<'a>(
    tiling: &'a IsohedralTiling,
    edges: &'a [Vec<Vec2>],
    view: Affine2,
) -> impl Iterator<Item = Vec2> + 'a {
    tiling.parts().flat_map(move |s| {
        let (m, ej) = (view * s.transform(), &edges[s.id()]);
        let end = (s.shape() != EdgeShape::U).then(|| m.transform_point2(ej[ej.len() - 1]));
        std::iter::once(m.transform_point2(ej[0])).chain(end)
    })
}

/// From the coordinates of `view` to the canonical edge coordinates of the grip's part.
fn to_edge(tiling: &IsohedralTiling, view: Affine2, grip: Grip) -> Option<Affine2> {
    let part = tiling.parts().nth(grip.part)?;
    Some((view * part.transform()).inverse())
}

fn nearest<T>(candidates: impl Iterator<Item = (f32, T)>, r: f32) -> Option<T> {
    candidates
        .filter(|(d, _)| *d < r)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, t)| t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::{inside, vec2};
    use crate::tactile::get_tiling_type;
    use rand::{SeedableRng, rngs::SmallRng};

    /// Tiling type by its IH number.
    fn ih(n: usize) -> IsohedralTiling {
        (0..81)
            .map(|i| IsohedralTiling::new(get_tiling_type(i)))
            .find(|t| t.tiling_type().to_string() == format!("IH{n:02}"))
            .unwrap()
    }

    fn with_params(mut t: IsohedralTiling, p: &[f32]) -> IsohedralTiling {
        let mut params = t.parameters();
        params[..p.len()].copy_from_slice(p);
        t.set_parameters(&params);
        t
    }

    const EPS: f32 = 1e-5;

    /// With straight edges the outline visits every tiling vertex in order, with the
    /// midpoint of each U or S edge in between.
    #[test]
    fn straight_outline_runs_through_vertices() {
        for n in 0..81 {
            let t = IsohedralTiling::new(get_tiling_type(n));
            let o = outline(&t, &default_edges(&t), SEGMENTS);
            let v = t.vertices();
            let mut k = 0;
            for (i, &a) in v.iter().enumerate() {
                let b = v[(i + 1) % v.len()];
                if !o[k].abs_diff_eq(b, EPS) {
                    assert!(
                        o[k].abs_diff_eq((a + b) * 0.5, EPS),
                        "{}: midpoint of edge {i}",
                        t.tiling_type()
                    );
                    k += 1;
                }
                assert!(
                    o[k].abs_diff_eq(b, EPS),
                    "{}: end of edge {i}",
                    t.tiling_type()
                );
                k += 1;
            }
            assert_eq!(k, o.len(), "{}", t.tiling_type());
        }
    }

    /// `parts()` of IH04 (mostly S edges) against tactile-js `fd58ec3`, row order `a b tx c d ty`.
    /// Straight edges cannot tell an S half from a U half; these matrices can.
    #[test]
    fn parts_match_tactile_js() {
        const H: f32 = 0.144_337_57; // 1/(4√3)
        const R: f32 = 0.577_350_3; // 1/√3
        const C: f32 = 0.866_025_4; // √3/2
        let expected: [[f32; 6]; 10] = [
            [H, 0.25, -0.288_675_13, -0.25, H, 0.5],
            [-H, -0.25, 0.0, 0.25, -H, 0.0],
            [R, 0.0, 0.0, 0.0, R, 0.0],
            [H, -0.25, R, 0.25, H, 0.0],
            [-H, 0.25, C, -0.25, -H, 0.5],
            [-H, -0.25, C, 0.25, -H, 0.5],
            [H, 0.25, R, -0.25, H, 1.0],
            [R, 0.0, 0.0, 0.0, R, 1.0],
            [-H, 0.25, 0.0, -0.25, -H, 1.0],
            [H, -0.25, -0.288_675_13, 0.25, H, 0.5],
        ];
        let t = IsohedralTiling::new(get_tiling_type(3));
        assert_eq!(t.tiling_type().to_string(), "IH04");
        assert_eq!(t.parts().count(), expected.len());
        for (i, (part, e)) in t.parts().zip(expected).enumerate() {
            let [a, c, b, d, tx, ty] = part.transform().to_cols_array();
            for (got, want) in [a, b, tx, c, d, ty].into_iter().zip(e) {
                assert!((got - want).abs() < EPS, "IH04 part {i}: {got} != {want}");
            }
        }
    }

    #[test]
    fn default_prototiles_are_valid() {
        for n in 0..81 {
            let t = IsohedralTiling::new(get_tiling_type(n));
            assert!(
                is_valid(&t, &outline(&t, &default_edges(&t), SEGMENTS)),
                "{}",
                t.tiling_type()
            );
        }
    }

    /// IH30 crosses itself from v0 ≈ 0.49 (the README screenshot uses 0.5137); IH51 collapses
    /// to a segment at (0.5, 0.5, 0.5).
    #[test]
    fn overlapping_prototiles_are_invalid() {
        let valid = |t: &IsohedralTiling| is_valid(t, &outline(t, &default_edges(t), SEGMENTS));
        assert!(valid(&with_params(ih(30), &[0.45])));
        assert!(!valid(&with_params(ih(30), &[0.5137])));
        assert!(!valid(&with_params(ih(51), &[0.5, 0.5, 0.5])));
    }

    /// Edited edges count: a bump keeps IH01 valid, an edge that doubles back across itself not.
    #[test]
    fn edited_edges_are_checked() {
        let t = ih(1);
        let mut edges = default_edges(&t);
        edges[0] = vec![vec2(0., 0.), vec2(0.5, 0.2), vec2(1., 0.)];
        assert!(is_valid(&t, &outline(&t, &edges, SEGMENTS)));
        edges[0] = vec![vec2(0., 0.), vec2(0.8, 0.3), vec2(0.2, 0.3), vec2(1., 0.)];
        assert!(!is_valid(&t, &outline(&t, &edges, SEGMENTS)));
    }

    /// Curved edges are valid, the same for the same seed, and curved wherever the type has
    /// an edge that is not I.
    #[test]
    fn curved_edges_are_valid_and_reproducible() {
        for n in 0..81 {
            let t = IsohedralTiling::new(get_tiling_type(n));
            let bendable = (0..t.num_edge_shapes()).any(|id| t.edge_shape(id) != EdgeShape::I);
            for seed in 0..4 {
                let edges = curved_edges(&t, &mut SmallRng::seed_from_u64(seed));
                assert!(
                    is_valid(&t, &outline(&t, &edges, SEGMENTS)),
                    "{}",
                    t.tiling_type()
                );
                assert_eq!(edges, curved_edges(&t, &mut SmallRng::seed_from_u64(seed)));
                assert_eq!(edges != default_edges(&t), bendable, "{}", t.tiling_type());
            }
        }
    }

    /// Curved edges still tile: every sample point around the origin lies in exactly one tile,
    /// for every type. This needs neighbours to share their curves, and the U and S curves to
    /// be symmetric.
    #[test]
    fn curved_tilings_cover_the_plane_once() {
        for n in 0..81 {
            let t = IsohedralTiling::new(get_tiling_type(n));
            let o = outline(
                &t,
                &curved_edges(&t, &mut SmallRng::seed_from_u64(7)),
                SEGMENTS,
            );
            let tiles: Vec<Vec<Vec2>> = (t.fill_region(-8.0, -8.0, 8.0, 8.0).iter())
                .map(|tile| {
                    o.iter()
                        .map(|&p| tile.transform.transform_point2(p))
                        .collect()
                })
                .collect();
            for i in 0..20 {
                for j in 0..20 {
                    let p = vec2(i as f32 + 0.37, j as f32 + 0.61) * 0.15 - 1.5;
                    let count = tiles.iter().filter(|tile| inside(p, tile)).count();
                    assert_eq!(count, 1, "{} at {p}", t.tiling_type());
                }
            }
        }
    }

    /// Edges with other numbers of knots are resampled along their drawn curve, ends kept, so
    /// they blend knot by knot into the target; matching edges are left as they are.
    #[test]
    fn conform_and_blend() {
        for n in 0..81 {
            let t = IsohedralTiling::new(get_tiling_type(n));
            let to = curved_edges(&t, &mut SmallRng::seed_from_u64(1));
            for from in [
                default_edges(&t),
                curved_edges(&t, &mut SmallRng::seed_from_u64(2)),
            ] {
                let conformed = conform(&t, &from, &to);
                let drawn = curves(&t, &from, SEGMENTS);
                for (id, knots) in conformed.iter().enumerate() {
                    assert_eq!(knots.len(), to[id].len());
                    if from[id].len() == to[id].len() {
                        assert_eq!(knots, &from[id]);
                    }
                    assert_eq!((knots[0], knots.last()), (from[id][0], from[id].last()));
                    let on_curve = |q: &Vec2| {
                        let d = drawn[id]
                            .windows(2)
                            .map(|s| dist_to_segment(*q, s[0], s[1]));
                        d.fold(f32::INFINITY, f32::min) < 1e-5
                    };
                    assert!(knots.iter().all(on_curve), "{} edge {id}", t.tiling_type());
                }
                assert_eq!(blend(&conformed, &to, 0.0), conformed);
                assert_eq!(blend(&conformed, &to, 1.0), to);
            }
        }
    }

    /// Drawn as lines, the outline runs straight from knot to knot.
    #[test]
    fn lines_run_from_knot_to_knot() {
        let t = ih(1);
        let mut edges = default_edges(&t);
        edges[0] = vec![vec2(0., 0.), vec2(0.5, 0.4), vec2(1., 0.)];
        let segments = EdgeStyle::Lines.segments(SEGMENTS);
        assert_eq!(curves(&t, &edges, segments), edges);
        let (lines, curved) = (outline(&t, &edges, segments), outline(&t, &edges, SEGMENTS));
        assert!(lines.len() < curved.len());
    }

    /// A curved U or S edge has no kink at its midpoint: the first half runs on into the
    /// second in the same direction.
    #[test]
    fn curves_are_smooth_through_midpoints() {
        let (mut kinks, mut checked) = (0.0f32, [0; 2]);
        for n in 0..81 {
            let t = IsohedralTiling::new(get_tiling_type(n));
            let curves = curves(
                &t,
                &curved_edges(&t, &mut SmallRng::seed_from_u64(3)),
                SEGMENTS,
            );
            for (id, half) in curves.iter().enumerate() {
                let (tspi, i) = match t.edge_shape(id) {
                    EdgeShape::U => (&TSPI_U, 0),
                    EdgeShape::S => (&TSPI_S, 1),
                    _ => continue,
                };
                let [a, b] = [half.len() - 2, half.len() - 1].map(|k| half[k]);
                let into = tspi[0].transform_point2(b) - tspi[0].transform_point2(a);
                let out = tspi[1].transform_point2(a) - tspi[1].transform_point2(b);
                kinks = kinks.max(into.angle_to(out).abs());
                checked[i] += 1;
            }
        }
        assert!(checked.iter().all(|&c| c > 0), "{checked:?}");
        assert!(kinks < 0.2, "kink of {kinks} rad");
    }

    /// Pressing on the drawn curve between two nodes inserts a node there, also where the
    /// curve is further than the grab distance from the straight line between the nodes.
    #[test]
    fn nodes_are_inserted_on_the_curve() {
        let t = ih(1);
        let mut edges = default_edges(&t);
        edges[0] = vec![vec2(0., 0.), vec2(0.5, 0.4), vec2(1., 0.)];
        let part = t.parts().position(|s| s.id() == 0).unwrap();
        let view = Affine2::from_scale(Vec2::splat(1000.0));
        let m = view * t.parts().nth(part).unwrap().transform();
        let at = m.transform_point2(curves(&t, &edges, SEGMENTS)[0][SEGMENTS / 2]);
        let chord = dist_to_segment(
            at,
            m.transform_point2(edges[0][0]),
            m.transform_point2(edges[0][1]),
        );
        assert!(chord > 8.0, "{chord}");
        let grip = segment_at(&t, &edges, view, at, 8.0, SEGMENTS).expect("the curve");
        assert_eq!((grip.id, grip.idx), (0, 1));
    }

    /// 100 points per tiling unit, as on a canvas.
    const VIEW: Affine2 = Affine2::from_cols(vec2(100., 0.), vec2(0., 100.), Vec2::ZERO);

    /// Pressing on a segment inserts a node, dragging moves it, removing it restores the edge.
    #[test]
    fn grab_drag_remove() {
        let t = ih(1);
        let mut edges = default_edges(&t);
        let first = t.parts().next().unwrap();
        let on_segment = (VIEW * first.transform()).transform_point2(vec2(0.5, 0.0));
        let grip = grab(&t, &mut edges, VIEW, on_segment, 8.0, SEGMENTS).expect("a segment");
        assert_eq!((grip.idx, edges[grip.id].len()), (1, 3));
        let to = on_segment + vec2(0.0, 20.0);
        drag(&t, &mut edges, VIEW, grip, to);
        assert_eq!(node_at(&t, &edges, VIEW, to, 8.0), Some(grip));
        assert!(is_valid(&t, &outline(&t, &edges, SEGMENTS)));
        assert!(remove(&t, &mut edges, VIEW, to, 8.0));
        assert_eq!(edges, default_edges(&t));
    }

    /// Tiling vertices and S midpoints are fixed: a press there takes hold of nothing.
    #[test]
    fn fixed_points_are_not_editable() {
        let t = ih(4);
        let mut edges = default_edges(&t);
        let s_mids = t.parts().filter(|s| s.shape() == EdgeShape::S);
        let s_mids = s_mids.map(|s| (VIEW * s.transform()).transform_point2(Vec2::X));
        let vertices = t.vertices().iter().map(|&v| VIEW.transform_point2(v));
        for p in vertices.chain(s_mids) {
            assert_eq!(grab(&t, &mut edges, VIEW, p, 8.0, SEGMENTS), None, "{p}");
        }
        assert_eq!(edges, default_edges(&t));
    }

    /// The midpoint of a U edge moves along the perpendicular bisector only.
    #[test]
    fn u_midpoint_stays_on_bisector() {
        let t = ih(12);
        let mut edges = default_edges(&t);
        let u = t
            .parts()
            .find(|s| s.shape() == EdgeShape::U && !s.second())
            .unwrap();
        let mid = (VIEW * u.transform()).transform_point2(Vec2::X);
        let grip = grab(&t, &mut edges, VIEW, mid, 8.0, SEGMENTS).expect("the U midpoint");
        assert!(grip.u_mid);
        drag(&t, &mut edges, VIEW, grip, mid + vec2(15.0, 25.0));
        let end = *edges[grip.id].last().unwrap();
        assert!(end.x == 1.0 && end.y != 0.0, "{end}");
        // it cannot be removed either
        let at = (VIEW * u.transform()).transform_point2(end);
        assert!(!remove(&t, &mut edges, VIEW, at, 8.0));
        assert_eq!(edges[grip.id].len(), 2);
    }
}
