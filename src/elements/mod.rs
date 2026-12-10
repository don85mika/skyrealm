//! Стихии и реакции.
//!
//! Удар стихией накладывает на цель «ауру» (запас стихии, который со временем тает).
//! Если на цели уже есть аура другой стихии — происходит реакция: аура тратится,
//! урон усиливается, а вокруг возникает эффект (пар, лёд, магма и т. д.).
//! Стихии действуют и на мир: см. `world::grass` (трава) и `world::ice` (лёд на воде).

use crate::combat::data::Element;
use crate::combat::enemy::Enemy;
use crate::combat::{CombatSet, Damage};
use crate::vfx::{ParticleKind, SpawnParticles};
use bevy::prelude::*;
use std::collections::VecDeque;

pub struct ElementsPlugin;

impl Plugin for ElementsPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<ElementArea>()
            .add_message::<ReactionEvent>()
            .init_resource::<ReactionLog>()
            .add_systems(
                Update,
                (
                    decay_auras,
                    (reaction_effects, lava_pools, tick_log).after(CombatSet::Resolve),
                ),
            );
    }
}

/// Сколько секунд держится аура силой 1.
pub const AURA_DURATION: f32 = 8.0;

/// Реакции между парами стихий.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reaction {
    /// Огонь + вода: облако пара, враги теряют цель.
    Steam,
    /// Огонь + воздух: огонь перекидывается на соседей.
    Firestorm,
    /// Огонь + земля: лужа магмы, урон по площади.
    Magma,
    /// Вода + воздух: заморозка; над водой — ледяная платформа.
    Ice,
    /// Вода + земля: грязь, сильное замедление.
    Mud,
    /// Воздух + земля: песчаная буря, урон и отбрасывание.
    Sandstorm,
}

impl Reaction {
    pub fn of(a: Element, b: Element) -> Option<Reaction> {
        use Element::*;
        Some(match (a, b) {
            (Fire, Water) | (Water, Fire) => Reaction::Steam,
            (Fire, Air) | (Air, Fire) => Reaction::Firestorm,
            (Fire, Earth) | (Earth, Fire) => Reaction::Magma,
            (Water, Air) | (Air, Water) => Reaction::Ice,
            (Water, Earth) | (Earth, Water) => Reaction::Mud,
            (Air, Earth) | (Earth, Air) => Reaction::Sandstorm,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Reaction::Steam => "Пар",
            Reaction::Firestorm => "Огненный вихрь",
            Reaction::Magma => "Магма",
            Reaction::Ice => "Лёд",
            Reaction::Mud => "Грязь",
            Reaction::Sandstorm => "Песчаная буря",
        }
    }

    /// Множитель урона удара, вызвавшего реакцию.
    pub fn damage_mult(self) -> f32 {
        match self {
            Reaction::Steam => 1.5,
            Reaction::Magma => 1.3,
            Reaction::Firestorm => 1.2,
            Reaction::Sandstorm => 1.2,
            Reaction::Ice | Reaction::Mud => 1.0,
        }
    }
}

/// Ауры стихий на объекте. До двух слотов; `permanent` — врождённая стихия
/// (например, каменный страж всегда восстанавливает ауру земли).
#[derive(Component, Default, Debug)]
pub struct Auras {
    pub slots: Vec<(Element, f32)>,
    pub permanent: Option<Element>,
    /// Через сколько секунд вернётся врождённая аура после реакции.
    pub regrow: f32,
}

impl Auras {
    pub fn with_permanent(e: Element) -> Self {
        Self { slots: vec![(e, 2.0)], permanent: Some(e), regrow: 0.0 }
    }

    /// Нанести стихию. Возвращает реакцию, если она случилась.
    pub fn apply(&mut self, e: Element, gauge: f32) -> Option<Reaction> {
        if let Some(i) = self.slots.iter().position(|(a, _)| *a != e) {
            let (other, _) = self.slots.remove(i);
            if Some(other) == self.permanent {
                self.regrow = 3.0;
            }
            return Reaction::of(e, other);
        }
        if let Some(slot) = self.slots.iter_mut().find(|(a, _)| *a == e) {
            slot.1 = slot.1.max(gauge);
        } else {
            if self.slots.len() >= 2 {
                self.slots.remove(0);
            }
            self.slots.push((e, gauge));
        }
        None
    }

    pub fn strongest(&self) -> Option<(Element, f32)> {
        self.slots.iter().copied().max_by(|a, b| a.1.total_cmp(&b.1))
    }
}

/// Стихия, «накрывшая» область мира: поджигает траву, замораживает воду и т. д.
#[derive(Message, Clone, Copy, Debug)]
pub struct ElementArea {
    pub center: Vec3,
    pub radius: f32,
    pub element: Element,
    /// Реакция «лёд» тоже замораживает воду.
    pub freezes_water: bool,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct ReactionEvent {
    pub reaction: Reaction,
    pub target: Entity,
    pub at: Vec3,
}

/// Последние реакции для интерфейса: (текст, сколько ещё показывать).
#[derive(Resource, Default)]
pub struct ReactionLog(pub VecDeque<(String, f32)>);

fn tick_log(time: Res<Time>, mut log: ResMut<ReactionLog>) {
    for e in log.0.iter_mut() {
        e.1 -= time.delta_secs();
    }
    log.0.retain(|e| e.1 > 0.0);
}

fn decay_auras(time: Res<Time>, mut q: Query<&mut Auras>) {
    let dt = time.delta_secs();
    for mut a in &mut q {
        for s in a.slots.iter_mut() {
            s.1 -= dt / AURA_DURATION;
        }
        let perm = a.permanent;
        // Врождённая аура не тает сама.
        a.slots.retain(|(e, g)| *g > 0.0 || Some(*e) == perm);
        if let Some(p) = perm {
            if !a.slots.iter().any(|(e, _)| *e == p) {
                a.regrow -= dt;
                if a.regrow <= 0.0 {
                    a.slots.push((p, 2.0));
                }
            }
        }
    }
}

/// Лужа магмы: жжёт врагов внутри.
#[derive(Component)]
pub struct LavaPool {
    pub t: f32,
    pub tick: f32,
}

const LAVA_LIFE: f32 = 4.0;
const LAVA_RADIUS: f32 = 2.5;
const LAVA_DPS: f32 = 40.0;

/// Побочные эффекты реакций вокруг цели.
#[allow(clippy::too_many_arguments)]
pub fn reaction_effects(
    mut commands: Commands,
    mut events: MessageReader<ReactionEvent>,
    mut enemies: Query<(Entity, &Transform, &mut Enemy, &mut Auras)>,
    mut damage: MessageWriter<Damage>,
    mut areas: MessageWriter<ElementArea>,
    mut particles: MessageWriter<SpawnParticles>,
    mut log: ResMut<ReactionLog>,
    mut meshes: Option<ResMut<Assets<Mesh>>>,
    mut mats: Option<ResMut<Assets<StandardMaterial>>>,
) {
    for ev in events.read() {
        log.0.push_back((format!("{}!", ev.reaction.name()), 1.5));
        while log.0.len() > 3 {
            log.0.pop_front();
        }
        let near = |r: f32, q: &Query<(Entity, &Transform, &mut Enemy, &mut Auras)>| -> Vec<Entity> {
            q.iter().filter(|(_, t, _, _)| t.translation.distance(ev.at) <= r).map(|(e, ..)| e).collect()
        };
        match ev.reaction {
            Reaction::Steam => {
                for e in near(4.0, &enemies) {
                    if let Ok((_, _, mut en, _)) = enemies.get_mut(e) {
                        en.blind = 3.0;
                    }
                }
                particles.write(SpawnParticles::new(ParticleKind::Steam, ev.at, 40, 1.5));
            }
            Reaction::Firestorm => {
                for e in near(4.0, &enemies) {
                    if e != ev.target {
                        damage.write(Damage { target: e, amount: 80.0, from: ev.at, knockback: 1.0, element: Some(Element::Fire), gauge: 1.0, poison: 0.0 });
                    }
                }
                areas.write(ElementArea { center: ev.at, radius: 4.0, element: Element::Fire, freezes_water: false });
                particles.write(SpawnParticles::new(ParticleKind::Ember, ev.at, 60, 2.0).swirl());
            }
            Reaction::Magma => {
                if let (Some(meshes), Some(mats)) = (meshes.as_mut(), mats.as_mut()) {
                    let ground = crate::player::ground_center(ev.at.x, ev.at.z) - 0.85;
                    commands.spawn((
                        Name::new("Магма"),
                        LavaPool { t: 0.0, tick: 0.0 },
                        Mesh3d(meshes.add(Cylinder::new(LAVA_RADIUS, 0.08))),
                        MeshMaterial3d(mats.add(StandardMaterial {
                            base_color: Color::srgb(1.0, 0.4, 0.05),
                            emissive: LinearRgba::rgb(6.0, 1.6, 0.2),
                            ..default()
                        })),
                        Transform::from_xyz(ev.at.x, ground, ev.at.z),
                    ));
                }
                particles.write(SpawnParticles::new(ParticleKind::Ember, ev.at, 40, 1.5));
            }
            Reaction::Ice => {
                if let Ok((_, _, mut en, _)) = enemies.get_mut(ev.target) {
                    en.frozen = 2.5;
                }
                areas.write(ElementArea { center: ev.at, radius: 4.0, element: Element::Water, freezes_water: true });
                particles.write(SpawnParticles::new(ParticleKind::Frost, ev.at, 40, 1.2));
            }
            Reaction::Mud => {
                for e in near(3.0, &enemies) {
                    if let Ok((_, _, mut en, _)) = enemies.get_mut(e) {
                        en.slow = 5.0;
                    }
                }
                particles.write(SpawnParticles::new(ParticleKind::Dust, ev.at, 30, 1.5));
            }
            Reaction::Sandstorm => {
                for e in near(3.5, &enemies) {
                    damage.write(Damage { target: e, amount: 60.0, from: ev.at, knockback: 4.0, element: None, gauge: 0.0, poison: 0.0 });
                }
                particles.write(SpawnParticles::new(ParticleKind::Dust, ev.at, 70, 2.5).swirl());
            }
        }
    }
}

fn lava_pools(
    mut commands: Commands,
    time: Res<Time>,
    mut pools: Query<(Entity, &mut LavaPool, &mut Transform)>,
    enemies: Query<(Entity, &Transform), (With<Enemy>, Without<LavaPool>)>,
    mut damage: MessageWriter<Damage>,
    mut particles: MessageWriter<SpawnParticles>,
) {
    let dt = time.delta_secs();
    for (pe, mut pool, mut tf) in &mut pools {
        pool.t += dt;
        pool.tick += dt;
        if pool.tick >= 0.5 {
            pool.tick = 0.0;
            for (e, t) in &enemies {
                if t.translation.with_y(0.0).distance(tf.translation.with_y(0.0)) <= LAVA_RADIUS + 0.5 {
                    damage.write(Damage { target: e, amount: LAVA_DPS * 0.5, from: tf.translation, knockback: 0.0, element: None, gauge: 0.0, poison: 0.0 });
                }
            }
            particles.write(SpawnParticles::new(ParticleKind::Ember, tf.translation, 6, LAVA_RADIUS));
        }
        let k = 1.0 - ((pool.t - (LAVA_LIFE - 0.5)) / 0.5).clamp(0.0, 1.0);
        tf.scale = Vec3::new(k.max(0.01), 1.0, k.max(0.01));
        if pool.t >= LAVA_LIFE {
            commands.entity(pe).despawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reaction_table() {
        let mut a = Auras::default();
        assert_eq!(a.apply(Element::Water, 1.0), None);
        assert_eq!(a.apply(Element::Water, 1.0), None);
        assert_eq!(a.apply(Element::Air, 1.0), Some(Reaction::Ice));
        assert!(a.slots.is_empty(), "аура должна потратиться");
        assert_eq!(a.apply(Element::Fire, 1.0), None);
        assert_eq!(a.apply(Element::Water, 1.0), Some(Reaction::Steam));
    }

    #[test]
    fn permanent_earth_regrows() {
        let mut a = Auras::with_permanent(Element::Earth);
        assert_eq!(a.apply(Element::Fire, 1.0), Some(Reaction::Magma));
        assert!(a.slots.is_empty());
        assert!(a.regrow > 0.0);
    }
}
