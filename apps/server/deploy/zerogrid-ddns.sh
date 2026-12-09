#!/bin/sh
# Keeps a dynv6 name pointing at the public IPv4 address of this connection.
# Reads /etc/zerogrid/ddns.env:
#   DDNS_NAME   the zone, e.g. zuhause.example.org
#   DDNS_TOKEN  the HTTP token of that zone
# Reports only when the address changed, and once a day regardless.
set -eu

. /etc/zerogrid/ddns.env
: "${DDNS_NAME:?DDNS_NAME is not set}"
: "${DDNS_TOKEN:?DDNS_TOKEN is not set}"

STATE=/var/lib/zerogrid-ddns
mkdir -p "$STATE"

address=$(curl -fsS -4 -m 20 https://checkipv4.dedyn.io/)
case "$address" in
    *[!0-9.]* | "") echo "no IPv4 address: $address" >&2; exit 1 ;;
esac

today=$(date +%F)
if [ "$(cat "$STATE/address" 2>/dev/null)" = "$address" ] &&
    [ "$(cat "$STATE/day" 2>/dev/null)" = "$today" ]; then
    exit 0
fi

# Only IPv4: the tunnel is reached over IPv4, so the zone gets no IPv6 address.
# The token travels in the URL (dynv6 offers no other way); keep it out of logs.
if ! answer=$(curl -fsS -4 -m 20 \
    "https://dynv6.com/api/update?zone=$DDNS_NAME&token=$DDNS_TOKEN&ipv4=$address" 2>&1); then
    echo "dynv6 refused the update" >&2
    exit 1
fi
echo "dynv6: $answer"
printf '%s\n' "$address" >"$STATE/address"
printf '%s\n' "$today" >"$STATE/day"
echo "$DDNS_NAME now points at this connection"
