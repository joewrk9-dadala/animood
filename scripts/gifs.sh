#!/bin/sh
# Convert the original transparent demo animations, retaining frame timing.
set -eu
for i in 0 1 2 3 4 5 6 7 8 9 10 11; do
  ffmpeg -v error -y -i "$1/$i.png" -filter_complex \
    'split[a][b];[a]palettegen=reserve_transparent=1[p];[b][p]paletteuse=alpha_threshold=128:dither=sierra2_4a' \
    -loop 0 "public/moods/$i.gif"
done
