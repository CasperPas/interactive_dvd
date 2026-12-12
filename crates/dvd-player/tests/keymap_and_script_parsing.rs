//! Key mapping per context and script parsing.

use dvd_core::trace::Step;
use dvd_core::vm::{Direction, Event, MenuKind};
use dvd_player::input::{KeyContext, PlayerCommand, command_for_key};
use dvd_player::script::{ScriptStep, parse_script};
use eframe::egui::Key;

const MENU: KeyContext = KeyContext {
    interactive: true,
    buttons_shown: true,
};
const TITLE: KeyContext = KeyContext {
    interactive: true,
    buttons_shown: false,
};
const PLAIN: KeyContext = KeyContext {
    interactive: false,
    buttons_shown: false,
};

#[test]
fn arrows_move_the_highlight_over_menus_and_seek_otherwise() {
    assert_eq!(
        command_for_key(Key::ArrowDown, MENU),
        Some(PlayerCommand::Vm(Event::Direction(Direction::Down)))
    );
    assert_eq!(
        command_for_key(Key::ArrowRight, TITLE),
        Some(PlayerCommand::SeekBy(5.0))
    );
    assert_eq!(
        command_for_key(Key::ArrowUp, PLAIN),
        Some(PlayerCommand::SeekBy(60.0))
    );
}

#[test]
fn dvd_keys_exist_only_for_interactive_files() {
    assert_eq!(
        command_for_key(Key::M, TITLE),
        Some(PlayerCommand::Vm(Event::MenuCall(MenuKind::Root)))
    );
    assert_eq!(
        command_for_key(Key::T, TITLE),
        Some(PlayerCommand::Vm(Event::MenuCall(MenuKind::Title)))
    );
    assert_eq!(
        command_for_key(Key::Backspace, MENU),
        Some(PlayerCommand::Vm(Event::Resume))
    );
    assert_eq!(
        command_for_key(Key::Num3, MENU),
        Some(PlayerCommand::Vm(Event::ButtonSelect(3)))
    );
    assert_eq!(
        command_for_key(Key::Enter, MENU),
        Some(PlayerCommand::Activate)
    );
    for key in [
        Key::M,
        Key::T,
        Key::Backspace,
        Key::Num3,
        Key::Enter,
        Key::G,
        Key::C,
    ] {
        assert_eq!(command_for_key(key, PLAIN), None, "{key:?}");
    }
    assert_eq!(
        command_for_key(Key::C, TITLE),
        Some(PlayerCommand::CycleSeekScope)
    );
}

#[test]
fn shared_keys_work_everywhere() {
    for ctx in [MENU, TITLE, PLAIN] {
        assert_eq!(
            command_for_key(Key::Space, ctx),
            Some(PlayerCommand::TogglePause)
        );
        assert_eq!(
            command_for_key(Key::PageDown, ctx),
            Some(PlayerCommand::NextChapter)
        );
        assert_eq!(
            command_for_key(Key::P, ctx),
            Some(PlayerCommand::PrevChapter)
        );
        assert_eq!(
            command_for_key(Key::A, ctx),
            Some(PlayerCommand::CycleAudio)
        );
        assert_eq!(
            command_for_key(Key::S, ctx),
            Some(PlayerCommand::CycleSubtitle)
        );
        assert_eq!(command_for_key(Key::Q, ctx), Some(PlayerCommand::Quit));
    }
    assert_eq!(command_for_key(Key::Z, TITLE), None);
}

#[test]
fn scripts_mix_scenario_and_player_steps() {
    let text = "start  # first play\nwait-buttons\nhover-button 2\nclick 100 120\ncapture menu-1\nkey ArrowDown\nsleep 250\nplay-cell vts2t/v1c3 2\nfor-each-button\nactivate\nquit\n";
    let script = parse_script("demo", text).expect("parses");
    let steps: Vec<_> = script.steps.iter().map(|l| l.step.clone()).collect();
    assert_eq!(steps[0], ScriptStep::Nav(Step::Event(Event::Start)));
    assert_eq!(steps[1], ScriptStep::Nav(Step::WaitButtons));
    assert_eq!(steps[2], ScriptStep::HoverButton(2));
    assert_eq!(steps[3], ScriptStep::Click(100.0, 120.0));
    assert_eq!(steps[4], ScriptStep::Capture("menu-1".into()));
    assert_eq!(steps[5], ScriptStep::Key(Key::ArrowDown));
    assert_eq!(
        steps[6],
        ScriptStep::Sleep(std::time::Duration::from_millis(250))
    );
    assert_eq!(steps[7], ScriptStep::PlayCell("vts2t/v1c3".into(), 2.0));
    assert_eq!(steps[8], ScriptStep::Nav(Step::ForEachButton));
    assert_eq!(
        steps[9],
        ScriptStep::Nav(Step::Event(Event::ButtonActivate))
    );
    assert_eq!(steps[10], ScriptStep::Quit);
    assert_eq!(script.steps[2].line, 3);
}

#[test]
fn bad_scripts_are_rejected_with_the_line() {
    let err = parse_script("x", "start\ncapture ../evil\n").expect_err("path rejected");
    assert!(err.contains("line 2"), "{err}");
    assert!(parse_script("x", "key NoSuchKey").is_err());
    assert!(parse_script("x", "jump 3").is_err());
    assert!(parse_script("x", "for-each-button\nfor-each-button").is_err());
}
