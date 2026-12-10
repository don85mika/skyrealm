//! Действия игрока в бою: цепочка обычных атак, уклонение, навык (E), ульта (Q).
//!
//! ЛКМ — атака (повторное нажатие во время удара продолжает комбо),
//! ПКМ — уклонение с неуязвимостью, E — навык, Q — ульта (нужна энергия).

use super::enemy::Enemy;
use super::fx::{spawn_burst_fx, spawn_earth_spikes, spawn_ground_cracks};
use crate::vfx::{ParticleKind, SpawnParticles};
use super::party::{MAX_ENERGY, Party};
use super::data::{Element, Kit};
use super::forms::{self, Form, Shapeshift};
use super::{CombatSet, Damage};
use crate::elements::ElementArea;
use crate::camera::OrbitCamera;
use crate::player::{MoveMode, Player};
use crate::render::toon::{ToonMaterial, toon_material};
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};

pub struct ActionsPlugin;

impl Plugin for ActionsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PostStartup, spawn_weapon)
            .add_systems(Update, (player_actions.in_set(CombatSet::Act), animate_weapon));
    }
}

const DODGE_TIME: f32 = 0.3;
const DODGE_SPEED: f32 = 18.0;
const SKILL_TIME: f32 = 0.5;
const BURST_TIME: f32 = 0.8;
/// Дальность автонаведения: в начале удара персонаж разворачивается к ближайшему врагу.
const AUTO_AIM_RANGE: f32 = 7.0;
/// Энергия за каждый попавший обычный удар.
const ENERGY_PER_HIT: f32 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Idle,
    Attack { step: usize, t: f32, hit: bool, queued: bool },
    Dodge { t: f32 },
    Skill { t: f32, hit: bool },
    Burst { t: f32, hit: bool },
}

#[derive(Component)]
pub struct Combat {
    pub action: Action,
}

/// Шарнир оружия у плеча; его поворот — анимация удара.
#[derive(Component)]
pub struct WeaponPivot;

/// Само оружие (вытянутый брусок). Длина и цвет — из данных героя.
#[derive(Component)]
pub struct WeaponBlade;

/// Светящийся наконечник двустороннего посоха; число — направление (+1 / −1).
#[derive(Component)]
pub struct WeaponTip(pub f32);

fn spawn_weapon(
    mut commands: Commands,
    player: Query<Entity, With<Player>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<ToonMaterial>>,
    mut std_mats: ResMut<Assets<StandardMaterial>>,
) {
    let Ok(pe) = player.single() else { return };
    commands.entity(pe).insert(Combat { action: Action::Idle });
    let pivot = commands
        .spawn((WeaponPivot, Transform::from_xyz(0.45, 0.25, 0.0), Visibility::default()))
        .with_children(|p| {
            p.spawn((
                WeaponBlade,
                Mesh3d(meshes.add(Cuboid::new(0.08, 0.08, 1.0))),
                MeshMaterial3d(mats.add(toon_material(Color::WHITE, 0.4))),
                Transform::from_xyz(0.0, 0.0, -0.5),
            ));
            // Золотые кристаллические наконечники (видны только у двустороннего посоха).
            let tip_mat = std_mats.add(StandardMaterial {
                base_color: Color::srgb(1.0, 0.8, 0.3),
                emissive: LinearRgba::rgb(3.0, 1.8, 0.4),
                ..default()
            });
            for dir in [-1.0f32, 1.0] {
                p.spawn((
                    WeaponTip(dir),
                    Mesh3d(meshes.add(Cone::new(0.09, 0.45))),
                    MeshMaterial3d(tip_mat.clone()),
                    Transform::from_xyz(0.0, 0.0, dir * 1.3)
                        .with_rotation(Quat::from_rotation_x(dir * std::f32::consts::FRAC_PI_2)),
                    Visibility::Hidden,
                ));
            }
        })
        .id();
    commands.entity(pe).add_child(pivot);
}

/// Есть ли захват мыши (в тестах окна нет — считаем, что есть).
fn mouse_captured(cursor: &Query<&CursorOptions, With<PrimaryWindow>>) -> bool {
    cursor.single().map(|c| c.grab_mode != CursorGrabMode::None).unwrap_or(true)
}

/// Удар по дуге перед игроком. Возвращает число попаданий.
#[allow(clippy::too_many_arguments)]
fn strike_arc(
    origin: &Transform,
    range: f32,
    arc_deg: f32,
    damage: f32,
    knockback: f32,
    poison: f32,
    element: Element,
    enemies: &Query<(Entity, &Transform), (With<Enemy>, Without<Player>)>,
    out: &mut MessageWriter<Damage>,
    areas: &mut MessageWriter<ElementArea>,
) -> usize {
    let fwd = (origin.rotation * Vec3::NEG_Z).with_y(0.0).normalize_or_zero();
    let half = (arc_deg.to_radians() / 2.0).cos();
    let mut hits = 0;
    for (e, t) in enemies.iter() {
        let to = (t.translation - origin.translation).with_y(0.0);
        let d = to.length();
        // +0.5 — радиус врага.
        if d > range + 0.5 {
            continue;
        }
        if arc_deg < 359.0 && d > 0.3 && to.normalize().dot(fwd) < half {
            continue;
        }
        out.write(Damage { target: e, amount: damage, from: origin.translation, knockback, element: Some(element), gauge: 1.0, poison });
        hits += 1;
    }
    // Стихия задевает и мир перед героем (траву, воду).
    let reach = range.min(3.0) * 0.5;
    areas.write(ElementArea { center: origin.translation + fwd * reach, radius: reach + 0.5, element, freezes_water: false });
    hits
}

/// Удар по кругу с центром `center`.
#[allow(clippy::too_many_arguments)]
fn strike_area(
    center: Vec3,
    radius: f32,
    damage: f32,
    element: Element,
    enemies: &Query<(Entity, &Transform), (With<Enemy>, Without<Player>)>,
    out: &mut MessageWriter<Damage>,
    areas: &mut MessageWriter<ElementArea>,
    particles: &mut MessageWriter<SpawnParticles>,
) -> usize {
    let mut hits = 0;
    for (e, t) in enemies.iter() {
        if t.translation.distance(center) <= radius + 0.5 {
            out.write(Damage { target: e, amount: damage, from: center, knockback: 3.0, element: Some(element), gauge: 2.0, poison: 0.0 });
            hits += 1;
        }
    }
    areas.write(ElementArea { center, radius, element, freezes_water: false });
    particles.write(SpawnParticles::new(ParticleKind::of_element(element), center, (radius * 14.0) as usize, radius * 0.8).swirl());
    hits
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn player_actions(
    mut commands: Commands,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    cursor: Query<&CursorOptions, With<PrimaryWindow>>,
    camera: Query<&OrbitCamera>,
    mut party: ResMut<Party>,
    mut player: Query<(&mut Transform, &mut Player, &mut Combat)>,
    enemies: Query<(Entity, &Transform), (With<Enemy>, Without<Player>)>,
    mut damage: MessageWriter<Damage>,
    mut areas: MessageWriter<ElementArea>,
    mut particles: MessageWriter<SpawnParticles>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut fx_mats: ResMut<Assets<StandardMaterial>>,
    mut shift: ResMut<Shapeshift>,
) {
    let Ok((mut tf, mut pl, mut combat)) = player.single_mut() else { return };
    let dt = time.delta_secs();
    let def = party.current().def.clone();
    let (r, g, b) = def.color;
    let element_color = Color::srgb(r, g, b);

    // В полёте и в воде не дерёмся.
    if !matches!(pl.mode, MoveMode::Ground | MoveMode::Air | MoveMode::Climb) {
        combat.action = Action::Idle;
        pl.speed_mult = def.move_speed;
        pl.face_override = false;
        return;
    }

    // Переключение героя прерывает текущее действие.
    if party.swap_cd > super::party::SWAP_COOLDOWN - 0.01 {
        combat.action = Action::Idle;
    }

    let captured = mouse_captured(&cursor);
    let attack = captured && mouse.just_pressed(MouseButton::Left);
    let dodge = captured && mouse.just_pressed(MouseButton::Right);
    let skill = keys.just_pressed(KeyCode::KeyE);
    let burst = keys.just_pressed(KeyCode::KeyQ);

    // Разворот к ближайшему врагу или по направлению камеры.
    let face_target = |tf: &mut Transform| {
        let nearest = enemies
            .iter()
            .map(|(_, t)| t.translation)
            .filter(|p| p.distance(tf.translation) < AUTO_AIM_RANGE)
            .min_by(|a, b| a.distance(tf.translation).total_cmp(&b.distance(tf.translation)));
        let dir = match (nearest, camera.single()) {
            (Some(p), _) => (p - tf.translation).with_y(0.0),
            (None, Ok(o)) => Vec3::new(-o.yaw.sin(), 0.0, -o.yaw.cos()),
            _ => return,
        };
        if dir.length_squared() > 0.001 {
            tf.look_to(dir.normalize(), Vec3::Y);
        }
    };

    let mut action = combat.action;
    // Новые действия из покоя.
    if action == Action::Idle {
        if burst && party.current().energy >= def.burst.energy_cost {
            party.current_mut().energy -= def.burst.energy_cost;
            action = Action::Burst { t: 0.0, hit: false };
            face_target(&mut tf);
        } else if skill && def.kit == Kit::Standard && party.current().skill_cd <= 0.0 {
            // У оборотня навык (форма ворона) обрабатывает `forms.rs`.
            party.current_mut().skill_cd = def.skill.cooldown;
            action = Action::Skill { t: 0.0, hit: false };
            face_target(&mut tf);
        } else if attack {
            action = Action::Attack { step: 0, t: 0.0, hit: false, queued: false };
            face_target(&mut tf);
        }
    }
    // Уклонение прерывает всё, кроме ульты.
    if dodge && !matches!(action, Action::Burst { .. } | Action::Dodge { .. }) && pl.mode != MoveMode::Air {
        let dir = if pl.velocity.with_y(0.0).length_squared() > 0.5 {
            pl.velocity.with_y(0.0).normalize()
        } else {
            tf.rotation * Vec3::Z // назад, если стоим
        };
        pl.dash = Some((dir * DODGE_SPEED, DODGE_TIME));
        party.invulnerable = DODGE_TIME + 0.05;
        action = Action::Dodge { t: 0.0 };
    }

    let mut speed = 1.0;
    action = match action {
        Action::Idle => Action::Idle,
        Action::Attack { step, t, mut hit, mut queued } => {
            let h = &def.combo[step];
            let t = t + dt;
            speed = 0.25;
            if attack && t > 0.12 {
                queued = true;
            }
            if !hit && t >= h.duration * 0.4 {
                hit = true;
                let n = if shift.form == Form::Spider {
                    // Паук бьёт лапами вокруг себя, дальше, подтягивает и травит.
                    particles.write(SpawnParticles::new(ParticleKind::Venom, tf.translation, 20, h.range + forms::SPIDER_REACH).swirl());
                    strike_arc(&tf, h.range + forms::SPIDER_REACH, 360.0, h.damage * 1.2, forms::SPIDER_PULL, forms::SPIDER_POISON, def.element, &enemies, &mut damage, &mut areas)
                } else {
                    strike_arc(&tf, h.range, h.arc_deg, h.damage, 1.5, 0.0, def.element, &enemies, &mut damage, &mut areas)
                };
                let m = party.current_mut();
                m.energy = (m.energy + ENERGY_PER_HIT * n as f32).min(MAX_ENERGY);
            }
            if t >= h.duration {
                if queued && step + 1 < def.combo.len() {
                    face_target(&mut tf);
                    Action::Attack { step: step + 1, t: 0.0, hit: false, queued: false }
                } else {
                    Action::Idle
                }
            } else {
                Action::Attack { step, t, hit, queued }
            }
        }
        Action::Dodge { t } => {
            let t = t + dt;
            if t >= DODGE_TIME { Action::Idle } else { Action::Dodge { t } }
        }
        Action::Skill { t, mut hit } => {
            let t = t + dt;
            speed = 0.0;
            if !hit && t >= SKILL_TIME * 0.4 {
                hit = true;
                let center = tf.translation + tf.rotation * Vec3::new(0.0, 0.0, -1.5);
                let n = strike_area(center, def.skill.radius, def.skill.damage, def.element, &enemies, &mut damage, &mut areas, &mut particles);
                if n > 0 {
                    let m = party.current_mut();
                    m.energy = (m.energy + def.skill.energy_gain).min(MAX_ENERGY);
                }
                if def.element == Element::Earth {
                    // Каменные шипы вырываются из земли перед героем.
                    spawn_earth_spikes(&mut commands, &mut meshes, &mut fx_mats, center, def.skill.radius * 0.8, 9, false);
                    particles.write(SpawnParticles::new(ParticleKind::Crystal, center, 30, def.skill.radius * 0.6));
                } else {
                    spawn_burst_fx(&mut commands, &mut meshes, &mut fx_mats, center, def.skill.radius, element_color, 0.35);
                }
            }
            if t >= SKILL_TIME { Action::Idle } else { Action::Skill { t, hit } }
        }
        Action::Burst { t, mut hit } => {
            let t = t + dt;
            speed = 0.0;
            party.invulnerable = party.invulnerable.max(0.1);
            if !hit && t >= BURST_TIME * 0.5 {
                hit = true;
                if def.kit == Kit::Shapeshifter {
                    // Вихрь из ветра и паутины стягивает врагов и травит их, затем — форма паука.
                    for (e, t) in enemies.iter() {
                        if t.translation.distance(tf.translation) <= def.burst.radius + 0.5 {
                            damage.write(Damage { target: e, amount: def.burst.damage, from: tf.translation, knockback: forms::BURST_PULL, element: Some(def.element), gauge: 2.0, poison: forms::BURST_POISON });
                        }
                    }
                    areas.write(ElementArea { center: tf.translation, radius: def.burst.radius, element: def.element, freezes_water: false });
                    particles.write(SpawnParticles::new(ParticleKind::Wisp, tf.translation, 110, def.burst.radius * 0.8).swirl());
                    particles.write(SpawnParticles::new(ParticleKind::Venom, tf.translation, 70, def.burst.radius * 0.6).swirl());
                    spawn_burst_fx(&mut commands, &mut meshes, &mut fx_mats, tf.translation, def.burst.radius, Color::srgb(0.35, 0.9, 0.8), 0.6);
                    shift.become_(Form::Spider, forms::SPIDER_TIME);
                } else {
                    strike_area(tf.translation, def.burst.radius, def.burst.damage, def.element, &enemies, &mut damage, &mut areas, &mut particles);
                }
                // Эффекты у оборотня уже созданы выше.
                if def.kit == Kit::Shapeshifter {
                    // ничего
                } else if def.element == Element::Earth {
                    // Кольцо кристаллов и светящиеся трещины в земле.
                    spawn_earth_spikes(&mut commands, &mut meshes, &mut fx_mats, tf.translation, def.burst.radius * 0.75, 16, true);
                    spawn_ground_cracks(&mut commands, &mut meshes, &mut fx_mats, tf.translation, def.burst.radius, 10);
                    particles.write(SpawnParticles::new(ParticleKind::Crystal, tf.translation, 90, def.burst.radius * 0.7).swirl());
                } else {
                    spawn_burst_fx(&mut commands, &mut meshes, &mut fx_mats, tf.translation, def.burst.radius, element_color, 0.6);
                }
            }
            if t >= BURST_TIME { Action::Idle } else { Action::Burst { t, hit } }
        }
    };
    combat.action = action;
    pl.speed_mult = def.move_speed * speed;
    pl.face_override = !matches!(action, Action::Idle | Action::Dodge { .. });
}

/// Анимация оружия: взмах по дуге во время удара, поднятие при навыке и ульте.
fn animate_weapon(
    player: Query<&Combat, With<Player>>,
    party: Res<Party>,
    mut pivot: Query<&mut Transform, With<WeaponPivot>>,
) {
    let (Ok(c), Ok(mut p)) = (player.single(), pivot.single_mut()) else { return };
    let rest = Quat::from_euler(EulerRot::YXZ, -0.3, -0.9, 0.0);
    p.rotation = match c.action {
        Action::Attack { step, t, .. } => {
            let h = &party.current().def.combo[step];
            let k = (t / (h.duration * 0.6)).min(1.0);
            let arc = h.arc_deg.to_radians().min(std::f32::consts::PI * 1.6);
            // Чётные удары слева направо, нечётные — обратно.
            let (a, b) = if step % 2 == 0 { (arc / 2.0, -arc / 2.0) } else { (-arc / 2.0, arc / 2.0) };
            Quat::from_euler(EulerRot::YXZ, a + (b - a) * k, -0.1, 0.0)
        }
        Action::Skill { t, .. } => Quat::from_euler(EulerRot::YXZ, 0.0, 1.2 - 2.4 * (t / SKILL_TIME).min(1.0), 0.0),
        Action::Burst { t, .. } => Quat::from_euler(EulerRot::YXZ, t * 14.0, 0.0, 0.0),
        _ => rest,
    };
}
