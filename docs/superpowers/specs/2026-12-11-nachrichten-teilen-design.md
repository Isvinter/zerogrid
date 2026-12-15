# Nachrichten und Teilen zwischen Nutzern

Stand: 2026-12-11 · vom Nutzer freigegeben

## Worum es geht

Nutzer am selben ZeroGrid-Server sollen sich Dinge schicken können: eine Tour, Fotos, eine
Route, einen Punkt auf der Karte und – bewusst eingeschaltet – den eigenen Live-Standort. Dazu
kommt ein einfacher Messenger mit Text und Bildern, ähnlich WhatsApp oder Signal, nur viel
schlichter.

Warum: Private Daten und Fotos im eigenen System zu halten ist einer der Gründe für das ganze
Projekt. Wer eine Tour oder ein Foto zeigen will, soll dafür nicht zu WhatsApp wechseln müssen.
Der Live-Standort ist für die Ausnahme gedacht: sich in der Pampa oder in einer fremden Stadt
finden.

Die Beteiligten sind Familie und Freunde mit einem Konto am eigenen Server und Zugang zum
eigenen VPN.

Reihenfolge (Entscheidung des Nutzers 2026-12-11): Dieses Vorhaben wird **vor** Trail für
Android gebaut. Einen technischen Grund für Android zuerst gibt es nicht: Der Kern liegt in
Rust, Android bekommt die Oberfläche später mit dem Port.

## Ziele

- Jedes Konto sieht alle anderen Konten des Servers als Kontakte, ohne Anfragen.
- Zweiergespräche mit Textnachrichten und Bildern, in Base und in Trail.
- Eine Nachricht kann einen Anhang tragen: Bild, Kartenpunkt, Route, Tour (mit oder ohne ihre
  Fotos und Notizen).
- Der Empfänger sieht den Anhang als Vorschau und kann Tour oder Route als **eigene Kopie**
  übernehmen. Danach sind beide unabhängig.
- Ein Kartenpunkt lässt sich beim Empfänger auf der Karte zeigen und als Ziel nehmen („Route
  hierher“).
- Nachrichten lassen sich ohne Netz schreiben und gehen hinaus, sobald der Server erreichbar ist.
- Alle Geräte einer Person zeigen dieselben Gespräche und denselben Lesestand.
- Live-Standort: in Trail einschalten, Empfänger und Dauer wählen; die Empfänger sehen den Punkt
  in Trail und Base auf der Karte, solange sie online sind.
- Später (letzter Meilenstein): Das iPhone meldet eine neue Nachricht auch bei geschlossener App.

## Nicht-Ziele

- Gruppen in der Oberfläche. Der Server kennt Unterhaltungen mit Mitgliedern, damit Gruppen
  später nichts umwerfen; gebaut werden nur Zweiergespräche.
- Ende-zu-Ende-Verschlüsselung. Der Transport läuft durchs VPN, am Server liegen Nachrichten
  lesbar wie die Touren (Entscheidung des Nutzers).
- Freigaben, die dem Absender gehören und sich mit ihm ändern, und gemeinsam bearbeitete Touren
  (Entscheidung des Nutzers: Momentaufnahme mit Kopie reicht).
- „Für alle löschen“, Nachrichten bearbeiten, Reaktionen, Antworten auf einzelne Nachrichten,
  „schreibt gerade“, Zustell- und Lesebestätigungen für den Absender.
- Sprachnachrichten, Videos, beliebige Dateien, Anrufe.
- Flüge, Packlisten-Module und Statistiken teilen. Sky bekommt nichts von alledem.
- Live-Standort als Dauerfunktion, Standortverlauf, Live-Standort aus Base oder Sky senden.
- Konten aus den Apps anlegen (eigener späterer Wunsch) und Nutzer außerhalb des VPN.
- Weckruf für Android. Der Weg dafür wird mit dem Android-Port entschieden.

## Was auf keinen Fall passieren darf

- Eine Nachricht oder ein Standort erreicht ein Konto, das nicht Mitglied bzw. Empfänger ist.
- Eine Nachricht geht verloren oder erscheint doppelt, auch nicht bei Abbruch und Wiederholung.
- „Bei mir löschen“ löscht beim anderen. Übernehmen oder Löschen beim Empfänger ändert etwas an
  der Tour oder Route des Absenders.
- Eine übernommene fremde Tour verfälscht unbemerkt die eigene Statistik und die Rekorde.
- Der Live-Standort läuft weiter, ohne dass der Sendende es sieht, oder über die gewählte Dauer
  hinaus. Der Server hebt einen Verlauf auf.
- Der Weckruf trägt Text, Absender oder Ort zu Apple.
- Ein Gerät mit älterer App-Version (auch Sky) kommt durch die neuen Eintragsarten aus dem Tritt.

## Was wir wissen

- Der Server führt Einträge je Nutzer (`items`, Schlüssel `user_id` + `id`) mit fortlaufender
  Nummer je Nutzer; den Inhalt (`data`) versteht er bisher nicht. Dateien liegen je Nutzer nach
  SHA-256. Die Regeln stehen in `2026-12-04-konten-touren-abgleich-design.md`.
- Die Apps gleichen ab, solange sie offen sind, Base und Trail alle 60 s. iOS erlaubt keine
  Dauerverbindung im Hintergrund.
- Der Server steht zu Hause und ist von außen nur über das eigene WireGuard erreichbar; das
  iPhone baut den Tunnel bei Bedarf selbst auf.
- Trail zeichnet schon im Hintergrund auf (Ortung bei gesperrtem Bildschirm).
- Fotos und Sprachnotizen einer Tour gehen in Trail nur im WLAN, außer der Schalter für
  Mobilfunk ist an.
- Base hält mehrere Konten auf einem Rechner; jedes sieht nur das Eigene.
- Der Nutzer hat den bezahlten Apple-Entwicklerzugang; der Weckruf über Apple ist damit möglich.
- „Teilen“ heißt im Projekt schon zweierlei (Karten im Heimnetz freigeben, Teilstück teilen).
  In der Oberfläche heißt das Neue deshalb **„Senden an …“** und der Bereich **„Nachrichten“**.

## Wege, die in Frage kamen

1. **Postfach im bestehenden Abgleich (gewählt).** Eine Nachricht ist eine neue Eintragsart.
   Der Absender legt sie in sein Konto, der Server legt jedem Mitglied der Unterhaltung eine
   Kopie ins eigene Konto; von dort läuft alles über den vorhandenen Abgleich. Die Regel „jeder
   Eintrag gehört genau einem Konto“ bleibt. Schreiben ohne Netz, mehrere Geräte, „bei mir
   löschen“ und das Nachladen von Dateien gibt es dadurch schon. Preis: jede Nachricht liegt je
   Mitglied einmal in der Datenbank, der ganze Verlauf wandert auf jedes Gerät, und der Server
   muss erstmals in den Inhalt einer Art hineinsehen.
2. **Eigener Nachrichtendienst neben dem Abgleich.** Eigene Tabellen und Schnittstellen, nur
   Konten und Dateiablage geteilt. Sauber getrennt, alte Verläufe ließen sich nachladen. Preis:
   ein zweiter Abgleich mit eigener Warteschlange und eigenen Fehlerfällen in Rust, Base, Trail.
3. **Fertiger Chat-Server (Matrix o. ä.) daneben.** Verworfen: zweiter Dienst, zweite
   Kontenverwaltung, Touren und Routen als Anhang passen nicht.

Der Nutzer hat Weg 1 gewählt (2026-12-11). Der Live-Standort läuft in jedem Fall getrennt über
eine kleine eigene Schnittstelle, weil er flüchtig ist.

## Entwurf

### Überblick

```
  Trail (A)                    Server                         Trail / Base (B)
 ┌───────────┐  Abgleich  ┌──────────────────────┐  Abgleich  ┌───────────┐
 │ Nachricht │ ─────────▶ │ Einträge von A       │            │           │
 │ schreiben │            │   └─ verteilen ──▶ Einträge von B │ ─────────▶│ Nachricht │
 └───────────┘            │ Dateien: einmal auf der Platte    │           └───────────┘
       │  Position melden │ Live-Standorte (nur im Speicher)  │ Positionen holen │
       └────────────────▶ │                      │ ◀──────────────────────┘
                          │ Weckruf ─▶ Apple ─▶ iPhone von B (Meilenstein 5)
                          └──────────────────────┘
```

### Kontakte

`GET /api/v1/users` (angemeldet): Kennung und Anzeigename aller nicht gesperrten Konten. Die
Apps merken sich die Liste je Konto, damit Gespräche auch ohne Netz Namen zeigen, und holen sie
bei jeder Runde neu, wenn sie sich geändert hat.

### Unterhaltungen

- Der Server bekommt die Tabellen `chats` und `chat_members`.
- Ein Zweiergespräch hat eine **berechnete Kennung**: UUIDv5 aus den beiden sortierten
  Nutzerkennungen. So landen zwei Leute, die sich ohne Netz gleichzeitig zum ersten Mal
  schreiben, im selben Gespräch. Der Server legt es mit der ersten Nachricht an.
- Gruppen bekämen später eine zufällige Kennung und eine eigene Anfrage zum Anlegen.

### Neue Eintragsarten

| Art | Inhalt | Dateien |
|---|---|---|
| `message` | `chat`, `from`, `peer` (der andere, nur im Zweiergespräch), `sent_at_ms`, `server_at_ms` (setzt der Server), `text`, `attachment` | je nach Anhang |
| `message_part` | ein Foto oder eine Notiz einer geteilten Tour; `parent` ist die Nachricht; Inhalt wie bei `media` | `file` |
| `chat_state` | Kennung = Kennung der Unterhaltung; `read_until_ms` (in Serverzeit, siehe unten) | – |

Anhänge (`attachment.type`):

| Typ | Inhalt | Dateien der Nachricht |
|---|---|---|
| `image` | Breite, Höhe | `file`: das Bild, verkleinert oder in voller Auflösung |
| `point` | Breite, Länge, Name, optional Adresszeile | – |
| `route` | Name, Profil, Distanz, Aufstieg | `plan`: dieselbe Plan-Datei wie am Routen-Eintrag |
| `tour` | Name, Aktivität, Zeiten, Statistik, Abschnitte, Zahl der Teile | `points`: dieselbe Punkte-Datei wie am Track |
| `live` | `share` (Kennung dieses Sendens), `begins` (Beginn oder Ende), `until_ms`; nie ein Ort | – |

- Text höchstens 4000 Zeichen. Eine Nachricht hat Text, Anhang oder beides.
- Ein Bild wird vor dem Senden auf höchstens 2048 px an der langen Kante verkleinert (JPEG),
  außer der Schalter **„Bilder in voller Auflösung senden“** ist an (Wunsch des Nutzers
  2026-12-11). Der Schalter steht in Trail bei „Konto“ und in Base in den Einstellungen, gilt
  je Gerät und ist voreingestellt aus. Mit ihm geht die Datei unverändert hinaus.
- Ein Bild im Gespräch geht **immer** sofort, auch über Mobilfunk und auch in voller Auflösung;
  am Schalter steht der Hinweis auf den höheren Datenverbrauch.
- Fotos und Sprachnotizen einer geteilten Tour (`message_part`) behalten ihre volle Größe und
  folgen dem vorhandenen Schalter für Mobilfunk.
- **Reihenfolge und „ungelesen“ richten sich nach der Uhr des Servers, nicht der Geräte.** Der
  Server setzt beim Annehmen `server_at_ms` in alle Kopien, auch in die des Absenders; der
  bekommt seinen Stand mit der nächsten Runde zurück (ein übernommener Stand ist keine
  Änderung). Sortiert wird nach `server_at_ms`, bei Gleichstand nach der Kennung; eine noch
  nicht angenommene eigene Nachricht steht am Ende. Angezeigt wird die Uhrzeit `sent_at_ms`.
  So erscheint eine ohne Netz geschriebene Nachricht unten und als ungelesen, wenn sie ankommt,
  und eine falsch gehende Geräteuhr verschiebt nichts.

### Was der Server mit diesen Arten tut

Für alle anderen Arten bleibt alles, wie es ist. Für `message` und `message_part` gilt:

1. **Prüfen.** `server_at_ms` aus der Sendung wird verworfen. `from` muss der Aufrufer sein. Ist die Unterhaltung unbekannt, muss `chat` die
   berechnete Kennung aus `from` und `peer` sein und `peer` ein nicht gesperrtes Konto; dann
   legt der Server sie an. Ist sie bekannt, muss der Aufrufer Mitglied sein. Ein
   `message_part` braucht eine eigene Nachricht des Aufrufers als `parent`. Sonst: abgelehnt
   mit Grund; die App zeigt die Nachricht als „nicht gesendet“.
2. **Verteilen.** Der Server setzt `server_at_ms` auf seine Uhr (nie kleiner als der größte
   Wert, den die Unterhaltung schon hat). In derselben Transaktion bekommt jedes andere Mitglied eine Kopie mit
   derselben Kennung und demselben Inhalt in sein Konto, mit der nächsten Nummer *seines*
   Zählers. Eine wiederholte Sendung desselben Eintrags verteilt nicht noch einmal.
3. **Unveränderlich.** Nach der Annahme nimmt der Server für diese Kennung nur noch eine
   Löschung der **eigenen** Kopie an. Sie wird nicht verteilt. Jede andere Änderung beantwortet
   er mit „überholt“ und seinem Stand.
4. **Dateien.** Sobald eine Datei des Absenders vollständig ist, steht sie auch den Empfängern
   zur Verfügung, deren Kopien sie nennen – ohne zweite Kopie auf der Platte. Die
   Aufräumregel (30 Tage nach Löschung, wenn kein Eintrag des Nutzers sie braucht) gilt je
   Nutzer weiter. „Inhalt vor Datei“ gilt wie bisher: Die Nachricht erscheint sofort, das Bild
   folgt.
5. **Gesperrte Konten** bekommen nichts verteilt; an sie lässt sich nichts senden.

6. **Gelöscht, aber noch nicht hochgeladen.** Löscht der Absender seine Kopie, bevor ihre
   Dateien am Server sind, bleibt die Pflicht zum Hochladen auf seinem Gerät bestehen: Das
   Gerät behält die Datei, lädt sie hoch, und der Server nimmt sie für die Empfänger an, obwohl
   kein lebender Eintrag des Absenders sie mehr nennt. Erst danach gibt das Gerät sie frei.
   „Bei mir löschen“ nimmt dem Empfänger also nichts weg. Bekannte Grenze: Wird das Gerät des
   Absenders vorher abgemeldet oder geht verloren, bleibt beim Empfänger „noch nicht
   angekommen“ stehen; er kann die Nachricht löschen.

`chat_state` ist ein gewöhnlicher Eintrag des eigenen Kontos: die spätere Änderung gewinnt. Die
Apps setzen `read_until_ms` nur herauf, nie herunter.

**Schneller als 60 s:** `GET /sync/changes` bekommt den Parameter `wait=<Sekunden>`. Gibt es
nichts Neues, hält der Server die Anfrage so lange offen und antwortet, sobald für dieses Konto
etwas ankommt. Base nutzt das, solange ein Konto angemeldet ist, Trail, solange die App im
Vordergrund ist. Damit kommt eine Nachricht bei offener App nach etwa einer Sekunde an.

### In den Apps

- `core-storage`: neue Tabellen für Kontakte, Unterhaltungen, Nachrichten, Teile und Lesestand,
  je Besitzer; eine Migration, die nur ergänzt.
- `core-sync` / `core-app`: die drei Arten im Lager; das Verkleinern von Bildern; Senden,
  Lesestand setzen, bei sich löschen, „Unterhaltung leeren“ (löscht alle eigenen Kopien),
  Übernehmen. `core-ffi` reicht es an Trail.
- Eine App-Version, die die neuen Arten lernt, setzt den Abgleich-Zeiger des Kontos zurück
  (bekannte Regel) und hebt `SYNC_LEVEL` an. Ältere Versionen und Sky überspringen die Arten.
- Ungelesen ist, was von anderen kommt und dessen `server_at_ms` größer als `read_until_ms`
  ist. Ist das Gespräch sichtbar offen, rückt der Lesestand auf das größte gezeigte
  `server_at_ms` vor.
- **Trail hält:** Texte, Bilder und Kartenpunkte immer; Punkte- und Plan-Dateien, wenn die
  Vorschau geöffnet wird; Teile einer Tour nach dem Schalter für Mobilfunk. **Base hält alles.**

**Übernehmen**

- Route: neue Route des Empfängers mit neuer Kennung, aus der Plan-Datei.
- Tour: neuer Track mit neuer Kennung und neuen Kennungen für Abschnitte und Teile; die Teile
  werden zu gewöhnlichen Fotos und Notizen der Tour. Fehlen noch Dateien, übernimmt die App,
  was da ist, und sagt, was fehlt; ein zweites „Übernehmen“ derselben Nachricht ergänzt, statt
  zu verdoppeln.
- Die Kopie merkt sich „übernommen von <Name>“. Eine übernommene Tour **zählt nicht** in
  Statistik und Rekorden, bis der Nutzer an der Tour „zählt in meiner Statistik“ einschaltet
  (für den Fall, dass man sie zusammen gegangen ist und selbst nicht aufgezeichnet hat).

**Oberfläche** (Skizze; das genaue Aussehen wird vor jedem Oberflächen-Meilenstein als Mockup
gezeigt)

```
 Nachrichten                      │  Anna
 ───────────────────────────────  │  ─────────────────────────────────────
 ● Anna        Bin am Parkplatz   │               Wo treffen wir uns?  14:02
   Jonas       📍 Hütte           │  ┌───────────────────────┐
                                  │  │ 📍 Parkplatz Sutten   │  14:03
                                  │  │ [Auf Karte] [Route hierher]
                                  │  └───────────────────────┘
                                  │  ┌───────────────────────┐
                                  │  │ Tour: Risserkogel     │  14:10
                                  │  │ 12,4 km · 980 hm · 6 Fotos
                                  │  │ [Ansehen] [Übernehmen]│
                                  │  └───────────────────────┘
                                  │  [+]  Nachricht …               [Senden]
```

- Base: neuer Bereich „Nachrichten“ mit Liste links und Gespräch rechts; Zähler für Ungelesenes
  am Bereich; Systembenachrichtigung, wenn das Fenster nicht im Vordergrund ist.
- Trail: Liste der Gespräche und Gespräch als eigene Ansicht; Zähler am Einstieg; ein Hinweis
  in der App, wenn bei offener App etwas ankommt.
- „+“ im Gespräch: Foto (Kamera oder Auswahl), mein Standort jetzt, Punkt von der Karte, Tour,
  Route.
- „Senden an …“ an den Stellen, an denen die Dinge ohnehin stehen: Tour, Route, Suchtreffer,
  langer Druck auf die Karte, Foto in einer Tour. Beim Senden einer Tour steht „mit Fotos und
  Notizen“ (voreingestellt an).
- „Ansehen“ zeigt Tour oder Route auf der Karte, ohne sie zu übernehmen.
- Eine noch nicht gesendete Nachricht ist als wartend erkennbar, eine abgelehnte als „nicht
  gesendet“ mit „Erneut versuchen“ und „Löschen“.

### Live-Standort

Schnittstelle (angemeldet):

| Anfrage | Bedeutung |
|---|---|
| `PUT /api/v1/live` | eigene Position: `share`, Empfänger, Ort, Genauigkeit, Richtung, Alter (`age_ms`), Rest (`ends_in_s`) |
| `DELETE /api/v1/live?share=<Kennung>` | beenden |
| `GET /api/v1/live` | die Positionen, die andere gerade an mich senden, mit Alter und Rest |

- Der Server hält je Sendendem nur die **letzte** Position, nur im Arbeitsspeicher. Sie
  verfällt nach der gewählten Zeit, beim Beenden, beim Abmelden des sendenden Geräts und spätestens
  12 Stunden nach der letzten Meldung.
  Nach einem Neustart des Servers ist sie weg, bis die nächste Meldung kommt.
- **Senden (nur Trail):** „Live-Standort senden“ → Empfänger wählen (mehrere möglich) → Dauer
  1 h, 4 h oder „bis ich ausschalte“. Die Ortung läuft wie bei einer Aufzeichnung auch im
  Hintergrund, gemeldet wird alle 15 s, wenn man sich mindestens 15 m bewegt hat, sonst jede Minute.
  Positionen werden nicht nachgereicht: ohne Netz zählt die nächste, die durchkommt. Läuft
  zugleich eine Aufzeichnung, bleibt sie unberührt.
- Solange gesendet wird, zeigt Trail das dauerhaft sichtbar an, mit „Beenden“. Nach Ablauf
  endet die Ortung von selbst (wenn keine Aufzeichnung läuft).
- Der Beginn und ein vorzeitiges „Beenden“ gehen als Nachricht (`live`) ins Gespräch jedes
  Empfängers. So erfährt er davon, und später weckt ihn das auch. Läuft die Zeit nur ab, kommt keine
  eigene Nachricht: Der Beginn nennt das Ende schon.
- **Sehen (Trail und Base):** Solange jemand an mich sendet, holt die App die Positionen bei
  sichtbarer Karte etwa alle 15 s. Auf der Karte steht ein benannter Punkt mit dem Alter der
  Position („vor 4 min“); Antippen bietet „Route hierher“. Ohne Netz bleibt der letzte Stand
  mit wachsendem Alter stehen. Im Gespräch steht solange ein fester Knopf am Namen.

### Weckruf über Apple (Meilenstein 5)

- Trail meldet dem Server sein Geräte-Kennzeichen für Apples Benachrichtigungsdienst. Der
  Server bekommt in `server.toml` Schlüssel, Schlüssel-ID, Team-ID und App-Kennung; fehlen sie,
  gibt es keinen Weckruf und sonst ändert sich nichts.
- Verteilt der Server eine Nachricht, schickt er den Trail-Geräten des Empfängers einen
  Weckruf **ohne Inhalt** mit dem festen Text „Neue Nachricht“.
- Eine Erweiterung in Trail versucht beim Eintreffen, die Nachricht durchs VPN zu holen und den
  Text durch „Anna: …“ zu ersetzen. Gelingt das nicht, bleibt „Neue Nachricht“ stehen.
- **Risiko, zuerst als Versuch klären:** ob das iPhone den Tunnel für diese Erweiterung von
  selbst aufbaut. Wenn nicht, bleibt es beim festen Text; der Rest funktioniert trotzdem.
- Apple erfährt: dass und wann dieses Gerät eine Nachricht bekam. Nicht: von wem und was.
- Der Server braucht dafür eine ausgehende Verbindung zu Apple.

## Prüfen

- Server: Verteilen in beide Richtungen, wiederholte Sendung, zwei gleichzeitig begonnene
  Gespräche, spät ankommende Nachricht und falsche Geräteuhr (Reihenfolge, ungelesen),
  Löschen vor dem Hochladen, Nichtmitglied, falsches `from`, gesperrtes Konto, Löschen nur der eigenen Kopie,
  Datei beim Empfänger vor und nach dem Abschluss beim Absender, Aufräumen der Dateien,
  `wait` mit und ohne Neues, Live-Standort nur für Empfänger, Verfall.
- Kern: zwei Konten mit je zwei Geräten gegen den Testserver; ohne Netz schreiben; Lesestand
  über Geräte; Übernehmen von Route und Tour (vollständig, unvollständig, zweimal); Statistik
  mit und ohne „zählt“; alte App-Version trifft neue Arten.
- Base: Selbsttests mit echten Mausereignissen, zwei Konten in einem Base.
- Der Nutzer probiert jeden Meilenstein von Hand, Trail auf dem Gerät. Gerätetests laufen nur
  gegen den echten Server (bekannte Regel). Als zweites Gerät dient Trail im iOS-Simulator auf
  dem Mac mit einem zweiten Konto (Text, Anhänge, Live-Standort mit simulierter Ortung, auch
  der Weckruf). Nur der Versuch zum Tunnel in Meilenstein 5 braucht ein echtes iPhone.

## Meilensteine

Jeder für sich lauffähig; nach jedem anhalten und zeigen.

1. **Server und Text in Base.** Kontakte, Unterhaltungen, Verteilen, `wait`; Kern und Lager;
   Bereich „Nachrichten“ in Base mit Text. Zwei Konten im selben Base können sich schreiben.
2. **Text in Trail.**
3. **Anhänge.** Bild, Kartenpunkt, Route, Tour; Ansehen und Übernehmen; „Senden an …“.
4. **Live-Standort.**
5. **Weckruf über Apple.** Beginnt mit dem Versuch zum Tunnel.

## Dem Bauenden überlassen

- Tabellen und Indizes am Server und in `core-storage`; wie eine Datei ohne zweite Kopie für
  den Empfänger bereitsteht (z. B. harter Link).
- Wie `wait` am Server und im Client umgesetzt ist; der Abstand, in dem Trail im Vordergrund
  neu anfragt, wenn die offene Anfrage abbricht.
- Grenzen für Anfragen (Größe, Häufigkeit) im Rahmen des vorhandenen Begrenzers.
- JPEG-Qualität, Umgang mit HEIC und Ausrichtung beim Verkleinern.
- Wo genau „Nachrichten“ und „Live-Standort senden“ in Trails Aufbau sitzen – als Mockup
  vorschlagen, der Nutzer entscheidet. (Entschieden, siehe „Beim Bauen von Meilenstein 2 ergänzt“,
  Punkt 1, und „Beim Bauen von Meilenstein 4 ergänzt“, Punkt 1.)
- Aufteilung der Meilensteine in Aufgaben.

## Festlegungen von Claude zum Gegenlesen

Vom Nutzer nicht ausdrücklich entschieden:

1. Zweiergespräche haben eine berechnete Kennung; es gibt kein „Gespräch anlegen“.
2. Nachrichten sind unveränderlich; löschen geht nur bei sich selbst, auch für eigene.
3. Der Lesestand ist ein Zeitpunkt je Gespräch, kein Haken je Nachricht; der Absender sieht
   nicht, ob gelesen wurde.
4. Bilder im Gespräch gehen immer sofort, auch über Mobilfunk – auch dann, wenn der Schalter
   „Bilder in voller Auflösung senden“ an ist. Der Schalter gilt je Gerät, voreingestellt aus.
   Fotos einer geteilten Tour bleiben groß und folgen dem Mobilfunk-Schalter.
5. Eine Tour wird voreingestellt mit Fotos und Notizen gesendet, abwählbar.
6. Eine übernommene Tour zählt erst nach Einschalten in der eigenen Statistik.
7. Bei offener App kommen Nachrichten über die offen gehaltene Anfrage (`wait`) statt alle 60 s.
8. Live-Standort: Meldung etwa alle 15 s; Dauer 1 h / 4 h / bis aus; Verfall am Server nach
   12 h ohne Meldung; Beginn und vorzeitiges Ende stehen als Nachricht im Gespräch.
9. Der Weckruf zeigt „Neue Nachricht“ und nur dann Absender und Text, wenn das iPhone sie
   selbst durchs VPN holen kann.
10. Base zeigt eine Systembenachrichtigung, wenn das Fenster nicht im Vordergrund ist.
11. In der Oberfläche heißt es „Senden an …“ und „Nachrichten“, nicht „Teilen“.
12. Nachrichten bleiben, bis man sie löscht; es gibt kein automatisches Aufräumen.
13. Reihenfolge und „ungelesen“ folgen der Uhr des Servers (`server_at_ms`); die gezeigte
    Uhrzeit bleibt die des Absenders. (Aus der Gegenprüfung des Entwurfs.)
14. Löscht der Absender eine Nachricht bei sich, bevor ihr Bild oder ihre Tourfotos hochgeladen
    sind, lädt sein Gerät sie trotzdem noch hoch, damit der Empfänger sie bekommt. (Aus der
    Gegenprüfung.)

## Beim Bauen von Meilenstein 1 ergänzt

Was beim Bauen anders oder genauer entschieden wurde als oben:

1. Der Lesestand hat eine eigene, abgeleitete Kennung je Konto und Gespräch, nicht die des
   Gesprächs – sonst stießen zwei Konten im selben Base zusammen.
2. Die Zeit einer Löschung liegt immer nach der Nachricht, die eines Lesestands immer nach dem
   vorigen. Kommt vom Server ein niedrigerer Lesestand, geht der höhere von hier wieder hinauf.
3. Der Server prüft den Fragenden nach einer wartenden Anfrage noch einmal und weckt wartende
   Anfragen beim Beenden. Das Wecken nach einem Abgeben oder einer fertigen Datei geschieht auch,
   wenn das abgebende Gerät vorher auflegt.
4. Der Wächter gibt nie auf: Eine schnelle leere Antwort, ein Fehler oder eine Meldung, aus der
   keine Runde etwas holt, führen zu wachsenden Pausen (5 s bis 5 min). Abmelden verwirft eine
   offene Anfrage.
5. Ein abgelehnter Lesestand mit einer Uhr in der Zukunft bekommt die Zeit von jetzt; jede andere
   Ablehnung wird erst nach der nächsten Änderung wieder gesendet.
6. Das Ereignis heißt `sync:messages` (wie die anderen mit Doppelpunkt).
7. Base sendet Nachrichten nur an einen Server, der in seinem Status `messages` meldet.
8. In Base: Entwürfe bleiben je Gespräch; eine nie gesendete Nachricht wird ohne Rückfrage
   gelöscht; unter dem Feld steht der Hinweis zu Enter und Umschalt+Enter; in der Leiste heißt der
   Bereich „Nachr.“.
9. Eine abgelehnte Nachricht meldet die Runde wie eine geholte (`sync:messages`); sonst stünde sie
   in Base als „wartend“ da, bis etwas anderes ankommt (im Selbsttest gefunden).
10. Der Server lehnt eine Nachricht ab (`no_recipient`), wenn außer dem Absender kein nicht
    gesperrtes Mitglied bleibt – bei der ersten Nachricht wie in einem bestehenden Gespräch, und
    bevor er etwas speichert. Nach dem Entsperren geht dieselbe Nachricht mit „Erneut versuchen“
    durch. (Zuerst nahm der Server sie im bestehenden Gespräch an und legte sie nur beim Absender
    ab; sie ging dem Empfänger verloren.)
11. „Unterhaltung leeren“ nimmt das Gespräch auch aus der Liste, weil keine Nachricht mehr darin
    ist; schreibt der andere wieder, steht es neu da.
12. Der Selbsttest `OUTDOOR_SELFTEST_MESSAGES` startet seinen Testserver selbst (das
    `zerogrid-server` neben Base, im Datenordner des Tests, auf einem freien Port von
    `127.0.0.1`). Dass der Lesestand beim zweiten Gerät desselben Kontos ankommt, prüft er nicht
    (sein zweites Gerät gehört zu einem anderen Konto); das deckt der Test
    `read_marks_travel_between_own_devices` im Kern ab.
13. Base von Meilenstein 1 speichert eine Nachricht im Format 1 auch mit gesetztem `attachment`
    und zeigt nur ihren Text. Meilenstein 3 muss deshalb für Nachrichten mit Anhang
    `MESSAGE_FORMAT` (oder die Stufe des Abgleichs) erhöhen, damit ein Base von Meilenstein 1 sie
    überspringt, statt eine leere Nachricht zu zeigen.

## Beim Bauen von Meilenstein 2 ergänzt

Was beim Bauen von Trail anders oder genauer entschieden wurde als oben (Plan
`docs/superpowers/plans/2026-12-12-nachrichten-meilenstein-2-trail.md`, Mockup
`design/mockups/trail-messages.html`):

1. **Einstieg** (Entscheidung des Nutzers am Mockup): ein runder Knopf mit Sprechblase und der
   Zahl der ungelesenen rechts über der Karte, über Kamera und Standort-Knopf, wo auch der
   Standort-Knopf steht (Blatt unten und halb, auch bei offener Suche und während einer
   Aufzeichnung). Kein sechster Reiter – „sonst werden es irgendwann zu viele Reiter“. Liste,
   Gespräch und Hinweis wie im Mockup.
2. Die Nachrichten öffnen sich als eigene Seite über dem Blatt (wie Statistik und Packliste),
   nicht im Blatt.
3. Am Telefon macht die Eingabetaste einen Zeilenumbruch; gesendet wird nur mit „Senden“.
4. Der Hinweis „Anna: …“ steht 8 Sekunden, über der Karte und bei ganz hochgezogenem Blatt oben im
   Blatt. Es gibt in diesem Meilenstein keinen Ton und keine Systembenachrichtigung in Trail (die
   kommt mit dem Weckruf). Ausgenommen ist nur das sichtbar offene Gespräch; der Hinweis erscheint
   auch, während eine andere Unterhaltung offen ist oder die App gerade nicht aktiv ist.
5. Gelesen ist ein Gespräch in Trail nur, solange es offen, die Seite vorn und die App aktiv ist;
   beim Zurückkommen rückt der Lesestand nach.
6. Entwürfe bleiben je Gespräch, solange die App läuft; ein Kontowechsel verwirft sie. „Löschen“
   an einer nicht gesendeten Nachricht fragt nicht nach, „Bei mir löschen“ und „Unterhaltung
   leeren“ fragen nach (wie Base).
7. Ein Konto mit Eintrag, aber ohne Zugang („getrennt“) zeigt in den Nachrichten denselben Text
   wie abgemeldet.
8. Ungültige Kennungen aus Swift geben die Fehlercodes `contact_id` bzw. `message_id`.
9. Die Vorschau schneidet nach 60 ganzen Zeichen (ein Emoji bleibt ganz); die Auswahl „Neue
   Nachricht“ zeigt die Konten in der Reihenfolge des Kerns. Base schneidet nach Codepunkten und
   sortiert nach Namen.
10. Für die UI-Tests gibt es den Startschalter `-messageFakes` mit einem Gespräch aus dem
    Arbeitsspeicher; Ankunft, Lesestand und gesperrte Konten werden mit Simulator und iPhone von
    Hand gegen den echten Server geprüft.
11. Wie in Base zeigt ein Gespräch alle seine Nachrichten, ohne Nachladen in Seiten.

## Beim Bauen von Meilenstein 3a ergänzt

Was beim Bauen der Anhänge (Server, Kern, Base) anders oder genauer entschieden wurde als oben (Plan
`docs/superpowers/plans/2026-12-12-nachrichten-meilenstein-3a-anhaenge-base.md`):

1. Meilenstein 3 ist geteilt: 3a Server, Kern und Base, 3b Trail.
2. **Zustellung:** Der Server führt in der Tabelle `deliveries`, welche Datei welcher Absender wem
   schuldet. Beglichen wird nur mit einer vollständigen Datei des Absenders: gleich nach dem
   Abgeben, nach einem fertigen Upload und in einem stündlichen Lauf. Die Datei liegt danach als
   Hardlink auch beim Empfänger (ohne Hardlinks als geprüfte Kopie); das Aufräumen des einen nimmt
   dem anderen nichts.
3. Das Aufräumen löscht keine Datei, auf die noch jemand wartet. Eine Schuld endet auch, wenn der
   Empfänger die Datei schon hat oder nichts Lebendes von ihm sie mehr nennt.
4. **Löschen gleich nach dem Senden:** Das Lager merkt sich, welche Nachrichten in einer Anfrage
   unterwegs waren (`offered`). Wird eine davon gelöscht, behält es ihre Teile und Dateien und lädt
   sie hoch, bis ein vollständiges Holen zeigt, dass der Server die Nachricht nicht hat. Es bleibt
   ein sehr enger Fall: eine abgelaufene Anfrage, die der Server erst nach dem Holen der nächsten
   Runde fertig bearbeitet.
5. **Übernehmen:** Die Kennungen der Kopie sind aus Konto und Nachricht abgeleitet. Zweimal
   übernehmen, auch auf zwei eigenen Geräten, gibt einen Eintrag. Wurde die Kopie gelöscht,
   entsteht sie mit der nächsten Kennung neu.
6. Übernehmen zwei eigene Geräte, bevor sie abgeglichen haben, gilt wie überall die spätere
   Fassung; ein Umbenennen auf dem einen kann dabei verloren gehen.
7. Wird eine Kopie auf einem Gerät gelöscht und auf einem anderen, das davon noch nichts weiß, noch
   einmal übernommen, ist sie wieder da.
8. *(Überholt durch 3b, Punkt 9.)* Was einer unvollständig übernommenen Tour fehlt, merkt sich nur
   der Rechner, auf dem übernommen wurde. Ein anderer zeigt „Übernommen“ ohne „Ergänzen“.
9. *(Überholt durch 3b, Punkt 10.)* Ein Tourpaket, das Trail mit Kopplung direkt an Base sendet,
   nennt keine Herkunft: Die Tour gilt in Base als eigene und zählt.
10. Eine Route ohne Namen heißt nach dem Übernehmen „Route“.
11. Eine Datei, die laut Lager hier ist, aber auf der Platte fehlt, erscheint als „Nicht auf diesem
    Rechner“ (`NotFetched`) und kommt nur auf „Laden“ wieder. An einer übernommenen Tour steht kein
    „Laden“, weil ihre Fotos in der eigenen Kopie liegen.
12. In Base ist der „lange Druck auf die Karte“ ein Klick mit der rechten Maustaste mit kleinem
    Menü; Ziehen mit der rechten Taste dreht die Karte wie bisher.
13. Der Dialog „Senden an …“ bleibt offen, bis das Ergebnis da ist, auch wenn der Bereich wechselt;
    nach einem Fehler stehen Person und Text noch da. Nur ein Kontowechsel schließt ihn gleich.
14. Im Selbsttest verweigert GNOME einem Fenster den Vordergrund, solange der Nutzer in einem
    anderen arbeitet. Der Test blendet sein Fenster dann aus und wieder ein; danach ist es vorn.
15. **Dateien machen Platz:** Eine Runde meldet ihre Nachrichten, bevor sie Dateien überträgt. Wird
    währenddessen eine neue Runde gewünscht, endet sie zwischen zwei Dateien, frühestens nach einer
    fertigen Datei und nach einer Sekunde; die nächste macht sofort weiter. Das gilt für alle Arten,
    auch in Trail.
16. **Falsche Größe:** Ist eine Datei anders groß, als die Nachricht sagt, scheitert nur sie. Der
    Server stellt so eine Datei nicht zu und lehnt Größen über 1 GB ab.

## Beim Bauen von Meilenstein 3b ergänzt

Was beim Bauen der Anhänge in Trail anders oder genauer entschieden wurde als oben (Plan
`docs/superpowers/plans/2026-12-13-nachrichten-meilenstein-3b-anhaenge-trail.md`, Mockup
`design/mockups/trail-attachments.html`). Am Gerät geprüft am 2026-12-13:

1. „Ansehen“ und „Punkt wählen“ haben eine eigene Kartenseite. Hauptkarte, geplante Route,
   Aufzeichnung und Führung bleiben unberührt.
2. Bilder aus Kamera und Auswahl zeigt Trail vor dem Senden noch einmal, weil sich Gesendetes nicht
   zurückholen lässt. Höchstens 10 auf einmal, jedes wird eine eigene Nachricht, der Text geht mit
   dem ersten. Scheitert eines, bleiben es und die folgenden stehen.
3. Bilder, die man im Gespräch aufnimmt, landen weder in „Fotos“ noch in einer laufenden
   Aufzeichnung und tragen keinen Ort.
4. „Mein Standort“ öffnet die Karte mit der Nadel am eigenen Ort; gesendet wird erst mit „Senden“.
   Auch solange der Standort gesucht wird, lässt sich senden, dann als „Kartenpunkt“.
5. „Route hierher“ im Gespräch zeigt den Punkt auf der Hauptkarte mit seiner Karte, statt sofort zu
   planen.
6. Langer Druck auf die Karte (0,5 s) ist in Trail neu und bietet neben „Punkt senden an …“ auch „Route
   hierher“ und „Hierher führen“. Tut er nichts (etwa während der Suche), bleibt das Loslassen ein
   gewöhnlicher Tipp.
7. Punkte und Pläne lädt Trail erst bei „Ansehen“ oder „Übernehmen“ und macht danach von selbst
   weiter, genau einmal. Schließt man das Gespräch oder wechselt das Konto, endet der Wunsch. Läuft
   das Übernehmen schon, wird es fertig, auch wenn das Gespräch zu ist.
8. **Nach dem Verlassen der App** sendet Trail in der Zeit weiter, die iOS gewährt. Der Abgleich macht
   Pause, wenn nach einer Runde 2 Sekunden lang keine neue beginnt. Abgelehntes und Dateien, die auf
   WLAN warten, halten ihn nicht wach, sonst kostete jedes Sperren Akku.
9. **Was einer übernommenen Tour fehlt**, sagt der Kern, also jedes Gerät gleich, auch Base. „Ergänzen“
   zählt nur, was ein erneutes Übernehmen wirklich hinzufügte. Ein Gerät, das von einem gelöschten Foto
   nie erfahren hat, kann es dabei zurückholen.
10. Das direkte Tourpaket von Trail an Base nennt die Herkunft. Hat Base die Tour schon, bleibt dort
    alles, wie es ist.
11. Ein verkleinertes Bild geht ganz ohne Metadaten hinaus; Trail entfernt auch die, die iOS selbst in
    jedes JPEG schreibt. In voller Auflösung geht jede Art von Datei unverändert, auch ProRAW (DNG),
    TIFF und GIF, die Base nicht zeigen kann.
12. Ein Bild, dessen Datei hier, aber unlesbar ist, bietet kein „Laden“ an: Noch einmal laden macht es
    nicht besser.
13. **Entscheidungen des Nutzers am Mockup** (2026-12-13): ein ✕ an jedem Bild vor dem Senden; der Name
    des Punkts fällt auf „Kartenpunkt“ zurück, wenn der Standort nicht bekannt ist oder die Karte von
    ihm weg geschoben wurde (außer man hat einen Namen getippt); „Senden an …“ als zweite Zeile an der
    Route; der Hinweis „Höchstens 10 auf einmal: hier sind die ersten 10.“ Dunkel bleibt, wie es ist.
14. **Helles Aussehen** (Entscheidung des Nutzers, 2026-12-13): Ränder und Kacheln waren zu schwach. Das
    helle Aussehen von Trail **und Sky** hat kräftigere Ränder, dunklere Kacheln und dunkleres Grau;
    das Grün ist etwas dunkler, damit es auf allen Flächen lesbar ist.
15. Das Zeichen von „Senden an …“ ist eine einfache Sprechblase (`bubble.left`) statt der mit Pfeil im
    Mockup; Apples Zeichen mit Pfeil ist vermutlich seiner Nachrichten-App vorbehalten.
16. Für die UI-Tests gibt es `-messageAttachmentFakes` und `-accountFake`.
17. **Aus dem Gerätetest:** Beim Wählen eines Punkts wählt auch ein Tipp auf die Karte die Stelle. Der
    Ausschnitt einer Tour richtet sich nach ihrer Linie; Fotos weit daneben zählen nur, wenn es keine
    Linie gibt.

## Beim Bauen von Meilenstein 4 ergänzt

Was beim Bauen des Live-Standorts anders oder genauer entschieden wurde als oben (Plan
`docs/superpowers/plans/2026-12-14-nachrichten-meilenstein-4-live-standort.md`, Mockup
`design/mockups/live-location.html`). Am Gerät noch nicht geprüft:

1. **Entscheidungen des Nutzers am Mockup** (2026-12-14):
   - Eingeschaltet wird im „+“ des Gesprächs und über eine Zeile ganz oben in „Nachrichten“.
   - Die Leiste mit „Beenden“ steht ganz oben, über der Suche, und auf jeder Seite, die die Karte
     verdeckt. Ausgenommen sind nur Kamera, QR-Scanner und Rückfragen.
   - Im Gespräch gibt es **keine Karte** mit Knöpfen. Solange der andere sendet, steht ein fester Knopf an
     seinem Namen, der nicht mitrollt und auf die Karte führt; danach ist er weg.
   - Beginn und Ende sind leise Zeilen in der Mitte: „Kim: Live-Standort gestartet · 14:30, bis 15:30“,
     „Kim: Live-Standort beendet · 15:12“, eigene mit „Du:“.
2. **Ablauf ohne Nachricht:** Läuft die Zeit ab, kommt keine Nachricht. Das iPhone ist dann meist gesperrt,
   und der Abgleich ruht. Nur wer vorher beendet, schickt eine.
3. **Nur Zeitspannen:** Zwischen Gerät und Server reisen Alter und Rest, keine Uhrzeiten. Das Ende misst das
   Gerät an seiner Uhr und zugleich an einer, die niemand verstellt; was zuerst kommt, gilt. Die Nachricht
   vom Beginn nennt zwar eine Uhrzeit; beim Empfänger zählt davon nur die Dauer (höchstens 24 Stunden), ab
   dem Zeitpunkt, zu dem der Server die Nachricht angenommen hat.
4. **Einschalten braucht den Server,** sonst beginnt nichts. Danach darf das Netz ausfallen. Ein Ende ohne
   Netz gilt hier sofort; der Server erfährt es nachträglich, auch nach einem Neustart der App. Bis dahin
   hält Trail die Zeit, die iOS im Hintergrund gewährt, und zeigt nach etwa 3 Sekunden statt der Leiste
   „Beendet. Deine letzte Position ist noch sichtbar, bis wieder Netz da ist.“, ohne Knopf. Die Ortung ist
   dabei aus.
5. **Kennung `share`:** Jedes Einschalten bekommt eine neue. Der Server merkt sich die letzten 16 beendeten
   je Konto und lehnt späte Meldungen ab (`live_ended`). So taucht ein beendeter Punkt nicht wieder auf, und
   von zwei Geräten eines Kontos gewinnt das zuletzt eingeschaltete.
6. **Niemand mehr da:** Sind alle Empfänger gesperrt oder weg, endet das Senden am Server und in Trail
   (`no_recipient`), ohne Nachricht.
7. **App beendet:** Wird Trail beim Senden weggewischt, meldet es nichts mehr. Beim nächsten Öffnen geht es
   sichtbar weiter, wenn die Zeit noch nicht um ist. Gespeichert sind Empfänger, Ende und ungefähr die Zeit
   der letzten angenommenen Meldung, nie ein Ort.
8. **Abmelden** beendet das Senden, schickt aber keine Nachricht „beendet“ mehr hinaus. Beim Empfänger
   bleibt der Knopf bis zum genannten Ende als „Noch keine Position“ stehen. Ohne Netz bleibt auch die letzte
   Position bis dahin am Server.
9. **Ortung:** etwa 10 m genau, solange nichts anderes eine bessere braucht. Die Karte zählt dafür nur, wenn
   sie zu sehen ist. In einer Rast der Aufzeichnung hält die Drosselung die Meldungen nicht auf. Die Ortung
   beginnt schon mit dem Tipp auf „Senden“, weil iOS sie bei gesperrtem iPhone nicht mehr starten lässt.
10. **Fragen nach den anderen:** nur bei sichtbarer Karte bzw. sichtbarem Fenster; alle 15 s, solange jemand
    sendet, sonst alle 2 min. Eine Nachricht vom Beginn oder Ende löst die Frage sofort aus.
11. Ab 5 Minuten Alter sind Punkt und Knopf blasser.
12. „Auf Karte“ am Namen zeigt in Trail die Hauptkarte, nicht die Kartenseite der Anhänge: Der Punkt bewegt
    sich und steht dort ohnehin. An seiner Karte fehlt „Punkt senden an …“.
13. „Beenden“ fragt nicht nach. Voreingestellt ist 1 Stunde. „Abbrechen“, während das Einschalten läuft,
    beendet auch, was vorher lief.
14. Kein neues Schema (Apps 16, Server 4), keine neue Stufe des Abgleichs, Nachrichten bleiben im Format 2.
    Ein Trail oder Base von Meilenstein 3 zeigt Beginn und Ende als „Anhang“, den es nicht zeigen kann. Ein
    Server von Meilenstein 3 lehnt solche Nachrichten ab; Trail sendet den Live-Standort deshalb nur an einen
    Server, der `live` meldet.
15. Für die UI-Tests gibt es `-liveFakes`. Der Selbsttest `OUTDOOR_SELFTEST_MESSAGES` prüft die Anzeige in
    Base; das Senden übernimmt darin ein zweites Gerät.
16. **12 Stunden ohne angenommene Meldung** beenden das Senden, mit oder ohne gewähltes Ende, am Server und in
    Trail (`silent`), ohne Nachricht: „Dein Live-Standort ist beendet: 12 Stunden lang konnte nichts gesendet
    werden.“ Sonst liefe die Ortung ohne Grenze weiter, oder ein alter Live-Standort lebte nach Tagen
    wieder auf.
17. **Gesperrtes Konto:** Wer gesperrt ist, sieht keine Punkte mehr. Sendet er selbst, zeigt der Server seine
    Position nicht; in Trail bleibt die Leiste rot umrandet stehen, weil sich das Sperren aufheben lässt.

## Offene Punkte für später

- Gruppen; „für alle löschen“; Weckruf für Android.
- In der Liste „Tour …“ beim Senden zeigen, wie viele Fotos, Textnotizen und Sprachnotizen eine Tour
  hat (Wunsch aus dem Gerätetest von 3b).
- Packlisten-Module als Vorlage senden (Format ist in `2026-12-11-packlisten-design.md` vorgedacht).
- Konten aus den Apps anlegen; ein einfacher Weg, einem neuen Nutzer VPN und Konto zu geben.
- Vergleich von Statistiken zwischen Personen.
