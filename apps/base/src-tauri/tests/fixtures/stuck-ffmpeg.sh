#!/bin/sh
# Stand-in for ffmpeg and ffprobe that never comes to an end: begins to write
# its output, if the last argument is that of a conversion, and then only waits.
for out; do :; done
case "$out" in *.tmp.jpg) echo half > "$out" ;; esac
exec sleep 30
