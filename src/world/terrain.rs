//! Ландшафт главного острова: функция высоты и построение мешей ячеек 128×128 м.
//! Меши строятся в фоновых потоках (см. `streaming.rs`), здесь только чистые функции.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use noise::{Fbm, MultiFractal, NoiseFn, Perlin};
use std::sync::OnceLock;

/// Размер ячейки мира в метрах.
pub const CELL_SIZE: f32 = 128.0;
/// Радиус острова в метрах: дальше берег уходит под воду.
pub const ISLAND_RADIUS: f32 = 1000.0;
/// Уровень моря.
pub const SEA_LEVEL: f32 = 0.0;
/// Глубина «юбки» по краям ячейки: закрывает щели между ячейками разного LOD.
const SKIRT_DEPTH: f32 = 8.0;

fn noise() -> &'static (Fbm<Perlin>, Fbm<Perlin>) {
    static NOISE: OnceLock<(Fbm<Perlin>, Fbm<Perlin>)> = OnceLock::new();
    NOISE.get_or_init(|| {
        (
            Fbm::<Perlin>::new(7).set_octaves(5).set_frequency(1.0 / 350.0),
            Fbm::<Perlin>::new(13).set_octaves(3).set_frequency(1.0 / 900.0),
        )
    })
}

/// Высота ландшафта в точке (x, z). Используется мешами, контроллером персонажа и камерой.
pub fn height(x: f32, z: f32) -> f32 {
    let (detail, macro_) = noise();
    let d = (x * x + z * z).sqrt();
    // Крупные формы: горы на одной стороне, равнины на другой.
    let m = macro_.get([x as f64, z as f64]) as f32;
    let mountains = (m * 0.5 + 0.5).powi(2) * 120.0;
    let hills = detail.get([x as f64, z as f64]) as f32 * 18.0;
    // Центральный холм — точка старта.
    let hill = 30.0 * (-(d / 140.0).powi(2)).exp();
    let land = 10.0 + hill + hills + mountains;
    // Береговая маска: к краю острова суша плавно уходит под воду.
    let shore = 1.0 - smoothstep(ISLAND_RADIUS * 0.7, ISLAND_RADIUS, d);
    land * shore + (-25.0) * (1.0 - shore)
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Нормаль поверхности через конечные разности.
pub fn normal(x: f32, z: f32) -> Vec3 {
    let e = 0.5;
    let dx = height(x + e, z) - height(x - e, z);
    let dz = height(x, z + e) - height(x, z - e);
    Vec3::new(-dx, 2.0 * e, -dz).normalize()
}

/// Центр ячейки в мировых координатах.
pub fn cell_center(coord: IVec2) -> Vec2 {
    Vec2::new(coord.x as f32, coord.y as f32) * CELL_SIZE
}

/// Ячейка, в которой находится точка.
pub fn cell_of(pos: Vec3) -> IVec2 {
    IVec2::new(
        (pos.x / CELL_SIZE + 0.5).floor() as i32,
        (pos.z / CELL_SIZE + 0.5).floor() as i32,
    )
}

/// Строит меш ячейки с `res` вершинами на сторону. Вершины в локальных координатах ячейки.
pub fn build_cell_mesh(coord: IVec2, res: usize) -> Mesh {
    let origin = cell_center(coord);
    let step = CELL_SIZE / (res - 1) as f32;
    let half = CELL_SIZE / 2.0;

    let mut positions: Vec<[f32; 3]> = Vec::with_capacity(res * res + res * 8);
    let mut normals: Vec<[f32; 3]> = Vec::with_capacity(positions.capacity());
    let mut colors: Vec<[f32; 4]> = Vec::with_capacity(positions.capacity());
    for j in 0..res {
        for i in 0..res {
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

    let mut indices: Vec<u32> = Vec::with_capacity((res - 1) * (res - 1) * 6 + res * 24);
    for j in 0..res - 1 {
        for i in 0..res - 1 {
            let a = (j * res + i) as u32;
            let b = a + 1;
            let c = a + res as u32;
            let d = c + 1;
            indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }

    // Юбки по четырём краям: копия крайних вершин, опущенная вниз.
    let edges: [Vec<usize>; 4] = [
        (0..res).collect(),                              // север (j = 0)
        (0..res).map(|i| (res - 1) * res + i).collect(), // юг
        (0..res).map(|j| j * res).collect(),             // запад
        (0..res).map(|j| j * res + res - 1).collect(),   // восток
    ];
    for edge in edges {
        let base = positions.len() as u32;
        for &v in &edge {
            let mut p = positions[v];
            p[1] -= SKIRT_DEPTH;
            positions.push(p);
            normals.push(normals[v]);
            colors.push(colors[v]);
        }
        for k in 0..edge.len() - 1 {
            let top0 = edge[k] as u32;
            let top1 = edge[k + 1] as u32;
            let bot0 = base + k as u32;
            let bot1 = base + k as u32 + 1;
            // Обе стороны, чтобы юбка была видна при любом обходе.
            indices.extend_from_slice(&[top0, bot0, top1, top1, bot0, bot1]);
            indices.extend_from_slice(&[top0, top1, bot0, top1, bot1, bot0]);
        }
    }

    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_indices(Indices::U32(indices))
}

/// Стилизованная палитра: песок у воды, трава, скалы на склонах, снег на вершинах.
fn terrain_color(h: f32, n: Vec3) -> Color {
    let steep = 1.0 - n.y;
    if h < SEA_LEVEL + 2.5 {
        Color::srgb(0.93, 0.85, 0.62)
    } else if steep > 0.30 {
        Color::srgb(0.58, 0.54, 0.50)
    } else if h > 105.0 {
        Color::srgb(0.96, 0.97, 1.0)
    } else if h > 60.0 {
        Color::srgb(0.45, 0.62, 0.36)
    } else {
        Color::srgb(0.47, 0.76, 0.36)
    }
}
