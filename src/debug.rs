//! Отладочный оверлей: FPS, ячейка игрока, загруженные ячейки. F3 скрывает и показывает.
//!
//! Для автоматической проверки: переменная окружения `SKYREALM_SCREENSHOT=путь.png`
//! делает снимок экрана через несколько секунд и закрывает игру.

use crate::player::Player;
use crate::world::{streaming::TerrainStreamer, terrain};
use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};

pub struct DebugPlugin;

impl Plugin for DebugPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(FrameTimeDiagnosticsPlugin::default())
            .add_systems(Startup, spawn_overlay)
            .add_systems(Update, (update_overlay, toggle_overlay, auto_screenshot));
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

fn update_overlay(
    diag: Res<DiagnosticsStore>,
    streamer: Res<TerrainStreamer>,
    player: Query<(&Transform, &Player)>,
    mut q: Query<&mut Text, With<FpsText>>,
) {
    let Ok(mut text) = q.single_mut() else { return };
    let fps = diag
        .get(&FrameTimeDiagnosticsPlugin::FPS)
        .and_then(|d| d.smoothed())
        .unwrap_or(0.0);
    let ms = diag
        .get(&FrameTimeDiagnosticsPlugin::FRAME_TIME)
        .and_then(|d| d.smoothed())
        .unwrap_or(0.0);
    let (shown, pending) = streamer.stats();
    let (cell, pos, mode) = player
        .single()
        .map(|(t, p)| (terrain::cell_of(t.translation), t.translation, p.mode.name()))
        .unwrap_or((IVec2::ZERO, Vec3::ZERO, ""));
    text.0 = format!(
        "FPS: {fps:.0}  ({ms:.1} мс)\n\
         Позиция: {:.0}, {:.0}, {:.0}   ячейка {}, {}   режим: {mode}\n\
         Ячеек на экране: {shown}, строится: {pending}\n\
         WASD — движение, Shift — быстрее, Space — прыжок\n\
         Полёт: F или двойной Space; Space/Ctrl — вверх/вниз, F — прекратить\n\
         Мышь — камера, колесо — зум, Esc — курсор, F3 — скрыть",
        pos.x, pos.y, pos.z, cell.x, cell.y
    );
}

fn toggle_overlay(keys: Res<ButtonInput<KeyCode>>, mut q: Query<&mut Visibility, With<FpsText>>) {
    if keys.just_pressed(KeyCode::F3) {
        if let Ok(mut v) = q.single_mut() {
            v.toggle_visible_hidden();
        }
    }
}

fn auto_screenshot(
    mut commands: Commands,
    time: Res<Time>,
    streamer: Res<TerrainStreamer>,
    mut state: Local<(u8, f32)>,
    mut ready_at: Local<Option<f32>>,
    mut exit: MessageWriter<AppExit>,
) {
    let Ok(path) = std::env::var("SKYREALM_SCREENSHOT") else { return };
    let t = time.elapsed_secs();
    let (shown, pending) = streamer.stats();
    // Мир готов, когда весь видимый ландшафт достроен (или через 120 с на медленной машине).
    if ready_at.is_none() && ((t > 3.0 && shown > 0 && pending == 0) || t > 120.0) {
        *ready_at = Some(t);
    }
    // SKYREALM_SCREENSHOT_DELAY — снять через N секунд после готовности (например, чтобы обломки упали).
    let delay: f32 = std::env::var("SKYREALM_SCREENSHOT_DELAY").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0);
    if state.0 == 0 && ready_at.is_some_and(|r| t >= r + delay) {
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path));
        *state = (1, t);
    } else if state.0 == 1 && t > state.1 + 3.0 {
        exit.write(AppExit::Success);
        state.0 = 2;
    }
}
