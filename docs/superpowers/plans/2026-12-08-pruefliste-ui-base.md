# Prüfliste: Base nach der UI-Runde (Meilenstein 3)

Zum Abhaken am eigenen Rechner, mit den echten Daten. Jeder Punkt sagt, was du klickst und was du
sehen solltest. Hinter „Ergebnis:“ trägst du ein, was du gesehen hast: „ok“ oder in eigenen
Worten, was anders war. Ein Punkt, der nicht passt, ist kein Grund aufzuhören; schreib ihn auf und
mach weiter.

Was die Selbsttests und die Bilder schon geprüft haben, steht hier nicht noch einmal. Hier steht,
was nur ein Mensch am echten Gerät sehen kann: echte Dialoge des Systems, Ziehen mit der Maus,
echte Kopplung, echter Abgleich, deine eigenen Daten.

## 0. Vorher: Sicherung

1. Base beenden.
2. Den **ganzen** Datenordner kopieren, wie in `README.md` im Abschnitt mit der Sicherung
   („Backup“) beschrieben. Datenbank, `media/` und `flights/` gehören zusammen.
3. Die neue Base bauen und installieren, wie du es sonst tust.

Ergebnis:

## 1. Start

1. Base starten (`target/debug/zerogrid-base` nach dem Bauen).
2. Base öffnet mit **Touren**. Deine Touren und Flüge sind alle in der Liste.
3. In **Planen** stehen deine gespeicherten Routen, in **Karten → Meine Karten** deine Regionen.
4. In **Einstellungen**: die Zeile **Konto** zeigt dein Konto, **Verbindungen** den Server und die
   Freigabe; unter **Verbindungen** stehen die Serveradresse und deine gekoppelten Geräte wie
   vorher.

Ergebnis: grün (aus dem Terminal gestartet; eine installierte Fassung von Base gibt es auf diesem Rechner nicht, der Schritt hieß zuerst fälschlich „installierte App“)

## 2. Die Leiste links

1. Klick nacheinander auf **Planen**, **Touren**, **Karten** und **Einstellungen**. Jeder Eintrag
   hat ein Symbol und darunter seinen Namen; der gewählte ist hinterlegt. Unten steht
   „Einstell.“ statt „Einstellungen“, weil das ganze Wort nicht unter das Symbol passt. Ist das
   für dich gut lesbar?
2. Ganz unten steht dein Name. Ein Klick darauf öffnet **Einstellungen → Konto**.
3. Dort **Abmelden** in der unteren Knopfreihe klicken (neben „Passwort ändern“), nicht das
   „Abmelden“ neben einem Gerät in der Liste „Geräte“: Das meldet jenes Gerät ab. Die
   Anmeldeseite erscheint, dahinter ist alles gesperrt.
4. Wieder anmelden. Du bist wieder in Base, mit deinen Daten.

Ergebnis: grün

## 3. Die Breite der Seitenleiste

1. Mit der Maus an den rechten Rand der Seitenleiste fahren (zur Karte hin). Der Zeiger wird zum
   Doppelpfeil, und ein grüner Strich zeigt den Rand.
2. Den Rand nach links ziehen, so weit es geht: Die Seitenleiste wird schmal (280 px), aber nicht
   schmaler. Steht noch alles lesbar da, ohne dass etwas abgeschnitten ist?
3. Nach rechts ziehen, so weit es geht: höchstens die halbe Fensterbreite. Die Karte rückt nach.
4. Doppelklick auf den Rand: zurück auf die normale Breite.
5. Eine Breite nach Wunsch ziehen, das Fenster verkleinern und wieder vergrößern, Base beenden
   und neu starten: Die gewählte Breite ist wieder da.
6. Beim Ziehen über die Karte hinaus loslassen: Das Ziehen hört auf, die Karte verschiebt sich
   nicht.
7. Eine Tour mit Fotos öffnen und den Rand ganz nach links ziehen (280 px). Passen die vier
   Kacheln, die Reiter und das Fotoraster noch, ohne dass etwas abgeschnitten ist oder
   übereinander liegt?

Ergebnis: grün

## 4. Eine Tour

1. In **Touren** eine Tour mit Fotos anklicken. Die Liste macht der Tour Platz: oben „‹“, der
   Name und „⋯“, darunter Art · Datum · dein Name, vier Kacheln (Strecke, Aufstieg, Dauer,
   Tempo).
2. **Alle Werte** aufklappen: die genauen Werte wie früher.
3. Reiter **Fotos (n)**: Die Zahl stimmt, die Fotos stehen als Vorschaubilder im Raster (drei
   nebeneinander). Zeigt jede Kachel das Foto selbst, nicht eine leere oder graue Fläche? (Die
   automatischen Tests können die Bilder in den Kacheln nicht sehen, nur dass das Raster
   stimmt; ob die Fotos darin erscheinen, prüfst nur du.)
4. Ein Foto anklicken: Es öffnet sich groß über der Karte, im Raster und im Filmstreifen ist es
   gleich markiert.
5. **+ Foto hinzufügen** (letzte Kachel): Der Dateidialog deines Systems öffnet sich. Ein
   Testfoto wählen. Es erscheint im Raster und die Zahl im Reiter steigt um eins.
6. Dieses Foto groß öffnen und mit dem Papierkorb löschen: Die echte Rückfrage erscheint; nach
   „Ja“ ist das Foto weg, die Zahl wieder wie vorher.
7. Reiter **Notizen**: eine Notiz öffnen, etwas ändern, ein paar Sekunden warten; die Änderung
   bleibt, auch nach „‹“ und erneutem Öffnen.
8. Reiter **Abschnitte**: einen Abschnitt anklicken; er wird auf der Karte hervorgehoben.
9. Auf den Namen klicken, ihn ändern, Enter: Die Liste zeigt nach „‹“ den neuen Namen.
10. **‹** führt zurück zur Liste, an dieselbe Stelle, an der sie war.
11. An einer **Testtour** (nicht an einer echten!): „⋯“ → **Löschen**. Die echte Rückfrage nennt
    Fotos und Notizen; nach „Ja“ ist die Tour weg.

Ergebnis: grün

## 5. Ein Flug

1. Einen Flug in der Liste anklicken. Zuerst steht der Reiter **Flugbuch** (Pilot, Schirm,
   Startart, Startplatz, Landeplatz), darüber vier Kacheln (Flugzeit, Höchster Punkt,
   Höhenunterschied, Strecke).
2. Unter der Karte steht die Flugleiste mit dem Höhenprofil; dort **Fotos hinzufügen …** und der
   Reiter **Fotos** funktionieren wie bisher.
3. Kein Knopf in der Seitenleiste ist grün hinterlegt, solange der Flug offen ist.

Ergebnis: grün

## 6. Karten

1. **Karten**: drei Zeilen, **Meine Karten**, **Neue Karte bauen**, **Lufträume**, jede mit
   einem Wert darunter (z. B. „4 Regionen · 5,7 GB“, „Stand 08.12.2026“ ohne Uhrzeit).
2. **Meine Karten**: eine Region anklicken. Unten erscheint die Leiste mit ihrem Namen,
   **Anzeigen** (grün) und „⋯“ oben rechts in der Leiste. **Anzeigen** zoomt die Karte auf die
   Region.
3. „⋯“ → **Ausblenden**: Die Region wird blass und trägt „ausgeblendet“. „⋯“ → **Einblenden**:
   wieder normal.
4. Mit Serveradresse: an einer **kleinen** Region **Veröffentlichen**; danach trägt sie „auf dem
   Server“. „⋯“ → **Vom Server entfernen**: echte Rückfrage, danach „nur hier“.
5. Hat eine Region zwei Aktionen neben der Hauptaktion (z. B. „Aktualisieren“, „Anzeigen“,
   „Auf Server aktualisieren“): Bleibt „⋯“ oben rechts neben dem Namen und rutscht nicht in eine
   eigene Zeile?
6. **Neue Karte bauen**: „Gebiet auf Karte wählen“, ein Rechteck aufziehen, Namen eintragen. Die
   Schätzung erscheint. **Nicht** auf „Bauen“ klicken; mit „‹ Karten“ zurück.
7. **Lufträume**: die Länder und „Lufträume laden“ sind da wie bisher.

Ergebnis: grün

## 7. Planen

1. In **Planen** eine gespeicherte Route **einmal** anklicken: Sie wird nur gewählt (noch nicht
   geladen). Unten erscheint die Leiste mit **Laden** (grün); „Wegpunkte setzen“ ist dann nicht
   mehr grün.
2. **Laden**: Die Route erscheint auf der Karte. Ein Doppelklick auf eine Zeile lädt ebenso.
3. Eine **Testroute** speichern und über „⋯“ → **Löschen** wieder löschen. Mit Konto kommt eine
   echte Rückfrage („… Mit Konto wird sie auf allen Geräten gelöscht.“), ohne Konto nicht.
4. Etwas suchen und einen Treffer anklicken: In der Trefferkarte ist **Route hierher** grün,
   „Wegpunkte setzen“ nicht.

Ergebnis: grün. funktioniert alles, es wäre aber gut wenn das feld in dem die planung statt findet optisch etwas von der restlichen routenliste getrennt ist. ich hab ne weile gesucht um die buttons speichern, als neue route speichern, wegpunkte setzen, löetzten entfernen, etc zu finden. das geht optisch etwas unter. → behoben: „Gespeicherte Routen“ ist jetzt eine eigene Karte unter „Route planen“.

## 8. Einstellungen und die zwei Codes

1. **Einstellungen**: fünf Zeilen, **Konto**, **Verbindungen**, **Spracherkennung**,
   **Erweitert**, **Über ZeroGrid**; jede öffnet ihre Seite, „‹ Einstellungen“ führt zurück.
2. **Verbindungen** → **Gerät verbinden** (darunter „im Heimnetz, ohne Server“). Der Dialog sagt
   im ersten Satz, wofür der Code ist, und nennt am Ende „Gerät hinzufügen“. Verstehst du ohne
   Nachdenken, welcher Code wofür ist?
3. Mit Trail oder Sky diesen Code einmal scannen. Das Gerät erscheint unter „Gekoppelte Geräte“.
4. **Konto** → **Gerät hinzufügen** (darunter „am Konto, über den Server“). Der Kasten sagt
   zuerst, wofür der Code ist, und nennt am Ende „Gerät verbinden“.
5. Mit Trail oder Sky diesen Code einmal scannen; das Gerät erscheint unter den Geräten des
   Kontos.

Ergebnis: grün

## 9. Abgleich mit einer offenen Tour

1. Eine Tour öffnen und offen lassen.
2. Auf dem iPhone (Trail) dieselbe Tour umbenennen oder ihr eine Notiz geben.
3. Spätestens nach einer Minute zeigt Base den neuen Namen bzw. die Notiz, ohne dass sich die
   offene Tour schließt.
4. Kommt eine Rückfrage (z. B. „Der Track hat sich in Trail geändert“), steht sie über der offenen
   Tour, nicht versteckt hinter der Liste.

Ergebnis: grün

## 10. Aussehen

1. Base gibt es nur dunkel. Ist alles gut lesbar, auch bei Tageslicht am Fenster?
2. Im Menü **Kartenansicht** nacheinander „Topo Sommer“, „Topo Winter“ und „Flugkarte“ wählen:
   Seitenleiste und Menü bleiben gut lesbar, egal wie hell die Karte ist.
3. In jeder Ansicht ist höchstens ein Knopf grün hinterlegt. In **Planen** ist grün der erste
   sichtbare in dieser Reihe: die Auswahl bei „Route hierher“, „Route“ der Trefferkarte, „Laden“
   einer gewählten Route, „Wegpunkte setzen“. Probier zwei davon zugleich offen: Es bleibt einer
   grün. „Löschen“ ist nie grün, sondern rot
   geschrieben.

Ergebnis: grün

## 11. Ohne Erklärung

Eine zweite Person, die die neue Base noch nicht gesehen hat, ohne vorher etwas zu zeigen oder zu
sagen: eine Tour ansehen, ein Foto hinzufügen und dieses Foto wieder löschen. Wo hat sie gesucht
oder gezögert?

Ergebnis: test wird nachgereicht, aktuell ist keine testperson verfügbar
