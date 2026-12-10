//! Аниме-шейдер (cel-shading) как расширение стандартного материала Bevy.
//!
//! Освещение считается стандартным PBR (тени, туман, окружение работают как обычно),
//! а затем яркость квантуется в несколько полос с мягкой границей и добавляется
//! светлый ободок по силуэту (rim light). Код шейдера: `assets/shaders/toon.wesl`.

use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;

pub type ToonMaterial = ExtendedMaterial<StandardMaterial, ToonExtension>;

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub struct ToonExtension {
    /// x — число полос освещения, y — мягкость границы, z — сила ободка, w — уровень тени.
    #[uniform(100)]
    pub params: Vec4,
    /// Оверлей A — аура стихии: rgb — цвет свечения, w — сила (0 — выключен).
    #[uniform(100)]
    pub overlay_a: Vec4,
    /// Оверлей B — состояние (лёд, грязь): rgb — цвет корки, w — сила.
    #[uniform(100)]
    pub overlay_b: Vec4,
}

impl Default for ToonExtension {
    fn default() -> Self {
        Self { params: Vec4::new(3.0, 0.08, 0.35, 0.55), overlay_a: Vec4::ZERO, overlay_b: Vec4::ZERO }
    }
}

impl MaterialExtension for ToonExtension {
    fn fragment_shader() -> ShaderRef {
        "shaders/toon.wesl".into()
    }
}

/// Аниме-материал с базовым цветом (умножается на цвет вершин, если они есть).
pub fn toon_material(color: Color, roughness: f32) -> ToonMaterial {
    ExtendedMaterial {
        base: StandardMaterial {
            base_color: color,
            perceptual_roughness: roughness,
            reflectance: 0.2,
            ..default()
        },
        extension: ToonExtension::default(),
    }
}
