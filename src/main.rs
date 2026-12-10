//! Skyrealm — каркас open-world движка на Bevy.
//! Этап 1: окно, свет, небо, процедурный ландшафт, персонаж-капсула, камера от третьего лица, FPS.

mod camera;
mod debug;
mod player;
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
            world::WorldPlugin,
            player::PlayerPlugin,
            camera::CameraPlugin,
            debug::DebugPlugin,
        ))
        .run();
}
