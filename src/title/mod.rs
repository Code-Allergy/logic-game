/* MAIN MENU */
// This module contains the main menu for the game, which is displayed when the game is first launched.
// Takes in a target state to be active in
// Requires the 2dCamera to be setup in the main.rs file

use crate::theme::Theme;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui::Pressed;
use bevy::ui_widgets::{Activate, ActivateOnPress, Button};

use crate::GameState;
use crate::editor::EditorState;
use crate::editor::challenge::challenge_request;
use crate::editor::demo_map::progress::{DemoProgress, LessonState};
use crate::editor::demo_map::track::{self, StartAction};
use crate::editor::files::open_now;
use crate::sim::{LoadWorkspaceEvent, demos};

/// The line under the title: what the game is.
pub const TAGLINE: &str = "Build a computer from logic gates.";

/// The first button's label and, for Continue, the challenge it opens
/// (shown under it).
pub fn start_label(progress: Option<&DemoProgress>) -> (&'static str, Option<String>) {
    let action = demos::catalog()
        .ok()
        .zip(progress)
        .map(|(catalog, progress)| track::start_action(catalog, progress));
    match action {
        Some(StartAction::Lesson(_)) => ("Start", None),
        Some(StartAction::Continue(c)) => ("Continue", Some(c.title.clone())),
        Some(StartAction::Workshop) => ("Workshop", None),
        // No record (a tool, a test app): the workshop, as Start always was.
        None => ("Start", None),
    }
}

/// Whether this build can quit (not the web build: a page cannot close
/// its tab). The title menu's Exit and the Library drawer's Quit follow it.
pub const QUIT_AVAILABLE: bool = cfg!(not(target_arch = "wasm32"));

/* Main menu UI component */
#[derive(Component)]
struct MainMenu;

/* Button actions for the main menu */
#[derive(Component, Clone, Copy)]
pub enum MainMenuButtonAction {
    /// The first button: the first lesson for a new player, then the next
    /// challenge, then the workshop ([`track::start_action`]).
    Start,
    /// For a new player who knows their way: skip the lesson and open
    /// the workshop as it opens.
    SkipLesson,
    /// The demo map (the curriculum road).
    DemoMap,
    /// The editor with the workspace browser open (the player's saved
    /// and recent workspaces).
    Workspaces,
    /// Step to the next theme (`T` does the same anywhere).
    Theme,
    Exit,
}

/// The theme button's label: the current theme.
pub fn theme_button_label(theme: &Theme) -> String {
    use crate::theme::ThemeId;
    match theme.id {
        ThemeId::Day => "Theme: day".to_string(),
        ThemeId::Night => "Theme: night".to_string(),
        other => format!("Theme: {}", other.title()),
    }
}

fn setup_main_menu(
    mut commands: Commands,
    theme: Res<Theme>,
    art: Option<Res<crate::sim::art::CanvasArt>>,
    progress: Option<Res<DemoProgress>>,
) {
    spawn_main_menu(&mut commands, &theme, art.as_deref(), progress.as_deref());
}

/// Rebuild the menu in the new colours when the theme changes.
fn restyle_main_menu(
    mut commands: Commands,
    theme: Res<Theme>,
    art: Option<Res<crate::sim::art::CanvasArt>>,
    query: Query<Entity, With<MainMenu>>,
    progress: Option<Res<DemoProgress>>,
) {
    if !theme.is_changed() || theme.is_added() {
        return;
    }
    for entity in &query {
        commands.entity(entity).despawn();
    }
    spawn_main_menu(&mut commands, &theme, art.as_deref(), progress.as_deref());
}

fn spawn_main_menu(
    commands: &mut Commands,
    theme: &Theme,
    art: Option<&crate::sim::art::CanvasArt>,
    progress: Option<&DemoProgress>,
) {
    let palette = theme.palette;
    let font =
        |size: f32| art.map_or_else(|| TextFont::from_font_size(size), |a| a.fonts.name(size));
    let button = |action: MainMenuButtonAction| {
        (
            // Acts on press, as the menu always has.
            Button,
            ActivateOnPress,
            Hovered::default(),
            Node {
                width: Val::Px(220.0),
                height: Val::Px(52.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                border: UiRect {
                    bottom: Val::Px(6.0),
                    ..UiRect::all(Val::Px(2.5))
                },
                border_radius: BorderRadius::all(Val::Px(12.0)),
                ..default()
            },
            BorderColor::all(palette.ink),
            BackgroundColor(palette.raised),
            action,
        )
    };
    let label = |text: &str| (Text::new(text), font(20.0), TextColor(palette.text));
    let (start, next) = start_label(progress);
    let new_player = progress.is_some_and(|p| {
        matches!(
            demos::catalog().map(|c| track::start_action(c, p)),
            Ok(StartAction::Lesson(_))
        )
    });
    commands
        .spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(14.0),
                ..default()
            },
            MainMenu,
        ))
        .with_children(|parent| {
            parent.spawn((
                Text::new(crate::GAME_TITLE),
                font(56.0),
                TextColor(palette.text),
            ));
            // The version, small in the corner (for bug reports).
            parent.spawn((
                Text::new(format!("v{}", crate::GAME_VERSION)),
                font(14.0),
                TextColor(palette.text_secondary),
                Node {
                    position_type: PositionType::Absolute,
                    right: Val::Px(14.0),
                    bottom: Val::Px(10.0),
                    ..default()
                },
            ));
            parent.spawn((
                Text::new(TAGLINE),
                font(18.0),
                TextColor(palette.text_secondary),
                Node {
                    margin: UiRect::bottom(Val::Px(10.0)),
                    ..default()
                },
            ));
            let mut first = button(MainMenuButtonAction::Start);
            if next.is_some() {
                // "Continue" over the challenge it opens.
                first.3.width = Val::Px(300.0);
                first.3.height = Val::Px(66.0);
                first.3.flex_direction = FlexDirection::Column;
            }
            parent.spawn(first).with_children(|b| {
                b.spawn(label(start));
                if let Some(title) = &next {
                    b.spawn((
                        Text::new(title.clone()),
                        font(14.0),
                        TextColor(palette.text_secondary),
                    ));
                }
            });
            if new_player {
                parent
                    .spawn(button(MainMenuButtonAction::SkipLesson))
                    .with_child((
                        Text::new("Skip the lesson"),
                        font(16.0),
                        TextColor(palette.text_secondary),
                    ));
            }
            parent
                .spawn(button(MainMenuButtonAction::Workspaces))
                .with_child(label("My workspaces"));
            parent
                .spawn(button(MainMenuButtonAction::DemoMap))
                .with_child(label("Demo map"));
            parent
                .spawn(button(MainMenuButtonAction::Theme))
                .with_child(label(&theme_button_label(theme)));
            // A page cannot close its tab: the web build has no Exit.
            if QUIT_AVAILABLE {
                parent
                    .spawn(button(MainMenuButtonAction::Exit))
                    .with_child(label("Exit"));
            }
        });
}

/// Run a main menu button's action when it is activated (on press).
#[allow(clippy::too_many_arguments)]
fn main_menu_activate(
    activate: On<Activate>,
    actions: Query<&MainMenuButtonAction>,
    mut next_state: ResMut<NextState<GameState>>,
    mut exit: MessageWriter<AppExit>,
    mut theme: ResMut<Theme>,
    mut sfx: crate::audio::Sfx,
    mut progress: Option<ResMut<DemoProgress>>,
    mut editor: Option<ResMut<EditorState>>,
    mut load: MessageWriter<LoadWorkspaceEvent>,
    browser: Option<ResMut<crate::editor::browser::WorkspaceBrowser>>,
) {
    let Ok(action) = actions.get(activate.entity) else {
        return;
    };
    // Into the game: the start transition plays as the title goes
    // (`audio::cues::TitleCues`), so the button itself is silent.
    match action {
        MainMenuButtonAction::Start
        | MainMenuButtonAction::SkipLesson
        | MainMenuButtonAction::DemoMap
        | MainMenuButtonAction::Workspaces => {}
        MainMenuButtonAction::Theme => sfx.play(crate::audio::SoundId::MenuClick),
        MainMenuButtonAction::Exit => sfx.play(crate::audio::SoundId::MenuBack),
    }
    match action {
        MainMenuButtonAction::Start => {
            // The lesson or the next challenge opens as the workshop
            // starts (in place of the circuit it opens with); else the
            // workshop as it opens.
            let start = demos::catalog()
                .ok()
                .zip(progress.as_deref())
                .map(|(catalog, progress)| track::start_action(catalog, progress));
            if let Some(StartAction::Lesson(c) | StartAction::Continue(c)) = start {
                open_now(
                    editor.as_deref_mut(),
                    &mut load,
                    challenge_request(c, false),
                );
            }
            next_state.set(GameState::Simulating);
        }
        MainMenuButtonAction::SkipLesson => {
            if let Some(progress) = progress.as_deref_mut()
                && progress.set_lesson(LessonState::Skipped)
                && let Err(e) = progress.save()
            {
                warn!("Cannot save the demo map progress: {e}");
            }
            next_state.set(GameState::Simulating);
        }
        MainMenuButtonAction::DemoMap => next_state.set(GameState::DemoMap),
        MainMenuButtonAction::Workspaces => {
            if let Some(mut browser) = browser {
                browser.show();
            }
            next_state.set(GameState::Simulating);
        }
        MainMenuButtonAction::Theme => theme.cycle(),
        MainMenuButtonAction::Exit => {
            exit.write(AppExit::Success);
        }
    }
}

/// The pointer came onto a menu button: its hover sound, once (not while
/// it stays, nor when the menu is rebuilt under it).
fn main_menu_hover_sound(
    buttons: Query<(Ref<Hovered>, &MainMenuButtonAction), Changed<Hovered>>,
    mut sfx: crate::audio::Sfx,
) {
    if buttons
        .iter()
        .any(|(hovered, _)| hovered.get() && !hovered.is_added())
    {
        sfx.play(crate::audio::SoundId::MenuHover);
    }
}

/// Colour the main menu buttons by their pressed and hovered state.
fn main_menu_button_system(
    mut buttons: Query<(&Hovered, Has<Pressed>, &mut BackgroundColor), With<MainMenuButtonAction>>,
    theme: Res<Theme>,
) {
    let palette = theme.palette;
    for (hovered, pressed, mut color) in &mut buttons {
        let want = if pressed {
            palette.on
        } else if hovered.get() {
            palette.hover
        } else {
            palette.raised
        };
        color.set_if_neq(want.into());
    }
}

fn cleanup_main_menu(mut commands: Commands, query: Query<Entity, With<MainMenu>>) {
    for entity in &query {
        commands.entity(entity).despawn();
    }
}

pub struct MainMenuPlugin {
    pub state: GameState, // The state that this plugin will be active in
}

impl MainMenuPlugin {
    pub fn new(state: GameState) -> Self {
        Self { state }
    }
}

impl Plugin for MainMenuPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(main_menu_activate)
            .add_systems(OnEnter(self.state.clone()), setup_main_menu)
            .add_systems(
                Update,
                (
                    main_menu_hover_sound,
                    main_menu_button_system,
                    restyle_main_menu,
                )
                    .chain()
                    .run_if(in_state(self.state.clone())),
            )
            .add_systems(OnExit(self.state.clone()), cleanup_main_menu);
    }
}

#[cfg(test)]
mod tests {
    use bevy::state::app::StatesPlugin;

    use super::*;

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin))
            .init_resource::<Theme>()
            .add_message::<AppExit>()
            .add_message::<LoadWorkspaceEvent>()
            .init_state::<GameState>()
            .add_plugins(MainMenuPlugin::new(GameState::MainMenu));
        app.update();
        app
    }

    fn labels(app: &mut App) -> Vec<String> {
        let mut q = app.world_mut().query::<&Text>();
        let mut out: Vec<String> = q.iter(app.world()).map(|t| t.0.clone()).collect();
        out.sort();
        out
    }

    /// "My workspaces" goes to the editor with the workspace browser open.
    #[test]
    fn the_workspaces_button_opens_the_browser_in_the_editor() {
        let mut app = app();
        app.init_resource::<crate::editor::browser::WorkspaceBrowser>();
        assert!(labels(&mut app).iter().any(|l| l == "My workspaces"));
        let button = app
            .world_mut()
            .query::<(Entity, &MainMenuButtonAction)>()
            .iter(app.world())
            .find(|(_, a)| matches!(a, MainMenuButtonAction::Workspaces))
            .map(|(e, _)| e)
            .unwrap();
        app.world_mut().trigger(Activate { entity: button });
        app.update();
        assert!(
            app.world()
                .resource::<crate::editor::browser::WorkspaceBrowser>()
                .open
        );
        assert_eq!(
            app.world().resource::<State<GameState>>().get(),
            &GameState::Simulating
        );
    }

    /// Exit is on the menu where the build can quit (not on the web).
    #[test]
    fn exit_is_offered_where_the_build_can_quit() {
        let mut app = app();
        let labels = labels(&mut app);
        assert_eq!(
            labels.iter().any(|l| l == "Exit"),
            QUIT_AVAILABLE,
            "{labels:?}"
        );
        assert!(labels.iter().any(|l| l == "Start"));
    }

    fn app_with(progress: DemoProgress) -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin))
            .init_resource::<Theme>()
            .insert_resource(progress)
            .add_message::<AppExit>()
            .add_message::<LoadWorkspaceEvent>()
            .init_state::<GameState>()
            .add_plugins(MainMenuPlugin::new(GameState::MainMenu));
        app.update();
        app
    }

    fn press(app: &mut App, which: fn(&MainMenuButtonAction) -> bool) {
        let button = app
            .world_mut()
            .query::<(Entity, &MainMenuButtonAction)>()
            .iter(app.world())
            .find(|(_, a)| which(a))
            .map(|(e, _)| e)
            .expect("the button");
        app.world_mut().trigger(Activate { entity: button });
        app.update();
    }

    fn loaded(app: &mut App) -> Vec<String> {
        let messages = app.world().resource::<Messages<LoadWorkspaceEvent>>();
        // Every message still in the buffers, once.
        messages
            .get_cursor()
            .read(messages)
            .map(|m| m.name.clone())
            .collect()
    }

    /// A new player's Start opens the first lesson; the tagline says what
    /// the game is, and the lesson can be skipped from here.
    #[test]
    fn a_new_player_starts_with_the_lesson() {
        let mut app = app_with(DemoProgress::in_memory());
        let labels = labels(&mut app);
        for want in ["Start", TAGLINE, "Skip the lesson", "Demo map"] {
            assert!(labels.iter().any(|l| l == want), "{want}: {labels:?}");
        }
        press(&mut app, |a| matches!(a, MainMenuButtonAction::Start));
        let names = loaded(&mut app);
        assert_eq!(names, ["Light it up (challenge)"], "the lesson opens");
        app.update();
        assert_eq!(
            app.world().resource::<State<GameState>>().get(),
            &GameState::Simulating
        );
    }

    /// "Skip the lesson" records it and opens the workshop as it opens.
    #[test]
    fn skipping_the_lesson_from_the_title_records_it() {
        let mut app = app_with(DemoProgress::in_memory());
        press(&mut app, |a| matches!(a, MainMenuButtonAction::SkipLesson));
        assert_eq!(
            app.world().resource::<DemoProgress>().lesson(),
            LessonState::Skipped
        );
        assert!(
            loaded(&mut app).is_empty(),
            "nothing in place of the usual circuit"
        );
    }

    /// A returning player continues with the next challenge, named on the
    /// button; with the track done, the button is the workshop.
    #[test]
    fn a_returning_player_continues_then_reaches_the_workshop() {
        let mut progress = DemoProgress::in_memory();
        progress.set_lesson(LessonState::Done);
        progress.mark_completed("first_light");
        progress.mark_completed("and_from_nand");
        let mut app = app_with(progress.clone());
        let shown = labels(&mut app);
        assert!(shown.iter().any(|l| l == "Continue"), "{shown:?}");
        assert!(shown.iter().any(|l| l == "XOR from NAND"), "{shown:?}");
        assert!(!shown.iter().any(|l| l == "Skip the lesson"));
        press(&mut app, |a| matches!(a, MainMenuButtonAction::Start));
        assert_eq!(loaded(&mut app), ["XOR from NAND (challenge)"]);

        for c in &demos::catalog().unwrap().challenges {
            progress.mark_completed(&c.id);
        }
        let mut app = app_with(progress);
        assert!(labels(&mut app).iter().any(|l| l == "Workshop"));
        press(&mut app, |a| matches!(a, MainMenuButtonAction::Start));
        assert!(loaded(&mut app).is_empty(), "the workshop as it opens");
    }

    /// The menu offers only settings that exist: the theme, which the
    /// button switches, and the menu follows it.
    #[test]
    fn the_theme_button_switches_day_and_night() {
        let mut app = app();
        assert!(labels(&mut app).iter().any(|l| l == "Theme: day"));
        let theme_button = app
            .world_mut()
            .query::<(Entity, &MainMenuButtonAction)>()
            .iter(app.world())
            .find(|(_, a)| matches!(a, MainMenuButtonAction::Theme))
            .map(|(e, _)| e)
            .unwrap();
        // What the button widget sends when it is pressed.
        app.world_mut().trigger(Activate {
            entity: theme_button,
        });
        app.update();
        assert!(app.world().resource::<Theme>().is_night());
        app.update();
        let labels = labels(&mut app);
        assert!(labels.iter().any(|l| l == "Theme: night"), "{labels:?}");
        assert_eq!(
            labels.iter().filter(|l| l.starts_with("Theme")).count(),
            1,
            "the menu is rebuilt, not doubled"
        );
        let menus = app
            .world_mut()
            .query_filtered::<(), With<MainMenu>>()
            .iter(app.world())
            .count();
        assert_eq!(menus, 1);
    }
}
