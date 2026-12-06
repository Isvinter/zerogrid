# Entwurf: Benutzerkonten und Abgleich von Touren, Routen und Flügen über den Server

Stand: 2026-12-04 · Status: freigegeben (Nutzer, 2026-12-04)

Baut auf dem Server für Kartenpakete auf
(`2026-12-03-server-kartenbibliothek-design.md`), auf dem Senden an Base
(`2026-11-30-touren-trail-nach-base-design.md`, `2026-12-01-fluege-sky-nach-base-design.md`)
und auf dem Datenmodell aus `PLAN.md` Abschnitt 5 und 8.2.

„(Nutzer)“ kennzeichnet Wünsche und Entscheidungen des Nutzers. Alles ohne Kennzeichnung
ist ein Vorschlag von Claude; Stellen, an denen Claude von etwas im Gespräch Gesagtem
abweicht, sind als „Festlegung (Claude)“ markiert und stehen am Ende noch einmal in einer
Liste.

## Absicht

Jeder Nutzer soll seine eigenen Touren auf dem Server und in Base haben (Nutzer). Zuerst
sind das der Nutzer und seine Frau, später ein paar Freunde. Die Frau des Nutzers benutzt
dieselbe Base auf dem Linux-Rechner mit derselben Linux-Anmeldung; Base wird nicht auf
Windows portiert (Nutzer).

Der Server muss wissen, wem eine Tour gehört, sobald eine zweite Person ihn benutzt. Darum
werden Konten und Abgleich zusammen entworfen und in zwei Schritten gebaut: erst eine
schlanke Kontoschicht, dann der Abgleich darauf (Nutzer).

Das Projekt begann als Versuch und kann weiter wachsen. Der Entwurf ist deshalb kein
Wegwerf-Stand für zwei Personen, aber auch kein öffentlicher Dienst.

### Wohin es später gehen soll (nicht Teil dieses Vorhabens)

Zwischen verschiedenen Nutzern soll am Ende gehen (Nutzer):

- Touren und Tracks teilen,
- den eigenen Standort oder einen Punkt (aus der Suche oder von der Karte) an andere
  Nutzer schicken,
- Live-Standort, wenn es wenig Aufwand ist.

Mehr Nutzer und ein Trail, das ohne Base nur mit dem Server arbeitet, sind zurückgestellt.
Es darf aber nichts gebaut werden, was das erschwert oder verhindert (Nutzer).

## Ziele

- Der Server kennt Nutzer und ihre Geräte. Konten legt der Betreiber an, es gibt keine
  freie Registrierung.
- Base, Trail und Sky melden sich mit einem Konto an. Jedes Gerät hat einen eigenen Zugang,
  der sich einzeln sperren lässt.
- Base hat bei gleicher Linux-Anmeldung mehrere Nutzer. Der Wechsel fragt das Passwort ab,
  und jeder sieht nur seine eigenen Touren, Flüge und Routen (Nutzer).
- **Überall derselbe Stand** (Nutzer, Weg B): Alle Geräte eines Nutzers zeigen dieselben
  Touren mit denselben Namen, Notizen, Fotos und Löschungen. Ein neues Handy füllt sich
  nach der Anmeldung von selbst. Haben zwei Geräte dasselbe geändert, gilt die spätere
  Änderung (Nutzer).
- Der Abgleich läuft von selbst, solange die App offen ist (Nutzer). Fotos und
  Sprachnotizen gehen in der Voreinstellung nur im WLAN hoch; das lässt sich in Trail und
  Sky auf „auch über Mobilfunk“ umstellen, weil der Nutzer das auf Reisen oft braucht
  (Nutzer).
- Der Server ist die Mitte: Handy und Base gleichen beide mit ihm ab. Base muss nicht
  laufen, damit eine Tour vom Handy sicher abgelegt ist.
- Abgeglichen werden Touren mit Fotos und Notizen, geplante Routen und Flüge.

## Nicht-Ziele

- Teilen zwischen Nutzern, Standort oder Punkt senden, Live-Standort. Das werden eigene
  Vorhaben.
- Server im Internet, TLS im Serverprogramm. Der Server bleibt im privaten VPN; auch das
  Handy der Frau des Nutzers kommt ins VPN.
- Abgleich im Hintergrund, während das iPhone die App angehalten hat.
- Abgleich einer laufenden oder pausierten Aufzeichnung. Eine Tour geht erst hoch, wenn sie
  beendet ist.
- Selbst registrieren, E-Mail, Passwort per Mail zurücksetzen, Weboberfläche des Servers.
- Platzgrenzen je Nutzer.
- Einstellungen der Apps abgleichen (Kartenstil, Trackfarbe, Statistik-Parameter).
- Kartenpakete an Konten binden. Die Bibliothek bleibt wie sie ist: Lesen ohne Anmeldung,
  Veröffentlichen mit dem Upload-Schlüssel aus Base.
- Base auf Windows, Trail für Android.
- Verkleinerte Vorschaubilder auf dem Server.
- Automatische Sicherung der Serverdaten. Die README sagt, welcher Ordner zu sichern ist.

## Was nicht passieren darf

- Ein Nutzer sieht, ändert oder löscht etwas eines anderen Nutzers, am Server oder in Base.
- Eine Tour, ein Foto oder eine Notiz geht durch den Abgleich verloren. Insbesondere darf
  ein Gerät mit altem Stand nichts Neueres überschreiben, und eine Datei darf lokal erst
  als „am Server“ gelten, wenn der Server sie vollständig und geprüft hat.
- Eine Tour erscheint doppelt, weil sie auf zwei Wegen ankam (direkt an Base und über den
  Server).
- Zwei Geräte schicken sich dieselbe Tour endlos hin und her, weil jedes beim Empfang etwas
  neu berechnet und das als Änderung meldet.
- Base, Trail oder Sky funktionieren ohne Konto und ohne Server nicht mehr wie heute.
  Aufzeichnen, Planen, Karten, Export und Import als Datei, das direkte Senden an Base und
  die Heimnetz-Freigabe bleiben ohne Anmeldung benutzbar.
- Das Passwort oder der Gerätezugang geht an eine andere Adresse als die des Servers, steht
  in einem Protokoll oder in einer Fehlermeldung.
- Der Server mit Konten steht offen im Internet, solange er nicht verschlüsselt. Die README
  sagt das deutlich, und der Server warnt beim Start, wenn `listen` keine private Adresse
  ist.
- Das Laden von Karten hängt, weil gerade abgeglichen wird, oder umgekehrt.
- Ältere Versionen von Trail und Sky können vom Server keine Karten mehr laden.

## Was wir wissen

- **Server** (`apps/server`): Axum auf Tokio, statisch für musl gebaut, ohne Datenbank.
  Lesen ist offen, Schreiben braucht den einen `upload_key`. Der Upload ist fortsetzbar
  (`offset`) und wird beim Abschluss per SHA-256 geprüft.
- **Datenbank der Apps** (`core-storage`, von Base und Trail benutzt, Schema 8): `tracks`,
  `track_media` und `routes` haben `updated_at`, `deleted_at`, `rev` und `synced_rev`.
  `rev` steigt bei jeder Änderung; `synced_rev` wird bisher nur bei Routen benutzt, die
  Trail von Base übernimmt. `track_segments` und `track_points` haben keine eigenen
  Abgleich-Spalten: Ein Track wird als Ganzes übertragen. `flights` hat `edited_at`, aber
  kein `rev`.
- **Base** hat heute keinen Besitzer an irgendeinem Eintrag und keine Anmeldung.
- **Senden an Base** (`core-transfer`): Kopplung per QR-Code, signierte Anfragen, ganzes
  Tourpaket oder IGC-Datei in Stücken. Base übernimmt nur Neues und stellt Rückfragen
  (geänderter Track, gelöschte Tour). Namen, Texte und Löschungen gehen nicht mit.
- **Trail** nutzt den Rust-Kern (`core-app` über `core-ffi`) mit `core-storage`.
- **Sky** nutzt `core-storage` nicht. Flüge sind IGC-Dateien in einem Ordner; Kopplung und
  Sendestatus liegen in eigenen Dateien. Das Flugbuch (Pilot, Schirm, Startplatz …) gibt es
  nur in Base.
- **Adressen:** Trail und Sky haben seit dem Server-Vorhaben zwei getrennte Adressen, eine
  für Base und eine für den Server. Routen, Koppeln und Senden fragen nie den Server.

## Betrachtete Wege

| Weg | Abwägung |
|---|---|
| **A: Abgleich je Eintrag mit Server-Zähler** (gewählt) | Der Server führt eine kleine Datenbank mit Nutzern, Geräten und allen Einträgen. Jede Änderung bekommt eine fortlaufende Nummer; ein Gerät fragt „was ist neu seit N?“. Große Dateien liegen getrennt und werden fortsetzbar übertragen. Am meisten Arbeit, trägt aber alles: spätere Änderung gewinnt je Eintrag, Fotos erst beim Öffnen, eine Umbenennung kostet ein paar Bytes, Teilen heißt später „dieser Eintrag ist auch für B sichtbar“. Die Apps haben `rev`/`synced_rev` dafür seit der ersten Version. |
| **B: Ganze Tourpakete über den Server** | Am wenigsten Neues, Format und Import sind getestet. Aber eine Umbenennung schickt alle Fotos noch einmal, „spätere Änderung gewinnt“ gälte nur für die ganze Tour, und „Fotos erst beim Öffnen“ ginge nicht. |
| **C: Fertige Abgleich-Software** (Syncthing, Nextcloud/WebDAV, Abgleich-Datenbank) | Wenig eigener Code am Server. Passt nicht zu „ein Programm für alles“, kennt keine Konten in unserem Sinn, und auf dem iPhone wäre trotzdem alles selbst anzubinden. Für Teilen und Standort bräuchte es doch einen eigenen Server. |

Entscheidung des Nutzers (2026-12-04): **A**. Das Tourpaket aus B bleibt für Export, Import
und das direkte Senden an Base.

Weitere Entscheidungen des Nutzers (2026-12-04):

- Base: dieselbe Linux-Anmeldung, Wechsel in Base, jeder sieht nur das Eigene.
- Der Wechsel fragt das Passwort ab, auch wenn das ohne verschlüsselte Daten kein echter
  Schutz ist. Es soll sich wie ein privater Bereich anfühlen.
- Überall derselbe Stand; die spätere Änderung gewinnt.
- Abgleich von selbst, solange die App offen ist; Fotos nur im WLAN mit Schalter für
  Mobilfunk.

## Entwurf

### Überblick

```
   Trail / Sky (Handy)             Server (zu Hause, im VPN)              Base (Linux)
  ┌────────────────────┐  Abgleich ┌──────────────────────────┐ Abgleich ┌──────────────────┐
  │ Konto A            │ ◀───────▶ │ Nutzer, Geräte           │ ◀──────▶ │ Konto A │ Konto B│
  │ Touren, Routen,    │           │ Einträge je Nutzer       │          │ (Wechsel mit     │
  │ Flüge              │           │ Dateien je Nutzer        │          │  Passwort)       │
  └────────────────────┘           │ Kartenbibliothek (wie    │          └──────────────────┘
            │                      │ bisher, ohne Anmeldung)  │                   ▲
            │                      └──────────────────────────┘                   │
            └──────────── direktes Senden an Base: bleibt wie heute ──────────────┘
```

### Konten und Geräte am Server

- Der Server bekommt einen Datenordner, neuer Eintrag `data` in `server.toml`. Fehlt er,
  läuft der Server wie heute nur als Kartenbibliothek, und alles unter Konten und Abgleich
  antwortet mit „nicht eingerichtet“. Vorhandene Konfigurationen bleiben gültig.
- Im Datenordner liegen eine SQLite-Datenbank und die Dateien der Nutzer:

  ```
  <data>/
    zerogrid.sqlite            Nutzer, Geräte, Einladungen, Einträge
    files/<nutzer>/<aa>/<sha256>     fertige Dateien
    incoming/<nutzer>/<sha256>.part  laufende Uploads
  ```

  SQLite statt PostgreSQL, weil der Server eine einzige Programmdatei auf einem schwachen
  Rechner bleiben soll und `rusqlite` (mit eingebautem SQLite) schon im Workspace ist und
  sich für musl baut. Das weicht von der Skizze in `PLAN.md` 8.2 ab; `PLAN.md` wird
  angepasst.
- **Nutzer:** Kennung (UUID), Anmeldename (klein, eindeutig), Anzeigename, Passwort als
  Argon2id-Hash, angelegt am, gesperrt ja/nein.
- **Konten verwaltet der Betreiber auf der Kommandozeile**, auch während der Server läuft:

  | Befehl | Wirkung |
  |---|---|
  | `zerogrid-server --config <datei> user add <name> [--display "<Name>"]` | legt das Konto an und gibt einen Einladungscode aus |
  | `… user invite <name>` | neuer Einladungscode; das Einlösen setzt ein neues Passwort (das ist „Passwort vergessen“) |
  | `… user list` | Konten mit Zahl der Geräte und belegtem Platz |
  | `… user disable <name>` / `enable` | sperrt alle Zugänge des Kontos, löscht nichts |

  Ein Einladungscode gilt einmal und sieben Tage. Er ist kurz genug zum Abtippen und wird
  zusätzlich als Zeile `zerogrid://invite?…` ausgegeben. Am Server liegt nur sein Hash.
- **Passwort:** mindestens 8 Zeichen, sonst keine Regeln. Der Server bremst wiederholte
  Fehlversuche je Anmeldename und je Absender.
- **Geräte:** Bei jeder Anmeldung entsteht ein Gerät mit Name, App (`base`, `trail`,
  `sky`), „angemeldet am“ und „zuletzt gesehen“. Das Gerät bekommt einen zufälligen Zugang
  (32 Bytes), den es bei jeder Anfrage als `Authorization: Bearer …` mitschickt. Am Server
  liegt nur dessen SHA-256. Der Zugang läuft nicht ab; er endet, wenn das Gerät abgemeldet
  oder das Konto gesperrt wird.

  Festlegung (Claude): ein langlebiger Zugang je Gerät statt kurzlebigem Zugriffs- und
  wechselndem Erneuerungs-Token aus `PLAN.md` 8.2. Im VPN bringt das zweite nichts, und
  einzeln sperren lässt sich auch so.
- **Eigenes Handy ohne Tippen anmelden:** Ein angemeldetes Base zeigt unter „Konto →
  Gerät hinzufügen“ einen QR-Code `zerogrid://login?…` mit Serveradresse und einem Code,
  der zehn Minuten und für ein Gerät gilt. Trail und Sky scannen ihn und sind angemeldet.

Schnittstelle für Konten (alles unter `/api/v1`, JSON):

| Anfrage | Bedeutung |
|---|---|
| `POST /invites/redeem` – Code, neues Passwort, Gerät (Name, App) | setzt das Passwort, legt das Gerät an, antwortet mit Nutzer und Zugang |
| `POST /login` – Anmeldename, Passwort, Gerät | legt das Gerät an, antwortet mit Nutzer und Zugang |
| `POST /device-codes` (angemeldet) | Code für „Gerät hinzufügen“ |
| `POST /device-codes/redeem` – Code, Gerät | wie `login`, ohne Passwort |
| `GET /me` (angemeldet) | Nutzer und dieses Gerät; dient auch als „Zugang noch gültig?“ |
| `GET /devices` (angemeldet) | Geräte des Nutzers |
| `DELETE /devices/<id>` (angemeldet) | meldet ein Gerät ab; das eigene ist „Abmelden“ |
| `POST /password` (angemeldet) – altes und neues Passwort | ändert das Passwort; die anderen Geräte bleiben angemeldet |
| `POST /password/check` (angemeldet) – Passwort | prüft das Passwort, ohne ein Gerät anzulegen; Base nutzt das beim Wechsel (beim Planen ergänzt) |

`GET /api/v1/status` nennt zusätzlich, ob Konten eingerichtet sind, damit die Apps den
Abschnitt „Konto“ nur dann anbieten.

Jeder Zugriff auf Einträge und Dateien läuft am Server durch eine einzige Prüfung „darf
dieser Nutzer diesen Eintrag lesen oder ändern?“. Heute heißt die Antwort „nur der
Besitzer“. Das spätere Teilen ändert diese eine Stelle.

**Was am Server gleich mit erledigt wird** (offen aus dem Server-Vorhaben): Wartezeit für
hängende Leser und für den Körper des Manifests; Anmeldung als Schicht auf den Routen statt
über den Pfadanfang; Sperrdatei gegen zwei Serverprozesse auf demselben Ordner; Warnung
beim Start, wenn `listen` keine private Adresse ist.

### Was abgeglichen wird

Am Server ist jeder abgeglichene Gegenstand ein **Eintrag**. Der Server versteht nur den
Umschlag, der Inhalt ist für ihn JSON, das er aufhebt:

| Feld | Bedeutung |
|---|---|
| `kind`, `id` | Art und Kennung (die UUID, die der Eintrag in den Apps schon hat) |
| `parent` | bei einem Foto oder einer Notiz die Tour |
| `updated_at_ms` | Zeit der letzten Änderung auf dem Gerät, das sie gemacht hat |
| `deleted` | gelöscht ja/nein; ein gelöschter Eintrag bleibt als Markierung stehen |
| `format` | Version des Inhalts |
| `data` | der Inhalt |
| `files` | Dateien dazu: Rolle, SHA-256, Größe |
| `seq` | vom Server vergebene fortlaufende Nummer je Nutzer |

Arten und ihr Inhalt:

| Art | Inhalt | Dateien | Meilenstein |
|---|---|---|---|
| `track` | Name, Aktivität, Ende, Statistik, Abschnitte (Kennung, Reihenfolge, Aktivität, Grund) | `points`: alle Punkte aller Abschnitte, komprimiert | 2 |
| `media` | Art (Foto, Sprachnotiz, Textnotiz), Quelle, Zeit, Ort, Abschnitt, Text, „transkribiert“, ursprünglicher Dateiname | `file`: die Datei, wenn es eine gibt | 2 |
| `route` | Name, Profil, Distanz, Aufstieg | `plan`: der Plan, immer als Datei | 3 |
| `recording` | Dateiname, Gerät, Zeiten | `igc`: die IGC-Datei | 4 |
| `flight` | der Eintrag im Flugbuch zu einem Track der Aktivität Flug | – | 4 |

- Die Punkte eines Tracks bilden eine Datei in einem festen, versionierten Format. Dieselben
  Punkte ergeben auf jedem Gerät dieselbe Datei und damit dieselbe Prüfsumme. Ändert sich
  der Track, bekommt der Eintrag eine neue Datei.
- Dateien sind je Nutzer nach ihrer SHA-256 abgelegt. Dieselbe Datei wird nie zweimal
  hochgeladen.
- Eine gelöschte Markierung bleibt für immer (sie ist klein). Die Dateien eines gelöschten
  Eintrags löscht der Server 30 Tage nach der Löschung, wenn kein anderer Eintrag des
  Nutzers sie braucht.

### Regeln des Abgleichs

Schnittstelle (angemeldet, alles gilt nur für die Einträge des eigenen Nutzers):

| Anfrage | Bedeutung |
|---|---|
| `GET /sync/changes?since=<seq>` | Einträge mit höherer Nummer, in Seiten, mit der Nummer, bei der es weitergeht. Zu jeder Datei steht dabei, ob der Server sie schon vollständig hat. |
| `POST /sync/items` | ein Stapel eigener Änderungen; Antwort je Eintrag: angenommen (mit Nummer) oder überholt (mit dem Stand des Servers) |
| `POST /files` – SHA-256, Größe | beginnt oder setzt einen Upload fort; Antwort: wie viele Bytes schon da sind, oder „schon vollständig“ |
| `PUT /files/<sha256>?offset=<n>` | hängt Bytes an, wie beim Karten-Upload |
| `POST /files/<sha256>/commit` | Server prüft Größe und SHA-256; erst danach gilt die Datei als vorhanden |
| `GET /files/<sha256>` | lädt eine Datei, mit `Range` zum Fortsetzen |

Regeln:

1. **Spätere Änderung gewinnt, je Eintrag.** Der Server nimmt eine Änderung an, wenn er den
   Eintrag noch nicht kennt oder `updated_at_ms` später ist als beim gespeicherten Stand.
   Bei gleicher Zeit und gleichem Inhalt ist die Antwort „angenommen“ (eine wiederholte
   Sendung schadet nicht). Sonst antwortet er „überholt“ und schickt seinen Stand mit.
2. **Löschen ist eine Änderung wie jede andere.** Eine Löschung verliert gegen eine spätere
   Bearbeitung desselben Eintrags, und sie gewinnt gegen eine frühere. Wird eine Tour
   gelöscht, gelten ihre Fotos und Notizen auf jedem Gerät als mit gelöscht.
3. **Zeit:** Es zählt die Uhr des Geräts, das geändert hat. Eine Änderung, deren Zeit mehr
   als 24 Stunden in der Zukunft liegt, lehnt der Server ab; die App zeigt dann „Bitte
   Datum und Uhrzeit des Geräts prüfen“.
4. **Am Gerät:** Ein Eintrag hat lokale Änderungen, wenn `rev` größer als `synced_rev` ist.
   Kommt vom Server ein Stand für einen Eintrag ohne lokale Änderungen, wird er übernommen.
   Hat der Eintrag lokale Änderungen, entscheidet `updated_at`: Ist der Stand des Servers
   später, ersetzt er den lokalen; sonst bleibt der lokale und geht beim nächsten Hochladen
   an den Server.
5. **Übernehmen ist keine Änderung.** Ein vom Server übernommener Stand gilt sofort als
   abgeglichen. Was ein Gerät beim Empfang selbst ausrechnet (etwa Höhenmeter aus dem
   eigenen Höhenmodell), darf den Eintrag nicht als geändert markieren. Die Statistik gehört
   zum Inhalt des Eintrags und wandert mit; neu gerechnet und hochgeladen wird sie nur,
   wenn der Nutzer etwas tut, das sie ändert.
6. **Inhalt vor Datei.** Der Eintrag (Name, Ort, Text) geht sofort hoch, auch wenn seine
   Datei noch wartet, etwa auf WLAN. Andere Geräte zeigen ihn dann schon, mit dem Hinweis
   „Foto noch nicht hochgeladen“.
7. **Reihenfolge einer Runde:** erst holen, dann eigene Einträge hochladen, dann Dateien
   hochladen, dann Dateien holen. Bricht die Verbindung ab, setzt die nächste Runde dort
   fort; nichts beginnt von vorn außer einer Datei, deren Prüfung fehlschlug.
8. **Nur fertige Touren.** Eine laufende oder pausierte Aufzeichnung und ihre Fotos gehen
   erst hoch, wenn sie beendet ist.

Wann abgeglichen wird: beim Öffnen der App und bei der Rückkehr in den Vordergrund, nach
dem Beenden einer Tour, kurz nach jeder lokalen Änderung, in Base zusätzlich regelmäßig,
solange ein Nutzer angemeldet ist, und immer über „Jetzt abgleichen“. Ohne erreichbaren
Server passiert nichts außer dem Hinweis „Server nicht erreichbar“; die App versucht es in
wachsenden Abständen erneut, ohne den Akku zu belasten.

Welche Dateien ein Gerät hält:

- **Base** holt alles und hält es vollständig vor.
- **Trail** behält die Dateien, die auf diesem Gerät entstanden sind. Von anderen Geräten
  kommen Liste, Track, Namen und Texte immer, Fotos und Sprachnotizen erst, wenn der Nutzer
  die Tour öffnet. Dafür gilt derselbe Schalter wie fürs Hochladen: im WLAN sofort, über
  Mobilfunk nur, wenn der Schalter an ist, sonst ein Knopf „Jetzt laden“ am Foto.
- **Der Schalter** „Fotos und Sprachnotizen auch über Mobilfunk übertragen“ steht in Trail
  und Sky bei „Konto“, voreingestellt aus. Tracks, Namen, Texte und IGC-Dateien sind klein
  und gehen immer.

### Besitzer in der Datenbank der Apps

Eine neue Migration von `core-storage`, die nur ergänzt und nichts Vorhandenes ändert:

- `tracks`, `routes`, `flight_recordings`, `transfer_devices` und `transfer_uploads` bekommen
  eine Spalte für den Besitzer (Kennung des Nutzers; leer heißt „noch keinem Konto
  zugeordnet“). Aufzeichnungen und wartende Rückfragen brauchen ihn selbst, weil sie ohne
  Track bestehen können (beim Planen ergänzt). Fotos, Notizen, Abschnitte,
  Punkte und Flugbuch-Einträge gehören dem Besitzer ihres Tracks.
- Eine Tabelle der Konten auf diesem Gerät: Nutzer, Anmeldename, Anzeigename,
  Serveradresse, Zugang, die Nummer, bis zu der geholt wurde, und für Base ein lokaler
  Passwort-Prüfwert.
- Was der Abgleich sich merken muss: welche Dateien noch hoch- oder herunterzuladen sind
  und wie weit sie sind; für `flights` ein Änderungszähler, wie ihn die anderen haben.

Alle Listen und Zugriffe des Kerns gelten für **einen** Besitzer, den die App beim Öffnen
nennt. Ist niemand angemeldet und gibt es kein Konto auf dem Gerät, gelten sie für „noch
keinem Konto zugeordnet“; so arbeitet eine App ohne Konto wie heute.

**Vorhandene Daten:** Bei der ersten Anmeldung auf einem Gerät fragt die App einmal:
„Die 37 Touren, 4 Routen und 12 Flüge auf diesem Gerät gehören künftig zum Konto
‚Alex‘ und werden mit dem Server abgeglichen.“ Nach „Ja“ bekommen sie diesen Besitzer
und gehen hoch. „Nein“ bricht die Anmeldung ab.

**Dieselbe Tour auf zwei Geräten vor der ersten Anmeldung** (heute der Normalfall: am Handy
aufgezeichnet, an Base gesendet): Beide haben dieselbe Kennung, es entsteht also ein
Eintrag. Die Regel „spätere Änderung gewinnt“ gilt auch hier; Fotos und Notizen sind eigene
Einträge und kommen von beiden Seiten zusammen.

### Base

Start und Wechsel:

```
 ┌──────────────────────────────────────────────┐
 │                 ZeroGrid Base                │
 │                                              │
 │   Wer bist du?                               │
 │   ( Alex )   ( Kim )                         │
 │                                              │
 │   Passwort: [••••••••••      ]  [Anmelden]   │
 │                                              │
 │   Anderes Konto anmelden · Einladung einlösen│
 └──────────────────────────────────────────────┘
```

- Gibt es auf dem Rechner kein Konto, startet Base wie heute ohne Anmeldung. Unter „Karten
  → Server“ steht dann zusätzlich „Konto anmelden“ und „Einladung einlösen“.
- Gibt es mindestens ein Konto, beginnt Base mit dieser Seite, und nach dem Start ist
  niemand angemeldet (Nutzer wollte den Wechsel mit Passwort; dass auch der Start fragt,
  ist Claudes Schluss daraus).
- Oben rechts steht der angemeldete Nutzer mit „Abmelden“. Abmelden führt zurück zu dieser
  Seite; einen Wechsel ohne diese Seite gibt es nicht. Vor dem Abmelden wird eine Notiz in
  Arbeit gespeichert wie beim Schließen von Base.
- **Passwort ohne Server:** Bei jeder erfolgreichen Anmeldung am Server legt Base einen
  eigenen Prüfwert (Argon2id) ab. Ist der Server nicht erreichbar, prüft Base damit. Ist er
  erreichbar, entscheidet der Server; wurde das Konto dort gesperrt oder dieses Gerät
  abgemeldet, lässt Base niemanden mehr in dieses Konto und sagt, warum.
- Die Daten beider Nutzer liegen in derselben Datenbank und im selben Ordner. Das Passwort
  ist Sichtschutz, kein Schutz vor jemandem, der in die Dateien schaut. Die README sagt
  das so.

Was je Nutzer getrennt ist: Touren, Flüge, Flugbuch, Routen, die Rückfragen in „Touren“,
gekoppelte Geräte, die Auswahl und der Filter in der Liste.

Was gemeinsam bleibt: Karten und Regionen, Heimnetz-Freigabe, Veröffentlichen auf dem
Server mit dem Upload-Schlüssel, alle Einstellungen (Stil, Trackfarbe, Statistik).

Abschnitt „Konto“ (neuer Eintrag im Menü des Nutzers):

```
 Konto
 Alex (alex) · Server http://10.8.0.1:8770
 ✓ abgeglichen vor 2 Minuten                     [Jetzt abgleichen]
 3 Fotos werden noch geholt …

 Geräte
 Base (dieser Rechner)   Base    seit 04.12.2026   gerade eben
 iPhone                  Trail   seit 04.12.2026   vor 1 Stunde     [Abmelden]
 iPhone                  Sky     seit 05.12.2026   gestern          [Abmelden]
                                                   [Gerät hinzufügen]
 [Passwort ändern]   [Dieses Konto von diesem Rechner entfernen]
```

- Die Serveradresse ist die aus „Karten → Server“. Es gibt eine Adresse je Base.
- In der Tourliste zeigt ein kleines Zeichen je Tour: abgeglichen, wartet, Dateien
  unvollständig, Fehler. Ohne Konto gibt es das Zeichen nicht.
- Kommt eine Tour vom Server, erscheint sie ohne Neuladen, wie heute beim Empfang vom
  Handy, aber ohne Meldung mit Knopf (bei einem neuen Rechner wären das hunderte). Ist die
  Tour gerade offen und wird in ihr geschrieben, ändert der Abgleich den Text im Editor
  nicht; es gilt danach die spätere Änderung.
- „Dieses Konto von diesem Rechner entfernen“ löscht die lokale Kopie der Daten dieses
  Nutzers nach Rückfrage. Gibt es Änderungen, die noch nicht am Server sind, nennt die
  Rückfrage ihre Zahl.

**Direktes Senden an Base bleibt.** Eine so empfangene Tour gehört dem Nutzer, der das
sendende Gerät gekoppelt hat, egal wer gerade angemeldet ist. Festlegung (Claude), anders
als im Gespräch gesagt („dem gerade angemeldeten Nutzer“): Sonst landete eine Tour der Frau
beim Nutzer, wenn sie sendet, während er angemeldet ist. Geräte, die vor dem ersten Konto
gekoppelt wurden, gehen mit den vorhandenen Daten an das erste Konto. Die Rückfragen dieses
Wegs (geänderter Track, gelöschte Tour) bleiben, wie sie sind, und stehen beim Besitzer.
Was auf diesem Weg ankommt, ist danach eine lokale Änderung und geht an den Server.

### Trail

- In den Einstellungen bei der Serveradresse kommt „Konto“ dazu: „Anmelden“ (Name und
  Passwort), „Code scannen“ (QR aus Base oder Einladung) und „Einladungscode eingeben“.
  Angemeldet steht dort der Name, der Stand des Abgleichs, „Jetzt abgleichen“, der Schalter
  für Mobilfunk und „Abmelden“.
- Ein Handy gehört einem Konto. „Abmelden“ fragt, ob die Touren auf dem Gerät bleiben
  sollen. Bleiben sie, lässt sich nur dasselbe Konto wieder anmelden; ein anderes erst,
  nachdem die lokalen Daten des alten entfernt sind. Die Rückfrage nennt, was noch nicht am
  Server ist.
- Wird die Serveradresse geändert, ist das Gerät abgemeldet. Der Zugang geht nie an eine
  andere Adresse.
- Jede Tour zeigt ihr Zeichen für den Abgleich. Der vorhandene Status „an Base gesendet“
  bleibt daneben bestehen, solange eine Base gekoppelt ist.
- Der Abgleich läuft im Rust-Kern; Swift bekommt wenige Aufrufe (anmelden, abmelden,
  Stand, Runde anstoßen, Dateien einer Tour holen) und Ereignisse für Fortschritt. Geht
  Trail in den Hintergrund, hört die Runde sauber auf.
- Routen (Meilenstein 3): Mit Konto kommen die Routen über den Server und sind am Handy
  umbenennbar und löschbar wie heute; das wandert dann zurück. Das Holen von `routes.json`
  bei Base bleibt für Geräte ohne Konto.

### Sky (Meilenstein 4)

- Sky bekommt dieselbe „Konto“-Seite. Es benutzt `core-storage` weiter nicht; seine Flüge
  bleiben Dateien, und der Stand des Abgleichs liegt wie beim Senden in eigenen Dateien im
  App-Ordner, nicht im Dokumente-Ordner und nicht im Backup.
- Abgeglichen wird die Aufzeichnung (`recording`). Sky lädt fertige IGC-Dateien hoch und
  holt Aufzeichnungen des Nutzers, die auf dem Gerät fehlen. Der Flug geht vor: Abgleich
  nur, wenn Sky gestoppt ist; „Start“ bricht ihn sofort ab.
- Löschen in Sky löscht den Flug überall, auch im Flugbuch in Base. Die Rückfrage sagt das.
- Base übernimmt eine Aufzeichnung vom Server mit demselben Import wie eine Datei oder eine
  direkte Sendung, mit denselben Rückfragen. Das Flugbuch (`flight`) geht von Base an den
  Server, damit der Server den vollständigen Stand hat und eine neue Base sich füllen kann.
  Sky liest es nicht.
- Flüge, die nicht lesbar sind oder keinen erkannten Start haben, gleicht Sky nicht von
  selbst ab; sie lassen sich wie heute einzeln an Base senden.

### Aufbau im Code

- Neue Crate `core-sync`: die Formen der Anfragen und Antworten, der Client (Anmelden,
  Runde, Dateien hoch und herunter, fortsetzbar, abbrechbar) und die Regeln 4 bis 7. Sie
  kennt die Datenbank nicht, sondern spricht mit einem „Lager“ über eine Schnittstelle:
  „welche Einträge sind geändert“, „übernimm diesen Stand“, „gib mir diese Datei“. So nutzt
  Sky sie mit Dateien und Trail und Base mit `core-storage`. Sie nutzt `ureq` wie
  `core-maps` und muss für iOS und Android kompilieren.
- Der Server benutzt die Formen aus `core-sync`, damit beide Seiten nicht auseinanderlaufen.
- `core-app` bindet `core-sync` an `core-storage` (Lager für Touren, Medien, Routen,
  Flugbuch), `core-ffi` reicht die Aufrufe an Trail weiter.
- Am Server laufen Datenbankzugriffe und Prüfsummen außerhalb der Netz-Threads.

## Meilensteine

Nach jedem Meilenstein anhalten und zeigen. Jeder Meilenstein ist ein eigener
Feature-Branch mit PR. Trail und Sky baut und prüft der Nutzer auf dem Mac, mit einer
Übergabe wie bisher.

1. **Konten.** Server: Datenordner, Datenbank, Nutzer, Einladungen, Geräte, Befehle,
   Schnittstelle, die mitgenommenen Härtungen, README, musl-Bau. `core-sync`: Anmelden und
   Geräte. `core-storage`: Migration mit Besitzer und Konten. Base: Anmeldeseite, Wechsel,
   Übernahme der vorhandenen Daten, Trennung je Nutzer, Abschnitt „Konto“ mit Geräten und
   „Gerät hinzufügen“. Trail: Anmelden, Abmelden, Code scannen.
   Prüfbar: zwei Konten in Base sehen je nur ihre Touren; das iPhone erscheint in der
   Geräteliste und lässt sich abmelden.
2. **Touren.** Server: Einträge und Dateien. `core-sync`: Runde und Dateien. Base und
   Trail: Abgleich von Touren, Fotos und Notizen, Zeichen je Tour, Schalter für Mobilfunk,
   Fotos beim Öffnen.
   Prüfbar: Tour am Handy beenden, sie erscheint in Base; in Base umbenennen und eine Notiz
   schreiben, beides erscheint am Handy; ein leeres Gerät füllt sich.
3. **Routen.** Abgleich der Routen in Base und Trail.
4. **Flüge.** Sky: Konto und Abgleich der Aufzeichnungen. Base: Import vom Server,
   Flugbuch an den Server.

Festlegung (Claude), anders als im Gespräch gesagt: Die Anmeldung in Sky kommt erst mit
Meilenstein 4, weil sie vorher nichts bewirken würde.

## Tests

- **Server:** Einladung einlösen, anmelden, falsches Passwort und Bremse, Gerät abmelden,
  Konto sperren, Zugang eines Nutzers kommt an nichts eines anderen (jede Anfrage der
  Schnittstelle einmal mit fremdem Zugang), Befehle bei laufendem Server, Start ohne
  `data` verhält sich wie bisher, alle vorhandenen Tests bestehen weiter.
- **Abgleich mit zwei echten Clients gegen einen echten Server im Test** (wie die
  vorhandenen Download-Tests): neue Tour wandert; beide ändern denselben Eintrag, die
  spätere Änderung steht am Ende auf beiden; Löschung gegen spätere Bearbeitung und
  umgekehrt; dieselbe Tour auf beiden Geräten vor der ersten Anmeldung; wiederholte Sendung;
  Abbruch mitten in einer Datei und Fortsetzen; beschädigte Datei wird abgelehnt und neu
  geladen; Eintrag ohne Datei erscheint mit Hinweis und später mit Datei; nach einer Runde
  ohne Änderungen überträgt eine zweite Runde nichts (Schutz gegen Hin und Her); Zeit in der
  Zukunft.
- **`core-storage`:** Die Migration ändert und verliert nichts (wie der Test für
  Migration 8); Listen eines Besitzers enthalten nichts eines anderen.
- **Base:** Selbsttests mit echten Maus- und Tastatureingaben gegen einen Server in einem
  Wegwerf-Ordner: Einladung einlösen, vorhandene Daten übernehmen, abmelden, zweites Konto,
  falsches Passwort, Anmelden ohne Server, eine vom zweiten Client geänderte Tour erscheint.
- **Von Hand durch den Nutzer:** Trail und Sky auf dem iPhone gegen den Server im Heimnetz,
  darunter Abgleich über Mobilfunk mit dem Schalter aus und an, sobald das VPN steht.

## Dem Bauenden überlassen

- Genaue JSON-Formen, Fehlercodes, Seitengrößen, Grenzen für Größe und Zahl.
- Das Dateiformat der Punkte eines Tracks (versioniert, auf jedem Gerät gleich).
- Parameter für Argon2id (auf dem Surface etwa eine Drittelsekunde je Prüfung), Länge und
  Zeichen des Einladungscodes, die Bremse bei Fehlversuchen.
- Tabellen und Spalten am Server und in der Migration, Aufteilung in Module.
- Abstände der Wiederholungen ohne Server und der regelmäßigen Runde in Base.
- Ob ein großer Routenplan im Inhalt oder als Datei liegt.
- Wortlaut der Texte (deutsch, im Stil der vorhandenen), Aussehen der Zeichen.
- Die Einzelheiten von Meilenstein 3 und 4 werden beim Planen nach den Erfahrungen aus
  Meilenstein 2 festgelegt; ändert sich dabei etwas an diesem Entwurf, wird er ergänzt.

## Festlegungen von Claude zum Gegenlesen

1. Server mit SQLite statt PostgreSQL.
2. Ein langlebiger Zugang je Gerät statt zweier Token.
3. Konten verwaltet der Betreiber auf der Kommandozeile des Servers; „Passwort vergessen“
   ist ein neuer Einladungscode.
4. „Gerät hinzufügen“ per QR-Code aus Base.
5. Nach dem Start von Base ist niemand angemeldet.
6. Eine direkt an Base gesendete Tour gehört dem, der das Gerät gekoppelt hat.
7. Einstellungen bleiben für beide Nutzer gemeinsam.
8. In Base gleicht nur das angemeldete Konto ab, nicht beide im Hintergrund.
9. Löschen in Sky löscht den Flug auch im Flugbuch.
10. Ein Handy gehört einem Konto.
11. Dateien gelöschter Einträge verschwinden am Server nach 30 Tagen.
12. Die Kartenbibliothek bleibt ohne Anmeldung lesbar.
13. Anmeldung in Sky erst mit Meilenstein 4.

## Beim Planen von Meilenstein 1 ergänzt (2026-12-04)

- Das Entfernen der lokalen Daten eines Kontos („Dieses Konto von diesem Rechner
  entfernen“ in Base, Wechsel des Kontos in Trail) kommt mit Meilenstein 2, weil erst dann
  bekannt ist, was noch nicht am Server liegt. In Meilenstein 1 bleibt ein Konto auf dem
  Gerät, und Trail lehnt die Anmeldung eines anderen Kontos mit einem Hinweis ab.
- Die Tabellen für den Stand der Dateien und der Zähler für `flights` kommen als eigene
  Migration mit Meilenstein 2 und 4.
- Neuer freiwilliger Eintrag `public_url` in `server.toml`: die Adresse, unter der die
  Geräte den Server erreichen. Ist er gesetzt, steht sie in der Zeile `zerogrid://invite?…`.

## Beim Planen von Meilenstein 2 ergänzt (2026-12-05)

1. **Fotos einer gelöschten Tour gehen nicht einzeln als Löschung hoch**; lebt die Tour durch eine
   spätere Änderung wieder auf, leben sie mit auf (Review Focus 1).
2. **Bei gleicher Zeit und verschiedenem Inhalt gilt der Stand des Servers.**
3. **Eine lokale Änderung ist immer später als der Stand davor** (mindestens eine Millisekunde),
   auch wenn die Uhr des Geräts nachgeht.
4. **Flüge werden in diesem Meilenstein nicht abgeglichen**, auch nicht als Track; sie kommen mit
   Meilenstein 4.
5. Der Server meldet eine fertig hochgeladene Datei den anderen Geräten, indem er den Einträgen,
   die sie nennen, eine neue Nummer gibt.
6. Am Server verschwinden nach 30 Tagen auch Dateien, die durch eine neuere ersetzt wurden
   (geänderter Track), nicht nur die gelöschter Einträge.
7. „Konto von diesem Rechner entfernen“ fragt das Passwort ab und zählt in diesem Meilenstein alle
   Routen und Flüge als „noch nicht am Server“.
8. Trail fragt beim Abmelden „Behalten / Vom iPhone löschen“; ein anderes Konto geht erst nach dem
   Löschen.
9. Ändert sich die Löschzeit einer gelöschten Tour (Stand des Servers, korrigierte Uhr), wandern
   ihre mitgelöschten Fotos und Notizen mit, damit sie beim Wiederaufleben zurückkommen.
10. Eine Datei über 1 GiB wird nie gesendet; der Eintrag geht hoch, die Tour zeigt einen Fehler.
11. Ein lokal geänderter Eintrag, dessen Stand am Server dieses Gerät nicht übernehmen kann (Tour
    fehlt hier, neueres Format, unlesbar), gilt als abgeglichen; gelöscht wird nichts.
12. Base beendet beim Schließen die laufende Runde ausdrücklich und wartet höchstens 5 s.
13. **Vor der ersten Runde eines Kontos auf einem Gerät gelten Löschungen, die nie gesendet
    wurden, als abgeglichen** und werden nicht gesendet: gelöschte Touren, Fotos und Notizen, die
    nie am Server waren, und alle Fotos und Notizen solcher Touren. Was ein anderes Gerät davon
    noch hat, kommt zurück, statt dort gelöscht zu werden.
14. **Beim Übernehmen bleibt eine Datei, die hier liegt und deren SHA-256 die vom Server genannte
    ist**; sie wird nicht neu geholt. Ersetzt der Stand des Servers die Datei, bleibt die alte
    lesbar liegen und wird erst entfernt, wenn die neue angekommen ist. Ob die Datei eines
    Eintrags hier ist, sagt seine Zeile, nicht die Platte: eine liegengebliebene alte Datei wird
    nie als Datei des Eintrags gesendet.
15. **Lebt ein gelöschter Eintrag am Server durch eine spätere Änderung wieder auf, gibt der
    Server seinen Kindern (Fotos, Notizen) neue Nummern**, damit jedes Gerät sie wieder holt und
    sieht, ob ihre Dateien noch am Server liegen.
16. **Liegt dieselbe Aufzeichnung auf zwei Geräten mit verschieden genauen Punkten** (etwa nach
    direktem Senden an Base), behält das Gerät mit den reicheren Punkten sie und lädt sie hoch;
    das andere bekommt sie. Die frühere Anlagezeit bleibt. Dieselbe Aufzeichnung: gleich viele
    Abschnitte, gleich viele Punkte je Abschnitt, Zeit des ersten und des letzten Punkts je
    Abschnitt höchstens 1 s verschieden. Reicher: mehr Werte je Punkt (Genauigkeit, Tempo) über
    alle Punkte, echt mehr; bei Gleichstand gilt der Stand des Servers. Geprüft nur, wenn die
    Punkte des Servers angekommen sind und hier schon Punkte liegen.

## Beim Planen von Meilenstein 3 ergänzt (2026-12-06)

1. **Der Plan einer Route geht immer als Datei** (`plan`, komprimiert), nie im Inhalt des
   Eintrags. Ein Plan mit Linie und Höhenprofil ist für eine lange Route größer als die 256 KiB,
   die ein Inhalt haben darf; so gibt es einen Weg statt zweier.
2. **Eine Route erscheint auf einem anderen Gerät erst, wenn ihr Plan dort angekommen ist**,
   nicht vorher als Zeile ohne Plan. Pläne sind klein und gehen immer, auch über Mobilfunk.
3. **Ändert der Abgleich die Route, die gerade im Planer geladen ist:** Ist sie dort ungeändert
   und läuft keine Führung, zeigt der Planer den neuen Plan; sonst bleibt der Bildschirm, wie er
   ist, und „Speichern“ legt eine neue Route an (mit Hinweis). So überschreibt ein alter Plan nie
   den neueren.
4. **Löschungen von Routen, die nie am Server waren, werden beim ersten Abgleich mit Routen nicht
   gesendet.** Eine Route, die am Handy früher gelöscht wurde und in Base noch steht, kommt aufs
   Handy zurück und muss dort noch einmal gelöscht werden (dieselbe Regel wie bei den Touren,
   Ergänzung 13 zu Meilenstein 2).
5. **„Vom Desktop übernehmen“ gibt es in Trail nur, solange kein Konto auf dem Gerät ist**, auch
   nicht nach „Abmelden → Behalten“. Der Kern kann es weiter; eine so übernommene Route ginge als
   lokale Änderung an den Server.
6. **Routen haben eine eigene Spalte `server_rev`** für den Stand am Server; `synced_rev` behält
   bei Routen seine Bedeutung „von Base übernommen“. Die Migration (11) ändert so keine vorhandene
   Zeile.
7. **Beim ersten Start der neuen Version holt jedes Gerät einmal alles neu** (Zeiger auf 0), damit
   Routen ankommen, die eine ältere Version überlesen hat. Das kostet eine Runde mit allen
   Einträgen, lädt aber keine Datei neu.
8. **Base kann Routen nicht umbenennen**; das gibt es dort heute nicht und gehört in die Runde für
   die Oberflächen.
9. **Der Server bleibt unverändert**; er muss für diesen Meilenstein nicht neu gebaut oder neu
   gestartet werden.
10. **Ein Plan, den ein Gerät nicht lesen kann, zählt dort als „Eintrag mit Problem“** und wird
    nicht übernommen; die Route behält dort ihren alten Plan.
11. **Eine lokale Änderung einer Route** (Speichern, Umbenennen, Löschen, Übernehmen vom Desktop)
    **startet bald danach eine Runde**, wie bei den Touren.
12. **Ändert eine Runde die geladene Route, während sie im Planer geändert wird**, wird die Route
    losgelöst: der Bildschirm bleibt, „Speichern“ legt eine neue Route an. Das gilt auch für eine
    Änderung, die noch berechnet wird, und für eine, die von Hand wieder rückgängig gemacht wurde.
    Im Zweifel entsteht eine zweite Route, nie ein überschriebener Plan. Der Kern löst die Route
    auch selbst, wenn der Planer von einem Bildschirm aus geändert wird, der den übernommenen Plan
    noch nicht gezeigt hat. Der Kern speichert eine Route nur, wenn sein geplanter Plan der ist,
    den der Bildschirm zeigt; sonst plant die App die Fassung des Bildschirms neu und speichert
    noch einmal. Hielt der Kern einen neueren Plan eines anderen Geräts, den der Bildschirm noch
    nicht gezeigt hat, löst er die Route dabei, und es entsteht eine neue Route. Hatte er nur
    eine hier angefragte Berechnung verworfen, bleibt die Route geladen und wird überschrieben.
13. **Eine Route, die einmal mit „Vom Desktop übernehmen“ geholt wurde, holt ihren Plan beim
    ersten Abgleich mit Routen noch einmal**, weil das Übernehmen den Text des Plans anders
    schreibt als Base. Verloren geht dabei nichts.

## Beim Planen von Meilenstein 4 ergänzt (2026-12-06)

Plan: `docs/superpowers/plans/2026-12-06-flug-abgleich-meilenstein-4.md`. Übergabe für den Test
auf Mac und iPhone: `docs/superpowers/plans/2026-12-06-uebergabe-fluege-mac.md`.

1. **Der Track eines Flugs wird nie übertragen.** Am Server liegen die IGC-Dateien und der
   Flugbuch-Eintrag; jede Base bildet Track und Flugdaten selbst aus der gewählten Datei. Trail
   sieht Flüge weiterhin nicht.
2. **Nur „Löschen“ in Sky löscht überall.** Verschwindet eine Datei am Handy anders (Dateien-App,
   Backup), holt Sky sie wieder.
3. **Löschen in Base löscht den Flug auch am Handy**, nicht nur umgekehrt (überall derselbe
   Stand); die Rückfrage in Base sagt das.
4. **Löscht Sky eine von mehreren Aufzeichnungen eines Flugs, bleibt der Flug** mit der anderen;
   mit der letzten geht er samt Flugbuch-Eintrag, außer er ist von Hand eingetragen.
5. **Alte Löschungen gelten nicht nachträglich:** Ein Flug, der vor diesem Meilenstein in Base
   gelöscht wurde und dessen Datei noch in Sky liegt, kommt beim ersten Abgleich in Base zurück und
   muss noch einmal gelöscht werden (dieselbe Regel wie bei Touren und Routen).
6. **Sky holt alle Aufzeichnungen des Kontos**, auch solche, die Base aus einer Datei eines anderen
   Geräts importiert hat.
7. **Sky hat keinen Schalter „auch über Mobilfunk“** (anders als im Entwurf): Es überträgt nur
   IGC-Dateien, und die gehen immer.
8. **Abmelden in Sky lässt alle Flüge auf dem Gerät**; danach kann sich auch ein anderes Konto
   anmelden, mit Rückfrage. (In Trail geht ein anderes Konto erst nach dem Löschen.)
9. **Ein neuer Flug bekommt eine Kennung, die aus seiner Aufzeichnung folgt**, damit zwei Bases
   desselben Kontos nicht zwei Flüge aus derselben Datei machen.
10. **Fotos und Notizen an Flügen werden jetzt abgeglichen** (zwischen Bases; bisher ausgelassen).
11. **Das Startguthaben des Flugbuchs wird nicht abgeglichen** (Einstellung); auf einer neuen Base
    ist es neu einzutragen.
12. **Dieselbe IGC-Datei in zwei Konten auf einem Rechner** bleibt nicht möglich (offen aus
    Meilenstein 1): Beim zweiten Konto erscheint ein Eintrag mit Problem, verloren geht nichts. Die
    Zerlegung der Kennungen je Besitzer brauchte einen Umbau der Tabelle und lohnt für diesen Fall
    nicht.
13. **Der Server bleibt unverändert**; er muss für diesen Meilenstein nicht neu gebaut werden.
14. **Beim ersten Start der neuen Version holt jedes Gerät einmal alles neu** (wie bei den
    Routen); das lädt keine Datei neu.
15. **Sky gleicht alle 60 s ab, solange es offen und gestoppt ist**, sonst bei Öffnen, Rückkehr,
    „Stop“ und Löschen; nie im Flug.

### Beim Bauen anders entschieden oder ergänzt

16. **Migration 12 hat eine kleine Tabelle mehr, `sync_awaited`:** Aufzeichnungen, die Base vom
    Server erwartet, deren Datei aber noch nicht hier ist. Ein Problem eines solchen Eintrags
    steht in dieser Zeile.
17. **Die Abgleich-Stufe 3 (`SYNC_LEVEL`) kam zusammen mit den Aufzeichnungen**; sie löst das eine
    Neuholen aller Einträge aus (Punkt 14).
18. **Fotos und Notizen an Flügen nennen beim Abgleich immer einen festen Abschnitt**, dessen
    Kennung aus dem Flug folgt (`section_id_of`). Ein Flug hat höchstens einen Abschnitt, und
    ältere Flüge haben zufällige Kennungen für ihn; so passen sie auf jeder Base zusammen. Keine
    gespeicherte Zeile ändert sich dafür. Bekommen Flüge einmal mehrere Abschnitte, muss diese
    Zuordnung weg.
19. **Ein beschädigtes Original wird nie gesendet** (andere Bytes unter dem Namen der
    Aufzeichnung). Der Eintrag zeigt das Problem „Datei fehlt“ (`missing_file`), bis die Datei
    noch einmal importiert wird.
20. **In der Liste von Base zeigt ein Flug den schlechtesten Stand** seiner Teile (Problem vor
    „wartet“ vor „unvollständig“), wie Touren.
21. **Bekannt und so belassen:** Nennen am Server zwei Flüge dieselbe Aufzeichnung (zwei Bases
    haben ohne Server verschieden zusammengelegt), können zwei Bases Verschiedenes zeigen, bis sich
    einer der Flüge ändert. Verloren geht nichts.
22. **Bekannt, selten:** Schreibt Base einen Flug, während ein Stand des Servers für ihn noch auf
    seine Aufzeichnung wartet, sendet es die Aufzeichnungen dieses wartenden Stands. Ein Trennen
    oder eine Antwort genau in diesem Fenster kann dabei verloren gehen.
23. **Sky hat eine eigene Crate `sky-sync`** mit den Dateien `sync/account.json`,
    `sync/state.json` und dem Ordner `sync/parts/` (angefangene Downloads) im Datenordner der App.
    Der Ordner `sync` ist wie `transfer` vom iOS-Backup ausgenommen, weil dort der Zugang des
    Geräts liegt. Die Flüge selbst bleiben Dateien in `flights` (Dokumente) und damit im Backup.
24. **Konto in Sky ist ein Abschnitt der Einstellungen** unter „ZeroGrid Server“, keine eigene
    Seite. Er erscheint, wenn der Server dort Konten hat oder Sky ein Konto hat, auch wenn der
    Server gerade nicht erreichbar ist. Fragen stehen auf der Seite selbst (kein Dialog).
25. **Ein Code, der einen anderen Server nennt als den eingetragenen,** fragt in Sky
    „Server … verwenden?“ wie in Trail. „Verwenden“ trägt die Adresse unter „ZeroGrid Server“ ein.
    Eine andere Adresse dort meldet ein vorhandenes Konto in Sky ab (die Flüge bleiben).
26. **Die Seite fragt alle 10 s nach einer Runde;** ob eine fällig ist (60 s nach der letzten,
    nach Fehlern länger, bis 10 Minuten), entscheidet `sky-sync`. Eine Datei vom Server, die sich
    nicht als Flug lesen lässt oder nicht zu ihrer Kennung passt, holt eine regelmäßige Runde nicht
    noch einmal. „Jetzt abgleichen“ versucht sie einmal je Tippen, ebenso eine Datei in Sky, die
    sich einen Moment lang nicht lesen ließ.
27. **Eine Löschung, die Sky macht, während der Server das Gerät abgemeldet hat,** geht nicht mit
    in die nächste Anmeldung (der Stand beginnt dann leer). Der Flug kommt vom Server zurück.
28. **Der Scanner von Sky (Swift, `VarioSensorsPlugin.swift`) lässt jetzt auch
    `zerogrid://invite` und `zerogrid://login` durch**; sonst käme „Code scannen“ nie mit einem
    Code zurück. Diese Zeile wurde unter Linux nicht übersetzt.
29. **Die CI prüft `sky-sync` mit**, in den Zeilen für iOS und Android.
30. **Ein Flug ohne erkannten Start, den das Konto schon hat** (früher einzeln an Base gesendet),
    gehört in Sky zu seinem Eintrag und gilt als abgeglichen. Sky holt ihn nicht noch einmal und
    legt keine zweite Datei daneben. Neue Einträge macht Sky weiterhin nur aus Flügen mit
    erkanntem Start.
31. **Bekannt, Grenze: die zweite Base vor der Base mit dem Flugbuch.** Gleicht eine neue Base
    zuerst ab, macht sie aus den Aufzeichnungen eigene, leere Flüge. Gleicht danach die Base ab,
    die das Flugbuch von vor diesem Meilenstein hat, gehen ihre Aufzeichnungen in diese leeren
    Flüge: Flüge doppelt, der Track im einen, Felder und Fotos im anderen. Deshalb gilt: zuerst die
    Base mit dem Flugbuch aktualisieren und einmal abgleichen lassen, erst danach eine zweite Base
    anmelden. Eine Sperre dagegen im Code ist offen.
32. **Beendet sich Sky, während die Rückfrage beim Anmelden offen ist,** meldet es sich beim
    nächsten Start ab, bevor eine Runde läuft. Ohne „Ja“ geht kein Flug an das Konto.

## Offene Punkte für später

- Teilen, Punkt senden, Standort (eigene Vorhaben; die Prüfung „darf dieser Nutzer diesen
  Eintrag sehen“ und der Besitzer je Eintrag sind dafür da).
- Weg ins Internet: TLS (im Programm oder davor), dann auch Freunde ohne VPN.
- Surface und VPN einrichten.
- Trail für Android; Zerlegung großer Gebiete.
