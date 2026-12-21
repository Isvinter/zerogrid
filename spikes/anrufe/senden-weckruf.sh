#!/bin/bash
# Throwaway: sends a content-free VoIP push (PushKit) to the spike app, straight to Apple's sandbox.
#   ./senden-weckruf.sh <AuthKey_XXXXXXXXXX.p8> <VoIP-Kennzeichen> [Wartezeit in s]
set -euo pipefail
[ $# -ge 2 ] || { echo "Aufruf: $0 <AuthKey_XXXXXXXXXX.p8> <VoIP-Kennzeichen> [Wartezeit in s]" >&2; exit 2; }
key=$1
token=$(printf %s "$2" | tr -d '[:space:]')
team=${TEAM_ID:-29WG4SD523}
id=${KEY_ID:-$(basename "$key" .p8 | sed 's/^AuthKey_//')}
[ -r "$key" ] || { echo "Schlüsseldatei nicht lesbar: $key" >&2; exit 2; }
[[ $token =~ ^[0-9a-f]+$ ]] || { echo "Das Kennzeichen darf nur 0-9 und a-f enthalten." >&2; exit 2; }
sleep "${3:-0}"

b64() { openssl base64 -e -A | tr -- '+/' '-_' | tr -d =; }
head=$(printf '{"alg":"ES256","kid":"%s"}' "$id" | b64)
claims=$(printf '{"iss":"%s","iat":%s}' "$team" "$(date +%s)" | b64)
sign=$(printf %s "$head.$claims" | openssl dgst -binary -sha256 -sign "$key" | b64)
nonce=$(openssl rand -hex 16)

echo "$(date +%T.%3N) sende Weckruf"
curl -sS --http2 -w 'HTTP %{http_code}\n' \
  -H "authorization: bearer $head.$claims.$sign" \
  -H "apns-topic: de.zeibig.zerogrid.anrufversuch.voip" \
  -H "apns-push-type: voip" -H "apns-priority: 10" -H "apns-expiration: 0" \
  -d "{\"aps\":{},\"z\":\"$nonce\"}" \
  "https://api.sandbox.push.apple.com/3/device/$token"
