//! `gate_quest` library root.
//!
//! Exposes all public modules and shared constants used by `main.rs`.

use bevy::{camera::ScalingMode, prelude::*, window::PrimaryWindow};
use bevy_egui::EguiContexts;

pub mod audio;
pub mod camera;
pub mod editor;
pub mod fonts;
pub mod icon;
pub mod mcp;
pub mod settings;
pub mod sim;
pub mod storage;
pub mod theme;
pub mod title;
pub mod touch;
pub mod ui_style;
pub mod workbench;

pub mod temp {
    use bevy::prelude::*;

    pub const CONNECTION_Z_LEVEL: f32 = -10.0;

    /// A gate was clicked.
    #[derive(Message, Clone)]
    pub struct GateComponentSelectionEvent {
        pub entity: Entity,
    }
}

pub const WORKSPACE_DIR: &str = "./workspaces";
pub const DEFAULT_WORKSPACE_EXT: &str = ".json";
pub const SIMULATION_TICK_RATE: f64 = 10.0;
pub const GAME_TITLE: &str = "GateQuest";
/// The game's version: `GATEQUEST_VERSION` at build time (the release
/// workflow sets it from the tag, without the `v`), else the package's.
pub const GAME_VERSION: &str = match option_env!("GATEQUEST_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};
pub const GAME_WEB_TAG: &str = "#gatequest-canvas";

#[derive(Component)]
pub struct MainCamera;

#[derive(Resource, Default, PartialEq)]
pub struct UiPointerState {
    pub over_egui: bool,
    /// A text field has the keyboard: canvas keys (arrows) are ignored.
    pub wants_keyboard: bool,
}

#[derive(States, Debug, Clone, Eq, PartialEq, Hash, Default)]
pub enum GameState {
    #[default]
    MainMenu,
    Loading,
    Simulating,
    /// The demo map: the curriculum road, a level's demos and the gallery
    /// (`editor::demo_map`). The circuit stays loaded, hidden and paused.
    DemoMap,
    Paused,
    Settings,
}

/// Height of the canvas camera above the bench (world z).
pub const CAMERA_Z: f32 = 1000.0;
/// How far in front of and behind its near plane the canvas camera
/// draws: room for every layer (the bench at -1000, wires at
/// [`temp::CONNECTION_Z_LEVEL`], parts and marks above).
pub const CAMERA_DEPTH: f32 = 10_000.0;

/// The canvas camera. Its clipping planes are set here, not only when a
/// circuit is fitted: Bevy's 2D default (near -1000, far 1000) shows only
/// world z from 0 to 2000 for a camera at [`CAMERA_Z`], which culled the
/// wires, the part bodies and the bench while the first workspace of a
/// session was empty (the fit returns early with nothing to fit).
pub fn main_camera() -> impl Bundle {
    (
        Camera2d,
        MainCamera,
        Projection::Orthographic(OrthographicProjection {
            near: -CAMERA_DEPTH,
            far: CAMERA_DEPTH,
            ..OrthographicProjection::default_2d()
        }),
        Transform::from_xyz(0.0, 0.0, CAMERA_Z),
    )
}

pub fn initial_startup_system(mut commands: Commands, mut _ctx: EguiContexts) {
    commands.spawn(main_camera());
}

pub fn update_ui_pointer_state(mut state: ResMut<UiPointerState>, mut contexts: EguiContexts) {
    let (over_egui, wants_keyboard) = match contexts.ctx_mut() {
        Ok(ctx) => (ctx.is_pointer_over_egui(), ctx.egui_wants_keyboard_input()),
        Err(_) => (false, false),
    };
    state.set_if_neq(UiPointerState {
        over_egui,
        wants_keyboard,
    });
}

pub fn configure_camera_scaling(
    windows: Query<&Window, With<PrimaryWindow>>,
    mut cameras: Query<&mut Projection, With<MainCamera>>,
) -> Result {
    let window = windows.single()?;
    let height = window.height().max(1.0);
    let mut projection = cameras.single_mut()?;

    if let Projection::Orthographic(ortho) = projection.as_mut() {
        ortho.scaling_mode = ScalingMode::FixedVertical {
            viewport_height: height,
        };
    }
    Ok(())
}

pub use camera::{key_pan_camera, pan_camera, zoom_camera};

#[cfg(test)]
mod tests {
    use super::*;

    /// The world z range the camera draws, from its projection.
    fn drawn_z(world: &mut World) -> (f32, f32) {
        let (projection, transform) = world
            .query_filtered::<(&Projection, &Transform), With<MainCamera>>()
            .single(world)
            .unwrap();
        let Projection::Orthographic(ortho) = projection else {
            panic!("an orthographic camera");
        };
        // The camera looks down -z: view z = world z - camera z, drawn
        // from -far to -near.
        let z = transform.translation.z;
        (z - ortho.far, z - ortho.near)
    }

    /// Bug: with an empty first workspace (the first lesson) the camera
    /// kept Bevy's 2D planes until a circuit was fitted, and the wires,
    /// the part bodies and the bench were culled. The camera draws every
    /// layer from the start, with no fit.
    #[test]
    fn the_camera_draws_every_canvas_layer_before_any_fit() {
        let mut world = World::new();
        world.spawn(main_camera());
        let (low, high) = drawn_z(&mut world);
        for (what, z) in [
            ("the bench", -1000.0),
            ("wires", temp::CONNECTION_Z_LEVEL - 1.0),
            ("wire pills", -5.0),
            ("parts", 0.0),
            ("marks on top", 10.0),
        ] {
            assert!(
                low < z && z < high,
                "{what} at z {z} is outside {low}..{high}"
            );
        }
    }
}
