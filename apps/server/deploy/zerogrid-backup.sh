#!/bin/sh
# Daily copy of the account data of zerogrid-server. The server stands still
# while the copy is made: database and files belong together.
set -eu

DATA=/var/lib/zerogrid
TARGET=/var/backups/zerogrid
KEEP_DAYS=7

umask 077
mkdir -p "$TARGET"

systemctl stop zerogrid-server
trap 'systemctl start zerogrid-server' EXIT

name="$TARGET/data-$(date +%F).tar"
tar -C "$DATA" -cf "$name.part" data
mv "$name.part" "$name"

find "$TARGET" -name 'data-*.tar' -mtime +"$KEEP_DAYS" -delete
find "$TARGET" -name '*.part' -mtime +1 -delete
