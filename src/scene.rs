//! The optical calibration uses pixels of the stabilized 1920 × 1080 survey.
//! A point stores x, y and k = focal length / distance, in pixels per metre.
//! This gives linear interpolation along light rays in projective space.
use bytemuck::{Pod, Zeroable};

pub const DURATION: f32 = 20.0;
// Keep one copy even when playback and export live in different codegen units.
pub static SOUND: [u8; 48_000 * 4 * 20] = *include_bytes!("../assets/street.pcm");
const CAMERA: &[u8; 160 * 12] = include_bytes!("../assets/camera.f32");

#[derive(Clone, Copy, Debug)]
pub struct Scene {
    pub time: f32,
    /// Optional independent clock for the live rain on the web opening screen.
    pub weather_time: Option<f32>,
    pub rain: f32,
    pub fog: f32,
    pub lights: f32,
    pub exposure: f32,
    pub motion: bool,
    pub zoom: f32,
    pub pan: [f32; 2],
}
impl Default for Scene {
    fn default() -> Self {
        Self {
            time: 0.0,
            weather_time: None,
            rain: 1.0,
            fog: 1.0,
            lights: 1.0,
            exposure: 1.0,
            motion: true,
            zoom: 1.,
            pan: [0.; 2],
        }
    }
}

fn smooth(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn camera(t: f32) -> [f32; 3] {
    let index = t * 8.;
    let i = index as usize;
    std::array::from_fn(|c| {
        let sample = |n: usize| {
            let start = (n % 160 * 3 + c) * 4;
            f32::from_le_bytes(CAMERA[start..start + 4].try_into().unwrap())
        };
        let f = index.fract();
        // Cyclic Catmull-Rom with the shutter path smoothed during calibration.
        let (a, b, c, d) = (sample(i + 159), sample(i), sample(i + 1), sample(i + 2));
        b + 0.5 * f * (c - a + f * (2. * a - 5. * b + 4. * c - d + f * (3. * (b - c) + d - a)))
    })
}

// Fraction of an extended headlamp visible to the lens. The physical trunk
// depth also gates the intersection, so a lamp in front cannot be eclipsed.
fn aperture(x: f32, k: f32) -> f32 {
    let mut visible = 1.;
    for (center, radius, depth) in [
        (1095., 4., 48.),
        (1113., 5., 53.),
        (1133., 10., 62.),
        (1171., 12., 82.),
        (1209., 24., 96.),
        (1317., 22., 149.),
        (1760., 92., 376.),
    ] {
        let blur = (0.095 * k + 3.).min(24.);
        let clear = smooth(radius - blur, radius + blur, (x - center).abs());
        visible *= 1. - (1. - clear) * smooth(-3., 4., depth - k);
    }
    visible
}

#[repr(C)]
#[derive(Clone, Copy, Zeroable, Pod, Debug)]
pub(crate) struct Frame {
    pub display: [f32; 4],
    pub camera: [f32; 4],
    pub look: [f32; 4],
    pub lamps: [[f32; 4]; 4],
    pub power: [f32; 4],
    pub timing: [f32; 4],
}

impl Scene {
    pub fn seek(&mut self, time: f32) {
        self.time = time.rem_euclid(DURATION);
    }

    pub fn framing(&self, w: u32, h: u32) -> [f32; 4] {
        let (w, h) = (w as f32, h as f32);
        let [sx, sy, roll] = if self.motion {
            camera(self.time)
        } else {
            [0.; 3]
        };
        let pad = if self.motion { 0.959 } else { 1. };
        let scale = (1920. / w).min(1080. / h) * pad / self.zoom;
        let (mx, my) = ((1920. - w * scale) * 0.5, (1080. - h * scale) * 0.5);
        // A narrow display keeps the receding avenue in the centre of the shot.
        let focus = (1920. - 1080. * w / h).clamp(0., 1380.) * 0.274;
        let bias = (1080. - 1920. * h / w).max(0.) * -0.23;
        let dx = mx - h * scale * roll.abs() * 0.5;
        let dy = my - w * scale * roll.abs() * 0.5;
        [
            960. + (focus + self.pan[0] - sx).clamp(-dx.max(0.), dx.max(0.)),
            540. + (bias + self.pan[1] - sy).clamp(-dy.max(0.), dy.max(0.)),
            scale,
            roll,
        ]
    }

    pub(crate) fn frame(&self, w: u32, h: u32, srgb: bool, steps: u32) -> Frame {
        let time = self.time.rem_euclid(DURATION);
        // Extrapolate approaching headlights into the tail of the clip to avoid
        // jumping directly from an unlit street to the original first frame.
        let t = if time >= 16. { time - DURATION } else { time };
        let a = (6.217 - t).max(0.17);
        let b = (8.17 - t).max(0.17);
        let drift = 11.0 * (1. - smooth(-0.2, 2.85, t))
            - 34.0 * smooth(4.86, 5.31, t)
            - 255. * smooth(5.21, 5.83, t);
        let bend = 14. * smooth(0.28, 1.38, t) * (1. - smooth(3.33, 4.52, t));
        let lens = |x, y, k| [x, y, k, aperture(x, k)];
        let lamps = [
            lens(1029. + 814.6 / a - drift, 149. + 169.75 / a, 240. / a),
            lens(1029. + 1158. / a - drift, 149. + 146.2 / a, 240. / a),
            lens(998. + 880.1 / b + bend, 151. + 138.34 / b, 198. / b),
            lens(998. + 1152.6 / b + bend, 151. + 128.79 / b, 198. / b),
        ];
        let approach = smooth(-2.48, -0.02, t);
        let first = approach * (1. - smooth(5.02, 5.73, t));
        let second = approach * (1. - smooth(6.98, 7.71, t)) * (0.49 + 0.51 * smooth(2.7, 4.88, t));
        let tail = smooth(6.21, 7.43, t) * (1. - smooth(7.61, 9.46, t));
        let dark = smooth(6.94, 8.68, t) * (1. - smooth(15.5, 16.0, t));
        Frame {
            display: [
                w as f32,
                h as f32,
                self.weather_time.unwrap_or(time),
                u8::from(srgb) as f32,
            ],
            camera: self.framing(w, h),
            look: [self.rain, self.fog, self.lights, self.exposure],
            lamps,
            power: [first, second, tail, dark],
            timing: [
                t,
                steps as f32,
                approach * (1. - smooth(5.43, 5.82, t)),
                approach * (1. - smooth(7.47, 7.89, t)),
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn loop_seam() {
        let mut s = Scene::default();
        s.seek(-0.0001);
        let a = s.frame(1920, 1080, false, 12);
        s.seek(20.);
        let b = s.frame(1920, 1080, false, 12);
        for (x, y) in a.camera.iter().zip(b.camera) {
            assert!((x - y).abs() < 0.01);
        }
        for (x, y) in a.lamps.iter().flatten().zip(b.lamps.iter().flatten()) {
            assert!((x - y).abs() < 0.01);
        }
        assert_eq!(b.display[2], 0.);
    }
    #[test]
    fn alignment_and_occlusion() {
        let s = Scene {
            time: 4.,
            ..Default::default()
        };
        let frame = s.frame(1920, 1080, false, 12);
        assert!((frame.lamps[0][0] - 1400.).abs() < 6.);
        assert!((frame.lamps[1][0] - 1557.).abs() < 7.);
        assert!(aperture(1317., 90.) < 0.01);
        assert!(aperture(1317., 190.) > 0.99);
        assert!(aperture(1400., 90.) > 0.99);
    }
    #[test]
    fn path_stays_inside_textures() {
        for (w, h) in [(3840, 2160), (1000, 2000), (3033, 1080), (1, 1)] {
            for n in 0..600 {
                let [x, y, s, r] = Scene {
                    time: n as f32 / 30.,
                    ..Default::default()
                }
                .framing(w, h);
                let w = w as f32;
                let h = h as f32;
                assert!((x - 960.).abs() + (w + h * r.abs()) * s * 0.5 < 960.01);
                assert!((y - 540.).abs() + (h + w * r.abs()) * s * 0.5 < 540.01);
            }
        }
    }
}
