# Versuch: Sprachanruf über coturn im VPN, mit CallKit und Anruf-Weckruf

Stand: 2026-12-21 · Branch `spike/anrufe` · Wegwerf-Code, wird nicht gemerged.
Meilenstein 0 aus `docs/superpowers/specs/2026-12-21-anrufe-design.md`.

Eine eigene kleine App „Anruf-Versuch“; Trail und der ZeroGrid-Server bleiben unberührt. Auf dem
Surface laufen dafür zusätzlich coturn (Relay für den Ton) und `anruf-signal` (reicht die Signale
zwischen den zwei Apps weiter und stellt Relay-Zugänge aus, Port 8771). Die App wurde unter Linux
geschrieben und nie in Xcode gebaut: Fehler beim Übersetzen beheben und unten notieren.

## Fragen

1. Kommt Ton über coturn auf dem Surface an, im Heim-WLAN und im Mobilfunk durchs VPN?
2. Wie klingt es, wie groß ist die Verzögerung (RTT), gibt es Aussetzer?
3. Benutzt der Simulator das Mikrofon des Mac?
4. Wie schnell klingelt das gesperrte iPhone nach einem Anruf-Weckruf, und erreicht die App dann den
   Server rechtzeitig?
5. Übersteht ein Gespräch den Wechsel vom Heim-WLAN in den Mobilfunk?

## A. Surface einrichten (Nutzer, braucht sudo)

Claude hat schon vorbereitet: `~/anrufe-versuch/` mit `turn-secret`, `turnserver.conf` und
`anruf-signal` (läuft bereits). Auf dem Server (erledigt 2026-12-21):

```sh
sudo apt install -y coturn
sudo install -m 640 -o root -g turnserver ~/anrufe-versuch/turnserver.conf /etc/turnserver.conf
sudo systemctl restart coturn
sudo systemctl status coturn --no-pager | head -5
# Nur bis zum nächsten Neustart (oder `systemctl restart nftables`):
sudo nft add rule inet filter input ip saddr 192.168.2.0/24 tcp dport 8771 accept
sudo nft add rule inet filter input iifname "wg0" tcp dport 8771 accept
sudo nft add rule inet filter input ip saddr 192.168.2.0/24 udp dport '{ 3478, 49160-49200 }' accept
sudo nft add rule inet filter input iifname "wg0" udp dport '{ 3478, 49160-49200 }' accept
```

Meldet `install`, dass es die Gruppe `turnserver` nicht gibt: `getent group | grep -i turn` zeigt
den richtigen Namen.

## B. App bauen (Mac)

```sh
git fetch && git switch spike/anrufe
cd spikes/anrufe
xcodegen generate
open AnrufVersuch.xcodeproj
```

1. Xcode lädt das Paket WebRTC (github.com/stasel/WebRTC). Klappt das nicht, im Projekt unter
   „Package Dependencies“ die neueste Version wählen und notieren.
2. Schema „AnrufVersuch“ auf das **echte iPhone**. Xcode meldet die App-Kennung mit Push selbst an.
3. Dasselbe Schema auf einen **Simulator** (zweites Fenster/zweiter Lauf).
4. In beiden Apps: Adresse `192.168.2.45:8771`; im iPhone Mein Name `iphone`, Gegenseite `sim`; im
   Simulator umgekehrt. „Speichern und verbinden“. Mikrofon und lokales Netzwerk erlauben.
   „Server: verbunden“ muss erscheinen.
5. Am iPhone das VoIP-Kennzeichen „Teilen“ und auf den Linux-Rechner bringen (z. B. per Nachricht
   in Trail an dich selbst und in Base kopieren). Nie ins Repo.

## C. Weckruf senden (Linux-Rechner)

```sh
cd ~/Coding/zerogrid/spikes/anrufe
./senden-weckruf.sh ~/Dokumente/kram/AuthKey_*.p8 <VoIP-Kennzeichen>       # sofort
./senden-weckruf.sh ~/Dokumente/kram/AuthKey_*.p8 <VoIP-Kennzeichen> 20    # nach 20 s
```

`HTTP 200` heißt: Apple hat ihn angenommen. Die Uhrzeit davor mit dem Protokoll der App vergleichen.

## D. Prüfen

Nach jedem Schritt im iPhone „Protokoll teilen“ (oder Bildschirmfoto der Abschnitte „Verbindung“
und „Protokoll“). Wichtig sind: `erster eigener Kandidat: Relay`, `ICE: verbunden`,
`erster Ton empfangen`, RTT, Verlust, Überbrückt.

| Nr | Lage | Ergebnis |
|----|------|----------|
| 1 | Heim-WLAN, beide Apps offen. Simulator ruft iPhone, iPhone nimmt in der iOS-Anruf-Oberfläche an. Sprechen in beide Richtungen. | OK (2026-12-21). Ton beide Richtungen gut. Ton 6 s nach Annehmen (einmalig, später nicht wieder). |
| 2 | Wie 1, iPhone ruft Simulator, Simulator nimmt mit „Annehmen“ an. | OK. ICE 0,45 s, Ton 2,1 s nach Annehmen. |
| 3 | iPhone im Mobilfunk (WLAN aus, VPN „Bei Bedarf“), App offen. Anruf in beide Richtungen; Klang, RTT. | OK, beide Richtungen. ICE ~0,8 s, Ton ~2 s nach Annehmen. Verzögerung klein, Klang sehr gut. |
| 4 | Wie 3, 15–20 Minuten Gespräch (Radio/Podcast neben den Mac stellen genügt). Aussetzer? Verlust am Ende? | OK. 20 min 30 s, keine Aussetzer. RTT 40–60 ms (zum Schluss bis 89), Jitter 2–10 ms, Verlust 0 von ~60 700, Überbrückt 0,1 %. |
| 5 | Gespräch im Heim-WLAN beginnen, dann am iPhone WLAN aus (oder hinausgehen). Wie lange bis Ton wieder kommt? Kommt er? | OK. iPhone bittet um ICE-Neustart, ~3,6 s ohne Ton (≈180 Pakete fehlen, Verlust 0, Überbrückt 6,2 %), dann Mobilfunk RTT 57 ms. |
| 6 | Mobilfunk, iPhone gesperrt, App weggewischt. Im Simulator „Anrufen“ (zeigt „Gegenseite nicht verbunden“), dann Weckruf senden. Klingelt es? Sekunden von „sende Weckruf“ bis zum Klingeln? Steht nach kurzer Zeit „sim“ statt „ZeroGrid“? Annehmen, sprechen. | 1× OK: Klingeln, kurz „ZeroGrid“, dann „sim“; Annehmen, Ton 2 s danach. iPhone: App kalt gestartet 00:06:04.79, CallKit gemeldet +47 ms, Server verbunden +0,2 s, Anruf erkannt („sim“) +0,9 s. Laufzeit Linux→Apple→iPhone offen (Linux-Zeit passte nicht). Lauf 2 (2026-12-22): Linux sendet 21:36:57.4 → iPhone hat Weckruf 21:37:01.4 (3,9 s über Apple), CallKit +0,17 s, „sim“ +0,63 s, Ton 2,4 s nach Annehmen. Lauf 3 direkt nach Test 7: klingelt wieder. |
| 7 | Wie 6, aber ohne „Anrufen“ im Simulator. Nach 8 s muss der Anruf von selbst enden. Danach Schritt 6 noch einmal: klingelt es wieder? | OK (2026-12-22). Kaltstart: Weckruf 0,03 s nach App-Start, CallKit +0,04 s, nach 8 s von selbst beendet. Danach Test 6 klingelt wieder. |
| 8 | Wie 6, eine Stunde gesperrt liegen lassen, dann. | OK (2026-12-22). 62 min gesperrt (22:07–23:09). Klingelt, Anruf erkannt, angenommen, Ton 2,1 s nach Annehmen. Kaltstart: Linux sendet 23:09:48.141 → App gestartet +1,18 s → CallKit gemeldet +1,24 s (klingelt) → „sim“ +1,58 s. |
| 9 | Ablehnen am iPhone; Simulator ruft, während iPhone schon im Gespräch ist (besetzt). | OK. Ablehnen: Simulator meldet „Ende: abgelehnt“. Besetzt (zweiter Simulator `sim2` ruft dazwischen): „besetzt“ nach 0,08 s, laufendes Gespräch ungestört. |
| 10 | Telefon-App des iPhones → Anrufliste: darf keinen Versuchs-Anruf zeigen. | OK (2026-12-22). Anrufliste leer. |
| 11 | Wenn zur Hand: Bluetooth-Kopfhörer im Gespräch, Lautsprecher an/aus, Stumm. | OK (2026-12-22). Bluetooth-Kopfhörer, Lautsprecher an/aus, Stumm an/aus funktionieren. Beim Umschalten ~1,4 s weniger Pakete vom iPhone (kein Verlust). Wechsel der Audio-Ausgabe steht nicht im Protokoll. |

Schritte 3 und 6 bitte zwei- bis dreimal.

## E. Danach aufräumen (auf dem Server)

```sh
pkill -x anruf-signal
sudo systemctl disable --now coturn
sudo systemctl restart nftables      # nimmt die Regeln von oben wieder heraus
```

`~/anrufe-versuch` kann bleiben, bis Meilenstein 1 coturn richtig einrichtet.

## Übersetzungsfehler und Änderungen am Mac

- Simulator- und iPhone-Build liefen ohne Änderung durch (WebRTC 125.0.0, nur Warnung `allowBluetooth` veraltet).
- Der Mac hat kein Simulator-Fenster. Deshalb hört die App im Simulator auf Darwin-Benachrichtigungen
  (`Fernbedienung` in `AnrufVersuchApp.swift`):
  `xcrun simctl spawn <sim> notifyutil -p anruf.anrufen` (annehmen, ablehnen, auflegen, ping).
  Einstellungen per `simctl spawn <sim> defaults write de.zeibig.zerogrid.anrufversuch adresse|ich|gegenseite …`,
  Mikrofon per `simctl privacy <sim> grant microphone …`, Protokoll per `simctl launch --console-pty`.
