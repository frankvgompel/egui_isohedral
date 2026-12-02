//! The prototile: canonical edge shapes, the outline derived from them, and the edits of the
//! editor (grab, drag, remove) as pure functions.

use crate::geom::{Affine2, Vec2, dist_to_segment, is_simple, vec2};
use crate::tactile::{EdgeShape, IsohedralTiling};

/// Canonical edge shapes, indexed by edge-shape id. Each is a polyline from (0, 0) to (1, 0);
/// the first half of a U edge may end at (1, y).
pub type Edges = Vec<Vec<Vec2>>;

/// Straight edges for every edge shape of `tiling`.
pub fn default_edges(tiling: &IsohedralTiling) -> Edges {
    vec![vec![Vec2::ZERO, Vec2::X]; tiling.num_edge_shapes()]
}

/// The prototile outline in tiling coordinates (tactile-js: `cacheTileShape`).
///
/// Walks `parts()`, so U and S edges are built from their canonical half. Every part
/// contributes its points except the one it shares with the previous part.
pub fn outline(tiling: &IsohedralTiling, edges: &[Vec<Vec2>]) -> Vec<Vec2> {
    let mut out = Vec::new();
    for part in tiling.parts() {
        let (m, ej) = (part.transform(), &edges[part.id()]);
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

/// The segment nearest to `p` within `r`, as the grip a node inserted there gets. Nothing
/// near a fixed point (a tiling vertex or the midpoint of an S edge).
pub fn segment_at(
    tiling: &IsohedralTiling,
    edges: &[Vec<Vec2>],
    view: Affine2,
    p: Vec2,
    r: f32,
) -> Option<Grip> {
    if fixed_points(tiling, edges, view).any(|q| q.distance(p) < r) {
        return None;
    }
    let segments = editable(tiling).flat_map(|(part, m, id, _)| {
        let m = view * m;
        edges[id].windows(2).enumerate().map(move |(i, s)| {
            let grip = Grip {
                part,
                id,
                idx: i + 1,
                u_mid: false,
            };
            (
                dist_to_segment(p, m.transform_point2(s[0]), m.transform_point2(s[1])),
                grip,
            )
        })
    });
    nearest(segments, r)
}

/// Takes hold of the node at `p`, or inserts one on the segment at `p` (tactile-js: `startEdit`).
pub fn grab(
    tiling: &IsohedralTiling,
    edges: &mut [Vec<Vec2>],
    view: Affine2,
    p: Vec2,
    r: f32,
) -> Option<Grip> {
    if let Some(grip) = node_at(tiling, edges, view, p, r) {
        return Some(grip);
    }
    let grip = segment_at(tiling, edges, view, p, r)?;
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
    use crate::geom::vec2;
    use crate::tactile::get_tiling_type;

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
            let o = outline(&t, &default_edges(&t));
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
                is_valid(&t, &outline(&t, &default_edges(&t))),
                "{}",
                t.tiling_type()
            );
        }
    }

    /// IH30 crosses itself from v0 ≈ 0.49 (the README screenshot uses 0.5137); IH51 collapses
    /// to a segment at (0.5, 0.5, 0.5).
    #[test]
    fn overlapping_prototiles_are_invalid() {
        let valid = |t: &IsohedralTiling| is_valid(t, &outline(t, &default_edges(t)));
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
        assert!(is_valid(&t, &outline(&t, &edges)));
        edges[0] = vec![vec2(0., 0.), vec2(0.8, 0.3), vec2(0.2, 0.3), vec2(1., 0.)];
        assert!(!is_valid(&t, &outline(&t, &edges)));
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
        let grip = grab(&t, &mut edges, VIEW, on_segment, 8.0).expect("a segment");
        assert_eq!((grip.idx, edges[grip.id].len()), (1, 3));
        let to = on_segment + vec2(0.0, 20.0);
        drag(&t, &mut edges, VIEW, grip, to);
        assert_eq!(node_at(&t, &edges, VIEW, to, 8.0), Some(grip));
        assert!(is_valid(&t, &outline(&t, &edges)));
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
            assert_eq!(grab(&t, &mut edges, VIEW, p, 8.0), None, "{p}");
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
        let grip = grab(&t, &mut edges, VIEW, mid, 8.0).expect("the U midpoint");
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
