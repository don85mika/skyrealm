//! Поле травы, которое реагирует на стихии:
//! огонь поджигает траву и пожар распространяется на соседние клетки,
//! вода тушит и делает траву мокрой (мокрая не горит), воздух раздувает пожар.
//! Горящая трава жжёт всех, кто в ней стоит, и накладывает на врагов ауру огня.
//! Сгоревшая трава отрастает через 30 секунд.

use crate::combat::data::Element;
use crate::combat::enemy::Enemy;
use crate::combat::Damage;
use crate::elements::ElementArea;
use crate::player::Player;
use crate::vfx::{ParticleKind, SpawnParticles};
use crate::world::terrain;
use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

pub struct GrassPlugin;

impl Plugin for GrassPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_field)
            .add_systems(Update, (apply_elements, simulate_fire, update_grass_look).chain());
    }
}

/// Центр поля и размер в клетках по 2 м.
pub const FIELD_CENTER: Vec2 = Vec2::new(-10.0, -26.0);
pub const FIELD_W: usize = 16;
pub const FIELD_H: usize = 12;
pub const CELL: f32 = 2.0;
const BURN_TIME: f32 = 3.5;
/// Через сколько секунд горения огонь перекидывается на соседей.
const SPREAD_AFTER: f32 = 0.9;
const WET_TIME: f32 = 12.0;
const REGROW_TIME: f32 = 30.0;
const BURN_DAMAGE: f32 = 15.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum GrassState {
    Grass,
    Burning { t: f32, spread: bool },
    Burnt(f32),
    Wet(f32),
}

#[derive(Resource)]
pub struct GrassField {
    pub cells: Vec<GrassState>,
    entities: Vec<Entity>,
    materials: [Handle<StandardMaterial>; 4],
    dirty: Vec<bool>,
    damage_tick: f32,
    ember_tick: f32,
}

impl GrassField {
    pub fn new(cells: Vec<GrassState>) -> Self {
        let n = cells.len();
        Self {
            cells,
            entities: Vec::new(),
            materials: Default::default(),
            dirty: vec![true; n],
            damage_tick: 0.0,
            ember_tick: 0.0,
        }
    }

    pub fn origin() -> Vec2 {
        FIELD_CENTER - Vec2::new(FIELD_W as f32, FIELD_H as f32) * CELL / 2.0
    }

    pub fn cell_center(i: usize) -> Vec2 {
        let (x, y) = (i % FIELD_W, i / FIELD_W);
        Self::origin() + Vec2::new(x as f32 + 0.5, y as f32 + 0.5) * CELL
    }

    pub fn cell_at(p: Vec2) -> Option<usize> {
        let l = (p - Self::origin()) / CELL;
        if l.x < 0.0 || l.y < 0.0 || l.x >= FIELD_W as f32 || l.y >= FIELD_H as f32 {
            return None;
        }
        Some(l.y as usize * FIELD_W + l.x as usize)
    }

    fn neighbors(i: usize) -> impl Iterator<Item = usize> {
        let (x, y) = ((i % FIELD_W) as i32, (i / FIELD_W) as i32);
        [(1, 0), (-1, 0), (0, 1), (0, -1)].into_iter().filter_map(move |(dx, dy)| {
            let (nx, ny) = (x + dx, y + dy);
            (nx >= 0 && ny >= 0 && nx < FIELD_W as i32 && ny < FIELD_H as i32).then_some(ny as usize * FIELD_W + nx as usize)
        })
    }

    fn set(&mut self, i: usize, s: GrassState) {
        if self.cells[i] != s {
            self.cells[i] = s;
            self.dirty[i] = true;
        }
    }

    /// Применить стихию к клеткам в круге.
    pub fn apply(&mut self, center: Vec2, radius: f32, element: Element) {
        for i in 0..self.cells.len() {
            if Self::cell_center(i).distance(center) > radius + CELL * 0.5 {
                continue;
            }
            match (element, self.cells[i]) {
                (Element::Fire, GrassState::Grass) => self.set(i, GrassState::Burning { t: 0.0, spread: false }),
                (Element::Water, GrassState::Burning { .. } | GrassState::Grass) => self.set(i, GrassState::Wet(WET_TIME)),
                (Element::Air, GrassState::Burning { .. }) => {
                    // Ветер раздувает огонь: соседи вспыхивают сразу.
                    let n: Vec<usize> = Self::neighbors(i).collect();
                    for j in n {
                        if self.cells[j] == GrassState::Grass {
                            self.set(j, GrassState::Burning { t: 0.0, spread: false });
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// Шаг симуляции огня.
    pub fn step(&mut self, dt: f32) {
        let mut ignite = Vec::new();
        for i in 0..self.cells.len() {
            let next = match self.cells[i] {
                GrassState::Burning { t, spread } => {
                    let t = t + dt;
                    if !spread && t >= SPREAD_AFTER {
                        ignite.extend(Self::neighbors(i));
                    }
                    if t >= BURN_TIME {
                        GrassState::Burnt(REGROW_TIME)
                    } else {
                        GrassState::Burning { t, spread: spread || t >= SPREAD_AFTER }
                    }
                }
                GrassState::Burnt(r) if r - dt <= 0.0 => GrassState::Grass,
                GrassState::Burnt(r) => GrassState::Burnt(r - dt),
                GrassState::Wet(r) if r - dt <= 0.0 => GrassState::Grass,
                GrassState::Wet(r) => GrassState::Wet(r - dt),
                s => s,
            };
            // Горение меняется каждый кадр — перерисовываем только при смене вида.
            let changed_kind = std::mem::discriminant(&next) != std::mem::discriminant(&self.cells[i]);
            self.cells[i] = next;
            if changed_kind || matches!(next, GrassState::Burning { .. }) {
                self.dirty[i] = true;
            }
        }
        for j in ignite {
            if self.cells[j] == GrassState::Grass {
                self.set(j, GrassState::Burning { t: 0.0, spread: false });
            }
        }
    }

    pub fn is_burning(&self, p: Vec2) -> bool {
        Self::cell_at(p).is_some_and(|i| matches!(self.cells[i], GrassState::Burning { .. }))
    }
}

/// Пучок травинок в квадрате 2×2 м. Тонкие треугольники, видимые с обеих сторон.
fn tuft_mesh(seed: usize) -> Mesh {
    let mut pos = Vec::new();
    let mut nrm = Vec::new();
    let mut idx = Vec::new();
    let mut s = (seed as u32).wrapping_mul(2_654_435_761).wrapping_add(1);
    let mut rnd = || {
        s ^= s << 13;
        s ^= s >> 17;
        s ^= s << 5;
        (s % 10_000) as f32 / 10_000.0
    };
    for _ in 0..14 {
        let (x, z) = (rnd() * CELL - CELL / 2.0, rnd() * CELL - CELL / 2.0);
        let a = rnd() * std::f32::consts::TAU;
        let (w, h) = (0.07 + rnd() * 0.05, 0.45 + rnd() * 0.45);
        let side = Vec3::new(a.cos(), 0.0, a.sin()) * w;
        let lean = Vec3::new(rnd() - 0.5, 0.0, rnd() - 0.5) * 0.3;
        let base = pos.len() as u32;
        let p = Vec3::new(x, 0.0, z);
        pos.extend([(p - side).to_array(), (p + side).to_array(), (p + lean + Vec3::Y * h).to_array()]);
        nrm.extend([[0.0, 1.0, 0.0]; 3]);
        idx.extend([base, base + 1, base + 2]);
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nrm)
        .with_inserted_indices(Indices::U32(idx))
}

fn spawn_field(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>) {
    let mat = |c: Color, e: LinearRgba| StandardMaterial {
        base_color: c,
        emissive: e,
        cull_mode: None,
        double_sided: true,
        perceptual_roughness: 0.9,
        ..default()
    };
    let materials = [
        mats.add(mat(Color::srgb(0.42, 0.78, 0.28), LinearRgba::BLACK)),
        mats.add(mat(Color::srgb(1.0, 0.45, 0.1), LinearRgba::rgb(6.0, 1.8, 0.2))),
        mats.add(mat(Color::srgb(0.12, 0.10, 0.08), LinearRgba::BLACK)),
        mats.add(mat(Color::srgb(0.25, 0.58, 0.42), LinearRgba::BLACK)),
    ];
    let mut field = GrassField::new(vec![GrassState::Grass; FIELD_W * FIELD_H]);
    let tufts: Vec<Handle<Mesh>> = (0..4).map(|s| meshes.add(tuft_mesh(s + 1))).collect();
    for i in 0..field.cells.len() {
        let c = GrassField::cell_center(i);
        let e = commands
            .spawn((
                Mesh3d(tufts[i % tufts.len()].clone()),
                MeshMaterial3d(materials[0].clone()),
                Transform::from_xyz(c.x, terrain::height(c.x, c.y) - 0.05, c.y),
                bevy::light::NotShadowCaster,
            ))
            .id();
        field.entities.push(e);
    }
    field.materials = materials;
    commands.insert_resource(field);
}

fn apply_elements(mut areas: MessageReader<ElementArea>, field: Option<ResMut<GrassField>>) {
    let Some(mut field) = field else {
        areas.clear();
        return;
    };
    for a in areas.read() {
        field.apply(Vec2::new(a.center.x, a.center.z), a.radius, a.element);
    }
}

fn simulate_fire(
    time: Res<Time>,
    field: Option<ResMut<GrassField>>,
    enemies: Query<(Entity, &Transform), With<Enemy>>,
    player: Query<(Entity, &Transform), With<Player>>,
    mut damage: MessageWriter<Damage>,
    mut particles: MessageWriter<SpawnParticles>,
) {
    let Some(mut field) = field else { return };
    let dt = time.delta_secs();
    field.step(dt);

    field.damage_tick += dt;
    if field.damage_tick >= 0.5 {
        field.damage_tick = 0.0;
        for (e, t) in &enemies {
            if field.is_burning(Vec2::new(t.translation.x, t.translation.z)) {
                damage.write(Damage { target: e, amount: BURN_DAMAGE, from: t.translation, knockback: 0.0, element: Some(Element::Fire), gauge: 1.0, poison: 0.0 });
            }
        }
        for (e, t) in &player {
            if field.is_burning(Vec2::new(t.translation.x, t.translation.z)) {
                damage.write(Damage { target: e, amount: BURN_DAMAGE * 0.7, from: t.translation, knockback: 0.0, element: None, gauge: 0.0, poison: 0.0 });
            }
        }
    }
    field.ember_tick += dt;
    if field.ember_tick >= 0.25 {
        field.ember_tick = 0.0;
        for i in 0..field.cells.len() {
            if matches!(field.cells[i], GrassState::Burning { .. }) {
                let c = GrassField::cell_center(i);
                let y = terrain::height(c.x, c.y) + 0.4;
                particles.write(SpawnParticles::new(ParticleKind::Ember, Vec3::new(c.x, y, c.y), 2, 0.9));
            }
        }
    }
}

fn update_grass_look(field: Option<ResMut<GrassField>>, mut q: Query<(&mut MeshMaterial3d<StandardMaterial>, &mut Transform)>) {
    let Some(mut field) = field else { return };
    for i in 0..field.cells.len() {
        if !field.dirty[i] {
            continue;
        }
        field.dirty[i] = false;
        let Ok((mut m, mut tf)) = q.get_mut(field.entities[i]) else { continue };
        let (mi, h) = match field.cells[i] {
            GrassState::Grass => (0, 1.0),
            GrassState::Burning { t, .. } => (1, 1.0 - 0.7 * t / BURN_TIME),
            GrassState::Burnt(_) => (2, 0.25),
            GrassState::Wet(_) => (3, 0.9),
        };
        if m.0 != field.materials[mi] {
            m.0 = field.materials[mi].clone();
        }
        tf.scale = Vec3::new(1.0, h, 1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fire_spreads_and_water_stops_it() {
        let mut f = GrassField::new(vec![GrassState::Grass; FIELD_W * FIELD_H]);
        // Мокрая полоса поперёк поля в столбце 8.
        for y in 0..FIELD_H {
            let c = GrassField::cell_center(y * FIELD_W + 8);
            f.apply(c, 0.1, Element::Water);
        }
        // Поджигаем весь левый край; за 11 с огонь дойдёт до полосы, пока та ещё мокрая.
        for y in 0..FIELD_H {
            f.apply(GrassField::cell_center(y * FIELD_W), 0.1, Element::Fire);
        }
        for _ in 0..(60 * 11) {
            f.step(1.0 / 60.0);
        }
        let burnt_left = (0..FIELD_H).all(|y| matches!(f.cells[y * FIELD_W + 3], GrassState::Burnt(_)));
        let right_ok = (0..FIELD_H).all(|y| f.cells[y * FIELD_W + 12] == GrassState::Grass);
        assert!(burnt_left, "огонь не распространился");
        assert!(right_ok, "огонь перепрыгнул мокрую полосу");
    }
}
