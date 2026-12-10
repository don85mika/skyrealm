//! Разрушаемые предметы: ящики, бочки, масляные бочки и деревья.
//!
//! Разрушение косметическое: на прохождение не влияет, через минуту предмет
//! появляется снова (если игрок не стоит рядом). Предметы реагируют на стихии:
//! - огонь поджигает (горящий предмет поджигает соседей и траву, потом рассыпается углями);
//! - вода тушит;
//! - земля бьёт вдвое сильнее;
//! - воздух раздувает огонь и расшвыривает обломки;
//! - масляная бочка от огня или удара взрывается и поджигает всё вокруг.
//! Обломки — настоящие физические тела (Avian): падают, катятся, лежат на склонах.

use super::terrain;
use crate::combat::data::Element;
use crate::combat::enemy::Enemy;
use crate::combat::fx::spawn_burst_fx;
use crate::combat::Damage;
use crate::elements::ElementArea;
use crate::player::Player;
use crate::render::toon::{ToonMaterial, toon_material};
use crate::vfx::{ParticleKind, SpawnParticles};
use avian3d::prelude::*;
use bevy::prelude::*;

pub struct PropsPlugin;

impl Plugin for PropsPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<PropBroken>()
            .add_systems(Startup, (setup_prop_assets, spawn_props).chain())
            .add_systems(
                Update,
                (
                    (prop_hits, tick_props, break_props).chain(),
                    debris_life,
                    respawn_props,
                    push_player.after(crate::player::move_player),
                    demo_break,
                ),
            );
    }
}

/// Через сколько секунд разрушенный предмет появляется снова.
const RESPAWN_TIME: f32 = 60.0;
/// Сколько секунд лежат обломки.
const DEBRIS_LIFE: f32 = 7.0;
/// Не больше стольких обломков одновременно (для FPS).
const MAX_DEBRIS: usize = 240;
/// Через сколько секунд горения огонь перекидывается на соседей.
const FIRE_SPREAD_AFTER: f32 = 1.5;
const FIRE_SPREAD_RADIUS: f32 = 3.0;
/// Взрыв масляной бочки.
const BLAST_RADIUS: f32 = 4.5;
const BLAST_DAMAGE: f32 = 150.0;
/// Минимальная пауза между попаданиями по одному предмету (один взмах — один удар).
const HIT_COOLDOWN: f32 = 0.15;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PropKind {
    Crate,
    Barrel,
    OilBarrel,
    Tree,
}

impl PropKind {
    pub fn max_hp(self) -> f32 {
        match self {
            PropKind::Crate => 2.0,
            PropKind::Barrel => 3.0,
            PropKind::OilBarrel => 1.0,
            PropKind::Tree => 5.0,
        }
    }
    /// Радиус для столкновения с игроком и попаданий.
    pub fn radius(self) -> f32 {
        match self {
            PropKind::Crate => 0.65,
            PropKind::Barrel | PropKind::OilBarrel => 0.5,
            PropKind::Tree => 0.4,
        }
    }
    pub fn height(self) -> f32 {
        match self {
            PropKind::Crate => 1.0,
            PropKind::Barrel | PropKind::OilBarrel => 1.1,
            PropKind::Tree => 5.0,
        }
    }
    pub fn burn_time(self) -> f32 {
        match self {
            PropKind::Crate => 3.5,
            PropKind::Barrel => 4.5,
            PropKind::OilBarrel => 0.6,
            PropKind::Tree => 7.0,
        }
    }
}

#[derive(Component, Debug)]
pub struct Prop {
    pub kind: PropKind,
    pub hp: f32,
    /// Сколько секунд уже горит.
    pub burning: Option<f32>,
    pub spread_done: bool,
    hit_cd: f32,
    fx_timer: f32,
    /// Множитель размера (у деревьев разный).
    pub scale: f32,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum HitResult {
    Nothing,
    Damaged,
    Broken,
}

impl Prop {
    pub fn new(kind: PropKind, scale: f32) -> Self {
        Self { kind, hp: kind.max_hp(), burning: None, spread_done: false, hit_cd: 0.0, fx_timer: 0.0, scale }
    }

    /// Удар стихией (или огонь от соседа). Чистая логика — её проверяют тесты.
    pub fn hit(&mut self, element: Element) -> HitResult {
        if self.hit_cd > 0.0 {
            return HitResult::Nothing;
        }
        let dmg = match element {
            Element::Fire => {
                if self.burning.is_some() {
                    // Уже горит: огонь соседей его не «добивает».
                    return HitResult::Nothing;
                }
                self.burning = Some(0.0);
                if self.kind == PropKind::OilBarrel {
                    return HitResult::Broken;
                }
                1.0
            }
            Element::Water => {
                self.burning = None;
                self.spread_done = false;
                1.0
            }
            Element::Earth => 2.0,
            Element::Air => {
                // Ветер раздувает пламя — сгорит быстрее.
                if let Some(t) = &mut self.burning {
                    *t += 1.0;
                }
                1.0
            }
        };
        self.hit_cd = HIT_COOLDOWN;
        self.hp -= dmg;
        if self.hp <= 0.0 { HitResult::Broken } else { HitResult::Damaged }
    }

    /// Течение времени. Возвращает true, когда предмет догорел.
    pub fn tick(&mut self, dt: f32) -> bool {
        self.hit_cd = (self.hit_cd - dt).max(0.0);
        if let Some(t) = &mut self.burning {
            *t += dt;
            return *t >= self.kind.burn_time();
        }
        false
    }
}

/// Предмет разрушен: кто, где и сгорел ли он.
#[derive(Message, Clone, Copy)]
pub struct PropBroken {
    entity: Entity,
    kind: PropKind,
    at: Vec3,
    scale: f32,
    burnt: bool,
    /// Откуда пришёл удар (дерево падает от него).
    from: Vec3,
}

/// Обломок: исчезает через `life` секунд.
#[derive(Component)]
pub struct Debris {
    life: f32,
    /// Исходный размер (у ствола — размер дерева).
    base: f32,
}

/// Место, где был предмет; через время он появится снова.
#[derive(Component)]
struct Respawn {
    kind: PropKind,
    scale: f32,
    t: f32,
}

#[derive(Resource)]
struct PropAssets {
    crate_mesh: Handle<Mesh>,
    barrel_mesh: Handle<Mesh>,
    trunk_mesh: Handle<Mesh>,
    canopy_mesh: Handle<Mesh>,
    stump_mesh: Handle<Mesh>,
    plank_mesh: Handle<Mesh>,
    stave_mesh: Handle<Mesh>,
    wood: Handle<ToonMaterial>,
    crate_mat: Handle<ToonMaterial>,
    barrel_mat: Handle<ToonMaterial>,
    oil_mat: Handle<ToonMaterial>,
    leaves: Handle<ToonMaterial>,
    leaves_dark: Handle<ToonMaterial>,
    charred: Handle<ToonMaterial>,
}

fn setup_prop_assets(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut toon: ResMut<Assets<ToonMaterial>>) {
    commands.insert_resource(PropAssets {
        crate_mesh: meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
        barrel_mesh: meshes.add(Cylinder::new(0.45, 1.1)),
        trunk_mesh: meshes.add(Cylinder::new(0.3, 3.4)),
        canopy_mesh: meshes.add(Sphere::new(1.0).mesh().ico(2).unwrap()),
        stump_mesh: meshes.add(Cylinder::new(0.34, 0.5)),
        plank_mesh: meshes.add(Cuboid::new(0.9, 0.08, 0.24)),
        stave_mesh: meshes.add(Cuboid::new(0.14, 1.0, 0.05)),
        wood: toon.add(toon_material(Color::srgb(0.45, 0.30, 0.18), 0.8)),
        crate_mat: toon.add(toon_material(Color::srgb(0.72, 0.52, 0.30), 0.8)),
        barrel_mat: toon.add(toon_material(Color::srgb(0.55, 0.36, 0.22), 0.7)),
        oil_mat: toon.add(toon_material(Color::srgb(0.80, 0.18, 0.12), 0.5)),
        leaves: toon.add(toon_material(Color::srgb(0.30, 0.62, 0.25), 0.9)),
        leaves_dark: toon.add(toon_material(Color::srgb(0.20, 0.48, 0.22), 0.9)),
        charred: toon.add(toon_material(Color::srgb(0.10, 0.08, 0.07), 0.9)),
    });
}

/// Генератор случайных чисел для расстановки (одинаковый при каждом запуске).
struct Lcg(u32);
impl Lcg {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.0 >> 8) as f32 / (1u32 << 24) as f32
    }
}

fn ground(p: Vec2) -> Vec3 {
    Vec3::new(p.x, terrain::height(p.x, p.y), p.y)
}

/// Расстановка: ящики и бочки в лагере и у старта, масляные бочки у травяного поля, роща деревьев.
fn spawn_props(mut commands: Commands, assets: Res<PropAssets>) {
    use crate::combat::enemy::CAMP_CENTER;
    use super::grass::FIELD_CENTER;
    let mut placed: Vec<(PropKind, Vec2, f32)> = Vec::new();
    // Лагерь: кольцо из ящиков и бочек.
    for i in 0..10 {
        let a = i as f32 / 10.0 * std::f32::consts::TAU;
        let kind = if i % 3 == 0 { PropKind::Barrel } else { PropKind::Crate };
        placed.push((kind, CAMP_CENTER + Vec2::from_angle(a) * 9.0, 1.0));
    }
    placed.push((PropKind::OilBarrel, CAMP_CENTER + Vec2::new(2.5, 2.0), 1.0));
    placed.push((PropKind::OilBarrel, CAMP_CENTER + Vec2::new(-3.0, 1.5), 1.0));
    // У старта: штабель ящиков и бочки — для пробы.
    for (x, z) in [(4.0, -7.0), (5.2, -7.0), (4.6, -5.8), (6.5, -8.5)] {
        placed.push((PropKind::Crate, Vec2::new(x, z), 1.0));
    }
    for (x, z) in [(-3.0, -6.0), (-2.0, -6.6)] {
        placed.push((PropKind::Barrel, Vec2::new(x, z), 1.0));
    }
    placed.push((PropKind::OilBarrel, Vec2::new(-5.0, -9.0), 1.0));
    // Масляные бочки на краю травяного поля — для огненных цепочек.
    for dx in [-14.0, 14.0] {
        placed.push((PropKind::OilBarrel, FIELD_CENTER + Vec2::new(dx, 0.0), 1.0));
    }
    // Роща: сетка 12 м со смещением, вокруг центра острова, без лагеря, поля и старта.
    let mut rng = Lcg(7);
    let step = 12.0;
    for gx in -30..=30 {
        for gz in -30..=30 {
            let p = Vec2::new(gx as f32 * step + (rng.next() - 0.5) * step, gz as f32 * step + (rng.next() - 0.5) * step);
            let roll = rng.next();
            let scale = 0.8 + rng.next() * 0.5;
            // Густота рощи: плавно меняется по острову.
            let dens = ((p.x * 0.011).sin() * (p.y * 0.013).cos() + 0.25).clamp(0.0, 1.0);
            if roll > dens * 0.55 {
                continue;
            }
            let h = terrain::height(p.x, p.y);
            let n = terrain::normal(p.x, p.y);
            let clear = p.length() > 14.0 && p.distance(CAMP_CENTER) > 14.0 && p.distance(FIELD_CENTER) > 20.0;
            if h > terrain::SEA_LEVEL + 1.5 && n.y > 0.8 && clear {
                placed.push((PropKind::Tree, p, scale));
            }
        }
    }
    for (kind, p, scale) in placed {
        spawn_prop(&mut commands, &assets, kind, ground(p), scale);
    }
}

fn spawn_prop(commands: &mut Commands, a: &PropAssets, kind: PropKind, at: Vec3, scale: f32) {
    let mut e = commands.spawn((Prop::new(kind, scale), RigidBody::Static, Transform::from_translation(at), Visibility::default()));
    match kind {
        PropKind::Crate => {
            e.with_children(|c| {
                c.spawn((Mesh3d(a.crate_mesh.clone()), MeshMaterial3d(a.crate_mat.clone()), Collider::cuboid(1.0, 1.0, 1.0), Transform::from_xyz(0.0, 0.5, 0.0)));
            });
        }
        PropKind::Barrel | PropKind::OilBarrel => {
            let mat = if kind == PropKind::OilBarrel { a.oil_mat.clone() } else { a.barrel_mat.clone() };
            e.with_children(|c| {
                c.spawn((Mesh3d(a.barrel_mesh.clone()), MeshMaterial3d(mat), Collider::cylinder(0.45, 1.1), Transform::from_xyz(0.0, 0.55, 0.0)));
            });
        }
        PropKind::Tree => {
            e.insert(Transform::from_translation(at).with_scale(Vec3::splat(scale)));
            e.with_children(|c| {
                c.spawn((Mesh3d(a.trunk_mesh.clone()), MeshMaterial3d(a.wood.clone()), Collider::cylinder(0.3, 3.4), Transform::from_xyz(0.0, 1.5, 0.0)));
                spawn_canopy(c, a, false);
            });
        }
    }
}

/// Крона: три шара разного оттенка. `on_trunk` — для упавшего ствола (координаты от его центра).
fn spawn_canopy(c: &mut ChildSpawnerCommands, a: &PropAssets, on_trunk: bool) {
    let base = if on_trunk { -1.5 } else { 0.0 };
    for (pos, s, dark) in [
        (Vec3::new(0.0, 3.9, 0.0), Vec3::new(1.7, 1.4, 1.7), false),
        (Vec3::new(0.6, 3.3, 0.4), Vec3::new(1.1, 0.95, 1.1), true),
        (Vec3::new(-0.5, 4.6, -0.3), Vec3::new(1.0, 0.9, 1.0), true),
    ] {
        let mat = if dark { a.leaves_dark.clone() } else { a.leaves.clone() };
        c.spawn((Mesh3d(a.canopy_mesh.clone()), MeshMaterial3d(mat), Transform::from_translation(pos + Vec3::Y * base).with_scale(s)));
    }
}

/// Попадания стихиями (удары героев, реакции, огонь от соседей).
fn prop_hits(
    mut areas: MessageReader<ElementArea>,
    mut props: Query<(Entity, &mut Prop, &Transform)>,
    mut debris: Query<(&Transform, &mut LinearVelocity), With<Debris>>,
    player: Query<&Transform, (With<Player>, Without<Prop>)>,
    mut broken: MessageWriter<PropBroken>,
    mut particles: MessageWriter<SpawnParticles>,
) {
    let from = player.single().map(|t| t.translation).unwrap_or_default();
    for a in areas.read() {
        for (e, mut p, tf) in &mut props {
            let d = (tf.translation - a.center).with_y(0.0).length();
            let dy = a.center.y - tf.translation.y;
            if d > a.radius + p.kind.radius() || dy < -2.0 || dy > p.kind.height() + 2.0 {
                continue;
            }
            let was_burning = p.burning.is_some();
            match p.hit(a.element) {
                HitResult::Nothing => {}
                HitResult::Damaged => {
                    particles.write(SpawnParticles::new(ParticleKind::Splinter, tf.translation + Vec3::Y * 0.6, 6, 0.4));
                    if was_burning && p.burning.is_none() {
                        particles.write(SpawnParticles::new(ParticleKind::Steam, tf.translation + Vec3::Y * 0.8, 12, 0.6));
                    }
                }
                HitResult::Broken => {
                    let burnt = p.burning.is_some() && a.element == Element::Fire && p.kind != PropKind::OilBarrel;
                    broken.write(PropBroken { entity: e, kind: p.kind, at: tf.translation, scale: p.scale, burnt, from });
                    p.hp = f32::NEG_INFINITY; // не ломать дважды
                    p.hit_cd = f32::INFINITY;
                }
            }
        }
        // Ветер расшвыривает обломки.
        if a.element == Element::Air {
            for (t, mut v) in &mut debris {
                let to = t.translation - a.center;
                if to.length() < a.radius + 1.5 {
                    v.0 += to.with_y(0.0).normalize_or_zero() * 7.0 + Vec3::Y * 4.0;
                }
            }
        }
    }
}

/// Горение: огонь, дым, перекидывание на соседей и траву, догорание.
fn tick_props(
    time: Res<Time>,
    mut props: Query<(Entity, &mut Prop, &Transform)>,
    mut areas: MessageWriter<ElementArea>,
    mut broken: MessageWriter<PropBroken>,
    mut particles: MessageWriter<SpawnParticles>,
) {
    let dt = time.delta_secs();
    for (e, mut p, tf) in &mut props {
        if p.hp == f32::NEG_INFINITY {
            continue;
        }
        let done = p.tick(dt);
        let Some(t) = p.burning else { continue };
        p.fx_timer -= dt;
        if p.fx_timer <= 0.0 {
            p.fx_timer = 0.08;
            let h = p.kind.height() * p.scale;
            particles.write(SpawnParticles::new(ParticleKind::Ember, tf.translation + Vec3::Y * h * 0.6, 4, 0.5 * p.scale));
            if t > 0.5 {
                particles.write(SpawnParticles::new(ParticleKind::Steam, tf.translation + Vec3::Y * h, 1, 0.3));
            }
        }
        if !p.spread_done && t >= FIRE_SPREAD_AFTER {
            p.spread_done = true;
            areas.write(ElementArea { center: tf.translation, radius: FIRE_SPREAD_RADIUS, element: Element::Fire, freezes_water: false });
        }
        if done {
            broken.write(PropBroken { entity: e, kind: p.kind, at: tf.translation, scale: p.scale, burnt: true, from: tf.translation - Vec3::X });
            p.hp = f32::NEG_INFINITY;
            p.hit_cd = f32::INFINITY;
        }
    }
}

fn rand_unit(seed: &mut u32) -> f32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 5;
    (*seed % 10_000) as f32 / 10_000.0
}

/// Разрушение: обломки, падающее дерево, взрыв масляной бочки.
#[allow(clippy::too_many_arguments)]
fn break_props(
    mut commands: Commands,
    mut msgs: MessageReader<PropBroken>,
    assets: Res<PropAssets>,
    debris: Query<(), With<Debris>>,
    enemies: Query<(Entity, &Transform), With<Enemy>>,
    mut damage: MessageWriter<Damage>,
    mut areas: MessageWriter<ElementArea>,
    mut particles: MessageWriter<SpawnParticles>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut fx_mats: ResMut<Assets<StandardMaterial>>,
    mut seed: Local<u32>,
) {
    if *seed == 0 {
        *seed = 12345;
    }
    let mut count = debris.iter().count();
    for b in msgs.read() {
        let Ok(mut ec) = commands.get_entity(b.entity) else { continue };
        ec.despawn();
        let room = count < MAX_DEBRIS;
        let spawn_piece = |commands: &mut Commands, mesh: Handle<Mesh>, mat: Handle<ToonMaterial>, collider: Collider, tf: Transform, vel: Vec3, spin: Vec3| {
            commands.spawn((
                Debris { life: DEBRIS_LIFE, base: 1.0 },
                RigidBody::Dynamic,
                collider,
                Mesh3d(mesh),
                MeshMaterial3d(mat),
                tf,
                LinearVelocity(vel),
                AngularVelocity(spin),
            ));
        };
        let wood_mat = |normal: &Handle<ToonMaterial>| if b.burnt { assets.charred.clone() } else { normal.clone() };
        match b.kind {
            PropKind::Crate => {
                particles.write(SpawnParticles::new(ParticleKind::Splinter, b.at + Vec3::Y * 0.5, 25, 0.6).swirl());
                if room {
                    for i in 0..8 {
                        let s: &mut u32 = &mut seed;
                        let off = Vec3::new(rand_unit(s) - 0.5, 0.2 + i as f32 * 0.1, rand_unit(s) - 0.5) * 0.9;
                        let vel = off.with_y(0.0).normalize_or_zero() * (2.0 + rand_unit(s) * 3.0) + Vec3::Y * (3.0 + rand_unit(s) * 3.0);
                        let spin = Vec3::new(rand_unit(s) - 0.5, rand_unit(s) - 0.5, rand_unit(s) - 0.5) * 10.0;
                        let tf = Transform::from_translation(b.at + off).with_rotation(Quat::from_rotation_y(rand_unit(s) * 6.28));
                        spawn_piece(&mut commands, assets.plank_mesh.clone(), wood_mat(&assets.crate_mat), Collider::cuboid(0.9, 0.08, 0.24), tf, vel, spin);
                        count += 1;
                    }
                }
            }
            PropKind::Barrel | PropKind::OilBarrel => {
                let oil = b.kind == PropKind::OilBarrel;
                let power = if oil { 9.0 } else { 3.0 };
                if oil {
                    // Взрыв: урон огнём вокруг, поджог травы и соседних предметов.
                    for (e, t) in &enemies {
                        if t.translation.distance(b.at) <= BLAST_RADIUS + 0.5 {
                            damage.write(Damage { target: e, amount: BLAST_DAMAGE, from: b.at, knockback: 5.0, element: Some(Element::Fire), gauge: 2.0, poison: 0.0 });
                        }
                    }
                    areas.write(ElementArea { center: b.at, radius: BLAST_RADIUS, element: Element::Fire, freezes_water: false });
                    spawn_burst_fx(&mut commands, &mut meshes, &mut fx_mats, b.at + Vec3::Y * 0.6, BLAST_RADIUS, Color::srgb(1.0, 0.45, 0.1), 0.45);
                    particles.write(SpawnParticles::new(ParticleKind::Ember, b.at + Vec3::Y * 0.6, 120, 1.5).swirl());
                    particles.write(SpawnParticles::new(ParticleKind::Steam, b.at + Vec3::Y * 1.0, 25, 1.5));
                } else {
                    particles.write(SpawnParticles::new(ParticleKind::Splinter, b.at + Vec3::Y * 0.5, 20, 0.5).swirl());
                }
                if room {
                    let mat = if oil { assets.oil_mat.clone() } else { wood_mat(&assets.barrel_mat) };
                    for i in 0..8 {
                        let s: &mut u32 = &mut seed;
                        let a = i as f32 / 8.0 * std::f32::consts::TAU;
                        let out = Vec3::new(a.cos(), 0.0, a.sin());
                        let tf = Transform::from_translation(b.at + out * 0.42 + Vec3::Y * 0.55).looking_to(out, Vec3::Y);
                        let vel = out * power * (0.7 + rand_unit(s) * 0.6) + Vec3::Y * power * (0.5 + rand_unit(s) * 0.5);
                        let spin = Vec3::new(rand_unit(s) - 0.5, rand_unit(s) - 0.5, rand_unit(s) - 0.5) * 12.0;
                        spawn_piece(&mut commands, assets.stave_mesh.clone(), mat.clone(), Collider::cuboid(0.14, 1.0, 0.05), tf, vel, spin);
                        count += 1;
                    }
                }
            }
            PropKind::Tree => {
                // Пень остаётся, ствол с кроной падает от удара.
                let leaf_kind = if b.burnt { ParticleKind::Ember } else { ParticleKind::Leaf };
                particles.write(SpawnParticles::new(leaf_kind, b.at + Vec3::Y * 4.0 * b.scale, 40, 2.0 * b.scale).swirl());
                particles.write(SpawnParticles::new(ParticleKind::Splinter, b.at + Vec3::Y * 0.6, 15, 0.4));
                let away = (b.at - b.from).with_y(0.0).normalize_or(Vec3::X);
                let tf = Transform::from_translation(b.at + Vec3::Y * (0.5 + 1.7) * b.scale).with_scale(Vec3::splat(b.scale));
                let trunk_mat = wood_mat(&assets.wood);
                let mut trunk = commands.spawn((
                    Debris { life: DEBRIS_LIFE + 2.0, base: b.scale },
                    RigidBody::Dynamic,
                    Collider::cylinder(0.3, 3.4),
                    Mesh3d(assets.trunk_mesh.clone()),
                    MeshMaterial3d(trunk_mat),
                    tf,
                    LinearVelocity(away * 1.0 + Vec3::Y * 0.5),
                    AngularVelocity(Vec3::Y.cross(away) * 1.3),
                ));
                if !b.burnt {
                    // Крона — дочерние меши ствола, падают вместе с ним.
                    trunk.with_children(|c| spawn_canopy(c, &assets, true));
                }
                count += 1;
            }
        }
        // Метка для повторного появления (у дерева — с пнём).
        let mut r = commands.spawn((Respawn { kind: b.kind, scale: b.scale, t: RESPAWN_TIME }, Transform::from_translation(b.at), Visibility::default()));
        if b.kind == PropKind::Tree {
            let stump_mat = wood_mat(&assets.wood);
            let s = b.scale;
            r.with_children(|c| {
                c.spawn((Mesh3d(assets.stump_mesh.clone()), MeshMaterial3d(stump_mat), Transform::from_xyz(0.0, 0.25 * s, 0.0).with_scale(Vec3::splat(s))));
            });
        }
    }
}

/// Обломки исчезают: в последнюю секунду уменьшаются.
fn debris_life(mut commands: Commands, time: Res<Time>, mut q: Query<(Entity, &mut Debris, &mut Transform)>, mut log_t: Local<f32>) {
    if std::env::var("SKYREALM_DEMO_BREAK").is_ok() {
        *log_t -= time.delta_secs();
        if *log_t <= 0.0 && !q.is_empty() {
            *log_t = 0.5;
            let s: Vec<String> = q.iter().take(3).map(|(_, _, t)| {
                let p = t.translation;
                format!("({:.1},{:.1},{:.1}) земля {:.1}", p.x, p.y, p.z, terrain::height(p.x, p.z))
            }).collect();
            info!("обломков: {}, примеры: {:?}", q.iter().count(), s);
        }
    }
    for (e, mut d, mut tf) in &mut q {
        d.life -= time.delta_secs();
        if d.life < 1.0 {
            tf.scale = Vec3::splat(d.base * d.life.clamp(0.01, 1.0));
        }
        if d.life <= 0.0 {
            commands.entity(e).despawn();
        }
    }
}

/// Предмет вырастает/появляется снова, когда игрок отошёл.
fn respawn_props(
    mut commands: Commands,
    time: Res<Time>,
    assets: Res<PropAssets>,
    mut q: Query<(Entity, &mut Respawn, &Transform)>,
    player: Query<&Transform, (With<Player>, Without<Respawn>)>,
) {
    let pp = player.single().map(|t| t.translation).unwrap_or(Vec3::splat(1e6));
    for (e, mut r, tf) in &mut q {
        r.t -= time.delta_secs();
        if r.t <= 0.0 && tf.translation.distance(pp) > 15.0 {
            commands.entity(e).despawn();
            spawn_prop(&mut commands, &assets, r.kind, tf.translation, r.scale);
        }
    }
}

/// Для проверок: `SKYREALM_DEMO_BREAK=1` — когда мир достроится, разбить ящики у старта и взорвать масляную бочку.
fn demo_break(
    time: Res<Time>,
    streamer: Res<super::streaming::TerrainStreamer>,
    mut done: Local<bool>,
    mut areas: MessageWriter<ElementArea>,
) {
    if *done || std::env::var("SKYREALM_DEMO_BREAK").is_err() {
        return;
    }
    // Ждём, пока мир достроится (как и автоснимок).
    let (shown, pending) = streamer.stats();
    if !((time.elapsed_secs() > 3.0 && shown > 0 && pending == 0) || time.elapsed_secs() > 120.0) {
        return;
    }
    *done = true;
    areas.write(ElementArea { center: ground(Vec2::new(4.8, -6.8)), radius: 1.6, element: Element::Earth, freezes_water: false });
    areas.write(ElementArea { center: ground(Vec2::new(-5.0, -9.0)), radius: 0.5, element: Element::Fire, freezes_water: false });
}

/// Игрок не проходит сквозь ящики, бочки и стволы.
fn push_player(props: Query<(&Prop, &Transform)>, mut player: Query<&mut Transform, (With<Player>, Without<Prop>)>) {
    let Ok(mut pt) = player.single_mut() else { return };
    const PLAYER_R: f32 = 0.4;
    for (p, tf) in &props {
        if p.hp == f32::NEG_INFINITY {
            continue;
        }
        let r = p.kind.radius() * if p.kind == PropKind::Tree { p.scale } else { 1.0 } + PLAYER_R;
        let to = (pt.translation - tf.translation).with_y(0.0);
        let d = to.length();
        // Ноги игрока ~0.9 м ниже центра: сверху на предмет можно запрыгнуть.
        let feet = pt.translation.y - 0.9;
        if d >= r || feet > tf.translation.y + p.kind.height() * p.scale.min(1.0) - 0.05 {
            continue;
        }
        let dir = if d > 1e-3 { to / d } else { Vec3::X };
        pt.translation += dir * (r - d);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crate_breaks_after_two_hits() {
        let mut p = Prop::new(PropKind::Crate, 1.0);
        assert_eq!(p.hit(Element::Water), HitResult::Damaged);
        // Повторный удар в тот же миг не считается.
        assert_eq!(p.hit(Element::Water), HitResult::Nothing);
        p.tick(0.2);
        assert_eq!(p.hit(Element::Water), HitResult::Broken);
        // Земля бьёт вдвое сильнее.
        let mut p = Prop::new(PropKind::Crate, 1.0);
        assert_eq!(p.hit(Element::Earth), HitResult::Broken);
    }

    #[test]
    fn fire_burns_water_extinguishes_oil_explodes() {
        let mut tree = Prop::new(PropKind::Tree, 1.0);
        tree.hit(Element::Fire);
        assert!(tree.burning.is_some());
        tree.tick(1.0);
        tree.hit(Element::Water);
        assert!(tree.burning.is_none(), "вода не потушила");
        // Без воды дерево догорает.
        let mut tree = Prop::new(PropKind::Tree, 1.0);
        tree.hit(Element::Fire);
        let mut done = false;
        for _ in 0..(60 * 8) {
            done |= tree.tick(1.0 / 60.0);
        }
        assert!(done, "дерево не сгорело");
        // Масляная бочка взрывается от огня сразу.
        let mut oil = Prop::new(PropKind::OilBarrel, 1.0);
        assert_eq!(oil.hit(Element::Fire), HitResult::Broken);
    }
}
