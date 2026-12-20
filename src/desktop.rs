use super::{Options, audio::Audio};
use rainy_night::{Action, Display, Player, render::Result};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalSize, PhysicalSize},
    event::{ElementState, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{CursorIcon, Fullscreen, Icon, Window, WindowId},
};

pub fn run(opts: Options) -> Result<()> {
    let events = EventLoop::new().map_err(|e| e.to_string())?;
    let mut player = Player::new(opts.scene);
    player.muted = opts.muted;
    player.playing = !opts.paused;
    player.hidden = opts.hide_controls && !opts.panel;
    player.panel = opts.panel;
    player.fullscreen = opts.fullscreen;
    let now = Instant::now();
    let mut app = Desktop {
        opts,
        player,
        window: None,
        display: None,
        audio: None,
        clock: now,
        next: now,
        sleeping: false,
        frames: 0,
        error: None,
        report: String::new(),
        cursor: None,
    };
    events.run_app(&mut app).map_err(|e| e.to_string())?;
    if let Some(err) = app.error {
        return Err(err);
    }
    if let Some(path) = &app.opts.report {
        app.report += &format!(
            "elapsed={:.4}\nframes={}\ntime={:.4}\noutput={}\n",
            app.clock.elapsed().as_secs_f32(),
            app.frames,
            app.player.scene.time,
            app.player.audio_available
        );
        std::fs::write(path, &app.report).map_err(|e| e.to_string())?;
    }
    Ok(())
}

struct Desktop {
    opts: Options,
    player: Player,
    window: Option<Arc<Window>>,
    display: Option<Display>,
    audio: Option<Audio>,
    clock: Instant,
    next: Instant,
    sleeping: bool,
    frames: usize,
    error: Option<String>,
    report: String,
    cursor: Option<(bool, bool)>,
}
impl Desktop {
    fn open(&mut self, event_loop: &ActiveEventLoop) -> Result<()> {
        let icon = image::load_from_memory(include_bytes!("../assets/rain.png"))
            .ok()
            .and_then(|img| {
                Icon::from_rgba(img.to_rgba8().into_raw(), img.width(), img.height()).ok()
            });
        let monitor = event_loop.primary_monitor();
        let mut w = self.opts.w;
        let mut h = self.opts.h;
        if let Some(monitor) = &monitor {
            let space = monitor.size();
            let factor = (0.84 * space.width as f32 / w as f32)
                .min(0.82 * space.height as f32 / h as f32)
                .min(1.);
            w = (factor * w as f32).round() as u32;
            h = (factor * h as f32).round() as u32;
        }
        let attrs = Window::default_attributes()
            .with_title("雨夜 II  ·  Rainy Night")
            .with_visible(false)
            .with_window_icon(icon)
            .with_inner_size(PhysicalSize::new(w, h))
            .with_min_inner_size(LogicalSize::new(420., 268.))
            .with_fullscreen(self.opts.fullscreen.then_some(Fullscreen::Borderless(None)));
        let window = Arc::new(event_loop.create_window(attrs).map_err(|e| e.to_string())?);
        if let Some(monitor) = monitor.filter(|_| !self.opts.fullscreen) {
            let size = window.outer_size();
            let mut pos = monitor.position();
            pos.x += monitor.size().width.saturating_sub(size.width) as i32 / 2;
            pos.y += monitor.size().height.saturating_sub(size.height) as i32 / 2;
            window.set_outer_position(pos);
        }
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: self.opts.backend,
            ..Default::default()
        });
        let surface = instance
            .create_surface(Arc::clone(&window))
            .map_err(|e| e.to_string())?;
        let size = window.inner_size();
        let (w, h) = (size.width.max(1), size.height.max(1));
        self.player.resize(w, h, window.scale_factor() as f32);
        let display =
            pollster::block_on(Display::new(&instance, surface, w, h, self.opts.quality))?;
        self.report += &format!("gpu={}\nsize={}x{}\n", display.name, w, h);
        match Audio::new() {
            Ok(audio) => {
                self.report += &format!("audio={}\n", audio.info);
                self.audio = Some(audio);
            }
            Err(e) => {
                self.player.audio_available = false;
                self.report += &format!("audio={e}\n");
                eprintln!("No audio output: {e}");
            }
        }
        display.render(&self.player)?;
        // Windowed smoke tests exercise the real swap chain without stealing focus.
        if !self.opts.hidden {
            window.set_visible(true);
        }
        self.clock = Instant::now();
        self.next = self.clock;
        self.display = Some(display);
        self.window = Some(window);
        Ok(())
    }
    fn activate(&mut self, action: Action) {
        if action == Action::Fullscreen
            && let Some(w) = &self.window
        {
            let full = w.fullscreen().is_none();
            w.set_fullscreen(full.then_some(Fullscreen::Borderless(None)));
            self.player.fullscreen = full;
        }
    }
    fn resize(&mut self, size: PhysicalSize<u32>) {
        self.sleeping = size.width == 0 || size.height == 0;
        if self.sleeping {
            return;
        }
        if let (Some(w), Some(display)) = (&self.window, &mut self.display) {
            let dpr = w.scale_factor() as f32;
            self.player.resize(size.width, size.height, dpr);
            display.resize(size.width, size.height);
        }
    }
    fn redraw(&mut self, ev: &ActiveEventLoop) {
        let Some(window) = &self.window else {
            return;
        };
        let Some(display) = &self.display else {
            return;
        };
        if self.sleeping && !self.opts.hidden {
            return;
        }
        let now = self.clock.elapsed().as_secs_f64();
        let media = self.audio.as_mut().and_then(|a| a.time(&self.player));
        if media.is_none() && self.audio.is_some() {
            self.audio = None;
            self.player.audio_available = false;
        }
        self.player.tick(now, media);
        let cursor = (self.player.visible() > 0., self.player.pointing());
        if self.cursor != Some(cursor) {
            window.set_cursor_visible(cursor.0);
            window.set_cursor(if cursor.1 {
                CursorIcon::Pointer
            } else {
                CursorIcon::Default
            });
            self.cursor = Some(cursor);
        }
        window.pre_present_notify();
        if let Err(e) = display.render(&self.player) {
            self.error = Some(e);
            ev.exit();
            return;
        }
        self.frames += 1;
        if self.opts.run_for.is_some_and(|v| now >= v as f64) {
            ev.exit();
        }
        let dt = if self.player.running() || self.player.moving() || self.player.scene.tour {
            1. / 60.
        } else {
            1. / 12.
        };
        self.next += Duration::from_secs_f64(dt);
        if self.next < Instant::now() {
            self.next = Instant::now();
        }
    }
}
impl ApplicationHandler for Desktop {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_none()
            && let Err(e) = self.open(event_loop)
        {
            self.error = Some(e);
            event_loop.exit();
        }
    }
    fn window_event(&mut self, ev: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let mut redraw = true;
        match event {
            WindowEvent::CloseRequested => ev.exit(),
            WindowEvent::Resized(size) => self.resize(size),
            WindowEvent::ScaleFactorChanged { .. } => {
                if let Some(w) = &self.window {
                    self.resize(w.inner_size());
                }
            }
            WindowEvent::Occluded(value) => self.sleeping = value && !self.opts.hidden,
            WindowEvent::Focused(false) => {
                self.player.cancel();
                self.player.stop_motion();
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    if self
                        .player
                        .hold(&format!("{code:?}"), event.state.is_pressed())
                    {
                        self.next = Instant::now();
                        return;
                    }
                    if !event.state.is_pressed() {
                        return;
                    }
                    if event.repeat
                        && !matches!(
                            code,
                            KeyCode::ArrowLeft
                                | KeyCode::ArrowRight
                                | KeyCode::ArrowUp
                                | KeyCode::ArrowDown
                        )
                    {
                        return;
                    }
                    let action = self.player.key(&format!("{code:?}"));
                    self.activate(action);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.player.pointer(position.x as f32, position.y as f32)
            }
            WindowEvent::CursorLeft { .. } => self.player.cancel(),
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                if state == ElementState::Pressed {
                    let action = self.player.down();
                    self.activate(action);
                } else {
                    self.player.up();
                }
            }
            WindowEvent::MouseWheel { delta, .. } => self.player.wheel(
                match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 100.,
                }
                .clamp(-3., 3.),
            ),
            WindowEvent::Touch(touch) => {
                self.player
                    .pointer(touch.location.x as f32, touch.location.y as f32);
                match touch.phase {
                    TouchPhase::Started => {
                        let action = self.player.down();
                        self.activate(action);
                    }
                    TouchPhase::Moved => {}
                    TouchPhase::Ended => {
                        self.player.up();
                        self.player.cancel();
                    }
                    TouchPhase::Cancelled => self.player.cancel(),
                }
            }
            WindowEvent::RedrawRequested => {
                self.redraw(ev);
                redraw = false;
            }
            _ => redraw = false,
        }
        if redraw {
            self.next = Instant::now();
        }
    }
    fn about_to_wait(&mut self, ev: &ActiveEventLoop) {
        if self
            .opts
            .run_for
            .is_some_and(|v| self.clock.elapsed().as_secs_f32() >= v)
        {
            ev.exit();
            return;
        }
        if self.sleeping && !self.opts.hidden {
            ev.set_control_flow(ControlFlow::Wait);
            return;
        }
        if self.next <= Instant::now() {
            // Win32 does not send WM_PAINT to an invisible HWND.
            if self.opts.hidden {
                self.redraw(ev);
            } else if let Some(w) = &self.window {
                w.request_redraw();
            }
        }
        ev.set_control_flow(ControlFlow::WaitUntil(self.next));
    }
}
