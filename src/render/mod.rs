//! Стилизация рендера: аниме-шейдер и контуры.

pub mod toon;

use bevy::prelude::*;

pub struct RenderStylePlugin;

impl Plugin for RenderStylePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<toon::ToonMaterial>::default());
    }
}
