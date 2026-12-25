# Auftrag an den Mac: Nr. 30 eingrenzen (kein Name nach einer Stunde Sperre)

Zu `2026-12-24-ergebnis-anrufe-klingeln-mac.md`, Nr. 30. **Nur lesen, nichts am Code ändern.**
Die `klingeln*.logarchive` auf dem Schreibtisch werden dafür gebraucht: nicht löschen.

## Verdacht (nicht bewiesen)

Das iPhone verlässt nach langer Sperre das WLAN, und der Weckruf kommt über Mobilfunk. Dort ist der Server nur
durch das VPN erreichbar. Bis das WLAN oder das VPN steht, sind die 8 s um, die der Kern auf den Server wartet.

Zum VPN: Das Kontrollzentrum zeigte es als aus. In WireGuard ist der Schalter des Tunnels gelb, daneben steht
„Inaktiv“ mit dem Zusatz für „On-Demand“ (nach den Versuchen abgelesen). Der Tunnel ist also gerade aus, iOS darf
ihn aber von selbst starten, wenn die eingestellte Regel passt.

## Was zu tun ist

Mit `/usr/bin/log show --info --debug` das Log des **ganzen iPhones** ansehen, nicht nur das von Trail; auch
`wifid`, `configd`, `symptomsd`, `nesessionmanager`, die Erweiterung von WireGuard und `com.apple.network`.

| Zeitraum (2026-12-25) | |
|---|---|
| 19:10:40 bis 19:11:20 | rot |
| 20:40:20 bis 20:41:20 | rot |
| 17:06:55 bis 17:07:15 | grün, zum Vergleich |

Fragen, für jeden Zeitraum und jeweils mit Uhrzeit und Logzeile:

1. War das WLAN (`en0`) verbunden, als `push arrived` kam?
2. Wenn nicht: Wann hatte es wieder eine Adresse, oder kam es gar nicht?
3. Welche Schnittstelle nennen die `com.apple.network:path`-Zeilen von Trail (`en0`, `pdp_ip0`, `utun`), und wann
   kommen sie?
4. War das VPN aus, an, oder hat iOS es von selbst gestartet („On-Demand“)? Wann begann der Start, wann stand es?
5. Wurde Trail ein Netzzugriff verweigert (lokales Netzwerk, Mobilfunk für die App aus)?

Dazu am iPhone ablesen: In WireGuard den Tunnel antippen. Was steht unter „On-Demand“ (WLAN, Mobilfunk, welche
Ausnahmen für Netze)? Nur ablesen, nichts umstellen.

Fehlt ein Zeitraum in den Archiven, das so eintragen.

## Antwort

Unten eintragen, committen und pushen. Das Repository ist öffentlich: keine Adressen, Namen von WLANs oder
Tunneln, Kennungen oder Schlüssel, auch nicht in den Logzeilen; durch `<…>` ersetzen.

| Frage | 19:10 (rot) | 20:40 (rot) | 17:07 (grün) |
|---|---|---|---|
| 1 | | | |
| 2 | | | |
| 3 | | | |
| 4 | | | |
| 5 | | | |

Regel für „On-Demand“ am iPhone:
