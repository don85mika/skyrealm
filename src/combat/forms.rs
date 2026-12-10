//! Превращения героя-оборотня (Морриган).
//!
//! E — «Крылья ворона»: порыв ветра вокруг, затем героиня становится вороном и
//! быстро летит (обычный полёт, только быстрее, со шлейфом перьев). Повторное E,
//! приземление или конец времени возвращают человеческий облик.
//!
//! Q — «Арахна воющего леса»: вихрь стягивает врагов и травит их «Ядовитым
//! сквозняком», героиня становится гигантским пауком. В этой форме обычные удары
//! бьют вокруг, дальше, подтягивают врагов и тоже травят (см. `actions.rs`).

use super::actions::WeaponPivot;
use super::data::{Element, Kit};
use super::enemy::Enemy;
use super::party::{MAX_ENERGY, Party};
use super::{CombatSet, Damage};
use crate::elements::ElementArea;
use crate::player::{HumanPart, MoveMode, Player};
use crate::render::toon::{ToonMaterial, toon_material};
use crate::vfx::{ParticleKind, SpawnParticles};
use bevy::light::NotShadowCaster;
use bevy::prelude::*;

pub struct FormsPlugin;

impl Plugin for FormsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Shapeshift>()
            .add_systems(PostStartup, (spawn_form_models, demo_form_from_env))
            .add_systems(
                Update,
                (
                    tick_forms.in_set(CombatSet::Act).after(super::actions::player_actions),
                    (show_forms, animate_forms, form_trails).chain(),
                ),
            );
    }
}

/// Сколько длится форма ворона и во сколько раз быстрее полёт.
pub const RAVEN_TIME: f32 = 8.0;
pub const RAVEN_SPEED: f32 = 2.2;
/// Сколько длится форма паука и насколько он быстрее бегает.
pub const SPIDER_TIME: f32 = 12.0;
pub const SPIDER_SPEED: f32 = 1.15;
/// Удары паука: насколько дальше бьют, как сильно притягивают (минус — к себе) и сколько травят.
pub const SPIDER_REACH: f32 = 1.5;
pub const SPIDER_PULL: f32 = -1.2;
pub const SPIDER_POISON: f32 = 3.0;
/// Ульта: притяжение вихрем и длительность яда.
pub const BURST_PULL: f32 = -3.5;
pub const BURST_POISON: f32 = 6.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Form {
    #[default]
    Human,
    Raven,
    Spider,
}

#[derive(Resource, Default)]
pub struct Shapeshift {
    pub form: Form,
    /// Сколько секунд осталось до обратного превращения.
    pub left: f32,
}

impl Shapeshift {
    pub fn become_(&mut self, form: Form, time: f32) {
        self.form = form;
        self.left = time;
    }
}

#[derive(Component)]
struct FormModel(Form);

/// Шляпа ведьмы с ветвями — видна только у оборотня в человеческом облике.
#[derive(Component)]
struct WitchHat;

#[derive(Component)]
struct RavenWing(f32);

#[derive(Component)]
struct SpiderLeg {
    side: f32,
    idx: usize,
    rest: Quat,
}

/// Отрезок-брусок между точками `a` и `b` (для лап и ветвей).
fn segment(a: Vec3, b: Vec3) -> Transform {
    let d = b - a;
    let up = if d.normalize().y.abs() > 0.95 { Vec3::Z } else { Vec3::Y };
    Transform::from_translation((a + b) / 2.0).looking_to(d, up).with_scale(Vec3::new(1.0, 1.0, d.length()))
}

fn spawn_form_models(
    mut commands: Commands,
    player: Query<Entity, With<Player>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut toon: ResMut<Assets<ToonMaterial>>,
    mut std_mats: ResMut<Assets<StandardMaterial>>,
) {
    let Ok(pe) = player.single() else { return };
    let feather = toon.add(toon_material(Color::srgb(0.07, 0.06, 0.11), 0.5));
    let dark = toon.add(toon_material(Color::srgb(0.13, 0.09, 0.18), 0.5));
    let bark = toon.add(toon_material(Color::srgb(0.36, 0.25, 0.17), 0.5));
    let glow = std_mats.add(StandardMaterial {
        base_color: Color::srgb(0.3, 1.0, 0.85),
        emissive: LinearRgba::rgb(0.6, 4.0, 3.0),
        ..default()
    });
    let unit_box = meshes.add(Cuboid::new(1.0, 1.0, 1.0));
    let ball = meshes.add(Sphere::new(1.0).mesh().ico(2).unwrap());
    let leg_box = meshes.add(Cuboid::new(0.11, 0.11, 1.0));

    commands.entity(pe).with_children(|p| {
        // --- Ворон ---
        p.spawn((FormModel(Form::Raven), Transform::default(), Visibility::Hidden)).with_children(|r| {
            r.spawn((Mesh3d(ball.clone()), MeshMaterial3d(feather.clone()), Transform::from_scale(Vec3::new(0.32, 0.28, 0.6))));
            r.spawn((Mesh3d(ball.clone()), MeshMaterial3d(feather.clone()), Transform::from_xyz(0.0, 0.15, -0.55).with_scale(Vec3::splat(0.22))));
            r.spawn((
                Mesh3d(meshes.add(Cone::new(0.07, 0.3))),
                MeshMaterial3d(dark.clone()),
                Transform::from_xyz(0.0, 0.13, -0.85).with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
            ));
            for side in [-1.0f32, 1.0] {
                r.spawn((Mesh3d(ball.clone()), MeshMaterial3d(glow.clone()), NotShadowCaster, Transform::from_xyz(side * 0.1, 0.22, -0.68).with_scale(Vec3::splat(0.035))));
                r.spawn((RavenWing(side), Transform::from_xyz(side * 0.22, 0.08, -0.1), Visibility::Inherited)).with_children(|w| {
                    w.spawn((Mesh3d(unit_box.clone()), MeshMaterial3d(feather.clone()), Transform::from_xyz(side * 0.7, 0.0, 0.1).with_scale(Vec3::new(1.4, 0.05, 0.55))));
                    // Светящийся узор ветра на крыле.
                    w.spawn((Mesh3d(unit_box.clone()), MeshMaterial3d(glow.clone()), NotShadowCaster, Transform::from_xyz(side * 0.85, 0.03, 0.05).with_scale(Vec3::new(0.9, 0.02, 0.07))));
                });
            }
            r.spawn((Mesh3d(unit_box.clone()), MeshMaterial3d(feather.clone()), Transform::from_xyz(0.0, 0.05, 0.65).with_scale(Vec3::new(0.35, 0.04, 0.5))));
        });

        // --- Паук ---
        p.spawn((FormModel(Form::Spider), Transform::from_xyz(0.0, -0.1, 0.0), Visibility::Hidden)).with_children(|s| {
            s.spawn((Mesh3d(ball.clone()), MeshMaterial3d(dark.clone()), Transform::from_xyz(0.0, 0.0, -0.2).with_scale(Vec3::new(0.6, 0.45, 0.65))));
            s.spawn((Mesh3d(ball.clone()), MeshMaterial3d(feather.clone()), Transform::from_xyz(0.0, 0.35, 1.0).with_scale(Vec3::new(0.85, 0.7, 1.05))));
            // Светящиеся метки на брюшке и глаза.
            for (x, z) in [(0.0, 0.6), (-0.3, 0.95), (0.3, 0.95), (0.0, 1.35)] {
                s.spawn((Mesh3d(ball.clone()), MeshMaterial3d(glow.clone()), NotShadowCaster, Transform::from_xyz(x, 1.0, z).with_scale(Vec3::splat(0.1))));
            }
            for (x, y) in [(-0.12, 0.2), (0.12, 0.2), (-0.25, 0.1), (0.25, 0.1)] {
                s.spawn((Mesh3d(ball.clone()), MeshMaterial3d(glow.clone()), NotShadowCaster, Transform::from_xyz(x, y, -0.8).with_scale(Vec3::splat(0.06))));
            }
            // Хелицеры.
            for side in [-1.0f32, 1.0] {
                s.spawn((Mesh3d(meshes.add(Cone::new(0.06, 0.35))), MeshMaterial3d(glow.clone()), Transform::from_xyz(side * 0.12, -0.15, -0.85).with_rotation(Quat::from_rotation_x(std::f32::consts::PI * 0.85))));
            }
            // Восемь шипастых лап: шарнир у тела, бедро вверх-наружу, голень вниз к земле.
            for side in [-1.0f32, 1.0] {
                for idx in 0..4 {
                    let yaw = side * (-0.9 + idx as f32 * 0.6);
                    let rest = Quat::from_rotation_y(yaw);
                    s.spawn((SpiderLeg { side, idx, rest }, Transform::from_xyz(side * 0.35, 0.0, -0.35 + idx as f32 * 0.2).with_rotation(rest), Visibility::Inherited))
                        .with_children(|l| {
                            let hip = Vec3::ZERO;
                            let knee = Vec3::new(side * 0.9, 0.75, 0.0);
                            let foot = Vec3::new(side * 1.55, -0.75, 0.0);
                            l.spawn((Mesh3d(leg_box.clone()), MeshMaterial3d(feather.clone()), segment(hip, knee)));
                            l.spawn((Mesh3d(leg_box.clone()), MeshMaterial3d(dark.clone()), segment(knee, foot)));
                            l.spawn((Mesh3d(meshes.add(Cone::new(0.06, 0.25))), MeshMaterial3d(glow.clone()), NotShadowCaster, Transform::from_translation(knee + Vec3::Y * 0.12)));
                        });
                }
            }
        });

        // --- Шляпа ведьмы ---
        p.spawn((WitchHat, Transform::default(), Visibility::Hidden)).with_children(|h| {
            h.spawn((Mesh3d(meshes.add(Cylinder::new(0.62, 0.04))), MeshMaterial3d(feather.clone()), Transform::from_xyz(0.0, 0.84, 0.0)));
            h.spawn((Mesh3d(meshes.add(Cone::new(0.34, 0.75))), MeshMaterial3d(feather.clone()), Transform::from_xyz(0.0, 1.22, 0.05).with_rotation(Quat::from_rotation_x(0.25))));
            h.spawn((Mesh3d(meshes.add(Cylinder::new(0.35, 0.07))), MeshMaterial3d(glow.clone()), NotShadowCaster, Transform::from_xyz(0.0, 0.9, 0.0)));
            // Ветви-рожки.
            for side in [-1.0f32, 1.0] {
                let a = Vec3::new(side * 0.2, 0.95, 0.0);
                let b = Vec3::new(side * 0.45, 1.35, 0.1);
                let c = Vec3::new(side * 0.6, 1.5, -0.05);
                h.spawn((Mesh3d(unit_box.clone()), MeshMaterial3d(bark.clone()), segment(a, b).with_scale(Vec3::new(0.05, 0.05, a.distance(b)))));
                h.spawn((Mesh3d(unit_box.clone()), MeshMaterial3d(bark.clone()), segment(b, c).with_scale(Vec3::new(0.04, 0.04, b.distance(c)))));
            }
        });
    });
}

/// Начало/конец превращений и скорость формы. Идёт после `player_actions`,
/// поэтому может переопределить множитель скорости.
#[allow(clippy::too_many_arguments)]
pub(crate) fn tick_forms(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mut shift: ResMut<Shapeshift>,
    mut party: ResMut<Party>,
    mut player: Query<(&Transform, &mut Player)>,
    enemies: Query<(Entity, &Transform), (With<Enemy>, Without<Player>)>,
    mut damage: MessageWriter<Damage>,
    mut areas: MessageWriter<ElementArea>,
    mut particles: MessageWriter<SpawnParticles>,
) {
    let Ok((tf, mut pl)) = player.single_mut() else { return };
    let def = party.current().def.clone();
    if def.kit != Kit::Shapeshifter {
        shift.form = Form::Human;
        return;
    }
    shift.left -= time.delta_secs();

    let e = keys.just_pressed(KeyCode::KeyE);
    match shift.form {
        Form::Human => {
            // «Крылья ворона»: работает с земли, в прыжке и в полёте.
            let can = matches!(pl.mode, MoveMode::Ground | MoveMode::Air | MoveMode::Fly | MoveMode::Climb);
            if e && can && party.current().skill_cd <= 0.0 {
                party.current_mut().skill_cd = def.skill.cooldown;
                let at = tf.translation;
                let mut hits = 0;
                for (en, t) in &enemies {
                    if t.translation.distance(at) <= def.skill.radius + 0.5 {
                        damage.write(Damage { target: en, amount: def.skill.damage, from: at, knockback: 3.0, element: Some(Element::Air), gauge: 1.0, poison: 0.0 });
                        hits += 1;
                    }
                }
                if hits > 0 {
                    let m = party.current_mut();
                    m.energy = (m.energy + def.skill.energy_gain).min(MAX_ENERGY);
                }
                areas.write(ElementArea { center: at, radius: def.skill.radius, element: Element::Air, freezes_water: false });
                particles.write(SpawnParticles::new(ParticleKind::Feather, at, 40, 1.2).swirl());
                particles.write(SpawnParticles::new(ParticleKind::Wisp, at, 50, def.skill.radius * 0.7).swirl());
                shift.become_(Form::Raven, RAVEN_TIME);
                if pl.mode != MoveMode::Fly {
                    pl.mode = MoveMode::Fly;
                    pl.velocity.y = 8.0;
                }
            }
        }
        Form::Raven => {
            let cancel = e && shift.left < RAVEN_TIME - 0.2;
            if cancel || shift.left <= 0.0 || pl.mode != MoveMode::Fly {
                shift.form = Form::Human;
                particles.write(SpawnParticles::new(ParticleKind::Feather, tf.translation, 30, 0.8).swirl());
            } else {
                pl.speed_mult = def.move_speed * RAVEN_SPEED;
            }
        }
        Form::Spider => {
            if shift.left <= 0.0 || matches!(pl.mode, MoveMode::Fly | MoveMode::Swim) {
                shift.form = Form::Human;
                particles.write(SpawnParticles::new(ParticleKind::Venom, tf.translation, 40, 1.5).swirl());
            } else {
                pl.speed_mult *= SPIDER_SPEED;
            }
        }
    }
}

/// Показать модель текущей формы; облако перьев/искр при смене облика.
fn show_forms(
    shift: Res<Shapeshift>,
    party: Res<Party>,
    mut shown: Local<Option<(Form, bool)>>,
    player: Query<&Transform, With<Player>>,
    mut vis: ParamSet<(
        Query<&mut Visibility, With<HumanPart>>,
        Query<&mut Visibility, With<WeaponPivot>>,
        Query<(&mut Visibility, &FormModel)>,
        Query<&mut Visibility, With<WitchHat>>,
    )>,
    mut particles: MessageWriter<SpawnParticles>,
) {
    let witch = party.current().def.kit == Kit::Shapeshifter;
    let now = (shift.form, witch);
    if *shown == Some(now) {
        return;
    }
    if let (Some((prev, _)), Ok(tf)) = (*shown, player.single()) {
        if prev != shift.form {
            particles.write(SpawnParticles::new(ParticleKind::Feather, tf.translation, 25, 1.0).swirl());
            particles.write(SpawnParticles::new(ParticleKind::Wisp, tf.translation, 30, 1.0).swirl());
        }
    }
    *shown = Some(now);
    let human = if shift.form == Form::Human { Visibility::Inherited } else { Visibility::Hidden };
    for mut v in &mut vis.p0() {
        *v = human;
    }
    for mut v in &mut vis.p1() {
        *v = human;
    }
    for (mut v, m) in &mut vis.p2() {
        *v = if m.0 == shift.form { Visibility::Inherited } else { Visibility::Hidden };
    }
    for mut v in &mut vis.p3() {
        *v = if witch && shift.form == Form::Human { Visibility::Inherited } else { Visibility::Hidden };
    }
}

fn animate_forms(
    time: Res<Time>,
    shift: Res<Shapeshift>,
    player: Query<&Player>,
    mut wings: Query<(&mut Transform, &RavenWing), Without<SpiderLeg>>,
    mut legs: Query<(&mut Transform, &SpiderLeg), Without<RavenWing>>,
) {
    let t = time.elapsed_secs();
    let speed = player.single().map(|p| p.velocity.with_y(0.0).length()).unwrap_or(0.0);
    match shift.form {
        Form::Raven => {
            // Взмахи крыльями; на большой скорости — реже и шире (парение).
            let rate = if speed > 15.0 { 6.0 } else { 11.0 };
            for (mut tf, w) in &mut wings {
                tf.rotation = Quat::from_rotation_z(w.0 * (t * rate).sin() * 0.6);
            }
        }
        Form::Spider => {
            // Перебор лап: соседние лапы в противофазе, амплитуда — от скорости.
            let amp = (speed / 6.0).min(1.0) * 0.35;
            for (mut tf, l) in &mut legs {
                let phase = (l.idx as f32 + if l.side > 0.0 { 1.0 } else { 0.0 }) * std::f32::consts::PI;
                let k = (t * 12.0 + phase).sin();
                tf.rotation = l.rest * Quat::from_rotation_y(k * amp) * Quat::from_rotation_z(l.side * k.max(0.0) * amp * 0.6);
            }
        }
        Form::Human => {}
    }
}

/// Шлейф: перья и ветер за вороном, ядовитые искры вокруг паука.
fn form_trails(
    time: Res<Time>,
    shift: Res<Shapeshift>,
    player: Query<(&Transform, &Player)>,
    mut timer: Local<f32>,
    mut particles: MessageWriter<SpawnParticles>,
) {
    let Ok((tf, pl)) = player.single() else { return };
    *timer -= time.delta_secs();
    if *timer > 0.0 {
        return;
    }
    *timer = 0.05;
    let behind = tf.translation - pl.velocity.normalize_or_zero() * 0.8;
    match shift.form {
        Form::Raven if pl.velocity.length() > 2.0 => {
            particles.write(SpawnParticles::new(ParticleKind::Feather, behind, 1, 0.3));
            particles.write(SpawnParticles::new(ParticleKind::Wisp, behind, 3, 0.4));
        }
        Form::Spider => {
            particles.write(SpawnParticles::new(ParticleKind::Venom, tf.translation + Vec3::Y * 0.3, 1, 1.2));
        }
        _ => {}
    }
}

/// Для проверок: `SKYREALM_FORM=witch|raven|spider` — сразу Морриган в нужном облике.
fn demo_form_from_env(mut shift: ResMut<Shapeshift>, mut party: ResMut<Party>, mut player: Query<&mut Player>) {
    let Ok(v) = std::env::var("SKYREALM_FORM") else { return };
    let Some(i) = party.members.iter().position(|m| m.def.kit == Kit::Shapeshifter) else { return };
    party.active = i;
    party.look_dirty = true;
    match v.as_str() {
        "spider" => shift.become_(Form::Spider, 1e6),
        "raven" => {
            shift.become_(Form::Raven, 1e6);
            if let Ok(mut p) = player.single_mut() {
                p.mode = MoveMode::Fly;
            }
        }
        _ => {}
    }
}
