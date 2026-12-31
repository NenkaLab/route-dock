# Erste Schritte

RouteDock führt Proxys, VPN-Server und Tunnel nebeneinander aus. Auf der Fläche verbinden Sie Blöcke für den **Eingang**, über die Datenverkehr hereinkommt, mit Blöcken für den **Ausgang**, über die er hinausgeht. Ein Weg vom Eingang zum Ausgang ist eine **Karte**. Jede Karte wird einzeln ein- und ausgeschaltet.

## Eine Karte erstellen

1. Klicken Sie auf **Start** auf **Neue Karte**.

2. Wählen Sie, wofür sie gedacht ist: **Apps auf diesem PC**, **Ganzer PC** oder **Handy und andere Geräte**.

3. Wählen Sie den Ausgang: direkt, ein Freigabelink, ein Abonnement, ein bekannter Proxy-Server oder ein Block auf der Fläche.

4. Prüfen Sie Name und Port und klicken Sie auf **Erstellen und starten**. Die Karte startet und die Verbindung wird getestet.

## Die Karte benutzen

- **Browser und Apps**: Rechtsklick auf den Eingangsblock → **Clients verbinden** → **Adresse/Link für Clients kopieren**, dann in die Proxy-Einstellungen der App eintragen.
- **Der ganze PC**: Rechtsklick auf einen Block mit HTTP oder SOCKS5 + HTTP → **Clients verbinden** → **Als PC-Proxy verwenden**. Die vorherige Einstellung kehrt zurück, wenn die Karte stoppt oder RouteDock beendet wird.
- **Programme ohne Proxy-Einstellung**: **Portweiterleitung** für eine einzelne Adresse oder **TUN** für alle Programme.
- **Handys und andere PCs**: siehe Kapitel „Andere Geräte“.

## Der Hauptschalter

Der große Schalter auf **Start** gilt für alle Karten. Ist er aus, lehnen laufende Karten neue Verbindungen ab und trennen die offenen. Der Zustand jeder einzelnen Karte bleibt erhalten.

## Infobereich

- Nach dem Schließen des Fensters laufen die Karten im Infobereich weiter. Soll RouteDock dabei beendet werden, aktivieren Sie unter Einstellungen → **Anzeige** die Option **Mit X-Schaltfläche beenden**.
- Ein Linksklick auf das Symbol öffnet das Statusfenster mit Hauptschalter, Geschwindigkeit, IF-Schaltern und Gruppen.
- Das Rechtsklick-Menü enthält die Karten, **Alle stoppen** und **Beenden**.

# Fläche

## Blöcke hinzufügen und verbinden

- Klicken Sie in der Symbolleiste auf **+** oder mit rechts auf eine leere Stelle, um einen Block hinzuzufügen.
- Ziehen Sie von einem Ausgangspin zum Eingangspin eines anderen Blocks, um beide zu verbinden.
- Ein Doppelklick öffnet den Block zum Bearbeiten. Starten, Kopieren, Messen und Gruppieren stehen im Rechtsklick-Menü.
- Verschieben Sie die Ansicht mit der mittleren Maustaste und zoomen Sie mit dem Mausrad. **Einpassen** zeigt alle Blöcke.

## Linien

- Ziehen Sie eine Linie am Ende, um sie an einen anderen Pin zu setzen. Auf einer leeren Stelle losgelassen, wird sie getrennt.
- Ein Doppelklick auf eine Linie setzt einen Knickpunkt. Ausgewählt lässt er sich mit Entf löschen.
- **Linienform** im Menü der Fläche wechselt zwischen Kurven, rechten Winkeln und Geraden. Das Menü einer Linie ändert nur diese.
- Mit **Datenfluss** werden Linien umso dicker, je mehr Daten fließen.

## Ordnung schaffen

- **Blöcke gruppieren** legt die ausgewählten Blöcke in einen benannten Rahmen, der sich zu einem Block einklappen lässt. Mit gedrückter Alt-Taste ziehen Sie Blöcke hinein oder heraus.
- **Durchleitung** fasst viele Linien in einem Kasten zusammen, ein **Funkpaar** verbindet zwei entfernte Blöcke ohne Linie.
- **Notiz** legt Text auf die Fläche, **Minikarte** zeigt das Ganze mit seinen Zonen in einer Ecke, bei einer großen Fläche nur die Umgebung der Ansicht. Die Schaltfläche unten rechts darin öffnet eine **Karte** über der ganzen Fläche: Mit dem Mausrad zoomen, durch Ziehen verschieben und mit einem Klick auf eine Zone oder eine freie Stelle dorthin springen.
- Mit **Am Raster ausrichten** rasten Blöcke, Linienpunkte und Notizen beim Ziehen am Raster ein.
- Oben rechts steht, **wo die Mitte der Ansicht liegt**: zuerst der Chunk, dann die Stelle darin. Ein Klick darauf führt zu anderen Koordinaten. Ein Chunk umfasst 16 × 16 Rasterfelder mit einem dünnen + in der Mitte, und ein schraffierter Rand zeigt das Ende der Fläche.
- **Zone** im Menü der Fläche gibt einem Bereich einen Namen. Ziehen Sie, um seine Chunks zu malen (mit Umschalt ein Rechteck), und wählen Sie Name und Farbe. Die Zone in der Mitte der Ansicht steht neben den Koordinaten; ab zwei Zonen führt eine Listenschaltfläche links neben der Werkzeugleiste (auf kleinen Bildschirmen rechts) zu ihnen. Ein Rechtsklick in einer Zone ändert oder löscht sie.

## Blöcke wiederverwenden

- **Bausteine** speichern eine Kopie der ausgewählten Blöcke. Eingefügte Kopien sind unabhängig, Passwörter müssen neu eingegeben werden.
- **Prefabs** bleiben verbunden. Ändern Sie eine Kopie und übernehmen Sie die Änderungen über das Menü **Prefab** in alle Kopien. Was Sie in anderen Kopien von Hand geändert haben, bleibt.
- **Profile** speichern die ganze Fläche unter einem Namen, etwa Zuhause und Büro. Beim Wechsel wird die aktuelle Fläche zuerst gespeichert.
- **Clash- / sing-box-Konfiguration importieren** macht aus Servern, Gruppen und Regeln Blöcke. Was keinen passenden Block hat, steht im Protokoll.
- Profile, Bausteine und Prefabs lassen sich als Datei speichern. Eine Profildatei hat immer ein Passwort. Ohne Passwort enthalten Dateien mit Bausteinen oder Prefabs keine Passwörter und Schlüssel, Serveradressen bleiben aber lesbar.

## Prüfmodus

**Verbindung prüfen** zeigt, ob ein Block einen anderen erreicht, und wenn nicht, warum. **Regeln testen** nennt für eine Website oder Adresse die Regel, die gilt.

## Tasten

| Taste | Aktion |
|---|---|
| Strg+Z / Strg+Y | Rückgängig / Wiederholen |
| Strg+F | Block suchen |
| Strg+A | Alles auswählen |
| Strg+D | Duplizieren |
| Strg+G | Gruppieren |
| F2 | Umbenennen |
| Eingabe | Bearbeiten |
| Entf | Löschen |
| Pfeiltasten | Ausgewählte Blöcke verschieben |
| Strg+Pfeiltasten | Zum nächsten Block |
| Strg+0 | Einpassen |

# Blöcke

## Eingang

| Typ | Hinweise |
|---|---|
| SOCKS5, HTTP, SOCKS5 + HTTP | Benutzername und Passwort optional. HTTP und SOCKS5 + HTTP eignen sich als PC-Proxy |
| SOCKS4 / 4a | Ohne Passwort, daher nur auf diesem PC verwenden |
| HTTPS | Ein HTTP-Proxy über TLS |
| Shadowsocks-, Hysteria2-, VLESS-, VMess-, Trojan-, TUIC-, AnyTLS-Server | Clients verbinden sich per Freigabelink oder QR-Code |
| WireGuard-, OpenVPN-Server | Gerät hinzufügen und ihm die Datei `.conf` oder `.ovpn` geben |
| Portweiterleitung | Leitet einen Port an eine feste Adresse weiter, über TCP, UDP oder beides |
| DNS-Server | Antwortet diesem PC oder anderen Geräten |
| TUN | Nimmt den Verkehr aller, ausgewählter oder aller übrigen Programme an. Braucht Administratorrechte |

- **Lauschadresse**: `127.0.0.1` nimmt nur diesen PC an, `0.0.0.0` auch andere Geräte.
- **Seitennamen erkennen** liest den Namen aus der Verbindung. So gelten Domainregeln auch für Programme, die sich über eine IP-Adresse verbinden.
- **PAC-Datei-Port** stellt unter `http://<Adresse>:<Port>/proxy.pac` eine Datei für die automatische Proxy-Einrichtung bereit.
- Zeitplan, monatliches Limit, DNS und zugelassene Domains lassen sich je Karte festlegen.
- Auch die DNS-Abfragen der Programme, die eine TUN-Karte nicht annimmt, laufen über die Karte. Ein VPN mit Kill-Switch kann neue Verbindungen ins TUN blockieren.

## Ausgang

| Typ | Hinweise |
|---|---|
| Direct | Direkt von diesem PC. Netzwerkkarte und Reihenfolge von IPv4 / IPv6 sind wählbar |
| HTTP, HTTPS, SOCKS4, SOCKS5 | Ein Proxy-Server |
| Shadowsocks | 2022- und AEAD-Verfahren, mit obfs, v2ray-plugin oder ShadowTLS |
| Hysteria2, Hysteria | QUIC. Hysteria2 unterstützt Salamander und Port-Hopping |
| VLESS, VMess, Trojan | TLS, WebSocket, gRPC, HTTPUpgrade, HTTP und QUIC. VLESS auch mit REALITY und Vision |
| AnyTLS, TUIC | Tunnel über TLS und QUIC |
| WireGuard | Liest eine `.conf`-Datei |
| SSH | Passwort oder privater Schlüssel. Nur TCP |
| Abonnement | Lädt die Serverliste eines Anbieters und nutzt den schnellsten oder den gewählten Server |
| Gruppe | Mehrere Ausgänge als einer |
| Block | Lehnt Verbindungen auf die gewählte Art ab |

- **Über** leitet die Verbindung des Ausgangs durch einen anderen Ausgang.
- **Netzwerkschnittstelle** bestimmt die Netzwerkkarte, einen VPN-Adapter oder eine Direktleitung.
- **Vom Server erkennen** trägt die SNI ein und zeigt den Fingerabdruck des Zertifikats. Bei einem selbstsignierten Zertifikat schalten Sie die Prüfung aus und heften den Fingerabdruck an.
- **Verbindung prüfen** testet die Einstellungen im Editor, bevor sie gespeichert werden.

## Freigabelinks und Abonnements

- Kopieren Sie einen Freigabelink und wählen Sie im Menü der Fläche **Aus einem Freigabelink (Zwischenablage)**, um daraus einen Block zu machen. Gelesen werden Links mit `ss`, `vless`, `vmess`, `trojan`, `anytls`, `tuic`, `hysteria2`, `hysteria`, `socks` und `http`.
- Ein Abonnement liest Listen von Freigabelinks und Clash-YAML. Ist die Liste leer, stellen Sie **Abrufen als** auf Clash oder v2rayN.

# Routing

## Router

Regeln werden von oben geprüft, die erste passende gilt. Was zu keiner Regel passt, geht an **Standard**.

1. Rechtsklick auf die Fläche → **Router hinzufügen** → **Router**.

2. Verbinden Sie eine Karte mit dem Eingang und doppelklicken Sie auf den Router.

3. Klicken Sie auf **Regel hinzufügen** und wählen Sie eine Vorlage oder eine leere Regel. Bedingungen kommen mit **Bedingung hinzufügen** dazu.

4. Wählen Sie unter **dann →**, wohin der Verkehr geht.

| Bedingung | Beispiel |
|---|---|
| Domain | `example.com`, mit oder ohne Subdomains |
| Domain-Stichwort | `video` |
| IP / Bereich | `10.0.0.0/8` |
| GeoIP-Land | `kr, jp` |
| Geosite-Kategorie | `netflix, category-ads-all` |
| Zielport | `443, 8000-9000` |
| Programm | `chrome.exe`. Nur auf diesem PC |
| Client-IP / Bereich | `192.168.0.10` |
| Von Karten | Nur Verkehr der genannten Karten |
| Regelliste | Eine Liste von sing-box, Clash, AdGuard oder hosts, als URL oder Datei |

Innerhalb einer Regel genügt eine der Zielbedingungen (Domain, IP, Land, Kategorie, Liste). Port, Programm, Client und Karte müssen zusätzlich passen.

## IF

Ein IF-Block hat zwei Ausgänge, **dann** und **sonst**. Er entscheidet nach einer Bedingung oder nach einem Schalter, den Sie selbst umlegen. Mit dem Ausgang an **dann** und Block an **sonst** wirkt der Schalter als Kill-Switch. Er lässt sich auch über Start, Infobereich, Tastenkürzel, Zeitplan oder Routine umlegen.

## Gruppe

- **Automatisch der schnellste**: misst die Mitglieder und nutzt das schnellste.
- **Failover in Reihenfolge**: wechselt zum nächsten Mitglied, wenn das aktuelle nicht mehr antwortet.
- **Manuell (eines wählen)**: nutzt das gewählte Mitglied, auch über Infobereich oder Tastenkürzel wählbar.

## DNS

Ein DNS-Block sitzt direkt hinter einer Karte und übernimmt ihre Namensauflösung: mehrere Server (UDP, TCP, DoT, DoH, DoQ, HTTP/3), Regeln nach Domain und feste Einträge. Jeder Server kann über einen eigenen Ausgang gefragt werden.

## Ketten

Wählen Sie unter **Über** einen anderen Ausgang, um durch ihn zu verbinden. Einige Kombinationen gehen nicht:

- Hysteria und Hysteria2 können nicht durch einen anderen Ausgang.
- WireGuard und TUIC brauchen UDP und können daher nicht durch einen HTTP-, HTTPS- oder SOCKS4-Proxy.

# Andere Geräte

## Andere Geräte zulassen

1. Setzen Sie die Lauschadresse des Eingangs auf `0.0.0.0`.

2. Legen Sie Benutzername und Passwort fest. Sonst kann jeder im Netzwerk die Karte benutzen.

3. Rechtsklick auf den Block → **Clients verbinden** → **QR-Code für Clients** oder **Adresse/Link für Clients kopieren**, dann auf dem Gerät hinzufügen.

Meldet der Block, dass die Windows-Firewall andere Geräte blockiert, wählen Sie in seinem Menü **In der Windows-Firewall erlauben**. Für Verbindungen von außen wählen Sie im Menü **Port am Router öffnen** (der Router braucht UPnP) oder leiten Sie den Port selbst weiter. Karten ohne Authentifizierung und DNS-Karten lassen sich nicht öffnen. WireGuard, Hysteria2 und TUIC nutzen UDP.

## Abonnement

Aktivieren Sie unter Einstellungen → **Fernzugriff** das **Abonnement für andere Geräte** und fügen Sie die Adresse in der App des Geräts hinzu. Alle laufenden Server-Karten kommen zusammen an. Für Clash-Apps hängen Sie `/clash` an die Adresse an. WireGuard und OpenVPN sind nicht enthalten. Die Adresse enthält die Passwörter, geben Sie sie nicht weiter.

## Web-App

Die Web-App ist das RouteDock-Fenster im Browser. Sie braucht die App-Sperre und ein Webkonto.

1. Aktivieren Sie die Sperre unter Einstellungen → **App-Sperre**.

2. Fügen Sie unter Einstellungen → **Fernzugriff** ein Konto hinzu und wählen Sie, was es darf.

3. Aktivieren Sie **Web-App**. Auf diesem PC öffnet sie sich unter der angezeigten Adresse.

4. Für Handys und andere PCs wählen Sie unter **HTTPS** ein Zertifikat und aktivieren **Andere Geräte**.

- Bei einem selbstsignierten Zertifikat warnt der Browser beim ersten Besuch. Mit einer Domain holt Let's Encrypt ein vertrauenswürdiges Zertifikat und erneuert es. Wenn Sie die DNS-Einträge manuell hinzufügen, werden Sie stattdessen an die Erneuerung erinnert.
- **Nur registrierte Geräte** lässt ein neues Gerät warten, bis Sie es zulassen.
- **Nur mit einer Karte verbundene Geräte** nimmt nur Geräte an, die schon mit einer Karte dieses PCs verbunden sind.
- Unter Windows zeigt die Zeile **Windows-Firewall**, ob andere Geräte zugelassen sind. Dort erlauben Sie den Zugriff oder heben die Erlaubnis auf.
- Für den Zugriff aus dem Internet wählen Sie in der Zeile **Router-Port** **Port öffnen** und nutzen die angezeigte Adresse. Der Router braucht UPnP und eine öffentliche Adresse. Der Port wird geschlossen, wenn RouteDock beendet wird.
- **Zertifikat für andere Geräte** zeigt die Anmeldeseite nur Geräten mit einer hier erstellten Datei.
- **Mein Konto** im Browser ändert das Passwort und fügt einen Zwei-Schritt-Code oder Passkey hinzu. Passkeys brauchen eine Domain und ein vertrauenswürdiges Zertifikat.
- Wer die Fläche geöffnet hat, sieht die Zeiger der anderen, ihre Auswahl und Blöcke, Linien und Notizen, während sie bewegt werden. Ein Klick auf einen Kreis oben links führt zum Zeiger, ein Rechtsklick lässt Sie ihm folgen. Im Fenster des PCs gibt es dort auch **Bearbeiten sperren**, für alle Geräte des Kontos, und **Abmelden lassen**.
- **Chat**: Sind andere auf der Fläche und ist kein Block ausgewählt, drücken Sie die Eingabetaste oder die Chat-Schaltfläche unten rechts. Die Eingabetaste sendet. Nur wer die Fläche gerade offen hat, bekommt eine Nachricht; sie wird nicht gespeichert, wer später kommt, sieht sie also nicht.
- Gespeicherte Passwörter und Schlüssel werden nie an den Browser gesendet.

# Automatisierung

## Routinen

Eine Routine führt ihre Schritte der Reihe nach aus, sobald etwas sie auslöst. Klicken Sie auf der Seite **Routinen** auf **Routine hinzufügen**.

| Teil | Was Sie festlegen |
|---|---|
| **Wann** | Der Auslöser: Uhrzeit, Netzwerk, eine antwortende Adresse, Karte, Schalter, andere Routine. Ohne Auslöser läuft sie nur mit **Jetzt ausführen** |
| **Nur wenn** | Bedingungen, die kurz vor dem Start geprüft werden |
| **Was sie tut** | Schritte: Profil laden, Karte, Schalter oder RouteDock ein- oder ausschalten, Gruppenmitglied wählen, benachrichtigen, warten oder mit **Wenn** verzweigen |
| **Wenn es vorbei ist** | Alles so lassen, Geändertes zurücksetzen oder andere Schritte ausführen |

- **Dieses Netzwerk** trägt das aktuelle Netzwerk ein, **Jetzt prüfen** testet eine Adresse sofort.
- **Nicht** kehrt eine Bedingung um.
- Läuft eine TUN-Karte, wählen Sie für Adressprüfungen einen Netzwerkadapter. Sonst kann das TUN selbst antworten.

## Zeitpläne

Karten, IF-Schalter und manuelle Gruppen haben im Editor einen **Zeitplan**. Er folgt der Uhr dieses PCs, solange RouteDock läuft.

## Tastenkürzel und Verknüpfungen

- **Tastenkürzel** unter Einstellungen → **System und Start** wirken in jedem Programm: RouteDock ein- oder ausschalten, einen Schalter umlegen oder eine Gruppe zum nächsten Mitglied wechseln.
- Unter Windows legt **Desktopverknüpfung erstellen** im Menü einer Karte, eines Schalters oder einer Routine diese Aktion auf den Desktop. Ist RouteDock gesperrt, wird nur für diese Aktion entsperrt.

## Befehlszeile

`routedock-ctl` steuert das laufende RouteDock aus einem Terminal oder Skript.

| Befehl | Aktion |
|---|---|
| `routedock-ctl status` | Karten, Schalter und Gruppen anzeigen |
| `routedock-ctl start <Karte>` | Karte starten. Auch `stop` und `restart`, mit `all` für alle Karten |
| `routedock-ctl switch <Name> on` | IF-Schalter einschalten. Auch `off` und `toggle` |
| `routedock-ctl group <Name> <Mitglied>` | Gruppenmitglied wählen |
| `routedock-ctl profile <Name>` | Profil laden |
| `routedock-ctl routine <Name> run` | Routine ausführen |

Die vollständige Liste steht unter Einstellungen → **Über** → **Befehlszeile**.

# Überwachung

## Statistik und Verbindungen

- **Statistik** zeigt den Verkehr gesamt, je Karte oder je Ausgang, live oder für die letzte Stunde, den letzten Tag oder Monat.
- **Verbindungen** listet offene Verbindungen mit Programm, Karte, Regel und Ausgang. Sie lassen sich einzeln oder alle zusammen trennen.

## Netzwerktest

- **Verbindungstest** öffnet bekannte Websites über eine Karte und zeigt die Dauer jedes Schritts. Eigene Websites lassen sich hinzufügen.
- **Geschwindigkeitstest** misst Download, Upload und Latenz einer Karte oder eines Ausgangs. **Ping unter Last** zeigt, wie stark die Verzögerung bei voller Leitung wächst.

## Einen Ausgang prüfen

Im Rechtsklick-Menü eines Ausgangsblocks:

- **Latenz messen** und **Geschwindigkeit testen (Download und Upload)** zeigen das Ergebnis am Block.
- **Ausgangs-IP und DNS prüfen** zeigt die Adresse, die Websites sehen, und die genutzten DNS-Server. Liegen sie in verschiedenen Ländern, erscheint eine Warnung.
- **Ausgänge überwachen** unter Einstellungen → **Karten und DNS** meldet, wenn ein Ausgang nicht mehr antwortet.

## Protokoll

- Filtern Sie nach Karte und Art oder suchen Sie mit Strg+F.
- Rechtsklick auf eine Verbindung → **Weg auf der Arbeitsfläche zeigen** zeigt die durchlaufenen Blöcke.
- Unter Einstellungen → **Logs und Sicherung** lassen sich Protokolle in Dateien speichern, auf Wunsch mit verborgenen Adressen. Warnungen und Fehler bleiben immer 7 Tage erhalten.

# Einstellungen und Sicherung

Änderungen gelten nach **Übernehmen** oder Strg+S. Strg+F durchsucht alle Einstellungen.

## Start und Updates

- **Bei Anmeldung starten** startet RouteDock im Infobereich.
- **Als Administrator ausführen** (Windows) erspart die Nachfrage bei jedem Start einer TUN-Karte.
- **Externen Zugriff blockieren** (Windows) fügt eine Firewall-Regel hinzu, die andere Geräte von allen Karten fernhält.
- **Automatisch nach Updates suchen** prüft einmal am Tag. Installierte Versionen aktualisieren sich in der App.

## Sicherung

- **Einstellungen sichern** speichert Blöcke, Einstellungen, Profile, Bausteine und Prefabs in einer verschlüsselten `.rdconf`-Datei. Ohne ihr Passwort lässt sie sich nicht öffnen.
- Beim Wiederherstellen überschreibt **Ersetzen** alles, **Hinzufügen** setzt die Blöcke neben Ihre. Ersetzte Profile, Bausteine und Prefabs kommen mit Rückgängig nicht zurück.
- Dateien von **Einstellungen automatisch sichern** öffnen sich nur mit diesem Benutzerkonto. **Auf anderen PCs wiederherstellbar** hebt das auf, die Datei enthält die Passwörter dann aber im Klartext.
- Öffnen Sie nur Dateien von Personen, denen Sie vertrauen. Ihr Verkehr geht dorthin, wo die Datei es vorgibt.

## Ordner der Einstellungen

| System | Ordner |
|---|---|
| Windows | `%APPDATA%\RouteDock` |
| macOS | `~/Library/Application Support/RouteDock` |
| Linux | `~/.config/RouteDock` |

Für einen anderen Ordner setzen Sie die Umgebungsvariable `ROUTEDOCK_HOME`. Passwörter und Schlüssel werden verschlüsselt gespeichert.

# App-Sperre

Die App-Sperre verschlüsselt alle Einstellungen und fragt beim Öffnen des Fensters und vor Änderungen nach. Karten laufen auch gesperrt weiter.

## Einschalten

1. Fügen Sie unter Einstellungen → **App-Sperre** eine Entsperrmethode hinzu.

2. Schreiben Sie die **Wiederherstellungsphrase** auf. Sie öffnet die Einstellungen, wenn alle anderen Methoden verloren sind. Ohne sie sind die Einstellungen dann nicht wiederherstellbar.

3. Legen Sie fest, wann gesperrt wird: nach einer Zeit ohne Eingabe oder zusammen mit dem Computer.

## Entsperrmethoden

| Methode | Funktioniert auf |
|---|---|
| Passwort | Jedem PC |
| PIN | Diesem PC und Benutzerkonto |
| Schlüsseldatei | Jedem PC. Am besten auf einem USB-Stick |
| Windows Hello, Touch ID, Fingerabdruck | Diesem PC und Benutzerkonto |
| Sicherheitsschlüssel (FIDO2), YubiKey | Jedem Windows-PC |
| Handy-Passkey | Diesem PC und Benutzerkonto |
| Vertrauenswürdiges Netzwerk, Firmen-Schlüsselserver, Dieses Betriebssystemkonto | Startet die Karten ohne Nachfrage. Das Fenster fragt weiterhin |

Jede einzelne Methode öffnet die Sperre, fügen Sie also mindestens zwei hinzu.

## Mehr Schutz

- **Zwei-Schritt-Code** verlangt zusätzlich den Code einer Authenticator-App.
- **Admin-Sperre** lässt nur die Methoden des Admins Einstellungen ändern. Die anderen öffnen nur RouteDock.
- **Sperre pausieren** setzt das automatische Sperren für eine Weile aus.
- **Nach Fehlversuchen löschen** löscht die Einstellungen nach der festgelegten Zahl falscher Versuche.

# Direktleitung

Eine Direktleitung schickt ausgewählte Blöcke direkt über eine Netzwerkkarte hinaus, auch wenn ein VPN oder TUN das Netzwerk des ganzen PCs übernimmt.

Dieser Verkehr zeigt Ihre echte IP-Adresse und ist nicht durch das VPN geschützt. In einem Firmen- oder Schulnetz kann das gegen Regeln verstoßen. Die Verantwortung für die Nutzung liegt bei Ihnen.

## Einrichten

1. Fügen Sie unter Einstellungen → **Direktleitung** eine VM hinzu und wählen Sie ihre Netzwerkkarte.

2. Lesen Sie den Hinweis, setzen Sie das Häkchen und erstellen Sie die VM. Beim ersten Mal wird das VM-Abbild heruntergeladen.

3. Wählen Sie im Editor eines Ausgangsblocks unter **Netzwerkschnittstelle** die Direktleitung.

## Voraussetzungen

| System | Benötigt |
|---|---|
| Windows, **Schnell (Hyper-V)** | Pro, Enterprise oder Education und Administratorrechte |
| Windows, **Kompatibel (QEMU)** | Jede Edition. Ein zusätzlicher Download in den Einstellungen und [Npcap](https://npcap.com), das Sie selbst installieren |
| Linux | `ip` (iproute2) und `pkexec`. Nutzt einen Netzwerk-Namensraum statt einer VM |
| macOS | Apple Silicon |

Mit Hyper-V erscheint die VM am Router als eigenes Gerät. Vergibt Ihr Anbieter nur eine Adresse je Anschluss, bekommt sie womöglich keine.

## Wenn keine Verbindung zustande kommt

- **Jetzt prüfen** testet die VM sofort und zeigt ihren Zustand.
- **Automatisch wiederherstellen** fragt die Adresse neu an und startet danach die VM neu.
- Schlägt Hyper-V weiter fehl, wählen Sie unter **So laufen die VMs** die Option **Kompatibel (QEMU)**.

# Fehlerbehebung

| Problem | Lösung |
|---|---|
| Eine Karte startet nicht | Lesen Sie den Grund auf der Karte. Ist der Port belegt, ändern Sie ihn oder schließen Sie das andere Programm |
| Verbunden, aber keine Website öffnet sich | Prüfen Sie den Hauptschalter auf Start, dann die Regeln des Routers und die zugelassenen Domains. **Regeln testen** zeigt, welche Regel gilt |
| Andere Geräte können sich nicht verbinden | Setzen Sie die Lauschadresse auf `0.0.0.0`, erlauben Sie die Verbindung in der Firewall und leiten Sie für Zugriff von außen den Port weiter |
| Fehler bei Zertifikat oder Servername | Klicken Sie im Editor des Ausgangs auf **Vom Server erkennen** |
| Ein Abonnement ist leer | Stellen Sie **Abrufen als** auf Clash oder v2rayN |
| TUN startet nicht | Erlauben Sie die Administratorabfrage. Hilft das nicht, wechseln Sie den Stack |
| IPv6 fällt mit TUN aus | Schalten Sie **Strikte Route** aus |
| Ein Ausgang ist langsam oder instabil | Vergleichen Sie ihn mit anderen über **Latenz messen** und **Geschwindigkeitstest** |
| Das Passwort der App-Sperre ist vergessen | Nutzen Sie eine andere Entsperrmethode oder die Wiederherstellungsphrase |

## Hilfe

- Fehler und Ideen: [Issue öffnen](https://github.com/NenkaLab/route-dock/issues)
- Sicherheitsprobleme: [vertraulich melden](https://github.com/NenkaLab/route-dock/security/advisories/new)
- Probleme mit der Barrierefreiheit: [hier melden](https://github.com/NenkaLab/route-dock/issues/new?template=accessibility.yml)
