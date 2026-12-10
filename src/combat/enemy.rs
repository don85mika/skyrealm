//! Враги: простой ИИ (покой → погоня → замах → удар → отдых), заметный замах,
//! отбрасывание и короткое оглушение от ударов, полоска здоровья над головой.
//! Лагерь из четырёх врагов возрождается через несколько секунд после зачистки.

use super::party::{MAX_ENERGY, Party};
use super::{CombatSet, Damage, Health};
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
                (enemy_look, health_bars, dying).after(CombatSet::Resolve),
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
const STAGGER: f32 = 0.3;
const RESPAWN_DELAY: f32 = 8.0;
/// Центр лагеря врагов (рядом с точкой старта).
pub const CAMP_CENTER: Vec2 = Vec2::new(8.0, -32.0);
const BASE_COLOR: Color = Color::srgb(0.55, 0.35, 0.65);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum EnemyState {
    Idle,
    Chase,
    Windup(f32),
    Recover(f32),
    Stagger(f32),
}

#[derive(Component)]
pub struct Enemy {
    pub state: EnemyState,
    /// Остаток вспышки после попадания.
    flash: f32,
    /// Отбрасывание: скорость, затухает.
    push: Vec3,
    material: Handle<ToonMaterial>,
    home: Vec3,
}

impl Enemy {
    pub fn new(home: Vec3, material: Handle<ToonMaterial>) -> Self {
        Self { state: EnemyState::Idle, flash: 0.0, push: Vec3::ZERO, material, home }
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
) {
    let pos = Vec3::new(at.x, ground_center(at.x, at.y), at.y);
    let material = toon.add(toon_material(BASE_COLOR, 0.7));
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
            Name::new("Враг"),
            Enemy::new(pos, material.clone()),
            Health::new(ENEMY_HP),
            Transform::from_translation(pos),
            Visibility::default(),
        ))
        .with_children(|p| {
            p.spawn((Mesh3d(meshes.add(Capsule3d::new(0.5, 0.8))), MeshMaterial3d(material)));
            p.spawn((Mesh3d(meshes.add(Capsule3d::new(0.55, 0.8))), MeshMaterial3d(outline)));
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
        for off in [Vec2::new(0.0, 0.0), Vec2::new(3.0, 1.0), Vec2::new(-2.0, 3.0), Vec2::new(1.5, -3.0)] {
            spawn_enemy(&mut commands, &mut meshes, &mut toon, &mut mats, CAMP_CENTER + off);
        }
    }
}

pub(crate) fn enemy_ai(
    time: Res<Time>,
    player: Query<(Entity, &Transform), (With<Player>, Without<Enemy>)>,
    mut enemies: Query<(&mut Enemy, &mut Transform), Without<Dying>>,
    mut damage: MessageWriter<Damage>,
) {
    let dt = time.delta_secs();
    let Ok((pe, pt)) = player.single() else { return };
    // Расталкивание, чтобы враги не сливались в одну точку.
    let positions: Vec<Vec3> = enemies.iter().map(|(_, t)| t.translation).collect();

    for (mut e, mut tf) in &mut enemies {
        let to_player = (pt.translation - tf.translation).with_y(0.0);
        let dist = to_player.length();
        let mut step = Vec3::ZERO;

        e.state = match e.state {
            EnemyState::Idle if dist < AGGRO_RANGE => EnemyState::Chase,
            EnemyState::Idle => {
                // Возвращаемся домой.
                let home = (e.home - tf.translation).with_y(0.0);
                if home.length() > 1.0 {
                    step = home.normalize() * CHASE_SPEED * 0.6 * dt;
                }
                EnemyState::Idle
            }
            EnemyState::Chase if dist > AGGRO_RANGE * 1.5 => EnemyState::Idle,
            EnemyState::Chase if dist < ATTACK_RANGE => EnemyState::Windup(0.0),
            EnemyState::Chase => {
                step = to_player.normalize_or_zero() * CHASE_SPEED * dt;
                EnemyState::Chase
            }
            EnemyState::Windup(t) => {
                let t = t + dt;
                if t >= WINDUP {
                    if dist < STRIKE_REACH {
                        damage.write(Damage { target: pe, amount: STRIKE_DAMAGE, from: tf.translation, knockback: 0.0 });
                    }
                    EnemyState::Recover(0.0)
                } else {
                    EnemyState::Windup(t)
                }
            }
            EnemyState::Recover(t) => {
                if t + dt >= RECOVER { EnemyState::Chase } else { EnemyState::Recover(t + dt) }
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
        if dist > 0.1 && !matches!(e.state, EnemyState::Idle) {
            tf.look_to(to_player.normalize(), Vec3::Y);
        }
        e.flash = (e.flash - dt).max(0.0);
    }
}

pub(crate) fn damage_enemies(
    mut commands: Commands,
    mut msgs: MessageReader<Damage>,
    mut enemies: Query<(&mut Enemy, &mut Health, &Transform), Without<Dying>>,
    mut party: ResMut<Party>,
) {
    for d in msgs.read() {
        let Ok((mut e, mut hp, tf)) = enemies.get_mut(d.target) else { continue };
        hp.current = (hp.current - d.amount).max(0.0);
        e.flash = 0.12;
        let away = (tf.translation - d.from).with_y(0.0).normalize_or_zero();
        e.push += away * d.knockback * 6.0;
        // Замах не прерывается обычными ударами — его нужно переждать или уклониться.
        if !matches!(e.state, EnemyState::Windup(_)) {
            e.state = EnemyState::Stagger(0.0);
        }
        if hp.current <= 0.0 {
            commands.entity(d.target).insert(Dying(0.0));
            let m = party.current_mut();
            m.energy = (m.energy + 10.0).min(MAX_ENERGY);
        }
    }
}

/// Цвет врага: вспышка при попадании, покраснение во время замаха.
fn enemy_look(q: Query<&Enemy>, mut mats: ResMut<Assets<ToonMaterial>>) {
    for e in &q {
        let color = if e.flash > 0.0 {
            Color::WHITE
        } else if let EnemyState::Windup(t) = e.state {
            BASE_COLOR.mix(&Color::srgb(1.0, 0.15, 0.1), (t / WINDUP).powf(0.5))
        } else {
            BASE_COLOR
        };
        if let Some(mut m) = mats.get_mut(&e.material) {
            if m.base.base_color != color {
                m.base.base_color = color;
            }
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
