//! Описание героев: читается из `assets/data/characters.ron` при сборке.

use bevy::color::LinearRgba;
use serde::Deserialize;

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Element {
    Fire,
    Water,
    Air,
    Earth,
}

impl Element {
    pub fn name(self) -> &'static str {
        match self {
            Element::Fire => "огонь",
            Element::Water => "вода",
            Element::Air => "воздух",
            Element::Earth => "земля",
        }
    }

    /// Цвет стихии для эффектов (линейный, может быть ярче 1 — для свечения).
    pub fn glow(self) -> LinearRgba {
        match self {
            Element::Fire => LinearRgba::rgb(1.0, 0.35, 0.06),
            Element::Water => LinearRgba::rgb(0.15, 0.45, 1.0),
            Element::Air => LinearRgba::rgb(0.35, 1.0, 0.75),
            Element::Earth => LinearRgba::rgb(0.65, 0.42, 0.15),
        }
    }
}

/// Особый набор умений героя.
#[derive(Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kit {
    /// Обычные навык и ульта: удар по площади.
    #[default]
    Standard,
    /// Оборотень: навык — форма ворона (быстрый полёт), ульта — форма паука.
    Shapeshifter,
}

#[derive(Deserialize, Clone, Debug)]
pub struct WeaponDef {
    pub length: f32,
    pub color: (f32, f32, f32),
    /// Двусторонний посох: держится за середину, лезвия на обоих концах.
    #[serde(default)]
    pub double_ended: bool,
}

#[derive(Deserialize, Clone, Debug)]
pub struct HitDef {
    pub damage: f32,
    pub duration: f32,
    pub range: f32,
    pub arc_deg: f32,
}

#[derive(Deserialize, Clone, Debug)]
pub struct SkillDef {
    pub name: String,
    pub damage: f32,
    pub radius: f32,
    pub cooldown: f32,
    pub energy_gain: f32,
}

#[derive(Deserialize, Clone, Debug)]
pub struct BurstDef {
    pub name: String,
    pub damage: f32,
    pub radius: f32,
    pub energy_cost: f32,
}

#[derive(Deserialize, Clone, Debug)]
pub struct CharacterDef {
    pub name: String,
    pub element: Element,
    pub color: (f32, f32, f32),
    pub max_hp: f32,
    pub move_speed: f32,
    pub weapon: WeaponDef,
    pub combo: Vec<HitDef>,
    pub skill: SkillDef,
    pub burst: BurstDef,
    #[serde(default)]
    pub kit: Kit,
}

pub fn load_characters() -> Vec<CharacterDef> {
    ron::from_str(include_str!("../../assets/data/characters.ron"))
        .expect("ошибка в assets/data/characters.ron")
}

#[cfg(test)]
mod tests {
    #[test]
    fn characters_file_parses() {
        let c = super::load_characters();
        assert_eq!(c.len(), 5);
        assert!(c.iter().all(|c| !c.combo.is_empty()));
    }
}
