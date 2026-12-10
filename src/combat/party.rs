//! Отряд героев: мгновенное переключение на месте (клавиши 1–5).
//! Перезарядки навыков тикают и у героев вне поля.

use super::data::{CharacterDef, load_characters};
use super::{CombatSet, Damage};
use crate::player::{Player, PlayerBody, ground_center};
use crate::render::toon::ToonMaterial;
use bevy::prelude::*;

pub struct PartyPlugin;

impl Plugin for PartyPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Party::new(load_characters()))
            .configure_sets(Update, (CombatSet::Act, CombatSet::Resolve).chain())
            .add_systems(
                Update,
                (
                    tick_party,
                    switch_input.in_set(CombatSet::Act),
                    (damage_player, handle_defeat).chain().in_set(CombatSet::Resolve),
                    apply_member_look,
                ),
            );
    }
}

/// Время между переключениями героев.
pub const SWAP_COOLDOWN: f32 = 1.0;
pub const MAX_ENERGY: f32 = 100.0;

pub struct Member {
    pub def: CharacterDef,
    pub hp: f32,
    pub energy: f32,
    pub skill_cd: f32,
}

impl Member {
    pub fn alive(&self) -> bool {
        self.hp > 0.0
    }
}

#[derive(Resource)]
pub struct Party {
    pub members: Vec<Member>,
    pub active: usize,
    pub swap_cd: f32,
    /// Неуязвимость (уклонение): пока > 0, урон по игроку не проходит.
    pub invulnerable: f32,
    /// Флаг для смены внешнего вида после переключения.
    pub look_dirty: bool,
    /// Сообщение на экране (например, «Отряд повержен») и сколько его показывать.
    pub banner: Option<(String, f32)>,
}

impl Party {
    pub fn new(defs: Vec<CharacterDef>) -> Self {
        let members = defs
            .into_iter()
            .map(|def| Member { hp: def.max_hp, energy: 0.0, skill_cd: 0.0, def })
            .collect();
        Self { members, active: 0, swap_cd: 0.0, invulnerable: 0.0, look_dirty: true, banner: None }
    }

    pub fn current(&self) -> &Member {
        &self.members[self.active]
    }

    pub fn current_mut(&mut self) -> &mut Member {
        let i = self.active;
        &mut self.members[i]
    }

    /// Переключиться на героя `i`. Возвращает true, если получилось.
    pub fn try_switch(&mut self, i: usize) -> bool {
        if i == self.active || i >= self.members.len() || self.swap_cd > 0.0 || !self.members[i].alive() {
            return false;
        }
        self.active = i;
        self.swap_cd = SWAP_COOLDOWN;
        self.look_dirty = true;
        true
    }
}

pub(crate) fn tick_party(time: Res<Time>, mut party: ResMut<Party>) {
    let dt = time.delta_secs();
    party.swap_cd = (party.swap_cd - dt).max(0.0);
    party.invulnerable = (party.invulnerable - dt).max(0.0);
    for m in &mut party.members {
        m.skill_cd = (m.skill_cd - dt).max(0.0);
    }
    if let Some((_, t)) = party.banner.as_mut() {
        *t -= dt;
        if *t <= 0.0 {
            party.banner = None;
        }
    }
}

pub(crate) fn switch_input(keys: Res<ButtonInput<KeyCode>>, mut party: ResMut<Party>) {
    for (i, key) in [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4, KeyCode::Digit5].into_iter().enumerate() {
        if keys.just_pressed(key) {
            party.try_switch(i);
        }
    }
}

pub(crate) fn damage_player(
    mut msgs: MessageReader<Damage>,
    mut party: ResMut<Party>,
    player: Query<Entity, With<Player>>,
) {
    let Ok(pe) = player.single() else { return };
    for d in msgs.read() {
        if d.target != pe || party.invulnerable > 0.0 {
            continue;
        }
        let m = party.current_mut();
        m.hp = (m.hp - d.amount).max(0.0);
    }
}

/// Если активный герой пал — переключаемся на живого; если пали все — возрождение в центре острова.
fn handle_defeat(mut party: ResMut<Party>, mut player: Query<(&mut Transform, &mut Player)>) {
    if party.current().alive() {
        return;
    }
    if let Some(i) = party.members.iter().position(|m| m.alive()) {
        party.active = i;
        party.look_dirty = true;
        return;
    }
    for m in &mut party.members {
        m.hp = m.def.max_hp;
        m.energy = 0.0;
    }
    party.active = 0;
    party.look_dirty = true;
    party.banner = Some(("Отряд повержен. Возрождение…".into(), 3.0));
    if let Ok((mut tf, mut pl)) = player.single_mut() {
        tf.translation = Vec3::new(0.0, ground_center(0.0, 0.0) + 1.0, 0.0);
        pl.velocity = Vec3::ZERO;
    }
}

/// Цвет тела и оружие активного героя.
fn apply_member_look(
    mut party: ResMut<Party>,
    body: Query<&MeshMaterial3d<ToonMaterial>, With<PlayerBody>>,
    mut weapon: Query<(&mut Transform, &MeshMaterial3d<ToonMaterial>), With<super::actions::WeaponBlade>>,
    mut mats: ResMut<Assets<ToonMaterial>>,
    mut player: Query<&mut Player>,
    mut tips: Query<(&mut Transform, &mut Visibility, &super::actions::WeaponTip), Without<super::actions::WeaponBlade>>,
) {
    if !party.look_dirty {
        return;
    }
    party.look_dirty = false;
    let def = &party.current().def;
    let (r, g, b) = def.color;
    if let Ok(h) = body.single() {
        if let Some(mut m) = mats.get_mut(&h.0) {
            m.base.base_color = Color::srgb(r, g, b);
        }
    }
    if let Ok((mut tf, h)) = weapon.single_mut() {
        let len = def.weapon.length;
        tf.scale = Vec3::new(1.0, 1.0, len);
        // Двусторонний посох держится за середину.
        tf.translation = Vec3::new(0.0, 0.0, if def.weapon.double_ended { 0.0 } else { -len / 2.0 });
        let (r, g, b) = def.weapon.color;
        if let Some(mut m) = mats.get_mut(&h.0) {
            m.base.base_color = Color::srgb(r, g, b);
        }
    }
    if let Ok(mut p) = player.single_mut() {
        p.speed_mult = def.move_speed;
    }
    // Светящиеся наконечники посоха — только у двустороннего оружия.
    let double = def.weapon.double_ended;
    let len = def.weapon.length;
    for (mut tf, mut vis, tip) in &mut tips {
        *vis = if double { Visibility::Inherited } else { Visibility::Hidden };
        tf.translation = Vec3::new(0.0, 0.0, tip.0 * (len / 2.0 + 0.2));
    }
}
