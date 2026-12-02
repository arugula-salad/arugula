#!/usr/bin/env bash
# `just recording`'s encoder: the take's frames (./recording.spec.ts, in
# TAKE) into the site's videos and GIFs, in SITE (a checkout of
# arugula-salad/site's apps/site/public, with img/ and video/):
#   video/arugula-launch.mp4, .webm   the take (H.264 with faststart; VP9)
#   img/arugula-launch.jpg            its poster
#   video/arugula-loop-10s-16x9.mp4, -1x1.mp4, img/arugula-loop-10s.gif,
#   -1x1.gif, -16x9.jpg, -1x1.jpg     ten seconds of it: the ask, answered
#                                     from the phone
#   img/arugula-tour.gif              the README's tour, ≤ 5 MB
# The phone's frames go over the desktop's, in a bezel the spec drew, as it
# slides in and out over the laptop's last frame, held and dimmed.
set -euo pipefail
take="${1:?usage: encode.sh TAKE SITE}"
site="${2:?usage: encode.sh TAKE SITE}"
command -v ffmpeg >/dev/null || { echo "ffmpeg isn't installed (brew install ffmpeg)" >&2; exit 1; }
# shellcheck source=/dev/null
source "$take/take.env"
mkdir -p "$site/img" "$site/video"
work="$take/encode"
mkdir -p "$work"
ff() { ffmpeg -hide_banner -loglevel error -y "$@"; }

# The desktop (2880×1620 frames: 1920×1080) and the phone, each at 30 fps.
ff -f concat -safe 0 -i "$take/desktop/frames.txt" -vf "scale=1920:1080:flags=lanczos,fps=30,format=yuv420p" -c:v libx264 -crf 12 -preset fast "$work/desktop.mp4"
ff -f concat -safe 0 -i "$take/phone/frames.txt" -vf "scale=$PHONE_W:$PHONE_H:flags=lanczos,fps=30,format=yuv420p" -c:v libx264 -crf 12 -preset fast "$work/phone.mp4"

# The phone over the desktop's held frame, dimmed: up from below in
# 0.45 s, eased, and back down at the end.
in=$AT_PHONE
out=$(echo "$AT_PHONE + $PHONE_FOR - 0.45" | bc)
on="between(t,$in,$in+$PHONE_FOR)"
drop="1080*(pow(max(0,1-(t-$in)/0.45),3)+pow(min(1,max(0,(t-$out)/0.45)),3))"
ff -i "$work/desktop.mp4" -i "$work/phone.mp4" -loop 1 -i "$take/bezel.png" -filter_complex "
  [0:v]split[d][d2];
  [d2]boxblur=16:2,eq=brightness=-0.22[dim];
  [d][dim]overlay=enable='$on'[base];
  [1:v]setpts=PTS-STARTPTS+$in/TB[ph];
  [base][ph]overlay=x=$PHONE_X:y='$PHONE_Y+$drop':eof_action=pass:enable='$on'[a];
  [a][2:v]overlay=x=$PHONE_X-$BEZEL_PAD:y='$PHONE_Y-$BEZEL_PAD+$drop':shortest=1:enable='$on',format=yuv420p[v]" \
  -map "[v]" -t "$AT_END" -c:v libx264 -crf 12 -preset fast "$work/master.mp4"

# The take.
ff -i "$work/master.mp4" -c:v libx264 -crf 20 -preset slow -pix_fmt yuv420p -movflags +faststart -an "$site/video/arugula-launch.mp4"
ff -i "$work/master.mp4" -c:v libvpx-vp9 -crf 34 -b:v 0 -row-mt 1 -deadline good -an "$site/video/arugula-launch.webm"
ff -ss "$(echo "$AT_BOARD + 3" | bc)" -i "$work/master.mp4" -frames:v 1 -vf scale=1280:-2 -q:v 3 "$site/img/arugula-launch.jpg"

# The loop: the ask, the phone, and the agent gone on.
loop=$(echo "$AT_TAP - 5.5" | bc)
ff -ss "$loop" -t 10 -i "$work/master.mp4" -c:v libx264 -crf 20 -preset slow -pix_fmt yuv420p -movflags +faststart -an "$site/video/arugula-loop-10s-16x9.mp4"
# Square: the middle three quarters (the phone, and the agent's ask beside
# it), over a blur of the same frame.
x0=240
ff -i "$site/video/arugula-loop-10s-16x9.mp4" -filter_complex "
  [0:v]split[a][b];
  [a]crop=1440:1080:$x0:0,scale=1080:-2:flags=lanczos[fg];
  [b]crop=1080:1080:420:0,boxblur=24:2,eq=brightness=-0.12[bg];
  [bg][fg]overlay=0:(H-h)/2,format=yuv420p[v]" \
  -map "[v]" -c:v libx264 -crf 20 -preset slow -movflags +faststart -an "$site/video/arugula-loop-10s-1x1.mp4"
ff -ss 6 -i "$site/video/arugula-loop-10s-16x9.mp4" -frames:v 1 -vf scale=1280:-2 -q:v 3 "$site/img/arugula-loop-10s-16x9.jpg"
ff -ss 6 -i "$site/video/arugula-loop-10s-1x1.mp4" -frames:v 1 -vf scale=720:-2 -q:v 3 "$site/img/arugula-loop-10s-1x1.jpg"

# A GIF: one palette for the whole clip, only what changed drawn per frame.
gif() { # input width fps output
  ff -i "$1" -vf "fps=$3,scale=$2:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=128:stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=5:diff_mode=rectangle" "$4"
}
# The Magic-moment videos' recipe: 128 colours, Bayer, 15 fps, 1200 wide.
gif "$site/video/arugula-loop-10s-16x9.mp4" 1200 15 "$site/img/arugula-loop-10s.gif"
gif "$site/video/arugula-loop-10s-1x1.mp4" 1080 15 "$site/img/arugula-loop-10s-1x1.gif"
gif "$work/master.mp4" 1200 15 "$site/img/arugula-tour.gif"

size=$(wc -c <"$site/img/arugula-tour.gif")
[ "$size" -le 5242880 ] || { echo "arugula-tour.gif is $((size / 1024)) KB, over GitHub's 5 MB" >&2; exit 1; }
ls -l "$site/video"/arugula-launch.* "$site/video"/arugula-loop-10s-* "$site/img"/arugula-launch.jpg "$site/img"/arugula-loop-10s* "$site/img"/arugula-tour.gif
