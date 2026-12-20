//! The avenue is built once, in metres. Species, paving, architecture and
//! vehicles share instanced indexed geometry. Only draw lists change per frame.
use crate::{
    assets::{Models, Shape, Vertex},
    scene::{Frame, ROAD},
};
use bytemuck::{Pod, Zeroable};
use glam::{Vec2, Vec3, Vec4, vec3};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

const WHITE: Vec3 = Vec3::ONE;
const WALK_START: f32 = -1.42;
const WALK_END: f32 = 2.22;
const TREE_X: f32 = 1.76;
const FAR_CURB: f32 = 11.64;
const STATIC: f32 = 0.;
const PAVER: f32 = 1.;
const ASPHALT: f32 = 2.;
const SOIL: f32 = 3.;
const CURB: f32 = 4.;
const WOOD: f32 = 5.;
const LEAF: f32 = 6.;
const CROWN: f32 = 7.;
const GRASS: f32 = 8.;
const STEEL: f32 = 9.;
const BODY: f32 = 10.;
const WINDOW: f32 = 12.;
const BULB: f32 = 13.;
const CONCRETE: f32 = 16.;
const PAINT: f32 = 17.;
const GRATE: f32 = 18.;
const WATER: f32 = 20.;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug)]
pub struct Instance {
    // Translation and rotation around +Y. Scale and material array index.
    pub pose: Vec4,
    pub scale: Vec4,
    pub tint: Vec4,
    // Actor (0=static), variant, UV offsets.
    pub detail: Vec4,
}
#[derive(Clone, Copy)]
struct Variants {
    models: [usize; 3],
    ranges: Vec3,
}
impl Variants {
    fn fixed(m: usize) -> Self {
        Self {
            models: [m; 3],
            ranges: vec3(0., 0., 130.),
        }
    }
}
#[derive(Clone, Copy)]
struct Object {
    obj: Instance,
    mesh: Variants,
    center: Vec3,
    radius: f32,
    half_size: Vec3,
}

// Detached leaves in a periodic, damped flutter. At the end of the flight
// the pitch/roll decay first, then the curved support points touch down.
struct Flight {
    object: Object,
    phase: f32,
    height: f32,
    drift: f32,
}
impl Flight {
    fn pose(&self, clock: f32) -> Object {
        let t = (clock + self.phase).rem_euclid(20.);
        let speed = 0.94 + 0.17 * (self.phase * 2.54).sin();
        let u = (t * speed / self.height).min(1.);
        let spin = t * (3.26 + speed) + self.phase;
        let (s, c) = spin.sin_cos();
        let a = (1. - u) * self.height;
        let weight = (a * 3.).min(1.);
        let impact = (t - self.height / speed).max(0.);
        let bounce = 0.021 * (impact * 13.).sin().abs() * (-impact * 9.).exp();
        let y = a * (1. + 0.024 * s) + bounce - (t - 18.3).max(0.).powi(2) * 0.043;
        let wind = vec3(
            -self.drift * (1. - u) + 0.17 * c * weight,
            y,
            (0.19 * s + 0.049 * c) * weight,
        );
        let mut obj = self.object.obj;
        obj.pose += wind.extend(0.85 * t.min(self.height / speed) + s * 0.76 * weight);
        obj.detail.z = (0.27 + 0.77 * s) * weight + 3. * bounce;
        obj.detail.w = (0.24 * c + 0.55 * (1.61 * spin).cos()) * weight;
        Object {
            obj,
            center: obj.pose.truncate(),
            mesh: self.object.mesh,
            radius: 0.16,
            half_size: Vec3::splat(0.16),
        }
    }
}
struct Seed(u32);
impl Seed {
    fn next(&mut self) -> f32 {
        let mut s = self.0;
        s ^= s << 13;
        s ^= s >> 17;
        s ^= s << 5;
        self.0 = s;
        (s >> 8) as f32 / 16777216.
    }
    fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.next()
    }
    fn index(&mut self, n: usize) -> usize {
        (n as f32 * self.next()) as usize
    }
}

#[derive(Default)]
struct Mesh {
    v: Vec<Vertex>,
    tri: Vec<u32>,
}
impl Mesh {
    fn face(&mut self, p: [Vec3; 4], n: Vec3) {
        let start = self.v.len() as u32;
        for (a, t) in p.into_iter().zip([Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y]) {
            self.v.push(Vertex::new(a, n, t));
        }
        self.tri.extend([0, 1, 2, 2, 3, 0].map(|i| i + start));
    }
    fn unit(models: &mut Models) {
        let mut cube = Self::default();
        for n in [
            Vec3::Y,
            Vec3::NEG_Y,
            Vec3::X,
            Vec3::NEG_X,
            Vec3::Z,
            Vec3::NEG_Z,
        ] {
            let u = if n.y.abs() > 0.5 {
                Vec3::X
            } else {
                Vec3::Y.cross(n)
            };
            let v = u.cross(n);
            cube.face(
                [n - u - v, n + u - v, n + u + v, n - u + v].map(|q| q * 0.5),
                n,
            );
        }
        models.insert("box", cube.v, cube.tri);
        let mut plane = Self::default();
        plane.face(
            [
                vec3(-0.5, 0., -0.5),
                vec3(0.5, 0., -0.5),
                vec3(0.5, 0., 0.5),
                vec3(-0.5, 0., 0.5),
            ],
            Vec3::Y,
        );
        // Each paver has its own top, angled bevel and vertical walls.
        let mut brick = Self::default();
        let rim = |w: f32, h: f32, d: f32| {
            [
                vec3(-w, h, -d),
                vec3(w, h, -d),
                vec3(w, h, d),
                vec3(-w, h, d),
            ]
        };
        let a = rim(0.134, 0., 0.064);
        let b = rim(0.139, -0.004, 0.069);
        let c = rim(0.139, -0.019, 0.069);
        brick.face(a, Vec3::Y);
        for i in 0..4 {
            let j = (i + 1) % 4;
            let n = [Vec3::NEG_Z, Vec3::X, Vec3::Z, Vec3::NEG_X][i];
            brick.face([a[i], a[j], b[j], b[i]], (Vec3::Y + n).normalize());
            brick.face([b[i], b[j], c[j], c[i]], n);
        }
        models.insert("brick", brick.v, brick.tri);
        models.insert("plane", plane.v, plane.tri);
        let mut tube = Self::default();
        for i in 0..12 {
            let p = |idx: i32| {
                let (s, c) = (idx as f32 * TAU / 12.).sin_cos();
                vec3(s, 0., c) * 0.5
            };
            let a = p(i);
            let b = p(i + 1);
            let h = Vec3::Y * 0.5;
            tube.face([a + h, b + h, b - h, a - h], (a + b).normalize());
            tube.face([h, a + h, b + h, h], Vec3::Y);
        }
        models.insert("post", tube.v, tube.tri);
    }
}

pub struct World {
    pub models: Models,
    objects: Vec<Object>,
    dew: [usize; 16],
    flights: Vec<Flight>,
}
impl World {
    pub fn new(mut models: Models) -> Self {
        Mesh::unit(&mut models);
        let dew = std::array::from_fn(|i| models.ids[&format!("dew{i}")]);
        let mut world = Self {
            models,
            dew,
            objects: Vec::with_capacity(150000),
            flights: Vec::new(),
        };
        world.street();
        world.water();
        world.planting();
        world.litter();
        world.buildings();
        world.traffic();
        world
    }
    fn single(&self, name: &str) -> Variants {
        Variants::fixed(self.models.ids[name])
    }
    fn lod(&self, base: &str, ranges: Vec3) -> Variants {
        Variants {
            models: std::array::from_fn(|i| self.models.ids[&format!("{base}{i}")]),
            ranges,
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn add(
        &mut self,
        mesh: Variants,
        p: Vec3,
        yaw: f32,
        size: Vec3,
        tex: u32,
        kind: f32,
        color: Vec3,
    ) -> &mut Instance {
        let Shape {
            center,
            radius,
            half_size,
            ..
        } = self.models.shapes[mesh.models[0]];
        let c = center * size;
        let b = half_size * size.abs();
        let (s, t) = yaw.sin_cos();
        self.objects.push(Object {
            center: p + vec3(c.x * t + c.z * s, c.y, c.z * t - c.x * s),
            radius: radius * size.abs().max_element(),
            half_size: vec3(
                t.abs() * b.x + s.abs() * b.z,
                b.y,
                s.abs() * b.x + t.abs() * b.z,
            ),
            obj: Instance {
                pose: p.extend(yaw),
                scale: size.extend(tex as f32),
                tint: color.extend(kind),
                detail: Vec4::ZERO,
            },
            mesh,
        });
        &mut self.objects.last_mut().unwrap().obj
    }
    fn block(&mut self, p: Vec3, size: Vec3, tex: u32, kind: f32, tint: Vec3) -> &mut Instance {
        self.add(self.single("box"), p, 0., size, tex, kind, tint);
        let x = self.objects.last_mut().unwrap();
        x.radius = 0.5 * size.length();
        &mut x.obj
    }
    fn ground(&mut self, p: Vec3, w: f32, d: f32, tex: u32, kind: f32, tint: Vec3) {
        self.add(self.single("plane"), p, 0., vec3(w, 1., d), tex, kind, tint);
        self.objects.last_mut().unwrap().radius = 0.5 * w.hypot(d);
    }

    fn street(&mut self) {
        let mut rng = Seed(623833);
        for i in -10..10 {
            let z = i as f32 * 10. + 5.;
            self.ground(vec3(7.06, ROAD, z), 9.19, 10., 1, ASPHALT, WHITE);
            self.ground(vec3(0.4, -0.015, z), 3.64, 10., 0, PAVER, WHITE);
            self.ground(vec3(-12.71, -0.017, z), 22.6, 10., 2, SOIL, WHITE);
            self.ground(vec3(14.68, 0., z), 5.6, 10., 3, CURB, WHITE * 0.82);
            if z.abs() > 49. {
                self.ground(vec3(0.4, 0., z), 3.64, 10., 0, PAVER, WHITE);
            }
            for (x, dir) in [(2.35, 1.), (11.76, -1.)] {
                for k in 0..10 {
                    let zz = z - 4.5 + k as f32;
                    self.block(
                        vec3(x, -0.058, zz),
                        vec3(0.245, 0.122, 0.993),
                        3,
                        CURB,
                        WHITE * rng.range(0.81, 1.),
                    );
                    self.block(
                        vec3(x + dir * 0.13, -0.011, zz),
                        vec3(0.015, 0.023, 0.993),
                        3,
                        CURB,
                        WHITE * 0.73,
                    );
                }
            }
            // Thin gutters and a cast iron storm drain, including its recess.
            self.ground(
                vec3(2.55, ROAD + 0.001, z),
                0.15,
                10.,
                3,
                CURB,
                WHITE * 0.52,
            );
            if i % 2 == 0 {
                self.block(
                    vec3(2.68, ROAD + 0.001, z),
                    vec3(0.37, 0.006, 0.60),
                    3,
                    GRATE,
                    WHITE * 0.09,
                );
                for k in 0..13 {
                    self.block(
                        vec3(2.68, ROAD + 0.006, z - 0.27 + k as f32 * 0.045),
                        vec3(0.35, 0.007, 0.020),
                        14,
                        GRATE,
                        WHITE * 0.54,
                    );
                }
                for part in ["cover0", "cover1"] {
                    self.add(
                        self.single(part),
                        vec3(6.38, ROAD + 0.001, z - 5.7),
                        rng.range(0., PI),
                        WHITE,
                        9,
                        STEEL,
                        WHITE,
                    );
                }
            }
        }
        let paver = self.single("brick");
        // Running bond, 14 by 28 cm. Alternate courses end in half bricks.
        for k in -357_i32..357 {
            let z = (k as f32 + 0.5) * 0.14;
            let half = k.rem_euclid(2);
            for j in 0..13 + half {
                let ends = half != 0 && (j == 0 || j == 13);
                let w = if ends { 0.14 } else { 0.28 };
                let x = if ends && j == 0 {
                    WALK_START + 0.07
                } else if ends {
                    WALK_END - 0.07
                } else {
                    WALK_START + 0.14 + j as f32 * 0.28 - half as f32 * 0.14
                };
                if (x - TREE_X).abs() < 0.32 && tree_well(z) {
                    continue;
                }
                let y = rng.range(-0.0013, 0.0013);
                self.add(
                    paver,
                    vec3(x, y, z),
                    0.,
                    vec3(w / 0.28, 1., 1.),
                    0,
                    PAVER,
                    WHITE * rng.range(0.87, 1.12),
                );
            }
        }
        for z in curb_trees() {
            self.block(
                vec3(TREE_X, -0.032, z),
                vec3(0.76, 0.054, 1.04),
                2,
                SOIL,
                WHITE * 0.60,
            );
            for x in [TREE_X - 0.37, TREE_X + 0.37] {
                self.block(
                    vec3(x, 0.005, z),
                    vec3(0.044, 0.035, 1.03),
                    3,
                    CURB,
                    WHITE * 0.59,
                );
            }
            for dz in [-0.5, 0.5] {
                self.block(
                    vec3(TREE_X, 0.005, z + dz),
                    vec3(0.72, 0.035, 0.045),
                    3,
                    CURB,
                    WHITE * 0.59,
                );
            }
        }
    }

    fn planting(&mut self) {
        let mut rng = Seed(71932);
        let bole = self.lod("bole", vec3(6.3, 20., 103.));
        let branch = self.lod("branch", vec3(4.8, 16., 81.));
        let crown = self.lod("crown", vec3(7.5, 21., 92.));
        let mut tree = |x: f32, z: f32, size: f32, span: f32, rng: &mut Seed| {
            let angle = rng.range(-PI, PI);
            let scale = vec3(size * span, size, size * span);
            let p = vec3(x, -0.02, z);
            let color = rng.range(0.74, 1.0);
            self.add(bole, p, angle, scale, 4, WOOD, WHITE * color);
            self.add(branch, p, angle, scale, 5, WOOD, WHITE * color);
            self.add(
                crown,
                p,
                angle,
                scale,
                6,
                CROWN,
                vec3(rng.range(0.69, 1.34), rng.range(0.72, 1.0), 0.62),
            );
        };
        for z in curb_trees() {
            let size = if (z + 2.84).abs() < 0.01 {
                2.12
            } else {
                rng.range(1.84, 2.43)
            };
            tree(TREE_X, z, size, rng.range(0.92, 1.20), &mut rng);
        }
        for i in -12..=12 {
            let z = i as f32 * 6.7;
            tree(12.82, z + 1.8, rng.range(1.55, 2.12), 1.13, &mut rng);
            tree(
                (if i == -1 { -2.65 } else { -1.82 }) + rng.range(-0.18, 0.18),
                z + if i == -1 { 1.76 } else { 0.64 },
                rng.range(1.22, 1.82),
                0.91,
                &mut rng,
            );
            for _ in 0..3 {
                tree(
                    rng.range(-13., -6.1),
                    z + rng.range(-3.1, 3.1),
                    rng.range(1.94, 3.8),
                    rng.range(1., 1.46),
                    &mut rng,
                );
            }
        }
        let tuft: Vec<_> = (0..5)
            .map(|i| self.lod(&format!("tuft{i}_"), vec3(2.9, 6.5, 15.)))
            .collect();
        for _ in 0..9950 {
            let x = -1.42 - 2.9 * rng.next().powf(1.45);
            let z = rng.range(-50., 50.);
            let i = if rng.next() < 0.85 {
                rng.index(3)
            } else {
                3 + rng.index(2)
            };
            let sz = rng.range(0.86, 1.86);
            self.add(
                tuft[i],
                vec3(x, -0.020, z),
                rng.range(0., TAU),
                vec3(sz, sz * 0.66, sz),
                8,
                GRASS,
                vec3(rng.range(0.86, 1.26), rng.range(1.09, 1.53), 0.84),
            );
        }
        let plant = self.lod("plant", vec3(4.2, 10., 34.));
        for z in curb_trees() {
            for _ in 0..32 {
                let p = vec3(
                    TREE_X + rng.range(-0.31, 0.31),
                    -0.008,
                    z + rng.range(-0.42, 0.42),
                );
                self.add(
                    tuft[rng.index(3)],
                    p,
                    rng.range(0., TAU),
                    WHITE * rng.range(0.52, 1.46),
                    8,
                    GRASS,
                    WHITE,
                );
            }
        }
        for i in -19_i32..20 {
            let z = i as f32 * 3.2;
            for _ in 0..31 {
                let x = if i % 3 == 0 && i.abs() > 3 {
                    -3.7
                } else {
                    -6.82
                };
                let p = vec3(
                    x + rng.range(-0.85, 0.76),
                    -0.073,
                    z + rng.range(-1.21, 1.34),
                );
                let h = rng.range(1.37, 3.8);
                self.add(
                    plant,
                    p,
                    rng.range(0., TAU),
                    vec3(h * 1.65, h, h * 1.65),
                    7,
                    CROWN,
                    vec3(0.84, 1., 0.81),
                );
            }
        }
    }

    fn water(&mut self) {
        // The top faces of the bricks vary in height by 2.6 mm. Still
        // water covers the lower ones and crosses the mortar joints.
        let mut rng = Seed(468803);
        let mut surface = self.single("plane");
        surface.ranges.z = 36.;
        for index in -11..12 {
            let z = index as f32 * 4.7;
            let (x, at, w, d, angle) = match index {
                -1 => (1.02, -4.34, 2.08, 2.86, -0.36),
                0 => (0.36, -1.51, 1.62, 2.26, 0.52),
                _ => (
                    rng.range(-0.6, 1.21),
                    z + rng.range(-0.57, 0.59),
                    rng.range(1., 2.43),
                    rng.range(1.40, 4.1),
                    rng.range(-0.87, 0.98),
                ),
            };
            self.add(
                surface,
                vec3(x, 0.00088, at),
                angle,
                vec3(w, 1., d),
                0,
                WATER,
                WHITE,
            );
            for side in [2.59, 11.49] {
                self.add(
                    surface,
                    vec3(side, ROAD + 0.0024, z + rng.range(-0.63, 0.68)),
                    rng.range(-0.075, 0.075),
                    vec3(rng.range(0.54, 1.86), 1., rng.range(3.65, 6.40)),
                    1,
                    WATER,
                    WHITE,
                );
            }
        }
    }

    fn litter(&mut self) {
        let mut rng = Seed(237491);
        let leaves: Vec<_> = (0..16)
            .map(|i| self.lod(&format!("leaf{i}_"), vec3(1.92, 10., 46.)))
            .collect();
        // Scatter from many canopies. Damp leaves collect in leeward streaks,
        // on the grass edge and in the gutter. Keep two less cluttered paths.
        let mut put = |x: f32, z: f32, stack: f32, size: f32, rng: &mut Seed| {
            let road = x > 2.48 && x < FAR_CURB;
            let y = if road {
                ROAD + if x < 2.63 { 0.001 } else { 0. }
            } else if x < WALK_START {
                -0.017
            } else if (WALK_END..=2.48).contains(&x) {
                0.003
            } else if (x - TREE_X).abs() < 0.35 && tree_well(z) {
                -0.005
            } else if x > FAR_CURB {
                0.
            } else {
                0.00125
            };
            let i = match rng.index(100) {
                0..=44 => rng.index(5),
                45..=62 => 5 + rng.index(3),
                63..=81 => 8 + rng.index(4),
                82..=89 => 12 + rng.index(2),
                _ => 14 + rng.index(2),
            };
            let width = if (12..14).contains(&i) {
                rng.range(0.098, 0.174)
            } else {
                rng.range(0.075, 0.157)
            };
            let tint = vec3(
                rng.range(0.76, 1.07),
                rng.range(0.60, 1.0),
                rng.range(0.43, 0.94),
            ) * rng.range(0.68, 1.14);
            let bend = rng.range(0.38, 1.84) * if stack > 0. { 1.23 } else { 1. };
            let a = if z.sin() * 0.5 + x.cos() > 0.37 {
                rng.range(1.8, 3.9)
            } else {
                rng.range(0., TAU)
            };
            self.add(
                leaves[i],
                vec3(x, y + stack, z),
                a,
                width * size * vec3(rng.range(0.85, 1.23), bend, 1.),
                leaf_layer(i),
                LEAF,
                tint,
            )
            .detail
            .y = i as f32;
        };
        for _ in 0..14650 {
            let x = rng.range(-3.1, 2.46);
            let z = rng.range(-52., 52.);
            let trail = (x - 0.21 * (z * 0.84).sin()).abs();
            if trail < 0.48 && rng.next() < 0.47 {
                continue;
            }
            if x > 1.3 && tree_well(z) && rng.next() < 0.63 {
                continue;
            }
            put(x, z, 0., 1., &mut rng);
        }
        for _ in 0..1040 {
            let z = rng.range(-51., 51.);
            let x = match rng.index(10) {
                0..=2 => rng.range(-2.05, -1.1),
                3 => rng.range(2.56, 2.82),
                4 => rng.range(11.35, 13.32),
                5 => rng.range(1.59, 2.21),
                _ => rng.range(-3.2, 2.13),
            };
            for _ in 0..rng.index(18) + 3 {
                let r = rng.next().sqrt();
                let a = rng.range(0., TAU);
                put(
                    x + 0.23 * a.cos() * r,
                    z + 0.49 * a.sin() * r,
                    rng.range(0., 0.005) * (1. - r),
                    1.,
                    &mut rng,
                );
            }
        }
        for _ in 0..2850 {
            let z = rng.range(-46., 46.);
            let x = if rng.next() < 0.62 {
                2.55 + rng.range(0., 0.86)
            } else {
                rng.range(2.55, 14.)
            };
            put(x, z, 0., 1., &mut rng);
        }
        // Windrows between the two lines of foot traffic.
        for _ in 0..2075 {
            let z = rng.range(-50., 50.);
            let x = 0.07 + 0.38 * (z * 0.76).sin() + rng.range(-0.34, 0.39);
            put(x, z, rng.range(0., 0.0032), 1., &mut rng);
        }
        // Damp piles gather along the grass, around tree wells and in the
        // troughs between footsteps. Preserve the separate flight RNG.
        let mut drift = Seed(364573);
        for _ in 0..665 {
            let z = drift.range(-49.6, 49.6);
            let line = (z * 0.83).sin() * 0.15 + (z * 1.74).sin() * 0.075;
            let x = match drift.index(20) {
                0..=6 => drift.range(-2.48, -1.07),
                7..=10 => -0.06 + line + drift.range(-0.22, 0.17),
                11..=14 => drift.range(1.53, 2.36),
                15 => drift.range(2.69, 2.94),
                _ => drift.range(-1.26, 1.74),
            };
            let count = 7 + drift.index(17);
            let axis = drift.range(-0.36, 0.36);
            let width = drift.range(0.10, 0.37);
            for _ in 0..count {
                let r = drift.next().sqrt();
                let a = drift.range(0., TAU);
                let along = r * a.cos() * width * 1.96;
                let xx = x + width * r * a.sin() + along * axis;
                let zz = z + along;
                // Keep the low inspection camera's focal leaf uncovered.
                if ((xx + 0.18) / 0.23).powi(2) + ((zz + 0.075) / 0.26).powi(2) < 1. {
                    continue;
                }
                let stack = drift.range(0.0004, 0.0095) * (1. - 0.81 * r);
                put(xx, zz, stack, 1., &mut drift);
            }
        }
        for _ in 0..6020 {
            let z = drift.range(-49.6, 49.6);
            let x = drift.range(-2.62, 2.37);
            let path = (x - 0.74 - 0.27 * (z * 0.83).sin()).abs();
            if (path < 0.42 && drift.next() < 0.74)
                || ((x + 0.19).abs() < 0.24 && (z + 0.1).abs() < 0.30)
            {
                continue;
            }
            put(x, z, drift.range(0.0, 0.0017), 1., &mut drift);
        }
        // A low, overlapping bed beneath the windrows. Jitter each cell so
        // the brickwork shows through in short gaps instead of bare lanes.
        let mut bed = Seed(812799);
        let step = (WALK_END - WALK_START) / 50.;
        for row in -710..710 {
            for col in 0..50 {
                let z = (row as f32 + bed.range(0.03, 0.97)) * step;
                let x = WALK_START + (col as f32 + bed.range(0.03, 0.97)) * step;
                if ((x + 0.19) / 0.21).powi(2) + ((z + 0.105) / 0.26).powi(2) < 1. {
                    continue;
                }
                let ridge = (z * 2.3 + x * 4.1).sin() * (x * 3.7 - z).cos();
                let height = bed.range(0., 0.0035) * (1. + 0.55 * ridge);
                put(x, z, height, 1.28 + 0.11 * ridge, &mut bed);
            }
        }
        // A small foreground group for the inspection camera.
        for (x, z, i, r) in [
            (-0.175, -0.20, 0, 2.33),
            (-0.34, -0.15, 9, 1.5),
            (-0.062, -0.16, 4, -0.63),
            (-0.2, -0.034, 12, 0.49),
            (-0.32, -0.30, 6, 1.07),
        ] {
            self.add(
                leaves[i],
                vec3(x, 0.001, z),
                r,
                vec3(0.157, 0.188, 0.156),
                leaf_layer(i),
                LEAF,
                WHITE,
            )
            .detail
            .y = i as f32;
        }
        for j in 0..84 {
            let i = rng.index(16);
            let to_right = j % 2 == 0;
            let x = if to_right {
                rng.range(-1.31, 0.42)
            } else {
                rng.range(0.18, 1.45)
            };
            let drift = if to_right { x + 1.85 } else { x - TREE_X };
            let position = vec3(x, 0.0018, rng.range(-50., 50.));
            let angle = rng.range(-PI, PI);
            let scale = WHITE * rng.range(0.093, 0.143);
            let tint = vec3(1., rng.range(0.62, 0.95), 0.61);
            let obj = Instance {
                pose: position.extend(angle),
                scale: scale.extend(leaf_layer(i) as f32),
                tint: tint.extend(LEAF),
                detail: Vec4::Y * i as f32,
            };
            let object = Object {
                obj,
                center: position,
                radius: 0.16,
                half_size: Vec3::splat(0.16),
                mesh: leaves[i],
            };
            self.flights.push(Flight {
                object,
                phase: rng.range(0., 20.),
                height: rng.range(4.0, 6.8),
                drift,
            });
        }
    }

    fn buildings(&mut self) {
        let mut rng = Seed(124789);
        let stone = vec3(0.58, 0.58, 0.60);
        let steel = vec3(0.40, 0.44, 0.47);
        let mut lamp = self.single("lamp");
        let mut glass = self.single("glass");
        lamp.ranges.z = 62.;
        glass.ranges.z = 88.;
        for i in -4_i32..=4 {
            let z = i as f32 * 18. + 7.;
            let x = if i.rem_euclid(2) == 0 { -3.12 } else { -3.53 };
            let p = vec3(x, -0.022, z);
            self.add(lamp, p, FRAC_PI_2, WHITE, 10, STATIC, WHITE);
            self.add(glass, p, FRAC_PI_2, WHITE, 10, BULB, vec3(1., 0.63, 0.27));
            self.add(
                self.single("bench"),
                p + vec3(-0.44, 0., -2.2),
                FRAC_PI_2,
                vec3(1.35, 1., 1.),
                11,
                STATIC,
                WHITE * 0.62,
            );
            // Utility cabinet and a narrow footpath behind the park trees.
            self.block(
                vec3(-4.22, 0.56, z + 4.),
                vec3(0.45, 1.12, 0.9),
                14,
                CONCRETE,
                stone * 0.55,
            );
            self.block(
                vec3(-4.22, 1.14, z + 4.),
                vec3(0.50, 0.062, 0.94),
                14,
                STEEL,
                steel,
            );
            self.ground(vec3(-5.07, -0.006, z), 1.63, 18., 3, CURB, WHITE * 0.68);
        }
        // The park is bounded by a low wall and rail, with buildings beyond.
        for i in -16..16 {
            let z = i as f32 * 5.;
            self.block(
                vec3(-8.52, 0.23, z),
                vec3(0.23, 0.55, 5.),
                14,
                CONCRETE,
                stone,
            );
            self.block(vec3(-8.51, 1.45, z), vec3(0.07, 0.05, 5.), 14, STEEL, steel);
            self.block(
                vec3(-8.52, 0.90, z + 2.5),
                vec3(0.31, 1.87, 0.32),
                14,
                CONCRETE,
                stone,
            );
            for j in 0..18 {
                self.block(
                    vec3(-8.52, 0.98, z - 2.50 + j as f32 * 0.278),
                    vec3(0.034, 1., 0.034),
                    14,
                    STEEL,
                    steel,
                );
            }
        }
        for side in [-1., 1.] {
            let mut z = -82.;
            while z < 77. {
                let wings = 3 + rng.index(4);
                let span = 3.12 * wings as f32;
                let stories = 3 + rng.index(6);
                let h = stories as f32 * 3.25 + 0.84;
                let edge = side
                    * (if side > 0. {
                        rng.range(15.88, 17.6)
                    } else {
                        rng.range(14.9, 18.9)
                    });
                let c = z + span * 0.5;
                let tint = vec3(0.67, 0.66, 0.65) * rng.range(0.63, 1.16);
                self.block(
                    vec3(edge + side * 4., h * 0.5 - 0.2, c),
                    vec3(8., h, span),
                    14,
                    CONCRETE,
                    tint,
                );
                self.block(
                    vec3(edge + side * 4., h - 0.17, c),
                    vec3(8.66, 0.3, span + 0.36),
                    3,
                    CURB,
                    tint * 0.85,
                );
                self.block(
                    vec3(edge + side * 4., h + 0.42, c - 2.),
                    vec3(3.2, 1.35, 4.25),
                    14,
                    CONCRETE,
                    tint * 0.66,
                );
                // Projecting lintels, tiled plinths, recessed window bays and doors.
                self.block(
                    vec3(edge - side * 0.085, 1.6, c),
                    vec3(0.25, 3.24, span - 0.04),
                    14,
                    CONCRETE,
                    tint * 0.68,
                );
                self.block(
                    vec3(edge - side * 0.49, 3.13, c),
                    vec3(1.31, 0.18, span - 0.13),
                    3,
                    CURB,
                    tint,
                );
                for floor in 0..stories {
                    let y = floor as f32 * 3.25 + 1.68;
                    self.block(
                        vec3(edge - side * 0.12, y + 1.53, c),
                        vec3(0.35, 0.13, span),
                        3,
                        CURB,
                        stone,
                    );
                    for col in 0..wings {
                        let zz = z + col as f32 * 3.12 + 1.54;
                        let low = floor == 0;
                        let wide = if low { 2.42 } else { 1.84 };
                        let high = if low { 2.34 } else { 1.64 };
                        let yy = if low && col == 0 { 1.19 } else { y };
                        let dx = edge - side * if low { 0.275 } else { 0.125 };
                        self.block(
                            vec3(dx + side * 0.055, yy, zz),
                            vec3(0.14, high + 0.17, wide + 0.18),
                            14,
                            STEEL,
                            steel * 0.61,
                        );
                        let light = if rng.next() < if low { 0.34 } else { 0.20 } {
                            rng.range(0.3, 1.25)
                        } else {
                            0.
                        };
                        let lamp = if rng.next() < 0.72 {
                            vec3(1., 0.69, 0.37)
                        } else {
                            vec3(0.68, 0.88, 1.)
                        };
                        let pane = self.block(
                            vec3(dx - side * 0.04, yy, zz),
                            vec3(0.08, high, wide),
                            14,
                            WINDOW,
                            lamp,
                        );
                        pane.detail.y = light;
                        pane.detail.z = rng.next();
                        for t in [-0.26, 0.26] {
                            self.block(
                                vec3(dx - side * 0.102, yy, zz + wide * t),
                                vec3(0.055, high, 0.046),
                                14,
                                STEEL,
                                steel * 0.64,
                            );
                        }
                        self.block(
                            vec3(dx - side * 0.10, yy + high * 0.21, zz),
                            vec3(0.06, 0.044, wide),
                            14,
                            STEEL,
                            steel * 0.65,
                        );
                        self.block(
                            vec3(dx - side * 0.09, yy - high * 0.5, zz),
                            vec3(0.35, 0.094, wide + 0.24),
                            3,
                            CURB,
                            tint,
                        );
                        if !low && rng.next() < 0.25 {
                            self.block(
                                vec3(dx - side * 0.31, yy - 0.55, zz + 1.18),
                                vec3(0.42, 0.62, 0.74),
                                14,
                                CONCRETE,
                                WHITE * 0.91,
                            );
                            for j in 0..6 {
                                self.block(
                                    vec3(
                                        dx - side * 0.534,
                                        yy - 0.71 + j as f32 * 0.067,
                                        zz + 1.18,
                                    ),
                                    vec3(0.035, 0.018, 0.64),
                                    14,
                                    STEEL,
                                    steel,
                                );
                            }
                        }
                    }
                }
                for at in [z + 0.1, z + span - 0.12] {
                    self.add(
                        self.single("post"),
                        vec3(edge - side * 0.26, h * 0.5, at),
                        0.,
                        vec3(0.116, h, 0.116),
                        14,
                        STEEL,
                        steel,
                    );
                }
                z += span + rng.range(0.25, 1.7);
            }
        }
        for i in -6..=6 {
            let z = 12. * i as f32 + 3.;
            self.add(
                self.single("post"),
                vec3(12.32, 2.37, z),
                0.,
                vec3(0.106, 4.74, 0.106),
                14,
                STEEL,
                steel,
            );
            self.block(
                vec3(12.21, 4.7, z),
                vec3(0.55, 0.16, 0.51),
                14,
                STEEL,
                steel,
            );
            self.block(
                vec3(12.12, 4.603, z),
                vec3(0.28, 0.05, 0.36),
                14,
                BULB,
                vec3(0.66, 0.83, 1.),
            );
            for dz in [0., 3., 6., 9.] {
                let p = vec3(12.04, 0.345, z + dz);
                self.add(
                    self.single("post"),
                    p,
                    0.,
                    vec3(0.093, 0.69, 0.093),
                    14,
                    STEEL,
                    steel,
                );
                self.add(
                    self.single("post"),
                    p + Vec3::Y * 0.26,
                    0.,
                    vec3(0.098, 0.065, 0.098),
                    3,
                    PAINT,
                    vec3(1., 0.74, 0.25),
                );
            }
        }
        // Different silhouettes at both ends of the street beyond the play area.
        for z in [-92., 92.] {
            for i in -3..4 {
                let h = rng.range(8., 38.);
                self.block(
                    vec3(i as f32 * 11., h * 0.5, z + rng.range(-3., 3.)),
                    vec3(10.7, h, 6.),
                    14,
                    CONCRETE,
                    stone,
                );
            }
        }
    }

    fn traffic(&mut self) {
        let mut rng = Seed(12137);
        let parked = Variants {
            models: [
                self.models.ids["sedan"],
                self.models.ids["parked"],
                self.models.ids["distant"],
            ],
            ranges: vec3(0., 18., 96.),
        };
        for (i, z) in [
            -53., -45., -32.7, -26., -16.4, 2.74, 12.83, 23., 30.3, 46., 55.,
        ]
        .into_iter()
        .enumerate()
        {
            let tint = [
                vec3(0.42, 0.58, 0.69),
                vec3(0.85, 0.81, 0.72),
                vec3(0.16, 0.16, 0.19),
                vec3(0.22, 0.26, 0.29),
                WHITE,
            ][i % 5];
            let yaw = if i % 3 == 0 { 0. } else { PI } + rng.range(-0.023, 0.023);
            let size = vec3(1., rng.range(0.95, 1.10), rng.range(0.94, 1.04));
            let mut x = rng.range(10.20, 10.45);
            if i == 2 {
                x = 10.34;
            }
            let car = self.add(parked, vec3(x, ROAD, z), yaw, size, 12, BODY, tint);
            if i == 2 {
                car.detail.y = 2.;
            }
        }
        for i in 0..2 {
            let actor = i as f32 + 1.;
            let tint = if i == 0 {
                vec3(0.23, 0.245, 0.28)
            } else {
                vec3(0.52, 0.56, 0.62)
            };
            for part in ["sedan", "tires"] {
                let body = self.add(self.single(part), Vec3::ZERO, 0., WHITE, 12, BODY, tint);
                body.detail.x = actor;
                body.detail.y = if part == "tires" { 1. } else { 0. };
            }
        }
    }

    // Split by mesh, keeping independent coverage for the camera, the
    // reflected frustum and the light frusta. Hidden casters still cast shadows.
    pub fn collect(&self, f: &Frame, render_scale: f32, lists: &mut Lists) {
        for list in &mut lists.groups {
            list.clear();
        }
        let count = self.models.shapes.len();
        let ex = f.eye.truncate();
        let z = f.front.truncate();
        let x = f.right.truncate();
        let y = f.up.truncate();
        let tx = f.right.w;
        let ty = f.up.w;
        let fx = (1. + tx * tx).sqrt();
        let fy = (1. + ty * ty).sqrt();
        let visible = |d: Vec3, r: f32| {
            let t = d.dot(z);
            t + r > 0.005 && d.dot(x).abs() < t * tx + fx * r && d.dot(y).abs() < t * ty + fy * r
        };
        let quality = if f.mode.w <= 6. {
            0.54
        } else if f.mode.w <= 11. {
            0.76
        } else if f.mode.w <= 16. {
            1.
        } else {
            1.27
        };
        let zoom = (0.83 / tx.max(ty)).clamp(0.65, 2.5) * quality;
        let budget = quality < 0.65;
        // Only reduce distant detail on the low preset and during adaptive
        // playback. In particular, pausing restores the full geometry budget.
        let compact = budget || (quality < 0.9 && render_scale < 0.91);
        let planes = [z, z * ty + y, z * ty - y, z * tx + x, z * tx - x];
        let inside =
            |d: Vec3, half: Vec3| planes.iter().all(|n| n.dot(d) + n.abs().dot(half) > -0.12);
        let day = f.mode.x > 0.;
        let mirror = !budget && f.mode.z > 0.01 && f.mode.y == 0.;
        let lights = f.weather.z > 0.002 && (f.mode.y == 0. || f.mode.y == 4.);
        let trunk = self.models.ids["trunk"];
        let quad = self.models.ids["plane"];
        let brick = self.models.ids["brick"];
        let flat_range = 12. * zoom.max(0.72);
        let leaf_range = 26. * zoom.clamp(1., 1.8);
        let contact_range = if ex.y < 0.35 { 4.65 } else { 11.5 };
        let projectors = f
            .cars
            .map(|c| visible(c.truncate() + vec3(0., 0.725, 2.275) - ex, -0.76));
        let mut casters = 0u32;
        let falling = self.flights.iter().map(|leaf| leaf.pose(f.display.z));
        for o in self.objects.iter().copied().chain(falling) {
            let obj = o.obj;
            let actor = obj.detail.x as usize;
            let mut p = o.center;
            if actor > 0 {
                if f.cars[actor - 1].w < 0.001 {
                    continue;
                }
                p += f.cars[actor - 1].truncate();
            }
            let d = p - ex;
            let r = o.radius;
            let length = d.length();
            let range = (length - r).max(0.);
            let kind = obj.tint.w;
            let limits = o.mesh.ranges;
            if kind == WATER {
                if range < limits.z && f.mode.z > 0.01 && visible(d, r) {
                    lists.groups[5 * count + o.mesh.models[0]].push(obj);
                }
                continue;
            }
            if range > limits.z || (compact && kind == LEAF && range > leaf_range) {
                continue;
            }
            // At grazing angles, the chamfer and sides are far below one
            // pixel. Each top keeps its own height, colour and wet mask.
            if compact && kind == PAVER && o.mesh.models[0] == brick && range > flat_range {
                if visible(d, r) {
                    let mut top = obj;
                    top.scale.x *= 0.277;
                    top.scale.z *= 0.137;
                    lists.groups[quad].push(top);
                }
                continue;
            }
            // A whole-tree sphere may include the camera even when the
            // nearest bark is metres away. Keep it for culling only.
            let tree = kind == WOOD || (kind == CROWN && obj.scale.w == 6.);
            let distance = (length - r.min(1.25)).max(0.) / zoom;
            let distance = if compact && tree {
                distance * 1.63
            } else {
                distance
            };
            if kind == GRASS && distance > 12. {
                continue;
            }
            let level = if distance < limits.x {
                0
            } else if distance < limits.y {
                1
            } else {
                2
            };
            let id = o.mesh.models[level];
            let airborne = kind == LEAF && p.y > 0.066;
            let in_view = visible(d, r) && (!tree || !compact || inside(d, o.half_size));
            let twig = kind == WOOD && obj.scale.w == 5.;
            if in_view && !(compact && twig && distance > 26.) {
                lists.groups[id].push(obj);
                if kind == LEAF && !airborne && distance < 1.45 && f.mode.z > 0.02 {
                    let mut bead = obj;
                    bead.tint.w = 19.;
                    lists.groups[self.dew[obj.detail.y as usize]].push(bead);
                }
            }
            if kind == LEAF {
                if !airborne && range < contact_range && visible(d, r + 1.45) {
                    let lod = if distance < 0.68 {
                        0
                    } else if distance < 4.7 {
                        1
                    } else {
                        2
                    };
                    lists.groups[4 * count + o.mesh.models[lod]].push(obj);
                }
                if !airborne {
                    continue;
                }
            }
            if mirror
                && (kind == STATIC || kind > CURB)
                && kind != GRASS
                && kind != GRATE
                && kind != STEEL
                && range < if compact { 28. } else { 55. }
                && !(compact && twig && distance > 9.)
                && visible(vec3(d.x, ROAD - p.y - ex.y, d.z), r + 0.22)
            {
                let lod = if kind == BODY && actor > 0 {
                    level
                } else if distance < 5. && !budget {
                    level.max(1)
                } else {
                    2
                };
                let id = if compact && kind == WOOD && obj.scale.w == 4. && distance > 10. {
                    trunk
                } else {
                    o.mesh.models[lod]
                };
                lists.groups[count + id].push(obj);
            }
            if !(kind == WOOD
                || kind == BODY
                || kind == STATIC
                || kind == STEEL
                || kind == CROWN
                || airborne
                || kind == CONCRETE
                || kind == GRASS
                || (kind == CURB && r < 2.))
            {
                continue;
            }
            if kind == GRASS && (quality < 0.9 || distance > 3.2) {
                continue;
            }
            let index = if kind == BODY && actor > 0 {
                level
            } else if kind == GRASS || distance > 12. || (compact && distance > 4.) {
                2
            } else {
                level.max(1)
            };
            if day {
                if d.z.abs() < 33. + r && d.x.abs() < 33. + r {
                    lists.groups[2 * count + o.mesh.models[index]].push(obj);
                }
            } else if lights
                && p.y - r < 3.1
                && (kind != CROWN || (obj.scale.w == 7. && distance < 11.))
            {
                if twig && (distance > 6. || (compact && p.y - o.half_size.y > 1.8)) {
                    continue;
                }
                if (kind == STEEL || kind == STATIC || kind == CONCRETE) && distance > 23. {
                    continue;
                }
                let proxy = if kind == WOOD
                    && obj.scale.w == 4.
                    && distance > if compact { 3.6 } else { 7. }
                {
                    trunk
                } else {
                    o.mesh.models[index]
                };
                for i in 0..2 {
                    let c = f.cars[i];
                    if compact && (actor == i + 1 || (kind == STEEL && p.y + o.half_size.y < 0.)) {
                        continue;
                    }
                    if projectors[i] && !visible(d, r + 0.82) {
                        continue;
                    }
                    let ahead = p.z - c.z - 2.15;
                    if c.w > 0.
                        && ahead + r > 0.01
                        && ahead - r < 68.
                        && (p.x - c.x).abs() < 2.1 * ahead + 1. + 2.4 * r
                        && p.y - r < 1.1 + ahead * 0.38
                    {
                        lists.groups[(2 + i) * count + proxy].push(obj);
                        casters += 1;
                    }
                }
            }
        }
        lists.casters = casters;
    }

    pub fn size(&self) -> usize {
        self.objects.len() + self.flights.len()
    }
}

pub struct Lists {
    pub groups: Vec<Vec<Instance>>,
    pub casters: u32,
}
impl Lists {
    pub fn new(len: usize) -> Self {
        Self {
            groups: vec![Vec::new(); 6 * len],
            casters: 0,
        }
    }
}
fn leaf_layer(i: usize) -> u32 {
    [13, 16, 17, 18][i / 4]
}
fn curb_trees() -> impl Iterator<Item = f32> {
    (-13..=13).map(|i| match i {
        -1 => -2.84,
        -2 => -7.01,
        -3 => -12.16,
        -4 => -15.35,
        k if k < -4 => -15.35 + (k + 4) as f32 * 5.24,
        k => 2.68 + k as f32 * 5.31,
    })
}
fn tree_well(z: f32) -> bool {
    curb_trees().any(|a| (z - a).abs() < 0.54)
}

/// Export the instantiated scene, including procedural geometry, without a GPU.
/// The compact intermediate is little endian and private to tools/art/export.py.
#[cfg(feature = "authoring")]
pub fn write_layout(file: &mut impl std::io::Write, time: f32) -> std::io::Result<()> {
    let world = World::new(crate::assets::geometry().map_err(std::io::Error::other)?);
    let models = &world.models;
    file.write_all(b"V2EX")?;
    for n in [
        models.vertices.len(),
        models.indices.len(),
        models.shapes.len(),
        world.size(),
    ] {
        file.write_all(&(n as u32).to_le_bytes())?;
    }
    file.write_all(bytemuck::cast_slice(&models.vertices))?;
    file.write_all(bytemuck::cast_slice(&models.indices))?;
    for (index, shape) in models.shapes.iter().enumerate() {
        let name = models.ids.iter().find(|pair| *pair.1 == index).unwrap().0;
        let mut field = [0; 24];
        field[..name.len()].copy_from_slice(name.as_bytes());
        file.write_all(&field)?;
        file.write_all(&shape.indices.start.to_le_bytes())?;
        file.write_all(&shape.indices.end.to_le_bytes())?;
    }
    let scene = crate::Scene {
        time,
        ..Default::default()
    };
    let cars = scene.cars();
    let flights = world.flights.iter().map(|leaf| leaf.pose(time));
    for mut item in world.objects.iter().copied().chain(flights) {
        let obj = &mut item.obj;
        if obj.detail.x > 0. {
            obj.pose += cars[obj.detail.x as usize - 1].truncate().extend(0.);
        }
        for idx in item.mesh.models {
            file.write_all(&(idx as u32).to_le_bytes())?;
        }
        file.write_all(bytemuck::bytes_of(obj))?;
    }
    for i in 1..=crate::VIEWS {
        let camera = crate::Camera::preset(i);
        file.write_all(bytemuck::bytes_of(&camera.eye))?;
        let axes = camera.axes();
        file.write_all(bytemuck::bytes_of(&axes.0))?;
        file.write_all(bytemuck::bytes_of(&axes.1))?;
        file.write_all(bytemuck::bytes_of(&axes.2))?;
        file.write_all(&camera.fov.to_le_bytes())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dense_litter_spans_the_sidewalk() {
        let world = World::new(crate::assets::geometry().unwrap());
        // Check each metre along the walk, including the two footpaths.
        let mut strips = [[0; 4]; 100];
        for leaf in world.objects.iter().filter(|o| o.obj.tint.w == LEAF) {
            let p = leaf.obj.pose;
            if (WALK_START..WALK_END).contains(&p.x) && (-50.0..50.0).contains(&p.z) {
                let col = (p.x - WALK_START) * 4. / (WALK_END - WALK_START);
                strips[(p.z.floor() as i32 + 50) as usize][col as usize] += 1;
            }
        }
        assert!(strips.iter().flatten().all(|&n| n >= 100));
    }

    #[test]
    fn adaptive_playback_keeps_foreground_and_restores_detail() {
        let mut scene = crate::Scene {
            time: 3.64,
            ..Default::default()
        };
        let world = World::new(crate::assets::geometry().unwrap());
        let models = &world.models;
        let mut lists = Lists::new(models.shapes.len());
        let render = |scene: &crate::Scene, scale, lists: &mut Lists| {
            world.collect(&scene.frame(1920, 1080, false, 10), scale, lists);
            let total: usize = models
                .shapes
                .iter()
                .zip(&lists.groups)
                .map(|(model, instances)| model.indices.len() / 3 * instances.len())
                .sum();
            let near = (0..16)
                .map(|i| lists.groups[models.ids[&format!("leaf{i}_0")]].len())
                .sum::<usize>();
            let beads: usize = world.dew.iter().map(|&i| lists.groups[i].len()).sum();
            (total, near, beads)
        };
        let full = render(&scene, 1., &mut lists);
        let reduced = render(&scene, 0.5, &mut lists);
        assert!(reduced.0 < full.0 * 4 / 5);
        assert_eq!(render(&scene, 1., &mut lists), full);
        scene.view(2);
        let (_, leaves, beads) = render(&scene, 1., &mut lists);
        assert!(leaves > 0 && beads > 0);
        let (_, moving_leaves, moving_beads) = render(&scene, 0.5, &mut lists);
        assert_eq!((moving_leaves, moving_beads), (leaves, beads));
    }

    #[test]
    fn leaves_and_wet_sheets_have_real_depth() {
        let scene = crate::Scene {
            time: 3.6,
            camera: crate::Camera::preset(2),
            ..Default::default()
        };
        let world = World::new(crate::assets::geometry().unwrap());
        assert!(
            world
                .objects
                .iter()
                .filter(|o| o.obj.tint.w == LEAF)
                .count()
                > 115000
        );
        assert_eq!(world.flights.len(), 84);
        for i in 0..16 {
            let mesh = world.models.ids[&format!("leaf{i}_0")];
            assert!(world.models.shapes[mesh].indices.len() > 300);
            let extent = world.models.shapes[mesh].center.y;
            assert!(extent > 0.002);
        }
        let mut lists = Lists::new(world.models.shapes.len());
        world.collect(&scene.frame(1600, 900, false, 16), 1., &mut lists);
        let has_water = |lists: &Lists| {
            lists.groups[5 * world.models.shapes.len()..]
                .iter()
                .any(|group| !group.is_empty())
                && world.dew.iter().any(|&id| !lists.groups[id].is_empty())
        };
        assert!(has_water(&lists));
        let dry = crate::Scene { wet: 0., ..scene };
        world.collect(&dry.frame(1600, 900, false, 16), 1., &mut lists);
        assert!(!has_water(&lists));
    }
}
