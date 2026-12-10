//! Ледяные платформы на воде: вода + воздух (реакция «лёд» или удар воздухом по морю)
//! замораживают поверхность. По льду можно ходить — так строится мост через воду.
//! Через 20 секунд лёд тает, последние 3 секунды платформа сжимается.

use crate::elements::ElementArea;
use crate::combat::data::Element;
use crate::vfx::{ParticleKind, SpawnParticles};
use crate::world::terrain::{self, SEA_LEVEL};
use bevy::prelude::*;
use std::sync::RwLock;

pub struct IcePlugin;

impl Plugin for IcePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (freeze_water, melt_ice).chain());
    }
}

const ICE_LIFE: f32 = 20.0;
const MELT_TIME: f32 = 3.0;
const MAX_DISCS: usize = 16;
/// Верх льда над уровнем моря.
pub const ICE_TOP: f32 = SEA_LEVEL + 0.3;

/// Платформы льда для запросов «какая высота под ногами» (контроллер персонажа
/// не имеет доступа к ECS-миру из чистой функции `ground_center`).
/// Временное решение до перехода на физику Avian.
static ICE: RwLock<Vec<(Vec2, f32)>> = RwLock::new(Vec::new());

/// Высота верха льда в точке, если там есть лёд.
pub fn ice_top_at(x: f32, z: f32) -> Option<f32> {
    let p = Vec2::new(x, z);
    let ice = ICE.read().ok()?;
    ice.iter().any(|(c, r)| c.distance(p) <= *r).then_some(ICE_TOP)
}

#[derive(Component)]
pub struct IceDisc {
    t: f32,
    center: Vec2,
    radius: f32,
}

fn deep(p: Vec2) -> bool {
    terrain::height(p.x, p.y) < SEA_LEVEL - 0.5
}

fn freeze_water(
    mut commands: Commands,
    mut areas: MessageReader<ElementArea>,
    mut discs: Query<&mut IceDisc>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut particles: MessageWriter<SpawnParticles>,
) {
    for a in areas.read() {
        if !(a.freezes_water || a.element == Element::Air) {
            continue;
        }
        // Ищем воду в зоне удара: центр и точки на двух окружностях.
        let c = Vec2::new(a.center.x, a.center.z);
        let mut wet = Vec::new();
        if deep(c) {
            wet.push(c);
        }
        for ring in [0.5, 1.0] {
            for i in 0..8 {
                let ang = i as f32 / 8.0 * std::f32::consts::TAU;
                let p = c + Vec2::new(ang.cos(), ang.sin()) * a.radius * ring;
                if deep(p) {
                    wet.push(p);
                }
            }
        }
        if wet.is_empty() {
            continue;
        }
        let center = wet.iter().copied().sum::<Vec2>() / wet.len() as f32;
        let radius = a.radius.clamp(2.5, 5.0);
        // Лёд уже есть — просто продлеваем его.
        let mut refreshed = false;
        for mut d in &mut discs {
            if d.center.distance(center) < d.radius * 0.6 {
                d.t = 0.0;
                refreshed = true;
            }
        }
        if refreshed || discs.iter().count() >= MAX_DISCS {
            continue;
        }
        commands.spawn((
            Name::new("Лёд"),
            IceDisc { t: 0.0, center, radius },
            Mesh3d(meshes.add(Cylinder::new(1.0, 0.6).mesh().resolution(12))),
            MeshMaterial3d(mats.add(StandardMaterial {
                base_color: Color::srgb(0.82, 0.94, 1.0),
                emissive: LinearRgba::rgb(0.08, 0.15, 0.22),
                perceptual_roughness: 0.15,
                reflectance: 0.6,
                ..default()
            })),
            Transform::from_xyz(center.x, ICE_TOP - 0.3, center.y).with_scale(Vec3::new(radius, 1.0, radius)),
        ));
        particles.write(SpawnParticles::new(ParticleKind::Frost, Vec3::new(center.x, ICE_TOP, center.y), 50, radius));
    }
}

fn melt_ice(mut commands: Commands, time: Res<Time>, mut discs: Query<(Entity, &mut IceDisc, &mut Transform)>) {
    let mut list = Vec::new();
    for (e, mut d, mut tf) in &mut discs {
        d.t += time.delta_secs();
        let k = ((ICE_LIFE - d.t) / MELT_TIME).clamp(0.0, 1.0);
        let r = d.radius * (0.3 + 0.7 * k);
        tf.scale = Vec3::new(r, 1.0, r);
        if d.t >= ICE_LIFE {
            commands.entity(e).despawn();
        } else {
            list.push((d.center, r));
        }
    }
    if let Ok(mut ice) = ICE.write() {
        *ice = list;
    }
}
