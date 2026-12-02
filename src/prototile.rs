//! The prototile: canonical edge shapes and the outline derived from them.

use crate::geom::Vec2;
use crate::tactile::IsohedralTiling;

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tactile::get_tiling_type;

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
}
