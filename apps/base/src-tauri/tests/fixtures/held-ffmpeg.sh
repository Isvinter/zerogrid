#!/bin/sh
# Stand-in for ffmpeg: writes "started" next to its output (the last argument),
# and the output only once "go" is there. Gives up after about 10 s.
for out; do :; done
dir=$(dirname "$out")
: > "$dir/started"
tries=0
while [ ! -e "$dir/go" ]; do
  tries=$((tries + 1))
  [ "$tries" -gt 200 ] && exit 1
  sleep 0.05
done
echo picture > "$out"
