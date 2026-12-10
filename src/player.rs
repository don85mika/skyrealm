//! Персонаж и его контроллер перемещения.
//!
//! Контроллер — конечный автомат из пяти режимов:
//! земля, воздух (прыжок/падение), лазание по крутому склону, плавание, полёт.
//! Пока мир — это карта высот, земля и вода определяются функциями `terrain::height`
//! и `terrain::SEA_LEVEL`. Стены и здания с коллайдерами появятся вместе с физикой Avian.

use crate::camera::OrbitCamera;
use crate::render::toon::{ToonMaterial, toon_material};
use crate::world::terrain::{self, SEA_LEVEL};
use bevy::prelude::*;

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_player)
            .add_systems(Update, move_player.after(crate::combat::CombatSet::Act));
    }
}

/// Тело героя: его цвет меняется при переключении персонажа.
#[derive(Component)]
pub struct PlayerBody;

/// Части человеческого облика (тело, контур, «нос»): прячутся, когда герой превращается.
#[derive(Component)]
pub struct HumanPart;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum MoveMode {
    #[default]
    Ground,
    Air,
    Climb,
    Swim,
    Fly,
}

impl MoveMode {
    pub fn name(self) -> &'static str {
        match self {
            MoveMode::Ground => "земля",
            MoveMode::Air => "в воздухе",
            MoveMode::Climb => "лазание",
            MoveMode::Swim => "плавание",
            MoveMode::Fly => "полёт",
        }
    }
}

#[derive(Component)]
pub struct Player {
    pub velocity: Vec3,
    pub mode: MoveMode,
    /// Время с момента прыжка: второе нажатие пробела в воздухе включает полёт.
    air_time: f32,
    /// Множитель скорости от боевой системы и героя (атака замедляет, у героев разная скорость).
    pub speed_mult: f32,
    /// Рывок уклонения: (скорость, оставшееся время). Пока он идёт, ввод игнорируется.
    pub dash: Option<(Vec3, f32)>,
    /// Боевая система разворачивает персонажа к цели — поворот по движению не нужен.
    pub face_override: bool,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            velocity: Vec3::ZERO,
            mode: MoveMode::Ground,
            air_time: 0.0,
            speed_mult: 1.0,
            dash: None,
            face_override: false,
        }
    }
}

// Скорости в м/с.
const WALK_SPEED: f32 = 6.0;
const RUN_SPEED: f32 = 11.0;
const CLIMB_SPEED: f32 = 3.0;
const SWIM_SPEED: f32 = 3.5;
const SWIM_FAST: f32 = 6.5;
const FLY_SPEED: f32 = 16.0;
const FLY_BOOST: f32 = 34.0;
const FLY_VERTICAL: f32 = 10.0;
const JUMP_SPEED: f32 = 9.0;
const GRAVITY: f32 = 25.0;
/// Потолок полёта над уровнем моря.
const FLY_CEILING: f32 = 900.0;
/// Половина высоты капсулы: расстояние от центра до ступней.
const HALF_HEIGHT: f32 = 0.9;
/// Радиус капсулы: под ним ищем самую высокую точку земли, чтобы не проваливаться на склонах.
const FOOT_RADIUS: f32 = 0.35;
/// Склон круче этого (по y-компоненте нормали) — лазание вместо ходьбы.
const CLIMB_NORMAL_Y: f32 = 0.6;
/// Глубина, с которой персонаж начинает плыть.
const SWIM_DEPTH: f32 = 1.2;
/// Центр капсулы при плавании: голова над водой.
const SWIM_CENTER: f32 = SEA_LEVEL - 0.45;

/// Высота, на которой должен стоять центр капсулы в точке (x, z).
pub fn ground_center(x: f32, z: f32) -> f32 {
    let r = FOOT_RADIUS;
    let h = [
        terrain::height(x, z),
        terrain::height(x + r, z),
        terrain::height(x - r, z),
        terrain::height(x, z + r),
        terrain::height(x, z - r),
    ]
    .into_iter()
    .fold(f32::MIN, f32::max);
    // Лёд на воде — тоже опора.
    let h = match crate::world::ice::ice_top_at(x, z) {
        Some(top) => h.max(top),
        None => h,
    };
    h + HALF_HEIGHT
}

/// Достаточно ли глубоко, чтобы плыть.
pub fn is_deep_water(x: f32, z: f32) -> bool {
    terrain::height(x, z) < SEA_LEVEL - SWIM_DEPTH
}

fn spawn_player(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut toon: ResMut<Assets<ToonMaterial>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // Контур «вывернутой оболочкой»: чуть увеличенная копия меша, у которой видны только задние грани.
    let outline = materials.add(StandardMaterial {
        base_color: Color::srgb(0.12, 0.08, 0.10),
        unlit: true,
        cull_mode: Some(bevy::render::render_resource::Face::Front),
        ..default()
    });
    let start = Vec3::new(0.0, ground_center(0.0, 0.0) + 2.0, 0.0);
    commands
        .spawn((
            Player { mode: MoveMode::Air, ..default() },
            Name::new("Игрок"),
            Transform::from_translation(start),
            Visibility::default(),
        ))
        .with_children(|p| {
            p.spawn((
                PlayerBody,
                HumanPart,
                Mesh3d(meshes.add(Capsule3d::new(0.4, 1.0))),
                MeshMaterial3d(toon.add(toon_material(Color::srgb(0.95, 0.55, 0.25), 0.6))),
            ));
            p.spawn((
                HumanPart,
                Mesh3d(meshes.add(Capsule3d::new(0.44, 1.0))),
                MeshMaterial3d(outline.clone()),
            ));
            // «Нос», чтобы было видно, куда смотрит персонаж.
            p.spawn((
                HumanPart,
                Mesh3d(meshes.add(Cuboid::new(0.2, 0.2, 0.4))),
                MeshMaterial3d(toon.add(toon_material(Color::srgb(0.2, 0.2, 0.25), 0.6))),
                Transform::from_xyz(0.0, 0.4, -0.45),
            ));
        });
}

pub(crate) fn move_player(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    camera: Query<&OrbitCamera>,
    mut player: Query<(&mut Transform, &mut Player)>,
) {
    let Ok(orbit) = camera.single() else { return };
    let Ok((mut tf, mut pl)) = player.single_mut() else { return };
    // Ограничиваем шаг, чтобы при подвисании окна персонаж не улетал сквозь землю.
    let dt = time.delta_secs().min(1.0 / 20.0);

    // Ввод относительно камеры.
    let mut input = Vec2::ZERO;
    if keys.pressed(KeyCode::KeyW) { input.y += 1.0; }
    if keys.pressed(KeyCode::KeyS) { input.y -= 1.0; }
    if keys.pressed(KeyCode::KeyD) { input.x += 1.0; }
    if keys.pressed(KeyCode::KeyA) { input.x -= 1.0; }
    let input = input.normalize_or_zero();
    let forward = Vec3::new(-orbit.yaw.sin(), 0.0, -orbit.yaw.cos());
    let right = Vec3::new(orbit.yaw.cos(), 0.0, -orbit.yaw.sin());
    let dir = forward * input.y + right * input.x;
    let fast = keys.pressed(KeyCode::ShiftLeft);
    let jump = keys.just_pressed(KeyCode::Space);
    let toggle_fly = keys.just_pressed(KeyCode::KeyF);

    let p = tf.translation;

    match pl.mode {
        MoveMode::Ground | MoveMode::Climb => {
            let n = terrain::normal(p.x, p.z);
            let steep = n.y < CLIMB_NORMAL_Y;
            let speed = if steep { CLIMB_SPEED } else if fast { RUN_SPEED } else { WALK_SPEED };
            let mut v = dir * speed * pl.speed_mult;
            if let Some((dash_v, left)) = pl.dash {
                v = dash_v;
                pl.dash = (left > dt).then_some((dash_v, left - dt));
            }
            // Движение вдоль склона: на спуске не отрываемся от земли, на подъёме не «вязнем».
            v.y = -(n.x * v.x + n.z * v.z) / n.y.max(0.2);
            let mut next = p + v * dt;
            let g = ground_center(next.x, next.z);
            // Прилипание к земле: на спуске опускаем персонажа вместо свободного падения.
            let snap = 0.4 + v.length() * dt * 2.0;
            if next.y - g <= snap {
                next.y = g;
            }
            tf.translation = next;
            pl.velocity = v;
            pl.mode = if steep { MoveMode::Climb } else { MoveMode::Ground };

            if next.y > g + 0.01 {
                pl.mode = MoveMode::Air; // сошли с обрыва
            }
            if jump {
                pl.velocity = Vec3::new(v.x, JUMP_SPEED, v.z);
                pl.mode = MoveMode::Air;
                pl.air_time = 0.0;
            }
            if is_deep_water(next.x, next.z) && next.y <= SWIM_CENTER + HALF_HEIGHT {
                pl.mode = MoveMode::Swim;
            }
        }
        MoveMode::Air => {
            pl.air_time += dt;
            // Управление в воздухе мягче, чем на земле.
            let target = dir * if fast { RUN_SPEED } else { WALK_SPEED };
            let k = (4.0 * dt).min(1.0);
            pl.velocity.x += (target.x - pl.velocity.x) * k;
            pl.velocity.z += (target.z - pl.velocity.z) * k;
            pl.velocity.y -= GRAVITY * dt;
            let v = pl.velocity;
            tf.translation += v * dt;
            let g = ground_center(tf.translation.x, tf.translation.z);
            if is_deep_water(tf.translation.x, tf.translation.z) && tf.translation.y <= SWIM_CENTER {
                tf.translation.y = SWIM_CENTER;
                pl.velocity.y = 0.0;
                pl.mode = MoveMode::Swim;
            } else if tf.translation.y <= g {
                tf.translation.y = g;
                pl.velocity.y = 0.0;
                pl.mode = MoveMode::Ground;
            } else if (jump && pl.air_time > 0.15) || toggle_fly {
                // Второй прыжок в воздухе — взлёт.
                pl.mode = MoveMode::Fly;
                pl.velocity.y = pl.velocity.y.max(2.0);
            }
        }
        MoveMode::Swim => {
            let speed = if fast { SWIM_FAST } else { SWIM_SPEED };
            let k = (5.0 * dt).min(1.0);
            pl.velocity.x += (dir.x * speed - pl.velocity.x) * k;
            pl.velocity.z += (dir.z * speed - pl.velocity.z) * k;
            pl.velocity.y = 0.0;
            let mut next = p + pl.velocity * dt;
            // Плавное всплытие к поверхности.
            next.y += (SWIM_CENTER - next.y) * (6.0 * dt).min(1.0);
            let g = ground_center(next.x, next.z);
            if g >= next.y {
                // Вышли на мелководье/берег.
                next.y = g;
                pl.mode = MoveMode::Ground;
            }
            tf.translation = next;
            if jump || toggle_fly {
                pl.mode = MoveMode::Fly;
                pl.velocity.y = 6.0;
            }
        }
        MoveMode::Fly => {
            // Летим туда, куда смотрит камера (с учётом наклона).
            // +0.25 рад: камера смотрит сверху вниз, а лететь удобнее чуть выше линии взгляда.
            let fwd3 = Quat::from_euler(EulerRot::YXZ, orbit.yaw, orbit.pitch + 0.25, 0.0) * Vec3::NEG_Z;
            // speed_mult: у героев около 1, в форме ворона — заметно больше.
            let mut target = (fwd3 * input.y + right * input.x) * if fast { FLY_BOOST } else { FLY_SPEED } * pl.speed_mult;
            if keys.pressed(KeyCode::Space) { target.y += FLY_VERTICAL; }
            if keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::KeyC) { target.y -= FLY_VERTICAL; }
            // Плавный разгон и торможение.
            let k = (2.5 * dt).min(1.0);
            let dv = (target - pl.velocity) * k;
            pl.velocity += dv;
            let v = pl.velocity;
            let mut next = p + v * dt;
            next.y = next.y.min(SEA_LEVEL + FLY_CEILING);
            let g = ground_center(next.x, next.z);
            let landed = next.y <= g;
            if landed {
                next.y = g;
            }
            tf.translation = next;
            if toggle_fly {
                pl.mode = MoveMode::Air;
                pl.air_time = 1.0;
            } else if landed && v.y <= 0.5 {
                pl.mode = MoveMode::Ground;
                pl.velocity = Vec3::ZERO;
            } else if is_deep_water(next.x, next.z) && next.y <= SWIM_CENTER {
                tf.translation.y = SWIM_CENTER;
                pl.mode = MoveMode::Swim;
            }
        }
    }

    // Поворот лицом к направлению движения (по горизонтали).
    let flat = Vec3::new(pl.velocity.x, 0.0, pl.velocity.z);
    if flat.length_squared() > 0.25 && !pl.face_override {
        let target = Transform::IDENTITY.looking_to(flat.normalize(), Vec3::Y).rotation;
        tf.rotation = tf.rotation.slerp(target, (12.0 * dt).min(1.0));
    }
}

#[cfg(test)]
mod tests {
    //! Проверки контроллера без окна: 60 кадров в секунду, ввод с клавиатуры подменяется.
    use super::*;
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;

    fn app_at(pos: Vec3, mode: MoveMode, yaw: f32) -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(1.0 / 60.0)))
            .init_resource::<ButtonInput<KeyCode>>()
            .add_systems(Update, move_player.after(crate::combat::CombatSet::Act));
        app.world_mut().spawn(OrbitCamera { yaw, pitch: -0.3, distance: 8.0 });
        app.world_mut().spawn((Player { mode, ..default() }, Transform::from_translation(pos)));
        app.update();
        app
    }

    fn press(app: &mut App, key: KeyCode) {
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(key);
    }

    fn state(app: &mut App) -> (Vec3, MoveMode) {
        let mut q = app.world_mut().query::<(&Transform, &Player)>();
        let (t, p) = q.single(app.world()).unwrap();
        (t.translation, p.mode)
    }

    /// Найти направление (yaw камеры) спуска с вершины холма в точке старта.
    #[test]
    fn running_downhill_stays_on_ground() {
        for yaw in [0.0f32, 1.57, 3.14, -1.57] {
            let start = Vec3::new(0.0, ground_center(0.0, 0.0), 0.0);
            let mut app = app_at(start, MoveMode::Ground, yaw);
            press(&mut app, KeyCode::KeyW);
            press(&mut app, KeyCode::ShiftLeft);
            let mut air_frames = 0;
            for _ in 0..600 {
                app.update();
                let (p, mode) = state(&mut app);
                let g = ground_center(p.x, p.z);
                assert!(p.y >= g - 0.05, "провал под землю: y={} земля={}", p.y, g);
                if mode == MoveMode::Air {
                    air_frames += 1;
                }
                if mode == MoveMode::Swim {
                    break;
                }
            }
            assert!(air_frames < 10, "yaw {yaw}: персонаж отрывается от земли на спуске ({air_frames} кадров)");
        }
    }

    #[test]
    fn walking_into_sea_starts_swimming_and_back() {
        // Идём от центра острова на юг до моря.
        let start = Vec3::new(0.0, ground_center(0.0, 0.0), 0.0);
        let mut app = app_at(start, MoveMode::Ground, std::f32::consts::PI); // yaw=π → вперёд это +z
        press(&mut app, KeyCode::KeyW);
        press(&mut app, KeyCode::ShiftLeft);
        let mut swam = false;
        for _ in 0..60 * 120 {
            app.update();
            let (p, mode) = state(&mut app);
            if mode == MoveMode::Swim {
                swam = true;
                assert!((p.y - SWIM_CENTER).abs() < 1.0, "плывём не у поверхности: y={}", p.y);
                break;
            }
        }
        assert!(swam, "до моря так и не доплыли");
    }

    #[test]
    fn double_jump_starts_flight_and_climbs() {
        let start = Vec3::new(0.0, ground_center(0.0, 0.0), 0.0);
        let mut app = app_at(start, MoveMode::Ground, 0.0);
        press(&mut app, KeyCode::Space);
        app.update();
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().clear();
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(KeyCode::Space);
        for _ in 0..20 { app.update(); }
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().clear();
        press(&mut app, KeyCode::Space);
        app.update();
        assert_eq!(state(&mut app).1, MoveMode::Fly);
        // Держим пробел 3 секунды — набираем высоту.
        let y0 = state(&mut app).0.y;
        for _ in 0..180 {
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().clear();
            app.update();
        }
        let (p, mode) = state(&mut app);
        assert_eq!(mode, MoveMode::Fly);
        assert!(p.y > y0 + 15.0, "полёт не набирает высоту: {} -> {}", y0, p.y);
    }
}
