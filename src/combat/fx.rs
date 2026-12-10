//! Объёмные эффекты навыков: расширяющаяся сфера стихии, каменные шипы,
//! кристаллы и светящиеся трещины в земле (стихия земли).

use bevy::prelude::*;

pub struct FxPlugin;

impl Plugin for FxPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (update_fx, update_spikes, update_cracks));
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

/// Каменный шип или кристалл: вырастает из земли, стоит, уходит обратно.
#[derive(Component)]
struct Spike {
    t: f32,
    height: f32,
    base_y: f32,
}

const SPIKE_LIFE: f32 = 1.3;

/// Шипы в круге радиуса `radius`. `crystal` — золотые светящиеся кристаллы вместо камня.
pub fn spawn_earth_spikes(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    mats: &mut Assets<StandardMaterial>,
    center: Vec3,
    radius: f32,
    count: usize,
    crystal: bool,
) {
    let material = mats.add(if crystal {
        StandardMaterial {
            base_color: Color::srgb(1.0, 0.78, 0.3),
            emissive: LinearRgba::rgb(2.5, 1.4, 0.3),
            perceptual_roughness: 0.2,
            ..default()
        }
    } else {
        StandardMaterial { base_color: Color::srgb(0.5, 0.42, 0.33), perceptual_roughness: 0.95, ..default() }
    });
    let mesh = meshes.add(if crystal { Cone::new(0.35, 1.0).mesh().resolution(4).build() } else { Cone::new(0.45, 1.0).mesh().resolution(5).build() });
    for i in 0..count {
        // Золотое сечение — равномерный «случайный» разброс без генератора случайных чисел.
        let a = i as f32 * 2.399_963;
        let r = if crystal { radius * (0.85 + 0.15 * (i % 2) as f32) } else { radius * ((i as f32 + 0.5) / count as f32).sqrt() };
        let x = center.x + a.cos() * r;
        let z = center.z + a.sin() * r;
        let ground = crate::world::terrain::height(x, z);
        let height = if crystal { 2.2 + (i % 3) as f32 * 0.5 } else { 1.2 + (i % 3) as f32 * 0.4 };
        let tilt = Quat::from_rotation_z(((i * 7 % 5) as f32 - 2.0) * 0.12) * Quat::from_rotation_x(((i * 3 % 5) as f32 - 2.0) * 0.12);
        commands.spawn((
            Spike { t: -(i as f32) * 0.015, height, base_y: ground },
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            Transform::from_xyz(x, ground - height, z).with_rotation(tilt).with_scale(Vec3::new(1.0, height, 1.0)),
        ));
    }
}

fn update_spikes(mut commands: Commands, time: Res<Time>, mut q: Query<(Entity, &mut Spike, &mut Transform)>) {
    for (e, mut s, mut tf) in &mut q {
        s.t += time.delta_secs();
        if s.t < 0.0 {
            continue;
        }
        // 0.15 с — резкий выход, затем стоит, последние 0.3 с — уходит под землю.
        let up = (s.t / 0.15).min(1.0);
        let down = ((SPIKE_LIFE - s.t) / 0.3).clamp(0.0, 1.0);
        let k = up.min(down);
        // k = 1 — шип целиком над землёй, k = 0 — целиком под ней.
        tf.translation.y = s.base_y + s.height * (k - 0.5);
        if s.t >= SPIKE_LIFE {
            commands.entity(e).despawn();
        }
    }
}

/// Светящаяся трещина в земле, расходящаяся от центра.
#[derive(Component)]
struct Crack {
    t: f32,
    material: Handle<StandardMaterial>,
}

const CRACK_LIFE: f32 = 1.6;

pub fn spawn_ground_cracks(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    mats: &mut Assets<StandardMaterial>,
    center: Vec3,
    radius: f32,
    count: usize,
) {
    let mesh = meshes.add(Cuboid::new(0.12, 0.04, 1.0));
    for i in 0..count {
        let a = i as f32 / count as f32 * std::f32::consts::TAU + (i % 2) as f32 * 0.2;
        let dir = Vec3::new(a.cos(), 0.0, a.sin());
        // Трещина из двух отрезков с изломом посередине.
        let knee = center + dir * radius * 0.55;
        let bent = Quat::from_rotation_y(if i % 2 == 0 { 0.3 } else { -0.3 }) * dir;
        for (p0, p1) in [(center + dir * 0.6, knee), (knee, knee + bent * radius * 0.45)] {
            let mid = (p0 + p1) / 2.0;
            let len = p0.distance(p1);
            let material = mats.add(StandardMaterial {
                base_color: Color::srgb(1.0, 0.75, 0.25),
                emissive: LinearRgba::rgb(5.0, 2.6, 0.5),
                unlit: true,
                ..default()
            });
            let y = crate::world::terrain::height(mid.x, mid.z) + 0.03;
            commands.spawn((
                Crack { t: 0.0, material: material.clone() },
                Mesh3d(mesh.clone()),
                MeshMaterial3d(material),
                Transform::from_xyz(mid.x, y, mid.z)
                    .looking_to((p1 - p0).with_y(0.0).normalize_or(Vec3::X), Vec3::Y)
                    .with_scale(Vec3::new(1.0, 1.0, len.max(0.1))),
                bevy::light::NotShadowCaster,
            ));
        }
    }
}

fn update_cracks(
    mut commands: Commands,
    time: Res<Time>,
    mut q: Query<(Entity, &mut Crack)>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    for (e, mut c) in &mut q {
        c.t += time.delta_secs();
        let k = 1.0 - (c.t / CRACK_LIFE).min(1.0);
        if let Some(mut m) = mats.get_mut(&c.material) {
            m.emissive = LinearRgba::rgb(5.0 * k, 2.6 * k, 0.5 * k);
        }
        if c.t >= CRACK_LIFE {
            commands.entity(e).despawn();
        }
    }
}
