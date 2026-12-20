//! Shared rendering, simulation and interaction for Rainy Night.
mod assets;
mod player;
mod scene;
mod world;
pub use player::{Action, Player};
mod display;
pub mod render;
pub use display::Display;
#[cfg(target_arch = "wasm32")]
mod web;
pub use render::{Gpu, Quality, Renderer};
pub use scene::{CHANNELS, Camera, DURATION, SOUND, Scene, TRAFFIC, VIEWS};
#[cfg(feature = "authoring")]
pub use world::write_layout;
