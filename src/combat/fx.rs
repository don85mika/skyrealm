//! Временные визуальные эффекты-заглушки: расширяющаяся полупрозрачная сфера цвета стихии.
//! Полноценные слои VFX (частицы, оверлеи, пост-эффекты) — этап 5.

use bevy::prelude::*;

pub struct FxPlugin;

impl Plugin for FxPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, update_fx);
    }
}

#[derive(Component)]
pub struct Fx {
    t: f32,
    life: f32,
    radius: f32,
    material: Handle<StandardMaterial>,
}

pub fn spawn_burst_fx(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    mats: &mut Assets<StandardMaterial>,
    at: Vec3,
    radius: f32,
    color: Color,
    life: f32,
) {
    let material = mats.add(StandardMaterial {
        base_color: color.with_alpha(0.5),
        emissive: color.to_linear() * 2.0,
        unlit: true,
        alpha_mode: AlphaMode::Add,
        ..default()
    });
    commands.spawn((
        Fx { t: 0.0, life, radius, material: material.clone() },
        Mesh3d(meshes.add(Sphere::new(1.0).mesh().ico(3).unwrap())),
        MeshMaterial3d(material),
        Transform::from_translation(at).with_scale(Vec3::splat(0.1)),
    ));
}

fn update_fx(
    mut commands: Commands,
    time: Res<Time>,
    mut q: Query<(Entity, &mut Fx, &mut Transform)>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    for (e, mut fx, mut tf) in &mut q {
        fx.t += time.delta_secs();
        let k = (fx.t / fx.life).min(1.0);
        // Быстрое расширение, затем угасание.
        let grow = 1.0 - (1.0 - k).powi(3);
        tf.scale = Vec3::new(fx.radius * grow, fx.radius * grow * 0.35, fx.radius * grow);
        if let Some(mut m) = mats.get_mut(&fx.material) {
            m.base_color.set_alpha(0.5 * (1.0 - k));
        }
        if k >= 1.0 {
            commands.entity(e).despawn();
        }
    }
}
