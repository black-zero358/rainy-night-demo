#![cfg_attr(all(windows, not(feature = "console")), windows_subsystem = "windows")]
mod audio;
mod capture;
mod desktop;
use rainy_night::{
    Gpu, Quality, Renderer, Scene,
    render::{FORMAT, Result},
};
use std::{env, path::PathBuf};

const HELP: &str = r#"Rainy Night II  |  雨夜

  RainyNight.exe [--fullscreen] [--mute] [--paused] [--panel | --hide-controls]
  RainyNight.exe --time 3.75 --capture frame.png
  RainyNight.exe --times 0,1.4,3.75,5.8 --capture frames
  RainyNight.exe --export preview.mp4 --fps 60

  --width PX --height PX         1920 x 1080 by default
  --backend vulkan|dx12          Direct3D 12 or Vulkan
  --preset low|balanced|high|ultra
  --time SECONDS                 Position in the 20 s loop
  --view 1..6 --day --wet 0..1 --tour
  --camera X,Y,Z,YAW,PITCH,FOV   World position in metres, angles in degrees
  --debug normal|rough|depth|shadow|wire
  --lane METRES --offset SECONDS
  --still                        Disable handheld camera motion
  --deep-focus                   Disable close-up depth of field
  --opaque-leaves                Disable transmitted light in fallen leaves
  --rain N --fog N --lights N    Range 0 to 3, default 1
  --exposure N                   Range 0.1 to 4, default 1
  --benchmark FRAMES             Offscreen rendering throughput
  --run-for SECONDS [--hidden]   Time-limited window test
  --report FILE                  Save benchmark or window statistics

  Export creates one complete loop starting at 0 s, with the spatial stereo
  sound. It requires ffmpeg on PATH. Interactive playback needs no codecs.
  Space  Play/pause     M  Mute     F  Fullscreen     P  Controls
  WASD   Fly            Q/E Down/up  Z/X  Roll      Drag   Look around
  1..6   Views          V  Debug    B  Day/night    U   Wet/dry
  G      Tour           O  Focus    /  Help         C   Precision
  T      Toggle leaf transmission
  R      Replay         H  Hide     0  Reset          Arrows  Seek/volume"#;

struct Options {
    w: u32,
    h: u32,
    quality: Quality,
    backend: wgpu::Backends,
    scene: Scene,
    path: Option<PathBuf>,
    times: Vec<f32>,
    bench: u32,
    muted: bool,
    paused: bool,
    hide_controls: bool,
    panel: bool,
    fullscreen: bool,
    hidden: bool,
    run_for: Option<f32>,
    report: Option<PathBuf>,
    export: Option<PathBuf>,
    fps: u32,
}
impl Options {
    fn parse() -> Result<Self> {
        let mut opts = Self {
            w: 1920,
            h: 1080,
            quality: Quality::High,
            backend: wgpu::Backends::VULKAN | wgpu::Backends::DX12,
            scene: Scene::default(),
            path: None,
            times: Vec::new(),
            bench: 0,
            muted: false,
            paused: false,
            hide_controls: false,
            panel: false,
            fullscreen: false,
            hidden: false,
            run_for: None,
            report: None,
            export: None,
            fps: 60,
        };
        let mut args = env::args().skip(1);
        while let Some(arg) = args.next() {
            let mut value = || {
                args.next()
                    .ok_or_else(|| format!("Missing value for {arg}"))
            };
            let number = |s: String| {
                s.parse::<f32>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .ok_or_else(|| format!("Invalid value for {arg}"))
            };
            match arg.as_str() {
                "--width" => opts.w = value()?.parse().map_err(|_| "Invalid width")?,
                "--height" => opts.h = value()?.parse().map_err(|_| "Invalid height")?,
                "--time" => opts.scene.seek(number(value()?)?),
                "--times" => {
                    opts.times = value()?
                        .split(',')
                        .map(|v| number(v.into()))
                        .collect::<Result<_>>()?
                }
                "--capture" => opts.path = Some(value()?.into()),
                "--export" => opts.export = Some(value()?.into()),
                "--fps" => opts.fps = value()?.parse().map_err(|_| "Invalid FPS")?,
                "--report" => opts.report = Some(value()?.into()),
                "--run-for" => opts.run_for = Some(number(value()?)?.clamp(0.5, 3600.)),
                "--mute" => opts.muted = true,
                "--paused" => opts.paused = true,
                "--hide-controls" => opts.hide_controls = true,
                "--panel" => opts.panel = true,
                "--fullscreen" => opts.fullscreen = true,
                "--hidden" => opts.hidden = true,
                "--benchmark" => {
                    opts.bench = value()?.parse().map_err(|_| "Invalid frame count")?
                }
                "--preset" => {
                    opts.quality = match value()?.as_str() {
                        "low" => Quality::Economy,
                        "balanced" => Quality::Balanced,
                        "high" => Quality::High,
                        "ultra" => Quality::Ultra,
                        _ => return Err("Preset: low | balanced | high | ultra".into()),
                    }
                }
                "--backend" => {
                    opts.backend = match value()?.as_str() {
                        "vulkan" => wgpu::Backends::VULKAN,
                        "dx12" => wgpu::Backends::DX12,
                        _ => return Err("Backend: vulkan | dx12".into()),
                    }
                }
                "--view" => {
                    let id = value()?.parse().map_err(|_| "Invalid view")?;
                    if !(1..=rainy_night::VIEWS).contains(&id) {
                        return Err("View must be between 1 and 6".into());
                    }
                    opts.scene.view(id);
                }
                "--day" => opts.scene.day = true,
                "--tour" => opts.scene.tour = true,
                "--wet" => opts.scene.wet = number(value()?)?.clamp(0., 1.),
                "--offset" => opts.scene.offset = number(value()?)?,
                "--lane" => opts.scene.lane = number(value()?)?.clamp(-0.54, 3.3),
                "--camera" => {
                    let p = value()?
                        .split(',')
                        .map(|v| number(v.into()))
                        .collect::<Result<Vec<_>>>()?;
                    if p.len() != 6 {
                        return Err("Need x,y,z,yaw,pitch,fov".into());
                    }
                    opts.scene.tour = false;
                    let c = &mut opts.scene.camera;
                    c.eye = glam::vec3(p[0], p[1], p[2]);
                    c.yaw = p[3].to_radians();
                    c.travel(glam::Vec3::ZERO, 0.);
                    c.pitch = p[4].clamp(-89.9, 89.9).to_radians();
                    c.fov = p[5].clamp(15., 110.);
                }
                "--debug" => {
                    opts.scene.debug = match value()?.as_str() {
                        "normal" => 1,
                        "rough" => 2,
                        "depth" => 3,
                        "shadow" => 4,
                        "wire" => 5,
                        _ => return Err("Debug: normal | rough | depth | shadow | wire".into()),
                    }
                }
                "--still" => opts.scene.motion = false,
                "--deep-focus" => opts.scene.focus = false,
                "--opaque-leaves" => opts.scene.transmission = false,
                "--rain" => opts.scene.rain = number(value()?)?.clamp(0., 3.),
                "--fog" => opts.scene.fog = number(value()?)?.clamp(0., 3.),
                "--lights" => opts.scene.lights = number(value()?)?.clamp(0., 3.),
                "--exposure" => opts.scene.exposure = number(value()?)?.clamp(0.1, 4.),
                _ => return Err(format!("Invalid argument {arg}")),
            }
        }
        if opts.w == 0 || opts.h == 0 || opts.w > 7680 || opts.h > 4320 {
            return Err("Invalid render size".into());
        }
        if opts.fps == 0 || opts.fps > 120 {
            return Err("FPS must be between 1 and 120".into());
        }
        if opts.hidden && opts.run_for.is_none() {
            return Err("Hidden smoke tests require --run-for".into());
        }
        if !opts.times.is_empty() && opts.path.is_none() {
            return Err("--times requires --capture DIRECTORY".into());
        }
        Ok(opts)
    }
}

fn run() -> Result<()> {
    match env::args().nth(1).as_deref() {
        Some("--help" | "-h") => {
            println!("{HELP}");
            return Ok(());
        }
        Some("--version" | "-V") => {
            println!("Rainy Night {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        _ => {}
    }
    let opts = Options::parse()?;
    if opts.path.is_none() && opts.bench == 0 && opts.export.is_none() {
        return desktop::run(opts);
    }
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: opts.backend,
        ..Default::default()
    });
    let g = pollster::block_on(Gpu::new(&instance, None))?;
    println!("{}  {}x{}  {:?}", g.label(), opts.w, opts.h, opts.quality);
    let r = Renderer::new(&g, FORMAT, opts.quality)?;
    let target = capture::Target::new(&g, &r, opts.w, opts.h);
    if let Some(path) = opts.path {
        if opts.times.is_empty() {
            target.save(&opts.scene, &path)?;
        } else {
            std::fs::create_dir_all(&path).map_err(|e| e.to_string())?;
            for t in opts.times {
                let mut s = opts.scene;
                s.seek(t);
                target.save(&s, &path.join(format!("{t:05.2}.png")))?;
            }
        }
    }
    if let Some(path) = opts.export {
        target.export(&opts.scene, &path, opts.fps)?;
    }
    if opts.bench > 0 {
        let rate = target.benchmark(&opts.scene, opts.bench)?;
        let data = format!(
            "{} {}x{} {:?}  {} frames, {:.1} fps\n",
            g.label(),
            opts.w,
            opts.h,
            opts.quality,
            opts.bench,
            rate
        );
        print!("{data}");
        if let Some(path) = opts.report {
            std::fs::write(path, data).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn main() {
    #[cfg(all(windows, not(feature = "console")))]
    if env::args().len() > 1 {
        // SAFETY: Attach to the parent shell for CLI diagnostics. No pointers are passed.
        unsafe {
            windows_sys::Win32::System::Console::AttachConsole(u32::MAX);
        }
    }
    if let Err(err) = run() {
        eprintln!("Rainy Night: {err}");
        #[cfg(windows)]
        if env::args().len() == 1 {
            let msg: Vec<u16> = format!("无法启动雨夜。请检查显卡驱动或打开网页版。\n{err}\0")
                .encode_utf16()
                .collect();
            let caption: Vec<u16> = "雨夜 · Rainy Night\0".encode_utf16().collect();
            // SAFETY: Both arguments are NUL-terminated and live until the dialog returns.
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW(
                    std::ptr::null_mut(),
                    msg.as_ptr(),
                    caption.as_ptr(),
                    0x10,
                );
            }
        }
        std::process::exit(1);
    }
}
