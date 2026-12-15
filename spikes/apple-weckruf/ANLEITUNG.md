# Versuch: Erreicht eine Mitteilungs-Erweiterung den Server durchs VPN?

Stand: 2026-12-15 · Branch `spike/apple-weckruf` · Wegwerf-Code, wird nicht gemerged.
Frage aus `docs/superpowers/specs/2026-12-11-nachrichten-teilen-design.md`, „Weckruf über Apple“.

Eine eigene kleine App („Weckruf-Versuch“), Trail bleibt unberührt. Kommt eine Mitteilung an,
fragt ihre Erweiterung bis zu 24 s lang `http://<adresse>/api/v1/status` ab und schreibt das
Ergebnis in die Mitteilung. Es geht kein Konto und kein Schlüssel hinein; der Server ändert sich
nicht. Die App wurde unter Linux geschrieben und nie in Xcode gebaut: Fehler beim Übersetzen
beheben und notieren.

`<adresse>` ist die Adresse des Servers wie in Trail unter „Verbindungen → Server“, ohne `http://`.
Echte Adressen und das Geräte-Kennzeichen nicht ins Repo schreiben.

## Aufbauen (Mac)

1. Im Repo:

   ```sh
   git fetch && git switch spike/apple-weckruf
   cd spikes/apple-weckruf
   xcodegen generate
   open WeckrufVersuch.xcodeproj
   ```

2. In Xcode das Schema „WeckrufVersuch“ und das **echte iPhone** wählen, starten. Xcode meldet die
   beiden neuen App-Kennungen mit „Push Notifications“ selbst bei Apple an. Klappt das nicht: beim
   Ziel WeckrufVersuch unter „Signing & Capabilities“ das Team prüfen.
3. Am iPhone Mitteilungen erlauben, `<adresse>` eintragen, „Speichern“.
4. Im Heim-WLAN „Jetzt prüfen“, den Zugriff aufs lokale Netzwerk erlauben, noch einmal prüfen. Es
   muss „ERREICHT“ erscheinen, sonst hier anhalten.
5. Das Geräte-Kennzeichen kopieren und auf den Mac bringen.

## Mitteilung senden

<https://developer.apple.com/notifications/push-notifications-console> öffnen, mit dem
Entwicklerkonto anmelden, die App `de.zeibig.zerogrid.weckrufversuch` wählen und eine neue
Mitteilung anlegen: Umgebung **Development**, das Geräte-Kennzeichen, Art **alert**, Priorität
**10 (hoch)**. Als Inhalt (JSON):

```json
{"aps":{"alert":{"title":"ZeroGrid","body":"Neue Nachricht"},"mutable-content":1,"sound":"default"}}
```

Die Beschriftungen in der Konsole können etwas anders heißen.

**Meldet die Konsole einen Fehler („internal-error“):** direkt an Apple senden, ohne die Konsole.
Dafür im Entwicklerkonto unter „Certificates, Identifiers & Profiles → Keys“ einen Schlüssel mit
„Apple Push Notifications service (APNs)“ anlegen und die `.p8`-Datei laden (geht nur einmal;
außerhalb des Repos sicher aufheben, der Server braucht sie später auch). Dann:

```sh
./senden.sh ~/Downloads/AuthKey_XXXXXXXXXX.p8 <kennzeichen>      # sofort
./senden.sh ~/Downloads/AuthKey_XXXXXXXXXX.p8 <kennzeichen> 30   # nach 30 s, Zeit zum Sperren
```

`HTTP 200` heißt: Apple hat sie angenommen.

## Prüfen

„Bei Bedarf“ bleibt in WireGuard wie gewohnt an; den Tunnel nicht von Hand einschalten.
Nicht-stören und Fokus aus. Nach jedem Schritt den Text der Mitteilung notieren (oder Bildschirmfoto).

| Nr | Lage | Ergebnis |
|----|------|----------|
| 1 | Heim-WLAN, iPhone gesperrt | |
| 2 | WLAN aus, Mobilfunk, iPhone entsperrt, Versuchs-App im Hintergrund | |
| 3 | Mobilfunk, iPhone gesperrt | |
| 4 | Mobilfunk, Versuchs-App im App-Umschalter weggewischt, gesperrt | |
| 5 | Mobilfunk, mindestens 1 Stunde gesperrt liegen lassen | |
| 6 | Kurz nach Verlassen des Heim-WLANs (WLAN aus, sofort sperren und senden) | |
| 7 | Wie 5, aber über Nacht (wenn es passt) | |

Schritte 3 und 5 bitte zwei- bis dreimal, damit ein Zufall auffällt.

## Was der Text sagt

- `ERREICHT nach 1.8 s, Versuch 1`: Die Erweiterung hat den Server erreicht.
- `NICHT erreicht` oder `ABGEBROCHEN von iOS`: nicht rechtzeitig.
- `Netz vorher: Mobilfunk, jetzt: Mobilfunk+Tunnel`: Der Tunnel war aus und kam durch die Anfrage.
- `Adresse nicht lesbar`: Der gemeinsame Schlüsselbund ging in diesem Moment nicht.
- Nur „Neue Nachricht“: Die Erweiterung lief nicht. Zuerst `mutable-content` im JSON prüfen.

## Danach

Ergebnisse in die Tabelle, committen und pushen oder einfach in den Chat schreiben. Die App
„Weckruf-Versuch“ kann vom iPhone gelöscht werden.
