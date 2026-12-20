//! Compact parametric sedan. Longitudinal sections define the shell and glass.
//! The same mesh is instanced twice and projected using the measured lamp tracks.
use bytemuck::{Pod, Zeroable};
use std::f32::consts::TAU;

type Point = [f32; 3];

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Vertex {
    xyz: Point,
    finish: f32,
}

#[derive(Default)]
pub(crate) struct Car(Vec<Vertex>);

impl Car {
    fn quad(&mut self, a: Point, b: Point, c: Point, d: Point, finish: f32) {
        self.0
            .extend([a, b, c, a, c, d].map(|xyz| Vertex { xyz, finish }));
    }

    fn wheel(&mut self, at: f32, sign: f32) {
        let tire = |r: f32, angle: f32, ofs: f32| {
            [sign * ofs, 0.338 + r * angle.sin(), at + r * angle.cos()]
        };
        for i in 0..28 {
            let a = i as f32 * TAU / 28.;
            let b = (i + 1) as f32 * TAU / 28.;
            for (inset, r, outer, s, mat) in [
                (0.792, 0.355, 0.942, 0.355, 3.),
                (0.942, 0.355, 0.967, 0.302, 3.),
                (0.967, 0.302, 0.969, 0.244, 3.),
                (0.969, 0.244, 0.962, 0.218, 2.),
                (0.962, 0.218, 0.96, 0., 4.),
            ] {
                self.quad(
                    tire(r, a, inset),
                    tire(r, b, inset),
                    tire(s, b, outer),
                    tire(s, a, outer),
                    mat,
                );
            }
            if i < 14 {
                self.quad(
                    tire(0.378, a, 0.932),
                    tire(0.378, b, 0.932),
                    tire(0.36, b, 0.951),
                    tire(0.36, a, 0.951),
                    0.,
                );
            }
        }
    }

    fn sedan() -> Self {
        let mut car = Self::default();
        // z, half-width, shoulder height, roof height and roof half-width.
        let sections: [[f32; 5]; 15] = [
            [-0.085, 0.713, 0.576, 0.634, 0.63],
            [0.016, 0.834, 0.668, 0.731, 0.75],
            [0.275, 0.895, 0.757, 0.810, 0.81],
            [0.79, 0.923, 0.856, 0.893, 0.816],
            [1.13, 0.914, 0.898, 0.951, 0.828],
            [1.34, 0.913, 0.922, 1.109, 0.803],
            [1.93, 0.917, 0.958, 1.436, 0.731],
            [2.18, 0.917, 0.962, 1.487, 0.727],
            [2.67, 0.913, 0.972, 1.496, 0.725],
            [3.13, 0.917, 0.991, 1.45, 0.719],
            [3.51, 0.925, 1.018, 1.303, 0.71],
            [3.92, 0.922, 1.016, 1.108, 0.755],
            [4.24, 0.901, 1.003, 1.044, 0.784],
            [4.47, 0.843, 0.931, 0.964, 0.795],
            [4.56, 0.736, 0.802, 0.855, 0.676],
        ];
        for sign in [-1., 1.] {
            let hull = |[z, w, b, h, r]: [f32; 5]| {
                [
                    [0., 0.182, z],
                    [sign * (w - 0.06), 0.185, z],
                    [sign * (w - 0.029), 0.236, z],
                    [sign * (w - 0.014), 0.309, z],
                    [sign * (w - 0.008), b * 0.763, z],
                    [sign * w, b - 0.083, z],
                    [sign * w, b - 0.045, z],
                    [sign * (w - 0.034), b, z],
                    [sign * (w - 0.037), b + 0.014, z],
                    [sign * r, h - 0.01, z],
                    [sign * r * 0.949, h + 0.012, z],
                    [0., h + 0.043, z],
                ]
            };
            for (i, pair) in sections.windows(2).enumerate() {
                let (a, b) = (hull(pair[0]), hull(pair[1]));
                for j in 0..a.len() - 1 {
                    let finish = match j {
                        0 => 3.,
                        1 | 7 if (3..11).contains(&i) => 2.,
                        8 if (4..11).contains(&i) => 1.,
                        10 if (4..6).contains(&i) || (9..11).contains(&i) => 1.,
                        _ => 0.,
                    };
                    car.quad(a[j], b[j], b[j + 1], a[j + 1], finish);
                }
            }
            for n in [0, 14] {
                let a = hull(sections[n]);
                for j in 1..a.len() - 2 {
                    let z = a[j][2];
                    car.quad([0., a[j][1], z], a[j], a[j + 1], [0., a[j + 1][1], z], 0.);
                }
            }
            // Pillars and wet window trim.
            for (n, tilt, width) in [(4, 0.73, 0.051), (7, 0.03, 0.091), (10, -0.37, 0.095)] {
                let [z, w, b, _, _] = sections[n];
                let high = if n == 4 { 1.426 } else { 1.457 };
                let a = [sign * (w - 0.031), b, z];
                let c = [sign * 0.741, high, z + tilt + width];
                car.quad(a, [a[0], b, z + width], c, [c[0], high, c[2] - width], 0.);
            }
            for (z, w, b) in [(2.12, 0.925, 0.886), (3.18, 0.926, 0.914)] {
                car.quad(
                    [sign * w, b, z],
                    [sign * w, b, z + 0.157],
                    [sign * w, b + 0.023, z + 0.159],
                    [sign * w, b + 0.031, z + 0.016],
                    2.,
                );
            }
            // Mirrors taper towards the A-pillar.
            for (y, dy, mat) in [(1.009, 0.086, 0.), (1.044, 0.012, 2.)] {
                car.quad(
                    [sign * 0.862, y, 1.49],
                    [sign * 1.048, y + 0.02, 1.427],
                    [sign * 1.066, y + dy + 0.009, 1.483],
                    [sign * 0.864, y + dy, 1.536],
                    mat,
                );
            }
            for z in [0.819, 3.619] {
                car.wheel(z, sign);
            }
            car.quad(
                [sign * 0.906, 0.74, 4.13],
                [sign * 0.889, 0.72, 4.30],
                [sign * 0.861, 0.862, 4.44],
                [sign * 0.90, 0.88, 4.22],
                5.,
            );
        }
        car
    }

    pub fn upload(device: &wgpu::Device) -> (wgpu::Buffer, u32) {
        use wgpu::util::{BufferInitDescriptor, DeviceExt};
        let car = Self::sedan();
        let buffer = device.create_buffer_init(&BufferInitDescriptor {
            label: Some("Sedan cross sections"),
            contents: bytemuck::cast_slice(&car.0),
            usage: wgpu::BufferUsages::VERTEX,
        });
        (buffer, car.0.len() as u32)
    }
}
