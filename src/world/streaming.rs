//! Стриминг ландшафта кольцами вокруг игрока.
//!
//! Каждая ячейка 128×128 м живёт на одном из уровней детализации (LOD):
//! чем дальше от игрока, тем меньше вершин. Меши строятся в фоновых потоках,
//! а в кадр за раз применяется не больше `MAX_APPLY_PER_FRAME` готовых ячеек,
//! чтобы не было рывков. Старый меш ячейки остаётся на экране, пока новый не готов.

use super::terrain::{self, CELL_SIZE, ISLAND_RADIUS};
use crate::player::Player;
use crate::render::toon::ToonMaterial;
use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, futures::check_ready};
use std::collections::HashMap;

/// Уровни детализации: (дальность до центра ячейки в метрах, вершин на сторону).
const LODS: [(f32, usize); 3] = [(220.0, 65), (650.0, 33), (f32::MAX, 17)];
/// Ячейки дальше этого расстояния от игрока не загружаются.
const VIEW_DISTANCE: f32 = 1800.0;
/// Сколько новых задач построения запускать за кадр.
const MAX_SPAWN_PER_FRAME: usize = 6;
/// Сколько готовых ячеек применять за кадр.
const MAX_APPLY_PER_FRAME: usize = 4;
/// Ячейки за пределами острова не нужны: там только вода.
const WORLD_CELL_RADIUS: i32 = ((ISLAND_RADIUS + CELL_SIZE) / CELL_SIZE) as i32;

pub struct StreamingPlugin;

impl Plugin for StreamingPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TerrainStreamer>()
            .add_systems(Startup, setup_terrain_material)
            .add_systems(Update, (schedule_cells, apply_finished_cells).chain());
    }
}

/// Состояние одной ячейки.
struct CellSlot {
    /// Сущность с текущим мешем (если уже есть).
    entity: Option<Entity>,
    /// LOD, который сейчас на экране.
    shown_lod: Option<usize>,
    /// Строящийся меш: (LOD, задача).
    pending: Option<(usize, Task<Mesh>)>,
}

#[derive(Resource, Default)]
pub struct TerrainStreamer {
    cells: HashMap<IVec2, CellSlot>,
    material: Handle<ToonMaterial>,
}

impl TerrainStreamer {
    /// Статистика для отладочного оверлея: (загружено, строится).
    pub fn stats(&self) -> (usize, usize) {
        let shown = self.cells.values().filter(|c| c.entity.is_some()).count();
        let pending = self.cells.values().filter(|c| c.pending.is_some()).count();
        (shown, pending)
    }
}

fn setup_terrain_material(mut streamer: ResMut<TerrainStreamer>, mut mats: ResMut<Assets<ToonMaterial>>) {
    streamer.material = mats.add(crate::render::toon::toon_material(Color::WHITE, 0.95));
}

/// Нужный LOD для ячейки при данном положении игрока, либо None, если ячейка вне дальности.
fn desired_lod(coord: IVec2, player: Vec2) -> Option<usize> {
    let d = terrain::cell_center(coord).distance(player);
    if d > VIEW_DISTANCE {
        return None;
    }
    LODS.iter().position(|(max_d, _)| d <= *max_d)
}

fn schedule_cells(
    mut commands: Commands,
    mut streamer: ResMut<TerrainStreamer>,
    player: Query<&Transform, With<Player>>,
) {
    let Ok(p) = player.single() else { return };
    let pos = Vec2::new(p.translation.x, p.translation.z);
    let pool = AsyncComputeTaskPool::get();

    // Список нужных изменений, ближние ячейки первыми.
    let mut wanted: Vec<(f32, IVec2, usize)> = Vec::new();
    for cz in -WORLD_CELL_RADIUS..=WORLD_CELL_RADIUS {
        for cx in -WORLD_CELL_RADIUS..=WORLD_CELL_RADIUS {
            let coord = IVec2::new(cx, cz);
            let Some(lod) = desired_lod(coord, pos) else { continue };
            let slot = streamer.cells.get(&coord);
            let shown = slot.and_then(|s| s.shown_lod);
            let pending = slot.and_then(|s| s.pending.as_ref().map(|(l, _)| *l));
            if shown != Some(lod) && pending != Some(lod) {
                wanted.push((terrain::cell_center(coord).distance(pos), coord, lod));
            }
        }
    }
    wanted.sort_by(|a, b| a.0.total_cmp(&b.0));

    for (_, coord, lod) in wanted.into_iter().take(MAX_SPAWN_PER_FRAME) {
        let res = LODS[lod].1;
        let task = pool.spawn(async move { terrain::build_cell_mesh(coord, res) });
        let slot = streamer.cells.entry(coord).or_insert(CellSlot { entity: None, shown_lod: None, pending: None });
        // Старая задача (другой LOD) просто отбрасывается.
        slot.pending = Some((lod, task));
    }

    // Выгрузка ячеек, ушедших за дальность.
    let to_unload: Vec<IVec2> = streamer
        .cells
        .keys()
        .copied()
        .filter(|c| desired_lod(*c, pos).is_none())
        .collect();
    for coord in to_unload {
        if let Some(slot) = streamer.cells.remove(&coord) {
            if let Some(e) = slot.entity {
                commands.entity(e).despawn();
            }
        }
    }
}

fn apply_finished_cells(
    mut commands: Commands,
    mut streamer: ResMut<TerrainStreamer>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let material = streamer.material.clone();
    let mut applied = 0;
    for (coord, slot) in streamer.cells.iter_mut() {
        if applied >= MAX_APPLY_PER_FRAME {
            break;
        }
        let Some((lod, task)) = slot.pending.as_mut() else { continue };
        let Some(mesh) = check_ready(task) else { continue };
        let lod = *lod;
        slot.pending = None;
        let handle = meshes.add(mesh);
        match slot.entity {
            Some(e) => {
                commands.entity(e).insert(Mesh3d(handle));
            }
            None => {
                let c = terrain::cell_center(*coord);
                let e = commands
                    .spawn((
                        Name::new(format!("Ячейка {} {}", coord.x, coord.y)),
                        Mesh3d(handle),
                        MeshMaterial3d(material.clone()),
                        Transform::from_xyz(c.x, 0.0, c.y),
                    ))
                    .id();
                slot.entity = Some(e);
            }
        }
        slot.shown_lod = Some(lod);
        applied += 1;
    }
}
