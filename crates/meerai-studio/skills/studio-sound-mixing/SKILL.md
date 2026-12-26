# Studio Sound Mixing, Mastering & DSP

Execute measurement-first audio mixing, Foley layering, dialogue leveling, and offline multi-track WAV mastering using `.daw.json` and Studio's pure-Rust DSP engine.

## 1. Measurement-First Rule

Agents cannot listen directly to waveforms. Always inspect quantitative metrics **before and after** every mix change:

- Analyze source clips and bounces with Studio audio analysis (K-weighted integrated **LUFS**, oversampled **true peak dBTP**, waveform peaks, and FFT spectrogram bins).
- Fix clipping (`true_peak_dbtp > -0.5`) or dead tracks before applying creative effects.

## 2. `.daw.json` Signal Chain Order

Keep tracks organized with consistent processing order:

1. **Cleanup:** `high_pass` (`75–100 Hz` on dialogue/SFX to clear rumble; skip on bass/sub kicks).
2. **Tone shaping:** `eq3_band` (subtractive cuts before additive boosts).
3. **Dynamics:** `compressor` (gentle leveling on voice/music buses).
4. **Space:** `reverb` (short subtle room mix on Foley/dialogue; keep dry clarity).
5. **Gain & pan:** Balance clip `gain_db`, track `gain_db`, stereo `pan`, and `fade_in_ms`/`fade_out_ms` (`10–30 ms` anti-click fades).
6. **Master bus:** `limiter` (`ceiling_db: -1.0`) to guarantee delivery headroom without hard clipping.

Use `ripple_cuts` for non-destructive podcast/dialogue edits with equal-power crossfades, and bounce individual stems (`export_stems: true`) for video or game middleware integration.

## 3. Spatial & Interactive Game Audio

- Store reusable cues in `.sfx.json` banks with `pitch_jitter`, `gain_jitter_db`, and `spatial_3d` distance attenuation so repeated impacts never sound robotic.
- Duck music/ambience stems by `3–6 dB` during dialogue or UI alerts.

## References

- `mix-and-dsp-targets.md` — LUFS delivery targets, EQ frequency bands, compressor/ducking settings, and procedural Foley synthesis recipes.
