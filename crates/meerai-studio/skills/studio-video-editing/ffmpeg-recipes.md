# FFmpeg Filtergraph and Delivery Recipes

Safe, compatible CLI patterns for opt-in user-installed `ffmpeg` (already on `PATH`). Pass `-nostdin` on every scripted call so `ffmpeg` never blocks waiting for terminal input, and tag `bt709` explicitly to prevent browser/phone color shifts.

## 1. Universal H.264 MP4 (Web, Desktop, Social)

Enforce even dimensions, `yuv420p`, and explicit `bt709` tags for maximum player compatibility:

```sh
ffmpeg -nostdin -y -i input.mov \
  -vf "scale=trunc(iw/2)*2:trunc(ih/2)*2,format=yuv420p" \
  -c:v libx264 -preset medium -crf 18 -movflags +faststart \
  -colorspace bt709 -color_primaries bt709 -color_trc bt709 \
  -c:a aac -b:a 192k -ar 48000 output.mp4
```

For gameplay captures destined for video compositing or frame-accurate cuts, encode dense keyframes (`-r 30 -g 30`).

## 2. WebM VP9 (Low-Size Web Delivery)

```sh
ffmpeg -nostdin -y -i input.mov \
  -c:v libvpx-vp9 -crf 30 -b:v 0 -row-mt 1 \
  -c:a libopus -b:a 128k output.webm
```

## 3. ProRes 422 HQ Intermediate (Post-Production)

```sh
ffmpeg -nostdin -y -i input.mp4 \
  -c:v prores_ks -profile:v 3 -pix_fmt yuv422p10le \
  -c:a pcm_s16le output.mov
```

## 4. Transitions, LUT Grading & Caption Burn-In

- **Cross-dissolve between two clips (`offset` = clip1_dur - fade_dur):**
  `-filter_complex "[0:v][1:v]xfade=transition=fade:duration=0.5:offset=3.5[v];[0:a][1:a]acrossfade=d=0.5[a]"`
- **3D `.cube` LUT color grade:**
  `-vf "lut3d=file=assets/luts/film.cube:interp=tetrahedral"`
- **ASS/SRT subtitle burn-in:**
  `-vf "ass=assets/captions/main.ass"` (use `.ass` for exact font/margin control across `16:9` and `9:16`).

## 5. Silence, Scene Detection, Contact Sheets, and Loop Seam Check

- **Detect silence (`-35 dB` for `>= 0.5 s`):**
  `ffmpeg -nostdin -i vo.wav -af silencedetect=noise=-35dB:d=0.5 -f null -`
- **Detect scene cuts:**
  `ffmpeg -nostdin -i raw.mp4 -vf "select='gt(scene,0.35)',showinfo" -f null -`
- **Pre-render contact sheet (beats + cut flanks):**
  `ffmpeg -nostdin -y -i rough.mp4 -vf "fps=1,scale=320:-1,tile=4x4" .meerai/tmp/contact.png`
- **Loop seam check:** Compare last-frame-to-first-frame pixel delta against normal adjacent frame deltas; require the wrap delta to stay within `p90` of frame-to-frame motion.

## 6. Two-Pass Broadcast Loudness Normalization (`-14 LUFS / -1.0 dBTP`)

- Pass 1 (measure): `ffmpeg -nostdin -i in.mp4 -af loudnorm=I=-14:TP=-1.0:LRA=11:print_format=json -f null -`
- Pass 2 (apply measured `measured_I`, `measured_TP`, `measured_LRA`, `measured_thresh`, `offset` with `linear=true`).
