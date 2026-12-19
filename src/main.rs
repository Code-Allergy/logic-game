// Release builds on Windows are a GUI program: no console window beside
// the game (debug builds keep it, for the log).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::env;

use bevy::prelude::*;
use bevy_egui::EguiPlugin;

#[cfg(feature = "inspector")]
use bevy_inspector_egui::quick::WorldInspectorPlugin;

use gate_quest::audio::GameAudioPlugin;
use gate_quest::configure_camera_scaling;
use gate_quest::editor::EditorPlugin;
use gate_quest::settings::{Settings, SettingsPlugin};
use gate_quest::sim::SimulationPlugin;
use gate_quest::storage::StoragePlugin;
use gate_quest::temp::GateComponentSelectionEvent;
use gate_quest::theme::{Theme, ThemePlugin};
use gate_quest::title::MainMenuPlugin;
use gate_quest::ui_style::WorkshopUiPlugin;
use gate_quest::{
    GAME_TITLE, GAME_WEB_TAG, GameState, UiPointerState, initial_startup_system,
    update_ui_pointer_state,
};
use gate_quest::{key_pan_camera, pan_camera, zoom_camera};

fn main() {
    let disable_egui = env::var_os("GATEQUEST_DISABLE_EGUI").is_some();
    let disable_editor = env::var_os("GATEQUEST_DISABLE_EDITOR").is_some();

    // Before anything opens the audio output (docs/audio.md, Web).
    #[cfg(target_arch = "wasm32")]
    gate_quest::audio::web::capture_audio_contexts();

    let mut app = App::new();

    // The saved settings, read now so the window opens in the saved mode
    // (fullscreen, vsync); `SettingsPlugin` keeps this resource.
    let settings = Settings::for_player();
    let video = settings.video;
    app.insert_resource(settings);

    // The game has no gamepad input, so Bevy is built without gilrs (see
    // Cargo.toml): an unplugged pad with rumble can't flood the log with
    // force-feedback errors every 50 ms.
    // Cranelift (the `jit` feature) logs every function it defines at info
    // level, with the whole function's IR: about 1.2 MB per compile of the
    // NES console, written from the JIT compile thread.
    let log_filter = format!(
        "{},cranelift_jit=warn,cranelift_codegen=warn,cranelift_module=warn",
        bevy::log::DEFAULT_FILTER
    );
    let mut app = app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: GAME_TITLE.to_string(),
                    canvas: Some(GAME_WEB_TAG.to_owned()),
                    fit_canvas_to_parent: true,
                    prevent_default_event_handling: true,
                    mode: if cfg!(target_arch = "wasm32") {
                        bevy::window::WindowMode::Windowed
                    } else {
                        video.window_mode()
                    },
                    present_mode: video.present_mode(),
                    ..default()
                }),
                ..default()
            })
            // The sound files have no `.meta` files beside them: do not
            // ask for them (on the web each is a request that fails, and a
            // host that answers a missing file with a page breaks the
            // load).
            .set(AssetPlugin {
                file_path: asset_folder(),
                meta_check: bevy::asset::AssetMetaCheck::Never,
                ..default()
            })
            .set(bevy::log::LogPlugin {
                filter: log_filter,
                ..default()
            }),
    );

    if !disable_egui {
        app = app.add_plugins((EguiPlugin::default(), WorkshopUiPlugin));
    }

    #[cfg(feature = "inspector")]
    if !disable_egui {
        app = app.add_plugins(WorldInspectorPlugin::new());
    }

    app.add_plugins((StoragePlugin, ThemePlugin, SettingsPlugin, GameAudioPlugin))
        .add_plugins(MainMenuPlugin {
            state: GameState::MainMenu,
        })
        .add_plugins(SimulationPlugin::new(GameState::Simulating));

    if !disable_editor {
        app = app.add_plugins(EditorPlugin);
    }

    app = app
        .init_state::<GameState>()
        .insert_resource(UiPointerState::default())
        .add_message::<GateComponentSelectionEvent>()
        .insert_resource(ClearColor(Theme::default().palette.bench))
        .add_systems(
            Startup,
            (
                || info!("{GAME_TITLE} {}", gate_quest::GAME_VERSION),
                initial_startup_system.before(configure_camera_scaling),
                configure_camera_scaling,
            ),
        )
        .add_plugins(gate_quest::touch::TouchPlugin(GameState::Simulating))
        .add_systems(
            Update,
            (zoom_camera, pan_camera, key_pan_camera).run_if(in_state(GameState::Simulating)),
        );

    if !disable_egui {
        app = app.add_systems(
            bevy_egui::EguiPrimaryContextPass,
            (
                update_ui_pointer_state,
                gate_quest::touch::touch_tools_card_system.run_if(in_state(GameState::Simulating)),
            ),
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        app = app.add_systems(Update, set_window_icon);
    }

    #[cfg(feature = "mcp")]
    if env::args().any(|arg| arg == "--mcp") {
        serve_mcp(app);
    }

    app.run();
}

/// Give the primary window the game's icon (`gate_quest::icon`), once its
/// winit window exists: the title bar and the taskbar on Windows and X11.
/// (macOS takes the bundle's icon and Wayland the desktop file's; winit
/// ignores the call there.) Runs on the main thread, where winit wants it.
#[cfg(not(target_arch = "wasm32"))]
fn set_window_icon(
    mut done: Local<bool>,
    windows: Query<Entity, With<bevy::window::PrimaryWindow>>,
    _main_thread: bevy::ecs::system::NonSendMarker,
) {
    if *done {
        return;
    }
    let Ok(entity) = windows.single() else {
        return;
    };
    bevy::winit::WINIT_WINDOWS.with_borrow(|winit_windows| {
        let Some(window) = winit_windows.get_window(entity) else {
            return;
        };
        const SIZE: u32 = 64;
        match winit::window::Icon::from_rgba(gate_quest::icon::rgba(SIZE), SIZE, SIZE) {
            Ok(icon) => window.set_window_icon(Some(icon)),
            Err(e) => warn!("Window icon: {e}"),
        }
        *done = true;
    });
}

/// The assets folder: `assets` beside the executable (Bevy's default;
/// under `cargo run`, the package's), except in a macOS `.app` bundle,
/// where it is `Contents/Resources/assets` (the release workflow puts it
/// there: `Contents/MacOS` is for code).
fn asset_folder() -> String {
    #[cfg(target_os = "macos")]
    if let Some(resources) = std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.parent()?.join("Resources/assets")))
        .filter(|dir| dir.is_dir())
    {
        return resources.to_string_lossy().into_owned();
    }
    "assets".to_string()
}

/// `--mcp`: serve the MCP tools on the open workspace, over HTTP on this
/// machine (`docs/mcp-server.md`), and start in the editor.
#[cfg(feature = "mcp")]
fn serve_mcp(app: &mut App) {
    use gate_quest::editor::workspace::{WorkspaceStore, player_data_dir};
    use gate_quest::mcp::app::{McpAppPlugin, link};
    use gate_quest::mcp::http::serve;
    use gate_quest::mcp::server::Server;
    use gate_quest::mcp::session::Session;

    let (link, inbox) = link();
    let store = WorkspaceStore::player();
    let server = Server::new(Session::with_app(store, Box::new(link)));
    match serve(server, player_data_dir()) {
        Ok(endpoint) => {
            println!(
                "MCP server: {} (token in {})",
                endpoint.url,
                match &endpoint.file {
                    Some(file) => file.display().to_string(),
                    None => "no file: it could not be written".to_string(),
                }
            );
            app.add_plugins(McpAppPlugin::new(inbox))
                .insert_state(GameState::Simulating);
        }
        Err(e) => eprintln!("MCP server: not started: {e}"),
    }
}
