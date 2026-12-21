//! The audio thread and the main thread working on the same `Params`.

use std::{
    sync::{
        Arc, Barrier,
        atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
    },
    thread,
};

use assert_no_alloc::assert_no_alloc;
use rumber_audio::{
    Engine, FakeBackend, MAX_CUTOFF, MIN_CUTOFF, NoiseType, Params, RenderState, render,
};

#[cfg(debug_assertions)]
#[global_allocator]
static ALLOCATOR: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

/// Settings change as fast as possible while buffers are rendered.
#[test]
fn output_stays_valid_while_settings_change() {
    let params = Arc::new(Params::default());
    let done = AtomicBool::new(false);
    let writes = AtomicUsize::new(0);
    thread::scope(|s| {
        s.spawn(|| {
            for i in 0.. {
                if done.load(Relaxed) {
                    break;
                }
                params.set_noise_type(NoiseType::ALL[i % 3]);
                params.set_volume((i % 11) as f32 / 10.0);
                params.set_cutoff(if i % 2 == 0 { MIN_CUTOFF } else { MAX_CUTOFF });
                writes.store(i, Relaxed);
            }
        });
        let mut state = RenderState::new(16_000, 1);
        let mut out = [0.0f32; 1024];
        for _ in 0..50_000 {
            assert_no_alloc(|| render(&params, &mut state, &mut out));
            if !out.iter().all(|x| x.abs() <= 1.0) {
                done.store(true, Relaxed);
                panic!("sample out of range");
            }
        }
        done.store(true, Relaxed);
    });
    assert!(writes.load(Relaxed) > 1_000);
}

/// A change made on another thread is heard in the very next buffer.
#[test]
fn a_change_is_picked_up_by_the_next_buffer() {
    let device = FakeBackend::new(48_000);
    let mut engine = Engine::new(device.clone());
    engine.play().unwrap();
    let params = Arc::clone(engine.params());
    let step = Barrier::new(2);
    thread::scope(|s| {
        s.spawn(|| {
            for _ in 0..200 {
                device.pull(512).unwrap();
                step.wait(); // the main thread mutes here
                step.wait();
                let muted = device.pull(512).unwrap().iter().all(|x| *x == 0.0);
                step.wait(); // and unmutes here
                step.wait();
                let audible = device.pull(512).unwrap().iter().any(|x| *x != 0.0);
                assert!(muted && audible);
            }
        });
        for _ in 0..200 {
            step.wait();
            params.set_volume(0.0);
            step.wait();
            step.wait();
            params.set_volume(0.5);
            step.wait();
        }
    });
}
