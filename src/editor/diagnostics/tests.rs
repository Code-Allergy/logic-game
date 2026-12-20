use super::*;
use crate::sim::diagnostics::Diagnostic;

fn key(revision: u64) -> Key {
    Key {
        circuit: Uuid::nil(),
        revision,
        build: None,
    }
}

fn item(kind: Kind, target: bool) -> Diagnostic {
    Diagnostic {
        kind,
        message: format!("{kind:?} somewhere in the circuit, in words"),
        target: target.then_some(Target {
            circuit: Uuid::nil(),
            gate: Some(Uuid::from_u128(7)),
            wire: None,
        }),
    }
}

/// A panel holding `items` as its newest report.
fn panel_with(items: Vec<Diagnostic>) -> DiagnosticsPanel {
    let mut panel = DiagnosticsPanel::default();
    panel.cache.observe(key(1), 1.0);
    panel.cache.store(key(1), Arc::new(Report { items }));
    panel
}

#[test]
fn nothing_is_analysed_until_the_circuit_settles() {
    let mut cache = Cache::default();
    assert_eq!(cache.wanted(), None);
    cache.observe(key(1), 0.1);
    assert_eq!(cache.wanted(), None, "just changed");
    cache.observe(key(1), 0.5);
    assert_eq!(cache.wanted(), Some(key(1)));
}

#[test]
fn a_state_already_analysed_is_not_analysed_again() {
    let mut cache = Cache::default();
    cache.observe(key(1), 1.0);
    cache.store(key(1), Arc::new(Report::default()));
    assert!(cache.is_current());
    for _ in 0..100 {
        cache.observe(key(1), 0.016);
        assert_eq!(cache.wanted(), None);
    }
    // An edit: stale at once, wanted when it settles, and the old list
    // stays on show meanwhile.
    cache.observe(key(2), 0.016);
    assert!(!cache.is_current());
    assert!(cache.report().is_some());
    assert_eq!(cache.wanted(), None);
    cache.observe(key(2), 0.5);
    assert_eq!(cache.wanted(), Some(key(2)));
    cache.store(key(2), Arc::new(Report::default()));
    assert_eq!(cache.wanted(), None);
    // A build error is part of the state too.
    let failed = Key {
        build: Some(3),
        ..key(2)
    };
    cache.observe(failed, 0.5);
    cache.observe(failed, 0.5);
    assert_eq!(cache.wanted(), Some(failed));
}

#[test]
fn a_reload_forgets_a_result_whose_key_comes_back() {
    let mut cache = Cache::default();
    cache.observe(key(3), 1.0);
    cache.store(key(3), Arc::new(Report::default()));
    cache.reset();
    assert!(cache.report().is_none());
    cache.observe(key(3), 0.0);
    cache.observe(key(3), 1.0);
    assert_eq!(cache.wanted(), Some(key(3)));
}

#[test]
fn f8_walks_the_entries_that_have_a_place_and_wraps() {
    let mut panel = panel_with(vec![
        item(Kind::MultipleDrivers, true),
        item(Kind::Invalid, false),
        item(Kind::NoEffect, true),
        item(Kind::UnusedPort, true),
    ]);
    assert_eq!(panel.next_index(false), Some(0));
    panel.jump_to(0);
    assert_eq!(panel.current, Some(0));
    assert_eq!(
        panel.next_index(false),
        Some(2),
        "the one without a place is skipped"
    );
    panel.jump_to(2);
    assert_eq!(panel.next_index(false), Some(3));
    panel.jump_to(3);
    assert_eq!(panel.next_index(false), Some(0), "wraps");
    assert_eq!(panel.next_index(true), Some(2), "Shift+F8 goes back");
    panel.jump_to(0);
    assert_eq!(panel.next_index(true), Some(3), "back wraps too");
    // Entries without a place cannot be jumped to.
    let before = panel.current;
    panel.jump_to(1);
    assert_eq!(panel.current, before);
    // Nothing to walk.
    assert_eq!(DiagnosticsPanel::default().next_index(false), None);
    assert_eq!(
        panel_with(vec![item(Kind::Loop, false)]).next_index(false),
        None
    );
}

#[test]
fn a_jump_is_pending_until_it_is_carried_out() {
    let mut panel = panel_with(vec![item(Kind::NoEffect, true)]);
    assert!(!panel.jumping());
    panel.jump_to(0);
    assert!(panel.jumping());
}

#[test]
fn counts_read_in_words() {
    assert_eq!(counts_text(0, 0), "No problems");
    assert_eq!(counts_text(1, 0), "1 error");
    assert_eq!(counts_text(2, 0), "2 errors");
    assert_eq!(counts_text(0, 1), "1 warning");
    assert_eq!(counts_text(2, 5), "2 errors · 5 warnings");
    let panel = panel_with(vec![item(Kind::Loop, true), item(Kind::NoEffect, true)]);
    assert_eq!(panel.counts(), Some((1, 1)));
}

/// A guided lesson that has not been checked yet shows no warnings (a
/// lone Input just placed drives nothing), but errors still show.
#[test]
fn a_guided_lesson_holds_its_warnings_until_the_first_check() {
    assert_eq!(counts_shown(Some((0, 1)), true), Some((0, 0)));
    assert_eq!(counts_shown(Some((2, 3)), true), Some((2, 0)));
    assert_eq!(counts_shown(Some((0, 1)), false), Some((0, 1)));
    assert_eq!(counts_shown(None, true), None);
}

/// The list fits the room the layout keeps for it (beside the inspector
/// column), at the smallest window, with more entries than fit, long
/// messages and every kind: no row is wider than the card, and the
/// header's buttons stay inside it.
#[test]
fn the_panel_fits_its_room_at_1280_by_720() {
    let theme = Theme::day();
    let ctx = crate::ui_style::test_ui::ctx(&theme);
    let layout = HudLayout::new(Vec2::new(1280.0, 720.0));
    let rect = layout.build_details_rect();
    let frame = card(&theme.palette);
    let inner = rect.width() - frame.total_margin().sum().x;
    let mut items = Vec::new();
    for kind in Kind::ALL {
        for i in 0..6 {
            items.push(Diagnostic {
                kind,
                message: format!(
                    "In chip a_rather_long_chip_name: input carry_in of AND \"gate number {i}\" \
                     is not connected: it reads 0."
                ),
                target: Some(Target {
                    circuit: Uuid::nil(),
                    gate: None,
                    wire: None,
                }),
            });
        }
    }
    let report = Report { items };
    let measured = crate::ui_style::test_ui::measure(&ctx, |ui| {
        ui.set_width(inner);
        ui.set_max_height(rect.height() - frame.total_margin().sum().y);
        contents(
            ui,
            &theme.palette,
            &report,
            Some(3),
            true,
            Some("Edit 12 not applied; the previous circuit keeps running."),
        );
    });
    assert!(
        measured.width() <= inner + 0.5,
        "{} wide in {inner}",
        measured.width()
    );
    assert!(
        measured.height() <= rect.height(),
        "{} tall in {}",
        measured.height(),
        rect.height()
    );
    // The same in the full layout.
    let layout = HudLayout::new(Vec2::new(1920.0, 1080.0));
    let rect = layout.build_details_rect();
    let inner = rect.width() - frame.total_margin().sum().x;
    let measured = crate::ui_style::test_ui::measure(&ctx, |ui| {
        ui.set_width(inner);
        ui.set_max_height(rect.height() - frame.total_margin().sum().y);
        contents(ui, &theme.palette, &report, None, false, None);
    });
    assert!(
        measured.width() <= inner + 0.5,
        "{} in {inner}",
        measured.width()
    );
}

/// What the status pill says fits its room, with the biggest counts.
#[test]
fn the_pill_fits_its_room_with_big_counts() {
    use crate::sim::CompileFailure;
    let theme = Theme::day();
    let ctx = crate::ui_style::test_ui::ctx(&theme);
    let p = theme.palette;
    let failure = |loops: bool| CompileFailure {
        revision: 1,
        messages: Vec::new(),
        loop_gates: Vec::new(),
        loops: if loops {
            vec![vec![crate::sim::LoopNode {
                path: Vec::new(),
                gate: Uuid::nil(),
            }]]
        } else {
            Vec::new()
        },
        issues: Vec::new(),
    };
    let cases = [
        (None, false, 99_999, Some((0, 0))),
        (None, false, 99_999, Some((99, 99))),
        (None, false, 99_999, Some((999, 0))),
        (None, false, 99_999, Some((0, 9_999))),
        (None, true, 5, None),
        (Some(failure(true)), false, 5, Some((99, 99))),
        (Some(failure(false)), false, 5, Some((999, 9_999))),
    ];
    for (error, building, parts, counts) in cases {
        let (dot, text, note) =
            crate::editor::hud::pill_text(&p, error.as_ref(), building, parts, counts);
        let rect = crate::ui_style::test_ui::measure(&ctx, |ui| {
            crate::editor::hud::status_card(ui, &p, dot, &text, note.as_deref());
        });
        assert!(
            rect.width() <= crate::ui_style::STATUS_WIDTH,
            "{text} / {note:?}: {}",
            rect.width()
        );
    }
}

#[test]
fn the_pill_names_what_is_wrong() {
    let theme = Theme::day();
    let p = theme.palette;
    use crate::editor::hud::pill_text;
    assert_eq!(
        pill_text(&p, None, false, 3, Some((0, 0))).1,
        "Built · 3 parts"
    );
    assert_eq!(pill_text(&p, None, false, 1, None).1, "Built · 1 part");
    assert_eq!(pill_text(&p, None, false, 3, Some((0, 2))).1, "2 warnings");
    assert_eq!(pill_text(&p, None, false, 3, Some((1, 2))).1, "1 error");
    assert_eq!(
        pill_text(&p, None, false, 3, Some((1, 2))).2.as_deref(),
        Some("2 warn")
    );
    assert_eq!(
        pill_text(&p, None, false, 3, Some((0, 250))).1,
        "99+ warnings"
    );
    assert_eq!(pill_text(&p, None, true, 3, None).1, "Building…");
}

/// F8 and Shift+F8 are rows of the shortcuts table (so the cheat sheet
/// lists them) and nothing else fires them.
#[test]
fn f8_is_in_the_shortcuts_table() {
    use crate::editor::shortcuts::{Action, Group, SHORTCUTS, chords, fired, input_label, rows};
    let press = |shift: bool, cmd: bool| {
        let mut keys = ButtonInput::<KeyCode>::default();
        if shift {
            keys.press(KeyCode::ShiftLeft);
        }
        if cmd {
            keys.press(KeyCode::ControlLeft);
        }
        keys.clear();
        keys.press(KeyCode::F8);
        keys
    };
    assert!(fired(&press(false, false), Action::NextDiagnostic));
    assert!(!fired(&press(false, false), Action::PrevDiagnostic));
    assert!(fired(&press(true, false), Action::PrevDiagnostic));
    assert!(!fired(&press(true, false), Action::NextDiagnostic));
    assert!(
        !fired(&press(false, true), Action::NextDiagnostic),
        "Ctrl+F8 is not F8"
    );
    assert_eq!(chords(Action::NextDiagnostic).len(), 1);
    let listed: Vec<String> = rows(Group::View).map(input_label).collect();
    assert!(listed.iter().any(|i| i == "F8"), "{listed:?}");
    assert!(listed.iter().any(|i| i == "Shift+F8"), "{listed:?}");
    assert!(SHORTCUTS.iter().any(|s| s.action == Action::PrevDiagnostic));
}
