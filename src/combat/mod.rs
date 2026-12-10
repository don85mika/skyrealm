//! Бой: здоровье, урон, отряд героев, действия игрока, враги, интерфейс.

pub mod actions;
pub mod data;
pub mod enemy;
pub mod fx;
pub mod hud;
pub mod party;

use bevy::prelude::*;

pub struct CombatPlugin;

impl Plugin for CombatPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<Damage>()
            .add_plugins((
                party::PartyPlugin,
                actions::ActionsPlugin,
                enemy::EnemyPlugin,
                fx::FxPlugin,
                hud::HudPlugin,
            ));
    }
}

/// Здоровье врага. Здоровье героев хранится в `party::Party`.
#[derive(Component)]
pub struct Health {
    pub current: f32,
    pub max: f32,
}

impl Health {
    pub fn new(max: f32) -> Self {
        Self { current: max, max }
    }
}

/// Урон по сущности. `from` — точка, откуда пришёл удар (для отбрасывания).
#[derive(Message, Clone, Copy)]
pub struct Damage {
    pub target: Entity,
    pub amount: f32,
    pub from: Vec3,
    pub knockback: f32,
}

/// Ограничение по порядку систем: сначала действия и ИИ, потом применение урона.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum CombatSet {
    Act,
    Resolve,
}

#[cfg(test)]
mod tests {
    //! Бой без окна и графики: 60 кадров в секунду, ввод подменяется.
    use super::actions::{Action, Combat, player_actions};
    use super::data::load_characters;
    use super::enemy::{Enemy, EnemyState, WINDUP, damage_enemies, enemy_ai};
    use super::party::{Party, damage_player, switch_input, tick_party};
    use super::*;
    use crate::camera::OrbitCamera;
    use crate::player::{Player, ground_center};
    use crate::render::toon::ToonMaterial;
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;

    fn make_app() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .init_asset::<ToonMaterial>()
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(1.0 / 60.0)))
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .insert_resource(Party::new(load_characters()))
            .add_message::<Damage>()
            .configure_sets(Update, (CombatSet::Act, CombatSet::Resolve).chain())
            .add_systems(
                Update,
                (
                    tick_party,
                    (switch_input, player_actions, enemy_ai).chain().in_set(CombatSet::Act),
                    (damage_enemies, damage_player).in_set(CombatSet::Resolve),
                ),
            );
        let p = Vec3::new(0.0, ground_center(0.0, 0.0), 0.0);
        app.world_mut().spawn(OrbitCamera { yaw: 0.0, pitch: -0.3, distance: 8.0 });
        app.world_mut().spawn((Player::default(), Combat { action: Action::Idle }, Transform::from_translation(p)));
        app.update();
        app
    }

    fn spawn_enemy_at(app: &mut App, off: Vec3) -> Entity {
        let p = Vec3::new(off.x, ground_center(off.x, off.z), off.z);
        app.world_mut().spawn((Enemy::new(p, Handle::default()), Health::new(450.0), Transform::from_translation(p))).id()
    }

    fn tap_mouse(app: &mut App, b: MouseButton) {
        let mut m = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
        m.clear();
        m.press(b);
        app.update();
        let mut m = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
        m.release(b);
        m.clear();
    }

    fn tap_key(app: &mut App, k: KeyCode) {
        let mut m = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        m.clear();
        m.press(k);
        app.update();
        let mut m = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        m.release(k);
        m.clear();
    }

    #[test]
    fn switching_heroes() {
        let mut app = make_app();
        tap_key(&mut app, KeyCode::Digit2);
        assert_eq!(app.world().resource::<Party>().active, 1);
        // Сразу второй раз нельзя — перезарядка 1 с.
        tap_key(&mut app, KeyCode::Digit3);
        assert_eq!(app.world().resource::<Party>().active, 1);
        for _ in 0..70 { app.update(); }
        tap_key(&mut app, KeyCode::Digit3);
        assert_eq!(app.world().resource::<Party>().active, 2);
    }

    #[test]
    fn combo_damages_and_kills_enemy_and_gives_energy() {
        let mut app = make_app();
        let e = spawn_enemy_at(&mut app, Vec3::new(0.0, 0.0, -1.5));
        let hp0 = app.world().get::<Health>(e).unwrap().current;
        tap_mouse(&mut app, MouseButton::Left);
        for _ in 0..30 { app.update(); }
        let hp1 = app.world().get::<Health>(e).unwrap().current;
        assert!(hp1 < hp0, "удар не попал: {hp0} -> {hp1}");
        assert!(app.world().resource::<Party>().current().energy > 0.0, "нет энергии за попадание");
        // Долбим до смерти (враг должен получить метку Dying).
        for _ in 0..40 {
            tap_mouse(&mut app, MouseButton::Left);
            for _ in 0..10 { app.update(); }
            if app.world().get::<Health>(e).map(|h| h.current <= 0.0).unwrap_or(true) { break; }
        }
        assert!(app.world().get::<Health>(e).unwrap().current <= 0.0, "враг не умер");
    }

    #[test]
    fn enemy_windup_hits_and_dodge_avoids() {
        // Без уклонения: стоим рядом — получаем урон после замаха.
        let mut app = make_app();
        spawn_enemy_at(&mut app, Vec3::new(1.2, 0.0, 0.0));
        let frames = ((WINDUP + 0.3) * 60.0) as usize;
        for _ in 0..frames { app.update(); }
        let hp = app.world().resource::<Party>().current().hp;
        let max = app.world().resource::<Party>().current().def.max_hp;
        assert!(hp < max, "враг не ударил");

        // С уклонением в момент удара: урона нет.
        let mut app = make_app();
        let e = spawn_enemy_at(&mut app, Vec3::new(1.2, 0.0, 0.0));
        loop {
            app.update();
            if let EnemyState::Windup(t) = app.world().get::<Enemy>(e).unwrap().state {
                if t > WINDUP - 0.15 { break; }
            }
        }
        tap_mouse(&mut app, MouseButton::Right);
        for _ in 0..30 { app.update(); }
        let p = app.world().resource::<Party>();
        assert_eq!(p.current().hp, p.current().def.max_hp, "уклонение не спасло от удара");
    }
}
