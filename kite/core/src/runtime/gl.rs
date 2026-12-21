// Fixed-function GL10 subset. Matrices are column major. Guest code supplies
// vertex data only. Shaders, framebuffer and draw limits belong to the player.
use super::{bridge::State, R};
use serde_json::json;
type Mat = [f32; 16];
const I: Mat = [
    1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
];
fn transform(m: Mat, v: [f32; 4]) -> [f32; 4] {
    std::array::from_fn(|r| (0..4).map(|c| m[4 * c + r] * v[c]).sum())
}
fn mul(a: Mat, b: Mat) -> Mat {
    let mut out = [0.; 16];
    for j in 0..4 {
        let s = j * 4;
        out[s..s + 4].copy_from_slice(&transform(a, [b[s], b[s + 1], b[s + 2], b[s + 3]]))
    }
    out
}
fn rotate(angle: f32, x: f32, y: f32, z: f32) -> R<Mat> {
    let norm = (x * x + y * y + z * z).sqrt();
    if norm == 0. {
        return Err("Zero rotation axis".into());
    }
    let (x, y, z) = (x / norm, y / norm, z / norm);
    let (s, c) = angle.to_radians().sin_cos();
    let t = 1. - c;
    Ok([
        t * x * x + c,
        t * x * y + s * z,
        t * x * z - s * y,
        0.,
        t * x * y - s * z,
        t * y * y + c,
        t * y * z + s * x,
        0.,
        t * x * z + s * y,
        t * y * z - s * x,
        t * z * z + c,
        0.,
        0.,
        0.,
        0.,
        1.,
    ])
}
pub struct Scene {
    pub renderer: i32,
    pub handle: i32,
    pub initialized: bool,
    active: usize,
    mat: [Mat; 2],
    stack: [Vec<Mat>; 2],
    color: [f32; 4],
    clear: [f32; 4],
    vertex: i32,
    dim: usize,
    stride: usize,
    depth: bool,
    vertices: Vec<[f32; 8]>,
    pub continuous: bool,
}
impl Default for Scene {
    fn default() -> Self {
        Self {
            renderer: 0,
            handle: 0,
            initialized: false,
            active: 0,
            mat: [I, I],
            stack: Default::default(),
            color: [1.; 4],
            clear: [0., 0., 0., 1.],
            vertex: 0,
            dim: 3,
            stride: 3,
            depth: false,
            vertices: vec![],
            continuous: true,
        }
    }
}
impl Scene {
    pub fn frame(&mut self) -> serde_json::Value {
        let batch = std::mem::take(&mut self.vertices);
        json!(["mesh", self.clear, batch, self.depth])
    }
    fn apply(&mut self, m: Mat) {
        self.mat[self.active] = mul(self.mat[self.active], m)
    }
}
fn triangles(mode: i32, indices: &[usize]) -> R<Vec<usize>> {
    if indices.len() > 3072 {
        return Err("Index limit".into());
    }
    Ok(match mode {
        4 if indices.len() % 3 == 0 => indices.to_vec(),
        5 => indices
            .windows(3)
            .enumerate()
            .flat_map(|(i, w)| {
                if i % 2 == 0 {
                    [w[0], w[1], w[2]]
                } else {
                    [w[1], w[0], w[2]]
                }
            })
            .collect(),
        6 => indices
            .windows(2)
            .skip(1)
            .flat_map(|w| [indices[0], w[0], w[1]])
            .collect(),
        _ => return Err("Unsupported GL primitive".into()),
    })
}
pub fn call(state: &mut State, name: &str, args: &[i32]) -> R<i32> {
    let a = |i: usize| args.get(i).copied().unwrap_or(0);
    let f = |i| f32::from_bits(a(i) as u32);
    let color = || [f(1), f(2), f(3), f(4)].map(|x| x.clamp(0., 1.));
    if matches!(name, "glDrawArrays" | "glDrawElements") {
        let g = &state.gl;
        let indices = if name == "glDrawElements" {
            if !matches!(a(3), 0x1401 | 0x1403) || !(0..=3072).contains(&a(2)) {
                return Err("GL index type or count".into());
            }
            let src = state.obj(a(4))?;
            let mask = if a(3) == 0x1401 { 255 } else { 65535 };
            src.array
                .get(src.position..src.position + a(2) as usize)
                .ok_or("Index buffer too short")?
                .iter()
                .map(|i| (i & mask) as usize)
                .collect::<Vec<_>>()
        } else {
            if a(2) < 0 || !(0..=3072).contains(&a(3)) {
                return Err("GL vertex range".into());
            }
            (a(2) as usize..a(2) as usize + a(3) as usize).collect()
        };
        let order = triangles(a(1), &indices)?;
        let n = order.len();
        if n > 3072 || n % 3 != 0 || g.vertices.len() + n > 3072 || g.vertex == 0 || a(2) < 0 {
            return Err("GL10 expects at most 1,024 triangles per frame".into());
        }
        state.fuel = state.fuel.checked_sub(n * 3).ok_or("Vertex budget")?;
        let buf = state.obj(g.vertex)?;
        let mut batch = Vec::with_capacity(n);
        let m = mul(g.mat[1], g.mat[0]);
        for k in order {
            let p = k * g.stride + buf.position;
            let src = buf
                .array
                .get(p..p + g.dim)
                .ok_or("Vertex buffer is too short")?;
            let mut v = [0., 0., 0., 1.];
            for (j, &x) in src.iter().enumerate() {
                v[j] = f32::from_bits(x as u32)
            }
            let [x, y, z, w] = transform(m, v);
            let [r, g, b, a] = g.color;
            let item = [x, y, z, w, r, g, b, a];
            if !item.iter().all(|x| x.is_finite() && x.abs() < 1e8) {
                return Err("Invalid 3D coordinate".into());
            }
            batch.push(item)
        }
        state.gl.vertices.extend(batch);
        return Ok(0);
    }
    let g = &mut state.gl;
    match name {
        "glClearColor" => g.clear = color(),
        "glClear" => {
            if a(1) & 0x4000 != 0 {
                g.vertices.clear()
            }
        }
        "glColor4f" => g.color = color(),
        "glViewport" if a(1) == 0 && a(2) == 0 && a(3) == 480 && a(4) == 760 => (),
        "glEnable" | "glDisable" if a(1) == 0xb71 => g.depth = name == "glEnable",
        "glEnableClientState" | "glDisableClientState" if a(1) == 0x8074 => (),
        "glMatrixMode" => {
            g.active = match a(1) {
                0x1700 => 0,
                0x1701 => 1,
                _ => return Err("Unsupported matrix mode".into()),
            }
        }
        "glLoadIdentity" => g.mat[g.active] = I,
        "glPushMatrix" => {
            if g.stack[g.active].len() >= 32 {
                return Err("Matrix stack full".into());
            }
            g.stack[g.active].push(g.mat[g.active])
        }
        "glPopMatrix" => g.mat[g.active] = g.stack[g.active].pop().ok_or("Empty matrix stack")?,
        "glTranslatef" => {
            let mut m = I;
            m[12] = f(1);
            m[13] = f(2);
            m[14] = f(3);
            g.apply(m)
        }
        "glScalef" => {
            let mut m = I;
            m[0] = f(1);
            m[5] = f(2);
            m[10] = f(3);
            g.apply(m)
        }
        "glRotatef" => g.apply(rotate(f(1), f(2), f(3), f(4))?),
        "glFrustumf" | "glOrthof" => {
            let (l, r, b, t, n, z) = (f(1), f(2), f(3), f(4), f(5), f(6));
            if l == r || b == t || n == z {
                return Err("Invalid viewing volume".into());
            }
            let (w, h, d) = (r - l, t - b, z - n);
            if name == "glFrustumf" {
                if n <= 0. || z <= 0. {
                    return Err("Invalid frustum".into());
                }
                g.apply([
                    2. * n / w,
                    0.,
                    0.,
                    0.,
                    0.,
                    2. * n / h,
                    0.,
                    0.,
                    (r + l) / w,
                    (t + b) / h,
                    -(z + n) / d,
                    -1.,
                    0.,
                    0.,
                    -2. * z * n / d,
                    0.,
                ])
            } else {
                g.apply([
                    2. / w,
                    0.,
                    0.,
                    0.,
                    0.,
                    2. / h,
                    0.,
                    0.,
                    0.,
                    0.,
                    -2. / d,
                    0.,
                    -(r + l) / w,
                    -(t + b) / h,
                    -(z + n) / d,
                    1.,
                ])
            }
        }
        "glVertexPointer" => {
            if !(2..=4).contains(&a(1))
                || a(2) != 0x1406
                || !(0..=8192).contains(&a(3))
                || a(3) % 4 != 0
            {
                return Err("Expected GL_FLOAT vertices".into());
            }
            g.dim = a(1) as usize;
            g.stride = if a(3) == 0 { g.dim } else { a(3) as usize / 4 };
            g.vertex = a(4)
        }
        "glGetError" => (),
        _ => return Err(format!("Unsupported GL10 call {name}")),
    }
    Ok(0)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn primitive_order() {
        assert_eq!(triangles(5, &[0, 1, 2, 3]).unwrap(), [0, 1, 2, 2, 1, 3]);
        assert_eq!(triangles(6, &[4, 3, 2, 1]).unwrap(), [4, 3, 2, 4, 2, 1]);
        assert!(triangles(4, &[1, 2]).is_err())
    }
    #[test]
    fn perspective_rotation_order() {
        let m = rotate(90., 0., 0., 1.).unwrap();
        let mut t = I;
        t[12] = 3.;
        let p = transform(mul(t, m), [1., 0., 0., 1.]);
        assert!((p[0] - 3.).abs() < 0.0001 && (p[1] - 1.).abs() < 0.0001)
    }
}
