# Einstellungen: die Navigation, Name und Zeile jeder Seite, und die Seite Allgemein.

## Navigation

settings-title = Einstellungen
settings-open-tooltip = Einstellungen (⌘,)
settings-back = Zurück zu den Threads
settings-palette-page = Einstellungen: { $page }
settings-open-page = { $page } öffnen
settings-group-project = Projekt
settings-group-app = App
settings-group-agents = Agenten
settings-group-your-data = Ihre Daten
settings-group-trek = Trek

settings-page-project = Projekt
settings-page-get-set-up = Einrichten
settings-page-general = Allgemein
settings-page-appearance = Darstellung
settings-page-notifications = Benachrichtigungen
settings-page-shortcuts = Tastenkürzel
settings-page-snapshots = App-Schnappschüsse
settings-page-plugins = Plugins
settings-page-agents = Agenten & Abos
settings-page-models = Modelle
settings-page-permissions = Berechtigungen
settings-page-skills = Skills
settings-page-connections = Verbindungen
settings-page-tools = Werkzeuge
settings-page-passwords = Passwörter & Schlüssel
settings-page-mobile = Telefon & Rechner
settings-page-import = Threads importieren
settings-page-updates = Updates
settings-page-privacy = Datenschutz
settings-page-about = Über

## Die Zeile unter dem Namen jeder Seite

settings-blurb-get-set-up = Was beim Einrichten von Trek noch fehlt, in beliebiger Reihenfolge. Nichts davon ist nötig, um einen Thread zu starten.
settings-blurb-general = Womit ein neuer Thread beginnt und wie sich die Eingabe verhält, während ein Agent arbeitet.
settings-blurb-appearance = Design, Textgröße, Hintergrundbild und Bewegung.
settings-blurb-notifications = Wie Trek Ihnen sagt, dass ein Agent fertig ist oder eine Entscheidung braucht.
settings-blurb-shortcuts = Alle Tastenkürzel in Trek, jedes nach Ihren Wünschen änderbar.
settings-blurb-snapshots = Bildschirmfotos, die Sie über das +-Menü der Eingabe oder mit ⌘⇧S anhängen.
settings-blurb-plugins = Eigene Looks, Begleiter, Klänge und Ansichten: Trek, wie Sie es möchten.
settings-blurb-agents = Trek startet den Agenten jedes Anbieters mit dem Login, den Sie schon haben, sodass Ihre Abos einfach funktionieren. Trek liest oder speichert diese Zugangsdaten nie.
settings-blurb-models = Modelle über die Abos unter Agenten hinaus: bezahlt per Schlüssel oder kostenlos auf { -this-computer(case: "dat") }.
settings-blurb-permissions = Wie viel jeder Agent tun darf, ohne zu fragen.
settings-blurb-skills = Anleitungen, die Ihre Agenten bei Bedarf laden. Schalten Sie einen Skill aus, sieht ihn kein Agent mehr; schalten Sie ihn ein, ist er wieder da.
settings-blurb-connections = Andere Apps, die Ihre Agenten nutzen können. Was hier an ist, geht an jeden neuen Thread.
settings-blurb-tools = { -os.kind ->
    [mac] Werkzeuge, die Trek Ihren Agenten selbst gibt: Computersteuerung, den iOS-Simulator, den Browser, Video und Sub-Agenten.
    [windows] Werkzeuge, die Trek Ihren Agenten selbst gibt: Computersteuerung, den Browser, Video und Sub-Agenten.
   *[other] Werkzeuge, die Trek Ihren Agenten selbst gibt: den Browser, Video und Sub-Agenten.
}
settings-blurb-passwords = Wo Ihre Passwörter und Schlüssel liegen. Agenten nutzen sie nur mit Ihrem Ja.
settings-blurb-mobile = Führen Sie Ihre Threads vom Telefon aus weiter: Sehen Sie, was jeder Agent tut, beantworten Sie Freigaben und Fragen, und lenken oder starten Sie Arbeit. Die Agenten laufen weiter auf { -this-computer(case: "dat") }.
settings-blurb-import = Trek liest die Threads, die andere Agenten auf { -this-computer(case: "dat") } ablegen, und ändert sie nie. So können Sie sie hier durchsehen und fortsetzen.
settings-blurb-updates = Trek sucht nach signierten Updates, bereitet sie im Hintergrund vor und installiert sie, wenn Sie neu starten oder beenden.
settings-blurb-updates-by-hand = Trek sagt Ihnen, wenn eine neue Version erschienen ist. Laden und installieren tun Sie sie selbst.
settings-blurb-privacy = Was Trek mit seinem Entwickler teilt, wenn Sie es erlauben, und was es nie tut.

## Allgemein

settings-general-language = Sprache
settings-general-language-note = Die Sprache, in der Trek angezeigt wird. Agenten antworten in der Sprache, in der Sie ihnen schreiben.
settings-general-language-system = Wie im System
settings-general-language-system-is = Wie im System ({ $language })

settings-general-agent = Agent
settings-general-agent-note = Neue Threads starten mit diesem Agenten. Jeder installierte Agent ist in der Eingabe nur einen Klick entfernt.
settings-general-agent-last = Zuletzt gewählt
settings-general-agent-last-note = Neue Threads starten mit dem Agenten, dem Konto, dem Modell und dem Denkaufwand, die Sie zuletzt in der Eingabe gewählt haben.
settings-general-model = Modell
settings-general-model-note = Lassen Sie den Standard des Agenten, um seiner Empfehlung zu folgen.
settings-general-model-default = Standard des Agenten
settings-general-effort = Denkaufwand
settings-general-effort-note = Mit mehr Aufwand denkt der Agent länger nach und verbraucht mehr von Ihrem Abo-Kontingent.
settings-general-recap = Agenten um eine Zusammenfassung bitten
settings-general-recap-note = Ein Agent, der etwas geändert hat, beginnt seine letzte Antwort mit dem, was erledigt ist, was noch fehlt und was er gefunden hat. Gilt für Sitzungen, die ab jetzt starten.
settings-general-artifacts = Interaktive Artefakte
settings-general-artifacts-note = Agenten dürfen mit Live-HTML antworten (ein 3D-Modell, eine Simulation, ein Bericht mit Tabs), das abgeschottet in einer Webansicht in der Antwort läuft. Eine Seite lädt Bibliotheken von cdnjs und Google Fonts; bevor sie von einer anderen Website lädt, fragt ihre Karte Sie. Wenn deaktiviert, erfahren Agenten nichts davon, und solche Blöcke erscheinen als Code. Gilt für Sitzungen, die ab jetzt starten.
settings-general-artifact-sites = Websites, von denen Seiten laden dürfen
settings-general-artifact-sites-note = Für diese haben Sie auf der Karte einer Seite „Immer erlauben“ gewählt. Jede Seite, die ein Agent schreibt, darf ohne Nachfrage von ihnen laden.
settings-remove = Entfernen

effort-off = Aus
effort-minimal = Minimal
effort-low = Niedrig
effort-medium = Mittel
effort-high = Hoch
effort-xhigh = Sehr hoch
effort-max = Maximal

settings-general-composer = Eingabe
settings-general-send-with = Senden mit
settings-general-send-with-return = ↩ sendet; ⇧↩ fügt eine neue Zeile ein.
settings-general-send-with-command = ↩ fügt eine neue Zeile ein; ⌘↩ sendet.
settings-general-send-return = ↩ Return
settings-general-send-command = ⌘↩ Befehl-Return
settings-general-send-enter = Enter
settings-general-send-ctrl-enter = Strg+Enter
settings-general-follow-up = Nachrichten, während ein Agent arbeitet
settings-general-follow-up-note = Lenken schiebt Ihre Nachricht beim nächsten Schritt des Agenten ein. Einreihen hält sie zurück, bis der Durchgang endet. ⌥↩ sendet eine Nachricht auf die andere Art.
settings-general-steer = Lenken
settings-general-queue = Einreihen
settings-general-voice-send = Per Sprache senden
settings-general-voice-send-note = Endet eine diktierte Nachricht mit „send it“, wird sie gesendet. Aus bleiben diese Wörter in der Nachricht, und Sie senden sie selbst.
settings-general-predict = Vorhersagen, was ich tippe
settings-general-predict-what = Grauer Text in der Eingabe vervollständigt das Wort, das Sie gerade tippen, und erscheint nur, wenn er wahrscheinlich stimmt. Tab oder { $word } übernimmt ihn, Esc blendet ihn aus.
settings-general-predict-on-device = Apples Modell auf dem Gerät schreibt ihn, also verlässt nichts { -this-computer(case: "acc") }, und es kostet nichts.
settings-general-predict-local = { $model } schreibt ihn, bereitgestellt von { $server } auf { -this-computer(case: "dat") }, also verlässt nichts das Gerät.
settings-general-predict-remote = { $model } schreibt ihn, bereitgestellt von { $server } unter { $at }. Das ist nicht { -this-computer }: Ist dies an, gehen die letzten Nachrichten des Threads und was Sie tippen an { $at }.
settings-general-predict-none = Nur ein Modell auf { -this-computer(case: "dat") } schreibt ihn, und derzeit ist keines verfügbar. { $why }
settings-general-compact = Claudes Kontext komprimieren bei
settings-general-compact-note = Claude-Modelle fassen das Gespräch zusammen, wenn es sich so vielen Tokens nähert, auch bei Modellen mit 1M Kontext. Aus überlässt es dem Agenten, und ein Fenster, das Sie selbst in Claude Code einstellen, hat Vorrang. Neue Sitzungen nutzen es.
settings-off = Aus
settings-general-usage-limit = Wenn ein Nutzungslimit erreicht ist
settings-general-usage-limit-ask = Der Thread pausiert, und eine Leiste über der Eingabe bietet an, ihn fortzusetzen, sobald das Limit zurückgesetzt wird.
settings-general-usage-limit-resume = Der Thread pausiert und macht eine Minute nach dem Zurücksetzen des Limits von selbst weiter.
settings-general-usage-limit-ask-option = Fragen
settings-general-usage-limit-resume-option = Beim Zurücksetzen fortsetzen
settings-general-wrap-up = Arbeit vor dem Nutzungslimit abschließen
settings-general-wrap-up-note = Ist das Limit eines arbeitenden Agenten fast aufgebraucht, bittet Trek ihn, die laufende Änderung fertigzustellen und zu sagen, was fehlt, damit er nicht mittendrin abbricht. Der Thread pausiert dann bis zum Zurücksetzen. Für Agenten, die ihre Nutzung melden: Claude Code, Codex und Devin.
settings-general-resume = Unterbrochene Threads beim Start fortsetzen
settings-general-resume-note = Schließt Trek oder stürzt es mitten in einem Durchgang ab, bietet der nächste Start diese Threads wieder an. Ist dies an, laufen sie von selbst weiter. Ein Thread, der auf Ihre Antwort wartet, wartet weiter, und ein Thread, den Sie gestoppt haben, bleibt gestoppt.
settings-general-resume-message = Nachricht beim Fortsetzen
settings-general-resume-message-note = Was ein fortgesetzter Thread geschickt bekommt. Mit „Fortsetzen“ an einem Thread können Sie sie vorher auch bearbeiten.
settings-general-usage-card = Nutzungskarte zeigt
settings-general-usage-card-note = Die Anbieter, die die Nutzungskarte in der Seitenleiste zeigt, bis zu drei auf einmal. Automatisch zeigt die ersten drei mit Nutzung. Auch die Taste … der Karte wählt sie aus.
settings-general-usage-automatic = Automatisch
settings-general-usage-automatic-with = Automatisch · { $names }
settings-general-usage-none = Keine
settings-general-usage-up-to-three = Bis zu 3 auf einmal
settings-general-usage-up-to-three-full = Bis zu 3 auf einmal – erst einen abwählen
settings-general-dictation-language = Diktiersprache
settings-general-dictation-language-note = Die Sprache, die Sie sprechen. „Erkennen“ ermittelt sie aus Ihren ersten Wörtern; eine auszuwählen ist sicherer.
settings-general-dictation-language-note-apple = Die Sprache, die Sie sprechen. Apples Spracherkennung hört jeweils nur auf eine Sprache.
settings-general-dictation-language-note-windows = Die Sprache, die Sie sprechen. Die Spracherkennung von Windows hört jeweils nur auf eine Sprache.
settings-general-dictation-detect = Erkennen
settings-general-dictation = Diktat
settings-general-dictation-downloading-note = Sprache wird auf { -this-computer(case: "dat") } mit { $model } zu Text. Das Sprachmodell wird geladen: { $progress }.
settings-general-dictation-on-disk-note = Sprache wird auf { -this-computer(case: "dat") } mit { $model } zu Text, also bleibt, was Sie sagen, auf dem Gerät. Das Sprachmodell belegt { $size }; entfernt, fragt das Mikrofon, bevor es neu geladen wird.
settings-general-dictation-not-downloaded-note = Sprache wird auf { -this-computer(case: "dat") } mit { $model } zu Text, also bleibt, was Sie sagen, auf dem Gerät. Der erste Klick auf das Mikrofon fragt, bevor das Sprachmodell ({ $size }) geladen wird.
settings-general-dictation-downloading = Wird geladen
settings-general-dictation-not-downloaded = Nicht geladen

settings-general-inbox = Eingang
settings-general-auto-title = Threads automatisch benennen
settings-general-auto-title-note = Nach der ersten Antwort schreibt ein kleines, schnelles Modell über Ihr Login bei Claude Code einen kurzen Titel. Wenn deaktiviert, ist der Titel der Anfang Ihrer ersten Nachricht.
settings-general-settle = Erledigte Threads ablegen
settings-general-settle-note = Gelesene Threads verlassen den Eingang nach dieser Zeit. Threads, die auf Sie warten, werden nie von selbst abgeschlossen.
settings-general-settle-never = Nie
settings-general-settle-days = { $days ->
    [one] 1 Tag
   *[other] { $days } Tage
}
settings-general-settle-week = 1 Woche
settings-general-settle-on-merge = Threads ablegen, wenn ihre Arbeit gemergt ist
settings-general-settle-on-merge-note = Ein Thread, der auf einem Branch committet hat, wird abgeschlossen, sobald dieser Branch in den Standard-Branch gemergt ist, hier oder auf origin, oder wenn Sie seinen Worktree im Git-Werkzeug mergen.

settings-general-terminal = Terminal
settings-general-open-links = Links öffnen in
settings-general-open-links-ask = ⌘-Klick auf einen Link im Terminal öffnet ihn. Beim ersten Mal wird gefragt, wo.
settings-general-open-links-built-in = ⌘-Klick auf einen Link im Terminal öffnet ihn im Browser-Werkzeug neben dem Chat.
settings-general-open-links-default = ⌘-Klick auf einen Link im Terminal öffnet ihn in Ihrem Standardbrowser.
settings-general-open-links-ask-option = Fragen
settings-general-open-links-built-in-option = Integrierter Browser
settings-general-open-links-default-option = Standardbrowser

settings-general-system = System
settings-general-keep-awake = Während Agenten arbeiten, { -the-computer(case: "acc") } wach halten
settings-general-keep-awake-note = Verhindert den Ruhezustand, bis jeder laufende Durchgang beendet ist, und bis zu 4 Stunden für einen Build oder Test, den ein Agent weiterlaufen lässt. Der Bildschirm kann sich trotzdem ausschalten.
settings-general-stay-in-tray = Trek im Infobereich behalten, wenn sein Fenster schließt
settings-general-stay-in-tray-note = { -os.kind ->
    [linux] Agenten arbeiten weiter, und Banner kommen weiterhin. Das Tray-Symbol oder ein erneutes Öffnen von Trek holt das Fenster zurück. Wenn deaktiviert oder wenn es auf dem Desktop kein Tray gibt, beendet das Schließen Trek, sobald nichts mehr arbeitet.
   *[other] Agenten arbeiten weiter, und Banner kommen weiterhin. Das Symbol im Infobereich oder ein erneutes Öffnen von Trek holt das Fenster zurück. Wenn deaktiviert, beendet das Schließen Trek, sobald nichts mehr arbeitet.
}
settings-general-stay-in-tray-needs-icon = Dafür muss das { -tray-icon } unter Benachrichtigungen an sein.
settings-general-setup = Einrichtung
settings-general-setup-note = Ihre Agenten, Schlüssel, Berechtigungen und Ihr Telefon, in beliebiger Reihenfolge. Nichts wird zurückgesetzt.
settings-general-setup-again = Einrichtung erneut durchgehen
settings-general-delete-all = Alle Trek-Daten löschen
settings-general-delete-all-note = Threads, Einstellungen, Notizen, Schlüssel, Kopplungen, Protokolle und alles andere, was Trek auf diesem Computer speichert; danach wird Trek beendet. Ihre Projekte und deren Dateien bleiben. Bevor etwas gelöscht wird, zeigt Trek, was gelöscht wird und was bleibt.
settings-general-delete-all-button = Alle Trek-Daten löschen …

## Warum die Vorhersage aus ist (Allgemein › Vorhersagen, was ich tippe)

predict-why-looking = Apples Modell auf dem Gerät wird gesucht.
predict-why-off = Apple Intelligence ist aus: Schalten Sie es in Systemeinstellungen › Apple Intelligence & Siri ein.
predict-why-downloading = Apples Modell auf dem Gerät wird noch geladen; die Vorhersagen beginnen, sobald es fertig ist.
predict-why-ineligible = Dieser Mac kann Apples Modell auf dem Gerät nicht ausführen.
predict-why-old = Apples Modell auf dem Gerät braucht macOS 26 oder neuer.
predict-why-unavailable = Apples Modell auf dem Gerät ist nicht verfügbar.
predict-why-or-a-server = { $why } Ein Modellserver geht auch: Starten Sie Ollama, LM Studio oder llama.cpp und schalten Sie dies dann ein.
predict-why-a-server = Starten Sie dafür Ollama, LM Studio oder llama.cpp und schalten Sie dies dann ein.
