# ZeroGrid Trail für Android

Teil von [ZeroGrid](../README.md). Trail für das iPhone: [TRAIL-IOS.md](TRAIL-IOS.md).

Die Android-App (`apps/trail-android/`, Kotlin, Jetpack Compose und MapLibre Native) ist in
Stufe 1 gebaut: die Karte. Sie braucht keine Google-Dienste (keine Abhängigkeit aus
`com.google.android.gms`, `com.google.firebase`, `com.google.mlkit`). Mindestens Android 13
(API 33), Bau gegen API 36; die Bibliotheken sind für 16-KB-Seiten ausgerichtet. Gebaut wird für
`arm64-v8a` (Handys) und `x86_64` (Emulator). Der Versuch auf dem echten Handy (Samsung Galaxy
S23) steht noch aus; die Prüfliste dafür steht in
`docs/superpowers/plans/2026-12-18-uebergabe-trail-android-1.md`. Die weiteren Stufen sind
Radfahren (2), Nachrichten (3), Touren (4), Statistik und Packen (5) und Push (6); Entwurf:
`docs/superpowers/specs/2026-12-17-trail-android-design.md`.

**Bedienung (Stufe 1):**

- **Karte** offline aus den installierten Kartenpaketen: Sommer, Winter, Hell, Dunkel, Relief,
  Hangneigung und Höhenlinien. Das Blatt unten hat drei Höhen und die Reiter „Karten“ und
  „Optionen“; Reiter von Stufen, die es noch nicht gibt, fehlen.
- **Optionen → Darstellung** stellt die Karte ein; **Verbindungen** nimmt die Adresse von Base
  oder eines Servers an, getippt oder per QR-Code (Kamera; fremde Codes geben einen Hinweis,
  gekoppelt wird dabei nichts); **Über ZeroGrid** zeigt die Version.
- **Karten:** Pakete von Base (im selben WLAN, ohne Server) oder vom Server laden,
  aktualisieren, ausblenden, einblenden und löschen. Der Download läuft als Vordergrunddienst
  mit Mitteilung („Abbrechen“) weiter, auch bei gesperrtem Bildschirm, und setzt nach einem
  Abbruch dort fort, wo er war.
- **Eigene Position** mit Blickrichtung (Kegel); ohne Standortfreigabe oder mit nur „ungefährem
  Standort“ gibt die App einen Hinweis. Die Höhe über dem Meer zeigt Stufe 1 nirgends; die App
  nimmt sie aber schon in der richtigen Form (die geoidbezogene von Android, nicht den Rohwert
  über dem Ellipsoid, der in den Alpen 45 bis 50 m zu hoch wäre) für spätere Stufen auf.
- **Suche** nach Orten, Adressen und Kategorien, ohne Netz, und die Karte zu einem Ort. Sie
  braucht ein Kartenpaket mit Suchindex (siehe Testen).
- Die Routenplanung (Valhalla 0.6.4 ist eingebunden) hat noch keine Oberfläche; sie kommt mit
  Stufe 2.

**Werkzeuge:** JDK 21 oder neuer, Rust mit `rustup target add aarch64-linux-android
x86_64-linux-android`, dazu das Android SDK mit Plattform 36, Build-Tools 36.0.0, NDK und
Emulator. SDK, Emulator-Abbild (`trail`) und Gradle-Cache liegen nicht auf der Systemplatte,
sondern unter `/mnt/data_ssd/Coding/zerogrid/android/` (`sdk`, `avd`, `gradle`);
`apps/trail-android/scripts/env.sh` setzt die Pfade, jedes Skript lädt es selbst. Für eigene
Befehle: `source apps/trail-android/scripts/env.sh`. Der Ort lässt sich mit der
Umgebungsvariable `ZEROGRID_ANDROID_ROOT` ändern. Die SDK-Lizenzen nimmt man einmal an, und das
neue Kommandozeilenwerkzeug `android` immer mit `--no-metrics` aufrufen, damit nichts an Google
gesendet wird:

```bash
source apps/trail-android/scripts/env.sh
sdkmanager --licenses            # Lizenzen lesen und mit y annehmen
android --no-metrics <Befehl>    # das neue Werkzeug nie ohne --no-metrics
```

**Bauen:**

```bash
cd apps/trail-android
scripts/build-core.sh            # Rust-Kern für Android und diesen Rechner, Kotlin-Bindung
./gradlew assembleDebug          # Debug-Bau (Kennung de.zeibig.zerogrid.trail.debug)
./gradlew lintDebug assembleRelease
```

Erzeugtes (`build/`, `jniLibs`, die Bindung) liegt nicht im Repository. Die Stile und Schriften
der Karte werden beim Bau aus `styles/` und `assets/map/fonts/` kopiert.

**Testen:** `scripts/test.sh` startet den Emulator `trail` ohne Fenster (läuft schon einer, nimmt
es den), schiebt das Kartenpaket `data/regions/isarwinkel-achensee` hinzu und führt die
Gerätetests aus. Es braucht dafür:

- den Emulator und das Abbild `trail` (siehe Werkzeuge),
- `share-serve`: `scripts/test.sh` baut es selbst (`cargo build -p core-share --bin share-serve`)
  und startet zwei Kopien auf den Ports 8766 und 8767 des Rechners; ist einer der Ports belegt,
  bricht es ab,
- das Kartenpaket `data/regions/isarwinkel-achensee` (`scripts/build-region.sh`, siehe
  Offline-Karten) und für die Suchtests **ein Paket mit Suchindex** (`search.sqlite`). Ein
  Paket, das vor der Suche gebaut wurde, hat keinen; die Suchtests werden dann übersprungen,
  nicht als Fehler gezählt. Den Index fügt man einem vorhandenen Paket so hinzu (am Rechner, im
  Ordner des Repositorys; das dauert und lädt Daten, `--steps` lässt alles andere unberührt):

  ```bash
  scripts/build-region.sh isarwinkel-achensee --steps osm,search,manifest
  ```

`./gradlew testDebugUnitTest` testet ohne Gerät (dafür vorher `scripts/build-core.sh`, das auch
`share-serve` baut). Vor einem Commit läuft außerdem das Übliche des Repositorys: `cargo fmt`,
`cargo clippy`, `cargo test`, `python3 scripts/make-tokens.py --check` (die Gestaltungswerte der
App, `Tokens.kt`, sind daraus erzeugt) und `./gradlew lintDebug assembleRelease`. Ein
angeschlossenes Handy rühren die Skripte nicht an, denn sie sprechen den Emulator über seine
Kennung an.

**Schlüssel:** Das Handy nimmt ein Update nur an, wenn es mit demselben Schlüssel signiert ist wie
die installierte App. Den Schlüssel macht man einmal selbst, er liegt außerhalb des Repositorys.
Am Rechner (Linux, im Terminal) genügt dieser Block. Er macht ein zufälliges Passwort, zeigt es
nie an, schreibt beide Dateien nur für den eigenen Benutzer lesbar (Modus 600) und ändert
nichts, wenn es schon einen Schlüssel gibt:

```bash
K=~/.config/zerogrid/android
[ -e "$K/trail.jks" ] && echo "Schlüssel gibt es schon, nichts geändert" || (
  umask 077; mkdir -p "$K"; export PW=$(openssl rand -hex 24)
  keytool -genkeypair -keystore "$K/trail.jks" -alias trail -keyalg RSA -keysize 4096 -validity 10000 -dname "CN=ZeroGrid Trail" -storepass:env PW &&
  printf 'storeFile=trail.jks\nstorePassword=%s\nkeyAlias=trail\nkeyPassword=%s\n' "$PW" "$PW" > "$K/keystore.properties" &&
  keytool -list -keystore "$K/trail.jks" -storepass:env PW && echo "Schlüssel ist fertig" )
```

Danach den ganzen Ordner `~/.config/zerogrid/android/` auf einen zweiten Ort kopieren (etwa
einen USB-Stick): beide Dateien zusammen genügen, damit jeder Updates signieren kann.

Wer den Schlüssel anders macht, legt `~/.config/zerogrid/android/keystore.properties` selbst an
(bei einem PKCS12-Speicher ist `keyPassword` gleich `storePassword`) und schützt die Dateien mit
`chmod 600`:

```properties
storeFile=trail.jks
storePassword=<Passwort>
keyAlias=trail
keyPassword=<Passwort>
```

Ein anderer Ordner lässt sich mit der Umgebungsvariable `ZEROGRID_ANDROID_KEYS` wählen; ein
relatives `storeFile` gilt von diesem Ordner aus. Ohne diese Dateien baut Release unsigniert
(`app-release-unsigned.apk`) und `install-phone.sh` bricht ab. Fehlt in der Datei einer der vier
Einträge oder die Schlüsseldatei selbst, bricht nur der Release-Bau ab und nennt die Datei und
den fehlenden Eintrag (nie einen Wert); Debug-Bau und Tests gehen weiter.

**Wichtig: eine zweite Kopie.** Geht der Schlüssel oder sein Passwort verloren, lässt sich die App
auf dem Handy nie wieder aktualisieren; man müsste sie deinstallieren, und mit ihr gingen alle
Daten darin verloren. Der ganze Ordner `~/.config/zerogrid/android/` gehört deshalb zusätzlich an
einen zweiten Ort (etwa einen USB-Stick oder einen Passwortmanager), nie ins Repository. Die
Versionsnummer (`versionCode`) ist die Zahl der Commits, jeder Bau geht also über den vorigen.

**Aufs Handy:**

1. Am Handy: **Einstellungen → Über das Telefon → Softwareinformationen**, siebenmal auf
   „Build-Nummer“ tippen, dann **Einstellungen → Entwickleroptionen → USB-Debugging** einschalten.
   Bei Samsung gibt es außerdem den **Auto Blocker** (auf manchen Geräten **Automatische Sperre**
   genannt; je nach Version unter **Einstellungen → Sicherheit und Datenschutz → Auto Blocker**).
   Am schnellsten findet man ihn mit der Suche in den Einstellungen. Er verbietet, Apps vom
   Computer aus zu installieren; solange man installiert, ausschalten, danach wieder an.
2. Handy per Kabel anstecken, die Frage „USB-Debugging zulassen?“ bestätigen.
3. Am Rechner: `apps/trail-android/scripts/install-phone.sh`. Es baut den Kern und die signierte
   App, installiert sie über eine vorhandene (deinstalliert nie, löscht keine Daten) und startet
   sie. Karten lädt man danach in der App aus Base oder vom Server. Es nimmt das
   eine angeschlossene Handy, keinen Emulator; bei keinem, mehreren oder einem noch nicht
   freigegebenen Handy sagt es, was zu tun ist. Eine Kennung als Argument wählt ein bestimmtes
   Gerät (`adb devices` zeigt sie).

**WireGuard auf Android:** Unterwegs erreicht das Handy den Server nur durch das VPN
des Heimnetzes. Der Zugang wird wie für das iPhone angelegt, am Server (als root, siehe „Geräte
zulassen und sperren“ unter ZeroGrid Server):

```bash
sudo zerogrid-vpn-peer add handy-s23      # zeigt den Zugang als QR-Code
```

Am Handy: die WireGuard-App (aus F-Droid oder dem Play Store), **+ → QR-Code scannen**, dem
Tunnel einen Namen geben und einschalten. Dann in der WireGuard-App den Tunnel öffnen und im
Android-Menü **Einstellungen → Verbindungen → Weitere Verbindungseinstellungen → VPN →
WireGuard** (die Wege heißen je nach Hersteller etwas anders):

- **Durchgehend aktives VPN: an.** So bleibt der Tunnel auch nach einem Neustart und im
  Hintergrund.
- **Verbindungen ohne VPN blockieren: aus.** Sonst hat das Handy zu Hause und überall, wo der
  Tunnel nicht steht, kein Netz.

Der Tunnel trägt nur die Adresse des Servers; alles andere geht wie sonst ins Netz. Deshalb
bleibt „Verbindungen ohne VPN blockieren“ aus. Base zu Hause erreicht das Handy im Heim-WLAN,
nicht durch den Tunnel.

Anders als beim iPhone gibt es kein „Bei Bedarf aktivieren“ nach WLAN; mit Durchgehend aktiv
läuft der Tunnel auch zu Hause. Mit dem Router hier geht das (erprobt am 2026-12-18); erlaubt ein
anderer Router den Weg von innen nicht, schaltet man den Tunnel zu Hause von Hand aus.
