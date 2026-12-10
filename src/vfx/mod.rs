//! Частицы: искры, капли, вихри, пыль, пар, иней.
//!
//! Простая система на процессоре: каждая частица — маленькая светящаяся сфера,
//! которая летит, тормозит, падает и уменьшается до нуля. Яркие (аддитивные)
//! частицы дают свечение через bloom камеры. Общий лимит — `MAX_PARTICLES`,
//! чтобы MacBook Air держал 60 fps даже в большой драке.

use bevy::prelude::*;
use std::collections::HashMap;

pub struct VfxPlugin;

impl Plugin for VfxPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<SpawnParticles>()
            .init_resource::<Rng>()
            .add_systems(Startup, setup_particle_assets)
            .add_systems(Update, (spawn_particles, update_particles).chain());
    }
}

pub const MAX_PARTICLES: usize = 2500;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ParticleKind {
    Ember,
    Drop,
    Wisp,
    Dust,
    Steam,
    Frost,
    /// Золотые осколки кристаллов (стихия земли).
    Crystal,
    /// Чёрные вороньи перья (форма ворона Морриган).
    Feather,
    /// Фиолетово-бирюзовые искры «Ядовитого сквозняка».
    Venom,
    /// Зелёные листья (падающее дерево).
    Leaf,
    /// Щепки (ящики, бочки, стволы).
    Splinter,
}

struct KindDef {
    color: LinearRgba,
    additive: bool,
    size: f32,
    life: f32,
    speed: f32,
    gravity: f32,
    drag: f32,
    rise: f32,
}

impl ParticleKind {
    fn def(self) -> KindDef {
        match self {
            ParticleKind::Ember => KindDef { color: LinearRgba::rgb(8.0, 2.2, 0.3), additive: true, size: 0.09, life: 0.9, speed: 3.0, gravity: -2.0, drag: 2.0, rise: 2.5 },
            ParticleKind::Drop => KindDef { color: LinearRgba::rgb(0.6, 1.6, 5.0), additive: true, size: 0.07, life: 0.7, speed: 4.0, gravity: 12.0, drag: 0.5, rise: 2.0 },
            ParticleKind::Wisp => KindDef { color: LinearRgba::rgb(1.2, 5.0, 3.0), additive: true, size: 0.06, life: 0.8, speed: 4.5, gravity: 0.0, drag: 1.5, rise: 0.5 },
            ParticleKind::Dust => KindDef { color: LinearRgba::rgb(0.55, 0.40, 0.22), additive: false, size: 0.18, life: 1.2, speed: 3.0, gravity: 1.0, drag: 1.8, rise: 1.0 },
            ParticleKind::Steam => KindDef { color: LinearRgba::rgb(0.95, 0.95, 1.0), additive: false, size: 0.35, life: 1.6, speed: 1.5, gravity: -1.5, drag: 1.5, rise: 1.5 },
            ParticleKind::Crystal => KindDef { color: LinearRgba::rgb(6.0, 3.6, 0.8), additive: true, size: 0.11, life: 1.1, speed: 4.0, gravity: 6.0, drag: 1.0, rise: 4.0 },
            ParticleKind::Feather => KindDef { color: LinearRgba::rgb(0.05, 0.05, 0.09), additive: false, size: 0.14, life: 1.6, speed: 1.5, gravity: 1.2, drag: 3.0, rise: 0.3 },
            ParticleKind::Venom => KindDef { color: LinearRgba::rgb(2.2, 0.6, 3.5), additive: true, size: 0.07, life: 0.9, speed: 1.5, gravity: -0.8, drag: 2.0, rise: 0.8 },
            ParticleKind::Leaf => KindDef { color: LinearRgba::rgb(0.25, 0.75, 0.2), additive: false, size: 0.12, life: 2.2, speed: 2.0, gravity: 1.0, drag: 3.0, rise: 0.5 },
            ParticleKind::Splinter => KindDef { color: LinearRgba::rgb(0.75, 0.55, 0.3), additive: false, size: 0.07, life: 0.9, speed: 4.0, gravity: 12.0, drag: 0.8, rise: 3.0 },
            ParticleKind::Frost => KindDef { color: LinearRgba::rgb(2.5, 4.5, 6.0), additive: true, size: 0.08, life: 1.0, speed: 2.5, gravity: 1.0, drag: 2.0, rise: 1.0 },
        }
    }

    pub fn of_element(e: crate::combat::data::Element) -> Self {
        use crate::combat::data::Element::*;
        match e {
            Fire => ParticleKind::Ember,
            Water => ParticleKind::Drop,
            Air => ParticleKind::Wisp,
            Earth => ParticleKind::Dust,
        }
    }
}

/// Запрос «выпусти частицы»: любая система может его отправить.
#[derive(Message, Clone, Copy, Debug)]
pub struct SpawnParticles {
    pub kind: ParticleKind,
    pub at: Vec3,
    pub count: usize,
    /// Радиус облака, в котором появляются частицы.
    pub radius: f32,
    /// Закрутить частицы вихрем вокруг центра.
    pub swirl: bool,
}

impl SpawnParticles {
    pub fn new(kind: ParticleKind, at: Vec3, count: usize, radius: f32) -> Self {
        Self { kind, at, count, radius, swirl: false }
    }
    pub fn swirl(mut self) -> Self {
        self.swirl = true;
        self
    }
}

#[derive(Component)]
struct Particle {
    vel: Vec3,
    age: f32,
    life: f32,
    size: f32,
    gravity: f32,
    drag: f32,
    swirl_center: Option<Vec3>,
}

#[derive(Resource)]
struct ParticleAssets {
    mesh: Handle<Mesh>,
    materials: HashMap<ParticleKind, Handle<StandardMaterial>>,
}

/// Быстрый генератор случайных чисел (xorshift): для эффектов криптостойкость не нужна.
#[derive(Resource)]
pub struct Rng(u64);

impl Default for Rng {
    fn default() -> Self {
        Rng(0x9E37_79B9_7F4A_7C15)
    }
}

impl Rng {
    pub fn f(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
    pub fn signed(&mut self) -> f32 {
        self.f() * 2.0 - 1.0
    }
    pub fn in_sphere(&mut self) -> Vec3 {
        loop {
            let v = Vec3::new(self.signed(), self.signed(), self.signed());
            if v.length_squared() <= 1.0 {
                return v;
            }
        }
    }
}

fn setup_particle_assets(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    let mesh = meshes.add(Sphere::new(1.0).mesh().ico(1).unwrap());
    let kinds = [
        ParticleKind::Ember,
        ParticleKind::Drop,
        ParticleKind::Wisp,
        ParticleKind::Dust,
        ParticleKind::Steam,
        ParticleKind::Frost,
        ParticleKind::Crystal,
        ParticleKind::Feather,
        ParticleKind::Venom,
        ParticleKind::Leaf,
        ParticleKind::Splinter,
    ];
    let materials = kinds
        .into_iter()
        .map(|k| {
            let d = k.def();
            let m = if d.additive {
                StandardMaterial {
                    base_color: Color::BLACK,
                    emissive: d.color,
                    unlit: true,
                    alpha_mode: AlphaMode::Add,
                    ..default()
                }
            } else {
                StandardMaterial {
                    base_color: Color::LinearRgba(d.color.with_alpha(0.45)),
                    unlit: true,
                    alpha_mode: AlphaMode::Blend,
                    ..default()
                }
            };
            (k, mats.add(m))
        })
        .collect();
    commands.insert_resource(ParticleAssets { mesh, materials });
}

fn spawn_particles(
    mut commands: Commands,
    mut requests: MessageReader<SpawnParticles>,
    assets: Option<Res<ParticleAssets>>,
    alive: Query<(), With<Particle>>,
    mut rng: ResMut<Rng>,
) {
    let Some(assets) = assets else {
        requests.clear();
        return;
    };
    let mut count = alive.iter().count();
    for r in requests.read() {
        let d = r.kind.def();
        for _ in 0..r.count {
            if count >= MAX_PARTICLES {
                return;
            }
            count += 1;
            let offset = rng.in_sphere() * r.radius;
            let pos = r.at + offset * Vec3::new(1.0, 0.5, 1.0);
            let mut vel = rng.in_sphere() * d.speed + Vec3::Y * d.rise * (0.5 + rng.f());
            if r.swirl {
                let tangent = Vec3::Y.cross(offset.with_y(0.0)).normalize_or_zero();
                vel += tangent * d.speed * 2.0;
            }
            commands.spawn((
                Particle {
                    vel,
                    age: 0.0,
                    life: d.life * (0.7 + 0.6 * rng.f()),
                    size: d.size * (0.7 + 0.6 * rng.f()),
                    gravity: d.gravity,
                    drag: d.drag,
                    swirl_center: r.swirl.then_some(r.at),
                },
                Mesh3d(assets.mesh.clone()),
                MeshMaterial3d(assets.materials[&r.kind].clone()),
                Transform::from_translation(pos).with_scale(Vec3::splat(0.001)),
                bevy::light::NotShadowCaster,
            ));
        }
    }
}

fn update_particles(mut commands: Commands, time: Res<Time>, mut q: Query<(Entity, &mut Particle, &mut Transform)>) {
    let dt = time.delta_secs();
    for (e, mut p, mut tf) in &mut q {
        p.age += dt;
        if p.age >= p.life {
            commands.entity(e).despawn();
            continue;
        }
        let g = p.gravity;
        p.vel.y -= g * dt;
        let drag = (1.0 - p.drag * dt).max(0.0);
        p.vel *= drag;
        if let Some(c) = p.swirl_center {
            // Центростремительная добавка — частицы кружат вокруг центра.
            let to_c = (c - tf.translation).with_y(0.0);
            p.vel += to_c * 3.0 * dt;
        }
        tf.translation += p.vel * dt;
        // Быстро вырастает, медленно исчезает.
        let k = p.age / p.life;
        let s = p.size * (k * 8.0).min(1.0) * (1.0 - k).powf(0.7);
        tf.scale = Vec3::splat(s.max(0.0001));
    }
}
