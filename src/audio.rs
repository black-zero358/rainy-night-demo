//! A single stereo sample clock. The audio callback neither locks nor allocates.
//! On a machine without an output device the display falls back to wall time.
use cpal::{
    FromSample, SampleFormat, SizedSample,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use rainy_night::{CHANNELS, DURATION, Player, SOUND, Scene, TRAFFIC, render::Result};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
    },
    time::Instant,
};

const RATE: f64 = 48000.;
const SAMPLES: usize = SOUND.len() / 4;
const IDLE: u64 = u64::MAX;

struct Shared {
    play: AtomicBool,
    gain: AtomicU32,
    pending: AtomicU64,
    cursor: AtomicU64,
    healthy: AtomicBool,
    spatial: [AtomicU32; CHANNELS],
}

impl Shared {
    fn new() -> Self {
        Self {
            play: AtomicBool::new(false),
            gain: AtomicU32::new(0),
            pending: AtomicU64::new(IDLE),
            cursor: AtomicU64::new(0),
            healthy: AtomicBool::new(true),
            spatial: std::array::from_fn(|i| {
                AtomicU32::new(if i == 0 { 1f32.to_bits() } else { 0 })
            }),
        }
    }
}
fn pcm(n: usize, ch: usize) -> f32 {
    let i = n * 4 + ch * 2;
    i16::from_le_bytes([SOUND[i], SOUND[i + 1]]) as f32 / 32768.
}

struct Mixer {
    ears: [f32; CHANNELS],
    position: f64,
    amplitude: f32,
    previous: f64,
    release: f32,
}

impl Default for Mixer {
    fn default() -> Self {
        let mut ears = [0.; CHANNELS];
        ears[0] = 1.;
        Self {
            position: 0.,
            amplitude: 0.,
            previous: 0.,
            release: 0.,
            ears,
        }
    }
}
fn emitter(pos: f64, id: usize) -> f32 {
    let read = |p: usize| {
        let start = p % (TRAFFIC.len() / 4) * 4 + id * 2;
        i16::from_le_bytes([TRAFFIC[start], TRAFFIC[start + 1]]) as f32 / 32768.
    };
    let n = pos as usize;
    let a = read(n);
    a + (read(n + 1) - a) * pos.fract() as f32
}
fn listener(pos: f64, ears: &[f32; CHANNELS]) -> [f32; 2] {
    let mut out = [interpolate(pos, 0) * ears[0], interpolate(pos, 1) * ears[0]];
    for i in [0, 1] {
        let cursor = pos + 4. * RATE - ears[3 + i * 3] as f64 * RATE;
        let x = emitter(cursor, i);
        out[0] += x * ears[1 + i * 3];
        out[1] += x * ears[2 + i * 3];
    }
    out
}
pub fn soundtrack(scene: &Scene) -> Vec<u8> {
    let mut track = Vec::with_capacity(SAMPLES * 4);
    let mut s = *scene;
    s.seek(0.);
    let mut from = s.spatial();
    // Evaluate the acoustic path at 500 Hz and interpolate the delay as
    // well as the gain for every sample. Quantising delay adds sidebands.
    const BLOCK: usize = 96;
    for i in (0..SAMPLES).step_by(BLOCK) {
        s.seek((i + BLOCK) as f32 / RATE as f32);
        let to = s.spatial();
        for k in 0..BLOCK {
            let u = k as f32 / BLOCK as f32;
            let ears = std::array::from_fn(|j| from[j] + (to[j] - from[j]) * u);
            let sample = listener((i + k) as f64, &ears);
            for x in sample {
                track
                    .extend_from_slice(&((x.clamp(-1., 1.) * 32767.).round() as i16).to_le_bytes());
            }
        }
        from = to;
    }
    track
}
fn interpolate(position: f64, channel: usize) -> f32 {
    let index = position as usize % SAMPLES;
    let next = (index + 1) % SAMPLES;
    let a = pcm(index, channel);
    a + position.fract() as f32 * (pcm(next, channel) - a)
}

impl Mixer {
    fn fill<T: SizedSample + FromSample<f32>>(
        &mut self,
        state: &Shared,
        output: &mut [T],
        channels: usize,
        rate: f64,
    ) {
        let spatial = std::array::from_fn::<_, CHANNELS, _>(|i| {
            f32::from_bits(state.spatial[i].load(Ordering::Relaxed))
        });
        let pending = state.pending.swap(IDLE, Ordering::AcqRel);
        if pending != IDLE {
            // On a seek the old playhead runs for a few more milliseconds.
            // An abrupt reset to zero is audible over the noise floor.
            self.previous = self.position;
            self.release = self.amplitude;
            self.position = f64::from_bits(pending) * RATE;
            if self.amplitude == 0. {
                self.ears = spatial;
            }
            self.amplitude = 0.;
        }
        let playing = state.play.load(Ordering::Acquire);
        if !playing && self.amplitude.max(self.release) < 1e-5 {
            output.fill(T::from_sample(0.0));
            self.amplitude = 0.;
            self.release = 0.;
            return;
        }
        let target = if playing {
            f32::from_bits(state.gain.load(Ordering::Relaxed))
        } else {
            0.
        };
        let step = RATE / rate;
        let ramp = (1. - (-1. / (rate * 0.004)).exp()) as f32;
        for frame in output.chunks_exact_mut(channels) {
            self.amplitude += (target - self.amplitude) * ramp;
            for (i, a) in self.ears.iter_mut().enumerate() {
                let diff = spatial[i] - *a;
                let rate = if i == 3 || i == 6 {
                    ramp * 0.12
                } else {
                    ramp * 0.27
                };
                *a += diff * rate;
            }
            let [mut left, mut right] =
                listener(self.position, &self.ears).map(|x| x * self.amplitude);
            if self.release > 1e-5 {
                self.release *= 1. - ramp;
                let prev = listener(self.previous, &self.ears);
                left += self.release * prev[0];
                right += self.release * prev[1];
                self.previous += step;
            }
            left = left.clamp(-1., 1.);
            right = right.clamp(-1., 1.);
            if channels == 1 {
                frame[0] = T::from_sample(0.5 * (left + right));
            } else {
                frame[0] = T::from_sample(left);
                frame[1] = T::from_sample(right);
                frame[2..].fill(T::from_sample(0.));
            }
            self.position += step;
            if self.position >= SAMPLES as f64 {
                self.position -= SAMPLES as f64;
            }
        }
        state
            .cursor
            .store((self.position / RATE).to_bits(), Ordering::Release);
    }
}
pub struct Audio {
    _stream: cpal::Stream,
    state: Arc<Shared>,
    transport: bool,
    epoch: u32,
    last: f64,
    update: Instant,
    pub info: String,
}

fn build<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    state: &Arc<Shared>,
) -> Result<cpal::Stream> {
    let (channels, rate) = (config.channels as usize, config.sample_rate.0 as f64);
    let mut mixer = Mixer::default();
    let (signal, errors) = (Arc::clone(state), Arc::clone(state));
    device
        .build_output_stream(
            config,
            move |data: &mut [T], _| mixer.fill(&signal, data, channels, rate),
            move |err| {
                eprintln!("Audio output stopped: {err}");
                errors.healthy.store(false, Ordering::Release);
            },
            None,
        )
        .map_err(|err| err.to_string())
}

impl Audio {
    pub fn new() -> Result<Self> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or("No audio output")?;
        let config = device.default_output_config().map_err(|e| e.to_string())?;
        let format = config.sample_format();
        let config: cpal::StreamConfig = config.into();
        let state = Arc::new(Shared::new());
        let stream = match format {
            SampleFormat::F32 => build::<f32>(&device, &config, &state),
            SampleFormat::F64 => build::<f64>(&device, &config, &state),
            SampleFormat::I16 => build::<i16>(&device, &config, &state),
            SampleFormat::I32 => build::<i32>(&device, &config, &state),
            SampleFormat::U16 => build::<u16>(&device, &config, &state),
            _ => Err(format!("Unsupported audio sample format {format:?}")),
        }?;
        stream.play().map_err(|e| e.to_string())?;
        let info = format!(
            "{format:?}, {} Hz, {} channels",
            config.sample_rate.0, config.channels
        );
        Ok(Self {
            _stream: stream,
            state,
            transport: false,
            epoch: 0,
            last: 0.,
            update: Instant::now(),
            info,
        })
    }

    pub fn time(&mut self, player: &Player) -> Option<f32> {
        let state = &*self.state;
        if !state.healthy.load(Ordering::Acquire) {
            return None;
        }
        for (a, value) in state.spatial.iter().zip(player.scene.spatial()) {
            a.store(value.to_bits(), Ordering::Relaxed);
        }
        let active = player.running();
        state.gain.store(player.gain().to_bits(), Ordering::Relaxed);
        if self.epoch != player.epoch || self.transport != active {
            self.epoch = player.epoch;
            self.transport = active;
            self.update = Instant::now();
            if active {
                state
                    .pending
                    .store((player.scene.time as f64).to_bits(), Ordering::Release);
            }
            state.play.store(active, Ordering::Release);
            return Some(player.scene.time);
        }
        if !active {
            return Some(player.scene.time);
        }
        let cursor = f64::from_bits(state.cursor.load(Ordering::Acquire));
        if state.pending.load(Ordering::Acquire) != IDLE {
            if self.update.elapsed().as_secs_f32() > 0.4 {
                return None;
            }
            return Some(player.scene.time);
        }
        if cursor != self.last {
            self.last = cursor;
            self.update = Instant::now();
        }
        // Interpolate short gaps between pull callbacks without accumulating drift.
        let gap = self.update.elapsed().as_secs_f32();
        if gap > 0.4 {
            return None;
        }
        Some((cursor as f32 + gap.min(0.025)).rem_euclid(DURATION))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transparent_stereo_and_loop() {
        let s = Shared::new();
        s.play.store(true, Ordering::Release);
        s.gain.store(1f32.to_bits(), Ordering::Relaxed);
        let mut m = Mixer {
            position: (SAMPLES - 10) as f64,
            amplitude: 1.,
            ..Default::default()
        };
        let mut out = [0f32; 512];
        m.fill(&s, &mut out, 2, 48000.);
        for (n, value) in out.iter().enumerate() {
            let expect = pcm((n / 2 + SAMPLES - 10) % SAMPLES, n % 2);
            assert_eq!(*value, expect);
        }
        assert_eq!(m.position, 246.);
    }
    #[test]
    fn seek_fades_the_old_playhead() {
        let s = Shared::new();
        s.play.store(true, Ordering::Release);
        s.gain.store(1f32.to_bits(), Ordering::Relaxed);
        s.pending.store(7.5f64.to_bits(), Ordering::Release);
        let mut m = Mixer {
            position: 76543.,
            amplitude: 1.,
            ..Default::default()
        };
        let mut output = [0f32; 6144];
        m.fill(&s, &mut output, 2, 48000.);
        for ch in 0..2 {
            assert!((output[ch] - pcm(76543, ch)).abs() < 0.002);
            assert!((output[6142 + ch] - pcm(360000 + 3071, ch)).abs() < 1e-5);
        }
    }
    #[test]
    fn resampling_seeking_and_mute() {
        let s = Shared::new();
        s.play.store(true, Ordering::Release);
        s.gain.store(1f32.to_bits(), Ordering::Release);
        s.pending.store(19.75f64.to_bits(), Ordering::Release);
        let mut m = Mixer::default();
        let mut out = vec![0f32; 44100];
        m.fill(&s, &mut out, 1, 44100.);
        assert!((m.position - 36000.).abs() < 0.01);
        assert!(out.iter().any(|s| s.abs() > 0.02));
        s.play.store(false, Ordering::Release);
        m.fill(&s, &mut out, 1, 44100.);
        m.fill(&s, &mut out, 1, 44100.);
        assert!(out.iter().all(|s| *s == 0.));
    }
}
