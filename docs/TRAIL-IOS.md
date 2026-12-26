# ZeroGrid Trail für iOS

Teil von [ZeroGrid](../README.md). Trail für Android: [TRAIL-ANDROID.md](TRAIL-ANDROID.md).

Die iOS-App (`apps/trail/`, SwiftUI und MapLibre Native) zeigt die Sommer- und Winterkarte
samt Hangneigung und Höhenlinien offline aus installierten Regionen, dazu die eigene
Position. Routen plant sie ohne Netz, mit Valhalla in der App (valhalla-mobile) und der
Planungslogik des Rust-Kerns. Regionen und Routen holt sie im Heimnetz vom Desktop, ohne
Kabel. Touren zeichnet sie mit Abschnitten je Sportart und erkannten Rasten auf und sendet sie
im Heimnetz an Base.

**Das Blatt:** Unten liegt ein Blatt in drei Stufen, das sich hochziehen lässt. **Unten** steht
eine Zeile (zwei bei der Aufzeichnung: Art und Dauer, darunter Strecke, Aufstieg und Tempo; sonst
die Summen der Route oder ein Hinweis) mit Profil, Führen, Rückgängig, Leeren und „Aufzeichnen“.
**Halb** zeigt darunter „Unterwegs“ (sechs Kacheln, Pause und Beenden), solange aufgezeichnet
oder geführt wird, und immer „Route“ (Relief und Hangneigung, Wegewahl, Höhenprofil, Zahlen,
Etappen, Speichern), auch bei einer Aufzeichnung ohne Route; gibt es beides, wählt ein
Umschalter. **Ganz oben** gehört das Blatt den fünf Reitern **Routen**, **Touren**, **Karten**,
**Packen** und **Einstellungen**; die Zeile mit Werten und Knöpfen fehlt dort, auch während einer
Aufzeichnung und über einer offenen Tour. Solange geführt wird, steht über den Reitern die
Führungsleiste mit denselben Angaben wie auf der Karte und dem Beenden. Über dem Blatt liegen
rechts „Wegpunkte setzen“, der Knopf der Nachrichten, der Kamera- und der Standort-Knopf; bei
laufender Aufzeichnung steht statt der Kamera die Reihe **Foto · Sprachnotiz · Text**, die mit dem
Blatt wandert und bei ganz hochgezogenem Blatt oder offener Suche verschwindet (eine laufende
Sprachnotiz bleibt sichtbar, damit „Stopp“ erreichbar ist; ganz oben steht sie unten im Blatt).

**Unterwegs-Daten:** Sechs Kacheln, die Aufzeichnung oder Führung zeigt: Tempo, Ø Tempo, Höhe,
Aufstieg, Abstieg, Strecke, Zeit, Zeit in Bewegung, „Noch bis Ziel“, „Ankunft etwa“ und Uhrzeit
stehen zur Wahl (Voreinstellung: Tempo, Höhe, Aufstieg, Ø Tempo, Strecke, Noch bis Ziel). Unter
den Kacheln führt „Anpassen“ zu **Einstellungen → Unterwegs-Daten**: bis zu sechs anhaken, zum
Sortieren ziehen; die Auswahl gilt für alle Aktivitäten. Ein Wert, den es gerade nicht gibt,
zeigt „–“. Bei Führung ohne Aufzeichnung zählen die Kacheln ab Beginn der Führung, gespeichert
wird davon nichts. Gerechnet wird im Rust-Kern (`trip_status`), Swift fragt einmal je Sekunde.

**Blickrichtung:** Der Standortpunkt hat einen Kegel, der zeigt, wohin das iPhone zeigt (Kompass).
Ohne verlässlichen Kompasswert (schlechter als 30°, oder neben einem Magneten) gibt es keinen
Kegel; der Kompass läuft nur, solange die Karte sichtbar ist. Im Querformat zeigt der Kegel noch
90° daneben.

**Kamera:** Der runde Knopf rechts über dem Blatt und „Foto“ in der Reihe öffnen eine eigene
Aufnahmeansicht, die nach jedem Foto offen bleibt, bis man „Fertig“ tippt. Sie hat Zoomstufen
(0,5×, 1× und Tele, je nach Gerät), Zwei-Finger-Zoom, den Wechsel zur Frontkamera (das Foto ist
nicht gespiegelt) und zählt die Fotos. Sie nimmt in der größten Auflösung des Geräts. Blitz und
Live Photos gibt es dort nicht; dafür die Kamera-App.

**Statistik:** Im Reiter „Touren“ öffnet der Knopf **„Statistik“** ganz oben in der Liste eine
Seite mit den Zahlen aller Touren (mit Konto die des Kontos; übernommene nur, wenn sie mitzählen
sollen), wie in Base (siehe [Statistik](BASE.md#statistik)); gerechnet wird aus den gespeicherten Werten
der Touren, ohne Netz. Trail zeigt nur Touren, keine Flüge.

- **Zeitraum:** „4 Wochen“ (Balken je Tag), das Jahr (Balken je Monat, mit „‹ ›“ zwischen dem
  ersten Jahr mit Touren und diesem Jahr) oder „Gesamt“ (Balken je Jahr). In den Kacheln steht
  klein der Wert des Zeitraums davor.
- **Kacheln** Distanz, Aufstieg (mit Abstieg), In Bewegung (mit Pausen), Touren und Energie
  (siehe „Energie“ unten); darunter „Aktivität“ als Balken, umschaltbar zwischen Zeit, Distanz,
  Aufstieg und Energie, und „Sportarten“ mit den Summen je Sportart.
- **Rekorde und Meilensteine** gelten immer über alles („immer gesamt“). Ein Tipp auf einen
  Rekord schließt die Seite und öffnet die Tour auf der Karte.
- **„x Touren werden noch berechnet“:** Nach dem Start, nach jedem Abgleich und nach einem
  Kontowechsel rechnet Trail im Hintergrund Touren nach, deren Werte fehlen oder nach älteren
  Regeln gerechnet sind; die Seite zieht von selbst nach. Dabei können sich Distanz, Höhenmeter
  und Zeiten alter Touren leicht ändern. Touren, deren Punkte noch nicht vom Server geholt sind,
  warten.

**Packen:** Der vierte Reiter hat drei Zeilen mit Zahl: **Packlisten**, **Ausrüstung** und
**Module**, mit denselben Regeln und Wörtern wie in Base (siehe [Ausrüstung](BASE.md#ausrüstung) und
[Packliste](BASE.md#packliste)); gerechnet wird im Rust-Kern, alles geht ohne Netz. „Packlisten“ öffnet
eine Seite mit den Packlisten des Kontos (je Route „3 von 28“). Ohne Module erklärt der Reiter,
dass zuerst Gegenstände und Module nötig sind, und führt dorthin.

- **Packliste einer Route:** im Reiter „Routen“ die Route aufklappen und „Packliste“ tippen; eine
  Liste, die es schon gibt, öffnet auch ihre Zeile auf der Seite „Packlisten“, und „Fertig“ oder
  Wegwischen führt dorthin zurück. Schließt eine angetippte Mitteilung die Liste, öffnet sich das
  Gespräch statt der Packlisten. Oben Sportarten (die der
  Route mit einem kleinen Kartenzeichen), Dauer und Module, dann Gewicht, „ohne: …“ (höchstens
  drei Namen, nicht aufklappbar) und „n von m gepackt“. Ein Tipp auf eine Zeile hakt ab; nach
  links wischen (oder lange drücken) bietet „Streichen“, „Gestrichene zeigen (n)“ holt mit
  „Zurückholen“ zurück. Dazu „Gegenstand hinzufügen“ (mit Anzahl, auch „Neuen Gegenstand
  anlegen“), „Haken zurücksetzen“ und „Packliste entfernen“.
- **Ausrüstung und Module** wie in Base, je mit Formular („Speichern“, „Abbrechen“, „Löschen“
  mit Rückfrage). Ein Gegenstand mit einer Kategorie, die Trail nicht kennt, steht ganz unten
  (Base blendet ihn aus).
- **Abgleich:** Nach einer Runde lesen die Seiten neu, ein offenes Formular behält das Getippte;
  wurde sein Eintrag woanders gelöscht, schließt es mit Hinweis. Verschwindet die Route der
  offenen Liste, schließt die Seite und meldet „Die Route gibt es nicht mehr.“ Nach einem
  Kontowechsel zeigt der Reiter nichts vom alten Konto; von Hand ist dabei keine Packseite offen
  (sie liegen über dem Blatt mit „Einstellungen“), wäre doch eine offen, schließt sie ohne
  Meldung.

**Nachrichten:** Der runde Knopf mit Sprechblase rechts über der Karte (über Kamera und
Standort-Knopf, bei Blatt unten und halb, auch während einer Aufzeichnung) öffnet die
Nachrichten des Kontos, mit denselben Regeln und Wörtern wie in Base (siehe
[Abgleich](SERVER.md#abgleich)); an ihm steht die Zahl der ungelesenen. Gerechnet wird im Rust-Kern, Trail
zeigt nur an.

- **„Nachrichten“:** die Gespräche, neueste zuerst, mit Name, Vorschau, Zeit und Zahl;
  **„Neue Nachricht“** bietet die Konten des Servers, mit denen es noch kein Gespräch gibt.
  Abgemeldet (oder ohne Zugang) steht dort, dass man sich anmelden muss, mit „Zum Konto“.
- **Das Gespräch:** Nachrichten nach Tagen, eigene rechts; wartende mit „Wartet auf den Server“,
  abgelehnte mit „Nicht gesendet“, „Erneut versuchen“ und „Löschen“. Das Feld hat bis zu fünf
  Zeilen, die Eingabetaste macht einen Zeilenumbruch, gesendet wird mit „Senden“. Langes Drücken
  auf eine Nachricht: „Bei mir löschen“; „⋯“: „Unterhaltung leeren“ (beides mit Rückfrage, beides
  nur im eigenen Konto). Entwürfe bleiben je Gespräch, solange die App läuft.
- **Ankunft:** Bei offener App kommt eine Nachricht über die offen gehaltene Anfrage in etwa einer
  Sekunde an; eine fremde zeigt 8 Sekunden einen Hinweis „Kim: …“ unter der Suche (bei ganz
  hochgezogenem Blatt oben im Blatt), Antippen öffnet das Gespräch. Gelesen ist ein Gespräch nur,
  solange es offen und die App vorn ist; der Lesestand geht an die anderen Geräte des Kontos.
- **Mitteilungen:** Weckt der Server über Apple (siehe [Weckruf über Apple](SERVER.md#weckruf-über-apple)),
  kommt eine neue Nachricht auch bei geschlossener App und gesperrtem iPhone als Mitteilung: oben der
  Name, darunter der Text; ohne Text die Art des Anhangs wie in der Liste („📷 Bild“,
  „📍 Kartenpunkt“, „Route“, „Tour“, „📍 Live-Standort“, „Live-Standort beendet“). Die Erweiterung
  `ZeroGridTrailWake` holt beides beim Server, höchstens 3 Sekunden je Versuch und 15 Sekunden
  insgesamt; erreicht sie ihn nicht, steht dort „ZeroGrid“ und „Neue Nachricht“. Serveradresse und
  Vorschau-Schlüssel liest sie aus einem gemeinsamen Schlüsselbund, lesbar nach dem ersten
  Entsperren und nur auf diesem iPhone; den Kern und die Datenbank benutzt sie nicht. Ob der Text bei
  gesperrtem Bildschirm zu sehen ist, regelt „Vorschauen zeigen“ in den iOS-Einstellungen.
  - **Erlaubnis:** Trail fragt beim ersten Öffnen von „Nachrichten“, nie beim Start, und nur, wenn der
    Server für Trail weckt. Hat Trail die Erlaubnis schon (von der Navigation), meldet es sich ohne
    Frage an, danach bei jedem Start neu.
  - **Schalter:** **Einstellungen → Konto → „Mitteilungen bei neuen Nachrichten“**, je Gerät,
    voreingestellt an; darunter „Apple erfährt nur, dass und wann eine Nachricht kam.“ Aus nimmt die
    Meldung am Server zurück. Wurde iOS noch nie gefragt, fragt das Einschalten. Hat iOS die
    Erlaubnis nicht, steht dort „In den iPhone-Einstellungen ausgeschaltet“ mit „Einstellungen
    öffnen“. Weckt der Server nicht für Trail, fehlt die Zeile.
  - **Antippen** öffnet das Gespräch, bei „Neue Nachricht“ die Liste, auch wenn Trail dabei erst
    startet. Seiten, die nur etwas zeigen (Statistik, Packliste, Ausrüstung, Module, „Routen von
    Base“, ein Foto oder Bild groß, die Kartenseite einer Nachricht), schließen sich. Seiten mit
    Eingabe, Kamera, Fotoauswahl, eine laufende Sprachnotiz und jede offene Rückfrage halten das
    Gespräch zurück, bis man sie schließt; so geht nichts verloren. Aus einem anderen Gespräch wird
    gewechselt, sein Entwurf bleibt.
  - **Trail vorn:** keine Mitteilung, wenn das Gespräch offen ist oder der Hinweis zu sehen sein kann
    (Karte und Blatt); verdeckt eine andere Seite ihn, ein Banner ohne Ton. Mitteilungen der Führung
    bleiben wie bisher.
  - **Aufräumen,** solange Trail vorn ist: Mitteilungen eines Gesprächs verschwinden, wenn es gelesen
    ist (auch in Base) und Trail das nach ihrem Eintreffen bei einem Abgleich erfahren hat;
    „Neue Nachricht“ verschwindet, sobald Trail vorn ist.
  - **Abmelden, Kontowechsel, entzogener Zugang:** Trail löscht den Eintrag im Schlüsselbund und
    seine Mitteilungen und meldet sich bei Apple ab, auch ohne Netz. Ein Start ohne Konto tut
    dasselbe, denn der Schlüsselbund überlebt das Löschen der App.
- **Anhänge senden:** Das „+“ neben dem Feld bietet „Kamera“,
  „Bilder …“ (höchstens 10 auf einmal), „Mein Standort“, „Punkt von der Karte“, „Tour …“ und
  „Route …“. Bilder zeigt Trail vor dem Senden noch einmal; jedes wird eine eigene Nachricht, der
  Text im Feld geht mit dem ersten mit. Ein Bild aus der Kamera landet weder in „Fotos“ noch in einer
  laufenden Aufzeichnung. Ein Bild geht verkleinert (höchstens 2048 Pixel an der langen Kante, als
  JPEG) und ohne Aufnahmeort hinaus; mit **Einstellungen → Konto → „Bilder in voller Auflösung
  senden“** geht die Datei, wie sie ist, samt Aufnahmeort. Rohbilder (ProRAW/DNG) kann Base dann
  nicht zeigen.
- **„Senden an …“** gibt es auch an der Tour, in der aufgeklappten Zeile einer Route, am Suchtreffer,
  am Punkt der Karte und am großen Foto einer Tour.
- **Anhänge bekommen:** Ein Tipp öffnet ein Bild groß. „Auf Karte“ und „Ansehen“ zeigen Punkt, Route
  oder Tour auf einer eigenen Kartenseite; geplante Route, Aufzeichnung und Führung bleiben, wie sie
  sind. „Übernehmen“, „Öffnen“ und „Ergänzen“ wie in Base. Fotos einer Tour warten unterwegs auf
  WLAN, „Jetzt laden“ holt sie trotzdem. Eine übernommene Tour zeigt „Übernommen von …“ und zählt erst
  mit „Zählt in meiner Statistik“.
- **Live-Standort senden:** über „+“ → „Live-Standort“ im Gespräch oder die Zeile ganz oben in
  „Nachrichten“; einen oder mehrere Kontakte und 1 Stunde, 4 Stunden oder „Bis ich ausschalte“ wählen.
  Zum Einschalten muss der Server erreichbar sein. Trail ortet dann auch mit gesperrtem iPhone (auf etwa
  10 m genau, das kostet Akku) und meldet alle 15 Sekunden, wenn man sich mindestens 15 m bewegt hat, sonst
  jede Minute; ohne Netz wird nichts nachgereicht. Solange gesendet wird, steht oben über der Karte und auf
  jeder Seite, die sie verdeckt (nicht in der Kamera), eine Leiste mit „Beenden“. Ein Tipp auf die Leiste
  öffnet das Blatt mit den bisherigen Empfängern; „Senden“ ersetzt dann das laufende Senden. Wer dabei
  bleibt, bekommt nur die Zeile „gestartet“ mit dem neuen Ende, wer herausfällt, „beendet“. Nach der gewählten Zeit
  endet es von selbst, auch nach 12 Stunden, in denen keine Meldung durchkam. Wird die App weggewischt,
  meldet sie nichts mehr; beim nächsten Öffnen geht es sichtbar weiter, wenn die Zeit noch nicht um ist.
  Erfährt der Server ohne Netz nichts vom Beenden, steht statt der Leiste „Beendet. Deine letzte Position
  ist noch sichtbar, bis wieder Netz da ist.“ Eine Aufzeichnung läuft davon unberührt.
- **Live-Standort der anderen:** wie in Base (siehe [Abgleich](SERVER.md#abgleich)): ein Punkt mit Name und Alter auf
  der Karte, solange die App vorn ist, und ein fester Knopf am Namen im Gespräch. Antippen des Punkts bietet
  „Route hierher“, „Hierher führen“ und „Hier starten“ bzw. „Neue Route ab hier“ (siehe „Routen
  planen auf dem iPhone“ weiter unten).
- **App verlassen:** Eigene Nachrichten und ihre Dateien gehen in der Zeit weiter hinaus, die iOS
  gewährt (etwa eine halbe Minute); der Rest beim nächsten Öffnen.
- **Konto:** Nach einem Kontowechsel schließen die Seiten, und nichts vom alten Konto bleibt
  sichtbar, auch kein Entwurf. Die Rückfrage beim Abmelden nennt Nachrichten, die noch nicht am
  Server sind.

**Anrufe:** Sprachanrufe zu zweit zwischen Konten desselben Servers, wenn der Server Anrufe vermittelt
(siehe [Anrufe](SERVER.md#anrufe)). Der Ton geht immer über das Relay des eigenen Servers und ist zwischen
den beiden Geräten verschlüsselt. Unterwegs braucht es dafür das VPN.

- **Es klingelt auch bei geschlossener App:** gesperrt, mit Trail im Hintergrund oder weggewischt (gebaut,
  am iPhone noch nicht geprüft). Dafür weckt der Server das iPhone über Apple; ohne
  [`[apple]`](SERVER.md#weckruf-über-apple) klingelt es nur, solange Trail vorn ist. Apple erfährt nur, dass
  und wann es klingeln soll.
  - **„ZeroGrid“ statt des Namens** steht im ersten Moment da: iOS verlangt die Anzeige sofort, und erst dann
    fragt Trail den Server, wer anruft. Annehmen und Ablehnen gehen schon. Erreicht Trail den Server nicht
    oder ist der Anruf vorbei, hört es nach höchstens 10 Sekunden auf.
  - **Kein Schalter:** Bei wem ein Konto angemeldet ist, bei dem klingelt es, auch wenn die Mitteilungen aus
    sind. Ruhe schafft „Nicht stören“ oder ein Fokus. Nach dem Abmelden klingelt es nicht mehr, auch wenn
    man ohne Netz abmeldet.
  - **Grenzen:** Gesperrt kann das Klingeln früher enden als nach 45 Sekunden, weil iOS Trail im Hintergrund
    nur begrenzt laufen lässt; der Anrufer hört das Freizeichen weiter. Nach einem Neustart des iPhones
    blitzt ein Anruf bis zum ersten Entsperren nur kurz auf. Wurde das Mikrofon noch nie erlaubt und nimmt
    man gesperrt an, hört der andere nichts, bis Trail vorn ist und iOS fragen darf.
- **Anrufen:** mit dem Telefon in der Titelzeile des Gesprächs, links neben „⋯“. Beim ersten Mal fragt iOS
  nach dem Mikrofon. Ohne Netz steht dort „Kein Netz – Anruf nicht möglich“. Solange es beim anderen
  klingelt, hört man ein leises Freizeichen. Wer auf das Telefon tippt, während genau dieser Kontakt
  anruft, nimmt damit an; rufen sich beide zugleich an, wird es ein Gespräch. Klingelt es noch ohne Namen,
  steht dort „Du bist schon in einem Anruf“.
- **Angerufen werden:** iOS zeigt den Anruf mit seiner eigenen Oberfläche und Kims Namen. Bei „Nicht
  stören“ bleibt Trail still und lehnt nicht ab. In die Anrufliste von iOS, und damit in iCloud, kommt
  nichts.
- **Im Gespräch:** eine eigene Seite mit Name, Dauer, „Stumm“, „Lautsprecher“ und „Auflegen“. Der Pfeil
  oben links legt sie weg; dann steht oben auf jeder Seite, wie beim Live-Standort, die Leiste „Gespräch
  mit Kim“ mit der Dauer und „Auflegen“. Ein Tipp darauf öffnet die Seite wieder. Gesperrt und im
  Hintergrund geht das Gespräch weiter. Am Ende steht kurz der Grund, etwa „Besetzt“ oder „Abgelehnt“.
- **Netzwechsel:** „Verbindung wird wiederhergestellt …“; kommt der Ton binnen 20 Sekunden nicht zurück,
  endet der Anruf mit „Verbindung abgebrochen“.
- **Mikrofon nicht erlaubt:** Selbst anrufen geht dann nicht. Einen angenommenen Anruf hört man, und die
  Seite sagt, dass der andere nichts hört, mit dem Weg zu den Einstellungen.
- **Führung und Sprachnotizen:** Während eines Gesprächs spricht die Führung keine Hinweise, auch nicht
  nachträglich; Vibration und Mitteilung bleiben, die Mitteilung dann mit Ton, auch wenn die Ansage an ist.
  Sprachnotizen gehen dann nicht. Eine laufende endet beim Anrufen und schon beim Klingeln, auch wenn man
  ablehnt, und bleibt gespeichert.
- **Eigenheiten von iOS:** Das Banner eines Anrufs verdeckt das Telefon in der Titelzeile; nach oben
  wegwischen gibt es frei. Die Seitentaste lehnt ab Werk einen Anruf ab oder beendet ihn; abschalten unter
  **Bedienungshilfen → Tippen → „Beendigung von Anrufen durch die Seitentaste verhindern“**. Kommt im Gespräch
  ein Telefonanruf, heißt das rote Symbol im kleinen Banner „Beenden & Annehmen“; „Ablehnen“ steht in der
  großen Anzeige (Banner antippen).
- **Bekannte Grenze:** Stürzt der Server während eines Gesprächs ab, läuft der Ton weiter, aber das
  Auflegen kommt beim anderen erst nach etwa 16 Sekunden an. Ein gewöhnlicher Neustart stört nicht.
- **Zeilen im Gespräch:** „Anruf · 4:32 min · 14:30“, „Anruf · nicht angenommen“, „Anruf abgelehnt“ oder
  „Verpasster Anruf“; nur der verpasste zählt als ungelesen.
- **Nicht möglich:** Video, Gruppen, Halten.

Voraussetzungen: ein Mac mit Apple-Chip, Xcode, `brew install xcodegen` und
`rustup target add aarch64-apple-ios aarch64-apple-ios-sim`.

```sh
apps/trail/scripts/build-core.sh               # Rust-Kern als XCFramework und Swift-Bindings (nach jeder Änderung am Kern)
(cd apps/trail && xcodegen generate)           # erzeugt ZeroGridTrail.xcodeproj, dann in Xcode das Schema „ZeroGridTrail“ starten
apps/trail/scripts/test.sh                     # Unit- und UI-Tests im Simulator (iPhone 17)
```

Die Tests mit echten Routingdaten (Referenzwanderung, Abnahme) brauchen ein Paket von
`isarwinkel-achensee`. `test.sh` nimmt `data/regions/isarwinkel-achensee` oder den Pfad in
`ISARWINKEL_PACKAGE`. Liegt dort nur die `routing.tar`, baut das Skript daraus ein Paket nur
mit Routing (die Karte bleibt dann leer). Ohne Paket werden diese Tests übersprungen. Auf dem
iPhone läuft die Abnahme mit der dort installierten Region:
`DEVICE=<udid> apps/trail/scripts/test.sh -only-testing:ZeroGridTrailUITests/AcceptanceUITests`.

Die Tests der Regionsverwaltung und der Routen vom Desktop laden über echtes HTTP: `test.sh`
startet dafür zweimal `share-serve` (die Freigabe ohne Desktop-App, aus `crates/core-share`)
mit der Testregion `mini` und einer Route, auf Port 8766 und gedrosselt auf 8767
(`SHARE_PORT` wählt einen anderen ersten Port). Für die Tests des Sendens an Base startet es je
Test einen eigenen `share-serve --pair` mit eigenem Ordner, ab Port `SHARE_PORT + 2` (8768), und
gibt den Kopplungscode nur an diesen Test weiter. Im Simulator geht das von selbst; mit
`DEVICE` werden diese Tests übersprungen. Diese Tests beginnen mit `-resetData` und
löschen damit Regionen und Routen der App. Im Simulator ist das gewollt, auf einem iPhone mit
eigenen Daten nicht: dort nur gezielt mit `-only-testing:` laufen lassen.

Die UI-Tests der Nachrichten (`MessagesUITests`) starten die App mit `-messageFakes` (nur mit
`-selftest` im Debug-Build): Die Nachrichten kommen dann ohne Server aus einem Ersatz im
Arbeitsspeicher, angemeldet, mit den Kontakten Kim und Sam und einem Gespräch mit Kim. Ankunft,
Lesestand und gesperrte Konten prüft man von Hand gegen einen echten Server. Die Tests der Anhänge
(`AttachmentsUITests`) nehmen `-messageAttachmentFakes`, dazu ein Gespräch mit Lea mit Bild, Punkt,
Route und Tour; `-accountFake` zeigt die Seite „Konto“ angemeldet, ohne Server. Die Tests des
Live-Standorts (`LiveUITests`) nehmen `-liveFakes` (schließt `-messageFakes` ein): Kim sendet, und der eigene
Live-Standort läuft ohne Server. Gesperrtes iPhone, Netz und Ende prüft man von Hand.

Die Tests der Anrufe (`CallUITests`) nehmen `-callFakes` (schließt `-messageFakes` ein): Wer angerufen wird,
nimmt nach einer Sekunde an, ohne Server und ohne Ton. Mit `-callFakeIncoming` ruft Kim eine Sekunde nach
dem Start an. Der Simulator hat kein CallKit; dort zeigt Trail einen Anruf auf seiner eigenen Seite. Im
Debug-Build lässt er sich auch ohne Fenster bedienen, mit `start`, `answer`, `decline`, `hangup` oder `mute`
am Ende:

```sh
xcrun simctl spawn "iPhone 17" notifyutil -p de.zeibig.zerogrid.trail.call.start
```

`start` ruft den Kontakt des obersten Gesprächs an. Zeiten und Qualität eines Anrufs stehen im Systemlog
(Subsystem `de.zeibig.zerogrid.trail`, Kategorie `call`), ohne Namen. Den Ton, CallKit und Netzwechsel prüft
man mit einem iPhone; wie, steht in `docs/superpowers/plans/2026-12-23-uebergabe-anrufe-trail-mac.md`. Einen
Weckruf für Anrufe kann der Simulator nicht empfangen; das Klingeln bei geschlossener App prüft
`docs/superpowers/plans/2026-12-24-uebergabe-anrufe-klingeln-mac.md`.

Signiert wird mit dem Team aus `project.yml` (`DEVELOPMENT_TEAM`). Auf dem iPhone muss der
Entwickler einmal unter Einstellungen → Allgemein → VPN & Geräteverwaltung vertraut werden. Zwei
Ziele werden signiert: die App (`de.zeibig.zerogrid.trail`, mit „Push Notifications“ und „Keychain
Sharing“) und die Erweiterung für die Mitteilungen (`de.zeibig.zerogrid.trail.wake`, mit „Keychain
Sharing“), beide mit der Gruppe `de.zeibig.zerogrid.trail.shared`. Xcode meldet die beiden Kennungen
mit „Automatically manage signing“ selbst bei Apple an. „Push Notifications“ gibt es nur mit einem
bezahlten Entwicklerkonto, nicht mit einem „Personal Team“. Die Dateien `Info.plist` und
`.entitlements` beider Ziele schreibt `xcodegen` aus `project.yml`; sie sind eingecheckt, und was
`xcodegen generate` daran ändert, gilt.

**Einstellungen:** Der fünfte Reiter des Blatts (das „…“-Menü der Karte und das Zahnrad in
„Regionen“ gibt es nicht mehr). Es ist eine Übersicht mit neun Seiten, oben wie in Sky und
Base **Konto** und **Verbindungen**, dazwischen **Körperdaten** (siehe „Energie“ unten), dann unter „Diese App“ **Darstellung** (Sommer/Winter,
Hell/Dunkel, Hangneigung, Relief), **Wegewahl** (je Sportart mit Reglern dieselben Regler wie
beim Planen und „Zurücksetzen“ auf die Standardwerte; in der Übersicht „Standard“ oder etwa
„Angepasst: MTB, Wandern“), **Navigation** (Signalton, Mitteilung, Ansage), **Aufzeichnung**
(Rast nach, Rastumkreis, Drosseln bei Rast, Fotos auch in der Mediathek sichern),
**Unterwegs-Daten**, und ganz unten **Über ZeroGrid** (Version, Namensnennung der Kartendaten). „Verbindungen“ hat zwei Karten
mit je einem Satz und einem Zustand: **Server** („Für unterwegs: gleicht Touren mit deinem Konto
ab und bietet Karten zum Laden an.“) und **Base zu Hause** („Im selben WLAN: lädt Karten und
Routen direkt vom Rechner und schickt Touren hin – ohne Server.“). Der eine Scan-Knopf nimmt jeden
Code von ZeroGrid und reicht ihn weiter: Ein Code für ein Konto, unter „Verbindungen“ gescannt,
öffnet „Konto“, und umgekehrt.

**Regionen vom Desktop laden:** In Base unter **Einstellungen → Verbindungen** „Gerät verbinden“
wählen und in Trail unter **Einstellungen → Verbindungen** mit **„QR-Code in Base scannen“**
lesen: Das koppelt und trägt die Adresse ein. Wer nur Karten will, nimmt **„Adresse eingeben“**
(`192.0.2.20:8765` genügt); die Karte zeigt dann „◐ nur Karten – zum Senden den QR-Code in
Base scannen“. Beim ersten Mal fragt iOS nach dem Zugriff auf das lokale Netzwerk und auf die
Kamera. Danach den Reiter **Karten** öffnen: über den Knopf im Hinweis auf der Karte, solange noch
keine Region da ist, sonst im ganz hochgezogenen Blatt. Ohne Adresse steht dort
„Noch keine Verbindung. Einstellungen → Verbindungen.“ mit dem Knopf „Verbindungen öffnen“.

- **Vom Desktop:** die Regionen, die der Desktop anbietet. „Laden“ holt eine, mit
  Fortschrittsbalken. „Abbrechen“ oder ein ausgeschalteter Desktop verwirft nichts: Das
  nächste „Laden“ setzt dort fort. Ist der Desktop nicht erreichbar, steht das dort mit dem
  Grund. Karte und Planung laufen davon unberührt weiter.
- **Auf dem iPhone:** die geladenen Regionen mit Größe und Stand. Ein Tipp klappt die Zeile auf.
  „Ausblenden“ nimmt eine Region aus Karte, Höhen und Routing heraus, ohne sie zu löschen, auch
  über ein Update hinweg (Marke „ausgeblendet“, dann „Einblenden“). „Aktualisieren“ erscheint,
  wenn der Desktop eine neuere Fassung hat. „Löschen“ fragt nach.
- **Server:** Unter **Einstellungen → Verbindungen** nimmt die Karte „Server“ über **„Adresse
  eingeben“** die Adresse des eigenen [ZeroGrid Servers](SERVER.md) (z. B.
  `10.8.0.1:8770`, über das VPN; leer entfernt sie). Seine Regionen stehen mit denen von Base unter „Vom Desktop und vom Server“; geladen
  wird jeweils die neueste Version. Ist er nicht erreichbar, steht „Server nicht erreichbar.“
  mit dem Grund da. Routen und Touren gehen weiter nur an Base.
- Den Katalog liest die App nur, wenn „Regionen“ geöffnet oder die Liste heruntergezogen
  wird. Der Start und die Karte brauchen nie ein Netz.

**Routen von Base holen:** Im Reiter „Routen“ steht am Ende
**„Route von Base holen“**, solange kein Konto auf dem iPhone ist (mit Konto kommen die
Routen über den [Abgleich](SERVER.md#abgleich)). Die Liste zeigt je Route, was „Übernehmen“ täte: „Neu“,
„Aktuell“ (kein Knopf), „Am Desktop geändert“ (ersetzt die Fassung auf dem iPhone), „Auf dem
iPhone gelöscht“ (holt sie zurück) oder „Auf dem iPhone geändert“. Im letzten Fall kommt die
Desktop-Fassung als Kopie „… (Desktop)“ dazu, und die eigene Fassung bleibt.

**Touren an Base senden:** Einmal verbinden, wie oben: In Base „Gerät verbinden“, in Trail unter
**Einstellungen → Verbindungen** **„QR-Code in Base scannen“**. Danach steht in der Karte „Base zu
Hause“ „● verbunden“ mit der Adresse. „Verbindung aufheben“ (nach Rückfrage, nicht während des
Sendens) beendet das Senden; Adresse, Karten und Routen bleiben.

- **Einzeln:** In der aufgeklappten Zeile im Reiter „Touren“ und in der Tour selbst sendet
  **„An Base senden“** diese eine Tour. Ohne Kopplung öffnet der Knopf „Einstellungen →
  Verbindungen“; nach dem Scan noch einmal tippen.
- **Gesammelt:** Über der Liste „Touren“ sendet **„Neue an Base senden (n)“** alle Touren, die
  noch nicht gesendet sind oder seit dem Senden Neues haben. Eine Tour mit offener Rückfrage
  nimmt es nur mit, wenn sie seit der Frage Neues hat. In Base gelöschte Touren überspringt es.
  Danach steht eine Zusammenfassung da, etwa „3 gesendet · 1 in Base bestätigen“.
- **Mit Konto zählt der Abgleich:** Eine Tour, die ein Konto mit dem Server abgleicht, kommt
  von selbst zu Base. Sie zeigt nur das Zeichen des Abgleichs (nicht mehr „nicht gesendet“ oder
  „Neues seit dem Senden“), zählt nicht für „Neue an Base senden“ (der Knopf erscheint nur,
  solange es Touren ohne Abgleich gibt) und hat in der Liste kein „An Base senden“. In der Tour
  selbst bleibt, wenn Trail gekoppelt ist, der Nebenweg **„Direkt an Base senden“** für den
  Betrieb ohne Server. Das Paket einer übernommenen Tour nennt ihre Herkunft; kennt Base die Tour
  schon, bleiben dort Herkunft und Schalter, wie sie sind. Trail weiß, dass eine Tour am Server
  liegt, nicht, ob Base sie schon geholt hat.
- **Während des Sendens** zeigt Trail die Phase („Wird mit Base abgeglichen …“, „Paket wird
  gebaut …“, „Wird gesendet … 42 %“, „Base importiert …“) und „Abbrechen“. Der Bildschirm bleibt
  an. Im Hintergrund nutzt Trail die Zeit, die iOS gewährt, und pausiert dann. Eine
  unterbrochene Tour (WLAN weg, App im Hintergrund, Base neu gestartet) setzt beim nächsten
  Senden dort fort, wo sie stand. Nach dem Abschalten des WLANs dauert es etwa 10–20 s, bis
  Trail die Unterbrechung meldet.
- **Stand je Tour** (nur mit Kopplung, in der Liste und in der Tour): „nicht gesendet“,
  „gesendet“, „Unvollständig gesendet“ (in der Tour mit der Zahl der Fotos oder Notizen, die
  Base nicht übernommen hat), „Neues seit dem Senden“, „In Base bestätigen“ (Base wartet auf
  „Ja“ oder „Nein“) und „In Base gelöscht“.
- **Fehler** stehen unter dem Knopf, etwa wenn Base nicht erreichbar ist, das Gerät in Base
  entfernt wurde (dann neu koppeln) oder der Zugriff aufs lokale Netzwerk verboten ist (dann in
  den Einstellungen von iOS erlauben).
- Die Pakete im Ausgang landen nicht im iCloud-Backup. Es geht unverschlüsselt durchs Heimnetz,
  siehe [Touren von Trail empfangen](BASE.md#touren-von-trail-empfangen).

Mit einem echten iPhone und Base getestet sind Touren bis etwa 250 MB; größere Pakete (ab
1 GB) sind noch nicht getestet.

**Region per Kabel aufs iPhone bringen:** Das iPhone anschließen und im Finder unter dem Gerät →
Dateien → Outdoor den Regionsordner (mit `manifest.json` und allen dort genannten Dateien)
in den Ordner `Import` ziehen, oder die Dateien direkt hinein. Das geht auch in der App „Dateien“ unter Auf meinem iPhone → Outdoor → Import.
Dann die App beenden (im App-Umschalter wegwischen) und neu starten: Sie prüft die Dateien,
installiert die Region und entfernt den Ordner. Schlägt die Prüfung fehl, meldet die App das, und der Ordner bleibt liegen.

**Routen planen auf dem iPhone:** Unten liegt ein Bereich, der sich in drei Stufen hochziehen
lässt. Ein Tipp auf die Karte ändert die Route nur, wenn der runde Knopf **„Wegpunkte setzen“**
(Stecknadel, rechts über dem Blatt, über dem Knopf der Nachrichten) an ist; an ist er in der
Akzentfarbe gefüllt. Nach jedem Start ist er aus. Ganz hochgezogen und bei offener Suche fehlt er.

- **Aus:** Ein Tipp auf die Route wählt ein Teilstück (eigene Sportart, „In der Mitte teilen“),
  ein Tipp auf einen Track einen Abschnitt, ein Tipp auf einen Menschen mit Live-Standort öffnet
  seine Karte; Tippen daneben hebt die Wahl auf und tut sonst nichts. Ohne Route sagt das Blatt
  „Halte den Finger auf die Karte oder schalte „Wegpunkte setzen“ ein.“
- **An:** Jeder Tipp setzt einen Wegpunkt, auch auf der Route oder einem Track (etwa für den
  Rückweg auf demselben Weg); ohne Route sagt das Blatt „Tippen auf die Karte setzt einen
  Wegpunkt.“ Beim ersten Punkt bietet die App mit bekannter Position „Route hierher“, „Hierher
  führen“ und „Hier starten“ an; „Hier starten“ schließt nur die Karte, und man tippt weiter.
  Wählt man einen Abschnitt in der Liste einer Tour, geht der Knopf aus.
- **Langer Druck** auf eine freie Stelle öffnet „Punkt auf der Karte“ mit „Punkt senden an …“,
  „Hier starten“ und, mit bekannter Position, „Route hierher“ und „Hierher führen“, ob der Knopf
  an oder aus ist.
  Er setzt keinen Wegpunkt. Solange die Suche benutzt wird, gibt es ihn nicht.
- **„Hier starten“** auf der Karte eines Ortes (langer Druck, Suchtreffer, Mensch), mit und ohne
  bekannte Position, beginnt dort eine neue Route und schaltet „Wegpunkte setzen“ ein. Gibt es
  schon eine Route, heißt der Knopf „Neue Route ab hier“ und ersetzt sie ohne Rückfrage, wie
  „Route hierher“. Solange geführt wird, fehlt er.
- Einen Wegpunkt **ziehen** verschiebt ihn, nur wenn „Wegpunkte setzen“ an ist. **Tippen** auf
  einen Wegpunkt öffnet immer ein Menü mit „Etappenende hier“ (nur innere Punkte), „Ab hier
  führen“ (mit berechneter Route) und „Entfernen“.
- Das **Sportart-Menü** und die Regler gelten für das letzte und alle neuen Teilstücke, ist ein
  Teilstück gewählt, für dieses. ↶ nimmt den letzten Punkt weg, ⌫ leert die Planung und beginnt
  eine neue Route.
- **Wegewahl:** Nimmt die Planung eine Sportart neu an (Wechsel der Sportart, neue Route, „Route
  hierher“, „Hier starten“), bekommt das Teilstück die Voreinstellung aus **Einstellungen →
  Wegewahl**, soweit sie von den Standardwerten abweicht. Die Route trägt diese Werte selbst: Eine
  geänderte Voreinstellung ändert keine gespeicherte, geladene oder gerade geplante Route.
- Ein Teilstück, das sich nicht berechnen lässt, ist rot gestrichelt und zählt in der
  Statistik nicht mit. Oben steht der Grund.
- Halb hochgezogen zeigt der Bereich (Seite „Route“) oben die Regler „Relief“ (nur bei
  „Dunkel“) und „Hangneigung“ (nur bei „Winter“), auch ohne Route, mit demselben Wert wie unter
  **Einstellungen → Darstellung**. Darunter die zugeklappte Zeile „Wegewahl“ mit den Reglern für
  Belag, Steigungen, Straßen und Wanderschwierigkeit (mit „angepasst“, wenn ein Wert von der
  Voreinstellung abweicht; bei „Manuell“ fehlt sie), dann Höhenprofil, Statistik und Etappen. Ein
  Finger auf dem Profil setzt eine Marke auf die Karte. Sie bleibt stehen, bis sich die Route
  ändert.
- **„Speichern“** überschreibt die geladene oder zuletzt gespeicherte Route, **„Als neue Route
  speichern“** legt eine neue an. Ganz hochgezogen steht der Reiter „Routen“: Tippen klappt eine
  Route auf („Laden“, „Packliste“, „Umbenennen“, „Löschen“, darunter „Senden an …“),
  Wischen nach links bietet „Umbenennen“ und „Löschen“ wie bisher. Mit Konto zeigt jede Zeile
  das Zeichen ihres [Abgleichs](SERVER.md#abgleich).

**Touren aufzeichnen:** „Aufzeichnen“ in der unteren Stufe des Blatts fragt nach der Sportart und
startet. In der halben Stufe wechselt die Auswahl über den Kacheln die Sportart; jeder Wechsel
beginnt einen Abschnitt. „Pause“ und „Beenden“ stehen unter den Kacheln. Nach „Beenden“ zeigt
„Track speichern?“ ein Feld mit dem Namen, gefüllt mit dem Vorschlag (etwa „2026-12-12 09:14
Wandern“); „Speichern“ übernimmt ihn ohne Leerzeichen am Rand, ein leeres Feld nimmt den
Vorschlag. Gespeichert ist der Track schon vorher; scheitert das Umbenennen, bleibt die Frage
offen und sagt es. „Verwerfen“ fragt noch einmal nach. Bleibt man 5 min innerhalb von 50 m, beginnt ein Rast-Abschnitt, und
das GPS wird gedrosselt („Stark“, „Mäßig“ oder „Aus“; nie während der Führung); „Drosseln bei
Rast“, „Rast nach“ und „Rastumkreis“ stehen unter **Einstellungen → Aufzeichnung**. Im Track
(Reiter „Touren“) stehen die Abschnitte; ist „Wegpunkte setzen“ aus, sind
Grenzen und Rasten auf der Karte eingezeichnet, ein Abschnitt lässt sich dort oder in der Liste
wählen und seine Sportart ändern.

- **Werte einer Tour:** Aktivität, Start, Distanz, „Gesamt / in Bewegung“, „Aufstieg / Abstieg“,
  „Ø / Höchsttempo“ (Ø ist Distanz durch Zeit in Bewegung) und „Höchster Punkt“. Fehlt ein Wert
  eines Paares, steht dort „–“; fehlen beide, fehlt die Zeile.
- **Fotos löschen:** In der offenen Tour steht bei den Fotos „Auswählen“, sobald sie eines hat.
  Dann wählt ein Tipp Fotos an und ab, über alle Abschnitte hinweg, auch solche, deren Datei nicht
  auf dem iPhone ist; unten stehen „Fertig“ und etwa „3 löschen“. Die Rückfrage nennt die Zahl, mit
  Konto „Mit Konto werden sie auf allen Geräten gelöscht.“, und immer „Bilder in deiner Mediathek
  werden nicht gelöscht.“ Ein einzelnes Foto löscht man auch in der großen Ansicht. Scheitert das
  Löschen bei einem Teil, nennt eine Meldung die Zahl der nicht gelöschten.

**Energie:** Trail schätzt, wie viel Energie eine aufgezeichnete Tour gekostet hat, aus den Körperdaten und
dem Zusatzgewicht. Das gilt für Wandern, Skitour, Rad und MTB. Wie die Zahl entsteht, steht in
[docs/ALGORITHMEN.md](ALGORITHMEN.md), Abschnitt 14; was der Server davon sieht, in
[docs/SERVER.md](SERVER.md#körperdaten). Es ist eine Schätzung: Nimm die Zahl als Größenordnung,
nicht als Messwert.

- **Körperdaten:** Geschlecht, Geburtsjahr, Größe, Gewicht und Radgewicht (vorbelegt mit 14 kg),
  nur für die Energie. Geburtsjahr und Größe haben eine reine Zifferntastatur: Die Größe gibt
  man in ganzen cm ein; eine Größe mit Dezimalstelle, die von Base kommt, bleibt und wird so
  gezeigt. Gewicht und Radgewicht haben die Dezimaltastatur, die nur das Trennzeichen der Sprache
  anbietet (auf Deutsch das Komma), mit einer Dezimalstelle. Die Seite ist die Zeile **Einstellungen →
  Körperdaten**. Ohne Konto gilt sie nur auf einem iPhone, das nie angemeldet war; nach dem
  Abmelden zeigt die Seite nur „Niemand ist angemeldet.“, kein Formular und kein „Speichern“, und
  die Zeile in den Einstellungen zeigt keinen Wert; auch mit „Behalten“, dann bleiben die Körperdaten
  auf dem iPhone und stehen nach dem erneuten Anmelden mit demselben Konto wieder da. „Speichern“ übernimmt die Werte; ein Wert
  außerhalb der Grenzen (Geburtsjahr von 1900 bis zum laufenden Jahr, Größe 80–250 cm, Gewicht
  20–300 kg, Radgewicht 0–50 kg) bleibt mit einem Hinweis auf den Bereich stehen. Ist die Eingabe
  keine solche Zahl (etwa zwei Dezimalstellen), steht stattdessen, was einzugeben ist: „Bitte eine
  Zahl in kg eingeben, zum Beispiel 72,5.“ beim Gewicht, „… zum Beispiel 12,5.“ beim Radgewicht,
  „Bitte eine Zahl in cm eingeben, zum Beispiel 172.“ bei der Größe. Was nicht gespeichert ist,
  ist weg, sobald man von der Seite zurückgeht; ein anderer Reiter oder ein heruntergezogenes
  Blatt lassen es stehen. Ein neues Gewicht gilt ab heute: ältere Touren behalten ihre Zahl, wenn
  das bisherige Gewicht an einem früheren Tag eingetragen wurde; Touren von vor dem ersten
  eingetragenen Gewicht rechnen mit diesem. Ein zweites Gewicht am selben Tag ersetzt das erste,
  auch für die Touren, die mit ihm gerechnet haben.
- **Die Zeile in den Einstellungen** zeigt „Noch nicht eingetragen“, solange Geburtsjahr, Größe
  oder Gewicht fehlen, und „Passwort nötig“, solange dem iPhone der Schlüssel fehlt (siehe
  unten), sonst dieselbe Angabe wie die Zeile unter dem Formular.
- **Wo die Daten liegen:** Die Zeile unter dem Formular sagt es. „Nur auf diesem Gerät“ heißt:
  kein Konto, nichts geht an einen Server. „Verschlüsselt auf dem Server · auf diesem Gerät
  lesbar“ heißt: Das Konto gleicht sie mit seinen anderen Geräten ab. Steht dort „Passwort
  nötig, um mit dem Server abzugleichen“, fehlt dem Gerät der Schlüssel: nach der Anmeldung mit
  einem Code und auf jedem iPhone, das schon vor dieser Version angemeldet war, gleich wie. Die
  Werte, die andere Geräte des Kontos (etwa Base) eingetragen haben, kommen erst danach. „Passwort
  eingeben“ öffnet ein Feld für das Passwort des Kontos. Ein falsches Passwort löscht nichts, das
  Feld ist danach leer. Bis dahin gelten die Daten auf dem iPhone für die Touren. Sind die Daten auf dem Server mit einem früheren Passwort verschlüsselt, sagt
  die Zeile das und nennt zwei Wege: ein Gerät öffnen, das sie noch hat, oder sie hier neu
  eintragen. Eine Frage nach dem Passwort gibt es in diesem Fall nicht.
- **Zusatzgewicht beim Speichern:** Nach „Beenden“ steht im Dialog „Track speichern?“ unter
  dem Namen das Feld „Zusatzgewicht“ in kg (Rucksack, Taschen, Einkauf), solange ein Abschnitt
  eine Sportart mit Energie hat. Das Feld ist mit dem Wert gefüllt, den du zuletzt in diesem
  Dialog bei dieser Sportart gespeichert hast; beim ersten Mal ist es leer. Ein später an der
  Tour geändertes Zusatzgewicht ändert diese Vorgabe nicht; ein leeres Feld im Dialog löscht sie.
  Ist die Eingabe keine Zahl, steht „Bitte eine Zahl in kg eingeben, zum Beispiel 3,5.“; ist sie
  eine Zahl außerhalb von 0 bis 100 kg, nennt der Hinweis den Bereich. In beiden Fällen bleibt
  der Dialog offen und die Eingabe stehen. Die Aufzeichnung geht dabei nicht verloren.
- **Packliste beim Speichern:** Ist beim Beenden eine gespeicherte Route geladen, deren
  Packliste Gegenstände hat, steht im Dialog über dem Feld die Zeile „Packliste „Name““ mit dem
  Rucksackgewicht der ganzen Liste (ohne „am Körper“, abgehakt oder nicht) und einem Schalter.
  Fehlen Teilen Gewichte, steht darunter „ohne: …“ wie in der Packliste. Ins Feld „Zusatzgewicht“
  (dann „zusätzlich zur Packliste“) kommt nur, was nicht in der Liste steht; „Zusammen“ rechnet
  beim Tippen mit und wird als Zusatzgewicht der Tour gespeichert. Mit dem Schalter aus zählt nur
  das Feld. Als Vorgabe fürs nächste Mal merkt sich Trail nur das Feld, nie die Summe. Zusammen
  sind höchstens 100 kg möglich, sonst steht „Zusammen höchstens 100 kg.“ und nichts wird
  gespeichert. Später an der Tour steht nur noch die Summe; die Aufteilung wird nicht gespeichert.
- **Zusatzgewicht an der Tour:** In der offenen Tour steht dasselbe Feld unter den Werten.
  Die Zifferntastatur hat keine Eingabetaste: Gespeichert wird mit „Fertig“ neben dem Feld,
  beim Verlassen des Felds und beim Schließen der Tour; die Energie zieht dann nach. Dieselben
  zwei Hinweise wie im Dialog gelten. Es fehlt bei Sportarten ohne Energie.
- **Die Zeile „Energie“** steht in den Werten einer Tour:
  - „ca. 410 kcal · 1.720 kJ“: die Schätzung. Darunter steht „zusätzlich zum Grundumsatz“ und
    „gesamt ca. 540 kcal“; ein Zusatz „ohne Abschnitte ohne Angabe“ heißt, dass für einen
    Teil der Abschnitte keine Zahl vorliegt. kcal sind auf 10 gerundet (ab 1000 auf 50), kJ auf
    10 (ab 5000 auf 100). Die große Zahl ist **netto**: der Verbrauch über dem, was der Körper
    in dieser Zeit ohnehin braucht. „Gesamt“ rechnet den Grundumsatz dazu.
  - „unter 10 kcal“ bei sehr kleinen Werten, nie „ca. 0 kcal“.
  - „Körperdaten fehlen“: ein Knopf, der die Seite „Körperdaten“ öffnet.
  - „wird berechnet“, solange die Tour noch nachgerechnet wird; die Zeile zieht nach, auch bei
    geöffneter Tour.
  - „nicht berechenbar“, wenn sich die Zahl aus der Tour nicht rechnen lässt (etwa eine Radtour
    ohne Zeiten).
  - Keine Zeile haben Sportarten ohne Energie (etwa Longboard und Flüge) und übernommene Touren,
    die nicht in der eigenen Statistik zählen.
  Im Block „Abschnitte“ der Tour (er steht dort, wenn die Tour mehr als einen Abschnitt oder
  Fotos und Notizen hat oder „Wegpunkte setzen“ aus ist) zeigt ein Abschnitt seinen eigenen Wert
  in einer Zeile unter seinen Zahlen, wenn er einen hat; Pausen und Abschnitte ohne Wert zeigen
  keinen. Jeder Wert ist für sich
  gerundet, die Summe passt deshalb nur ungefähr zur Zahl der Tour.
- **Abmelden:** Die Frage „Sollen deine Touren auf diesem iPhone bleiben?“ nennt, was noch nicht
  am Server liegt, darunter „Die Körperdaten auf diesem iPhone liegen nicht sicher lesbar am
  Server und gehen dabei verloren.“ Mit „Behalten“ geht nichts verloren; nur „Vom iPhone
  löschen“ verliert es und fragt noch einmal nach.
- **In der Statistik:** Die fünfte Kachel „Energie“ zeigt die Summe der Energie der Touren im
  Zeitraum, mit „ca.“ und auf 10 kcal, ab 1.000 kcal auf 50 gerundet wie die Zeile „Energie“ einer Tour, oder „unter
  10 kcal“. Sie ist netto, darunter steht „zusätzlich zum Grundumsatz“. Ohne vollständige
  Körperdaten steht dort „–“ und „Körperdaten fehlen“. „ohne 1 Tour“ bzw. „ohne N Touren“ heißt:
  so viele Touren des Zeitraums haben für mindestens einen Abschnitt keine Energie (Longboard,
  eine Tour ohne Zeiten); ihre übrigen Abschnitte zählen mit. Die Messgröße „Energie“ unter
  „Aktivität“ zeigt die Balken nach Energie und ordnet die Sportarten danach; jede Sportart mit
  einem Wert hat „· ca. … kcal“ am Ende ihrer Zeile. Übernommene Touren zählen nur, wenn sie
  mitzählen, dann mit den eigenen Körperdaten. Energie zählt nicht in Rekorden und Meilensteinen.
  Nach einem Kontowechsel steht die Messgröße wieder auf „Zeit“.
- **Was nicht mitgeht:** Die Energiezahl wird nirgends gespeichert und geht in keinen Export; mit
  GPX-Datei, Tourpaket (Base) und Nachrichten geht auch das Zusatzgewicht nicht mit. Es geht nur mit
  dem Abgleich auf die anderen Geräte des Kontos.

Bekannte Grenzen: Trail für Android zeigt die Energie nicht, auch nicht in der Statistik. Die
Grenze beim Zusatzgewicht (eine App ohne das Feld lässt es fallen, wenn sie eine Tour
ändert) steht in [SERVER.md](SERVER.md#körperdaten).
