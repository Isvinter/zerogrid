#!/bin/sh
# In place of ffmpeg: changes the file it is given, as if it were still being copied.
for argument in "$@"; do
    case "$argument" in
        file:*) printf x >> "${argument#file:}" ;;
    esac
done
# A picture to its caller.
printf '\377\330\377'
