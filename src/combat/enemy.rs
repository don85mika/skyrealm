//! Враги: простой ИИ (покой → погоня → замах → удар → отдых), заметный замах,
//! отбрасывание и короткое оглушение от ударов, полоска здоровья над головой.
//! Лагерь из четырёх врагов возрождается через несколько секунд после зачистки.

use super::data::Element;
use super::party::{MAX_ENERGY, Party};
use super::{CombatSet, Damage, Health};
use crate::elements::{Auras, ReactionEvent};
use crate::vfx::{ParticleKind, SpawnParticles};
use crate::player::{Player, ground_center, is_deep_water};
use crate::render::toon::{ToonMaterial, toon_material};
use bevy::prelude::*;

pub struct EnemyPlugin;

impl Plugin for EnemyPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Camp>()
            .add_systems(Update, (
                (respawn_camp, enemy_ai).chain().in_set(CombatSet::Act),
                damage_enemies.in_set(CombatSet::Resolve),
                (enemy_look, health_bars, dying, aura_particles).after(CombatSet::Resolve),
            ));
    }
}

const ENEMY_HP: f32 = 450.0;
const AGGRO_RANGE: f32 = 18.0;
const CHASE_SPEED: f32 = 3.2;
const ATTACK_RANGE: f32 = 1.9;
/// Длительность замаха: враг заметно краснеет — время, чтобы уклониться.
pub const WINDUP: f32 = 0.9;
const STRIKE_REACH: f32 = 2.5;
const STRIKE_DAMAGE: f32 = 90.0;
const RECOVER: f32 = 1.1;
/// Урон яда за один тик (тик — раз в 0,5 с).
const POISON_TICK: f32 = 14.0;
const STAGGER: f32 = 0.3;
const RESPAWN_DELAY: f32 = 8.0;
/// Центр лагеря врагов (рядом с точкой старта).
pub const CAMP_CENTER: Vec2 = Vec2::new(8.0, -32.0);
const BASE_COLOR: Color = Color::srgb(0.55, 0.35, 0.65);
const GUARDIAN_COLOR: Color = Color::srgb(0.55, 0.50, 0.45);
const GUARDIAN_HP: f32 = 900.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum EnemyState {
    Idle,
    Chase,
    Windup(f32),
    Recover(f32),
    Stagger(f32),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EnemyKind {
    /// Обычный рогатый враг.
    Grunt,
    /// Каменный страж: прочнее, медленнее, всегда носит ауру земли.
    Guardian,
}

#[derive(Component)]
pub struct Enemy {
    pub state: EnemyState,
    pub kind: EnemyKind,
    /// Заморожен (реакция «лёд»): не двигается и не атакует.
    pub frozen: f32,
    /// Замедлен (реакция «грязь»).
    pub slow: f32,
    /// Ослеплён паром: теряет цель.
    pub blind: f32,
    /// «Ядовитый сквозняк» (ульта Морриган): урон каждые полсекунды.
    pub poison: f32,
    poison_tick: f32,
    particle_timer: f32,
    /// Остаток вспышки после попадания.
    flash: f32,
    /// Отбрасывание: скорость, затухает.
    push: Vec3,
    material: Handle<ToonMaterial>,
    home: Vec3,
}

impl Enemy {
    #[cfg(test)]
    pub fn new(home: Vec3, material: Handle<ToonMaterial>) -> Self {
        Self::of_kind(EnemyKind::Grunt, home, material)
    }
    pub fn of_kind(kind: EnemyKind, home: Vec3, material: Handle<ToonMaterial>) -> Self {
        Self {
            state: EnemyState::Idle,
            kind,
            frozen: 0.0,
            slow: 0.0,
            blind: 0.0,
            poison: 0.0,
            poison_tick: 0.0,
            particle_timer: 0.0,
            flash: 0.0,
            push: Vec3::ZERO,
            material,
            home,
        }
    }
    fn base_color(&self) -> Color {
        match self.kind {
            EnemyKind::Grunt => BASE_COLOR,
            EnemyKind::Guardian => GUARDIAN_COLOR,
        }
    }
}

#[derive(Component)]
struct HealthBar;

#[derive(Component)]
pub(crate) struct Dying(f32);

#[derive(Resource, Default)]
struct Camp {
    /// Отсчёт до возрождения лагеря; None — лагерь стоит.
    timer: Option<f32>,
    spawned: bool,
}

fn spawn_enemy(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    toon: &mut Assets<ToonMaterial>,
    mats: &mut Assets<StandardMaterial>,
    at: Vec2,
    kind: EnemyKind,
) {
    let pos = Vec3::new(at.x, ground_center(at.x, at.y), at.y);
    let guardian = kind == EnemyKind::Guardian;
    let material = toon.add(toon_material(if guardian { GUARDIAN_COLOR } else { BASE_COLOR }, 0.7));
    let outline = mats.add(StandardMaterial {
        base_color: Color::srgb(0.1, 0.06, 0.1),
        unlit: true,
        cull_mode: Some(bevy::render::render_resource::Face::Front),
        ..default()
    });
    let bar = mats.add(StandardMaterial {
        base_color: Color::srgb(0.95, 0.25, 0.25),
        unlit: true,
        cull_mode: None,
        ..default()
    });
    commands
        .spawn((
            Name::new(if guardian { "Каменный страж" } else { "Враг" }),
            Enemy::of_kind(kind, pos, material.clone()),
            Health::new(if guardian { GUARDIAN_HP } else { ENEMY_HP }),
            if guardian { Auras::with_permanent(Element::Earth) } else { Auras::default() },
            Transform::from_translation(pos).with_scale(Vec3::splat(if guardian { 1.3 } else { 1.0 })),
            Visibility::default(),
        ))
        .with_children(|p| {
            p.spawn((Mesh3d(meshes.add(Capsule3d::new(0.5, 0.8))), MeshMaterial3d(material)));
            p.spawn((Mesh3d(meshes.add(Capsule3d::new(0.55, 0.8))), MeshMaterial3d(outline)));
            if guardian {
                // Каменные наплечники.
                for x in [-0.55f32, 0.55] {
                    p.spawn((
                        Mesh3d(meshes.add(Cuboid::new(0.4, 0.35, 0.5))),
                        MeshMaterial3d(toon.add(toon_material(Color::srgb(0.42, 0.38, 0.34), 0.9))),
                        Transform::from_xyz(x, 0.45, 0.0).with_rotation(Quat::from_rotation_z(x.signum() * -0.3)),
                    ));
                }
            }
            // Рога, чтобы враг читался силуэтом.
            for x in [-0.25f32, 0.25] {
                p.spawn((
                    Mesh3d(meshes.add(Cone::new(0.12, 0.4))),
                    MeshMaterial3d(toon.add(toon_material(Color::srgb(0.9, 0.85, 0.75), 0.5))),
                    Transform::from_xyz(x, 0.95, -0.1),
                ));
            }
            p.spawn((
                HealthBar,
                Mesh3d(meshes.add(Rectangle::new(1.0, 0.1))),
                MeshMaterial3d(bar),
                Transform::from_xyz(0.0, 1.6, 0.0),
            ));
        });
}

fn respawn_camp(
    mut commands: Commands,
    time: Res<Time>,
    mut camp: ResMut<Camp>,
    enemies: Query<(), With<Enemy>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut toon: ResMut<Assets<ToonMaterial>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    let alive = enemies.iter().count();
    let spawn_now = match (camp.spawned, camp.timer) {
        (false, _) => true,
        (true, None) if alive == 0 => {
            camp.timer = Some(RESPAWN_DELAY);
            false
        }
        (true, Some(t)) => {
            let t = t - time.delta_secs();
            camp.timer = Some(t);
            t <= 0.0
        }
        _ => false,
    };
    if spawn_now {
        camp.spawned = true;
        camp.timer = None;
        for (off, kind) in [
            (Vec2::new(0.0, 0.0), EnemyKind::Grunt),
            (Vec2::new(3.0, 1.0), EnemyKind::Grunt),
            (Vec2::new(-2.0, 3.0), EnemyKind::Grunt),
            (Vec2::new(1.5, -3.5), EnemyKind::Guardian),
        ] {
            spawn_enemy(&mut commands, &mut meshes, &mut toon, &mut mats, CAMP_CENTER + off, kind);
        }
    }
}

pub(crate) fn enemy_ai(
    time: Res<Time>,
    player: Query<(Entity, &Transform), (With<Player>, Without<Enemy>)>,
    mut enemies: Query<(Entity, &mut Enemy, &mut Transform), Without<Dying>>,
    mut damage: MessageWriter<Damage>,
) {
    let dt = time.delta_secs();
    let Ok((pe, pt)) = player.single() else { return };
    // Расталкивание, чтобы враги не сливались в одну точку.
    let positions: Vec<Vec3> = enemies.iter().map(|(_, _, t)| t.translation).collect();

    for (me, mut e, mut tf) in &mut enemies {
        e.flash = (e.flash - dt).max(0.0);
        if e.poison > 0.0 {
            e.poison = (e.poison - dt).max(0.0);
            e.poison_tick -= dt;
            if e.poison_tick <= 0.0 {
                e.poison_tick = 0.5;
                damage.write(Damage { target: me, amount: POISON_TICK, from: tf.translation, knockback: 0.0, element: None, gauge: 0.0, poison: 0.0 });
            }
        }
        e.slow = (e.slow - dt).max(0.0);
        e.blind = (e.blind - dt).max(0.0);
        if e.frozen > 0.0 {
            // Заморожен: стоит на месте, замах сброшен.
            e.frozen = (e.frozen - dt).max(0.0);
            if matches!(e.state, EnemyState::Windup(_)) {
                e.state = EnemyState::Recover(0.0);
            }
            continue;
        }
        let to_player = (pt.translation - tf.translation).with_y(0.0);
        // Ослеплённый паром враг не видит игрока.
        let dist = if e.blind > 0.0 { f32::MAX } else { to_player.length() };
        let mut step = Vec3::ZERO;
        let kind_speed = if e.kind == EnemyKind::Guardian { 0.7 } else { 1.0 };
        let slow = if e.slow > 0.0 { 0.35 } else { 1.0 } * kind_speed;
        let dt_ai = dt * if e.slow > 0.0 { 0.6 } else { 1.0 };

        e.state = match e.state {
            EnemyState::Idle if dist < AGGRO_RANGE => EnemyState::Chase,
            EnemyState::Idle => {
                // Возвращаемся домой.
                let home = (e.home - tf.translation).with_y(0.0);
                if home.length() > 1.0 {
                    step = home.normalize() * CHASE_SPEED * 0.6 * slow * dt;
                }
                EnemyState::Idle
            }
            EnemyState::Chase if dist > AGGRO_RANGE * 1.5 => EnemyState::Idle,
            EnemyState::Windup(_) if dist == f32::MAX => EnemyState::Idle,
            EnemyState::Chase if dist < ATTACK_RANGE => EnemyState::Windup(0.0),
            EnemyState::Chase => {
                step = to_player.normalize_or_zero() * CHASE_SPEED * slow * dt;
                EnemyState::Chase
            }
            EnemyState::Windup(t) => {
                let t = t + dt_ai;
                if t >= WINDUP {
                    if dist < STRIKE_REACH {
                        damage.write(Damage { target: pe, amount: STRIKE_DAMAGE, from: tf.translation, knockback: 0.0, element: None, gauge: 0.0, poison: 0.0 });
                    }
                    EnemyState::Recover(0.0)
                } else {
                    EnemyState::Windup(t)
                }
            }
            EnemyState::Recover(t) => {
                if t + dt_ai >= RECOVER { EnemyState::Chase } else { EnemyState::Recover(t + dt_ai) }
            }
            EnemyState::Stagger(t) => {
                if t + dt >= STAGGER { EnemyState::Chase } else { EnemyState::Stagger(t + dt) }
            }
        };

        for p in &positions {
            let d = (tf.translation - *p).with_y(0.0);
            let l = d.length();
            if l > 0.01 && l < 1.2 {
                step += d / l * (1.2 - l) * 0.5;
            }
        }
        step += e.push * dt;
        e.push *= (1.0 - 6.0 * dt).max(0.0);

        let next = tf.translation + step;
        if !is_deep_water(next.x, next.z) {
            tf.translation.x = next.x;
            tf.translation.z = next.z;
        }
        tf.translation.y = ground_center(tf.translation.x, tf.translation.z) + 0.1;
        if dist > 0.1 && dist < f32::MAX && !matches!(e.state, EnemyState::Idle) {
            tf.look_to(to_player.normalize(), Vec3::Y);
        }
    }
}

pub(crate) fn damage_enemies(
    mut commands: Commands,
    mut msgs: MessageReader<Damage>,
    mut enemies: Query<(&mut Enemy, &mut Health, &Transform, &mut Auras), Without<Dying>>,
    mut party: ResMut<Party>,
    mut reactions: MessageWriter<ReactionEvent>,
    mut particles: MessageWriter<SpawnParticles>,
) {
    for d in msgs.read() {
        let Ok((mut e, mut hp, tf, mut auras)) = enemies.get_mut(d.target) else { continue };
        let mut amount = d.amount;
        if let Some(el) = d.element {
            if let Some(r) = auras.apply(el, d.gauge) {
                amount *= r.damage_mult();
                reactions.write(ReactionEvent { reaction: r, target: d.target, at: tf.translation });
            }
            particles.write(SpawnParticles::new(ParticleKind::of_element(el), tf.translation + Vec3::Y * 0.3, 8, 0.4));
        }
        // Замороженный враг получает больше урона.
        if e.frozen > 0.0 {
            amount *= 1.3;
        }
        e.poison = e.poison.max(d.poison);
        hp.current = (hp.current - amount).max(0.0);
        e.flash = 0.12;
        let away = (tf.translation - d.from).with_y(0.0).normalize_or_zero();
        e.push += away * d.knockback * 6.0;
        // Замах не прерывается обычными ударами — его нужно переждать или уклониться.
        // Страж слишком тяжёлый, чтобы его оглушали обычные удары.
        // Яд, лава и прочий урон без удара не оглушают.
        let is_blow = d.knockback != 0.0 || d.element.is_some();
        if is_blow && !matches!(e.state, EnemyState::Windup(_)) && e.kind != EnemyKind::Guardian {
            e.state = EnemyState::Stagger(0.0);
        }
        if hp.current <= 0.0 {
            commands.entity(d.target).insert(Dying(0.0));
            let m = party.current_mut();
            m.energy = (m.energy + 10.0).min(MAX_ENERGY);
        }
    }
}

/// Внешний вид врага, слоями:
/// базовый цвет (вспышка при попадании, покраснение на замахе) +
/// оверлей A — аура стихии (светящийся ободок) +
/// оверлей B — состояние (ледяная корка, грязь).
fn enemy_look(q: Query<(&Enemy, &Auras)>, mut mats: ResMut<Assets<ToonMaterial>>) {
    for (e, auras) in &q {
        let base = e.base_color();
        let color = if e.flash > 0.0 {
            Color::WHITE
        } else if let EnemyState::Windup(t) = e.state {
            base.mix(&Color::srgb(1.0, 0.15, 0.1), (t / WINDUP).powf(0.5))
        } else {
            base
        };
        let overlay_a = auras
            .strongest()
            .map(|(el, g)| {
                let c = el.glow();
                Vec4::new(c.red, c.green, c.blue, (0.5 + g * 0.5).min(1.0))
            })
            .unwrap_or(Vec4::ZERO);
        let overlay_b = if e.frozen > 0.0 {
            Vec4::new(0.75, 0.92, 1.0, 0.75)
        } else if e.slow > 0.0 {
            Vec4::new(0.35, 0.25, 0.15, 0.55)
        } else if e.poison > 0.0 {
            Vec4::new(0.35, 0.12, 0.45, 0.6)
        } else {
            Vec4::ZERO
        };
        let Some(m) = mats.get(&e.material) else { continue };
        if m.base.base_color == color && m.extension.overlay_a == overlay_a && m.extension.overlay_b == overlay_b {
            continue;
        }
        if let Some(mut m) = mats.get_mut(&e.material) {
            m.base.base_color = color;
            m.extension.overlay_a = overlay_a;
            m.extension.overlay_b = overlay_b;
        }
    }
}

/// Частицы аур: искры у горящих, капли у мокрых, вихрики у «воздушных», пыль у земляных.
fn aura_particles(
    time: Res<Time>,
    mut q: Query<(&mut Enemy, &Auras, &Transform)>,
    mut particles: MessageWriter<SpawnParticles>,
) {
    for (mut e, auras, tf) in &mut q {
        e.particle_timer -= time.delta_secs();
        if e.particle_timer > 0.0 {
            continue;
        }
        e.particle_timer = 0.12;
        for (el, _) in &auras.slots {
            particles.write(SpawnParticles::new(ParticleKind::of_element(*el), tf.translation + Vec3::Y * 0.4, 2, 0.6));
        }
        if e.poison > 0.0 {
            particles.write(SpawnParticles::new(ParticleKind::Venom, tf.translation + Vec3::Y * 0.4, 2, 0.6));
        }
        if e.frozen > 0.0 {
            particles.write(SpawnParticles::new(ParticleKind::Frost, tf.translation + Vec3::Y * 0.4, 2, 0.6));
        }
    }
}

/// Полоска здоровья: ширина по здоровью, всегда повёрнута к камере.
fn health_bars(
    enemies: Query<(&Health, &Transform, &Children), With<Enemy>>,
    mut bars: Query<&mut Transform, (With<HealthBar>, Without<Enemy>, Without<Camera3d>)>,
    camera: Query<&Transform, (With<Camera3d>, Without<Enemy>, Without<HealthBar>)>,
) {
    let Ok(cam) = camera.single() else { return };
    for (hp, tf, children) in &enemies {
        for c in children.iter() {
            if let Ok(mut b) = bars.get_mut(c) {
                b.scale.x = (hp.current / hp.max).max(0.001);
                b.rotation = tf.rotation.inverse() * cam.rotation;
            }
        }
    }
}

fn dying(mut commands: Commands, time: Res<Time>, mut q: Query<(Entity, &mut Dying, &mut Transform)>) {
    for (e, mut d, mut tf) in &mut q {
        d.0 += time.delta_secs();
        tf.scale = Vec3::splat((1.0 - d.0 / 0.4).max(0.01));
        if d.0 >= 0.4 {
            commands.entity(e).despawn();
        }
    }
}
