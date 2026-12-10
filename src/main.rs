//! Skyrealm — каркас open-world движка на Bevy.
//! Этап 5: стихии и реакции, частицы и свечение, горящая трава, ледяные мосты, герой земли.

mod camera;
mod combat;
mod debug;
mod elements;
mod player;
mod render;
mod vfx;
mod world;

use bevy::prelude::*;

fn main() {
    App::new()
        .insert_resource(ClearColor(Color::srgb(0.55, 0.75, 0.95)))
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Skyrealm — прототип".into(),
                resolution: (1600, 900).into(),
                ..default()
            }),
            ..default()
        }))
        .add_plugins((
            render::RenderStylePlugin,
            world::WorldPlugin,
            player::PlayerPlugin,
            camera::CameraPlugin,
            combat::CombatPlugin,
            elements::ElementsPlugin,
            vfx::VfxPlugin,
            debug::DebugPlugin,
        ))
        .run();
}
