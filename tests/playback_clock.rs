use std::time::{Duration, Instant};

use bte::player::clock::{PlaybackClock, PlaybackState};
use bte::player::controls::{Control, SPEEDS, SeekTarget, map_key, step_speed};
use bte::player::scheduler::{FrameAction, SchedulerConfig, decide};
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers};

fn secs(base: Instant, s: f64) -> Instant {
    base + Duration::from_secs_f64(s)
}

fn approx(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "{a} != {b}");
}

#[test]
fn clock_starts_paused_and_does_not_advance() {
    let t0 = Instant::now();
    let clock = PlaybackClock::new(10.0, 1.0, t0);
    assert_eq!(clock.state(), PlaybackState::Paused);
    approx(clock.position_at(secs(t0, 5.0)), 10.0);
}

#[test]
fn clock_advances_in_real_time_when_playing() {
    let t0 = Instant::now();
    let mut clock = PlaybackClock::new(0.0, 1.0, t0);
    clock.play_at(t0);
    approx(clock.position_at(secs(t0, 2.5)), 2.5);
}

#[test]
fn speed_scales_media_time() {
    let t0 = Instant::now();
    let mut clock = PlaybackClock::new(0.0, 2.0, t0);
    clock.play_at(t0);
    approx(clock.position_at(secs(t0, 3.0)), 6.0);
    let mut slow = PlaybackClock::new(0.0, 0.5, t0);
    slow.play_at(t0);
    approx(slow.position_at(secs(t0, 3.0)), 1.5);
}

#[test]
fn changing_speed_does_not_jump() {
    let t0 = Instant::now();
    let mut clock = PlaybackClock::new(0.0, 1.0, t0);
    clock.play_at(t0);
    clock.set_speed_at(2.0, secs(t0, 4.0));
    approx(clock.position_at(secs(t0, 4.0)), 4.0);
    approx(clock.position_at(secs(t0, 6.0)), 8.0);
}

#[test]
fn pause_freezes_and_resume_continues() {
    let t0 = Instant::now();
    let mut clock = PlaybackClock::new(0.0, 1.0, t0);
    clock.play_at(t0);
    clock.pause_at(secs(t0, 3.0));
    approx(clock.position_at(secs(t0, 100.0)), 3.0);
    clock.play_at(secs(t0, 10.0));
    approx(clock.position_at(secs(t0, 12.0)), 5.0);
}

#[test]
fn seek_keeps_state() {
    let t0 = Instant::now();
    let mut clock = PlaybackClock::new(0.0, 1.0, t0);
    clock.seek_at(30.0, t0);
    assert_eq!(clock.state(), PlaybackState::Paused);
    approx(clock.position_at(secs(t0, 1.0)), 30.0);
    clock.play_at(secs(t0, 1.0));
    clock.seek_at(5.0, secs(t0, 2.0));
    assert_eq!(clock.state(), PlaybackState::Playing);
    approx(clock.position_at(secs(t0, 3.0)), 6.0);
    clock.seek_at(-4.0, secs(t0, 3.0));
    approx(clock.position_at(secs(t0, 3.0)), 0.0);
}

#[test]
fn ended_clock_stops_and_revives_on_seek() {
    let t0 = Instant::now();
    let mut clock = PlaybackClock::new(0.0, 1.0, t0);
    clock.play_at(t0);
    clock.end_at(secs(t0, 2.0));
    assert_eq!(clock.state(), PlaybackState::Ended);
    approx(clock.position_at(secs(t0, 9.0)), 2.0);
    clock.seek_at(0.0, secs(t0, 9.0));
    assert_eq!(clock.state(), PlaybackState::Paused);
}

fn cfg(frame_skip: bool, max_fps: Option<f64>) -> SchedulerConfig {
    SchedulerConfig {
        frame_skip,
        max_fps,
    }
}

#[test]
fn early_frames_wait_for_the_right_real_time_delay() {
    match decide(10.5, 10.0, 1.0, None, None, &cfg(true, None)) {
        FrameAction::Wait(d) => assert!((d.as_secs_f64() - 0.5).abs() < 1e-6),
        other => panic!("{other:?}"),
    }
    // At 2x speed, half a media second is a quarter of a real second.
    match decide(10.5, 10.0, 2.0, None, None, &cfg(true, None)) {
        FrameAction::Wait(d) => assert!((d.as_secs_f64() - 0.25).abs() < 1e-6),
        other => panic!("{other:?}"),
    }
}

#[test]
fn due_frames_are_presented() {
    assert_eq!(
        decide(10.0, 10.0, 1.0, None, None, &cfg(true, None)),
        FrameAction::Present
    );
    assert_eq!(
        decide(9.99, 10.0, 1.0, Some(10.5), None, &cfg(true, None)),
        FrameAction::Present
    );
}

#[test]
fn late_frames_are_skipped_only_when_the_next_one_is_due_too() {
    // Frame at 10.0, clock at 10.2, next frame at 10.033 (also late): skip.
    assert_eq!(
        decide(10.0, 10.2, 1.0, Some(10.033), None, &cfg(true, None)),
        FrameAction::Drop
    );
    // Next frame is still in the future: show the late one.
    assert_eq!(
        decide(10.0, 10.02, 1.0, Some(10.033), None, &cfg(true, None)),
        FrameAction::Present
    );
    // Nothing queued behind it: show it, even if late.
    assert_eq!(
        decide(10.0, 11.0, 1.0, None, None, &cfg(true, None)),
        FrameAction::Present
    );
}

#[test]
fn without_frame_skip_nothing_is_dropped() {
    assert_eq!(
        decide(10.0, 10.5, 1.0, Some(10.033), None, &cfg(false, None)),
        FrameAction::Present
    );
}

#[test]
fn fps_cap_drops_frames_that_come_too_soon() {
    let c = cfg(true, Some(10.0));
    // Last shown at 1.00; a frame at 1.03 is < 0.1 s later: drop.
    assert_eq!(
        decide(1.03, 1.03, 1.0, None, Some(1.0), &c),
        FrameAction::Drop
    );
    assert_eq!(
        decide(1.10, 1.10, 1.0, None, Some(1.0), &c),
        FrameAction::Present
    );
    assert_eq!(
        decide(1.03, 1.03, 1.0, None, None, &c),
        FrameAction::Present
    );
}

#[test]
fn speed_steps_follow_the_specified_list() {
    assert_eq!(SPEEDS, [0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 2.0]);
    assert_eq!(step_speed(1.0, 1), 1.25);
    assert_eq!(step_speed(1.0, -1), 0.75);
    assert_eq!(step_speed(2.0, 1), 2.0);
    assert_eq!(step_speed(0.25, -1), 0.25);
    assert_eq!(step_speed(1.3, 1), 1.5); // snaps to the nearest step first
}

fn key(code: KeyCode, modifiers: KeyModifiers) -> KeyEvent {
    KeyEvent {
        code,
        modifiers,
        kind: KeyEventKind::Press,
        state: KeyEventState::NONE,
    }
}

#[test]
fn key_bindings_match_the_specification() {
    let none = KeyModifiers::NONE;
    let cases = [
        (KeyCode::Char(' '), none, Control::TogglePause),
        (KeyCode::Char('q'), none, Control::Quit),
        (KeyCode::Esc, none, Control::Quit),
        (KeyCode::Left, none, Control::Seek(SeekTarget::By(-5.0))),
        (KeyCode::Right, none, Control::Seek(SeekTarget::By(5.0))),
        (
            KeyCode::Left,
            KeyModifiers::SHIFT,
            Control::Seek(SeekTarget::By(-30.0)),
        ),
        (
            KeyCode::Right,
            KeyModifiers::SHIFT,
            Control::Seek(SeekTarget::By(30.0)),
        ),
        (KeyCode::Home, none, Control::Seek(SeekTarget::Start)),
        (KeyCode::End, none, Control::Seek(SeekTarget::End)),
        (KeyCode::Up, none, Control::Volume(0.05)),
        (KeyCode::Down, none, Control::Volume(-0.05)),
        (KeyCode::Char('m'), none, Control::ToggleMute),
        (KeyCode::Char('['), none, Control::SpeedStep(-1)),
        (KeyCode::Char(']'), none, Control::SpeedStep(1)),
        (KeyCode::Char('0'), none, Control::SpeedReset),
        (KeyCode::Char('l'), none, Control::ToggleLoop),
        (KeyCode::Char('i'), none, Control::ToggleInfo),
        (KeyCode::Char('s'), none, Control::ToggleStats),
        (KeyCode::Char('r'), none, Control::Redraw),
        (KeyCode::Char('f'), none, Control::CycleFit),
        (KeyCode::Char('c'), KeyModifiers::CONTROL, Control::Quit),
    ];
    for (code, mods, want) in cases {
        assert_eq!(map_key(key(code, mods)), Some(want), "{code:?} {mods:?}");
    }
    assert_eq!(map_key(key(KeyCode::Char('x'), none)), None);
    let mut release = key(KeyCode::Char(' '), none);
    release.kind = KeyEventKind::Release;
    assert_eq!(map_key(release), None, "key releases must be ignored");
}
