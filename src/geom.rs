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
    // most pairs are far apart: compare bounding boxes first
    let gap = |lo: Vec2, hi: Vec2| lo.cmpgt(hi + Vec2::splat(TOUCH)).any();
    if gap(a.min(b), c.max(d)) || gap(c.min(d), a.max(b)) {
        return false;
    }
    let crosses = (d - c).perp_dot(a - c) * (d - c).perp_dot(b - c) < 0.0
        && (b - a).perp_dot(c - a) * (b - a).perp_dot(d - a) < 0.0;
    let touches = [(a, c, d), (b, c, d), (c, a, b), (d, a, b)]
        .into_iter()
        .any(|(p, s, e)| dist_to_segment(p, s, e) < TOUCH);
    crosses || touches
}

/// Centripetal Catmull-Rom curve through `knots` (at least two), flattened to `n` segments
/// per span between two knots; the ends continue through mirrored phantom knots. Knot `k`
/// is hit exactly, at index `k * n`. Reversed knots give the reversed curve, and a
/// similarity that moves the knots moves the curve along.
pub fn catmull_rom(knots: &[Vec2], n: usize) -> Vec<Vec2> {
    let last = knots.len() as isize - 1;
    let knot = |i: isize| match i {
        -1 => 2.0 * knots[0] - knots[1],
        i if i > last => 2.0 * knots[last as usize] - knots[last as usize - 1],
        i => knots[i as usize],
    };
    let mut curve = vec![knots[0]];
    for i in 0..last {
        let [p0, p1, p2, p3] = [knot(i - 1), knot(i), knot(i + 1), knot(i + 2)];
        // centripetal: the parameter steps are the square roots of the knot distances
        let [d0, d1, d2] =
            [(p0, p1), (p1, p2), (p2, p3)].map(|(a, b)| a.distance(b).sqrt().max(1e-6));
        let m1 = ((p1 - p0) / d0 - (p2 - p0) / (d0 + d1) + (p2 - p1) / d1) * d1;
        let m2 = ((p2 - p1) / d1 - (p3 - p1) / (d1 + d2) + (p3 - p2) / d2) * d1;
        curve.extend((1..=n).map(|k| {
            // cubic Hermite from p1 to p2 with tangents m1 and m2
            let t = k as f32 / n as f32;
            let (t2, t3) = (t * t, t * t * t);
            p1 * (2.0 * t3 - 3.0 * t2 + 1.0)
                + m1 * (t3 - 2.0 * t2 + t)
                + p2 * (3.0 * t2 - 2.0 * t3)
                + m2 * (t3 - t2)
        }));
    }
    curve
}

/// Centre of area of the polygon `points`; their mean when it has no area.
pub fn centroid(points: &[Vec2]) -> Vec2 {
    let (mut area, mut sum) = (0.0, Vec2::ZERO);
    for (i, &a) in points.iter().enumerate() {
        let b = points[(i + 1) % points.len()];
        let cross = a.perp_dot(b);
        area += cross;
        sum += (a + b) * cross;
    }
    if area.abs() > 1e-9 {
        sum / (3.0 * area)
    } else {
        points.iter().sum::<Vec2>() / points.len() as f32
    }
}

/// Even-odd point-in-polygon test.
#[cfg(test)]
pub fn inside(p: Vec2, poly: &[Vec2]) -> bool {
    let mut c = false;
    for (i, &a) in poly.iter().enumerate() {
        let b = poly[(i + 1) % poly.len()];
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
            c = !c;
        }
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The curve hits every knot, reversed knots give the reversed curve, and a similarity
    /// moves the curve along.
    #[test]
    fn catmull_rom_through_knots() {
        let knots = [vec2(0., 0.), vec2(0.3, 0.4), vec2(0.35, -0.2), vec2(1., 0.)];
        let curve = catmull_rom(&knots, 8);
        assert_eq!(curve.len(), 3 * 8 + 1);
        for (k, &knot) in knots.iter().enumerate() {
            assert_eq!(curve[k * 8], knot);
        }
        let reversed: Vec<Vec2> = knots.iter().rev().copied().collect();
        let back = catmull_rom(&reversed, 8);
        assert!(
            curve
                .iter()
                .rev()
                .zip(&back)
                .all(|(a, b)| a.abs_diff_eq(*b, 1e-5))
        );
        let m = Affine2::from_scale_angle_translation(Vec2::splat(2.5), 0.7, vec2(3., -1.));
        let moved: Vec<Vec2> = knots.iter().map(|&p| m.transform_point2(p)).collect();
        let along = catmull_rom(&moved, 8);
        assert!(
            curve
                .iter()
                .zip(&along)
                .all(|(&a, b)| m.transform_point2(a).abs_diff_eq(*b, 1e-4))
        );
    }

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
