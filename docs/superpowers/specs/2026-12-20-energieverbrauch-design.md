# Energieverbrauch je Tour in Trail und Base

Stand: 2026-12-20 · vom Nutzer freigegeben

## Worum es geht

Die Frau des Nutzers wünscht sich eine Abschätzung des Energieverbrauchs ihrer Touren. Sie will
sehen, was Alltagswege mit dem Rad und Wanderungen verbrennen: als Motivation und als Teil einer
Ernährungs- und Gewichtsbilanz. Es geht nicht um Leistungssport. Der Nutzer will die Zahl für
seine eigenen Touren (Wandern, MTB, Skitour, Rad) ebenfalls sehen.

Gerechnet wird aus den Körperdaten der Person (Geschlecht, Alter, Gewicht, Größe), der Sportart,
dem Verlauf der Tour (Tempo, Steigung) und einem Zusatzgewicht (Rucksack, Taschen, Einkauf).
Ausgegeben wird in kcal und kJ, an der Tour und in der Statistik je Zeitraum und je Sportart.

Die Körperdaten sollen auf dem Server so liegen, dass nur die Person selbst mit ihrem Passwort
sie lesen kann. In der Familie ist das nebensächlich, für eine spätere Nutzung im Bekanntenkreis
ist es gewünscht. Auf den eigenen Geräten dürfen sie offen liegen.

## Ziele

- Körperdaten je Konto, einzugeben in Trail und Base, auf allen Geräten des Kontos gleich.
- Körperdaten liegen auf dem Server nur verschlüsselt; der Schlüssel entsteht auf dem Gerät aus
  dem Passwort.
- Energieverbrauch für die Sportarten Rad, MTB, Wandern und Skitour, Punkt für Punkt aus dem
  Track gerechnet.
- Beim Speichern einer Aufzeichnung fragt Trail nach dem Zusatzgewicht. Unkompliziert, nie
  Pflicht, unabhängig von den Packlisten. Später an der Tour änderbar (Trail und Base).
- Anzeige an der Tour in kcal und kJ. Hauptzahl ist der Mehrverbrauch durch die Tour
  („zusätzlich zum Grundumsatz“), der Gesamtwert steht klein daneben.
- Statistik (Trail und Base): Energie als Kachel, als Messgröße im Balkendiagramm und je
  Sportart.
- Eine Änderung des Gewichts verändert alte Touren nicht.
- Base ohne Server und ohne Konto kann die Körperdaten und die Rechnung ebenfalls nutzen.

## Nicht-Ziele

- Sportart „Gehen“ oder „Alltag“ (Entscheidung des Nutzers: nicht nötig).
- Eigene Tour-Sportart „Rennrad“. Kommt später als eigener Schritt; bis dahin rechnet „Rad“
  mit Trekkingwerten (für ein Rennrad etwas zu hoch).
- „Laufen“. Frühestens in einem Monat, eigener Schritt.
- Longboard und „Keine Angabe“: bekommen vorerst keinen Wert (kein brauchbares Modell).
- Herzfrequenz, Leistungsmesser, Wind, Untergrund, Windschatten.
- Energie in Rekorden und Meilensteinen (Entscheidung von Claude, vom Nutzer gesehen: lädt zum
  Kalorienjagen ein).
- Die Anmeldung umbauen, damit das Passwort das Gerät nie verlässt (siehe „Verschlüsselung“,
  Weg 2). Bleibt möglich, ist aber ein eigenes Vorhaben.
- Körperdaten auf dem Gerät verschlüsseln.
- Sky. Flüge bekommen keinen Energieverbrauch.
- Den Gewichtsverlauf als Kurve zeigen oder alte Gewichtseinträge bearbeiten.
- Ernährung erfassen. Die App liefert nur die Verbrauchsseite.

## Was auf keinen Fall passieren darf

- Körperdaten oder etwas, aus dem sich das Gewicht zurückrechnen lässt, liegen lesbar auf dem
  Server, stehen in einem Protokoll oder verlassen das Gerät mit einem GPX-Export, einer
  geteilten Tour oder einer Nachricht. Das gilt auch für fertige kcal-Werte.
- Die Zahl sieht genauer aus, als sie ist. Sie trägt immer „ca.“ und ist gerundet.
- Die Hauptzahl enthält den Grundumsatz und wird in einer Bilanz doppelt gezählt.
- Eine Tour ohne Körperdaten oder ohne Modell zeigt 0 kcal statt „keine Angabe“, oder eine
  Summe sieht vollständig aus, obwohl Touren fehlen.
- Das einmalige Nachrechnen ändert Punkte, Namen, Sportarten oder die bisherigen Werte
  (Distanz, Zeit, Auf- und Abstieg) oder löst beim Abgleich Rückfragen aus.
- Ein vergessenes oder geändertes Passwort lässt die Körperdaten auf einem Gerät verschwinden,
  das sie schon hatte.
- Die Statistikseite liest beim Öffnen Trackpunkte.

## Wege, die in Frage kamen

### Art der Rechnung

1. **Tabellenwerte je Sportart (MET).** Sportart × Gewicht × Zeit. Kennt weder Höhenmeter noch
   Gepäck. Verworfen, weil gerade beides gewünscht ist.
2. **Physikalische Modelle je Sportart** (gewählt). Gehformel mit Steigung und Last, beim Rad
   Leistung aus Rollen, Luft und Steigung geteilt durch den Wirkungsgrad des Körpers.
3. **Über die Herzfrequenz.** Am genauesten, braucht einen Pulsgurt. Entfällt.

### Wo und wann gerechnet wird

- **A — aus den Abschnittssummen** (Durchschnittstempo, Auf- und Abstieg). Einfach, ohne Punkte
  neu rechenbar. Beim Rad ungenau: der Luftwiderstand wächst stark mit dem Tempo, Bergabrollen
  kostet nichts, der Durchschnitt verwischt beides.
- **B — Punkt für Punkt, fertige Zahl speichern.** Genau, aber jede Änderung von Zusatz- oder
  Körpergewicht braucht alle Punkte; ein Gerät ohne die Punkte kann es nicht. Die fertige Zahl
  läge außerdem offen auf dem Server und verriete das Gewicht.
- **C — Punkt für Punkt, zwei Bausteine je Abschnitt speichern** (gewählt vom Nutzer,
  2026-12-20). Ein Baustein wächst mit dem Gewicht (kJ je kg), einer ist davon unabhängig
  (Luftwiderstand). Verbrauch = Baustein 1 × bewegte Masse + Baustein 2. Zusatzgewicht und
  Körpergewicht lassen sich so auf jedem Gerät ohne Punkte einsetzen, die Statistik bleibt eine
  Rechnung über kleine Einträge, und in den Bausteinen steckt nichts über die Person. Preis:
  eine kleine Vereinfachung bei Bergabfahrten (siehe „Rad und MTB“).

### Verschlüsselung

1. **Auf dem Gerät verschlüsseln, Anmeldung bleibt** (gewählt vom Nutzer, 2026-12-20). Schützt
   gegen jeden, der Datenbank, Sicherungen oder Platte des Servers liest. Schützt nicht gegen
   einen Betreiber, der den Server umbaut, um das Passwort bei der Anmeldung mitzuschneiden
   (es kommt heute im Klartext an), und nicht gegen Mitlesen im Netz (kein TLS).
2. **Zusätzlich die Anmeldung umbauen.** Schützt auch gegen einen umgebauten Server. Betrifft
   Server, Base, Trail, Sky und Android und jedes bestehende Konto. Eigenes Vorhaben; Weg 1 ist
   so gebaut, dass es ohne neues Datenformat dazukommen kann.
3. **Zufallsschlüssel, per QR-Code von Gerät zu Gerät.** Übersteht „Passwort vergessen“, passt
   aber nicht zum Wunsch „mit seinem Passwort“; ohne zweites Gerät ist der Schlüssel weg.

## Die Rechnung

Alle Formeln und Zahlen dieses Abschnitts sind Vorschläge von Claude. Der Bauende prüft sie
gegen die genannten Quellen und darf Zahlen anpassen, solange die Prüffälle unten halten. Die
endgültigen Formeln kommen nach `docs/ALGORITHMEN.md`.

### Bausteine je Abschnitt

Je Abschnitt (nicht für Rasten, nicht für Sportarten ohne Modell) entstehen zwei Werte:

- `per_kg_j`: Joule Stoffwechselenergie je kg bewegter Masse,
- `fixed_j`: Joule Stoffwechselenergie unabhängig von der Masse.

Beide sind schon „Stoffwechsel“, also nach Wirkungsgrad, und meinen den Mehrverbrauch über dem
Ruhezustand.

Sie werden dort gerechnet, wo heute die Abschnittswerte entstehen (`core-track`, neben
`compute_section_stats`), in einem eigenen Modul. Grundlage je Wegstück zwischen zwei Punkten:
Länge `d`, Dauer `dt`, Tempo `v`, Steigung `i` (Höhe je Länge). Es gelten dieselben Regeln wie
für die bisherigen Werte:

- Nur Wegstücke, die als „in Bewegung“ zählen.
- Höhen und Tempo geglättet wie in `stats.rs`. Die Steigung wird über ein Fenster von
  mindestens etwa 30 m Weg gebildet, damit GPS-Rauschen keine Steigungen erfindet.
- Fehlen einem Abschnitt die Höhen ganz, rechnet er mit Steigung 0.

Es gibt zwei Sätze Bausteine je Abschnitt, genau wie bei Auf- und Abstieg: einen aus den
GPS-Höhen und, wo das Geländemodell die Tour abdeckt, einen aus den Geländehöhen (derselbe Lauf
wie `dem_stats`). Gerechnet wird mit dem Geländesatz, wenn es ihn gibt, sonst mit dem GPS-Satz
(wie `ascent()`). Für den Geländesatz gelten die Regeln der Geländewerte: einmal vorhanden, wird
er nicht von einem anderen Gerät neu gemacht, damit Geräte mit verschiedenen Karten sich nicht
gegenseitig überschreiben.

Beide Sätze stehen als neue, optionale Felder in `SectionValues`. `SECTION_RULES_VERSION`
steigt auf 2. Ältere Apps behalten Werte einer neueren Version unangetastet (das Muster
`TrackValues::Newer` gibt es schon).

### Wandern

Gehkosten nach Minetti u. a. 2002 (J Appl Physiol 93: 1039), je kg und Meter, abhängig von der
Steigung `i`, begrenzt auf −0,45 … +0,45:

```
C(i) = 280,5·i⁵ − 58,7·i⁴ − 76,8·i³ + 51,9·i² + 19,6·i + 2,5     [J/(kg·m)]
W(i) = 1,10 · C(i)                          für i ≥ 0
W(i) = 1,10 · max(C(i), 0,65 · C(0))        für i < 0   (Boden 1,625 J/(kg·m))
per_kg_j += W(i) · d          fixed_j bleibt 0
```

Boden und Geländefaktor (nach dem Abschluss-Review vom Nutzer entschieden): Minetti ist eine
Laufbandkurve; ihr Minimum bergab (etwa 40 % des Gehens in der Ebene bei −12 %) liegt weit unter
dem, was ein Abstieg auf einem Bergweg kostet, und echte Wege sind teurer als ein Laufband. Zum
Vergleich: 5 km eben, 70 kg, rund 230 kcal netto (Prüfbereich 180–240); 5 km mit +12 % und 5 km
mit −12 %, 80 kg + 8 kg Last, rund 820 kcal (vorher rund 680), davon der Abstieg rund 190 kcal
(vorher rund 106). Feldwerte nach Pandolf liegen noch etwas höher; die Zahl bleibt eher zu
niedrig als zu hoch. Der Boden und der Faktor gelten nur für Wandern, nicht für die Skitour.

Bewegte Masse = Körper + Zusatzgewicht. Die Last zählt also wie Körpermasse; das ist die
übliche Näherung für Lasten bis etwa ein Drittel des Körpergewichts.

### Skitour

Die gröbste Schätzung der vier, so auch in `ALGORITHMEN.md` zu benennen.

- Wegstücke mit Steigung ≥ −3 %: Gehformel `C(i)` (ohne Boden und Geländefaktor des Wanderns)
  × 1,3 (Schnee, Ski an den Füßen).
- Wegstücke mit Steigung < −3 % (Abfahrt): nach Zeit, 4,65 J je kg und Sekunde (entspricht
  etwa 4 MET über Ruhe).

Alles in `per_kg_j`. Bewegte Masse = Körper + Zusatzgewicht; die Ausrüstung gehört ins
Zusatzgewicht (die Vorbelegung merkt sich den letzten Wert der Sportart).

### Rad und MTB

Mechanische Arbeit je Wegstück, getrennt nach Massenanteil und Luftanteil:

```
masse_j_je_kg = (g·Crr + g·i) · d + max(0, (v₂² − v₁²)/2)      Rollen, Steigung, Beschleunigen
luft_j        = 0,5 · ρ · CdA · v² · d                         ρ = 1,225 · exp(−Höhe / 8400 m)
```

- Steigung begrenzt auf −0,25 … +0,25.
- **Bergab-Regel:** Ist `masse_j_je_kg · 110 kg + luft_j` kleiner oder gleich 0 (das Rad rollt
  von selbst, gerechnet mit einer festen Bezugsmasse von 110 kg), zählt das Wegstück gar nicht.
  Sonst zählen beide Anteile voll. Das ist die Vereinfachung von Weg C: die Entscheidung fällt
  mit der Bezugsmasse statt mit der echten. Die Bezugsmasse liegt bewusst hoch: bei leichteren
  Fahrern fallen so nur Wegstücke knapp an der Schwelle weg, und ein Wegstück kann erst über
  110 kg bewegter Masse geringfügig negativ beitragen (hingenommen).
- Umrechnung in Stoffwechselenergie: geteilt durch Antrieb 0,97 und Wirkungsgrad 0,24.
- **Tretanteil:** Für jedes Wegstück, das zählt, kommen 1,2 J je kg und Sekunde dazu (das
  Bewegen der Beine ohne Last, etwa 1 MET über Ruhe, wie in der ACSM-Radformel). Ohne ihn läge
  gemütliches Stadtradeln, der Hauptanwendungsfall, rund ein Viertel unter den üblichen
  Tabellenwerten. Er geht in `per_kg_j` ein und wird so mit der bewegten Masse statt mit der
  Körpermasse gerechnet; der kleine Überschuss ist hingenommen.
- `per_kg_j` und `fixed_j` sind die Summen der umgerechneten Anteile.

| | Crr | CdA |
|---|---|---|
| Rad (Trekking) | 0,008 | 0,55 m² |
| MTB | 0,015 | 0,60 m² |

Bewegte Masse = Körper + Radgewicht + Zusatzgewicht.

Bekannte Grenze: Rollen ohne Treten zählt 0. Wind, Untergrund und Windschatten kennt die
Rechnung nicht; sie liegt deshalb eher etwas unter als über den üblichen Tabellenwerten.

### Vom Baustein zur Zahl

Eine reine Funktion, dieselbe für Tour-Ansicht und Statistik:

```
netto_j  = per_kg_j · bewegte_masse_kg + fixed_j
brutto_j = netto_j + grundumsatz_w · gesamtzeit_s       (Gesamtzeit des Abschnitts)
```

- Grundumsatz nach Mifflin-St Jeor: `10·kg + 6,25·cm − 5·Alter + s` kcal je Tag, mit `s = +5`
  (männlich), `−161` (weiblich), `−78` (keine Angabe). Alter = Jahr der Tour − Geburtsjahr.
- Rasten: netto 0, brutto nur Grundumsatz.
- Körpergewicht: das am Tag des Abschnittsbeginns gültige (siehe „Körperdaten“).
- 1 kcal = 4,184 kJ.
- Ohne Körperdaten, ohne Bausteine oder bei Longboard / „Keine Angabe“ gibt es keinen Wert
  (nicht 0).

Die fertige Zahl wird nirgends gespeichert und nicht abgeglichen.

### Prüffälle (als Tests)

Bereiche statt fester Zahlen, damit Feinarbeit an den Beiwerten möglich bleibt:

- Gehen eben, 5 km, 70 kg, keine Last: netto 180–240 kcal.
- Wandern 5 km mit +12 % und 5 km mit −12 %, 80 kg + 8 kg Last: netto 780–880 kcal, der Abstieg
  allein 160–220 kcal.
- Dasselbe mit 10 kg Last: um den Faktor 80/70 höher.
- Wandern 1000 m Aufstieg auf 5 km, 70 kg: netto mindestens das 2,5-Fache der Ebene.
- Rad eben, 10 km mit 18 km/h, 75 kg + 14 kg Rad: netto 180–250 kcal.
- Rad, lange Abfahrt mit −8 % bei 30 km/h: netto 0.
- Gleiche Strecke, höheres Tempo: höherer Verbrauch je km (Luftanteil).
- Ein Abschnitt ohne Höhen rechnet wie eben.
- Bausteine sind unabhängig von den Körperdaten (gleicher Track, anderes Profil: gleiche
  Bausteine).

## Körperdaten

### Inhalt

Je Konto ein Eintrag:

- Geschlecht: weiblich / männlich / keine Angabe
- Geburtsjahr
- Größe in cm
- Radgewicht in kg (vorbelegt mit 14)
- Gewichtsverlauf: Liste aus „gilt ab Tag“ und kg

Wird das Gewicht geändert, kommt ein Eintrag mit dem heutigen Tag dazu; ein zweiter am selben
Tag ersetzt den ersten. Für einen Abschnitt gilt der letzte Eintrag, dessen Tag nicht nach dem
Abschnittsbeginn liegt; für alles vor dem ersten Eintrag gilt der erste. So bleiben alte Touren
bei einer Gewichtsänderung, wie sie waren, ohne dass ein Gewicht an der Tour stehen muss (das
läge sonst offen auf dem Server). Abschnitte ohne Zeit nehmen den ersten Eintrag.

Geschlecht, Geburtsjahr, Größe und Radgewicht haben keinen Verlauf; eine Änderung wirkt auf
alle Touren. (Entscheidung von Claude: sie ändern sich selten, und nur das Radgewicht geht in
die Hauptzahl ein.)

Vollständig sind die Körperdaten mit Geburtsjahr, Größe und einem Gewicht. Vorher gibt es keine
Energiezahl, nur den Hinweis, wo man sie einträgt.

### Auf dem Gerät

Eigene Tabelle mit Besitzer (wie Touren und Ausrüstung über `Scope`), unverschlüsselt. Ohne
Konto gehört der Eintrag „niemandem“ und bleibt auf dem Gerät. Beim Übernehmen vorhandener
Daten in ein Konto geht er mit, wenn das Konto noch keinen hat.

### Auf dem Server

Neue Abgleichsart `profile`, ein Eintrag je Konto. Der Server speichert Einträge schon heute als
undurchsichtige Daten je Art und braucht keine Änderung. `SYNC_LEVEL` steigt auf 7. Es gilt wie
überall: die spätere Änderung gewinnt, der Eintrag als Ganzes.

Inhalt des Eintrags: Versionsnummer, Schlüsselkennung, Nonce und Chiffrat (Base64). Sonst
nichts. Die Schlüsselkennung ist ein kurzer, aus dem Schlüssel abgeleiteter Wert (etwa die
ersten 8 Byte eines HMAC über eine feste Kennung); an ihr sieht ein Gerät, ob der Eintrag mit
seinem Schlüssel gemacht ist, ohne dass sie etwas über Schlüssel oder Passwort verrät.

Regeln, damit sich Geräte mit altem und neuem Schlüssel nichts zerstören:

- Ein Gerät lädt die Körperdaten nur hoch, wenn es in derselben Runde den Stand des Servers
  geholt hat und dort entweder kein Eintrag liegt oder einer mit seiner Schlüsselkennung.
- Trägt der Eintrag des Servers eine andere Kennung, ist das Passwort woanders geändert worden:
  Das Gerät lädt nicht hoch, behält seine lokalen Daten und fragt einmal nach dem Passwort.
  Einzige Ausnahme ist das Gerät, das das Passwort selbst gerade geändert oder neu gesetzt hat;
  es darf den Eintrag mit dem neuen Schlüssel ersetzen.
- Treffen nach einer Passwortabfrage lokale Daten auf einen abweichenden, jetzt lesbaren
  Eintrag, werden sie zusammengeführt statt ersetzt: Gewichtsverlauf als Vereinigung (je Tag
  gewinnt der später geänderte Eintrag), die übrigen Felder vom später geänderten Stand. So
  geht kein Gewichtsverlauf verloren, wenn nach „Passwort vergessen“ ein Gerät neu angefangen
  hat.

### Verschlüsselung

- Schlüssel: Argon2id über das normalisierte Passwort (dieselbe Normalisierung und dieselben
  Kosten wie beim lokalen Prüfwert), 32 Byte. Salz: fest je Konto, abgeleitet aus einer festen
  Kennung und der Nutzer-ID (SHA-256, gekürzt). Damit kann jedes Gerät den Schlüssel in dem
  Moment bilden, in dem es das Passwort hat, ohne vorher etwas vom Server zu holen.
- Verschlüsselung: XChaCha20-Poly1305 (neue Abhängigkeit `chacha20poly1305`), zufällige Nonce
  je Schreibvorgang, Nutzer-ID und Art als mitgeprüfte Zusatzdaten.
- Der Schlüssel liegt auf dem Gerät beim Konto (neue Spalte), offen wie das Gerätekennzeichen.
  Das Passwort selbst wird weiterhin nicht gespeichert.
- Schlüssel, Passwort und Körperdaten erscheinen in keinem Protokoll und in keiner
  `Debug`-Ausgabe (wie `verifier` heute).

Wann der Schlüssel entsteht oder erneuert wird:

| Vorgang | Was passiert |
|---|---|
| Anmelden mit Passwort, Einladung einlösen | Schlüssel bilden und ablegen |
| Base: Konto entsperren | Schlüssel bilden, falls er fehlt |
| Anmelden per Code („Gerät hinzufügen“) | kein Schlüssel; die Körperdaten-Seite fragt einmal nach dem Passwort |
| Gerät war schon vor diesem Vorhaben angemeldet | wie oben: einmal nach dem Passwort fragen |
| Passwort ändern (auf diesem Gerät) | neuen Schlüssel bilden, Körperdaten neu verschlüsseln und hochladen |
| Eintrag vom Server lässt sich nicht entschlüsseln | Passwort wurde woanders geändert: einmal nach dem Passwort fragen; lokale Körperdaten bleiben und gelten weiter |
| Passwort vergessen, neue Einladung | Serverkopie ist unlesbar. Ein Gerät, das die Daten noch hat, lädt sie nach der Passwortabfrage neu hoch. Hat keines sie, sagt die Seite das und lässt neu eintragen |

Die Passwortabfrage prüft das Passwort wie heute (Server, sonst lokaler Prüfwert), bevor ein
Schlüssel abgelegt wird. Ein Gerät ohne gültigen Schlüssel rechnet mit seinen lokalen
Körperdaten weiter und darf sie ändern; hochgeladen wird erst mit Schlüssel.

`docs/SERVER.md` bekommt einen Absatz dazu, was der Server sieht und was nicht, mit den Grenzen
von Weg 1.

## Zusatzgewicht

- Ein Wert je Tour in Gramm, optional. Neue Spalte an der Tour und neues optionales Feld im
  Abgleich. Er gilt für alle Abschnitte der Tour mit einem Modell.
- Trail: eine Zeile im vorhandenen Speichern-Dialog (`SaveTrackPanel`), Eingabe in kg mit einer
  Nachkommastelle. Vorbelegt mit dem letzten Wert, der auf diesem Gerät für diese Sportart
  gespeichert wurde (Geräte-Einstellung, nicht abgeglichen). Leer zählt als 0. Die Zeile
  erscheint nur bei Rad, MTB, Wandern und Skitour.
- Später ändern: in der Tour-Ansicht von Trail und Base. Die Zahl stimmt sofort, ohne Punkte.
- Importierte Touren und Touren von vor diesem Vorhaben haben keins (zählt als 0).
- Tour mit mehreren Sportarten: Die Zeile erscheint, sobald ein Abschnitt ein Modell hat;
  vorbelegt wird nach der Sportart des ersten solchen Abschnitts.
- Aus einer Nachricht übernommene Touren: Energie gibt es nur, wenn die Tour in der eigenen
  Statistik zählt (`counts`), dann mit den eigenen Körperdaten. Sonst keine Zeile.
- Bekannte Grenze: eine noch nicht aktualisierte App, die eine Tour ändert, lädt sie ohne das
  Feld hoch. Alle Geräte eines Kontos sollten deshalb auf dem neuen Stand sein, bevor das Feld
  benutzt wird. (Der Bauende prüft, ob sich das mit wenig Aufwand verhindern lässt.)

### Packliste (Meilenstein 4)

Wunsch des Nutzers: Gibt es eine Packliste, wird ihr Gewicht dazugezählt. Packlisten hängen
heute an der Route, eine Tour kennt ihre Route nicht. Vorschlag von Claude: Beim Speichern einer
Aufzeichnung, während eine Route mit Packliste geladen ist, hält Trail das Rucksackgewicht der
Liste (ohne „am Körper“) als zweite Zahl an der Tour fest. Bewegte Masse = … + Zusatzgewicht +
Packlistengewicht. Die Zeile im Dialog zeigt dann „+ 6,2 kg aus der Packliste“; fehlen
Gegenständen Gewichte, mit demselben Hinweis wie in der Liste. Der Wert ist eine Momentaufnahme
und ändert sich nicht, wenn die Liste später geändert wird. Dieser Teil bekommt vor dem Bau
einen eigenen kurzen Abgleich mit dem Nutzer.

## Was gezeigt wird

Mit dem Nutzer am 2026-12-20 als Textskizzen abgestimmt.

### Körperdaten (Trail und Base, auf der Kontoseite)

```
Körperdaten                      nur für die Energieberechnung
  Geschlecht      [ weiblich ▾ ]
  Geburtsjahr     [ 1985 ]
  Größe           [ 168 ] cm
  Gewicht         [ 64,0 ] kg
  Radgewicht      [ 14 ] kg
  Verschlüsselt auf dem Server · auf diesem Gerät lesbar
```

Die letzte Zeile nennt den Zustand: wie oben; „Nur auf diesem Gerät“ (kein Konto); „Passwort
nötig, um mit dem Server abzugleichen“ mit Knopf. In Base ohne Konto steht der Block in den
Einstellungen.

### Speichern-Dialog in Trail

```
Zusatzgewicht   [ 3 ] kg     Rucksack, Taschen, Einkauf
```

### An der Tour

```
Energie   ca. 410 kcal · 1 720 kJ     zusätzlich zum Grundumsatz
          gesamt ca. 540 kcal
Zusatzgewicht   3 kg                  (änderbar)
```

- Rundung: kcal auf 10, ab 1000 auf 50; kJ auf 10, ab 5000 auf 100. Immer „ca.“.
- Mehrere Abschnitte: Wert je Abschnitt und Summe. Rasten zeigen keinen eigenen Wert.
- Ohne Körperdaten: „Energie — Körperdaten fehlen“ mit Sprung zur Eingabe.
- Sportart ohne Modell: die Zeile fehlt.
- Trail: neue Zeilen in `TourFacts`. Base: bei den Tourwerten in `tours.ts`.

### Statistik (Trail und Base, Reiter „Touren“)

- Fünfte Kachel „Energie“: netto in kcal, klein darunter der Vorzeitraum. Fehlen Touren in der
  Summe (kein Modell, keine Bausteine, keine Körperdaten), steht klein „ohne 3 Touren“.
- „Energie“ als vierte Messgröße im Balkendiagramm und für die Reihenfolge der Sportarten.
- Je Sportart-Zeile der Wert dazu.
- Keine Rekorde, keine Meilensteine.

`core-stats` bleibt eine reine Funktion: `core-app` setzt je Abschnitt Bausteine, Körperdaten
und Zusatzgewicht zur fertigen Zahl zusammen und gibt sie mit den Abschnittswerten hinein.

## Einmaliges Nachrechnen

Alte Touren bekommen ihre Bausteine über den vorhandenen Weg (`refresh_tour_values`). Zu
beachten: Heute holt `tours_to_check` eine schon geprüfte Tour nicht wieder, wenn nur die
Regelversion gestiegen ist (der Stempel enthält nur das Gelände). Die Version muss in die
Prüfung eingehen. Nachgerechnet wird nur auf Geräten, die die Punkte haben; die anderen bekommen
die Werte über den Abgleich. Die bisherigen Werte der Tour dürfen sich dabei nicht ändern.

Das heißt für den Schritt von Version 1 auf 2: Heute würde `current_values` eine Tour mit
älterer Version ganz neu rechnen und dabei gespeicherte Geländewerte verlieren, wenn dieses
Gerät die Karte nicht hat. Der Schritt darf deshalb nur ergänzen: GPS-Bausteine dazurechnen,
alle vorhandenen Werte (auch `dem_ascent_m` / `dem_descent_m`) stehen lassen. Hat ein Abschnitt
Geländewerte, aber noch keinen Geländesatz Bausteine, ergänzt ihn ein Gerät, dessen Karte die
Tour abdeckt, ohne die Geländewerte anzufassen. Bis dahin rechnet die Tour mit dem GPS-Satz.

Alte Touren rechnen mit dem ersten Gewichtseintrag und ohne Zusatzgewicht.

## Meilensteine

Je Meilenstein ein eigener Zweig und PR, Halt und Vorführung nach jedem.

1. **Rechenkern, Körperdaten, Verschlüsselung, Base.** Bausteine und Regelversion 2,
   Nachrechnen, Körperdaten mit Abgleich und Verschlüsselung, Passwortabfragen, Eingabe in
   Base, Energie und Zusatzgewicht an der Tour in Base, `ALGORITHMEN.md`, `SERVER.md`.
2. **Trail (iPhone).** Körperdaten, Frage beim Speichern, Energie und Zusatzgewicht an der Tour.
3. **Statistik** in Base und Trail.
4. **Packlistengewicht** dazuzählen.
5. **Trail für Android**, sobald der Rad-Zweig dort in main ist.

## Dem Bauenden überlassen

- Genaue Glättung und Fensterlängen für Steigung und Tempo, im Rahmen der Prüffälle.
- Beiwerte (Crr, CdA, Skitour-Faktoren) nach Quellenlage, im Rahmen der Prüffälle.
- Tabellen- und Spaltennamen, Form des Abgleichseintrags, Schemaschritt.
- Wo genau die Passwortabfrage in Trail und Base sitzt und wie sie aussieht.
- Ob `Metric` eine vierte Variante bekommt oder die Oberfläche die Reihenfolge selbst bildet.
- Wortlaut der Hinweise.

## Entscheidungen von Claude, zum Gegenlesen

1. Hauptzahl ist netto; brutto klein daneben.
2. Geburtsjahr statt Alter; Radgewicht als fünftes Feld mit Vorgabe 14 kg.
3. Gewichtsverlauf in den Körperdaten statt eines Gewichts an der Tour; die fertige Zahl wird
   nie gespeichert oder abgeglichen.
4. Nur das Gewicht hat einen Verlauf.
5. Festes Salz je Konto aus der Nutzer-ID; XChaCha20-Poly1305; Schlüssel offen beim Konto.
6. Ein Gerät ohne gültigen Schlüssel behält und nutzt seine lokalen Körperdaten.
7. Zusatzgewicht je Tour (nicht je Abschnitt), Vorbelegung je Sportart und Gerät.
8. Skitour: Gehformel × 1,3 bergauf, 4 MET über Ruhe bergab.
9. Rad: Rollen ohne Treten zählt 0; Bergab-Regel mit 110 kg Bezugsmasse.
10. Keine Energie in Rekorden und Meilensteinen; keine in Exporten und geteilten Touren.
11. Packliste als Momentaufnahme des Rucksackgewichts an der Tour, eigener Abgleich vor dem Bau.
12. Körperdaten auch ohne Konto (Base ohne Server).
13. Rad: Tretanteil von 1,2 J je kg und Sekunde, damit Stadtradeln nicht zu niedrig ausfällt.
14. Zwei Sätze Bausteine (GPS und Gelände) wie bei Auf- und Abstieg; das Nachrechnen ergänzt
    nur.
15. Schlüsselkennung im Eintrag, Hochladen nur bei passender Kennung, Gewichtsverlauf wird
    zusammengeführt statt ersetzt.
16. Übernommene Touren zählen nur, wenn sie in der eigenen Statistik zählen.
17. Wandern: Boden bergab bei 65 % der Gehkosten in der Ebene und Geländefaktor 1,10 auf die
    Minetti-Kurve, damit Bergtouren nicht um ein Viertel bis ein Drittel zu niedrig ausfallen.
    Vom Nutzer entschieden am 2026-12-20 nach dem Abschluss-Review; die Werte hat Claude
    vorgeschlagen.

Der Entwurf wurde von einem Prüfer aus Sicht des Bauenden gelesen; seine Punkte sind als
Entscheidungen 13–16 und in den Prüffällen eingearbeitet.
