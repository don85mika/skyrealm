//! Физика (движок Avian): только для обломков и падающих деревьев.
//!
//! Персонаж и враги двигаются своим кодом, а физика нужна, чтобы доски,
//! клёпки и стволы падали, катились и ложились на землю. Для этого вокруг
//! игрока держим «физическую землю» — коллайдеры-карты высот для 3×3 ячеек.

use super::terrain::{self, CELL_SIZE};
use crate::player::Player;
use avian3d::prelude::*;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;

pub struct PhysicsSetupPlugin;

impl Plugin for PhysicsSetupPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(PhysicsPlugins::default())
            .insert_resource(Gravity(Vec3::NEG_Y * 19.6))
            .init_resource::<GroundColliders>()
            .add_systems(Update, update_ground_colliders);
    }
}

/// Точек карты высот на сторону ячейки (шаг 4 м — для обломков достаточно).
const HF_RES: usize = 33;

#[derive(Resource, Default)]
struct GroundColliders(HashMap<IVec2, Entity>);

/// Коллайдер земли для ячейки: карта высот с центром в центре ячейки.
pub fn ground_collider(coord: IVec2) -> Collider {
    let c = terrain::cell_center(coord);
    let heights: Vec<Vec<f32>> = (0..HF_RES)
        .map(|i| {
            let x = c.x + (i as f32 / (HF_RES - 1) as f32 - 0.5) * CELL_SIZE;
            (0..HF_RES)
                .map(|j| {
                    let z = c.y + (j as f32 / (HF_RES - 1) as f32 - 0.5) * CELL_SIZE;
                    terrain::height(x, z)
                })
                .collect()
        })
        .collect();
    Collider::heightfield(heights, Vec3::new(CELL_SIZE, 1.0, CELL_SIZE))
}

fn update_ground_colliders(
    mut commands: Commands,
    mut ground: ResMut<GroundColliders>,
    player: Query<&Transform, With<Player>>,
) {
    let Ok(p) = player.single() else { return };
    let center = terrain::cell_of(p.translation);
    // Сначала ячейка под игроком, потом соседние.
    let mut wanted: Vec<IVec2> = (-1..=1).flat_map(|dx| (-1..=1).map(move |dz| center + IVec2::new(dx, dz))).collect();
    wanted.sort_by_key(|c| (*c - center).length_squared());
    ground.0.retain(|coord, e| {
        let keep = wanted.contains(coord);
        if !keep {
            commands.entity(*e).despawn();
        }
        keep
    });
    // Одна новая ячейка за кадр — без рывков.
    if let Some(coord) = wanted.into_iter().find(|c| !ground.0.contains_key(c)) {
        let c = terrain::cell_center(coord);
        let e = commands
            .spawn((RigidBody::Static, ground_collider(coord), Transform::from_xyz(c.x, 0.0, c.y), Name::new("Физическая земля")))
            .id();
        ground.0.insert(coord, e);
    }
}
