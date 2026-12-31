# Native acoustic-inspired instruments

Resonance's native acoustic family renders directly from events. Nothing is
recorded, downloaded, or inferred by an external model. A project's DSL, seed and
engine version define the render. Rendered timbres are approximations, not a
claim that acoustic realism has been validated against recorded instruments.

| DSL name | Mechanism | Articulation |
| --- | --- | --- |
| `felt_piano` | Damped stiff-string partials, close unison, hammer transient | Velocity controls level and brightness; bounded release |
| `plucked_guitar` | Filtered noise-excited fractional delay, body resonance | Velocity-dependent brightness/damping and natural decay |
| `upright_bass` | Darker fractional-delay pluck with independent feedback and low body resonance | Pitched decay and dynamic response |
| `bowed_strings` | Harmonics shaped by formants, evolving vibrato and seeded bow noise | Slow attack and sustained tone with release |
| `brush_kit` | Pitch-swept membrane and shaped noise with shell resonance | Separate `kick`, `snare`/`brush`, `hat` triggers |

## Patterns and dynamics

Declarative:

```text
track keys {
  acoustic: felt_piano
  section motif [2 bars] {
    note: [D4 . F4 A4] vel [90 . 58 50]
  }
}
```

Functional (default section is two bars):

```text
keys = acoustic("felt_piano") |> note.pattern("D4 . F4 A4").vel([90,0,58,50])
brushes = acoustic("brush_kit") |> brush.pattern(". X . X").vel([0,0.4,0,0.3])
```

List values in 0–1 are normalized. If any value exceeds 1, every value in the
list is interpreted on the MIDI 0–127 scale and divided by 127. Use one scale
per list; negative/non-finite/out-of-range velocities are rejected. Symbolic
`vel [X x .]` and numeric on/off *hit* patterns remain supported. A short
velocity list (including an existing scalar `.vel(0.5)`) still uses the engine's
legacy 0.8 fallback for subsequent steps; use a full velocity list or `.gain()`
for a uniform adjustment. Velocity-only edits are structural diffs and require
preview/approval, just like changes to notes. `.legato()`, `.gain()`, `.rev()` and
other available pattern transforms retain their event-level meanings.

Use these voices through the existing TUI, playback and export commands. The
optional per-event `brightness` macro parameter accepts finite normalized values;
without one, strike/pluck intensity controls the timbre. The current headless
export does not apply the TUI's full macro/layer/arrangement processing. Do not
assume arbitrary long arrangements or timing edits are reflected in export yet.

## Engine boundaries

- MIDI notes 0–127; render contexts 8–192 kHz, 1–8 channels. A note above the
  anti-aliasing margin or an invalid render context produces no sound.
- Pitched gate length is capped at six seconds per event, plus at most 0.30 s of
  release. Compose longer pieces from multiple notes, not a single endless note.
- Partial banks and delay buffers are bounded; partials near or beyond Nyquist
  are omitted. The scheduler renders the note before passing audio to the
  device queue. This is not a guarantee of deadline-safe live polyphony yet.
- Voices generate mono signals interleaved into the requested channels. Stereo
  spatial modeling, richer articulation models, and measured acoustic realism
  remain future work. Keep sufficient mix headroom when layering tracks; the
  current exporter has a hard clip boundary and block-rounded duration.
- Deterministic excitation is derived from the engine's seed, event onset,
  track ID and MIDI note/trigger. Same-machine renders are testable bitwise;
  cross-platform floating-point bit equality is not claimed.
- No sample-pack imports, external audio models, or networking were added.

Reproduce the original demo:

```sh
resonance export examples/organic_session.dsl -o organic.wav
```

The five voices are a starting set. Further native instrument types should
have their own acoustic mechanism, bounded event controls, objective repeatable
pitch/dynamic checks, and listener-scored quality before inclusion.
