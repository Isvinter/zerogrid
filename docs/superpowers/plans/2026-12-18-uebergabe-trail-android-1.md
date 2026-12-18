# Übergabe Trail für Android, Stufe 1: Karte, ans Samsung Galaxy S23

Stand: 2026-12-18 · Branch `feature/trail-android` · Plan
`docs/superpowers/plans/2026-12-17-trail-android-stufe-1-karte.md` · Entwurf
`docs/superpowers/specs/2026-12-17-trail-android-design.md`

**Reihenfolge:** Alle Aufgaben der Stufe sind gebaut und auf dem Emulator geprüft. **Auf einem
echten Handy lief die App noch nie.** Jetzt folgen der Schlüssel, die erste Installation und der
Versuch (Teil 1 und 2), dann die Prüfliste (Teil 3). Erst danach gibt es einen Pull Request und
den Merge. Findet der Versuch in Teil 2 einen Fehler (Kern, Karte oder Route), stoppen wir dort
und reden, bevor weitergemacht wird.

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

1. **Rechner, einmal: der Schlüssel.** Genau wie im README unter „Android → Schlüssel“:

   ```bash
   mkdir -p ~/.config/zerogrid/android
   keytool -genkeypair -keystore ~/.config/zerogrid/android/trail.jks \
     -alias trail -keyalg RSA -keysize 4096 -validity 10000
   ```

   Dann `~/.config/zerogrid/android/keystore.properties` mit `storeFile=trail.jks`,
   `storePassword`, `keyAlias=trail`, `keyPassword` anlegen (derselbe Wert wie das Passwort) und
   `chmod 600 ~/.config/zerogrid/android/keystore.properties ~/.config/zerogrid/android/trail.jks`.
   **Den ganzen Ordner `~/.config/zerogrid/android/` sofort an einen zweiten Ort kopieren** (USB-Stick
   oder Passwortmanager). Geht der Schlüssel verloren, lässt sich die App nur nach dem Löschen
   neu installieren, und mit ihr gehen ihre Daten verloren.
2. **Handy: Entwickleroptionen.** Einstellungen → Über das Telefon → Softwareinformationen, siebenmal
   auf „Build-Nummer“ tippen. Dann Einstellungen → Entwickleroptionen → **USB-Debugging** an.
3. **Handy: „Automatische Sperre“ aus.** Samsung kann die Installation sonst abbrechen, auch per
   Kabel (Einstellungen → Sicherheit und Datenschutz → Weitere Sicherheitseinstellungen →
   Automatische Sperre; die Menüs heißen je nach Version leicht anders). **Nach der Installation
   wieder an.**
4. **Handy per Kabel an den Rechner**, am Handy „USB-Debugging zulassen?“ mit OK bestätigen. Am
   Rechner prüfen: `source apps/trail-android/scripts/env.sh && adb devices` zeigt eine Zeile mit
   `device` (nicht `unauthorized`).
5. **Rechner:** `apps/trail-android/scripts/install-phone.sh`. Es baut Kern und signierte App,
   schiebt das Kartenpaket `isarwinkel-achensee` aufs Handy, installiert und startet die App auf der Seite
   „Geräteprüfung“. Meldet es etwas, steht dabei, was zu tun ist.
6. **Handy: Automatische Sperre wieder an.**

### Teil 2: Der Versuch („Geräteprüfung“)

Die Seite ist unter „Über ZeroGrid“ (und beim Start durch das Skript) zu sehen. **Diese Zeilen
vorlesen oder fotografieren und mitteilen:**

- die Zeile mit dem System (Android-Version, Hersteller, Modell),
- „Seitengröße: …/… KB“ (erwartet 16/16 oder 4/16; wichtig ist, dass die Bibliotheken 16 KB
  melden),
- „Kern: ok (Valhalla 3.9.1)“,
- „Karte: gezeichnet nach … s“ (Zeit, bis die erste Kachel da ist),
- „Route: …“ (die Referenzroute, erwartet rund 12 350 m; wie auf dem iPhone 12 353 m),
- die Versionszeile.

**Bestanden**, wenn Kern, Karte und Route ohne „Fehler“ dastehen. Sonst: stehen lassen, die Zeilen
mitteilen. Dann wird nichts weitergebaut. (Die Seite wird nach dem Versuch wieder entfernt.)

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
   „QR-Code scannen“ (der Code aus Base: dort „Gerät verbinden“ öffnen, die Kamera auf den QR-Code halten) oder die Adresse tippen. Dann Karten → Laden. **Beim Laden Trail verlassen
   (Home-Taste) und den Bildschirm sperren**: die Mitteilung mit Fortschritt bleibt, das Laden
   wird fertig. Auch der Akku-Hinweis von Android („Akku“-Einstellungen der App) darf es nicht
   anhalten; wenn doch, aufschreiben, welche Einstellung.
3. **Abbrechen und fortsetzen; Flugmodus mitten im Laden.** Laden starten, „Abbrechen“; erneut
   laden: es setzt dort fort, wo es war (der Fortschritt springt nicht auf null). Dann noch
   einmal laden und mitten im Laden den Flugmodus einschalten: eine Fehlermeldung statt eines
   Absturzes; Flugmodus aus, „Erneut versuchen“ führt zu Ende.
4. **Mobilfunk durch das VPN (kleines Paket).** WLAN aus, mobile Daten und WireGuard an. Adresse
   des Servers wie in Base, ein kleines Paket laden. Dabei läuft das Laden durch den Tunnel.
5. **Flugmodus, App neu starten:** Karte, **Suche** (ein Ort, eine Adresse, eine Kategorie wie
   „Café“), eigene Position. Alles geht ohne Netz. (Suche nur mit Suchindex, siehe oben.)
6. **Aussehen:** Sommer, Winter, Hell, Dunkel, Relief, Hangneigung, Höhenlinien nacheinander.
   Die Zeichen vor den Zeilen in den Optionen (⇄ ◐ ⓘ) sehen gleichmäßig aus. Verschieben und
   Zoomen der Karte ist flüssig.
7. **Position draußen:**
   - Der Kegel zeigt in die richtige Richtung, auch wenn die Karte gedreht ist, und flach in der
     Hand ebenso wie aufrecht.
   - Die Höhe über dem Meer ist plausibel (Isarwinkel rund 700 bis 900 m, Achensee rund 930 m);
     Androids Rohwert wäre 45 bis 50 m zu hoch.
   - **Nur „ungefährer Standort“** erlauben (der Dialog bietet „Ungefähr“ an): die App zeigt den Hinweis „Trail braucht den genauen Standort – in den Einstellungen unter
     Standort „Genauer Standort“ einschalten.“ Mit „Nur diesmal“ erlauben, App schließen, am
     nächsten Tag öffnen: sie fragt erneut.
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
   aus dem Blatt: sie geht jeweils einen Schritt zurück, schließt nie die App zu früh.
10. **Region ausblenden, einblenden, löschen.** Ausgeblendet fehlt sie in Karte und Suche, bleibt
    aber auf dem Handy; eingeblendet ist sie wieder da; gelöscht muss sie neu geladen werden
    (vorher Punkt 2 oder 3 gemacht haben, sonst ist das Paket weg).
11. **Das Urteil der Nutzerin:** Was ist unklar, was fehlt für den Alltag? Auch kleine Dinge:
    Schrift zu klein, ein Knopf zu nah am Rand, ein Wort, das man nicht versteht.

## Nach der Prüfliste

Ergebnisse (Versuch, Punkte 1–11, das Urteil) kommen in den Plan, Abschnitt „Stand nach Aufgabe 4“,
und in die Erinnerung. Dann: Pull Request (nach Rückfrage), Merge mit `--no-ff` nach Freigabe. Die
Prüfseite „Geräteprüfung“ (`TrialScreen.kt`, die Zeile unter „Über ZeroGrid“, der Startparameter
`trial`) wird nach dem bestandenen Versuch entfernt.

## Noch offen

- Der Schlüssel (Teil 1) und der Versuch (Teil 2) sind nicht gemacht.
- Das Kartenpaket hat keinen Suchindex (siehe Teil 3); ob es neu gebaut wird, entscheidet der Nutzer.
- Hinweise aus den Prüfungen der Aufgaben, die nur ein echtes Handy zeigt: Kompass (gedrehte Karte,
  flach und aufrecht), Höhe, Dialog für den ungefähren Standort, Akku, echte Kamera, Glyphen,
  Flüssigkeit, Laden bei gesperrtem Bildschirm, „Akku“-Einstellungen. Sie stehen alle in Teil 3.
- Android 16 und Samsung One UI sind unbekannt; Einstellungsmenüs können anders heißen.
