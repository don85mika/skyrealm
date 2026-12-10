//! Процедурный ландшафт, разбитый на ячейки 128×128 м.
//! На этапе 1 ячейки создаются сразу вокруг центра; стриминг кольцами появится на этапе 2.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use noise::{Fbm, MultiFractal, NoiseFn, Perlin};
use std::sync::OnceLock;

/// Размер ячейки мира в метрах.
pub const CELL_SIZE: f32 = 128.0;
/// Вершин на сторону ячейки (шаг сетки = CELL_SIZE / (RES - 1)).
const CELL_RES: usize = 65;
/// Сколько ячеек от центра создавать (радиус 2 → сетка 5×5 = 640×640 м).
const CELL_RADIUS: i32 = 2;

pub struct TerrainPlugin;

impl Plugin for TerrainPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_cells);
    }
}

/// Метка ячейки ландшафта с её координатами в сетке (нужна стримингу на этапе 2).
#[derive(Component)]
#[allow(dead_code)]
pub struct TerrainCell(pub IVec2);

fn noise() -> &'static Fbm<Perlin> {
    static NOISE: OnceLock<Fbm<Perlin>> = OnceLock::new();
    NOISE.get_or_init(|| Fbm::<Perlin>::new(7).set_octaves(5).set_frequency(1.0 / 300.0))
}

/// Высота ландшафта в точке (x, z). Используется и мешем, и контроллером персонажа.
pub fn height(x: f32, z: f32) -> f32 {
    let n = noise().get([x as f64, z as f64]) as f32;
    // Большой центральный холм + холмистый шум.
    let d = (x * x + z * z).sqrt();
    let hill = 40.0 * (-(d / 140.0).powi(2)).exp();
    hill + n * 25.0
}

/// Нормаль поверхности через конечные разности.
pub fn normal(x: f32, z: f32) -> Vec3 {
    let e = 0.5;
    let dx = height(x + e, z) - height(x - e, z);
    let dz = height(x, z + e) - height(x, z - e);
    Vec3::new(-dx, 2.0 * e, -dz).normalize()
}

fn spawn_cells(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let grass = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.95,
        ..default()
    });
    for cz in -CELL_RADIUS..=CELL_RADIUS {
        for cx in -CELL_RADIUS..=CELL_RADIUS {
            let coord = IVec2::new(cx, cz);
            commands.spawn((
                TerrainCell(coord),
                Mesh3d(meshes.add(build_cell_mesh(coord))),
                MeshMaterial3d(grass.clone()),
                Transform::from_xyz(cx as f32 * CELL_SIZE, 0.0, cz as f32 * CELL_SIZE),
            ));
        }
    }
}

/// Строит меш одной ячейки. Вершины в локальных координатах ячейки, цвет вершин зависит от высоты и крутизны.
fn build_cell_mesh(coord: IVec2) -> Mesh {
    let origin = Vec2::new(coord.x as f32, coord.y as f32) * CELL_SIZE;
    let step = CELL_SIZE / (CELL_RES - 1) as f32;
    let half = CELL_SIZE / 2.0;

    let mut positions = Vec::with_capacity(CELL_RES * CELL_RES);
    let mut normals = Vec::with_capacity(CELL_RES * CELL_RES);
    let mut colors = Vec::with_capacity(CELL_RES * CELL_RES);
    for j in 0..CELL_RES {
        for i in 0..CELL_RES {
            let lx = i as f32 * step - half;
            let lz = j as f32 * step - half;
            let (wx, wz) = (origin.x + lx, origin.y + lz);
            let h = height(wx, wz);
            let n = normal(wx, wz);
            positions.push([lx, h, lz]);
            normals.push(n.to_array());
            colors.push(terrain_color(h, n).to_linear().to_f32_array());
        }
    }

    let mut indices = Vec::with_capacity((CELL_RES - 1) * (CELL_RES - 1) * 6);
    for j in 0..CELL_RES - 1 {
        for i in 0..CELL_RES - 1 {
            let a = (j * CELL_RES + i) as u32;
            let b = a + 1;
            let c = a + CELL_RES as u32;
            let d = c + 1;
            indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }

    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_indices(Indices::U32(indices))
}

/// Стилизованная палитра: трава, скалы на крутых склонах, светлые вершины.
fn terrain_color(h: f32, n: Vec3) -> Color {
    let steep = 1.0 - n.y;
    if steep > 0.35 {
        Color::srgb(0.55, 0.50, 0.45)
    } else if h > 45.0 {
        Color::srgb(0.85, 0.88, 0.80)
    } else if h < -10.0 {
        Color::srgb(0.80, 0.75, 0.55)
    } else {
        Color::srgb(0.40, 0.68, 0.32)
    }
}
