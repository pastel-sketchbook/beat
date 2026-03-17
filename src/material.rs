//! GPU types for the mandala shader.
//!
//! Defines the uniform struct matching the WGSL layout, the `Material2d`
//! implementation, and the per-layer preset table.

use bevy::asset::uuid_handle;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::{Shader, ShaderRef};
use bevy::sprite_render::{AlphaMode2d, Material2d};

use crate::*;

/// Shader handle registered via `load_internal_asset!` so the binary is
/// self-contained and does not depend on an external `assets/` directory.
pub const SHADER_HANDLE: Handle<Shader> = uuid_handle!("a1b2c3d4-e5f6-7890-abcd-ef1234567890");

/// Number of transparent layers stacked on screen.
pub const NUM_LAYERS: usize = 8;

/// (base Julia c, hue_offset, alpha, rotation_speed_multiplier, zoom_offset)
pub const LAYER_PRESETS: [(Vec2, f32, f32, f32, f32); NUM_LAYERS] = [
    (Vec2::new(-0.400, 0.600), 0.000, 0.55, 1.00, 0.00), // hero
    (Vec2::new(0.285, 0.010), 0.125, 0.25, -0.70, 0.15),
    (Vec2::new(-0.800, 0.156), 0.250, 0.45, 0.50, -0.10), // hero
    (Vec2::new(-0.702, -0.384), 0.375, 0.20, -0.40, 0.20),
    (Vec2::new(0.355, 0.355), 0.500, 0.20, 0.30, -0.15),
    (Vec2::new(-0.100, 0.651), 0.625, 0.30, -0.25, 0.12),
    (Vec2::new(-0.750, 0.110), 0.750, 0.15, 0.20, -0.20),
    (Vec2::new(0.000, -0.800), 0.875, 0.15, -0.15, 0.08),
];

// --- GPU uniform (matches WGSL struct) ---------------------------------------

#[derive(Clone, Copy, ShaderType)]
pub struct MandalaParams {
    pub c: Vec2,
    pub folds: f32,
    pub time: f32,
    pub hue_offset: f32,
    pub alpha: f32,
    pub zoom: f32,
    pub rotation: f32,
    pub layer_depth: f32,
    pub beat_intensity: f32,
    pub trefoil: f32,
    pub _pad3: f32,
}

// --- Material2d implementation -----------------------------------------------

#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct MandalaMaterial {
    #[uniform(0)]
    pub params: MandalaParams,
}

impl Material2d for MandalaMaterial {
    fn fragment_shader() -> ShaderRef {
        SHADER_HANDLE.into()
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }
}
