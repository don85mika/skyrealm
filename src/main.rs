//! Skyrealm — каркас open-world движка на Bevy.
//! Этап 4: отряд из трёх героев с переключением, бой (комбо, уклонение, навык, ульта), враги.

mod camera;
mod combat;
mod debug;
mod player;
mod render;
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
            debug::DebugPlugin,
        ))
        .run();
}
