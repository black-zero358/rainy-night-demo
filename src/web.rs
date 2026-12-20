use crate::{Action, Display, Player, Quality, SOUND, Scene};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct Night {
    display: Display,
    controls: Player,
}

#[wasm_bindgen]
impl Night {
    #[wasm_bindgen(js_name = create)]
    pub async fn create(
        canvas: web_sys::HtmlCanvasElement,
        gl: bool,
        preset: &str,
    ) -> Result<Night, JsValue> {
        let backends = if gl {
            wgpu::Backends::GL
        } else {
            wgpu::Backends::BROWSER_WEBGPU | wgpu::Backends::GL
        };
        let instance = wgpu::util::new_instance_with_webgpu_detection(&wgpu::InstanceDescriptor {
            backends,
            ..Default::default()
        })
        .await;
        let (w, h) = (canvas.width(), canvas.height());
        let target = wgpu::SurfaceTarget::Canvas(canvas);
        let surface = instance
            .create_surface(target)
            .map_err(|err| err.to_string())?;
        let quality = match preset {
            "low" => Quality::Economy,
            "balanced" => Quality::Balanced,
            "ultra" => Quality::Ultra,
            _ => Quality::High,
        };
        let display = Display::new(&instance, surface, w, h, quality).await?;
        let controls = Player::new(Scene::default());
        Ok(Night { display, controls })
    }
    pub fn backend(&self) -> String {
        self.display.name.clone()
    }
    pub fn resize(&mut self, width: u32, height: u32, dpi: f32) {
        self.display.resize(width, height);
        self.controls.resize(width, height, dpi);
    }
    pub fn tick(&mut self, now: f64, media: f32) {
        self.controls.tick(now, (media >= 0.).then_some(media));
    }
    pub fn render(&self) -> Result<(), JsValue> {
        self.display.render(&self.controls).map_err(Into::into)
    }
    pub fn cover(&mut self, t: f32) -> Result<(), JsValue> {
        let saved = (self.controls.scene, self.controls.hidden);
        self.controls.hidden = true;
        self.controls.scene.time = 2.43;
        self.controls.scene.weather_time = Some(t.rem_euclid(20.));
        self.controls.scene.camera.yaw += 0.004 * (t * 0.31).sin();
        let result = self.render();
        (self.controls.scene, self.controls.hidden) = saved;
        result
    }
    pub fn gain(&self) -> f32 {
        self.controls.gain()
    }
    pub fn epoch(&self) -> u32 {
        self.controls.epoch
    }
    pub fn time(&self) -> f32 {
        self.controls.scene.time
    }
    pub fn running(&self) -> bool {
        self.controls.running()
    }
    pub fn playing(&self) -> bool {
        self.controls.playing
    }
    pub fn visible(&self) -> f32 {
        self.controls.visible()
    }
    pub fn popup(&self) -> bool {
        self.controls.panel || self.controls.help
    }
    pub fn pointing(&self) -> bool {
        self.controls.pointing()
    }
    pub fn gain_available(&mut self, ok: bool) {
        self.controls.audio_available = ok;
    }
    pub fn set_fullscreen(&mut self, on: bool) {
        self.controls.fullscreen = on;
    }
    pub fn set_playing(&mut self, playing: bool) {
        self.controls.playing = playing;
        self.controls.wake();
    }
    pub fn seek(&mut self, t: f32) {
        self.controls.seek(t);
    }
    pub fn pointer(&mut self, x: f32, y: f32) {
        self.controls.pointer(x, y);
    }
    pub fn down(&mut self) -> bool {
        self.controls.down() == Action::Fullscreen
    }
    pub fn up(&mut self) {
        self.controls.up();
    }
    pub fn cancel(&mut self) {
        self.controls.cancel();
    }
    pub fn key(&mut self, code: &str) -> bool {
        self.controls.key(code) == Action::Fullscreen
    }
    pub fn hold(&mut self, code: &str, on: bool) -> bool {
        self.controls.hold(code, on)
    }
    pub fn moving(&self) -> bool {
        self.controls.moving()
    }
    pub fn stop_motion(&mut self) {
        self.controls.stop_motion();
    }
    pub fn stick(&mut self, x: f32, y: f32) {
        self.controls.stick = [x, y];
    }
    pub fn wheel(&mut self, delta: f32) {
        self.controls.wheel(delta);
    }
    pub fn set(&mut self, item: &str, value: f32) {
        if !value.is_finite() {
            return;
        }
        let c = &mut self.controls;
        match item {
            "scale" => c.render_scale = value.clamp(0.45, 1.),
            "view" => c.view(value as usize),
            "focus" => c.scene.focus = value > 0.,
            "transmission" => c.scene.transmission = value > 0.,
            "day" => c.scene.day = value > 0.,
            "debug" => c.scene.debug = (value as u32).min(5),
            "wet" => c.scene.wet = value.clamp(0., 1.),
            "tour" => c.scene.tour = value > 0.,
            "rain" => c.scene.rain = value.clamp(0., 3.),
            "fog" => c.scene.fog = value.clamp(0., 3.),
            "lights" => c.scene.lights = value.clamp(0., 3.),
            "exposure" => c.scene.exposure = value.clamp(0.1, 4.),
            "motion" => c.scene.motion = value != 0.,
            "volume" => c.volume = value.clamp(0., 1.),
            "hide" => c.hidden = value != 0.,
            "panel" => c.panel = value != 0.,
            "muted" => c.muted = value != 0.,
            _ => {}
        }
    }
    pub fn spatial(&self) -> Vec<f32> {
        self.controls.scene.spatial().to_vec()
    }
    pub fn traffic(&self) -> Vec<u8> {
        crate::TRAFFIC.to_vec()
    }
    pub fn camera(&self) -> Vec<f32> {
        let c = self.controls.scene.camera_at();
        vec![c.eye.x, c.eye.y, c.eye.z, c.yaw, c.pitch, c.roll, c.fov]
    }
    pub fn mode(&self) -> u32 {
        self.controls.scene.debug
    }
    pub fn sound(&self) -> Vec<u8> {
        SOUND.to_vec()
    }
}
