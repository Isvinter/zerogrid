# Übergabe Trail für Android, Stufe 1: Karte, ans Samsung Galaxy S23

Stand: 2026-12-18 · Branch `feature/trail-android` · Plan
`docs/superpowers/plans/2026-12-17-trail-android-stufe-1-karte.md` · Entwurf
`docs/superpowers/specs/2026-12-17-trail-android-design.md`

**Reihenfolge:** Alle Aufgaben der Stufe sind gebaut und auf dem Emulator geprüft. **Auf einem
echten Handy lief die App noch nie.** Jetzt folgen der Schlüssel, die erste Installation und der
Versuch (Teil 1 und 2), dann die Prüfliste (Teil 3). Erst danach gibt es einen Pull Request und
den Merge. Findet der Versuch einen Fehler (Kern, Karte oder Route), stoppen wir dort und reden,
bevor weitergemacht wird. (Der Versuch vom 2026-12-18 auf dem S23+ ist bestanden; diese Übergabe
bleibt als Anleitung für eine Wiederholung auf einem anderen Handy.)

Der Server, die Datenbank, die iPhone-App, Base und Sky sind unverändert. Am Kern kam nur eine
Funktion dazu (`crates/core-ffi/src/transfer.rs`).

## Geprüft unter Linux

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all --check`, `cargo clippy … -D warnings` | ohne Befund |
| `cargo test --workspace` (ohne `vario-app`, Sensor-Plugin) | alle bestanden |
| `scripts/test_make_tokens.py` (23 Tests), `make-tokens.py --check` | bestanden |
| `./gradlew testDebugUnitTest lintDebug assembleRelease` | bestanden |
| `scripts/test.sh` auf dem Emulator (Android 16, API 36) | 40 Geräte-Tests, keiner gescheitert, die Suchtests liefen (Paket mit Suchindex auf dem Emulator) |
| Release ohne Google-Dienste (`releaseRuntimeClasspath`) | keine Abhängigkeit aus `com.google.android.gms`, `firebase`, `mlkit` |

Das ist der Emulator, kein Handy. Nicht geprüft sind: Kamera, echtes GPS und Kompass, Akku, die
Samsung-Eigenheiten, Mobilfunk und VPN.

## Was zu tun ist

Alles an **zwei** Geräten: dem Rechner (Linux, Terminal im Ordner des Repositorys) und dem Handy.

### Teil 1: Schlüssel und erste Installation

1. **Rechner, einmal: der Schlüssel.** Im Terminal des Rechners diesen Block einfügen. Er macht
   ein zufälliges Passwort, zeigt es nie an, schreibt beide Dateien nur für dich lesbar (Modus
   600) und ändert nichts, wenn es schon einen Schlüssel gibt. Am Ende steht „Schlüssel ist
   fertig“:

   ```bash
   K=~/.config/zerogrid/android
   [ -e "$K/trail.jks" ] && echo "Schlüssel gibt es schon, nichts geändert" || (
     umask 077; mkdir -p "$K"; export PW=$(openssl rand -hex 24)
     keytool -genkeypair -keystore "$K/trail.jks" -alias trail -keyalg RSA -keysize 4096 -validity 10000 -dname "CN=ZeroGrid Trail" -storepass:env PW &&
     printf 'storeFile=trail.jks\nstorePassword=%s\nkeyAlias=trail\nkeyPassword=%s\n' "$PW" "$PW" > "$K/keystore.properties" &&
     keytool -list -keystore "$K/trail.jks" -storepass:env PW && echo "Schlüssel ist fertig" )
   ```

   **Den ganzen Ordner `~/.config/zerogrid/android/` sofort auf einen zweiten Ort kopieren**
   (USB-Stick): beide Dateien zusammen genügen, damit jeder Updates signieren kann. Geht der
   Schlüssel verloren, lässt sich die App nur nach dem Löschen neu installieren, und mit ihr gehen
   ihre Daten verloren.
2. **Handy: Entwickleroptionen.** Einstellungen → Über das Telefon → Softwareinformationen, siebenmal
   auf „Build-Nummer“ tippen. Dann Einstellungen → Entwickleroptionen → **USB-Debugging** von Hand
   einschalten; ohne das kommt die Frage „USB-Debugging zulassen?“ in Schritt 4 nie.
3. **Handy: „Auto Blocker“ aus** (auf manchen Geräten „Automatische Sperre“ genannt). Er verbietet,
   Apps vom Computer aus zu installieren, auch per Kabel; das Skript scheitert sonst. Am
   schnellsten findet man ihn mit der Suche in den Einstellungen (sonst Einstellungen → Sicherheit
   und Datenschutz → Auto Blocker; die Menüs heißen je nach Version leicht anders). **Nach der
   Installation wieder an.**
4. **Handy per Kabel an den Rechner.** Ist USB-Debugging (Schritt 2) an, fragt das Handy
   „USB-Debugging zulassen?“; mit OK bestätigen. Am
   Rechner prüfen: `source apps/trail-android/scripts/env.sh && adb devices` zeigt eine Zeile mit
   `device` (nicht `unauthorized`).
5. **Rechner:** `apps/trail-android/scripts/install-phone.sh`. Es baut Kern und signierte App,
   installiert sie über eine vorhandene und startet sie. Meldet es etwas, steht dabei, was zu tun
   ist.
6. **Handy: Auto Blocker wieder an.**

### Teil 2: Der Versuch (erledigt)

Für den ersten Versuch gab es eine vorläufige Seite „Geräteprüfung“ (Kern, Karte, Route,
Seitengröße). Sie hat ihren Zweck erfüllt und ist entfernt; die gemessenen Werte stehen im Plan
unter „Stand nach Aufgabe 4“. Nach der Installation lädt man eine Karte aus Base oder vom Server
(Teil 3) und sieht damit, ob Karte, Route und Suche laufen.

### Teil 2b: VPN (Schritt 6 der Aufgabe 4)

Nötig, damit der Server auch unterwegs erreichbar ist (Punkt 4 der Prüfliste).

1. **Server (SSH auf den Rechner zu Hause), als root:** `sudo zerogrid-vpn-peer add handy-s23`
   zeigt den Zugang als QR-Code.
2. **Handy:** WireGuard-App installieren (F-Droid oder Play Store), **+ → QR-Code scannen**,
   Tunnel „zuhause“ nennen, einschalten.
3. **Handy:** Einstellungen → Verbindungen → Weitere Verbindungseinstellungen → VPN → Zahnrad
   von WireGuard: **„Durchgehend aktives VPN“ an**, **„Verbindungen ohne VPN blockieren“ aus**.
4. Prüfen: mobile Daten an, WLAN aus, im Browser des Handys die Adresse des Servers (mit Port
   8770) öffnen; es kommt eine Antwort des Servers. (Adresse wie in Base unter „Server“.)

### Teil 3: Prüfliste für das S23

Vorbereitung: Kartenpaket auf dem Rechner (Base oder der Server) bereit, Handy im Heim-WLAN.

**Für Punkt 5 braucht die Suche ein Paket mit Suchindex.** Das Paket
`data/regions/isarwinkel-achensee` ist vor der Suche gebaut worden und hat keinen. Soll es einen
bekommen, am Rechner (dauert, lädt Daten; Entscheidung des Nutzers):

```bash
scripts/build-region.sh isarwinkel-achensee --steps osm,search,manifest
```

Danach das Paket neu laden (Punkt 2 oder 3). Ohne Index geht die Prüfliste bis auf die Suche.

1. **Update ohne Löschen.** Ein zweites Mal `apps/trail-android/scripts/install-phone.sh` mit
   dem Handy am Kabel. Die App wird über die erste installiert, nichts wird gelöscht; Kartenpaket
   und Einstellungen sind danach noch da.
2. **Karte laden per QR-Code oder Adresse** im Heim-WLAN: Optionen → Verbindungen, entweder
   „QR-Code in Base scannen“ (der Code aus Base: dort „Gerät verbinden“ öffnen, die Kamera auf den
   QR-Code halten) oder die Adresse tippen. Dann Karten → die Region antippen → Laden. **Mitteilungen
   erlauben, wenn Android fragt** (das Laden geht auch ohne, nur zeigt Android dann keine
   Mitteilung mit Fortschritt). **Beim Laden Trail verlassen (Home-Taste) und den Bildschirm sperren**: die Mitteilung mit Fortschritt bleibt, das Laden
   wird fertig. Auch der Akku-Hinweis von Android („Akku“-Einstellungen der App) darf es nicht
   anhalten; wenn doch, aufschreiben, welche Einstellung.
3. **Abbrechen und fortsetzen; Flugmodus mitten im Laden.** Laden starten, „Abbrechen“; erneut
   laden: es setzt dort fort, wo es war (der Fortschritt springt nicht auf null). Dann noch
   einmal laden und mitten im Laden den Flugmodus einschalten: der Reiter „Karten“ zeigt oben in Rot „Laden fehlgeschlagen – Verbindung unterbrochen“ statt
   eines Absturzes; Flugmodus aus, die Region noch einmal antippen und **„Laden“** tippen: es führt
   zu Ende. („Erneut versuchen“ gibt es nur, wenn die Liste der Pakete nicht gelesen werden konnte.)
4. **Mobilfunk durch das VPN (kleines Paket).** WLAN aus, mobile Daten und WireGuard an. Adresse
   des Servers wie in Base, dann das kleinste Paket laden, das der Server anbietet (die Größe
   steht in der Zeile, vor „Stand“, zum Beispiel „120 MB · Stand …“). Dabei läuft das Laden durch
   den Tunnel.

4a. **Zu Hause im WLAN mit eingeschaltetem Tunnel.** Das Handy im Heim-WLAN, WireGuard an
    (Durchgehend aktiv): ist der Server erreichbar, und lässt sich eine Karte laden? Ob der
    Router das von innen erlaubt, ist offen. Geht es nicht, den Tunnel zu Hause von Hand
    ausschalten (die Karten kommen dann aus Base im WLAN) und das aufschreiben.
5. **Flugmodus, App neu starten:** Karte, **Suche** (ein Ort, eine Adresse, eine Kategorie wie
   „Apotheke“; es gibt Unterkunft, Essen, Lebensmittel, Apotheke, Tankstelle, Camping, Parken und Sehenswertes), eigene Position. Alles geht ohne Netz. (Suche nur mit Suchindex, siehe oben.)
6. **Aussehen:** Sommer, Winter, Hell, Dunkel, Relief, Hangneigung, Höhenlinien nacheinander.
   Die Zeichen vor den Zeilen in den Optionen (⇄ ◐ ⓘ) sehen gleichmäßig aus. Verschieben und
   Zoomen der Karte ist flüssig. Am rechten Rand der Karte fehlte im Emulator
   ein Streifen von etwa 3 mm ohne Schummerung (Hillshade): nachsehen, ob das echte Handy ihn
   auch zeigt.
7. **Position draußen:**
   - Der Kegel zeigt in die richtige Richtung, auch wenn die Karte gedreht ist, und flach in der
     Hand ebenso wie aufrecht.
   - **Nur „ungefährer Standort“** erlauben (der Dialog bietet „Ungefähr“ an): die App zeigt den Hinweis „Trail braucht den genauen Standort – in den Einstellungen unter
     Standort „Genauer Standort“ einschalten.“ Dann „Nur diesmal“ wählen, die App in der
     Übersicht der letzten Apps schließen, kurz warten, die App öffnen und den Positionsknopf
     tippen: Android fragt erneut, oder die App verweist auf die Einstellungen.
   - Eine Stunde mit der Position an: wie viel Akku ist weg (Einstellungen → Akku → Nutzung)?
8. **QR-Code scannen, mit der echten Kamera:**
   - Der Kopplungscode aus Base: die Adresse steht danach da, in Base ist **kein** neues Gerät
     gekoppelt (Base, „Gerät verbinden“ zeigt es nicht als „Gekoppelt mit …“, und unter
     „Gekoppelte Geräte“ steht kein neues).
   - Der Anmeldecode eines Server-Kontos: die Adresse des Servers wird gesetzt, angemeldet wird
     noch nicht (das kommt mit Stufe 3).
   - Ein fremder QR-Code (etwa von einer Verpackung): ein Hinweis, nichts wird übernommen.
   - Die Kamera ist wieder frei, wenn man die Seite verlässt oder Trail in den Hintergrund legt
     (Kamera-App öffnen: sie geht).
9. **Zurück-Geste** (von links oder rechts wischen) aus der Suche, aus den Seiten der Optionen und
   aus dem Blatt: sie geht jeweils einen Schritt zurück, schließt nie die App zu früh. Bei Handys
   mit der Bedienung mit drei Tasten gilt stattdessen die Zurück-Taste „<“ (die Wischgeste gibt es
   dort nicht).
10. **Region ausblenden, einblenden, löschen.** Ausgeblendet fehlt sie in Karte und Suche, bleibt
    aber auf dem Handy; eingeblendet ist sie wieder da; gelöscht muss sie neu geladen werden
    (vorher Punkt 2 oder 3 gemacht haben, sonst ist das Paket weg).
11. **Das Urteil der Nutzerin:** Was ist unklar, was fehlt für den Alltag? Auch kleine Dinge:
    Schrift zu klein, ein Knopf zu nah am Rand, ein Wort, das man nicht versteht.

## Nach der Prüfliste

Ergebnisse (Versuch, Punkte 1–11, das Urteil) kommen in den Plan, Abschnitt „Stand nach Aufgabe 4“,
und in die Erinnerung. Dann: Pull Request (nach Rückfrage), Merge mit `--no-ff` nach Freigabe.

## Noch offen

- Schlüssel, Versuch und der größte Teil der Prüfliste sind am 2026-12-18 gemacht; die Ergebnisse stehen im Plan unter „Stand nach Aufgabe 4“. Offen: Punkt 4 und 4a (auf dem Handy ist kein WireGuard eingerichtet), der Anmeldecode eines Kontos (Punkt 8), Kegel draußen und Akku (Punkt 7), das Urteil der Nutzerin (Punkt 11).
- Leichte Mikroruckler beim Zoomen und Drehen der Karte auf dem S23+; Ursache nicht untersucht.
- Das Kartenpaket hat keinen Suchindex (siehe Teil 3); ob es neu gebaut wird, entscheidet der Nutzer.
- Hinweise aus den Prüfungen der Aufgaben, die nur ein echtes Handy zeigt: Kompass (gedrehte Karte,
  flach und aufrecht), Dialog für den ungefähren Standort, Akku, echte Kamera, Glyphen,
  Flüssigkeit, Laden bei gesperrtem Bildschirm, „Akku“-Einstellungen. Sie stehen alle in Teil 3.
- Das Handy hat Android 17 und die Bedienung mit drei Tasten: Zurück ist dort die Taste „<“, die Wischgeste gibt es nicht.
- Die App hat noch kein eigenes Symbol (Icon); das kommt später.
