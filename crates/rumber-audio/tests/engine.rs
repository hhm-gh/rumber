//! The playback state machine: one test per arrow in `docs/plan.md` §5, plus
//! fades and device changes. Time is passed in, so nothing here sleeps.

use std::time::{Duration, Instant};

use rumber_audio::{Engine, FADE_STEP, FakeBackend, NoiseType, State, TEARDOWN_DELAY};

/// Aborts the test run if the render callback allocates. Debug builds only: the
/// check does not exist in release builds.
#[cfg(debug_assertions)]
#[global_allocator]
static ALLOCATOR: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

/// Frames in a full fade, plus a few for rounding.
const FULL_FADE: usize = (1.0 / FADE_STEP) as usize + 5;

fn stopped() -> (Engine<FakeBackend>, FakeBackend, Instant) {
    let device = FakeBackend::new(48_000);
    (Engine::new(device.clone()), device, Instant::now())
}

fn fading_in() -> (Engine<FakeBackend>, FakeBackend, Instant) {
    let (mut engine, device, now) = stopped();
    engine.play().unwrap();
    device.pull(100).unwrap();
    assert_eq!(engine.state(), State::FadingIn);
    (engine, device, now)
}

fn playing() -> (Engine<FakeBackend>, FakeBackend, Instant) {
    let (engine, device, now) = fading_in();
    device.pull(FULL_FADE).unwrap();
    assert_eq!(engine.state(), State::Playing);
    (engine, device, now)
}

fn restarting(sample_rate: u32) -> (Engine<FakeBackend>, FakeBackend, Instant) {
    let (mut engine, device, now) = playing();
    device.change_device(sample_rate);
    engine.update(now).unwrap();
    assert_eq!(engine.state(), State::Restarting);
    (engine, device, now)
}

// One test per arrow.

#[test]
fn stopped_to_fading_in_on_play() {
    let (mut engine, device, _) = stopped();
    assert_eq!(engine.state(), State::Stopped);
    engine.play().unwrap();
    assert_eq!(engine.state(), State::FadingIn);
    assert!(device.is_open());
}

#[test]
fn start_error_leaves_it_stopped_and_play_can_be_retried() {
    let (mut engine, device, _) = stopped();
    device.set_broken(true);
    assert!(engine.play().is_err());
    assert_eq!(engine.state(), State::Stopped);
    assert!(!engine.params().is_playing());
    device.set_broken(false);
    engine.play().unwrap();
    assert_eq!(engine.state(), State::FadingIn);
}

#[test]
fn fading_in_to_playing_when_the_fade_is_done() {
    let (engine, device, _) = fading_in();
    device.pull(FULL_FADE).unwrap();
    assert_eq!(engine.state(), State::Playing);
}

#[test]
fn fading_in_to_fading_out_on_stop() {
    let (mut engine, device, now) = fading_in();
    engine.stop(now);
    assert_eq!(engine.state(), State::FadingOut);
    assert!(device.is_open());
}

#[test]
fn playing_to_fading_out_on_stop() {
    let (mut engine, device, now) = playing();
    engine.stop(now);
    assert_eq!(engine.state(), State::FadingOut);
    assert!(device.is_open());
}

#[test]
fn fading_out_to_fading_in_on_play_keeps_the_stream() {
    let (mut engine, device, now) = playing();
    engine.stop(now);
    device.pull(500).unwrap();
    engine.play().unwrap();
    assert_eq!(engine.state(), State::FadingIn);
    // The cancelled stop must not close the stream later.
    engine.update(now + 2 * TEARDOWN_DELAY).unwrap();
    device.pull(FULL_FADE).unwrap();
    assert_eq!(engine.state(), State::Playing);
    assert_eq!(device.starts(), 1);
}

#[test]
fn fading_out_to_stopped_after_the_delay() {
    let (mut engine, device, now) = playing();
    engine.stop(now);
    assert_eq!(engine.next_deadline(), Some(now + TEARDOWN_DELAY));
    engine
        .update(now + TEARDOWN_DELAY - Duration::from_millis(1))
        .unwrap();
    assert_eq!(engine.state(), State::FadingOut);
    engine.update(now + TEARDOWN_DELAY).unwrap();
    assert_eq!(engine.state(), State::Stopped);
    assert!(!device.is_open());
}

#[test]
fn playing_to_restarting_on_device_change() {
    let (_, device, _) = restarting(44_100);
    assert!(!device.is_open());
}

#[test]
fn fading_in_to_restarting_on_device_change() {
    let (mut engine, device, now) = fading_in();
    device.change_device(44_100);
    engine.update(now).unwrap();
    assert_eq!(engine.state(), State::Restarting);
    assert!(!device.is_open());
}

#[test]
fn restarting_to_fading_in_after_the_delay() {
    let (mut engine, device, now) = restarting(44_100);
    engine
        .update(now + TEARDOWN_DELAY - Duration::from_millis(1))
        .unwrap();
    assert_eq!(engine.state(), State::Restarting);
    engine.update(now + TEARDOWN_DELAY).unwrap();
    assert_eq!(engine.state(), State::FadingIn);
    assert_eq!(device.starts(), 2);
}

#[test]
fn restarting_to_stopped_on_stop() {
    let (mut engine, device, now) = restarting(44_100);
    engine.stop(now);
    assert_eq!(engine.state(), State::Stopped);
    engine.update(now + 2 * TEARDOWN_DELAY).unwrap();
    assert_eq!(engine.state(), State::Stopped);
    assert!(!device.is_open());
}

// Combinations the diagram leaves open.

#[test]
fn failed_restart_reports_an_error_and_stops() {
    let (mut engine, device, now) = restarting(44_100);
    device.set_broken(true);
    assert!(engine.update(now + TEARDOWN_DELAY).is_err());
    assert_eq!(engine.state(), State::Stopped);
    assert!(!engine.params().is_playing());
}

#[test]
fn device_change_during_fade_out_does_not_restart() {
    let (mut engine, device, now) = playing();
    engine.stop(now);
    device.change_device(44_100);
    engine.update(now).unwrap();
    assert_eq!(engine.state(), State::FadingOut);
    engine.update(now + TEARDOWN_DELAY).unwrap();
    assert_eq!(engine.state(), State::Stopped);
}

#[test]
fn repeated_play_and_stop_change_nothing() {
    let (mut engine, device, now) = playing();
    engine.play().unwrap();
    assert_eq!((engine.state(), device.starts()), (State::Playing, 1));
    engine.stop(now);
    engine.stop(now + TEARDOWN_DELAY / 2);
    assert_eq!(engine.next_deadline(), Some(now + TEARDOWN_DELAY));
}

#[test]
fn toggle_reverses_every_state() {
    let (mut engine, _device, now) = stopped();
    engine.toggle(now).unwrap();
    assert_eq!(engine.state(), State::FadingIn);
    engine.toggle(now).unwrap();
    assert_eq!(engine.state(), State::FadingOut);
    engine.toggle(now).unwrap();
    assert_eq!(engine.state(), State::FadingIn);

    let (mut engine, _device, now) = restarting(44_100);
    engine.toggle(now).unwrap();
    assert_eq!(engine.state(), State::Stopped);
}

// What comes out of the speakers.

/// The fade after each frame.
fn fades(engine: &Engine<FakeBackend>, device: &FakeBackend, frames: usize) -> Vec<f32> {
    (0..frames)
        .map(|_| {
            device.pull(1).unwrap();
            engine.params().fade()
        })
        .collect()
}

#[test]
fn fades_are_smooth_and_take_2000_frames() {
    let (mut engine, device, now) = stopped();
    engine.play().unwrap();
    let mut up = vec![0.0];
    up.extend(fades(&engine, &device, FULL_FADE));
    engine.stop(now);
    let mut down = vec![1.0];
    down.extend(fades(&engine, &device, FULL_FADE));

    for pair in up.windows(2) {
        assert!((0.0..=FADE_STEP * 1.001).contains(&(pair[1] - pair[0])));
    }
    for pair in down.windows(2) {
        assert!((0.0..=FADE_STEP * 1.001).contains(&(pair[0] - pair[1])));
    }
    let up_frames = up.iter().filter(|f| **f < 1.0).count();
    let down_frames = down.iter().filter(|f| **f > 0.0).count();
    assert!(up_frames.abs_diff(2_000) < 5, "{up_frames}");
    assert!(down_frames.abs_diff(2_000) < 5, "{down_frames}");
}

#[test]
fn silent_after_the_fade_out() {
    let (mut engine, device, now) = playing();
    engine.stop(now);
    device.pull(FULL_FADE).unwrap();
    assert!(device.pull(512).unwrap().iter().all(|x| *x == 0.0));
}

#[test]
fn fade_out_finishes_before_the_stream_closes_at_any_rate() {
    for sample_rate in [8_000, 16_000, 24_000, 44_100, 48_000, 192_000] {
        let frames = TEARDOWN_DELAY.as_secs_f32() * sample_rate as f32;
        assert!(1.0 / FADE_STEP < frames, "{sample_rate} Hz");
    }
}

#[test]
fn output_is_limited_to_full_scale() {
    let (engine, device, _) = playing();
    engine.params().set_volume(1.0);
    engine.params().set_cutoff(10_000.0);
    for noise_type in NoiseType::ALL {
        engine.params().set_noise_type(noise_type);
        let out = device.pull(480_000).unwrap();
        let peak = out.iter().fold(0.0f32, |peak, x| peak.max(x.abs()));
        // Exactly 1: these all peak above full scale, so the limit is reached.
        assert_eq!(peak, 1.0, "{noise_type}");
    }
}

#[test]
fn volume_scales_the_output() {
    let rms = |volume| {
        let (engine, device, _) = playing();
        engine.params().set_noise_type(NoiseType::White);
        engine.params().set_volume(volume);
        let out = device.pull(48_000).unwrap();
        (out.iter().map(|x| x * x).sum::<f32>() / out.len() as f32).sqrt()
    };
    assert_eq!(rms(0.0), 0.0);
    assert!((rms(0.5) / rms(0.25) - 2.0).abs() < 0.1);
}

#[test]
fn a_restart_uses_the_new_sample_rate() {
    // The balance of treble to bass depends on the cutoff relative to the
    // sample rate, so the wrong rate shows up as the wrong roughness.
    let roughness = |device: &FakeBackend| {
        let out = device.pull(100_000).unwrap();
        let left: Vec<f32> = out.iter().step_by(2).copied().collect();
        let steps: f32 = left.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum();
        steps / left.iter().map(|x| x * x).sum::<f32>()
    };
    let started_at = |sample_rate| {
        let device = FakeBackend::new(sample_rate);
        let mut engine = Engine::new(device.clone());
        engine.params().set_noise_type(NoiseType::White);
        engine.play().unwrap();
        device.pull(FULL_FADE).unwrap();
        roughness(&device)
    };

    let (mut engine, device, now) = restarting(16_000);
    engine.params().set_noise_type(NoiseType::White);
    engine.update(now + TEARDOWN_DELAY).unwrap();
    device.pull(FULL_FADE).unwrap();
    let restarted = roughness(&device);

    assert!((restarted / started_at(16_000) - 1.0).abs() < 0.05);
    assert!(restarted / started_at(48_000) > 3.0);
}
