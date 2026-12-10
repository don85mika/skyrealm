//! Камера от третьего лица: вращение мышью, зум колесом, плавное следование за персонажем.
//! ПКМ (или клик в окно) захватывает курсор, Esc отпускает.

use crate::player::{MoveMode, Player};
use crate::world::terrain;
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};

pub struct CameraPlugin;

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_camera)
            .add_systems(Update, (grab_cursor, orbit_input).chain())
            // Камера ставится строго после того, как персонаж сдвинулся в этом кадре,
            // и до расчёта итоговых трансформов. Иначе в одних кадрах камера видит старую
            // позицию персонажа, в других — новую, и персонаж дрожит и «двоится».
            .add_systems(
                PostUpdate,
                follow_player.before(bevy::transform::TransformSystems::Propagate),
            );
    }
}

#[derive(Component)]
pub struct OrbitCamera {
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
}

fn spawn_camera(mut commands: Commands) {
    commands.spawn((
        Camera3d::default(),
        Projection::Perspective(PerspectiveProjection { far: 6000.0, ..default() }),
        // HDR + bloom: яркие эффекты (огонь, кристаллы, ауры) светятся.
        bevy::camera::Hdr,
        bevy::core_pipeline::tonemapping::Tonemapping::TonyMcMapface,
        bevy::post_process::bloom::Bloom { intensity: 0.12, ..bevy::post_process::bloom::Bloom::NATURAL },
        Transform::from_xyz(0.0, 50.0, 10.0),
        DistanceFog {
            color: Color::srgb(0.70, 0.82, 0.95),
            falloff: FogFalloff::Linear { start: 400.0, end: 2200.0 },
            ..default()
        },
        OrbitCamera { yaw: 0.0, pitch: -0.3, distance: 8.0 },
    ));
}

fn grab_cursor(
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    mut cursor: Query<&mut CursorOptions, With<PrimaryWindow>>,
) {
    let Ok(mut c) = cursor.single_mut() else { return };
    if mouse.just_pressed(MouseButton::Left) || mouse.just_pressed(MouseButton::Right) {
        c.grab_mode = CursorGrabMode::Locked;
        c.visible = false;
    }
    if keys.just_pressed(KeyCode::Escape) {
        c.grab_mode = CursorGrabMode::None;
        c.visible = true;
    }
}

fn orbit_input(
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    cursor: Query<&CursorOptions, With<PrimaryWindow>>,
    mut cam: Query<&mut OrbitCamera>,
) {
    let Ok(mut o) = cam.single_mut() else { return };
    let grabbed = cursor.single().map(|c| c.grab_mode != CursorGrabMode::None).unwrap_or(false);
    if grabbed {
        o.yaw -= motion.delta.x * 0.003;
        o.pitch = (o.pitch - motion.delta.y * 0.003).clamp(-1.4, 0.6);
    }
    o.distance = (o.distance - scroll.delta.y * 0.8).clamp(3.0, 25.0);
}

fn follow_player(
    time: Res<Time>,
    player: Query<(&Transform, &Player), Without<OrbitCamera>>,
    mut cam: Query<(&mut Transform, &OrbitCamera)>,
    mut extra: Local<f32>,
    mut smooth_y: Local<Option<f32>>,
) {
    let Ok((p, pl)) = player.single() else { return };
    let Ok((mut tf, o)) = cam.single_mut() else { return };
    // В полёте камера плавно отъезжает, чтобы было видно больше мира.
    let target_extra = if pl.mode == MoveMode::Fly { 6.0 } else { 0.0 };
    *extra += (target_extra - *extra) * (2.0 * time.delta_secs()).min(1.0);
    // По горизонтали камера жёстко привязана к персонажу (без отставания и дрожи),
    // по вертикали слегка сглажена, чтобы не трясло на неровностях земли.
    let dt = time.delta_secs();
    let y = smooth_y.get_or_insert(p.translation.y);
    *y += (p.translation.y - *y) * (12.0 * dt).min(1.0);
    let focus = Vec3::new(p.translation.x, *y, p.translation.z) + Vec3::Y * 1.2;
    let rot = Quat::from_euler(EulerRot::YXZ, o.yaw, o.pitch, 0.0);
    let mut desired = focus + rot * Vec3::new(0.0, 0.0, o.distance + *extra);
    // Не опускаем камеру ни под землю, ни под воду.
    let floor = (terrain::height(desired.x, desired.z) + 0.5).max(terrain::SEA_LEVEL + 0.4);
    desired.y = desired.y.max(floor);
    tf.translation = desired;
    tf.look_at(focus, Vec3::Y);
}
