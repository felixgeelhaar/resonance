//! Native acoustic synthesis and DSL contract tests without audio hardware.
use resonance::dsl::{ast::AcousticVoice, diff::AstDiff, Compiler, InstrumentRef};
use resonance::event::{Beat, Event, NoteOrSample, RenderContext, TrackId};
use resonance::instrument::{AcousticInstrument, Instrument, InstrumentRouter, SampleBank};
use resonance::plugin::registry::PluginRegistry;

const VOICES: [AcousticVoice; 4] = [
    AcousticVoice::FeltPiano,
    AcousticVoice::PluckedGuitar,
    AcousticVoice::UprightBass,
    AcousticVoice::BowedStrings,
];
fn context() -> RenderContext {
    RenderContext {
        sample_rate: 22050,
        channels: 2,
        bpm: 120.0,
    }
}
fn note(velocity: f32) -> Event {
    Event::note(Beat::ZERO, Beat::from_beats(1), TrackId(0), 57, velocity)
}
fn energy(samples: &[f32]) -> f64 {
    samples.iter().map(|&s| f64::from(s).powi(2)).sum::<f64>() / samples.len() as f64
}
fn assert_audio(samples: &[f32], channels: usize) {
    assert!(!samples.is_empty());
    assert_eq!(samples.len() % channels, 0);
    assert!(samples.iter().all(|s| s.is_finite() && s.abs() < 1.0));
    assert!(samples.iter().any(|s| s.abs() > 0.005));
    assert!(samples[samples.len() - channels..]
        .iter()
        .all(|&s| s == 0.0));
}
#[test]
fn native_voices_are_distinct_seeded_dynamic_and_finite() {
    let mut previous = Vec::new();
    for voice in VOICES {
        let instrument = AcousticInstrument::new(voice, 42);
        assert_eq!(instrument.name(), voice.name());
        let loud = instrument.render(&note(0.9), &context());
        let soft = instrument.render(&note(0.25), &context());
        assert_audio(&loud, 2);
        assert_eq!(loud, instrument.render(&note(0.9), &context()));
        assert_ne!(
            loud,
            AcousticInstrument::new(voice, 43).render(&note(0.9), &context())
        );
        assert!(energy(&loud) > 2.0 * energy(&soft), "{}", voice.name());
        assert!(previous.iter().all(|other| other != &loud));
        previous.push(loud);
    }
}
#[test]
fn brush_kit_has_distinct_articulations_and_stable_seed() {
    let kit = AcousticInstrument::new(AcousticVoice::BrushKit, 42);
    let render = |name| {
        kit.render(
            &Event::sample(Beat::ZERO, Beat::from_beats(1), TrackId(0), name, 0.75),
            &context(),
        )
    };
    let kick = render("kick");
    let brush = render("brush");
    let hat = render("hat");
    for sound in [&kick, &brush, &hat] {
        assert_audio(sound, 2);
    }
    assert_ne!(kick, brush);
    assert_ne!(brush, hat);
    assert_eq!(brush, render("brush"));
    assert_eq!(brush, render("snare"));
    assert!(kit.render(&note(0.8), &context()).is_empty());
    assert!(render("unknown").is_empty());
}
#[test]
fn native_instruments_bound_bad_input_and_note_length() {
    let inst = AcousticInstrument::new(AcousticVoice::FeltPiano, 42);
    assert!(inst.render(&note(f32::NAN), &context()).is_empty());
    assert!(inst.render(&note(0.0), &context()).is_empty());
    let mut ctx = context();
    ctx.sample_rate = 0;
    assert!(inst.render(&note(0.8), &ctx).is_empty());
    ctx.sample_rate = 8000;
    ctx.channels = 0;
    assert!(inst.render(&note(0.8), &ctx).is_empty());
    ctx.channels = 1;
    ctx.bpm = f64::INFINITY;
    assert!(inst.render(&note(0.8), &ctx).is_empty());
    ctx.bpm = 120.0;
    let invalid = Event::note(Beat::ZERO, Beat::from_beats(1), TrackId(0), 255, 0.8);
    assert!(inst.render(&invalid, &ctx).is_empty());
    let long = Event::note(Beat::ZERO, Beat::from_ticks(u64::MAX), TrackId(0), 60, 2.0);
    let samples = inst.render(&long, &ctx);
    assert_audio(&samples, 1);
    assert!(samples.len() <= 8000 * 7);
}
#[test]
fn plucked_string_tracks_pitch_at_two_sample_rates() {
    for sample_rate in [22050, 44100] {
        let ctx = RenderContext {
            sample_rate,
            channels: 1,
            bpm: 120.0,
        };
        let instrument = AcousticInstrument::new(AcousticVoice::PluckedGuitar, 42);
        let data = instrument.render(&note(0.8), &ctx); // A3, 220 Hz
        let expected = f64::from(sample_rate) / 220.0;
        let from = (0.02 * f64::from(sample_rate)) as usize;
        let to = (0.18 * f64::from(sample_rate)) as usize;
        let best = ((expected * 0.94) as usize..=(expected * 1.06) as usize)
            .max_by(|&a, &b| {
                correlation(&data, from, to, a).total_cmp(&correlation(&data, from, to, b))
            })
            .unwrap();
        assert!(
            (best as f64 - expected).abs() <= expected * 0.03,
            "sample_rate {sample_rate} period {best}, expected {expected}"
        );
    }
}
fn correlation(data: &[f32], from: usize, to: usize, lag: usize) -> f64 {
    let (mut cross, mut aa, mut bb) = (0.0, 0.0, 0.0);
    for i in from..to {
        let (a, b) = (f64::from(data[i]), f64::from(data[i + lag]));
        cross += a * b;
        aa += a * a;
        bb += b * b;
    }
    cross / (aa * bb).sqrt()
}
#[test]
fn both_dsl_forms_route_each_instrument_and_preserve_dynamics() {
    for voice in VOICES {
        let source = format!("tempo 120\ntrack lead {{\n acoustic: {}\n section main [2 bars] {{\n note: [A3 C4 E4 G4] vel [95 35 80 50]\n }}\n}}", voice.name());
        let functional = format!("tempo 120\nlead = acoustic(\"{}\") |> note.pattern(\"A3 C4 E4 G4\").vel([95,35,80,50])", voice.name());
        let song = Compiler::compile(&source).unwrap();
        let other = Compiler::compile(&functional).unwrap();
        assert_eq!(
            song.track_defs[0].1.instrument,
            InstrumentRef::Acoustic(voice)
        );
        assert_eq!(song.track_defs, other.track_defs);
        assert_eq!(song.events.len(), 4);
        for (a, b) in song.events.iter().zip(other.events.iter()) {
            assert_eq!(a.trigger, b.trigger);
            assert_eq!(a.time, b.time);
            assert_eq!(a.velocity, b.velocity);
        }
        assert!((song.events[0].velocity - 95.0 / 127.0).abs() < 1e-6);
        assert!((song.events[1].velocity - 35.0 / 127.0).abs() < 1e-6);
        let router = InstrumentRouter::from_track_defs_with_kits(
            &song.track_defs,
            22050,
            42,
            &PluginRegistry::default(),
        );
        let legacy = InstrumentRouter::from_track_defs(&song.track_defs, SampleBank::new(), 42);
        let first = &song.events[0];
        let actual = router.render(first, &context());
        assert_audio(&actual, 2);
        assert_eq!(actual, legacy.render(first, &context()));
    }
    let source = r#"drums = acoustic("brush_kit") |> brush.pattern("X . X .").vel([0.6,0,0.3,0])"#;
    let song = Compiler::compile(source).unwrap();
    assert_eq!(song.events.len(), 2);
    assert!(song
        .events
        .iter()
        .all(|e| e.trigger == NoteOrSample::Sample("brush".into())));
    let router = InstrumentRouter::from_track_defs_with_kits(
        &song.track_defs,
        22050,
        42,
        &PluginRegistry::default(),
    );
    assert_audio(&router.render(&song.events[0], &context()), 2);
    assert!(Compiler::compile("drums = acoustic(\"brush_kit\") |> clap.pattern(\"X\")").is_err());
    assert!(Compiler::compile("lead = acoustic(\"made_up\") |> note.pattern(\"C4\")").is_err());
}
#[test]
fn numeric_velocities_are_validated_and_velocity_only_articulation_is_previewed() {
    let source = |vel: &str| {
        format!("lead = acoustic(\"felt_piano\") |> note.pattern(\"A3 C4\").vel({vel})")
    };
    let original = Compiler::parse(&source("[90,35]")).unwrap();
    let updated = Compiler::parse(&source("[0.4,0.8]")).unwrap();
    let diff = AstDiff::diff(&original, &updated);
    assert!(!diff.is_empty());
    assert!(!diff.is_performance_safe());
    assert_eq!(diff.apply(&original).unwrap(), updated);
    let song = Compiler::compile(&source("[0.4,0.8]")).unwrap();
    assert_eq!(
        [song.events[0].velocity, song.events[1].velocity],
        [0.4, 0.8]
    );
    for bad in ["[128,0]", "[-1,0]", "[NaN,0]", "[inf,0]", "[1e+3,0]"] {
        assert!(Compiler::compile(&source(bad)).is_err(), "accepted {bad}");
    }
    assert!(
        Compiler::compile("drums = acoustic(\"brush_kit\") |> kick.at([99999999999,0])").is_err()
    );
}
#[test]
fn original_example_compiles_with_all_five_voices() {
    let song = Compiler::compile(include_str!("../examples/organic_session.dsl")).unwrap();
    assert_eq!(song.track_defs.len(), 5);
    assert!(song.events.len() > 50);
}

#[test]
fn legacy_patterns_and_track_names_remain_compatible() {
    let source = "tempo 120\ntrack drums {\n kit: default\n section main [1 bars] {\n kick: [1 0 2 0] vel [X . x .]\n }\n}";
    let song = Compiler::compile(source).unwrap();
    assert_eq!(song.events.len(), 2);
    assert_eq!(
        [song.events[0].velocity, song.events[1].velocity],
        [1.0, 0.5]
    );
    assert!(Compiler::compile("acoustic = bass() |> note.pattern(\"C2 . E2 .\")").is_ok());
    let song = Compiler::compile("drums = acoustic(\"brush_kit\") |> kick.at([1,3])").unwrap();
    assert_eq!(song.events.len(), 2);
    assert_eq!(
        [song.events[0].time.ticks(), song.events[1].time.ticks()],
        [960, 2880]
    );
}
