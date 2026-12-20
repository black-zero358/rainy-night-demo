//! Headless reference captures include all rendering passes except UI.
use rainy_night::{
    Gpu, Renderer, Scene,
    render::{FORMAT, Result, offscreen},
};
use std::{
    path::Path,
    sync::mpsc,
    time::{Duration, Instant},
};
use wgpu as gpu;

pub struct Target<'a> {
    gpu: &'a Gpu,
    renderer: &'a Renderer,
    texture: gpu::Texture,
    view: gpu::TextureView,
    readback: gpu::Buffer,
    w: u32,
    h: u32,
    pitch: u32,
}
impl<'a> Target<'a> {
    pub fn new(g: &'a Gpu, r: &'a Renderer, w: u32, h: u32) -> Self {
        let texture = offscreen(&g.device, w, h, FORMAT, "Offscreen");
        let view = texture.create_view(&Default::default());
        let pitch = (w * 4).next_multiple_of(gpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let readback = g.device.create_buffer(&gpu::BufferDescriptor {
            label: Some("Readback"),
            size: pitch as u64 * h as u64,
            usage: gpu::BufferUsages::COPY_DST | gpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        Self {
            gpu: g,
            renderer: r,
            texture,
            view,
            readback,
            w,
            h,
            pitch,
        }
    }

    pub fn render(&self, scene: &Scene) {
        self.renderer
            .draw(self.gpu, &self.view, self.w, self.h, scene)
    }
    fn wait(&self) -> Result<()> {
        self.gpu
            .device
            .poll(gpu::PollType::Wait {
                timeout: Some(Duration::from_secs(45)),
                submission_index: None,
            })
            .map_err(|e| format!("Waiting for render: {e}"))?;
        Ok(())
    }
    pub fn read(&self) -> Result<Vec<u8>> {
        let g = self.gpu;
        let mut encoder = g.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            self.texture.as_image_copy(),
            gpu::TexelCopyBufferInfo {
                buffer: &self.readback,
                layout: gpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(self.pitch),
                    rows_per_image: None,
                },
            },
            self.texture.size(),
        );
        g.queue.submit(Some(encoder.finish()));
        let slice = self.readback.slice(..);
        let (tx, rx) = mpsc::sync_channel(1);
        slice.map_async(gpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.wait()?;
        rx.recv_timeout(Duration::from_secs(5))
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        let mut bytes = Vec::with_capacity((4 * self.w * self.h) as usize);
        {
            let mapped = slice.get_mapped_range();
            for row in mapped.chunks_exact(self.pitch as usize) {
                bytes.extend_from_slice(&row[..self.w as usize * 4]);
            }
        }
        self.readback.unmap();
        Ok(bytes)
    }
    pub fn save(&self, scene: &Scene, path: &Path) -> Result<()> {
        self.render(scene);
        image::save_buffer(path, &self.read()?, self.w, self.h, image::ColorType::Rgba8)
            .map_err(|e| e.to_string())
    }
    pub fn export(&self, scene: &Scene, path: &Path, fps: u32) -> Result<()> {
        use std::{
            io::Write,
            process::{Command, Stdio},
        };
        if !self.w.is_multiple_of(2) || !self.h.is_multiple_of(2) {
            return Err("MP4 requires even dimensions".into());
        }
        let output = std::path::absolute(path).map_err(|e| e.to_string())?;
        let pcm = std::env::temp_dir().join(format!("RainyNight-{}-sound.pcm", std::process::id()));
        let mut audio = std::fs::File::create_new(&pcm).map_err(|e| e.to_string())?;
        let export = || -> Result<()> {
            audio
                .write_all(&crate::audio::soundtrack(scene))
                .map_err(|e| e.to_string())?;
            drop(audio);
            let mut cmd = Command::new("ffmpeg");
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x08000000);
            }
            let mut process = cmd
                .args([
                    "-n",
                    "-loglevel",
                    "error",
                    "-f",
                    "rawvideo",
                    "-pix_fmt",
                    "rgba",
                    "-s",
                    &format!("{}x{}", self.w, self.h),
                    "-r",
                    &fps.to_string(),
                    "-i",
                    "pipe:0",
                    "-f",
                    "s16le",
                    "-ar",
                    "48000",
                    "-ac",
                    "2",
                    "-i",
                ])
                .arg(&pcm)
                .args([
                    "-vf",
                    "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p",
                    "-color_primaries",
                    "bt709",
                    "-color_trc",
                    "bt709",
                    "-colorspace",
                    "bt709",
                    "-c:v",
                    "libx264",
                    "-preset",
                    "fast",
                    "-threads",
                    "6",
                    "-crf",
                    "15",
                    "-c:a",
                    "aac",
                    "-b:a",
                    "256k",
                    "-movflags",
                    "+faststart",
                ])
                .arg(output)
                .stdin(Stdio::piped())
                .spawn()
                .map_err(|e| format!("Cannot start ffmpeg: {e}"))?;
            let mut pipe = process.stdin.take().ok_or("Cannot open FFmpeg input")?;
            let frames = (|| -> Result<()> {
                let mut s = *scene;
                for n in 0..20 * fps {
                    s.seek(n as f32 / fps as f32);
                    self.render(&s);
                    pipe.write_all(&self.read()?).map_err(|e| e.to_string())?;
                }
                Ok(())
            })();
            drop(pipe);
            let status = process.wait().map_err(|e| e.to_string())?;
            frames?;
            if status.success() {
                Ok(())
            } else {
                Err(format!("FFmpeg exited with {status}"))
            }
        };
        let result = export();
        let _ = std::fs::remove_file(&pcm);
        result
    }
    pub fn benchmark(&self, s: &Scene, count: u32) -> Result<f64> {
        let mut scene = *s;
        for _ in 0..12 {
            self.render(&scene);
        }
        self.wait()?;
        let t0 = Instant::now();
        for n in 0..count {
            scene.seek(s.time + 7.15 * n as f32 / count as f32);
            self.render(&scene);
            if n % 12 == 11 {
                self.wait()?;
            }
        }
        self.wait()?;
        Ok(count as f64 / t0.elapsed().as_secs_f64())
    }
}
