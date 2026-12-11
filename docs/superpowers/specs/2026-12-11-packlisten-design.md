# Packlisten in Base und Trail

Stand: 2026-12-11 · vom Nutzer freigegeben

## Worum es geht

Der Nutzer will, dass die App ihm zu einer geplanten Route die passende Packliste
zusammenstellt. Er pflegt dazu einmal seine eigene Ausrüstung und klickt daraus Module zusammen
(„MTB“, „Skitour“, „Zelt“). Zu einer Route nimmt die App die Sportarten aus den Teilstücken,
der Nutzer gibt an, ob es eine Tages- oder Mehrtagestour ist und ob er im Zelt schläft, und die
App vereinigt die passenden Module zu einer Liste. Beispiel des Nutzers: Bike & Ski im Frühjahr
ergibt eine Liste mit MTB- und Skitouren-Ausrüstung, die Regenjacke steht nur einmal darin.

Beim Packen hakt er ab. Die Liste zeigt ihr Gewicht und sagt, welche Gegenstände mangels
Gewichtsangabe nicht mitgerechnet sind.

Der Wunsch stand lange auf der Liste und ging hinter laufender Arbeit unter. Er gehört zur
Tourenplanung, deshalb Base und Trail. Sky ist Flugcomputer und Vario und bekommt nichts davon.

## Ziele

- Jedes Konto hat seine eigene Ausrüstung: Gegenstände mit Name, grober Kategorie, optionalem
  Gewicht.
- Jedes Konto hat seine eigenen Module: benannte Auswahl von Gegenständen mit Bedingungen, wann
  das Modul greift. Die App gibt die Struktur vor, aber keinen Inhalt: keine voreingestellten
  Gegenstände, Module oder Listen.
- Zu jeder gespeicherten Route gibt es höchstens eine Packliste. Sie entsteht aus den Sportarten
  der Route, den Angaben des Nutzers (Dauer, Zelt) und der höchsten Höhe der Route.
- Ein Gegenstand steht in einer Liste genau einmal, auch wenn mehrere Module ihn enthalten.
- Der Nutzer kann je Liste Sportarten und Module von Hand ein- und ausschalten, einzelne
  Gegenstände streichen und einzelne dazunehmen.
- Abhaken beim Packen, Haken zurücksetzen für die nächste Fahrt derselben Route.
- Gewicht der Liste, mit Angabe der Gegenstände ohne Gewicht.
- Ausrüstung, Module und Packlisten lassen sich in Base und in Trail vollständig anlegen und
  ändern (Trail auch ohne Netz) und gleichen sich über das Konto ab.

## Nicht-Ziele

- Sky.
- Teilen zwischen Nutzern. Nur mitgedacht, siehe „Teilen, später“.
- Jahreszeit oder Datum auswerten. Entscheidung des Nutzers 2026-12-11: das konkrete Wetter
  zählt mehr; dafür gibt es Module, die man von Hand anhakt.
- Skitour, Gleitschirm oder andere Sportarten aus der Route erkennen, die die Planung nicht
  kennt. Skitour ist eine Sportart zum Anhaken (Entscheidung des Nutzers 2026-12-11).
- Mengen je Tag rechnen (Socken × Tage). Die Zahl der Tage ist beim Bikepacking nicht bekannt.
- Packliste ohne gespeicherte Route. Der Nutzer will sie an der geplanten Route.
- Packlisten für aufgezeichnete Touren.
- Eigene Kategorien, Fotos von Gegenständen, Drucken oder Export der Liste.
- Die Packliste beim Weitergeben einer Route im Heimnetz (`core-share`) mitgeben.
- Etappen der Route auswerten. Die Dauer kommt allein aus der Angabe des Nutzers.

## Was auf keinen Fall passieren darf

- Ein Gegenstand steht doppelt in einer Liste.
- Das Gewicht sieht vollständig aus, obwohl Gegenstände ohne Gewicht fehlen.
- Eine Änderung an einem Modul oder Gegenstand löscht Haken oder Handänderungen bestehender
  Listen.
- Ein Konto sieht Ausrüstung, Module oder Listen eines anderen Kontos auf demselben Gerät.
- Der Abgleich verliert einen Gegenstand, weil auf dem anderen Gerät ein *anderer* Gegenstand
  geändert wurde.
- Ein Haken ändert die Route (ihr `rev`), oder eine Routenänderung setzt die Packliste zurück.
- Eine Liste, die auf einen gelöschten Gegenstand oder ein gelöschtes Modul zeigt, lässt sich
  nicht mehr öffnen.

## Wege, die in Frage kamen

1. **Die Liste wird bei jedem Öffnen frisch berechnet (gewählt, Nutzer 2026-12-11).**
   Gespeichert sind an der Route nur die Angaben des Nutzers, die Haken und die Handänderungen;
   die Gegenstände kommen beim Öffnen aus den Modulen. Eine Moduländerung oder ein
   nachgetragenes Gewicht stimmt sofort in allen Listen, Haken und Handänderungen bleiben.
   Folge, vom Nutzer gesehen: eine Liste, die gerade gepackt wird, ändert sich mit, neue
   Gegenstände erscheinen ohne Haken. Gewählt, weil die Ausrüstung am Anfang ständig wächst.
2. **Die Liste wird einmal erzeugt und eingefroren.** Bleibt genau wie erzeugt; spätere
   Moduländerungen kommen erst mit „neu erzeugen“ an, und dabei gehen Haken und Handänderungen
   verloren oder brauchen ein aufwendiges Zusammenführen.
3. **Alles in der Route ablegen (`plan_json`).** Keine neue Objektart, aber jeder Haken ändert
   die Route; ein Haken in Trail kann beim Abgleich eine Routenänderung in Base überschreiben
   (es gewinnt je Eintrag die spätere Änderung). Verworfen.

## Die drei Dinge

### Gegenstand

- Name (Pflicht), Kategorie (Pflicht), Gewicht in Gramm je Stück (optional), „trage ich am
  Körper“ (Schalter, Vorschlag von Claude, vom Nutzer nicht widersprochen).
- Kategorien sind fest (Entscheidung von Claude, vom Nutzer bestätigt): Bekleidung, Schuhe,
  Schutz & Sicherheit, Sportgerät, Werkzeug & Ersatzteile, Technik, Übernachtung, Verpflegung,
  Sonstiges. In dieser Reihenfolge ist die Packliste gruppiert.
- Löschen entfernt den Gegenstand aus der Ausrüstung; Module und Listen, die ihn noch nennen,
  überspringen ihn stillschweigend.

### Modul

- Name und eine Liste von Gegenständen, jeder mit einer Anzahl (Vorgabe 1; „2 × Schlauch“).
- Bedingungen, alle optional, alle gesetzten müssen zutreffen (Entscheidung von Claude; so geht
  auch „Bikepacking-Taschen: MTB und Mehrtagestour“):
  - **Sportarten:** eine oder mehrere; trifft zu, wenn eine davon in der Liste aktiv ist.
  - **Dauer:** egal / Mehrtagestour / Mehrtagestour mit Zelt.
  - **Höhe:** „ab … m“; trifft zu, wenn der höchste Punkt der Route (`total.max_ele_m`)
    mindestens so hoch ist. Hat die Route keine Höhen, trifft sie nicht zu.
  - **Nur von Hand:** das Modul greift nie von selbst (Zusatzmodule wie „Kälte“, „Regen“,
    „Fotoausrüstung“). Schließt die anderen Bedingungen aus.
- Ein Modul ohne Bedingung greift immer („Basis“).
- Die Sportarten, auf die ein Modul sich beziehen kann: Rennrad, Trekkingrad, MTB, Longboard,
  Wandern, Skitour. Das sind die Planungsprofile ohne Auto und Manuell, plus Skitour. Eigene
  Liste für die Packlisten, weder `Profile` noch `Activity` (Entscheidung von Claude: keine der
  beiden passt, und keine soll wegen der Packlisten wachsen). Gleitschirm für Hike & Fly ist
  ein Modul „nur von Hand“.

### Packliste

Hängt an genau einer gespeicherten Route. Gespeichert wird nur:

- Dauer: Tagestour / Mehrtagestour / Mehrtagestour mit Zelt. Vorgabe Tagestour.
- Sportarten von Hand: je Sportart „an“ oder „aus“, sonst gilt die Route. Aus der Route kommen
  die Profile der Teilstücke; Auto und Manuell liefern keine Sportart.
- Module von Hand: je Modul „an“ oder „aus“, sonst gelten seine Bedingungen. Ein Modul „nur von
  Hand“ ist aus, bis es angehakt wird.
- Gestrichene Gegenstände, hinzugenommene Gegenstände (aus der Ausrüstung, mit Anzahl).
- Abgehakte Gegenstände.

Eine Handangabe ist nur gespeichert, solange sie vom Automatischen abweicht (Entscheidung von
Claude): Wer ein Kästchen wieder auf den Wert klickt, den Route oder Bedingungen ohnehin
ergeben, löscht die Handangabe. Es gibt deshalb keine Markierung „von Hand“ und kein
Zurücksetzen.

Die Packliste entsteht mit der ersten Änderung (Dauer, Sportart, Modul, Haken, streichen,
hinzunehmen), nicht schon beim Öffnen; eine nur angesehene Route taucht in Trails Reiter
„Packen“ nicht auf. „Packliste entfernen“ löscht sie, die Route bleibt (Entscheidung von
Claude).

Ändert sich die Route (anderes Profil auf einem Teilstück, höherer Punkt), ändert sich die Liste
mit; was der Nutzer von Hand gesetzt hat, bleibt gesetzt. Wird die Route gelöscht, ist die
Packliste mit weg.

### Zusammenstellen

Eine reine Funktion im gemeinsamen Rust-Teil: Route (Profile, höchster Punkt), gespeicherte
Angaben, Module, Ausrüstung hinein; fertige Liste heraus. Base und Trail zeigen nur an.

1. Aktive Sportarten = die der Route, überschrieben durch die Handangaben.
2. Aktive Module = alle, deren Bedingungen zutreffen, überschrieben durch die Handangaben.
3. Gegenstände = Vereinigung der aktiven Module. Steht ein Gegenstand in mehreren, gilt die
   größte Anzahl, nicht die Summe (Entscheidung von Claude: zwei Module mit je einer Regenjacke
   meinen dieselbe Jacke).
4. Gestrichene weg, hinzugenommene dazu (auch hier größte Anzahl).
5. Gruppiert nach Kategorie, darin nach Name. Jeder Gegenstand nennt die Module, aus denen er
   kommt, oder „von Hand“.
6. Gewicht: Stückgewicht × Anzahl. **Rucksackgewicht** = alles ohne „am Körper“,
   **Gesamtgewicht** = alles. Gegenstände ohne Gewicht zählen nicht und werden namentlich
   genannt („ohne: Schlauch, Stirnlampe“); sind es viele, die ersten und „und 5 weitere“, die
   ganze Liste auf Klick.
7. „x von y gepackt“ zählt Gegenstände, nicht Stücke.

Haken auf Gegenständen, die gerade nicht in der Liste stehen, bleiben gespeichert und zählen
nicht; kommt der Gegenstand wieder herein, ist er wieder abgehakt.

## Was der Nutzer sieht

Skizze, in Base und Trail gleich aufgebaut:

```
Packliste · Bike & Ski Karwendel
Sport:  [x] MTB  [x] Skitour  [ ] Wandern  …
Dauer:  ( ) Tagestour  (•) Mehrtagestour   [ ] mit Zelt
Module: [x] Basis  [x] MTB  [x] Skitour  [x] Kälte  [ ] Regen  [ ] Über 2000 m
────────────────────────────────────────
Bekleidung
 [x] Regenjacke            310 g   Basis
 [ ] Daunenjacke           420 g   Kälte
Technik
 [ ] LVS-Gerät             210 g   Skitour
 [ ] 2 × Schlauch            –     MTB
────────────────────────────────────────
Rucksack 7,4 kg · gesamt 9,1 kg · ohne: Schlauch, Stirnlampe
3 von 28 gepackt                         [Haken zurücksetzen]
```

- Sportarten, die die Route liefert, sind vorbelegt; alle sechs lassen sich anhaken.
- In der Zeile „Module“ stehen alle Module des Kontos; die von selbst greifenden sind
  angehakt. Man sieht also, warum etwas in der Liste steht, und kann es abwählen.
- Am Gegenstand: abhaken, „aus dieser Liste streichen“. Unter der Liste: „Gegenstand
  hinzufügen“ (aus der Ausrüstung wählen oder gleich neu anlegen), „Gestrichene zeigen“ zum
  Zurückholen und „Packliste entfernen“.
- Hat das Konto noch keine Module, erklärt die Packliste in zwei Sätzen, dass man zuerst
  Ausrüstung und Module anlegt, und führt dorthin.

### Wo es sitzt (vom Nutzer bestätigt 2026-12-11)

- **Base:** neuer Eintrag „Ausrüstung“ in der Symbolleiste (nach „Statistik“) mit den Reitern
  „Gegenstände“ und „Module“. An der gespeicherten Route im Bereich „Route planen“ ein Knopf
  „Packliste“, der sie als Unterseite öffnet.
- **Trail:** fünfter Reiter „Packen“. Oben die Routen, die eine Packliste haben, mit Stand
  („3 von 28“); darunter die Zugänge „Ausrüstung“ und „Module“. Zusätzlich ein Knopf
  „Packliste“ an der Route im Reiter „Routen“.
- In der Ausrüstung zeigt jeder Gegenstand, in wie vielen Modulen er steckt; im Modul sein
  Gewicht als Summe (mit demselben „ohne …“-Hinweis).

## Speichern und Abgleich

- Schema 14, nur neue Tabellen, bestehende Daten bleiben unberührt: `gear`, `pack_modules`,
  `pack_lists`. Jede mit `owner`, `rev`, `server_rev`, `deleted_at` wie `routes` (ohne
  `synced_rev`: das heißt bei Routen „vom Desktop übernommen“ und hat hier keine Bedeutung).
  Die Gegenstände eines Moduls und die Angaben einer Packliste liegen als JSON in der Zeile.
  `pack_lists` hat die Route als Schlüssel-Bezug, eine Liste je Route.
- Ohne Konto (Gerät nie angemeldet) funktioniert alles lokal mit `owner` NULL, wie bei Routen.
- Drei neue Arten im Abgleich: `gear`, `pack_module`, `pack_list` (mit der Route als `parent`).
  Jeder Gegenstand, jedes Modul und jede Liste ist ein eigener Eintrag. Der Server nimmt
  unbekannte Arten schon an (`apps/server/src/items.rs`, `is_name`); er braucht keine Änderung
  und kein neues Ausrollen. `SYNC_LEVEL` steigt auf 4.
- Konfliktregel wie überall: je Eintrag gewinnt die spätere Änderung. Folgen, bewusst
  hingenommen: Wer dasselbe Modul auf zwei Geräten ohne Netz ändert, behält eine der beiden
  Fassungen; wer dieselbe Liste auf zwei Geräten ohne Netz abhakt, behält die Haken eines
  Geräts.
- Reihenfolge egal: Eine Liste, deren Route noch nicht da ist, wird gespeichert und erscheint,
  sobald die Route da ist. Unbekannte Gegenstände in Modulen und Listen werden übersprungen,
  nicht entfernt.
- Löschen einer Route löscht ihre Packliste auch im Abgleich.
- Die Kennung einer Packliste wird fest aus der Kennung der Route abgeleitet (UUID v5), nicht
  gewürfelt und nicht die der Route selbst (der Server lehnt eine Kennung unter zweiter Art
  ab). So legen zwei Geräte ohne Netz für dieselbe Route denselben Eintrag an, und eine
  entfernte und neu begonnene Liste ist wieder derselbe Eintrag.
- Die drei Tabellen kommen in die vorhandene Übernahme besitzerloser Einträge bei der ersten
  Anmeldung (`claim_unowned`) und ins Entfernen eines Kontos.

## Teilen, später

Nichts davon wird jetzt gebaut. Festgehalten, damit die Daten es nicht verbauen: Geteilt würde
ein Modul als Vorlage (Name, Bedingungen, Namen und Kategorien der Gegenstände), ohne Bezug auf
die Ausrüstung des Absenders; der Empfänger ordnet eigene Gegenstände zu. Deshalb haben
Gegenstände und Module je einen Besitzer und eigene Kennungen, und ein Modul nennt Gegenstände
nur über deren Kennung.

## Prüfen

- Das Zusammenstellen als reine Funktion mit Tests: Vereinigung ohne Doppelte, größte Anzahl,
  jede Bedingung einzeln und kombiniert, Handangaben für Sport und Modul in beide Richtungen,
  streichen und hinzunehmen, Gewicht mit und ohne fehlende Angaben, am Körper, gelöschte
  Gegenstände und Module, Route ohne Höhen, Haken auf nicht mehr enthaltenen Gegenständen.
- Speichern und Abgleich wie bei Routen: zwei Geräte gegen den Testserver, getrennte Konten auf
  einem Gerät, Liste vor Route.
- Selbsttests der Oberfläche in Base mit echten Mausereignissen. Der Nutzer probiert jede
  Stufe von Hand, Trail auf dem Gerät.

## Meilensteine

Jeder für sich lauffähig; nach jedem anhalten und zeigen.

1. **Ausrüstung und Module in Base.** Tabellen, Kern, Bereich „Ausrüstung“.
2. **Packliste an der Route in Base.** Zusammenstellen, Unterseite, Abhaken, Gewicht.
3. **Abgleich.** Die drei Arten, `SYNC_LEVEL` 4.
4. **Trail.** Reiter „Packen“ mit allem, was Base kann.

## Dem Bauenden überlassen

- Namen und Aufteilung der Module im Rust-Teil, Form der JSON-Felder, Format-Nummern.
- Genaue Anordnung der Bedienelemente, Symbole, Texte (Deutsch, über die vorhandene
  Übersetzungstabelle), Verhalten bei sehr langen Listen.
- Wie das Bearbeiten eines Moduls aussieht (Gegenstände nach Kategorie anhaken liegt nahe).
- Ob die Bedingung „Höhe“ eine freie Zahl oder feste Stufen anbietet.
- Sortierung der Ausrüstung, Suche darin.
