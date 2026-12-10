//! Персонаж: капсула с кинематическим контроллером (бег, прыжок, гравитация).
//! Пока земля определяется по функции высоты ландшафта; на этапе 3 — через физику Avian.

use crate::camera::OrbitCamera;
use crate::render::toon::{ToonMaterial, toon_material};
use crate::world::terrain;
use bevy::prelude::*;

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_player)
            .add_systems(Update, move_player);
    }
}

#[derive(Component, Default)]
pub struct Player {
    pub velocity: Vec3,
    pub grounded: bool,
}

const WALK_SPEED: f32 = 6.0;
const RUN_SPEED: f32 = 11.0;
const JUMP_SPEED: f32 = 9.0;
const GRAVITY: f32 = 25.0;
/// Половина высоты капсулы: расстояние от центра до ступней.
const HALF_HEIGHT: f32 = 0.9;

fn spawn_player(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut toon: ResMut<Assets<ToonMaterial>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // Контур «вывернутой оболочкой»: чуть увеличенная копия меша, у которой видны только задние грани.
    let outline = materials.add(StandardMaterial {
        base_color: Color::srgb(0.12, 0.08, 0.10),
        unlit: true,
        cull_mode: Some(bevy::render::render_resource::Face::Front),
        ..default()
    });
    let start = Vec3::new(0.0, terrain::height(0.0, 0.0) + 5.0, 0.0);
    commands
        .spawn((
            Player::default(),
            Transform::from_translation(start),
            Visibility::default(),
        ))
        .with_children(|p| {
            p.spawn((
                Mesh3d(meshes.add(Capsule3d::new(0.4, 1.0))),
                MeshMaterial3d(toon.add(toon_material(Color::srgb(0.95, 0.55, 0.25), 0.6))),
            ));
            p.spawn((
                Mesh3d(meshes.add(Capsule3d::new(0.44, 1.0))),
                MeshMaterial3d(outline.clone()),
            ));
            // «Нос», чтобы было видно, куда смотрит персонаж.
            p.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.2, 0.2, 0.4))),
                MeshMaterial3d(toon.add(toon_material(Color::srgb(0.2, 0.2, 0.25), 0.6))),
                Transform::from_xyz(0.0, 0.4, -0.45),
            ));
        });
}

fn move_player(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    camera: Query<&OrbitCamera>,
    mut player: Query<(&mut Transform, &mut Player)>,
) {
    let Ok(orbit) = camera.single() else { return };
    let Ok((mut tf, mut pl)) = player.single_mut() else { return };
    let dt = time.delta_secs();

    // Направление ввода относительно камеры (по горизонтали).
    let mut input = Vec2::ZERO;
    if keys.pressed(KeyCode::KeyW) { input.y += 1.0; }
    if keys.pressed(KeyCode::KeyS) { input.y -= 1.0; }
    if keys.pressed(KeyCode::KeyD) { input.x += 1.0; }
    if keys.pressed(KeyCode::KeyA) { input.x -= 1.0; }
    let forward = Vec3::new(-orbit.yaw.sin(), 0.0, -orbit.yaw.cos());
    let right = Vec3::new(orbit.yaw.cos(), 0.0, -orbit.yaw.sin());
    let dir = (forward * input.y + right * input.x).normalize_or_zero();

    let speed = if keys.pressed(KeyCode::ShiftLeft) { RUN_SPEED } else { WALK_SPEED };
    pl.velocity.x = dir.x * speed;
    pl.velocity.z = dir.z * speed;

    if pl.grounded && keys.just_pressed(KeyCode::Space) {
        pl.velocity.y = JUMP_SPEED;
        pl.grounded = false;
    }
    pl.velocity.y -= GRAVITY * dt;

    let v = pl.velocity;
    tf.translation += v * dt;

    // Приземление на ландшафт.
    let ground = terrain::height(tf.translation.x, tf.translation.z) + HALF_HEIGHT;
    if tf.translation.y <= ground {
        tf.translation.y = ground;
        pl.velocity.y = 0.0;
        pl.grounded = true;
    } else if tf.translation.y > ground + 0.1 {
        pl.grounded = false;
    }

    // Поворот лицом к направлению движения.
    if dir != Vec3::ZERO {
        let target = Transform::IDENTITY.looking_to(dir, Vec3::Y).rotation;
        tf.rotation = tf.rotation.slerp(target, (12.0 * dt).min(1.0));
    }
}
