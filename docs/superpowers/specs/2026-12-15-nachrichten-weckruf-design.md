# Nachrichten, Meilenstein 5: Weckruf über Apple

Stand: 2026-12-15 · ergänzt `2026-12-11-nachrichten-teilen-design.md`, Abschnitt „Weckruf über Apple“.
Wo beide abweichen, gilt dieses Dokument.

## Worum es geht

Nachrichten kommen heute nur an, solange Trail offen ist. Der Nutzer will davon erfahren, auch wenn
Trail zu und das iPhone gesperrt ist, ohne dass private Inhalte den eigenen Server verlassen. Privat
zu bleiben ist einer der Gründe für das ganze Projekt. Deshalb geht über Apple nur ein Weckruf ohne
Inhalt; den Text holt das iPhone selbst durchs VPN.

## Ziele

- Eine neue Nachricht erscheint als Mitteilung mit Namen und Text, auch bei weggewischter App.
- Ist der Server nicht erreichbar, erscheint „Neue Nachricht“.
- Antippen führt in das Gespräch.
- Ohne eingerichteten Apple-Schlüssel läuft der Server genau wie heute.

## Nicht Teil

- Die Nachricht im Hintergrund in Trails Datenbank laden (Weg 2 unten).
- Zahl am App-Symbol, Bilder in der Mitteilung, direkt aus der Mitteilung antworten.
- Stummschalten einzelner Gespräche, Ruhezeiten (dafür gibt es „Fokus“ in iOS).
- Weckruf für Base oder Sky. Android.

## Was auf keinen Fall passieren darf

- Text, Name, Konto, Gespräch oder Ort gehen zu Apple.
- Jemand bekommt die Vorschau einer Nachricht, die nicht in seinem Konto liegt.
- Ein Fehler bei Apple oder beim Senden dorthin verzögert oder verhindert das Zustellen der
  Nachricht selbst.
- Der Apple-Schlüssel, der Vorschau-Schlüssel oder ein Geräte-Kennzeichen steht im Log, im Repo oder
  in einer Fehlermeldung.
- Nach dem Abmelden erscheinen auf dem iPhone noch Mitteilungen des alten Kontos.

## Was der Versuch gezeigt hat (2026-12-15, echtes iPhone, Branch `spike/apple-weckruf`)

- Im Mobilfunk erreicht eine Mitteilungs-Erweiterung den Server durchs VPN: gesperrt nach 0,2 s, mit
  weggewischter App nach 0,1 s, nach einer Stunde gesperrt nach 0,1 s. Der Tunnel stand jedes Mal
  schon („Bei Bedarf“).
- Einmal kam die erste Anfrage nicht durch (Zeitüberschreitung nach 5 s), die zweite sofort.
  Die Erweiterung muss also früh neu fragen.
- Ein gemeinsamer Schlüsselbund von App und Erweiterung ist bei gesperrtem iPhone lesbar, nicht aber
  zwischen einem Neustart und dem ersten Entsperren.
- Apples Dienst nimmt Mitteilungen mit dem Schlüssel des Nutzers an (Testumgebung, HTTP/2).

## Wege

1. **Nur die Vorschau holen (vom Nutzer gewählt).** Die Erweiterung fragt den Server nach Name und
   Text dieser einen Nachricht, mit einem eigenen Schlüssel, der sonst nichts darf. Trails Datenbank
   bleibt, wo sie ist. Nachteil: Im Gespräch steht die Nachricht erst, wenn Trail geöffnet ist und
   den Server erreicht.
2. **Die Erweiterung gleicht ab.** Die Nachricht stünde beim Öffnen schon da. Dafür müsste die
   Datenbank an einen gemeinsamen Ort umziehen, zwei Programme schrieben hinein, und iOS gibt der
   Erweiterung wenig Speicher. Zu viel Risiko für die Touren; später nachrüstbar.
3. **Trail unsichtbar im Hintergrund wecken.** Verworfen: iOS bremst solche Weckrufe und stellt sie
   bei weggewischter App nicht zu.

## Ablauf

```
Anna sendet ─▶ Server legt die Nachricht in dein Konto (wie heute)
                  └─▶ Apple: „Neue Nachricht“ + Zufallszahl ─▶ dein iPhone
Erweiterung in Trail ─▶ VPN ─▶ Server: „Was steht unter dieser Zahl?“ ─▶ Anna, „Bin am Parkplatz“
```

## Server

**Einrichten.** Ein eigener Abschnitt in `server.toml`:

```toml
[apple]
key_file = "/etc/zerogrid/AuthKey_XXXXXXXXXX.p8"
key_id = "XXXXXXXXXX"
team_id = "XXXXXXXXXX"
topic = "de.zeibig.zerogrid.trail"
```

Fehlt der Abschnitt, gibt es keinen Weckruf. Ist er unvollständig oder der Schlüssel nicht lesbar,
startet der Server nicht und nennt den Grund ohne den Schlüssel. Ist er da, meldet
`GET /api/v1/status` zusätzlich `"wake": true`. Die Datei darf nur der Dienst lesen; sie liegt nicht
in `data` und damit nicht in der täglichen Sicherung.

**Geräte.** Trail meldet mit seinem Kontozugang sein Geräte-Kennzeichen, die Umgebung bei Apple
(Test oder Produktion), seine App-Kennung und einen Vorschau-Schlüssel, den Trail selbst auswürfelt (32 Byte). Der Server
speichert davon nur den Hash, wie bei den Geräteschlüsseln. Je Gerät gibt es höchstens eine Meldung, eine neue
ersetzt sie. Meldet ein anderes Gerät dasselbe Kennzeichen, verliert das frühere seines. Trail kann
die Meldung zurücknehmen; wird das Gerät abgemeldet oder entfernt, geht sie mit. Nur Geräte mit
`app = trail` dürfen sich melden. Passt die App-Kennung nicht zu `topic`, lehnt der Server die
Meldung mit einem eigenen Grund ab.

**Wann geweckt wird.** Wenn eine Nachricht neu in das Konto eines **anderen** Mitglieds gelegt wurde,
also auch beim Beginn und vorzeitigen Ende eines Live-Standorts. Nicht bei wiederholter Sendung,
Lesestand, Löschung, nachkommenden Dateien oder Tourfotos und nicht auf den eigenen anderen Geräten.
Gesperrte Konten werden nicht geweckt. Geweckt wird nach dem Speichern und nebenher; der Absender
wartet nie auf Apple.

**Was zu Apple geht.** Fester Titel „ZeroGrid“, fester Text „Neue Nachricht“, der Hinweis für die
Erweiterung (`mutable-content`), der Standardton und eine Zufallszahl (16 Byte). Sie ist nicht die
Kennung der Nachricht und nicht aus ihr berechnet. Kein Sammel-Kennzeichen je Gespräch, denn daran
sähe Apple, was zusammengehört. Priorität hoch, Haltbarkeit bei Apple 7 Tage.

**Vorschau.** Der Server merkt sich 7 Tage, welche Zufallszahl zu welcher Nachricht in welchem Konto
gehört. Mit Vorschau-Schlüssel und Zufallszahl bekommt die Erweiterung: Kennung und Anzeigename des
Absenders, Kennung des Gesprächs, den Text (höchstens 500 Zeichen) und die Art des Anhangs. Keine
Koordinaten, keine Namen von Touren oder Orten. Falscher Schlüssel, fremde oder abgelaufene Zahl, gelöschte
Nachricht und gesperrtes Konto geben alle dieselbe Antwort „nicht gefunden“. Der Vorschau-Schlüssel
öffnet keine andere Adresse des Servers. Er steht nie in der Adresszeile, denn die schreibt der
Server ins Log.

**Wenn Apple nicht annimmt.** Kennzeichen ungültig oder abgemeldet: die Meldung des Geräts löschen.
Überlastet oder nicht erreichbar: wenige Wiederholungen mit wachsendem Abstand über etwa 5 Minuten, dann
aufgeben. Falscher Schlüssel: ins Log, höchstens einmal je Stunde. Wartende Weckrufe müssen einen
Neustart des Servers nicht überleben; die Nachricht selbst liegt ja sicher im Konto.

Das Schema des Servers steigt auf 5.

## Trail

**Einschalten.** Beim ersten Öffnen von „Nachrichten“ mit angemeldetem Konto und einem Server, der
`wake` meldet, fragt Trail nach der Erlaubnis für Mitteilungen. Ist sie wegen der Navigation schon
erteilt, meldet sich Trail ohne Frage. Danach frischt Trail die Meldung bei jedem Start auf, wenn es angemeldet ist.

**Schalter.** Auf der Seite „Konto“, unter „Bilder in voller Auflösung senden“: „Mitteilungen bei
neuen Nachrichten“, je Gerät, voreingestellt an. Darunter ein Satz: „Apple erfährt nur, dass und wann eine Nachricht kam.“ Aus
nimmt die Meldung am Server zurück. Hat iOS die Erlaubnis nicht, steht dort stattdessen „In den
iPhone-Einstellungen ausgeschaltet“ mit einem Knopf dorthin. Kennt der Server keinen Weckruf
oder passt die App-Kennung nicht, fehlt die Zeile, und Trail fragt nicht nach der Erlaubnis.

**Mitteilung.**

```
┌──────────────────────────────┐      ┌──────────────────────────────┐
│ Anna                         │      │ ZeroGrid                     │
│ Bin am Parkplatz             │      │ Neue Nachricht               │
└──────────────────────────────┘      └──────────────────────────────┘
      Server erreicht                       nicht erreicht
```

Ohne Text steht die Art des Anhangs da, mit denselben Wörtern wie in der Liste der Gespräche
(„Bild“, „Tour“, …). Mitteilungen eines Gesprächs stapelt iOS zusammen. Ob der Text bei gesperrtem
Bildschirm sichtbar ist, regelt die iOS-Einstellung „Vorschauen zeigen“.

**Erweiterung.** Sie fragt den Server mit höchstens 3 s je Versuch und insgesamt höchstens 15 s; so
lange hält iOS die Mitteilung zurück. Antwortet der Server mit „nicht gefunden“, fragt sie nicht
weiter. Serveradresse und Vorschau-Schlüssel liest sie aus dem gemeinsamen Schlüsselbund, lesbar nach
dem ersten Entsperren, nur auf diesem Gerät. Sie benutzt den Rust-Kern nicht und kennt weder
Kontoschlüssel noch Datenbank.

**Antippen** öffnet das Gespräch, bei „Neue Nachricht“ die Liste. Das gilt auch, wenn Trail dabei
erst startet. Das Abholen beginnt sofort; bis dahin zeigt das Gespräch den bisherigen Stand.
Ist in Trail gerade eine andere Seite offen, geht nie eine Eingabe verloren: Seiten, die nur etwas
zeigen, schließen sich; bei Seiten mit Eingaben, Kamera oder laufender Sprachnotiz öffnet sich das
Gespräch, sobald man sie schließt. Aus einem anderen Gespräch wird gewechselt, sein Entwurf bleibt;
liegen dort Bilder zum Senden bereit, wartet auch das.

**Trail vorn.** Keine Mitteilung, wenn das Gespräch gerade offen ist oder der Hinweis in der App zu
sehen sein kann (Karte und Blatt). Verdeckt eine andere Seite den Hinweis (Statistik, Packliste,
Kamera, ein anderes Gespräch, …), zeigt iOS die Mitteilung als Banner, ohne Ton.

**Aufräumen.** Ist ein Gespräch gelesen (auch in Base, sobald Trail das beim Abgleich erfährt),
verschwinden seine Mitteilungen. „Neue Nachricht“-Mitteilungen verschwinden, sobald Trail vorn ist.

**Abmelden, Kontowechsel, entzogener Zugang.** Trail löscht den Eintrag im Schlüsselbund und seine
Nachrichten-Mitteilungen und meldet sich bei Apple ab, auch ohne Netz. Dann kommt auch
dann nichts mehr an, wenn der Server vom Abmelden noch nichts weiß. Der Schlüsselbund überlebt das Löschen einer
App; ein Start ohne Konto räumt ihn deshalb auf.

**Umgebung.** Aus Xcode installiert gilt Apples Testumgebung, aus TestFlight die Produktion. Trail
erkennt das selbst und meldet es mit.

## Was man wissen muss

- Ein Freund mit eigenem Entwicklerkonto, der Trail selbst baut, bekommt keinen Weckruf: Sein Trail
  hat eine andere Kennung, und der Schlüssel gilt nur für die eigene. Er bräuchte Trail über
  TestFlight vom Nutzer. Alles andere geht. Das setzt ein bezahltes Entwicklerkonto voraus: Mit einem
  kostenlosen lässt sich eine App mit Weckruf nach heutigem Wissen nicht signieren; er müsste die
  Berechtigung in `project.yml` herausnehmen. Eine eigene Bauvariante dafür gibt es nicht.
- Geprüft wird nur Apples Testumgebung, denn Trail kommt aus Xcode aufs iPhone. Die Produktion ist
  eingebaut, gilt aber bis zum ersten TestFlight-Build als ungeprüft. Es gibt einen Schlüssel für
  beide; dass er für beide und für Trails Kennung gilt, prüft das Ausrollen des Servers.
- War das iPhone lange aus, stellt Apple womöglich nur die letzte Mitteilung zu. Beim Öffnen sind alle
  Nachrichten da.
- Ein älteres Trail am neuen Server und ein neues Trail am alten Server laufen wie bisher.

## Prüfen

- **Server,** mit einem nachgebauten Apple-Dienst: wer geweckt wird und wer nicht (alle Fälle oben), genau der
  Inhalt, der hinausgeht, wiederholte Sendung, Apple langsam oder weg (Zustellen bleibt gleich
  schnell), Kennzeichen ungültig, Vorschau mit fremdem Schlüssel, fremder und abgelaufener Zahl,
  entferntes Gerät, gesperrtes Konto, unvollständige Einrichtung.
- **Trail:** Texte der Mitteilung, Anmelden und Zurücknehmen der Meldung, Antippen warm und kalt,
  Aufräumen.
- **Von Hand,** gegen den echten Server: iPhone mit dem eigenen Konto, Simulator mit dem Testkonto.
  Im Mobilfunk gesperrt; im Heim-WLAN; Tunnel aus („Neue Nachricht“); Antippen bei geschlossener
  App; Trail vorn; Abmelden; Anhang; Live-Standort.

## Ausrollen

Erst der Server (Sicherung von `data`, Schlüssel ablegen, `server.toml` ergänzen), dann Trail vom
Mac. Ein Branch, ein PR, gemerged erst nach dem Gerätetest.

## Dem Bauenden überlassen

- Adressen, Tabellen und Namen am Server; die Bibliothek für HTTP/2 und die Signatur. Grenzen: Der
  Server bleibt statisch gebaut (musl) und braucht kein OpenSSL auf dem Zielrechner.
- Zahl und Abstand der Wiederholungen; wie oft abgelaufene Zufallszahlen aufgeräumt werden.
- Wie Trail die Umgebung erkennt und ein Antippen bis zum fertigen Start aufhebt.

## Festlegungen von Claude zum Gegenlesen

1. Der Name steht als Überschrift über dem Text, nicht „Anna: …“ in einer Zeile.
2. Nach der Erlaubnis gefragt wird beim ersten Öffnen von „Nachrichten“.
3. Ein Schalter auf der Seite „Konto“, bei dem für die Bilder, voreingestellt an.
4. Keine Zahl am App-Symbol.
5. Auch Beginn und vorzeitiges Ende eines Live-Standorts wecken.
6. Liegt Trail vorn, kommt nur dann ein Banner (ohne Ton), wenn eine andere Seite den Hinweis
   verdeckt. Antippen verwirft nie eine Eingabe.
7. Höchstens 15 s wartet die Mitteilung auf den Text.
8. Weckrufe gelten 7 Tage.

## Beim Bauen ergänzt

Stand 2026-12-16, nach dem Bau unter Linux (Branch `feature/messages-wakeup`). Wo dieser Abschnitt vom
übrigen Entwurf abweicht, gilt er.

**Server**

- `GET /api/v1/status` meldet neben `"wake": true` auch `"wake_topic"`, die App-Kennung aus `topic`.
  Trail fragt nur nach der Erlaubnis und zeigt den Schalter nur, wenn sie zu seiner eigenen passt; ein
  fremd gebautes Trail fragt also gar nicht erst. Ohne `[apple]` ist `wake_topic` `null`.
- `[apple]` wirkt nur zusammen mit `data`; ohne `data` meldet der Status `"wake": false`. Die Adressen
  von Apple stehen im Programm und lassen sich nicht in `server.toml` setzen.
- Der Schlüssel wird beim Start geladen, bevor die erste Verbindung angenommen wird. Ist er nicht
  lesbar oder kein P-256-Schlüssel, endet das Programm mit dem Pfad im Fehler, nie mit dem Inhalt.
  Die Zeile `listening on …` steht dabei noch davor. Die Befehle `user …` lesen den Schlüssel nicht
  und gehen trotzdem; ein unvollständiger Abschnitt (`missing entry "apple.key_id"`) hält aber auch
  sie an, weil die ganze Datei geprüft wird. Ein älteres Programm startet nicht mit einer
  `server.toml`, in der `[apple]` steht.
- `PUT /api/v1/push`: ohne `[apple]` `404 not_found`; ein Gerät, das kein Trail ist, `403 forbidden`;
  eine andere App-Kennung `409 wrong_topic` (im Kern `SyncError::WrongTopic`, in Swift der Code
  `wrong_topic`; Trail blendet dann die Zeile aus); ein Kennzeichen, das nicht 32 bis 200
  Hex-Zeichen hat, oder ein Vorschau-Schlüssel, der nicht 64 Hex-Zeichen hat, `400 bad_request`.
  Groß- und Kleinschreibung der Hex-Zeichen gelten gleich; gespeichert wird klein. Hat ein anderes
  Gerät schon denselben Vorschau-Schlüssel, ebenfalls `400 bad_request` (bei 32 zufälligen Byte nicht
  zu erwarten), und es bleibt alles, wie es war. Meldet sich dasselbe Telefon unter einer neuen
  Gerätekennung mit demselben Kennzeichen und Schlüssel, gilt das nicht: Die alte Meldung gibt mit dem
  Kennzeichen auch den Schlüssel frei. `DELETE /api/v1/push` antwortet immer `204`, auch ohne Meldung und ohne `[apple]`.
- Die Vorschau nennt die Art des Anhangs als `image`, `point`, `route`, `tour`, `live`, `live_end`
  (vorzeitiges Ende eines Live-Standorts) oder `unknown`. Der Text wird nach 500 Unicode-Zeichen
  abgeschnitten. Jede Ablehnung ist byte-gleich `404 {"error":"not_found"}`.
- Wecken: eine Warteschlange von 1000 Nachrichten (darüber entfallen weitere, mit einer Zeile auf
  stderr), höchstens 8 Anfragen an Apple zugleich, jede mit 20 Sekunden Zeit samt Verbindungsaufbau.
  Wiederholt wird nach 5 s, 30 s und 4 min, also höchstens 4 Anfragen. Vor jedem Versuch prüft der
  Server, ob das Gerät noch mit diesem Kennzeichen angemeldet und sein Konto nicht gesperrt ist. Ein
  ungültiges Kennzeichen (410, `BadDeviceToken`, `DeviceTokenNotForTopic`) wird nur vergessen, wenn
  das Gerät inzwischen kein neues gemeldet hat; das steht jedes Mal mit Status und Grund im
  Protokoll. Wiederholbare Fehler (429, 5xx, keine Verbindung, Zeitüberschreitung, eine abgebrochene
  Antwort) stehen nach dem letzten Versuch im Protokoll, höchstens einmal je Stunde: Status und Grund
  von Apple oder nur `no connection` bzw. `timeout`, nie der Fehler der Anfrage, denn dessen Adresse
  enthält das Kennzeichen. Eine Ablehnung durch Apple steht ebenso höchstens einmal je Stunde darin,
  mit einer eigenen Uhr, damit eine aufgegebene Zeile sie nicht verdeckt. Diese Zeilen gehen nach
  stderr; kein Kennzeichen steht darin.
- Zufallszahlen älter als 7 Tage räumt der Server stündlich weg. Eine Zufallszahl bleibt, auch wenn
  das Gerät seine Meldung zurücknimmt: Ein neues Gerät desselben Kontos könnte die Vorschau noch
  holen; die Nachricht liegt ja in diesem Konto.
- Zu Apple geht ausdrücklich kein `content-type`; die Haltbarkeit `apns-expiration` ist die Zeit des
  Sendens plus 7 Tage.

**Trail**

- Der Schalter fragt iOS, wenn es noch nie gefragt wurde und er eingeschaltet wird (etwa aus und
  wieder an, bevor „Nachrichten“ je offen war). Der Start fragt nie.
- Eine Mitteilung ohne Text zeigt die Wörter der Liste samt Zeichen: „📷 Bild“, „📍 Kartenpunkt“,
  „Route“, „Tour“, „📍 Live-Standort“, „Live-Standort beendet“, sonst „Anhang“. Ein leerer Name wird
  „Unbekannt“; ohne Name und Text bleibt „Neue Nachricht“. Text aus Leerzeichen gilt als leer.
- Die Erweiterung gibt jedem Versuch höchstens 3 s, kürzer, wenn von den 15 s weniger übrig ist,
  und wartet 0,5 s zwischen zwei Versuchen. Eine Antwort, die sie nicht lesen kann, gilt als Fehler
  (neuer Versuch), `404` beendet sofort. Sie schreibt nichts ins Protokoll.
- Den Schlüsselbund liest sie über den Dienst `de.zeibig.zerogrid.trail.wake`, Eintrag `access`,
  lesbar nach dem ersten Entsperren, nur auf diesem Gerät.
- Ein Start ohne Konto räumt nicht nur den Schlüsselbund auf, sondern schweigt ganz wie beim
  Abmelden: Abmelden bei Apple, Nachrichten-Mitteilungen weg.
- Ein Antippen wartet, bis Trail bereit ist (0,5 s nach dem Erscheinen des Blatts); kommen mehrere,
  gilt das letzte. Ein Kontowechsel verwirft ein wartendes Antippen.
- **Rückfragen und Dialoge zählen als Eingabe:** Solange einer offen ist, wartet ein Antippen; Trail
  sieht alle 0,3 s nach, ob er weg ist. Nichts schließt sich darunter.
- **Ausrüstung und Module schließen sich von selbst** wie Packliste und Statistik (sie zeigen nur eine
  Liste); ihre Formulare zum Bearbeiten und Hinzufügen halten das Gespräch zurück. Ebenso schließen
  sich „Routen von Base“, ein Foto groß, ein Bild einer Nachricht groß und die Kartenseite einer
  Nachricht. Kamera, Fotoauswahl, „Senden an …“, „Live-Standort senden“, Notiz, Teilen und das Scannen
  halten zurück. Die Seiten der Nachrichten selbst verdecken den Hinweis, halten aber nichts zurück
  und werden nicht geschlossen.
- Hat die Kamera in einem Gespräch gerade ein Bild aufgenommen, hält auch der Übergang zur Seite
  „Bilder“ das Antippen zurück, bis diese Seite wieder zu ist; das Bild geht nicht verloren.
- **Aufräumen nur, solange Trail vorn ist:** nach jedem Abgleich, beim Wechsel nach vorn und beim
  Öffnen eines Gesprächs (das dann als gelesen zählt). Eine Mitteilung eines Gesprächs geht erst, wenn
  dort nichts mehr ungelesen ist und sie älter ist als das Ende des letzten gelungenen Abgleichs;
  dadurch kann sie einige Sekunden zu früh gehen. Mitteilungen ohne Gespräch („Neue Nachricht“)
  gehen bei jedem Aufräumen. Mitteilungen der Führung bleiben unberührt, beim Aufräumen wie beim
  Abmelden.
- Vorn zeigt Trail ein Banner (ohne Ton) auch über der Liste der Gespräche und über der Kamera eines
  Gesprächs; dann gilt das Gespräch als nicht zu sehen.
- Ein entzogener Zugang (`signed_out`) bringt Trail einmal zum Schweigen, nicht bei jedem Abgleich
  neu. Ein gesperrtes Konto zählt nicht dazu: Die Meldung bleibt, der Server weckt nur nicht.
- Konnte Trail sich beim Server nicht melden, versucht es das bei jeder Rückkehr nach vorn. Bis der
  Server beim Start einmal geantwortet hat, fehlt der Schalter.
- Die Umgebung liest Trail aus `embedded.mobileprovision` (`aps-environment`); im Simulator immer die
  Testumgebung. Die Erweiterung ist ein eigenes Ziel `ZeroGridTrailWake` mit der Kennung
  `de.zeibig.zerogrid.trail.wake`; App und Erweiterung teilen den Schlüsselbund
  `de.zeibig.zerogrid.trail.shared`. Ihre `Info.plist` und `.entitlements` sind eingecheckt und
  kommen aus `project.yml`.
