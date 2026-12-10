//! Описание героев: читается из `assets/data/characters.ron` при сборке.

use serde::Deserialize;

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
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
}

#[derive(Deserialize, Clone, Debug)]
pub struct WeaponDef {
    pub length: f32,
    pub color: (f32, f32, f32),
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
        assert_eq!(c.len(), 3);
        assert!(c.iter().all(|c| !c.combo.is_empty()));
    }
}
