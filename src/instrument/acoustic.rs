//! Native acoustic-inspired synthesis. Each voice produces its own waveform from
//! note, duration, velocity and seed, without recorded samples or external models.
//! Like the other Instruments, this renders an event on the scheduling side of
//! the audio queue, not inside the cpal device callback. It is not a full acoustic
//! physics model; performance and realism still need listener/device testing.

use std::f64::consts::TAU;

use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;

use crate::dsl::ast::AcousticVoice;
use crate::event::{Event, NoteOrSample, RenderContext};

use super::{oscillator::midi_to_freq, param_defs, Instrument};

// Bound work and allocations per note even for pathological durations. The
// existing scheduler keeps note tails in its overlap buffer; never allocate a
// whole track here. The limit covers 6s of gate plus the longest release tail.
const MAX_GATE_SECS: f64 = 6.0;
const MIN_SAMPLE_RATE: u32 = 8_000;
const MAX_SAMPLE_RATE: u32 = 192_000;
const MAX_CHANNELS: u16 = 8;

pub struct AcousticInstrument {
    voice: AcousticVoice,
    seed: u64,
}

impl AcousticInstrument {
    pub fn new(voice: AcousticVoice, seed: u64) -> Self {
        Self { voice, seed }
    }
}

/// Validated, finite render parameters shared by all five voices.
struct NoteShape {
    sample_rate: f64,
    channels: usize,
    velocity: f64,
    brightness: f64,
    gate: f64,
}

impl NoteShape {
    fn new(event: &Event, ctx: &RenderContext) -> Option<Self> {
        if !(MIN_SAMPLE_RATE..=MAX_SAMPLE_RATE).contains(&ctx.sample_rate)
            || !(1..=MAX_CHANNELS).contains(&ctx.channels)
            || !ctx.bpm.is_finite()
            || ctx.bpm <= 0.0
            || event.duration.ticks() == 0
            || !event.velocity.is_finite()
            || event.velocity <= 0.0
        {
            return None;
        }
        let velocity = f64::from(event.velocity.min(1.0));
        let brightness = event
            .params
            .get(&param_defs::brightness())
            .filter(|v| v.is_finite())
            .map(|v| f64::from(v.clamp(0.0, 1.0)))
            .unwrap_or(0.35 + 0.45 * velocity);
        Some(Self {
            sample_rate: f64::from(ctx.sample_rate),
            channels: usize::from(ctx.channels),
            velocity,
            brightness,
            gate: (event.duration.as_beats_f64() * 60.0 / ctx.bpm).min(MAX_GATE_SECS),
        })
    }

    fn frames(&self, seconds: f64) -> usize {
        (seconds * self.sample_rate).round().max(1.0) as usize
    }

    fn render(&self, seconds: f64, mut synth: impl FnMut(f64) -> f64) -> Vec<f32> {
        let frames = self.frames(seconds);
        let mut output = Vec::with_capacity(frames * self.channels);
        for i in 0..frames {
            // Fade only the final few ms to suppress a discontinuity at a hard
            // gate/tail bound, including for very short notes.
            let end_fade = ((frames - 1 - i) as f64 / (self.sample_rate * 0.005)).min(1.0);
            let s = (synth(i as f64 / self.sample_rate) * end_fade * self.velocity) as f32;
            output.resize(output.len() + self.channels, s);
        }
        output
    }

    fn envelope(&self, t: f64, attack: f64, release: f64) -> f64 {
        let attack_gain = (t / attack).min(1.0);
        let release_gain = (1.0 - (t - self.gate).max(0.0) / release).max(0.0);
        attack_gain * release_gain * release_gain
    }
}

impl Instrument for AcousticInstrument {
    fn render(&self, event: &Event, ctx: &RenderContext) -> Vec<f32> {
        let Some(shape) = NoteShape::new(event, ctx) else {
            return Vec::new();
        };
        // Independent, repeatable excitation for each note onset and track.
        // Never depend on traversal order, process RNG state or OS entropy.
        let seed = self.seed
            ^ event.time.ticks().rotate_left(17)
            ^ u64::from(event.track_id.0).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        match (&event.trigger, self.voice) {
            (NoteOrSample::Sample(name), AcousticVoice::BrushKit) => {
                render_percussion(&shape, name, seed)
            }
            (NoteOrSample::Note(note), voice)
                if *note <= 127 && voice != AcousticVoice::BrushKit =>
            {
                let freq = midi_to_freq(*note);
                if freq >= shape.sample_rate * 0.45 {
                    return Vec::new();
                }
                let rng = ChaCha8Rng::seed_from_u64(seed ^ u64::from(*note));
                match voice {
                    AcousticVoice::FeltPiano => render_piano(&shape, freq, rng),
                    AcousticVoice::PluckedGuitar => render_string(&shape, freq, rng, false),
                    AcousticVoice::UprightBass => render_string(&shape, freq, rng, true),
                    AcousticVoice::BowedStrings => render_bowed(&shape, freq, rng),
                    AcousticVoice::BrushKit => Vec::new(),
                }
            }
            _ => Vec::new(),
        }
    }

    fn name(&self) -> &str {
        self.voice.name()
    }
}

/// A damped resonant mode using a cheap oscillator recurrence instead of
/// evaluating a trigonometric function for every partial on every frame.
struct Mode {
    sin: f64,
    cos: f64,
    step_sin: f64,
    step_cos: f64,
    amp: f64,
    decay: f64,
}

impl Mode {
    fn new(freq: f64, amp: f64, decay_secs: f64, phase: f64, rate: f64) -> Self {
        let (sin, cos) = phase.sin_cos();
        let (step_sin, step_cos) = (TAU * freq / rate).sin_cos();
        Self {
            sin,
            cos,
            step_sin,
            step_cos,
            amp,
            decay: (-1.0 / (decay_secs * rate)).exp(),
        }
    }

    fn next(&mut self) -> f64 {
        let y = self.sin * self.amp;
        let next_sin = self.sin * self.step_cos + self.cos * self.step_sin;
        self.cos = self.cos * self.step_cos - self.sin * self.step_sin;
        self.sin = next_sin;
        self.amp *= self.decay;
        y
    }
}

/// Felt hammer, weakly inharmonic string modes, and two near-unison strings.
/// Harder strikes excite more high partials and a sharper hammer transient.
fn render_piano(shape: &NoteShape, freq: f64, mut rng: ChaCha8Rng) -> Vec<f32> {
    let mut modes = Vec::with_capacity(32);
    for k in 1..=16 {
        let k = f64::from(k);
        let fr = freq * k * (1.0 + 0.00013 * k * k).sqrt();
        if fr * 1.0007 >= shape.sample_rate * 0.45 {
            break;
        }
        let amp = k.powf(-1.25) * (-k * (0.32 - 0.22 * shape.brightness)).exp();
        let decay = 2.4 / (1.0 + 0.24 * k) * (1.0 - 0.45 * (freq / 2500.0).min(1.0));
        modes.push(Mode::new(fr, amp * 0.60, decay, 0.0, shape.sample_rate));
        modes.push(Mode::new(
            fr * 1.0007,
            amp * 0.40,
            decay,
            0.10,
            shape.sample_rate,
        ));
    }
    let release = 0.22;
    shape.render(shape.gate + release, |t| {
        let strings = modes.iter_mut().map(Mode::next).sum::<f64>();
        let hammer = if t < 0.05 {
            rng.gen_range(-1.0..1.0) * (-t * 170.0).exp() * (0.008 + 0.018 * shape.brightness)
        } else {
            0.0
        };
        (strings * 0.29 + hammer) * shape.envelope(t, 0.006, release)
    })
}

/// Fractional-delay Karplus-Strong string, seeded noise excitation, body modes.
/// Bass and guitar share a string mechanism but have different pluck damping,
/// body resonances, brightness and decay; they are not aliases.
fn render_string(shape: &NoteShape, freq: f64, mut rng: ChaCha8Rng, bass: bool) -> Vec<f32> {
    let blend = if bass {
        0.44 + 0.18 * shape.brightness
    } else {
        0.60 + 0.25 * shape.brightness
    };
    // Averaging with the previous sample adds fractional delay. Compensate for
    // it so the feedback period stays close to the requested pitch.
    let period = (shape.sample_rate / freq - (1.0 - blend)).max(2.0);
    let delay = period.floor() as usize;
    let fraction = period - delay as f64;
    let size = delay + 2;
    let smooth = if bass {
        0.24 + 0.20 * shape.brightness
    } else {
        0.50 + 0.40 * shape.brightness
    };
    let mut excitation = 0.0;
    let mut buffer: Vec<f64> = (0..size)
        .map(|_| {
            excitation += smooth * (rng.gen_range(-1.0..1.0) - excitation);
            excitation
        })
        .collect();
    let loss = if bass {
        0.992 + 0.004 * shape.brightness
    } else {
        0.982 + 0.014 * shape.brightness
    };
    let (body_hz, body_decay, release, gain) = if bass {
        (73.0, 0.14, 0.20, 0.55)
    } else {
        (107.0, 0.08, 0.13, 0.40)
    };
    let mut body = Mode::new(body_hz, 0.08, body_decay, 0.0, shape.sample_rate);
    let mut position = 0;
    let mut previous = 0.0;
    shape.render(shape.gate + release, |t| {
        let read = (position + size - delay) % size;
        let older = (read + size - 1) % size;
        let val = (1.0 - fraction) * buffer[read] + fraction * buffer[older];
        buffer[position] = loss * (blend * val + (1.0 - blend) * previous);
        previous = val;
        position = (position + 1) % size;
        (gain * val + body.next()) * shape.envelope(t, 0.003, release)
    })
}

/// Harmonic/formant bowed-string approximation with slow attack, evolving
/// vibrato, sustained excitation and low-level bow noise.
fn render_bowed(shape: &NoteShape, freq: f64, mut rng: ChaCha8Rng) -> Vec<f32> {
    let mut weights = Vec::with_capacity(20);
    for k in 1..=20 {
        let k = f64::from(k);
        let fr = k * freq;
        if fr * 1.005 >= shape.sample_rate * 0.45 {
            break;
        }
        let body = 0.30
            + (-((fr - 720.0) / 550.0).powi(2)).exp()
            + 0.55 * (-((fr - 2300.0) / 900.0).powi(2)).exp();
        weights.push(body / k.powf(1.75 - 0.4 * shape.brightness));
    }
    let mut phase = 0.0;
    let mut noise = 0.0;
    let release = 0.30;
    let attack = (shape.gate * 0.55).clamp(0.015, 0.32);
    shape.render(shape.gate + release, |t| {
        let vibrato =
            0.0022 * (TAU * 5.1 * t).sin() * (t / 0.4).min(1.0) + 0.0004 * (TAU * 0.7 * t).sin();
        phase = (phase + TAU * freq * (1.0 + vibrato) / shape.sample_rate) % TAU;
        let (sin, cos) = phase.sin_cos();
        // Harmonic recurrence sin(kφ), cos(kφ), with one sin_cos per frame.
        let (mut hsin, mut hcos) = (sin, cos);
        let mut y = 0.0;
        for amp in &weights {
            y += amp * hsin;
            let next_sin = hsin * cos + hcos * sin;
            hcos = hcos * cos - hsin * sin;
            hsin = next_sin;
        }
        noise += 0.25 * (rng.gen_range(-1.0..1.0) - noise);
        (y * 0.16 + noise * 0.008) * shape.envelope(t, attack, release)
    })
}

/// Three separate brush-kit percussion articulations, synthesized directly.
/// Unlike a sampled kit, the brushes react to dynamic intensity and duration.
fn render_percussion(shape: &NoteShape, name: &str, seed: u64) -> Vec<f32> {
    let (natural_duration, kind): (f64, u64) = match name {
        "kick" => (0.32, 0u64),
        "snare" | "brush" => (0.32, 1),
        "hat" => (0.13, 2),
        _ => return Vec::new(),
    };
    let seconds = natural_duration.min(shape.gate + 0.06);
    let mut rng = ChaCha8Rng::seed_from_u64(seed ^ kind);
    let mut phase = 0.0;
    let mut last_noise = 0.0;
    shape.render(seconds, |t| {
        if kind == 0 {
            let freq = 49.0 + 77.0 * (-t * 43.0).exp();
            phase += TAU * freq / shape.sample_rate;
            0.50 * phase.sin() * (t / 0.004).min(1.0) * (-t / 0.095).exp()
        } else {
            let white = rng.gen_range(-1.0..1.0);
            let hp = white - last_noise;
            last_noise = white;
            let grain = 0.6 + 0.4 * (TAU * (34.0 * t + 4.0 * t * t)).sin().powi(2);
            let (shell, decay, noise_gain) = if kind == 1 {
                (0.045 * (TAU * 194.0 * t).sin(), 0.11, 0.12)
            } else {
                (0.0, 0.039, 0.08)
            };
            (hp * noise_gain * (0.7 + 0.3 * shape.brightness) * grain + shell)
                * (t / 0.009).min(1.0)
                * (-t / decay).exp()
        }
    })
}
