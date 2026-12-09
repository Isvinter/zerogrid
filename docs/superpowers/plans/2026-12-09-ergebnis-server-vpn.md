# Ergebnis: Server im Dauerbetrieb und VPN

Stand: 2026-12-09 · Plan `docs/superpowers/plans/2026-12-09-server-dauerbetrieb-vpn.md` ·
Entwurf `docs/superpowers/specs/2026-12-09-server-dauerbetrieb-vpn-design.md`

Eingerichtet per SSH auf einem Rechner mit Debian 13.8 (Kernel 6.12, am Kabel über einen
USB-LAN-Adapter). Adressen, Namen und Schlüssel stehen nur auf den Geräten.

**Zusammenfassung:** Der Server läuft dauerhaft und ist über Mobilfunk durch das eigene VPN
erreichbar; Trail und Sky gleichen darüber ab, auch Fotos. Ein Fund: Nach dem Wechsel der
Server-Adresse glich keine App mehr ab, bis sich jedes Gerät neu angemeldet hatte. Nicht
geprüft: das Laden eines Kartenpakets über Mobilfunk (die Bibliothek des Servers war leer) und
ein Gerät in einem fremden Netz mit demselben Adressbereich.

## Geprüft

| Prüfung | Ergebnis |
|---|---|
| Umzug der Daten | Jede Datei von `data` und der Bibliothek per SHA-256 mit der Quelle verglichen: gleich. `user list` zeigt das bisherige Konto. Der alte Ordner bleibt auf dem Entwicklungsrechner, dazu ein Archiv davon. |
| Dienst | `zerogrid-server` läuft, Katalog aus dem Heimnetz abrufbar; nach einem Neustart des Rechners laufen Server, WireGuard und Firewall von selbst. |
| Dauerbetrieb | `sleep.target` maskiert, `logind` meldet `HandleLidSwitch=ignore`, Sicherheitsupdates eingeschaltet (Probelauf ohne Fehler). Zuklappen des Deckels von Hand noch nicht bestätigt. |
| Tunnel, auf dem Rechner mit einem Stellvertreter-Gerät in einem eigenen Netz-Namensraum | Der Server antwortet durch den Tunnel (HTTP 200); der Router des Heimnetzes ist durch den Tunnel nicht erreichbar; Anlegen, Auflisten und Entfernen eines Zugangs. |
| Firewall | Mit Rücknahme nach Zeit eingespielt; neue SSH-Sitzung und Katalog aus dem Heimnetz gehen; gilt nach dem Neustart. Von außen wurde nur der WireGuard-Port geprüft (über den Tunnel), kein Scan der übrigen Ports. |
| Fester Name | Zeigt auf die öffentliche Adresse des Anschlusses; ein zweiter Lauf des Skripts meldet nichts. |
| Sicherung | Von Hand gestartet: Archiv mit Datenbank und Dateien liegt da, der Server läuft danach wieder; Timer steht auf 03:30. |
| iPhone über Mobilfunk | Handshake von einer Mobilfunk-Adresse (also Portfreigabe und Name in Ordnung), VPN schaltet sich bei WLAN aus selbst ein. Sky: „funktioniert einwandfrei“. Trail: Abgleich mit dem Server geht, auch Fotos über Mobilfunk. Unverschlüsseltes HTTP durch den Tunnel macht iOS keine Schwierigkeiten. |

## Funde

1. **Konten hängen an der Adresse.** Nach dem Umstellen der Server-Adresse zeigten Base, Trail
   und Sky das Konto weiter, am Server kam aber kein Abgleich an: Der Zugang eines Geräts geht
   nur an die Adresse, unter der er ausgestellt wurde (so gewollt, `core-app/src/accounts.rs`).
   Behoben ohne Code: Jedes Gerät meldet sich einmal neu an (Base über „Anderes Konto anmelden“,
   Trail über den Code aus „Gerät hinzufügen“, Sky unter „Konto“); Touren und Stand bleiben.
   Der Weg steht im README. Am Server stehen danach alte und neue Geräteeinträge.
   **Vorschlag für später:** ein Schritt „Der Server ist umgezogen“ in den Apps, der Adresse und
   Zugang zusammen wechselt, und ein deutlicherer Hinweis als „bleibt angemeldet“.
2. **dynv6 veröffentlicht einen Namen erst nach bestätigter E-Mail-Adresse.** Bis dahin nimmt
   die Schnittstelle Meldungen an („addresses updated“), die Namensserver kennen den Namen aber
   nicht. Steht jetzt im README.
3. **deSEC nimmt derzeit keine neuen Namen unter `dedyn.io` an;** deshalb dynv6.
4. **Wunsch aus der Prüfung (Trail):** Mit Konto und laufendem Abgleich bleiben Touren in der
   Liste als „nicht gesendet“ markiert, und „Neue an Base senden“ meldet, Base sei nicht
   verfügbar. Der direkte Weg zu Base ist mit Server nicht mehr nötig und soll nicht mehr so
   aussehen, als fehle etwas. Eigenes kleines Vorhaben.

## Offen

- Kartenpaket über Mobilfunk laden (erst eine Region aus Base veröffentlichen; der in Base
  gespeicherte Schlüssel zum Veröffentlichen passte zuletzt nicht zu dem des Servers).
- Alte Geräteeinträge am Server entfernen.
- Bleibt der Bildschirm bei zugeklapptem Deckel dunkel?
- Sicherung außer Haus; Zugänge für weitere Personen.
