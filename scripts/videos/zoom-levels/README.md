# Zoom to any level

A deterministic, silent 34-second motion-graphics illustration of Arugula’s proposed zoom: idea → objective → plan → work → PR → shipped → project map. This is recreated UI, not a recording or an existing app feature.

Requires Node 22+ and ffmpeg on Linux or macOS. From the repository root:

```sh
scripts/videos/zoom-levels/render.sh
```

The script installs locked dependencies if necessary and Playwright’s Chromium, renders at 1920×1080 / 60 fps, then encodes H.264 with yuv420p, CRF 18, slow preset, faststart and no audio. Outputs are local and ignored: `out/zoom-levels.mp4`, seven `out/stills/*.png`, and `out/poster.jpg` (1280 wide), all under this directory. Do not commit output or dependencies. The lockfile belongs with the source.

Quick checks:

```sh
scripts/videos/zoom-levels/render.sh --stills-only
scripts/videos/zoom-levels/render.sh --from 10.8 --to 12.8 --fps 30 --workers 4
```

Workers default to half the CPU count, capped at 16. A range produces a video of that range, numbered from frame zero, and only copies stills inside that range. Each video render clears the previous frames to avoid stale trailing frames. `--stills-only` renders all seven hold midpoints and the poster without encoding a movie. Chromium launch errors are fatal and leave no claimed video result.

Preview:

```sh
cd scripts/videos/zoom-levels
npm ci
npm run preview
```

Open the printed URL (`?scrub` enables a slider and real-time play/pause beneath the fixed 1920×1080 frame). Remove `?scrub` for the stage alone. All assets, including fonts and D3 modules, are served locally; no render-time external requests are allowed.

`src/timeline.js` is the shared timeline, hold views and placement table. `src/scene.js` constructs the content, composes sibling layers in JavaScript doubles, interpolates inward cameras in their common ancestor with D3’s smooth zoom and pulls back at an eased constant rate of log(width), keeps the shipped focus on an eased straight screen path to its end-card position, and exposes `window.renderFrame(seconds)`. Calling it in any order sets the complete picture. Only preview playback uses requestAnimationFrame; scene state never does.

Verification after rendering:

```sh
ffprobe -v error -show_entries stream=codec_name,width,height,pix_fmt,r_frame_rate -show_entries format=duration -of json out/zoom-levels.mp4
ffmpeg -ss 11.8 -i out/zoom-levels.mp4 -frames:v 1 /tmp/zoom-mid.png
```

Look at the seven stills and at frames in the middle of each move and through the pull-back (25.6–30.6 s): text crisp, the HUD clear of content, each child inside its parent's slot, and no jumps between frames.

## Upload

Published at https://share.files.inevitable.fyi/magic-moments/zoom-levels.mp4 (page with preview tags: `zoom-levels.html`). Everything on that share is public: only demo names (team Acme) go in the film.

```bash
# after render.sh: out/zoom-levels.mp4 and out/poster.jpg
# the page with the player and the preview tags is share/zoom-levels.html
cp share/zoom-levels.html out/
. ~/.config/home-cloud/share-s3.env   # on a machine with the homelab share's creds
cd out
for f in zoom-levels.mp4:video/mp4 poster.jpg:image/jpeg "zoom-levels.html:text/html; charset=utf-8"; do
  n=${f%%:*}; t=${f#*:}
  curl -sSf -T "$n" --aws-sigv4 "aws:amz:home-cloud:s3" --user "$AWS_ACCESS_KEY_ID:$AWS_SECRET_ACCESS_KEY" \
    -H "Content-Type: $t" "http://garage-s3:3900/share/magic-moments/${n/poster.jpg/zoom-levels.jpg}"
done
curl -sI https://share.files.inevitable.fyi/magic-moments/zoom-levels.mp4   # expect 200, video/mp4
```

The four machines are demo names: ruth-laptop, eli-laptop, hannah-laptop and build-box.

For repeatable visual QA, `node verify.mjs` checks frame 1200 rendered cold and after unrelated times for identical PNG hashes, checks the log-uniform monotone pull-back, visible anchor following the specified screen path, 40 px board gap and 48 px top padding, plan clearance, sequential whole-path fades with no overlap or movement, PR layout, HUD clearance, objective stats and resource/page errors, and saves the transition samples and adjacent boundary pairs in `out/qa/`.

In a sandbox where the existing Playwright cache is read-only, the install step may wait on a cache lock even though Chromium can launch. For this build, `PLAYWRIGHT_BROWSERS_PATH` pointed at a writable directory in `/tmp` containing links to the already installed browser directories, and `npm_config_cache` pointed at a writable temporary npm cache. Normal machines need neither override.
