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
`anruf-signal` (läuft bereits). Am Linux-Rechner:

```sh
ssh stephan@192.168.2.45
sudo apt install -y coturn
sudo install -m 640 -o root -g turnserver ~/anrufe-versuch/turnserver.conf /etc/turnserver.conf
sudo systemctl restart coturn
sudo systemctl status coturn --no-pager | head -5
# Nur bis zum nächsten Neustart (oder `systemctl restart nftables`):
sudo nft add rule inet filter input ip saddr 192.168.2.0/24 tcp dport 8771 accept
sudo nft add rule inet filter input iifname "wg0" tcp dport 8771 accept
sudo nft add rule inet filter input ip saddr 192.168.2.0/24 udp dport '{ 3478, 49160-49200 }' accept
sudo nft add rule inet filter input iifname "wg0" udp dport '{ 3478, 49160-49200 }' accept
exit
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
| 1 | Heim-WLAN, beide Apps offen. Simulator ruft iPhone, iPhone nimmt in der iOS-Anruf-Oberfläche an. Sprechen in beide Richtungen. | |
| 2 | Wie 1, iPhone ruft Simulator, Simulator nimmt mit „Annehmen“ an. | |
| 3 | iPhone im Mobilfunk (WLAN aus, VPN „Bei Bedarf“), App offen. Anruf in beide Richtungen; Klang, RTT. | |
| 4 | Wie 3, 15–20 Minuten Gespräch (Radio/Podcast neben den Mac stellen genügt). Aussetzer? Verlust am Ende? | |
| 5 | Gespräch im Heim-WLAN beginnen, dann am iPhone WLAN aus (oder hinausgehen). Wie lange bis Ton wieder kommt? Kommt er? | |
| 6 | Mobilfunk, iPhone gesperrt, App weggewischt. Im Simulator „Anrufen“ (zeigt „Gegenseite nicht verbunden“), dann Weckruf senden. Klingelt es? Sekunden von „sende Weckruf“ bis zum Klingeln? Steht nach kurzer Zeit „sim“ statt „ZeroGrid“? Annehmen, sprechen. | |
| 7 | Wie 6, aber ohne „Anrufen“ im Simulator. Nach 8 s muss der Anruf von selbst enden. Danach Schritt 6 noch einmal: klingelt es wieder? | |
| 8 | Wie 6, eine Stunde gesperrt liegen lassen, dann. | |
| 9 | Ablehnen am iPhone; Simulator ruft, während iPhone schon im Gespräch ist (besetzt). | |
| 10 | Telefon-App des iPhones → Anrufliste: darf keinen Versuchs-Anruf zeigen. | |
| 11 | Wenn zur Hand: Bluetooth-Kopfhörer im Gespräch, Lautsprecher an/aus, Stumm. | |

Schritte 3 und 6 bitte zwei- bis dreimal.

## E. Danach aufräumen (Surface)

```sh
pkill -x anruf-signal
sudo systemctl disable --now coturn
sudo systemctl restart nftables      # nimmt die Regeln von oben wieder heraus
```

`~/anrufe-versuch` kann bleiben, bis Meilenstein 1 coturn richtig einrichtet.

## Übersetzungsfehler und Änderungen am Mac

(hier notieren)
