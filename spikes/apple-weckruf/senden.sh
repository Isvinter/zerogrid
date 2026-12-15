#!/bin/bash
# Sends the test push straight to Apple, without the console.
#   ./senden.sh <AuthKey_XXXXXXXXXX.p8> <device token> [delay in seconds]
set -euo pipefail
[ $# -ge 2 ] || { echo "Aufruf: $0 <AuthKey_XXXXXXXXXX.p8> <Geräte-Kennzeichen> [Wartezeit in s]" >&2; exit 2; }
key=$1
token=$(printf %s "$2" | tr -d '[:space:]')
team=${TEAM_ID:-29WG4SD523}
# Apple names the file after the key.
id=${KEY_ID:-$(basename "$key" .p8 | sed 's/^AuthKey_//')}
[ -r "$key" ] || { echo "Schlüsseldatei nicht lesbar: $key" >&2; exit 2; }
[[ $token =~ ^[0-9a-f]+$ ]] || { echo "Das Geräte-Kennzeichen darf nur 0-9 und a-f enthalten." >&2; exit 2; }
sleep "${3:-0}"

b64() { openssl base64 -e -A | tr -- '+/' '-_' | tr -d =; }
head=$(printf '{"alg":"ES256","kid":"%s"}' "$id" | b64)
claims=$(printf '{"iss":"%s","iat":%s}' "$team" "$(date +%s)" | b64)
sign=$(printf %s "$head.$claims" | openssl dgst -binary -sha256 -sign "$key" | b64)

curl -sS --http2 -w 'HTTP %{http_code}\n' \
  -H "authorization: bearer $head.$claims.$sign" \
  -H "apns-topic: de.zeibig.zerogrid.weckrufversuch" \
  -H "apns-push-type: alert" -H "apns-priority: 10" \
  -d '{"aps":{"alert":{"title":"ZeroGrid","body":"Neue Nachricht"},"mutable-content":1,"sound":"default"}}' \
  "https://api.sandbox.push.apple.com/3/device/$token"
