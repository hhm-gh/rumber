//! Checks the character of the noise: spectrum, level and stereo separation.

use rand::{SeedableRng, rngs::Xoshiro256PlusPlus};
use rumber_dsp::{NoiseGenerator, NoiseType};
use rustfft::{FftPlanner, num_complex::Complex};

const SAMPLE_RATE: f32 = 48_000.0;
/// High enough that the low-pass barely affects anything up to 10 kHz.
const OPEN_CUTOFF: f32 = 20_000.0;
const FFT_SIZE: usize = 8192;

fn render(noise_type: NoiseType, cutoff: f32, seed: u64, seconds: usize) -> Vec<f32> {
    let mut generator = NoiseGenerator::new(SAMPLE_RATE, Xoshiro256PlusPlus::seed_from_u64(seed));
    generator.set_cutoff(cutoff);
    (0..seconds * SAMPLE_RATE as usize)
        .map(|_| generator.next_sample(noise_type))
        .collect()
}

fn rms(samples: impl ExactSizeIterator<Item = f32>) -> f64 {
    let n = samples.len() as f64;
    (samples.map(|x| (x as f64).powi(2)).sum::<f64>() / n).sqrt()
}

fn db(ratio: f64) -> f64 {
    20.0 * ratio.log10()
}

/// Power spectrum by Welch's method: averaged FFTs of half-overlapping,
/// Hann-windowed segments.
struct Spectrum(Vec<f64>);

impl Spectrum {
    fn of(samples: &[f32]) -> Self {
        let fft = FftPlanner::<f32>::new().plan_fft_forward(FFT_SIZE);
        let mut power = vec![0.0; FFT_SIZE / 2];
        for start in (0..=samples.len() - FFT_SIZE).step_by(FFT_SIZE / 2) {
            let mut segment: Vec<_> = samples[start..start + FFT_SIZE]
                .iter()
                .enumerate()
                .map(|(i, x)| {
                    let phase = std::f32::consts::TAU * i as f32 / FFT_SIZE as f32;
                    Complex::new(x * 0.5 * (1.0 - phase.cos()), 0.0)
                })
                .collect();
            fft.process(&mut segment);
            for (p, c) in power.iter_mut().zip(&segment) {
                *p += c.norm_sqr() as f64;
            }
        }
        Self(power)
    }

    /// Mean density in dB over a third of an octave around `frequency`.
    fn level(&self, frequency: f64) -> f64 {
        let bin = |f: f64| (f * FFT_SIZE as f64 / SAMPLE_RATE as f64).round() as usize;
        let sixth = 2f64.powf(1.0 / 6.0);
        let bins = &self.0[bin(frequency / sixth)..=bin(frequency * sixth)];
        10.0 * (bins.iter().sum::<f64>() / bins.len() as f64).log10()
    }
}

/// Asserts the slope in dB per octave between two frequencies.
fn assert_slope(noise_type: NoiseType, low: f64, high: f64, expected: f64, tolerance: f64) {
    let spectrum = Spectrum::of(&render(noise_type, OPEN_CUTOFF, 1, 20));
    let slope = (spectrum.level(high) - spectrum.level(low)) / (high / low).log2();
    assert!(
        (slope - expected).abs() < tolerance,
        "{noise_type}: {slope}"
    );
}

#[test]
fn white_is_flat() {
    let spectrum = Spectrum::of(&render(NoiseType::White, OPEN_CUTOFF, 1, 20));
    let reference = spectrum.level(1_000.0);
    for f in [100.0, 200.0, 500.0, 2_000.0, 5_000.0, 10_000.0] {
        let level = spectrum.level(f) - reference;
        assert!(level.abs() < 1.5, "{level} dB at {f} Hz");
    }
}

#[test]
fn pink_falls_3_db_per_octave() {
    assert_slope(NoiseType::Pink, 100.0, 6_400.0, -3.0, 0.3);
}

#[test]
fn brown_falls_6_db_per_octave() {
    assert_slope(NoiseType::Brown, 100.0, 3_200.0, -6.0, 0.4);
}

#[test]
fn low_pass_is_3_db_down_at_the_cutoff() {
    let open = Spectrum::of(&render(NoiseType::White, OPEN_CUTOFF, 1, 20));
    for cutoff in [500.0, 2_000.0, 8_000.0] {
        // The same seed gives the same white noise, so the difference between
        // the two spectra is the filter alone.
        let filtered = Spectrum::of(&render(NoiseType::White, cutoff, 1, 20));
        let level = filtered.level(cutoff as f64) - open.level(cutoff as f64);
        assert!((level + 3.0).abs() < 0.5, "{level} dB at {cutoff} Hz");
    }
}

#[test]
fn channels_are_uncorrelated() {
    for t in [NoiseType::White, NoiseType::Pink] {
        assert_uncorrelated(t, 0.05);
    }
    // Brown is mostly very low frequencies, so it has far fewer independent
    // samples per second and a noisier estimate.
    assert_uncorrelated(NoiseType::Brown, 0.1);
}

fn assert_uncorrelated(noise_type: NoiseType, tolerance: f64) {
    let left = render(noise_type, 2_000.0, 1, 20);
    let right = render(noise_type, 2_000.0, 2, 20);
    let dot: f64 = left.iter().zip(&right).map(|(l, r)| (l * r) as f64).sum();
    let correlation =
        dot / left.len() as f64 / (rms(left.iter().copied()) * rms(right.iter().copied()));
    assert!(correlation.abs() < tolerance, "{noise_type}: {correlation}");
}

/// The Swift app's band-pass filter, which the reference band levels were
/// measured with.
struct BandPass {
    b: f32,
    a: [f32; 2],
    x: [f32; 2],
    y: [f32; 2],
}

impl BandPass {
    fn new(center: f32, q: f32) -> Self {
        let (sin, cos) = (std::f32::consts::TAU * center / SAMPLE_RATE).sin_cos();
        let alpha = sin / (2.0 * q);
        let a0 = 1.0 + alpha;
        Self {
            b: alpha / a0,
            a: [-2.0 * cos / a0, (1.0 - alpha) / a0],
            x: [0.0; 2],
            y: [0.0; 2],
        }
    }

    fn process(&mut self, input: f32) -> f32 {
        let output = self.b * (input - self.x[1]) - self.a[0] * self.y[0] - self.a[1] * self.y[1];
        self.x = [input, self.x[0]];
        self.y = [output, self.y[0]];
        output
    }
}

/// Compares overall and per-octave levels with the Swift app at its default
/// settings and 48 kHz. Values printed by `scripts/reference_levels.swift`.
fn assert_matches_swift(noise_type: NoiseType, expected_rms: f64, expected_bands: [f64; 8]) {
    let samples = render(noise_type, 2_000.0, 1, 60);
    let error = db(rms(samples.iter().copied()) / expected_rms);
    assert!(error.abs() < 0.4, "{noise_type} RMS: {error} dB off");

    let centers = [
        63.0, 125.0, 250.0, 500.0, 1_000.0, 2_000.0, 4_000.0, 8_000.0,
    ];
    for (center, expected) in centers.into_iter().zip(expected_bands) {
        let mut band = BandPass::new(center, 1.414);
        let error = db(rms(samples.iter().map(|&x| band.process(x))) / expected);
        assert!(
            error.abs() < 0.5,
            "{noise_type} at {center} Hz: {error} dB off"
        );
    }
}

#[test]
fn white_matches_swift() {
    assert_matches_swift(
        NoiseType::White,
        0.2099,
        [
            0.0369, 0.0519, 0.0723, 0.0981, 0.1236, 0.1210, 0.0757, 0.0348,
        ],
    );
}

#[test]
fn pink_matches_swift() {
    assert_matches_swift(
        NoiseType::Pink,
        0.2494,
        [
            0.0913, 0.0914, 0.0910, 0.0894, 0.0842, 0.0641, 0.0337, 0.0144,
        ],
    );
}

#[test]
fn brown_matches_swift() {
    assert_matches_swift(
        NoiseType::Brown,
        0.4530,
        [
            0.1709, 0.1282, 0.0931, 0.0661, 0.0456, 0.0272, 0.0129, 0.00555,
        ],
    );
}
