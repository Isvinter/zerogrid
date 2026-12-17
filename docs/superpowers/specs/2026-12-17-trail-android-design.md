# Trail für Android

Stand: 2026-12-17 · Entwurf, noch nicht freigegeben

## Worum es geht

Trail gibt es bisher nur für das iPhone. Die Frau des Nutzers hat ein Samsung Galaxy S23 und soll
Trail dort im Alltag benutzen: zum Radfahren mit Karte und Routing, regelmäßig als Ersatz für
WhatsApp (Text, Fotos, Punkte, Live-Standort) und als Karte beim Wandern. Dazu kommt „mehr oder
weniger alles“ andere, auch die Statistik. Sie ist zunächst die Hauptnutzerin.

Private Daten im eigenen System zu halten ist einer der Gründe für das ganze Projekt. Das gilt auch
hier.

## Ziele

1. Trail auf Android kann am Ende, was Trail auf dem iPhone kann (Ausnahmen unter „Nicht-Ziele“).
2. Jede der sechs Stufen unten ist für sich benutzbar und kommt einzeln aufs Handy.
3. Aufbau, Farben und Wörter sind wie auf dem iPhone, damit beide einander helfen können. Bedienung,
   Zurück-Geste, Dialoge und Berechtigungen sind wie auf Android üblich.
4. Führung, Aufzeichnung und Live-Standort laufen bei gesperrtem Bildschirm weiter.
5. Karte, Suche, Planung und Führung gehen ohne Netz.

## Nicht-Ziele

- Ein größerer Umbau der iPhone-App oder das Verschieben ihrer Logik in den Kern.
- Play Store, Tablets, Wear OS, Android Auto, Querformat.
- Sky für Android.
- Maximales Akkusparen. Was wenig kostet, wird übernommen (GPS nur bei Bedarf, gröber bei Rast);
  großer Zusatzaufwand dafür nicht (Entscheidung des Nutzers).
- Kopplung mit Base, um Touren im Heimnetz zu senden, und das Holen einzelner Routen von Base. Mit
  Konto erledigt beides der Abgleich. Karten von Base im Heimnetz zu laden bleibt.
- Der Import-Ordner für Kartenpakete. Karten kommen vom Server oder von Base.
- Neue Funktionen, die es auf dem iPhone nicht gibt. Videos bleiben ein eigenes Vorhaben.

## Was auf keinen Fall passieren darf

- Eine Aufzeichnung endet oder verliert Punkte, ohne dass man es merkt.
- Der Live-Standort läuft weiter, ohne dass man es sieht, oder über die gewählte Dauer hinaus.
- Eine Nachricht geht verloren oder erscheint doppelt.
- Touren, Nachrichten oder der Kontoschlüssel landen in Googles Sicherung oder bei einem Dritten.
- Ein Update der App löscht Touren oder Karten oder lässt sich nicht über die alte Version
  installieren.
- Das iPhone, Base, Sky oder ihre Daten leiden unter dem Port.

## Was wir wissen

- Der Rust-Kern (`core-app` über `core-ffi`, UniFFI) rechnet Touren, Planung, Führung, Suche, Abgleich,
  Nachrichten, Statistik und Packlisten. Die CI prüft `cargo check` für drei Android-Ziele. Gebaut und
  gelaufen ist er auf Android noch nie.
- `core-ffi` baut heute nur `staticlib` und `lib`; Android braucht zusätzlich `cdylib`.
- Die Oberfläche auf dem iPhone sind rund 27.000 Zeilen Swift, dazu rund 12.000 Zeilen Unit-Tests und
  5.000 Zeilen UI-Tests. Die größten Teile: Nachrichten 5.500, Planung 2.600, Packen 2.400.
- `valhalla-mobile` 0.6.4 gibt es für Android (`io.github.rallista:valhalla-mobile`). Die
  Bibliothek liegt für `arm64-v8a` und `x86_64` bei, verlangt Android 7 und ist für 16-KB-Speicherseiten
  ausgerichtet. Nach den Versionshinweisen trägt sie Valhalla 3.9.1, wie auf dem iPhone. Ab 0.6.5 ist
  es 3.9.2; die passt nicht zu den Routingdaten der Regionen.
- Kacheln und Schriften holt die Karte auf dem iPhone über ein eigenes Schema aus dem Kern. Die Adresse
  ist ein Parameter von `offline_style`, der Kern muss dafür nicht geändert werden.
- `scripts/make-tokens.py` schreibt die Gestaltungswerte heute als CSS und Swift.
- Der Server kennt Geräte der Art `trail`. Android-Geräte melden sich genauso an; das Konto braucht
  keine Änderung am Server.
- Der Server ist von unterwegs nur durch das eigene WireGuard erreichbar. Das „Bei Bedarf“ der
  iPhone-App gibt es in der WireGuard-App für Android nicht.
- Der Entwicklungsrechner (Linux) kann bauen und emulieren. Android SDK, NDK und Emulator fehlen noch.
  Auf der Systemplatte sind 181 GB frei, auf `/mnt/data_ssd` 2,7 TB.

## Wege, die zur Wahl standen

1. **Native App, Swift-Logik nach Kotlin übertragen (vom Nutzer gewählt).** Kotlin und Jetpack
   Compose, derselbe Rust-Kern, MapLibre Native und `valhalla-mobile`. Das iPhone ist die Vorlage, seine
   Tests beschreiben das Verhalten. Preis: Die Ablauflogik der Oberfläche gibt es danach zweimal,
   spätere Änderungen an Trail fallen doppelt an.
2. **Erst mehr Logik in den Kern ziehen, dann die App.** Beide Apps würden dünner. Dafür müsste die
   fertige, am Gerät geprüfte iPhone-App umgebaut und neu geprüft werden, und auf Android gäbe es lange
   nichts.
3. **Web-Oberfläche in einer App-Hülle wie bei Sky.** Die Oberfläche von Base ist für den Desktop gebaut;
   Ortung und Führung bei gesperrtem Bildschirm brauchen trotzdem native Teile, und die Karte läuft
   träger.

Regel für später: Neue Fachlogik kommt in den Kern. Findet der Port in Swift eine Rechnung, die in den Kern
gehört, wird sie hier übertragen und notiert, nicht nebenbei auf dem iPhone umgebaut.

## Aufbau

```
 Oberfläche (Compose)      Karte, Blatt mit Reitern, Seiten
        │
 Steuerung (Kotlin)        je Bereich eine Klasse, wie die …Controller in Swift
        │
 Kern-Anbindung            erzeugte UniFFI-Bindung, Ereignisse auf dem Hauptthread
        │                        ▲
 Rust-Kern (core-ffi)      Valhalla (valhalla-mobile) · Kacheln für MapLibre · GPS aus dem Dienst
```

- Die App liegt in `apps/trail-android/`, der Ordnerbau folgt den Bereichen in
  `apps/trail/ZeroGridTrail/` (Map, Plan, Guide, Messages, …), damit man Gegenstücke findet.
- Ein Skript baut den Kern für `arm64-v8a` (S23) und `x86_64` (Emulator) und erzeugt die
  Kotlin-Bindung. Erzeugtes wird nicht eingecheckt, wie auf dem iPhone.
- `make-tokens.py` bekommt eine Kotlin-Ausgabe, die `--check` mitprüft. Kartenstile und Schriften
  kommen aus `styles/` und `assets/map/fonts`, ohne Kopie im Repo.
- Mindestversion ist Android 13, mit der das S23 erschien.
- App-Kennung `de.zeibig.zerogrid.trail`, Name „ZeroGrid Trail“. Sprache Deutsch.
- Wo ein Text „iPhone“ sagt, steht „Handy“. Der Gerätename am Server ist der Modellname.

### Im Hintergrund

Führung, Aufzeichnung und Live-Standort laufen in **einem** Vordergrunddienst mit der Art „Standort“.
Er läuft genau so lange, wie mindestens eines davon aktiv ist, und zeigt dabei eine Mitteilung, die
sagt, was läuft:

```
┌────────────────────────────────────┐
│ ZeroGrid Trail                     │
│ Aufzeichnung läuft · 12,4 km       │
│ Live-Standort an Alex bis 18:30    │
│ [Live-Standort beenden]            │
└────────────────────────────────────┘
```

Antippen öffnet Trail. „Live-Standort beenden“ steht nur da, wenn er läuft. Eine Aufzeichnung lässt sich
aus der Mitteilung nicht beenden, damit das nicht aus Versehen geschieht.

Der Dienst startet nur, während Trail vorn ist; deshalb genügt die Standort-Erlaubnis „Während der
Nutzung der App“. Beendet das System Trail trotzdem, speichert der nächste Start die unterbrochene
Aufzeichnung als Tour und sagt es, wie auf dem iPhone (`finish_interrupted`). Ein Fortsetzen gibt es nicht.

**Wenn die Mitteilung fehlt.** Android lässt den Nutzer Mitteilungen verbieten und seit Android 14 auch
die eines laufenden Dienstes wegwischen. Deshalb:

- Trail fragt vor dem ersten Start von Führung, Aufzeichnung oder Live-Standort nach der Erlaubnis.
- Ohne sie startet der **Live-Standort nicht**; Trail sagt, warum, und zeigt den Weg zur Einstellung.
  Wird sie entzogen, während er läuft, endet er, sobald Trail das bemerkt.
- Führung und Aufzeichnung starten auch ohne sie. Dass sie laufen, zeigt dann nur Trail selbst.
- Wird die Mitteilung weggewischt, während etwas läuft, erscheint sie wieder.
- In Trail steht die Leiste des Live-Standorts auf jeder Seite, wie auf dem iPhone.

**Samsung.** Samsung schränkt Apps im Hintergrund zusätzlich ein. Vor dem ersten Start von Führung,
Aufzeichnung oder Live-Standort erklärt Trail das in einem Satz und öffnet die Systemabfrage, Trail von der
Akku-Optimierung auszunehmen. Lehnt man ab, geht es trotzdem; in den Optionen steht dann eine Zeile
mit dem Weg dorthin. Trail fragt nicht noch einmal von selbst.

### Netz und VPN

- Trail spricht mit dem Server über einfaches HTTP, wie auf dem iPhone; der Schutz ist das VPN.
- Auf dem Handy läuft die WireGuard-App mit einem eigenen Zugang (`zerogrid-vpn-peer add …`). In den
  Android-Einstellungen wird WireGuard als „Durchgehend aktives VPN“ gesetzt. Der Zugang leitet nur die
  Adresse des Servers durch den Tunnel; alles andere läuft wie gewohnt. „Verbindungen ohne VPN
  blockieren“ bleibt **aus**, sonst hätte das Handy kein Internet mehr.
- Dann steht der Tunnel auch im Heim-WLAN. Ob der Router das von innen zulässt, ist offen und wird
  in Stufe 1 geprüft. Geht es nicht, schaltet man den Tunnel zu Hause von Hand aus oder wir suchen
  dann einen anderen Weg.

### Daten

- Datenbank, Karten und Medien liegen im privaten Speicher der App. Googles Sicherung ist
  aus, ebenso die Übertragung beim Umzug auf ein neues Handy; `allowBackup` allein genügt dafür nicht, es braucht
  auch die Regeln für `device-transfer`. Was im Konto liegt, kommt durch den Abgleich wieder. Vor Stufe 3
  gibt es kein Konto; bis dahin gehen gespeicherte Routen beim Löschen der App verloren.
- Fotos kommen zusätzlich in die Galerie, wie auf dem iPhone in die Mediathek. Ob eine Galerie-App sie
  von dort in eine Cloud lädt, entscheidet ihre Einstellung, nicht Trail.

### Dienste von Google

Bis Stufe 6 braucht Trail keine Google-Dienste: Ortung über Android selbst, QR-Codes mit einer Bibliothek
in der App.

## Die Stufen

Jede Stufe bekommt einen eigenen Plan, Branch, PR und Gerätetest. Verhalten, Texte und Regeln sind die der
iPhone-App vom Stand `a578b0e` samt ihrer Entwürfe in diesem Ordner; hier steht nur, was dazugehört und was
auf Android anders ist.

### Stufe 1: Karte

Grundgerüst mit Bauskript, CI und Gestaltungswerten. Karte (Sommer, Winter, Dunkel), Relief,
Hangneigung, Höhenlinien, eigene Position mit Blickrichtung. Blatt mit den drei Höhen. Kartenpakete vom
Server und von Base laden, aktualisieren, ausblenden, löschen; Adresse eintippen oder als QR-Code
scannen. Suche nach Orten, Adressen und Kategorien, Karte eines Ortes.

- Ein Paket kann mehrere Gigabyte haben. Der Download läuft weiter, wenn man Trail verlässt, mit einer
  Mitteilung samt Fortschritt und „Abbrechen“. Nach einem Abbruch geht er dort weiter, wo er war.
- Reiter, deren Stufe noch fehlt, sind nicht zu sehen.
- **Zuerst** kommt ein kleiner Versuch auf dem S23: Der Kern lädt, MapLibre zeigt Kacheln aus ihm, und
  Valhalla rechnet die Referenzroute (rund 12,35 km, wie auf dem iPhone). Scheitert davon etwas, halten
  wir an und reden, bevor die Oberfläche entsteht.

### Stufe 2: Radfahren

Wegpunkte setzen, verschieben, Teilstücke, Etappen, Sportarten, Wegewahl mit Voreinstellungen, Höhenprofil,
Routen speichern und laden, „Route hierher“, „Hier starten“. Führung mit Ansagen, Abbiegehinweisen,
Abweichung, neuer Route bei Abweichung wie auf dem iPhone, Restwerten und „Position folgen“.

- Die Ansage nutzt die Sprachausgabe von Android, deutsch und ohne Netz, und senkt Musik ab. Fehlt eine
  deutsche Stimme auf dem Gerät, sagt Trail das beim Einschalten und zeigt den Weg zur Einstellung;
  die Hinweise auf der Karte gehen trotzdem.
- **Zuerst** wird auf dem S23 geprüft, dass Ortung und Ansagen eine Stunde mit gesperrtem Bildschirm
  durchlaufen.

### Stufe 3: Nachrichten

Konto (anmelden, einladen lassen, Gerät hinzufügen per Code, abmelden), Abgleich, Gespräche, Text, Bilder aus
Kamera und Galerie, Punkte, Routen und Touren empfangen, Punkte und Routen senden, Live-Standort
senden und sehen.

- Der Abgleich bringt ab hier auch Touren, Statistikwerte und Packlisten aufs Gerät. Zu sehen sind sie erst
  mit ihrer Stufe. Wer eine empfangene Tour übernimmt, bevor es den Reiter „Touren“ gibt, sieht
  deshalb nur die Vorschau; „Übernehmen“ kommt mit Stufe 4.
- **Zwischenlösung für Mitteilungen:** Ist Trail nicht vorn, fragt es im Hintergrund etwa alle
  15 Minuten beim Server nach. Das ist der kürzeste Abstand, den Android für solche Arbeit erlaubt; bei
  ruhendem Handy dauert es länger. Neue Nachrichten erscheinen mit Name und Text, je Gespräch eine
  Mitteilung; Antippen öffnet das Gespräch. Regeln für offene Seiten, Aufräumen und Abmelden wie beim
  Weckruf auf dem iPhone. Der Schalter auf der Seite „Konto“ heißt auch hier „Mitteilungen bei neuen
  Nachrichten“, darunter steht: „Kommen bis auf Weiteres mit Verzögerung.“
- Die Abfrage im Hintergrund holt Nachrichten und ihre Vorschaubilder, aber keine Tourfotos, außer im WLAN.

### Stufe 4: Touren

Aufzeichnen mit Pause, Rast und Sportwechsel, „Unterwegs“-Werte, Fotos, Text- und
Sprachnotizen, Tourenliste, Tour ansehen und bearbeiten, GPX und Tourpaket teilen, Touren senden und
übernehmen.

- Sprachnotizen werden nur auf dem Gerät in Text umgewandelt. Kann das Handy das für Deutsch nicht,
  bleibt die Notiz als Ton ohne Text, wie auf einem iPhone ohne diese Funktion.

### Stufe 5: Statistik und Packen

Statistik mit Zeiträumen, Rekorden und Diagrammen; Ausrüstung, Module und Packlisten.

### Stufe 6: Push

Eine Nachricht kommt sofort an, auch wenn Trail zu ist. Bekommt vor dem Bau einen eigenen kurzen Entwurf,
weil der Server sich ändert. Zur Wahl stehen dann Googles Dienst mit einem Weckruf ohne Inhalt, wie bei
Apple, und eine eigene Dauerverbindung zum Server, ohne Google, dafür mit ständiger Mitteilung und mehr
Verbrauch. Damit nichts umgebaut werden muss, trennt Stufe 3 in der App „es gibt etwas Neues“ von „Mitteilung
zeigen“.

## Installieren und aktualisieren

- Die App kommt als signierte APK-Datei per Kabel vom Entwicklungsrechner aufs Handy. Als Datei
  verschicken geht heute auch, ist aber nicht der zugesagte Weg: Google will 2027 weltweit verlangen, dass
  sich Entwickler auch für Apps außerhalb des Play Store anmelden. Eine Anmeldung ist für den Bau nicht
  nötig und wird erst entschieden, wenn sie gebraucht wird.
- Samsungs „Automatische Sperre“ kann die Installation verhindern, auch per Kabel. Sie steht auf der Prüfliste
  von Stufe 1 und wird für das Installieren ausgeschaltet, danach wieder an.
- Der Schlüssel zum Signieren entsteht einmal in Stufe 1, liegt außerhalb des Repos und wird vom Nutzer
  zusätzlich gesichert. Geht er verloren, lässt sich die App nur nach dem Löschen neu installieren.
- Schon der erste Bau fürs S23 ist damit signiert. Entwicklungsbauten für den Emulator haben eine andere
  Kennung und stören nicht.

## Prüfen

- **Unit-Tests** auf dem Rechner: Die Swift-Tests eines Bereichs werden mit ihm übertragen und sind die
  Messlatte für gleiches Verhalten. Die Kern-Anbindung wird dort gegen den echten Kern für Linux geprüft.
- **Emulator:** die wichtigsten Wege je Stufe, mit nachgespielter GPX-Datei als GPS und echtem
  `share-serve` oder `zerogrid-server` auf dem Rechner. Die UI-Tests des iPhones werden nicht alle
  übertragen.
- **S23:** je Stufe eine Prüfliste zum Abhaken. Gesammelt an einem Termin, weil das Handy der Frau des
  Nutzers nicht jederzeit frei ist.
- **CI:** baut App und Unit-Tests für Android; die bestehenden Prüfungen bleiben.

## Entscheidungen von Claude, bitte beim Lesen prüfen

1. Mindestens Android 13; ältere Handys bleiben außen vor.
2. Nur Hochformat.
3. Keine Kopplung mit Base und kein Holen einzelner Routen von Base.
4. Keine Sicherung durch Google. Vor Stufe 3 ist auf dem Handy nichts gesichert.
5. Die Zwischenlösung für Mitteilungen gehört zu Stufe 3.
6. Aus der Mitteilung lässt sich der Live-Standort beenden, eine Aufzeichnung nicht.
7. „Übernehmen“ einer empfangenen Tour und das Senden eigener Touren kommen erst mit Stufe 4.
8. WireGuard läuft auf dem Handy durchgehend, auch zu Hause.
9. Keine Google-Dienste bis Stufe 6.
10. Ohne Erlaubnis für Mitteilungen gibt es keinen Live-Standort; Führung und Aufzeichnung schon.
11. Installiert wird per Kabel; keine Anmeldung als Entwickler bei Google, solange es ohne geht.

## Dem Bauenden überlassen

Versionen und Bibliotheken (außer `valhalla-mobile` 0.6.4), Aufteilung in Gradle-Module, Zustandsverwaltung,
Weg der Kacheln aus dem Kern zu MapLibre, Bibliothek für QR-Codes und Kamera, Zeichen und Abstände
innerhalb der vorhandenen Gestaltung, Zuschnitt der Aufgaben in den Plänen.

## Fertig, wenn

Je Stufe: Unit-Tests und Emulator-Tests grün, Prüfliste auf dem S23 durchgegangen, PR gemergt. Insgesamt,
wenn die Frau des Nutzers Trail im Alltag für Rad, Nachrichten und Wandern benutzt und nichts vermisst, was das
iPhone kann und hier nicht als Nicht-Ziel steht.
