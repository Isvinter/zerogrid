# Gespräche überstehen einen Neustart des Servers

Stand: 2026-12-24 · vom Nutzer am selben Tag genehmigt („ja, passt leg los“) · ergänzt
`2026-12-21-anrufe-design.md`, Anlass: Prüfung Nr. 26 in
`docs/superpowers/plans/2026-12-23-ergebnis-anrufe-trail-mac.md`

## Warum

Startet der Server im Gespräch neu, kennt er es nicht mehr. Der Ton läuft weiter, aber das Auflegen kommt beim
anderen erst nach etwa 16 s an, ein Netzwechsel lässt sich nicht mehr retten, und die Zeile im Chat fehlt. Der
Server startet nicht nur bei Updates neu: Auch die Sicherung hält ihn jede Nacht um 03:30 kurz an.

## Ziel

Nach einem gewöhnlichen Neustart geht ein laufendes Gespräch weiter, als wäre nichts gewesen: Auflegen,
Netzwechsel, Zeile mit der richtigen Dauer. Die Apps ändern sich nicht.

## Nicht das Ziel

- Absturz und Stromausfall: Es bleibt wie bisher, das Gespräch läuft ohne den Server.
- Anrufe, die noch klingeln: Sie überstehen den Neustart nicht.

## Wege

1. **Der Server merkt sich die Gespräche (gewählt).** Nur der Server ändert sich, und alles geht wieder.
2. Das Ende über einen Datenkanal der WebRTC-Verbindung melden. Hilft auch nach einem Absturz, braucht aber
   Arbeit in jeder App und löst nur das Auflegen.

## Wie

- Beim Beenden schreibt der Server die angenommenen Gespräche nach `data/calls.json` (nur für ihn lesbar): Kennung,
  beide Konten und Geräte, Anzeigename des Anrufers, Beginn, Annahme, ob schon Ton floss. Ohne Gespräch entsteht
  keine Datei.
- Beim Start liest er sie, **bevor** er Verbindungen annimmt, und löscht sie. Ist sie älter als 2 Minuten, aus der
  Zukunft oder unlesbar, zählt sie nicht, und das steht im Log. Das hält auch eine zurückgespielte Sicherung davon ab, alte Gespräche zu
  beleben.
- Beide Geräte haben dann 30 s, sich wieder zu melden; sonst endet das Gespräch wie bei jeder Stille.
- Fehler stehen im Log, ohne Namen und Kennungen, und halten den Server weder beim Beenden noch beim Start auf.

## Hingenommen

- Endet das Gespräch während des Neustarts, zählt die Zeit bis zur Rückkehr des Servers mit zur Dauer.
- Dauert der Neustart über 30 s und haben beide inzwischen aufgelegt, gelten sie noch bis zu 30 s als besetzt.

## Dazu: Messzeilen in Trail

Beginnt ein Neustart der Verbindung (ICE) binnen 3 s nach einem, der noch läuft, zählt Trail sie als einen: eine Zeile `restart begins`, eine
Zeile `connected again`, gemessen ab dem ersten. Kommt mit dem nächsten Build von Trail.

## Schritte

1. `calls.rs`: `CallState::saved` und `restore`, Tests der Regeln.
2. `call_file.rs`: schreiben und genau einmal lesen, Tests für Alter, Rechte, unlesbare Datei.
3. `call_hub.rs`, `http.rs`: beim Beenden schreiben, beim Start lesen.
4. Test mit echten Apps am Testserver: Neustart im Gespräch, Auflegen kommt an, Zeile steht da; ohne Datei
   (Absturz) wie bisher.
5. `CallTimes.swift`, `RTCSound.swift` mit Tests; Doku.
