//! Transport and immediate-mode, auto-hiding controls shared by the native and web builds.
use crate::{DURATION, Scene};
use bytemuck::{Pod, Zeroable};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Control {
    None,
    Play,
    Volume,
    Settings,
    Screen,
    Scrub,
    Slider(usize),
    View(usize),
    Motion,
    Transmission,
    Reset,
    Popup,
    Canvas,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    None,
    Fullscreen,
}

#[derive(Clone, Copy)]
struct Layout {
    scale: f32,
    w: f32,
    h: f32,
    left: f32,
    right: f32,
    y: f32,
    start: f32,
    end: f32,
    compact: bool,
    panel: f32,
    top: f32,
}
impl Layout {
    fn new(width: u32, height: u32, dpi: f32) -> Self {
        let (pw, ph) = (width.max(1) as f32, height.max(1) as f32);
        let scale = dpi.clamp(0.5, 4.).min(pw / 350.).min(ph / 432.);
        let (w, h) = (pw / scale, ph / scale);
        let width = (w - 32.).min(616.);
        let (left, right) = ((w - width) / 2., (w + width) / 2.);
        let y = h - (h * 0.068).clamp(44., 64.);
        let compact = width < 456.;
        let start = left + if compact { 54. } else { 109. };
        let end = right - if compact { 138. } else { 191. };
        Self {
            scale,
            w,
            h,
            left,
            right,
            y,
            start,
            end,
            compact,
            panel: right - 312.,
            top: y - 354.,
        }
    }
    fn bar(self) -> (f32, f32, f32) {
        let w = ((self.w - 32.) / 6.).min(73.);
        let x = if self.w < 700. {
            (self.w - 6. * w) * 0.5
        } else {
            26.
        };
        (x, if self.h < 560. { 12. } else { 22. }, w)
    }
    fn hit(self, x: f32, y: f32, open: bool, help: bool) -> Control {
        if open
            && (self.panel..=self.right).contains(&x)
            && (self.top..=self.top + 312.).contains(&y)
        {
            let (u, v) = (x - self.panel, y - self.top);
            if v < 54. && u > 266. {
                return Control::Settings;
            }
            if v < 54. && u > 203. {
                return Control::Reset;
            }
            if (60.0..256.0).contains(&v) && (71.0..249.0).contains(&u) {
                return Control::Slider(((v - 60.) / 39.2) as usize);
            }
            if v > 262. {
                return if u < 156. {
                    Control::Transmission
                } else {
                    Control::Motion
                };
            }
            return Control::Popup;
        }
        let (x0, y0, width) = self.bar();
        if (!open || self.h > 562.)
            && (y0..=y0 + 42.).contains(&y)
            && (x0..x0 + 6. * width).contains(&x)
        {
            return Control::View(((x - x0) / width) as usize);
        }
        if help && (x0..=x0 + 312.).contains(&x) && (y0 + 50. ..=y0 + 326.).contains(&y) {
            return Control::Popup;
        }
        if (y - self.y).abs() <= 27.0 && (self.left..=self.right).contains(&x) {
            if x < self.left + 49. {
                return Control::Play;
            }
            if x >= self.right - 48. {
                return Control::Screen;
            }
            if x >= self.right - 88. {
                return Control::Settings;
            }
            if x >= self.right - 130. {
                return Control::Volume;
            }
            if x >= self.start - 7. && x <= self.end + 7. {
                return Control::Scrub;
            }
            return Control::None;
        }
        Control::Canvas
    }
}

pub struct Player {
    pub scene: Scene,
    pub render_scale: f32,
    pub playing: bool,
    pub muted: bool,
    pub volume: f32,
    pub fullscreen: bool,
    pub audio_available: bool,
    pub panel: bool,
    pub help: bool,
    view_index: usize,
    pub hidden: bool,
    pub epoch: u32,
    layout: Layout,
    pointer: [f32; 2],
    anchor: [f32; 2],
    dragged: bool,
    drag: Control,
    over: Control,
    now: f64,
    wake: f64,
    hover_time: f64,
    tick_time: Option<f64>,
    held: u32,
    pub stick: [f32; 2],
}

impl Player {
    pub fn new(scene: Scene) -> Self {
        Self {
            scene,
            render_scale: 1.,
            playing: true,
            muted: false,
            volume: 1.,
            fullscreen: false,
            audio_available: true,
            panel: false,
            help: false,
            view_index: (1..=6)
                .find(|&i| scene.camera == crate::scene::Camera::preset(i))
                .unwrap_or(0),
            hidden: false,
            epoch: 0,
            layout: Layout::new(1280, 720, 1.),
            pointer: [-100., -100.],
            anchor: [0.; 2],
            dragged: false,
            drag: Control::None,
            over: Control::Canvas,
            now: 0.,
            wake: 0.,
            hover_time: 0.,
            tick_time: None,
            held: 0,
            stick: [0.; 2],
        }
    }
    pub fn resize(&mut self, w: u32, h: u32, dpi: f32) {
        self.layout = Layout::new(w, h, dpi);
    }
    pub fn tick(&mut self, now: f64, media: Option<f32>) {
        let delta = self
            .tick_time
            .replace(now)
            .map_or(0., |prev| (now - prev).max(0.));
        self.now = now;
        if self.moving() {
            self.manual();
            self.view_index = 0;
            let axis =
                |a: u32, b: u32| ((self.held >> a) & 1) as f32 - ((self.held >> b) & 1) as f32;
            let boost = if self.held & (1 << 6) != 0 {
                3.5
            } else if self.held & (1 << 7) != 0 {
                0.16
            } else {
                1.
            };
            let d = glam::vec3(
                axis(3, 2) + self.stick[0],
                axis(4, 5),
                axis(0, 1) + self.stick[1],
            )
            .clamp_length_max(1.);
            let dt = delta.min(0.10) as f32;
            self.scene
                .camera
                .travel(d * dt * 2.48 * boost, axis(8, 9) * dt);
            self.scene
                .camera
                .turn(axis(11, 10) * dt * 1.3, axis(13, 12) * dt);
            self.scene.lane = (self.scene.lane + axis(15, 14) * dt * 1.5).clamp(-0.54, 3.3);
        }
        if self.running() {
            self.scene
                .seek(media.unwrap_or(self.scene.time + delta as f32));
        }
    }
    pub fn moving(&self) -> bool {
        self.held & !(3 << 6) != 0 || self.stick != [0.; 2]
    }
    fn manual(&mut self) {
        if self.scene.tour {
            self.scene.camera = crate::Camera::tour(self.scene.time);
            self.scene.tour = false;
            self.view_index = 0;
        }
    }
    pub fn hold(&mut self, code: &str, on: bool) -> bool {
        let index = match code {
            "KeyW" => 0,
            "KeyS" => 1,
            "KeyA" => 2,
            "KeyD" => 3,
            "KeyE" => 4,
            "KeyQ" => 5,
            "ShiftLeft" | "ShiftRight" => 6,
            "ControlLeft" | "ControlRight" | "KeyC" => 7,
            "KeyZ" => 8,
            "KeyX" => 9,
            "KeyJ" => 10,
            "KeyL" => 11,
            "KeyI" => 12,
            "KeyK" => 13,
            "BracketLeft" => 14,
            "BracketRight" => 15,
            _ => return false,
        };
        if on {
            self.held |= 1 << index;
        } else {
            self.held &= !(1 << index);
        }
        true
    }
    pub fn stop_motion(&mut self) {
        self.held = 0;
        self.stick = [0.; 2];
    }
    pub fn running(&self) -> bool {
        self.playing && self.drag != Control::Scrub
    }
    pub fn gain(&self) -> f32 {
        if self.muted { 0. } else { self.volume }
    }
    pub fn wake(&mut self) {
        self.wake = self.now;
    }
    pub fn visible(&self) -> f32 {
        if self.hidden {
            return 0.;
        }
        if self.panel
            || self.help
            || self.scene.debug != 0
            || !self.playing
            || self.drag != Control::None
            || !matches!(self.over, Control::Canvas | Control::None)
        {
            return 1.;
        }
        ((2.8 - (self.now - self.wake)) / 0.46).clamp(0., 1.) as f32
    }
    pub fn pointing(&self) -> bool {
        self.visible() > 0.
            && !matches!(self.over, Control::Canvas | Control::None | Control::Popup)
    }
    pub fn seek(&mut self, t: f32) {
        self.scene.seek(t);
        self.epoch = self.epoch.wrapping_add(1);
        self.wake();
    }
    fn mute(&mut self) {
        self.muted = !self.muted;
        if self.volume < 0.001 {
            self.volume = 1.;
            self.muted = false;
        }
    }
    fn reset(&mut self) {
        self.scene = Scene {
            time: self.scene.time,
            ..Default::default()
        };
        self.volume = 1.;
        self.view_index = 1;
    }
    pub fn view(&mut self, i: usize) {
        self.view_index = i.clamp(1, 6);
        self.scene.view(self.view_index);
        self.wake();
    }
    pub fn key(&mut self, code: &str) -> Action {
        self.wake();
        match code {
            "Space" => self.playing = !self.playing,
            "KeyB" => self.scene.day = !self.scene.day,
            "KeyV" => self.scene.debug = (self.scene.debug + 1) % 6,
            "KeyG" => {
                if self.scene.tour {
                    self.manual();
                    self.view_index = 0;
                } else {
                    self.scene.tour = true;
                }
            }
            "KeyO" => self.scene.focus = !self.scene.focus,
            "KeyT" => self.scene.transmission = !self.scene.transmission,
            "Slash" => {
                self.help = !self.help;
                self.panel = false;
                self.hidden = false;
            }
            "KeyU" => self.scene.wet = if self.scene.wet > 0.5 { 0. } else { 1. },
            "Digit1" | "Digit2" | "Digit3" | "Digit4" | "Digit5" | "Digit6" => {
                self.view((code.as_bytes()[5] - b'0') as usize)
            }
            "ArrowLeft" => self.seek(self.scene.time - 1.),
            "ArrowRight" => self.seek(self.scene.time + 1.),
            "ArrowDown" | "ArrowUp" => {
                let sign = if code == "ArrowUp" { 1. } else { -1. };
                self.volume = (self.gain() + 0.05 * sign).clamp(0., 1.);
                self.muted = false;
            }
            "KeyR" | "Home" => {
                self.seek(0.);
                self.playing = true;
            }
            "KeyM" => self.mute(),
            "KeyP" | "Tab" => {
                self.help = false;
                self.panel = !self.panel;
                self.hidden = false;
            }
            "KeyF" | "Enter" => return Action::Fullscreen,
            "KeyH" => {
                self.hidden = !self.hidden;
                self.help = false;
                self.panel = false;
            }
            "Digit0" => self.reset(),
            "Escape" => {
                if self.help {
                    self.help = false;
                } else if self.panel {
                    self.panel = false;
                } else if self.fullscreen {
                    return Action::Fullscreen;
                } else if self.scene.debug != 0 {
                    self.scene.debug = 0;
                } else if self.scene.tour {
                    self.manual();
                } else {
                    self.hidden = false;
                }
            }
            _ => {}
        }
        Action::None
    }
    pub fn wheel(&mut self, steps: f32) {
        self.manual();
        self.view_index = 0;
        let c = &mut self.scene.camera;
        c.fov = (c.fov * (-0.085 * steps).exp()).clamp(22., 102.);
        self.wake();
    }
    pub fn pointer(&mut self, x: f32, y: f32) {
        let l = self.layout;
        let next = [x / l.scale, y / l.scale];
        if self.pointer == next {
            return;
        }
        self.wake();
        if (next[0] - self.anchor[0]).abs() + (next[1] - self.anchor[1]).abs() > 3. {
            self.dragged = true;
        }
        if self.drag == Control::Canvas && self.dragged {
            self.manual();
            self.view_index = 0;
            let c = &mut self.scene.camera;
            let sensitivity = c.fov.to_radians() / l.w.max(300.) * 1.35;
            c.turn(
                (next[0] - self.pointer[0]) * sensitivity,
                (next[1] - self.pointer[1]) * sensitivity,
            );
        }
        self.pointer = next;
        let over = l.hit(next[0], next[1], self.panel, self.help);
        if self.over != over {
            self.hover_time = self.now;
        }
        self.over = over;
        self.drag_to();
    }
    fn drag_to(&mut self) {
        let l = self.layout;
        let x = self.pointer[0];
        match self.drag {
            Control::Scrub => {
                self.seek(((x - l.start) / (l.end - l.start)).clamp(0., 0.99995) * DURATION)
            }
            Control::Slider(i) => {
                let v = ((x - l.panel - 81.) / 157.).clamp(0., 1.);
                match i {
                    0 => {
                        self.volume = v;
                        self.muted = false;
                    }
                    1 => self.scene.rain = v * 2.,
                    2 => self.scene.fog = v * 2.,
                    3 => self.scene.lights = v * 2.,
                    4 => self.scene.exposure = 0.25 + 1.5 * v,
                    _ => {}
                }
            }
            _ => {}
        }
    }
    pub fn down(&mut self) -> Action {
        self.wake();
        if self.hidden {
            self.drag = Control::Canvas;
            self.dragged = false;
            self.anchor = self.pointer;
            return Action::None;
        }
        self.anchor = self.pointer;
        self.dragged = false;
        self.drag = self
            .layout
            .hit(self.pointer[0], self.pointer[1], self.panel, self.help);
        match self.drag {
            Control::Play => self.playing = !self.playing,
            Control::Volume => self.mute(),
            Control::Settings => {
                self.help = false;
                self.panel = !self.panel;
            }
            Control::View(0) => self.view(self.view_index % 6 + 1),
            Control::View(i) => return self.key(["", "KeyB", "KeyU", "KeyV", "KeyG", "Slash"][i]),
            Control::Screen => return Action::Fullscreen,
            Control::Motion => self.scene.motion = !self.scene.motion,
            Control::Transmission => return self.key("KeyT"),
            Control::Reset => self.reset(),
            Control::Canvas if self.panel || self.help => {
                self.help = false;
                self.panel = false;
                self.drag = Control::None;
            }
            _ => self.drag_to(),
        }
        Action::None
    }
    pub fn up(&mut self) {
        if self.drag == Control::Canvas && !self.dragged {
            if self.hidden {
                self.hidden = false;
            } else {
                self.playing = !self.playing;
            }
        }
        self.drag = Control::None;
        self.wake();
    }
    pub fn cancel(&mut self) {
        self.over = Control::Canvas;
        self.drag = Control::None;
        self.pointer = [-100., -100.];
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct Item {
    rect: [f32; 4],
    rgba: [f32; 4],
    params: [f32; 4],
}

const TEXT: [f32; 4] = [0.96, 0.967, 0.97, 1.0];
const LIGHT: [f32; 4] = [0.75, 0.774, 0.79, 1.0];
const AMBER: [f32; 4] = [0.965, 0.787, 0.489, 1.0];
const SUBTLE: [f32; 4] = [0.9, 0.94, 1.0, 0.22];
const GLASS: [f32; 4] = [0.048, 0.059, 0.072, 0.925];

struct Brush {
    items: Vec<Item>,
    alpha: f32,
    scale: f32,
}
impl Brush {
    fn push(&mut self, mut rect: [f32; 4], mut color: [f32; 4], radius: f32, id: f32) {
        for a in &mut rect {
            *a *= self.scale;
        }
        color[3] *= self.alpha;
        self.items.push(Item {
            rect,
            rgba: color,
            params: [radius * self.scale, id, 0., 0.],
        });
    }
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: [f32; 4]) {
        self.push([x, y, w, h], c, r, -1.);
    }
    fn sheet(&mut self, x: f32, y: f32, id: u32, c: [f32; 4]) {
        self.push([x - 48., y - 16., 96., 32.], c, 0., id as f32);
    }
    fn number(&mut self, x: f32, y: f32, s: &str, c: [f32; 4]) {
        let x0 = x - (s.len() - 1) as f32 * 3.55;
        for (i, d) in s.bytes().enumerate() {
            let n = match d {
                b':' => 10,
                b'%' => 11,
                _ => (d - b'0') as u32,
            };
            self.sheet(x0 + i as f32 * 7.1, y, n, c);
        }
    }
    fn glass(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32) {
        self.rect(x - 2., y + 3., w + 4., h + 2., r + 3., [0., 0., 0., 0.14]);
        self.rect(
            x - 1.,
            y - 1.,
            w + 2.,
            h + 2.,
            r + 1.,
            [0.72, 0.78, 0.85, 0.18],
        );
        self.rect(x, y, w, h, r, GLASS);
    }
    fn track(&mut self, x: f32, y: f32, w: f32, q: f32, over: bool) {
        let r = if over { 5.8 } else { 4.1 };
        self.rect(x, y - 1.5, w, 3., 1.5, SUBTLE);
        if q > 0.0 {
            self.rect(x, y - 1.5, w * q, 3., 1.5, AMBER);
        }
        self.rect(x + w * q - r, y - r, 2. * r, 2. * r, r, TEXT);
    }
}

impl Player {
    pub(crate) fn controls(&self) -> Vec<Item> {
        let alpha = self.visible();
        if alpha < 0.001 {
            return Vec::new();
        }
        let l = self.layout;
        let (x, r, y) = (l.left, l.right, l.y);
        let mut b = Brush {
            items: Vec::with_capacity(90),
            alpha,
            scale: l.scale,
        };
        b.glass(x, y - 26., r - x, 52., 26.);
        let on = |c| self.over == c || self.drag == c;
        let (bx, by, bw) = l.bar();
        if !self.panel || l.h > 562. {
            b.glass(bx, by, 6. * bw, 42., 14.);
            let mode = self.scene.debug;
            let labels = [
                if self.view_index == 0 || self.scene.tour {
                    48
                } else {
                    41 + self.view_index as u32
                },
                if self.scene.day { 50 } else { 49 },
                if self.scene.wet > 0.5 { 51 } else { 52 },
                53 + mode,
                if self.scene.tour { 60 } else { 59 },
                61,
            ];
            for (i, id) in labels.into_iter().enumerate() {
                let x = bx + i as f32 * bw;
                let hover = on(Control::View(i));
                if hover {
                    b.rect(x + 3., by + 4., bw - 6., 34., 10., [1., 1., 1., 0.1]);
                }
                let selected = i == 0
                    || i == 3 && mode != 0
                    || i == 4 && self.scene.tour
                    || i == 5 && self.help;
                if i > 0 {
                    b.rect(x, by + 14., 1., 14., 0., [1., 1., 1., 0.15]);
                }
                b.sheet(
                    x + bw * 0.5,
                    by + 21.,
                    id,
                    if selected {
                        AMBER
                    } else if hover {
                        TEXT
                    } else {
                        LIGHT
                    },
                );
            }
        }
        if self.help {
            let top = by + 51.;
            b.glass(bx, top, 312., 276., 16.);
            for (row, (a, bid)) in [
                (63, 78),
                (64, 79),
                (92, 80),
                (66, 81),
                (67, 82),
                (68, 83),
                (69, 84),
                (70, 85),
                (71, 86),
                (72, 87),
                (73, 88),
                (74, 89),
                (75, 90),
                (76, 91),
                (93, 94),
                (62, 77),
            ]
            .into_iter()
            .enumerate()
            {
                let x = bx + 35. + (row / 8) as f32 * 153.;
                let y = top + 23. + (row % 8) as f32 * 33.;
                b.sheet(x + 8., y, a, LIGHT);
                b.sheet(x + 81., y, bid, AMBER);
            }
        }
        let mut tip = None;
        let sound = self.audio_available && self.gain() > 0.;
        for (control, cx, id, label) in [
            (
                Control::Play,
                x + 28.,
                if self.playing { 15 } else { 14 },
                if self.playing { 32 } else { 33 },
            ),
            (
                Control::Volume,
                r - 108.,
                if sound { 16 } else { 17 },
                if !self.audio_available {
                    39
                } else if sound {
                    34
                } else {
                    35
                },
            ),
            (Control::Settings, r - 68., 18, 36),
            (
                Control::Screen,
                r - 28.,
                if self.fullscreen { 20 } else { 19 },
                if self.fullscreen { 38 } else { 37 },
            ),
        ] {
            if on(control) {
                b.rect(cx - 17., y - 17., 34., 34., 17., [1., 1., 1., 0.11]);
                if !self.panel && !self.help && self.now - self.hover_time > 0.4 {
                    tip = Some((cx, label));
                }
            }
            b.sheet(
                cx,
                y,
                id,
                if control == Control::Settings && self.panel {
                    AMBER
                } else {
                    TEXT
                },
            );
        }
        if !l.compact {
            b.number(
                x + 76.,
                y,
                &format!("00:{:02}", self.scene.time as u32),
                TEXT,
            );
            b.number(r - 161., y, "00:20", LIGHT);
        }
        b.track(
            l.start,
            y,
            l.end - l.start,
            self.scene.time / DURATION,
            on(Control::Scrub),
        );
        if let Some((cx, n)) = tip {
            let w = if n == 39 {
                106.
            } else if n == 35 || n == 38 {
                82.
            } else {
                58.
            };
            let px = cx.clamp(w * 0.5 + 4., l.w - 4. - w * 0.5);
            b.glass(px - w * 0.5, y - 70., w, 32., 10.);
            b.sheet(px, y - 54., n, TEXT);
        } else if on(Control::Scrub) && !self.panel {
            let px = self.pointer[0].clamp(l.start, l.end);
            let time = (px - l.start) / (l.end - l.start) * DURATION;
            b.glass(px - 30., y - 70., 60., 32., 10.);
            b.number(px, y - 54., &format!("00:{:02}", time as usize), TEXT);
        }
        if self.panel {
            let (x, y) = (l.panel, l.top);
            b.glass(x, y, 312., 312., 20.);
            b.sheet(x + 61., y + 28., 24, TEXT);
            b.sheet(
                x + 235.,
                y + 28.,
                31,
                if on(Control::Reset) { AMBER } else { LIGHT },
            );
            b.sheet(x + 284., y + 28., 21, LIGHT);
            b.rect(x + 22., y + 54., 268., 1., 0.5, [1., 1., 1., 0.104]);
            let scene = self.scene;
            for (i, value) in [
                self.gain(),
                scene.rain,
                scene.fog,
                scene.lights,
                scene.exposure,
            ]
            .into_iter()
            .enumerate()
            {
                let row = y + 79.5 + 39.2 * i as f32;
                let q = match i {
                    0 => value,
                    4 => (value - 0.25) / 1.5,
                    _ => value * 0.5,
                };
                b.sheet(x + 37., row, 25 + i as u32, TEXT);
                b.track(x + 81., row, 157., q.clamp(0., 1.), on(Control::Slider(i)));
                b.number(
                    x + 274.,
                    row,
                    &format!("{}%", (value * 100.).round() as usize),
                    LIGHT,
                );
            }
            b.rect(x + 22., y + 259., 268., 1., 0.5, [1., 1., 1., 0.104]);
            for (offset, label, active) in [(0., 62, scene.transmission), (150., 30, scene.motion)]
            {
                let left = x + offset;
                b.sheet(left + 52., y + 284., label, TEXT);
                b.rect(
                    left + 103.,
                    y + 274.,
                    36.,
                    20.,
                    10.,
                    if active { AMBER } else { SUBTLE },
                );
                let thumb = if active { 122. } else { 106. };
                b.rect(
                    left + thumb,
                    y + 277.,
                    14.,
                    14.,
                    7.,
                    if active { GLASS } else { TEXT },
                );
            }
        }
        b.items
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scrub_does_not_trigger_play() {
        let mut p = Player::new(Scene::default());
        p.tick(0.0, None);
        let l = p.layout;
        p.pointer((l.start + l.end) * 0.5, l.y);
        p.down();
        p.tick(1.0, Some(0.1));
        assert_eq!(p.scene.time, 10.);
        assert!(!p.running());
        p.up();
        assert!(p.running());
        p.key("Space");
        p.tick(2., Some(12.));
        assert_eq!(p.scene.time, 10.);
        p.key("KeyR");
        assert_eq!(p.scene.time, 0.);
    }

    #[test]
    fn control_visibility_and_panel() {
        let mut p = Player::new(Scene::default());
        p.tick(3., None);
        assert_eq!(p.visible(), 0.);
        p.key("KeyP");
        assert!(p.controls().len() > 45);
        p.key("Escape");
        assert!(!p.panel);
        p.key("KeyM");
        assert_eq!(p.gain(), 0.);
        p.key("KeyM");
        assert_eq!(p.gain(), 1.);
    }

    #[test]
    fn compare_transmission_on_the_same_frame() {
        let mut p = Player::new(Scene::default());
        p.key("Space");
        p.key("Digit2");
        p.seek(4.13);
        let camera = p.scene.camera_at();
        let audio = p.scene.spatial();
        let old = p.scene.frame(1920, 1080, false, 16);
        assert_eq!(old.params.w, 1.);
        p.key("KeyT");
        let new = p.scene.frame(1920, 1080, false, 16);
        assert_eq!(new.params.w, 0.);
        assert_eq!(old.weather, new.weather);
        assert_eq!(old.eye, new.eye);
        p.key("KeyP");
        p.pointer(p.layout.panel + 120., p.layout.top + 284.);
        p.down();
        p.up();
        assert!(p.scene.transmission);
        assert!(!p.running());
        assert_eq!(p.scene.time, 4.13);
        assert_eq!(p.scene.camera_at(), camera);
        assert_eq!(p.scene.spatial(), audio);
        p.key("KeyT");
        p.key("Digit0");
        assert!(p.scene.transmission);
    }

    #[test]
    fn manual_control_during_pause() {
        let mut p = Player::new(Scene {
            time: 4.6,
            motion: false,
            ..Default::default()
        });
        p.tick(0., None);
        p.key("Space");
        p.key("KeyG");
        let initial = p.scene.camera_at();
        p.hold("KeyW", true);
        p.tick(0.1, None);
        assert!(!p.scene.tour);
        assert_eq!(p.scene.time, 4.6);
        assert!(
            p.scene
                .camera
                .eye
                .abs_diff_eq(initial.eye + initial.axes().2 * 0.248, 1.0e-5)
        );
        p.stop_motion();
        let old = p.scene.camera;
        p.tick(0.3, None);
        assert_eq!(p.scene.camera, old);
    }

    #[test]
    fn small_screens_ignore_hidden_controls() {
        let mut player = Player::new(Scene::default());
        player.resize(844, 390, 1.);
        let l = player.layout;
        let (x, y, bw) = l.bar();
        assert_eq!(l.hit(x + bw * 0.5, y + 20., false, false), Control::View(0));
        assert_eq!(l.hit(x + bw * 0.5, y + 20., true, false), Control::Canvas);
    }
}
