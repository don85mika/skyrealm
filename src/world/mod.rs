//! Мир: освещение, небо, море, ландшафт со стримингом.

pub mod grass;
pub mod ice;
pub mod physics;
pub mod props;
pub mod streaming;
pub mod terrain;

use bevy::prelude::*;

pub struct WorldPlugin;

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            streaming::StreamingPlugin,
            grass::GrassPlugin,
            ice::IcePlugin,
            physics::PhysicsSetupPlugin,
            props::PropsPlugin,
        ))
            .add_systems(Startup, (spawn_lighting, spawn_sea));
    }
}

fn spawn_lighting(mut commands: Commands) {
    commands.insert_resource(GlobalAmbientLight {
        color: Color::srgb(0.75, 0.85, 1.0),
        brightness: 500.0,
        ..default()
    });
    commands.spawn((
        DirectionalLight {
            illuminance: 9_000.0,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(0.0, 0.0, 0.0).looking_at(Vec3::new(-0.4, -0.8, -0.6), Vec3::Y),
    ));
}

/// Море вокруг острова: большая плоскость на уровне моря. Настоящая вода — на этапе 5.
fn spawn_sea(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.spawn((
        Name::new("Море"),
        Mesh3d(meshes.add(Plane3d::default().mesh().size(8000.0, 8000.0))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgba(0.18, 0.52, 0.75, 0.85),
            perceptual_roughness: 0.15,
            alpha_mode: AlphaMode::Blend,
            // Видно и сверху, и снизу.
            cull_mode: None,
            double_sided: true,
            ..default()
        })),
        Transform::from_xyz(0.0, terrain::SEA_LEVEL, 0.0),
    ));
}
