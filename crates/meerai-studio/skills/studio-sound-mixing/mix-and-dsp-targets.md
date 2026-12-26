# Mix Targets, EQ Bands & Procedural Foley Recipes

## 1. Loudness & Headroom Delivery Targets

| Destination | Integrated LUFS | True Peak Ceiling | Notes |
| --- | --- | --- | --- |
| YouTube / Web / Video Reels | `-14 LUFS +/- 1` | `-1.0 dBTP` | Default Studio trailer & explainer target |
| Podcast / Solo Voiceover | `-16 LUFS +/- 1` | `-1.0 dBTP` | Stereo/mono spoken clarity |
| Broadcast TV (EBU R128) | `-23 LUFS +/- 0.5` | `-1.0 dBTP` | Wide dynamic range |
| Game SFX One-Shots | `-18 to -12 LUFS` | `-1.5 dBTP` | Leave headroom for overlapping voices |
| Game Music Loops | `-16 to -14 LUFS` | `-1.0 dBTP` | Duck `3–6 dB` under dialogue/SFX peaks |

## 2. 3-Band EQ Starting Points

| Track Role | High-Pass | Low Band | Mid Band | High Band |
| --- | --- | --- | --- | --- |
| Dialogue / VO | `85 Hz` | `-1.5 dB @ 160 Hz` | `+1.5 dB @ 2.5 kHz` | `+1.0 dB @ 8 kHz` |
| Music Bed (under VO) | `60 Hz` | `-1.0 dB @ 180 Hz` | `-3.0 dB @ 2.2 kHz` | `-1.5 dB @ 9 kHz` |
| Ambient Wind / Room | `100 Hz` | `-2.0 dB @ 200 Hz` | `0.0 dB` | `-2.0 dB @ 8 kHz` |
| Impact / Hit Foley | `45 Hz` | `+2.0 dB @ 110 Hz` | `+1.0 dB @ 1.5 kHz` | `+1.5 dB @ 6 kHz` |

## 3. Dynamics & Ducking Timings

- **Dialogue compression:** `threshold_db: -18`, `ratio: 3.0`, keep makeup gain subtle so breaths do not pump.
- **Music ducking under speech:** attenuate `3–6 dB`, fast attack (`15–30 ms`), smooth release (`250–450 ms`) so beds swell back naturally between phrases.
- **Anti-click fade hygiene:** apply `fade_in_ms >= 10` and `fade_out_ms >= 15` on every trimmed clip and `crossfade_ms: 15–30` on transcript ripple cuts.

## 4. Procedural Foley Synthesis (Offline WAV)

- **UI Click / Tick:** short `12–25 ms` exponentially decaying `sine` (`1.2–2.4 kHz`) blended with tiny high-passed noise transient.
- **Impact Thud:** pitch-swept sine (`140 Hz -> 42 Hz` over `120 ms`) + band-limited noise burst.
- **Whoosh / Transition:** white noise through swept low-pass/band-pass filter (`250 Hz -> 2200 Hz -> 400 Hz`) shaped by symmetric bell envelope.
- Always normalize peaks below `-1.0 dBTP` and verify via Studio audio analysis.
