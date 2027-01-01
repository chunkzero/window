//! Maps of 3D space.

pub(in crate::pipeline) type Vec3 = [f32; 3];
/// The columns of a linear map, then its translation.
pub(in crate::pipeline) type Affine = [Vec3; 4];

pub(in crate::pipeline) const IDENTITY: Affine = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [0.0; 3]];

pub(in crate::pipeline) fn add(a: Vec3, b: Vec3) -> Vec3 {
    std::array::from_fn(|i| a[i] + b[i])
}

pub(in crate::pipeline) fn sub(a: Vec3, b: Vec3) -> Vec3 {
    std::array::from_fn(|i| a[i] - b[i])
}

pub(in crate::pipeline) fn dot(a: Vec3, b: Vec3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub(in crate::pipeline) fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

pub(in crate::pipeline) fn normalize(a: Vec3) -> Vec3 {
    let length = dot(a, a).sqrt();
    if length == 0.0 { a } else { a.map(|c| c / length) }
}

/// Applies the linear part of `m` to `p`.
pub(in crate::pipeline) fn turn(m: &Affine, p: Vec3) -> Vec3 {
    std::array::from_fn(|i| m[0][i] * p[0] + m[1][i] * p[1] + m[2][i] * p[2])
}

pub(in crate::pipeline) fn apply(m: &Affine, p: Vec3) -> Vec3 {
    add(turn(m, p), m[3])
}

/// The map applying `inner`, then `outer`.
pub(in crate::pipeline) fn compose(outer: &Affine, inner: &Affine) -> Affine {
    [turn(outer, inner[0]), turn(outer, inner[1]), turn(outer, inner[2]), apply(outer, inner[3])]
}

/// The map undoing `m`, or `None` when `m` flattens space.
pub(in crate::pipeline) fn invert(m: &Affine) -> Option<Affine> {
    let [a, b, c, moved] = *m;
    let rows = [cross(b, c), cross(c, a), cross(a, b)];
    let determinant = dot(a, rows[0]);
    if determinant.abs() < 1e-9 {
        return None;
    }
    let linear = |column: usize| rows.map(|row| row[column] / determinant);
    let inverse = [linear(0), linear(1), linear(2), [0.0; 3]];
    Some([inverse[0], inverse[1], inverse[2], turn(&inverse, moved).map(|c| -c)])
}

pub(in crate::pipeline) fn translate(by: Vec3) -> Affine {
    [IDENTITY[0], IDENTITY[1], IDENTITY[2], by]
}

pub(in crate::pipeline) fn scale([x, y, z]: Vec3) -> Affine {
    [[x, 0.0, 0.0], [0.0, y, 0.0], [0.0, 0.0, z], [0.0; 3]]
}

/// A turn by `angle` radians around axis 0 (x), 1 (y) or 2 (z).
pub(in crate::pipeline) fn rotate(axis: usize, angle: f32) -> Affine {
    let (sin, cos) = angle.sin_cos();
    let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
    let mut m = IDENTITY;
    (m[a][a], m[a][b], m[b][a], m[b][b]) = (cos, sin, -sin, cos);
    m
}

pub(in crate::pipeline) fn quaternion([x, y, z, w]: [f32; 4]) -> Affine {
    [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y + z * w), 2.0 * (x * z - y * w)],
        [2.0 * (x * y - z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z + x * w)],
        [2.0 * (x * z + y * w), 2.0 * (y * z - x * w), 1.0 - 2.0 * (x * x + y * y)],
        [0.0; 3],
    ]
}
