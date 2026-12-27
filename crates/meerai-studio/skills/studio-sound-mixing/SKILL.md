# Studio Sound Mixing, Mastering, and DSP

Execute measurement-first audio mixing, Foley layering, dialogue leveling, and offline multi-track WAV mastering using `.daw.json` and Studio's pure-Rust DSP engine.

## 1. Measurement-First Rule and Attribution

Agents cannot listen directly to waveforms. Measure quantitative metrics before and after every mix change:

- Analyze clips and bounces with Studio audio analysis (K-weighted integrated **LUFS**, oversampled **true peak dBTP**, waveform peaks, and FFT spectrogram bins).
- Fix clipping (`true_peak_dbtp > -0.5`) or dead tracks before applying creative effects.
- Record title, creator, source, license, required wording, and modifications for every external audio asset. Generate in-game and copyable credits from one source table and compare against what plays.

## 2. Signal Chain and Bus Architecture

Process `.daw.json` tracks in consistent order:

1. **Cleanup:** `high_pass` (`75–100 Hz` on dialogue/SFX; skip on bass/sub kicks). Trim `80–120 ms` leading silence from stock impact clips so transients land on visual contact.
2. **Tone shaping:** `eq3_band` (subtractive cuts before additive boosts).
3. **Dynamics:** `compressor` on world-SFX and dialogue buses. Route music **past** the world-SFX compressor so explosions do not pump the soundtrack.
4. **Space:** Shared short room `reverb` on Foley/dialogue. For seamless loops, render three cycles and slice the middle cycle so reverb tails wrap cleanly.
5. **Gain, pan, and fades:** Balance clip `gain_db`, track `gain_db`, stereo `pan`, and `10–30 ms` anti-click fades.
6. **Master bus:** `limiter` (`ceiling_db: -1.0`). Duck music/ambience by group (`3–6 dB` under dialogue, `8–10 dB` on major hits with `~0.12 s` delay so the cause reads first). Never cut or duck a critical warning.

Use `ripple_cuts` for non-destructive dialogue edits with equal-power crossfades, and export stems (`export_stems: true`) for video or game middleware.

## 3. Cue Table, Haptics, and Browser Lifecycle

- **One table per cue:** Map every gameplay event to sound, haptic texture, `±5%` pitch variation, `gain_jitter_db`, max concurrent voices, priority, category, and `spatial_3d` attenuation so minor ticks cannot mask warnings or wins. Rate-limit signature sounds so they stay special, and give reward tiers one timbre family varying rhythm, contour, or duration.
- **Transient sync and loop tails:** Layer impacts with low body (`< 80 Hz`) plus short high click peaking on or one frame after visual contact, never before. Restart music loops on a fresh voice over their own tail. Give muted players visual or tactile alternatives.
- **Browser lifecycle and slider feedback:** Create/resume the Web Audio context on the first user gesture, prebuild procedural buffers during idle time, muffle world buses when paused, attenuate on hidden tabs, play a live sample sound when adjusting volume sliders, and respect mute switches and separate volume controls (Master/Music/SFX).

See [mix-and-dsp-targets.md](mix-and-dsp-targets.md) for LUFS delivery targets, EQ bands, ducking timings, haptics textures, and Foley synthesis recipes.

## Verification

1. Check every rules event has a cue entry or explicit reason for silence, every spoken line maps to an asset file, and the volume curve maps default settings to the intended level.
2. Verify LUFS, true peak (`<= -1.0 dBTP`), and voice stealing/refusal counts before and after mixing. On suspected double warnings, log emitted events and voice start timestamps, solo source -> bus -> full mix (a second transient may live in the source file), and test two legitimate close warnings before adding a cooldown.
3. Export a spectrogram image to check transient onset alignment against contact frames when listening is unavailable. Compare music candidates in the same scene at matched perceived loudness across loop points and transitions.
4. Report measured metrics, cue/credits checks, eyes-closed cue recognition + muted-play alternate-cue verification, and note explicitly what requires human listening review.

## References

- [mix-and-dsp-targets.md](mix-and-dsp-targets.md) — video and game-role LUFS targets, 3-band EQ, ducking timings, haptics textures, and procedural Foley synthesis recipes.
