//! Интерфейс отряда: герои, здоровье, энергия, перезарядки, подсказки управления.

use super::party::{MAX_ENERGY, Party};
use bevy::prelude::*;

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_hud).add_systems(Update, (update_hud, update_reactions));
    }
}

#[derive(Component)]
struct PartyText;

#[derive(Component)]
struct BannerText;

#[derive(Component)]
struct ReactionText;

fn spawn_hud(mut commands: Commands, assets: Res<AssetServer>) {
    let font: Handle<Font> = assets.load("fonts/DejaVuSans.ttf");
    commands.spawn((
        PartyText,
        Text::new(""),
        TextFont { font: font.clone().into(), font_size: bevy::text::FontSize::Px(18.0), ..default() },
        TextColor(Color::WHITE),
        Node { position_type: PositionType::Absolute, bottom: Val::Px(14.0), right: Val::Px(18.0), ..default() },
    ));
    commands.spawn((
        ReactionText,
        Text::new(""),
        TextFont { font: font.clone().into(), font_size: bevy::text::FontSize::Px(26.0), ..default() },
        TextColor(Color::srgb(1.0, 0.95, 0.75)),
        Node { position_type: PositionType::Absolute, top: Val::Px(20.0), right: Val::Px(30.0), ..default() },
    ));
    commands.spawn((
        BannerText,
        Text::new(""),
        TextFont { font: font.into(), font_size: bevy::text::FontSize::Px(32.0), ..default() },
        TextColor(Color::srgb(1.0, 0.9, 0.6)),
        Node { position_type: PositionType::Absolute, top: Val::Percent(30.0), left: Val::Percent(35.0), ..default() },
    ));
}

fn bar(frac: f32, width: usize) -> String {
    let n = ((frac.clamp(0.0, 1.0)) * width as f32).round() as usize;
    format!("{}{}", "█".repeat(n), "░".repeat(width - n))
}

fn update_reactions(log: Res<crate::elements::ReactionLog>, mut q: Query<&mut Text, With<ReactionText>>) {
    if let Ok(mut t) = q.single_mut() {
        t.0 = log.0.iter().map(|(s, _)| s.as_str()).collect::<Vec<_>>().join("\n");
    }
}

fn update_hud(
    party: Res<Party>,
    mut text: Query<&mut Text, (With<PartyText>, Without<BannerText>, Without<ReactionText>)>,
    mut banner: Query<&mut Text, (With<BannerText>, Without<PartyText>, Without<ReactionText>)>,
) {
    if let Ok(mut t) = text.single_mut() {
        let mut s = String::new();
        for (i, m) in party.members.iter().enumerate() {
            let mark = if i == party.active { "▶" } else { "  " };
            let skill = if m.skill_cd > 0.0 { format!("E {} {:.1}с", m.def.skill.name, m.skill_cd) } else { format!("E {}", m.def.skill.name) };
            let burst = if m.energy >= m.def.burst.energy_cost { format!("Q {} готова", m.def.burst.name) } else { format!("Q {} {:.0}%", m.def.burst.name, m.energy / m.def.burst.energy_cost * 100.0) };
            s += &format!(
                "{mark} {} {} ({})  {} {:.0}/{:.0}\n     энергия {}  {skill}  {burst}\n",
                i + 1,
                m.def.name,
                m.def.element.name(),
                bar(m.hp / m.def.max_hp, 10),
                m.hp,
                m.def.max_hp,
                bar(m.energy / MAX_ENERGY, 10),
            );
        }
        s += "ЛКМ — атака, ПКМ — уклонение, E — навык, Q — ульта, 1–5 — герой";
        t.0 = s;
    }
    if let Ok(mut b) = banner.single_mut() {
        b.0 = party.banner.as_ref().map(|(s, _)| s.clone()).unwrap_or_default();
    }
}
