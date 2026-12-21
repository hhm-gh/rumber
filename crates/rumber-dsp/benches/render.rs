//! Time to generate one 512-frame stereo buffer. The budget is 1% of the
//! buffer period at 48 kHz: 107 µs.

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use rand::{SeedableRng, rngs::Xoshiro256PlusPlus};
use rumber_dsp::{NoiseGenerator, NoiseType};

fn render(c: &mut Criterion) {
    let mut group = c.benchmark_group("render_512_stereo");
    for noise_type in NoiseType::ALL {
        let mut channels = [1, 2]
            .map(|seed| NoiseGenerator::new(48_000.0, Xoshiro256PlusPlus::seed_from_u64(seed)));
        let mut buffer = [0.0f32; 1024];
        group.bench_function(noise_type.as_str(), |b| {
            b.iter(|| {
                for frame in buffer.as_chunks_mut::<2>().0 {
                    for (out, channel) in frame.iter_mut().zip(&mut channels) {
                        *out = channel.next_sample(noise_type);
                    }
                }
                black_box(&mut buffer);
            });
        });
    }
    group.finish();
}

criterion_group!(benches, render);
criterion_main!(benches);
