# Mix Targets, EQ Bands, Haptics, and Foley Recipes

## 1. Video and Broadcast Delivery Targets

| Destination | Integrated LUFS | True Peak Ceiling | Notes |
| --- | --- | --- | --- |
| YouTube / Web / Video Reels | `-14 LUFS +/- 1` | `-1.0 dBTP` | Default Studio trailer and explainer target |
| Podcast / Solo Voiceover | `-16 LUFS +/- 1` | `-1.0 dBTP` | Stereo/mono spoken clarity |
| Broadcast TV (EBU R128) | `-23 LUFS +/- 0.5` | `-1.0 dBTP` | Wide dynamic range |

## 2. Game Role Starting Loudness (Normalized First)

Normalize each source clip by its loudest `400 ms` window before setting table levels:

| Role | Starting Target | Notes |
| --- | --- | --- |
| World SFX | `-16 LUFS` | `±5%` pitch jitter; compress on world-SFX bus |
| Interface (UI) | `-18 LUFS` | Short, clean, never masked by music |
| Voice / Dialogue | `-20 LUFS` | Intelligibility priority; duck music `3–6 dB` |
| Music | `-23 LUFS` | Bypass world-SFX compressor; equal-power crossfade |
| Ambience | `-28 LUFS` | Sit under lead layer; muffle when paused |

## 3. 3-Band EQ Starting Points

| Track Role | High-Pass | Low Band | Mid Band | High Band |
| --- | --- | --- | --- | --- |
| Dialogue / VO | `85 Hz` | `-1.5 dB @ 160 Hz` | `+1.5 dB @ 2.5 kHz` | `+1.0 dB @ 8 kHz` |
| Music Bed (under VO) | `60 Hz` | `-1.0 dB @ 180 Hz` | `-3.0 dB @ 2.2 kHz` | `-1.5 dB @ 9 kHz` |
| Ambient Wind / Room | `100 Hz` | `-2.0 dB @ 200 Hz` | `0.0 dB` | `-2.0 dB @ 8 kHz` |
| Impact / Hit Foley | `45 Hz` | `+2.0 dB @ 110 Hz` | `+1.0 dB @ 1.5 kHz` | `+1.5 dB @ 6 kHz` |

## 4. Dynamics, Ducking, and Haptics

- **Dialogue compression:** `threshold_db: -18`, `ratio: 3.0`, subtle makeup gain so breaths do not pump.
- **Music ducking under speech:** Attenuate `3–6 dB`, attack `15–30 ms`, release `250–450 ms`.
- **Major-hit ducking:** Attenuate music `8–10 dB` after `~0.12 s` delay so the impact cause is heard first, recover over `~0.2 s`.
- **Anti-click fade hygiene:** `fade_in_ms >= 10`, `fade_out_ms >= 15` on trimmed clips; `crossfade_ms: 15–30` on ripple cuts.
- **Haptic language:** Reserve distinct textures (`tick` UI, `thud` impact, `buzz` deny/error, `swell` charge/reward); stay silent when nothing happened and tune per hardware (phone actuator vs controller rumble vs TV remote with none).

## 5. Procedural Foley Synthesis (Offline WAV)

- **UI Click / Tick:** `12–25 ms` exponentially decaying `sine` (`1.2–2.4 kHz`) plus short high-passed noise transient.
- **Impact Thud:** Pitch-swept sine (`140 Hz -> 42 Hz` over `120 ms`) plus band-limited noise burst (`< 80 Hz` body + crisp click).
- **Whoosh / Transition:** White noise through swept low-pass/band-pass filter (`250 Hz -> 2200 Hz -> 400 Hz`) shaped by symmetric bell envelope.
- Normalize peaks below `-1.0 dBTP` and check via Studio audio analysis.
