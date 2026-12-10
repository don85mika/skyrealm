//! Отладочный оверлей: FPS и время кадра. F3 скрывает и показывает.

use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::prelude::*;

pub struct DebugPlugin;

impl Plugin for DebugPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(FrameTimeDiagnosticsPlugin::default())
            .add_systems(Startup, spawn_overlay)
            .add_systems(Update, (update_overlay, toggle_overlay));
    }
}

#[derive(Component)]
struct FpsText;

fn spawn_overlay(mut commands: Commands, assets: Res<AssetServer>) {
    // Встроенный шрифт Bevy не содержит кириллицы, поэтому подключаем DejaVu Sans.
    let font = assets.load("fonts/DejaVuSans.ttf");
    commands.spawn((
        FpsText,
        Text::new("FPS: --"),
        TextFont { font: font.into(), font_size: bevy::text::FontSize::Px(18.0), ..default() },
        TextColor(Color::WHITE),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(8.0),
            left: Val::Px(10.0),
            ..default()
        },
    ));
}

fn update_overlay(diag: Res<DiagnosticsStore>, mut q: Query<&mut Text, With<FpsText>>) {
    let Ok(mut text) = q.single_mut() else { return };
    let fps = diag
        .get(&FrameTimeDiagnosticsPlugin::FPS)
        .and_then(|d| d.smoothed())
        .unwrap_or(0.0);
    let ms = diag
        .get(&FrameTimeDiagnosticsPlugin::FRAME_TIME)
        .and_then(|d| d.smoothed())
        .unwrap_or(0.0);
    text.0 = format!("FPS: {fps:.0}  ({ms:.1} мс)\nWASD — бег, Shift — быстрее, Space — прыжок\nМышь — камера, колесо — зум, Esc — курсор");
}

fn toggle_overlay(keys: Res<ButtonInput<KeyCode>>, mut q: Query<&mut Visibility, With<FpsText>>) {
    if keys.just_pressed(KeyCode::F3) {
        if let Ok(mut v) = q.single_mut() {
            v.toggle_visible_hidden();
        }
    }
}
