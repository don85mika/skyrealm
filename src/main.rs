//! Skyrealm — каркас open-world движка на Bevy.
//! Этап 2: остров 2×2 км со стримингом ячеек и LOD, море, аниме-шейдер, контур персонажа.

mod camera;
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
            debug::DebugPlugin,
        ))
        .run();
}
