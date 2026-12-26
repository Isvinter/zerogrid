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
| 1 | Ja. `apsd` 19:10:47.076 „is WiFi associated? YES“, der Push kam 19:10:47.192 „onInterface: NonCellular“; `push arrived` 19:10:47.336. | Ja. `apsd` 20:40:26.476 „is WiFi associated? YES“, 20:40:26.480 „Outstanding data received … onInterface: NonCellular“; `push arrived` 20:40:26.820. | Ja. Push 17:07:01.590 „onInterface: NonCellular“; `push arrived` 17:07:02.059. |
| 2 | Entfällt, WLAN war da. | Entfällt, WLAN war da. | Entfällt. |
| 3 | Die `nw_path`-Zeilen von Trail nennen keine Schnittstelle (`<private>`). Der Kernel nennt sie: `tcp connect outgoing: [<…>-><…>:8770] interface: en0` um 19:10:47.354 und 19:10:53.362. | Ebenso `en0`: 20:40:26.887, 20:40:27.362, 20:40:32.894, alle zu `<…>:8770`. | `en0`: 17:07:02.148, .194, .729, .770, alle zu `<…>:8770`. |
| 4 | Aus. `nesessionmanager` 19:10:46.906 „On Demand disconnect“, Tunnel `NESMVPNSessionStateIdle`; iOS hat ihn nicht gestartet. | Aus. 20:40:26.207 „No On Demand policies (pause 0, action 2)“, „On Demand disconnect“, „in state NESMVPNSessionStateIdle: received wake event“; kein Start. | Aus (`NESMVPNSessionStateIdle`, 17:05:42). |
| 5 | Nein. Keine Verweigerung für Trail (lokales Netzwerk, Mobilfunk) im Log; die Verbindung zum Server wird ja aufgebaut. | Nein, ebenso. | Nein. |

**Was stattdessen auffällt (Kernel, `com.apple.xnu.net.tcp`, alle Verbindungen von Trail zu `<…>:8770` über `en0`):**

| Zeitraum | Verbindung | Handshake | Dauer | Bytes rein/raus | wiederholt | SYN in/out |
|---|---|---|---|---|---|---|
| 17:07 grün | 17:07:02.148 | 13 ms | 11,1 s | 2149/2346 | 0 | 1/1 |
| 17:07 grün | 17:07:02.194, .729, .770 | 4–6 ms | 10–36 ms | 256/205, 301/93, 64/439 | 0 | 1/1 |
| 19:10 rot | 19:10:47.354 | 6 ms | 5,0 s | **0**/2104 | 7 | **3**/1 |
| 19:10 rot | 19:10:53.362 | 9 ms | 11,0 s | **0**/2893 | 10 | **4**/1 |
| 20:40 rot | 20:40:26.887 | 6 ms | 5,0 s | **0**/2104 | 7 | **3**/1 |
| 20:40 rot | 20:40:27.362 | 6 ms | 16,8 s | **0**/1302 | 13 | **5**/1 |
| 20:40 rot | 20:40:32.894 | 8 ms | 11,3 s | **0**/2893 | 10 | **4**/1 |

Das Netz ist also da, das SYN-ACK des Servers kommt nach 4–9 ms. Danach schickt der Server sein SYN-ACK immer wieder
(„SYN in“ 3 bis 5), kein einziges Byte kommt zurück, und das iPhone wiederholt fast jedes Paket. Der Server hat das
letzte ACK des Handshakes und die Daten offenbar nicht angenommen. Unter Linux ist das das Bild einer vollen
Accept-Warteschlange (oder eines Servers, der `accept()` nicht mehr aufruft): Der Kernel verwirft dann das ACK und
wiederholt das SYN-ACK. Der Weckpush kam trotzdem, und Kims bestehende Verbindung lief weiter. Vorschlag für Linux:
`ss -ltn 'sport = :8770'` (Recv-Q gegen Send-Q) und `nstat -az TcpExtListenOverflows TcpExtListenDrops` ansehen,
am besten nach einer Stunde Ruhe, und ob der Server dann neue Verbindungen annimmt (z. B. ein zweites Gerät
anmelden). Den VPN-Verdacht stützt das Log nicht.

Regel für „On-Demand“ am iPhone: im Log 20:40:26.207 „No On Demand policies“; Ablesung am iPhone folgt.

## Ursache und Lösung (Linux, 2026-12-25)

- **Keine volle Warteschlange:** `ListenOverflows` und `ListenDrops` stehen seit dem Start des Rechners auf 0.
- **Ursache:** Eine Aufzeichnung am Server zeigt die Pakete des iPhones im Fehlerfall mit der MAC des Routers als
  Absender. Das iPhone schickt sie also über den Router, der Server antwortet direkt. Der Router sieht nur die halbe
  Verbindung; das SYN kommt durch, das ACK und die Daten nicht. Nach WLAN aus und an geht das iPhone wieder direkt.
  Warum es nach einer Weile wechselt, ist offen. Mit dem Weckruf und Trail hat es nichts zu tun.
- **Lösung am Server:** Wer über den Router kommt, bekommt die Antwort über den Router
  (`apps/server/deploy/router-way.nft.example`, `docs/SERVER.md`, „Antworten über den Router“).
- **Geprüft:** im Nachbau mit drei Containern (ohne Regel kommt nichts an, mit Regel gehen Umweg und direkter Weg) und
  am echten Router mit einem Linux-Rechner, der absichtlich den Umweg nimmt: vorher Abbruch nach 5 s, nachher 40 von 40
  Anfragen gut. Mit dem iPhone selbst noch offen: Nr. 30 wiederholen.
