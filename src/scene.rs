//! World space is right-handed, in metres. +Y is up, traffic moves toward +Z.
//! No part of the scene or of the simulation depends on the viewport.
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3, Vec4, vec3, vec4};
use std::f32::consts::{PI, TAU};
pub const DURATION: f32 = 20.;
pub const ROAD: f32 = -0.115;
pub const VIEWS: usize = 6;
pub static SOUND: [u8; 48_000 * 4 * 20] = *include_bytes!("../assets/rain.pcm");

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub eye: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub roll: f32,
    pub fov: f32,
}
impl Camera {
    pub fn preset(i: usize) -> Self {
        let (eye, yaw, pitch, fov) = match i {
            2 => (vec3(-0.23, 0.129, 0.23), 9., -21.5, 49.),
            3 => (vec3(1.62, 0.28, -3.12), -10., -13., 58.),
            4 => (vec3(10.45, 1.40, -1.75), -62., -8., 66.),
            5 => (vec3(0.63, 1.58, -7.50), 177., -10., 68.),
            6 => (vec3(7.65, 6.0, 6.9), -24., -27., 76.),
            _ => (vec3(-0.685, 1.40, 1.43), 1.10, -16.80, 70.0),
        };
        Self {
            eye,
            yaw: yaw * PI / 180.,
            pitch: pitch * PI / 180.,
            roll: 0.,
            fov,
        }
    }
    pub fn axes(&self) -> (Vec3, Vec3, Vec3) {
        let (s, c) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        let (sr, cr) = self.roll.sin_cos();
        let f = vec3(s * cp, sp, -c * cp);
        let r = vec3(c, 0., s);
        let r = r * cr + r.cross(f) * sr;
        (r, r.cross(f), f)
    }
    // A continuous take. Keep yaw unwrapped through the last key. Monotone
    // Hermite tangents keep the low camera above the pavement and avoid
    // lateral overshoot between the tree wells and the traffic lane.
    pub(crate) fn tour(time: f32) -> Self {
        const KEYS: [[f32; 7]; 16] = [
            // seconds, x, height, z, yaw, pitch, horizontal field of view
            [0., -0.335, 0.118, 0.206, 28.2, -20.4, 49.],
            [2.42, -0.262, 0.127, 0.230, 13.2, -21.7, 46.],
            [4.32, -0.209, 0.132, 0.234, 4.6, -21.4, 48.],
            [5.28, 0.031, 0.243, -0.19, 3.9, -13.2, 63.],
            [5.98, 0.433, 0.617, -1.17, 3.5, -11., 70.],
            [6.62, 0.82, 1.16, -1.46, 12., -12., 74.],
            [7.22, 1.03, 1.38, -1.28, 34., -10., 77.],
            [7.89, 1.35, 1.569, -0.9, 90., -10., 77.],
            [8.7, 1.63, 1.85, -0.4, 151., -11., 78.],
            [10.15, 3.36, 3.28, 0.25, 186., -17., 76.],
            [12.4, 6.57, 5.22, 3.86, 212., -23., 72.],
            [14.35, 6.08, 4.32, 5.57, 258., -26., 72.],
            [15.9, 3.87, 2.69, 5.39, 305., -20., 69.],
            [17.55, 0.12, 1.69, 2.48, 355., -18., 66.],
            [18.9, -0.432, 0.52, 0.67, 375., -28., 59.],
            [20., -0.335, 0.118, 0.206, 388.2, -20.4, 49.],
        ];
        let t = time.rem_euclid(DURATION);
        let j = KEYS.partition_point(|k| k[0] <= t).min(KEYS.len() - 1);
        let a = KEYS[j - 1];
        let b = KEYS[j];
        let span = b[0] - a[0];
        let u = (t - a[0]) / span;
        let sample = |index: usize| {
            let slope = |i: usize| {
                let i = i % (KEYS.len() - 1);
                (KEYS[i + 1][index] - KEYS[i][index]) / (KEYS[i + 1][0] - KEYS[i][0])
            };
            let tangent = |i: usize| {
                let l = slope(i + KEYS.len() - 2);
                let r = slope(i);
                if l * r <= 0. {
                    0.
                } else {
                    2. * l * r / (l + r)
                }
            };
            a[index]
                + (b[index] - a[index]) * u * u * (3. - 2. * u)
                + span * u * (1. - u) * ((1. - u) * tangent(j - 1) - u * tangent(j))
        };
        Self {
            eye: vec3(sample(1), sample(2), sample(3)),
            yaw: sample(4).to_radians(),
            pitch: sample(5).to_radians(),
            roll: 0.,
            fov: sample(6),
        }
    }
    pub fn turn(&mut self, dx: f32, dy: f32) {
        self.yaw = (self.yaw + dx) % TAU;
        self.pitch = (self.pitch - dy).clamp(-1.565, 1.565);
    }
    pub fn travel(&mut self, delta: Vec3, bank: f32) {
        let (r, _, f) = self.axes();
        self.eye += r * delta.x + Vec3::Y * delta.y + f * delta.z;
        self.roll = (self.roll + bank) % TAU;
        self.eye.x = self.eye.x.clamp(-10.5, 15.2);
        self.eye.z = self.eye.z.clamp(-43., 43.);
        let floor = if self.eye.x > 2.48 && self.eye.x < 11.64 {
            ROAD
        } else {
            0.
        };
        self.eye.y = self.eye.y.clamp(floor + 0.052, 21.);
    }
}
#[derive(Debug, Clone, Copy)]
pub struct Scene {
    pub time: f32,
    pub weather_time: Option<f32>,
    pub rain: f32,
    pub fog: f32,
    pub lights: f32,
    pub exposure: f32,
    pub wet: f32,
    pub motion: bool,
    pub day: bool,
    pub debug: u32,
    pub camera: Camera,
    pub focus: bool,
    pub transmission: bool,
    pub tour: bool,
    pub offset: f32,
    pub lane: f32,
}
impl Default for Scene {
    fn default() -> Self {
        Self {
            time: 0.,
            weather_time: None,
            rain: 1.,
            fog: 1.,
            lights: 1.,
            exposure: 1.,
            wet: 1.,
            motion: true,
            day: false,
            debug: 0,
            camera: Camera::preset(1),
            focus: true,
            transmission: true,
            tour: false,
            offset: 0.,
            lane: 0.,
        }
    }
}
#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
pub(crate) struct Frame {
    pub vp: Mat4,
    pub solar: Mat4,
    pub mirror: Mat4,
    pub eye: Vec4,
    pub front: Vec4,
    pub right: Vec4,
    pub up: Vec4,
    pub display: Vec4,
    pub weather: Vec4,
    pub mode: Vec4,
    pub cars: [Vec4; 2],
    pub params: Vec4,
}
pub fn car_at(time: f32, index: usize, lane: f32) -> Vec4 {
    let (x, speed, arrival) = if index == 0 {
        (4.65, 7.98, 5.97)
    } else {
        (4.57, 8.32, 8.07)
    };
    let z = ((time - arrival + 10.).rem_euclid(20.) - 10.) * speed;
    // The loop restarts on the far side of the fog bank, outside the avenue.
    vec4(
        x + lane,
        ROAD + 0.002,
        z,
        (1. - ((z.abs() - 66.) / 12.).clamp(0., 1.)).powi(2),
    )
}
impl Scene {
    pub fn seek(&mut self, t: f32) {
        self.time = t.rem_euclid(DURATION);
    }
    pub fn view(&mut self, view: usize) {
        self.tour = false;
        self.camera = Camera::preset(view);
    }
    pub fn cars(&self) -> [Vec4; 2] {
        [
            car_at(self.time + self.offset, 0, self.lane),
            car_at(self.time + self.offset, 1, self.lane),
        ]
    }
    pub fn camera_at(&self) -> Camera {
        let mut c = if self.tour {
            Camera::tour(self.time)
        } else {
            self.camera
        };
        let t = self.time * TAU / DURATION;
        if self.motion && self.debug == 0 {
            c.yaw += 0.0028 * (2. * t).sin() + 0.0013 * (9. * t).sin();
            c.pitch += 0.0018 * (3. * t).sin() + 0.00095 * (13. * t).sin();
            c.roll += 0.0019 * (5. * t).sin();
        }
        c
    }
    pub(crate) fn frame(&self, w: u32, h: u32, srgb: bool, steps: u32) -> Frame {
        let c = self.camera_at();
        let (r, u, f) = c.axes();
        let aspect = w as f32 / h as f32;
        let tx = (c.fov * PI / 360.).tan() * (aspect * 0.76).min(1.);
        let ty = tx / aspect;
        let vp = Mat4::perspective_rh(2. * ty.atan(), aspect, 0.021, 186.)
            * Mat4::look_to_rh(c.eye, f, u);
        let mirror =
            vp * Mat4::from_translation(vec3(0., ROAD, 0.)) * Mat4::from_scale(vec3(1., -1., 1.));
        let anchor = vec3(1., 0., (c.eye.z / 4.).round() * 4.);
        let sun = vec3(0.48, 0.87, -0.36).normalize();
        let solar = Mat4::orthographic_rh(-27., 27., -27., 27., 1., 100.)
            * Mat4::look_to_rh(anchor + sun * 52., -sun, Vec3::Z);
        // Ease the iris open behind the tail lights and across the loop
        // seam, before the maple catches the approaching beams. Manual
        // cameras and material comparisons keep their fixed exposure.
        let dark = if self.tour && !self.day {
            let park = ((self.time - 9.) * PI / 11.).clamp(0., PI).sin().powi(2);
            let t = (self.time + 2.8).rem_euclid(DURATION);
            let close = (t * PI / 6.4).min(PI).sin().powi(2);
            park + 1.12 * close
        } else {
            0.
        };
        Frame {
            vp,
            solar,
            mirror,
            // Eye.w selects lens focus. Params.w scales leaf transmission.
            eye: c.eye.extend(self.focus as u8 as f32),
            front: f.extend(self.time),
            right: r.extend(tx),
            up: u.extend(ty),
            display: vec4(
                w as f32,
                h as f32,
                self.weather_time.unwrap_or(self.time),
                srgb as u8 as f32,
            ),
            weather: vec4(
                self.rain,
                self.fog,
                self.lights,
                self.exposure * (1. + 2.1 * dark),
            ),
            mode: vec4(
                self.day as u8 as f32,
                self.debug as f32,
                self.wet,
                steps as f32,
            ),
            cars: self.cars(),
            params: sun.extend(self.transmission as u8 as f32),
        }
    }
}
/// Two isolated mono emitters interleaved at 48 kHz. Propagation time is
/// distance / speed of sound; reading the moving delay gives a Doppler shift.
pub static TRAFFIC: [u8; 48_000 * 4 * 4] = *include_bytes!("../assets/traffic.pcm");
pub const CHANNELS: usize = 7;
impl Scene {
    pub fn spatial(&self) -> [f32; CHANNELS] {
        let camera = self.camera_at();
        let (right, _, front) = camera.axes();
        let mut x = [0.; CHANNELS];
        x[0] = self.rain.sqrt().min(1.35);
        for (i, c) in self.cars().into_iter().enumerate() {
            let d = c.truncate() + Vec3::Y * 0.46 - camera.eye;
            let unit = d.normalize_or_zero();
            let dist = d.length();
            let pan = (unit.dot(right) * 0.87).clamp(-1., 1.);
            let gain = 4.47 / (6. + dist * dist).sqrt()
                * (0.92 + 0.08 * unit.dot(front))
                * c.w
                * (0.57 + 0.43 * self.wet);
            x[1 + i * 3] = gain * ((1. - pan) * 0.5).sqrt();
            x[2 + i * 3] = gain * ((1. + pan) * 0.5).sqrt();
            x[3 + i * 3] = dist / 343.;
        }
        x
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn six_axes() {
        let mut c = Camera::preset(1);
        c.turn(1.5, -2.);
        c.travel(Vec3::new(1., 3., 4.), 0.65);
        let (r, u, f) = c.axes();
        assert!(r.cross(f).abs_diff_eq(u, 1e-5));
        assert!(r.dot(u).abs() < 1e-5);
        assert!(f.is_normalized());
    }
    #[test]
    fn perspective_is_invertible() {
        let mut s = Scene::default();
        for i in 1..=VIEWS {
            s.view(i);
            let f = s.frame(1920, 1080, false, 8);
            let a =
                f.vp.project_point3(f.eye.truncate() + f.front.truncate() * 3.);
            assert!(a.x.abs() < 1e-5 && a.y.abs() < 1e-5 && (0.0..1.).contains(&a.z));
        }
    }
    #[test]
    fn loop_phase() {
        let mut s = Scene::default();
        let a = s.cars();
        s.seek(20.);
        assert_eq!(a, s.cars());
        s.seek(-1.);
        assert_eq!(s.time, 19.);
    }

    #[test]
    fn ears_follow_view() {
        let mut s = Scene {
            time: 5.97,
            motion: false,
            ..Default::default()
        };
        s.camera.yaw = 0.;
        let a = s.spatial();
        s.camera.yaw = PI;
        let b = s.spatial();
        assert!(a[2] > a[1] && b[2] < b[1]);
        assert_eq!(a[3], b[3]);
        s.rain = 0.;
        assert_eq!(s.spatial()[0], 0.);
    }

    #[test]
    fn tour_stays_above_ground_and_loops() {
        let mut old = Camera::tour(0.);
        for i in 1..=1200 {
            let c = Camera::tour(i as f32 / 60.);
            assert!(c.eye.y > 0.09 && c.eye.distance(old.eye) < 0.09);
            assert!(c.axes().2.dot(old.axes().2) > 0.998);
            old = c;
        }
        assert_eq!(old, Camera::tour(0.));
        let hero = Camera::tour(4.28);
        let leaf = vec3(-0.20, 0.015, -0.034);
        assert!(hero.axes().2.dot((leaf - hero.eye).normalize()) > 0.99);
    }
}
