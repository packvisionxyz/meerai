use std::f32::consts::PI;
use std::fs;
use std::path::Path;

#[derive(Default)]
struct Mesh {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    indices: Vec<u32>,
}

impl Mesh {
    fn add_box(&mut self, center: [f32; 3], half: [f32; 3]) {
        let faces: [([[f32; 3]; 4], [f32; 3]); 6] = [
            ([[-1.0, -1.0, 1.0], [1.0, -1.0, 1.0], [1.0, 1.0, 1.0], [-1.0, 1.0, 1.0]], [0.0, 0.0, 1.0]),
            ([[1.0, -1.0, -1.0], [-1.0, -1.0, -1.0], [-1.0, 1.0, -1.0], [1.0, 1.0, -1.0]], [0.0, 0.0, -1.0]),
            ([[1.0, -1.0, 1.0], [1.0, -1.0, -1.0], [1.0, 1.0, -1.0], [1.0, 1.0, 1.0]], [1.0, 0.0, 0.0]),
            ([[-1.0, -1.0, -1.0], [-1.0, -1.0, 1.0], [-1.0, 1.0, 1.0], [-1.0, 1.0, -1.0]], [-1.0, 0.0, 0.0]),
            ([[-1.0, 1.0, 1.0], [1.0, 1.0, 1.0], [1.0, 1.0, -1.0], [-1.0, 1.0, -1.0]], [0.0, 1.0, 0.0]),
            ([[-1.0, -1.0, -1.0], [1.0, -1.0, -1.0], [1.0, -1.0, 1.0], [-1.0, -1.0, 1.0]], [0.0, -1.0, 0.0]),
        ];
        for (corners, n) in faces {
            let base = self.positions.len() as u32;
            for c in corners {
                self.positions.push([
                    center[0] + c[0] * half[0],
                    center[1] + c[1] * half[1],
                    center[2] + c[2] * half[2],
                ]);
                self.normals.push(n);
            }
            self.indices
                .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }

    fn add_uv_sphere(&mut self, center: [f32; 3], radius: f32, stacks: u32, slices: u32) {
        let base = self.positions.len() as u32;
        for i in 0..=stacks {
            let phi = (i as f32 / stacks as f32) * PI;
            let (sin_p, cos_p) = phi.sin_cos();
            for j in 0..=slices {
                let theta = (j as f32 / slices as f32) * 2.0 * PI;
                let (sin_t, cos_t) = theta.sin_cos();
                let n = [sin_p * cos_t, cos_p, sin_p * sin_t];
                self.normals.push(n);
                self.positions.push([
                    center[0] + n[0] * radius,
                    center[1] + n[1] * radius,
                    center[2] + n[2] * radius,
                ]);
            }
        }
        let row = slices + 1;
        for i in 0..stacks {
            for j in 0..slices {
                let a = base + i * row + j;
                let b = a + row;
                let c = b + 1;
                let d = a + 1;
                if i > 0 {
                    self.indices.extend_from_slice(&[a, b, d]);
                }
                if i < stacks - 1 {
                    self.indices.extend_from_slice(&[d, b, c]);
                }
            }
        }
    }

    fn to_glb(&self, name: &str) -> Vec<u8> {
        let mut min_p = [f32::INFINITY; 3];
        let mut max_p = [f32::NEG_INFINITY; 3];
        for p in &self.positions {
            for k in 0..3 {
                min_p[k] = min_p[k].min(p[k]);
                max_p[k] = max_p[k].max(p[k]);
            }
        }
        let mut bin = Vec::with_capacity(
            self.positions.len() * 12 + self.normals.len() * 12 + self.indices.len() * 4,
        );
        let pos_off = bin.len();
        for p in &self.positions {
            for c in p {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        let pos_len = bin.len() - pos_off;

        let norm_off = bin.len();
        for n in &self.normals {
            for c in n {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        let norm_len = bin.len() - norm_off;

        let idx_off = bin.len();
        for i in &self.indices {
            bin.extend_from_slice(&i.to_le_bytes());
        }
        let idx_len = bin.len() - idx_off;
        while bin.len() % 4 != 0 {
            bin.push(0);
        }

        let mut json = format!(
            "{{\"asset\":{{\"version\":\"2.0\",\"generator\":\"mesh_gen\"}},\"scene\":0,\"scenes\":[{{\"nodes\":[0]}}],\"nodes\":[{{\"name\":\"{name}\",\"mesh\":0}}],\"materials\":[{{\"name\":\"{name}_mat\",\"pbrMetallicRoughness\":{{\"baseColorFactor\":[0.43,0.66,1.0,1.0],\"metallicFactor\":0.25,\"roughnessFactor\":0.4}}}}],\"meshes\":[{{\"name\":\"{name}\",\"primitives\":[{{\"attributes\":{{\"POSITION\":0,\"NORMAL\":1}},\"indices\":2,\"material\":0}}]}}],\"buffers\":[{{\"byteLength\":{}}}],\"bufferViews\":[{{\"buffer\":0,\"byteOffset\":{pos_off},\"byteLength\":{pos_len},\"target\":34962}},{{\"buffer\":0,\"byteOffset\":{norm_off},\"byteLength\":{norm_len},\"target\":34962}},{{\"buffer\":0,\"byteOffset\":{idx_off},\"byteLength\":{idx_len},\"target\":34963}}],\"accessors\":[{{\"bufferView\":0,\"componentType\":5126,\"count\":{},\"type\":\"VEC3\",\"min\":[{:.6},{:.6},{:.6}],\"max\":[{:.6},{:.6},{:.6}]}},{{\"bufferView\":1,\"componentType\":5126,\"count\":{},\"type\":\"VEC3\"}},{{\"bufferView\":2,\"componentType\":5125,\"count\":{},\"type\":\"SCALAR\"}}]}}",
            bin.len(),
            self.positions.len(),
            min_p[0],
            min_p[1],
            min_p[2],
            max_p[0],
            max_p[1],
            max_p[2],
            self.normals.len(),
            self.indices.len(),
        )
        .into_bytes();
        while json.len() % 4 != 0 {
            json.push(b' ');
        }
        let total = (12 + 8 + json.len() + 8 + bin.len()) as u32;
        let mut out = Vec::with_capacity(total as usize);
        out.extend_from_slice(b"glTF");
        out.extend_from_slice(&2u32.to_le_bytes());
        out.extend_from_slice(&total.to_le_bytes());
        out.extend_from_slice(&(json.len() as u32).to_le_bytes());
        out.extend_from_slice(b"JSON");
        out.extend_from_slice(&json);
        out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        out.extend_from_slice(b"BIN\0");
        out.extend_from_slice(&bin);
        out
    }
}

fn main() {
    let out_arg = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "assets/models/hero.glb".to_string());
    let mut mesh = Mesh::default();
    mesh.add_box([0.0, 0.25, 0.0], [0.6, 0.25, 0.6]);
    mesh.add_box([0.0, 0.72, 0.0], [0.28, 0.22, 0.28]);
    mesh.add_uv_sphere([0.0, 1.25, 0.0], 0.3, 12, 20);
    let out_path = Path::new(&out_arg);
    if let Some(parent) = out_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let bytes = mesh.to_glb("hero");
    fs::write(out_path, &bytes).expect("write GLB");
    println!(
        "wrote {} ({} bytes, {} tris)",
        out_path.display(),
        bytes.len(),
        mesh.indices.len() / 3
    );
}
