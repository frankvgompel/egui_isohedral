//! Geometry: glam types, polygon predicates and the coefficient arithmetic of the tactile port.

pub use glam::{Affine2, Vec2, mat2, vec2};

/// Affine transform from columns `[x_axis, y_axis, translation]` (glam/tactile-rs layout),
/// usable in `const` items.
pub const fn aff(m: [f32; 6]) -> Affine2 {
    Affine2::from_cols(vec2(m[0], m[1]), vec2(m[2], m[3]), vec2(m[4], m[5]))
}

/// Dot product of `coeffs` with the first `np` parameters, plus the constant term `coeffs[np]`.
pub(crate) fn ddot(coeffs: &[f32], params: &[f32], np: usize) -> f32 {
    coeffs[..np]
        .iter()
        .zip(params)
        .map(|(c, p)| c * p)
        .sum::<f32>()
        + coeffs[np]
}

/// Point from two coefficient blocks (tactile-js: `makePoint`).
pub(crate) fn fill_vector(coeffs: &[f32], params: &[f32], np: usize, v: &mut Vec2) {
    *v = vec2(
        ddot(coeffs, params, np),
        ddot(&coeffs[np + 1..], params, np),
    );
}

/// Affine transform from six coefficient blocks in row order `a b tx / c d ty`
/// (tactile-js: `makeMatrix`).
pub(crate) fn fill_affine(coeffs: &[f32], params: &[f32], np: usize, m: &mut Affine2) {
    let d = |k: usize| ddot(&coeffs[k * (np + 1)..], params, np);
    *m = aff([d(0), d(3), d(1), d(4), d(2), d(5)]);
}

/// Transform mapping (0, 0) to `p` and (1, 0) to `q` (tactile-js: `matchSeg`).
pub(crate) fn r_match(p: &Vec2, q: &Vec2) -> Affine2 {
    aff([q.x - p.x, q.y - p.y, p.y - q.y, q.x - p.x, p.x, p.y])
}

pub(crate) const M_ORIENTS: [Affine2; 4] = [
    aff([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]),   // IDENTITY
    aff([-1.0, 0.0, 0.0, -1.0, 1.0, 0.0]), // ROT
    aff([-1.0, 0.0, 0.0, 1.0, 1.0, 0.0]),  // FLIP
    aff([1.0, 0.0, 0.0, -1.0, 0.0, 0.0]),  // ROFL
];

/// Maps a canonical half edge onto the first and second half of a U edge:
/// the second half is the mirror image in the perpendicular bisector.
pub(crate) static TSPI_U: [Affine2; 2] = [
    aff([0.5, 0.0, 0.0, 0.5, 0.0, 0.0]),
    aff([-0.5, 0.0, 0.0, 0.5, 1.0, 0.0]),
];

/// Same for an S edge: the second half is a 180° rotation about (0.5, 0).
pub(crate) static TSPI_S: [Affine2; 2] = [
    aff([0.5, 0.0, 0.0, 0.5, 0.0, 0.0]),
    aff([-0.5, 0.0, 0.0, -0.5, 1.0, 0.0]),
];

/// Distance from `p` to the segment `a`–`b`.
pub fn dist_to_segment(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let len2 = ab.length_squared();
    let t = if len2 > 0.0 {
        ((p - a).dot(ab) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    p.distance(a + t * ab)
}

/// Whether the closed polygon `points` neither crosses nor touches itself.
pub fn is_simple(points: &[Vec2]) -> bool {
    let n = points.len();
    let edge = |i: usize| (points[i], points[(i + 1) % n]);
    (0..n).all(|i| {
        (i + 2..n)
            .filter(|&j| !(i == 0 && j == n - 1)) // neighbours across the closing edge
            .all(|j| !segments_meet(edge(i), edge(j)))
    })
}

/// Closer than this (in tiling units) counts as touching.
const TOUCH: f32 = 1e-5;

/// Whether two segments cross or touch.
fn segments_meet((a, b): (Vec2, Vec2), (c, d): (Vec2, Vec2)) -> bool {
    let crosses = (d - c).perp_dot(a - c) * (d - c).perp_dot(b - c) < 0.0
        && (b - a).perp_dot(c - a) * (b - a).perp_dot(d - a) < 0.0;
    let touches = [(a, c, d), (b, c, d), (c, a, b), (d, a, b)]
        .into_iter()
        .any(|(p, s, e)| dist_to_segment(p, s, e) < TOUCH);
    crosses || touches
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simple_polygons() {
        let square = [vec2(0., 0.), vec2(1., 0.), vec2(1., 1.), vec2(0., 1.)];
        let bowtie = [vec2(0., 0.), vec2(1., 1.), vec2(1., 0.), vec2(0., 1.)];
        // the fourth vertex touches the first edge: a zero-width neck
        let pinched = [
            vec2(0., 0.),
            vec2(2., 0.),
            vec2(2., 1.),
            vec2(1., 0.),
            vec2(0., 1.),
        ];
        assert!(is_simple(&square));
        assert!(!is_simple(&bowtie));
        assert!(!is_simple(&pinched));
        assert_eq!(
            dist_to_segment(vec2(0.5, 1.0), vec2(0., 0.), vec2(1., 0.)),
            1.0
        );
        assert_eq!(
            dist_to_segment(vec2(3.0, 4.0), vec2(0., 0.), vec2(0., 0.)),
            5.0
        );
    }
}
