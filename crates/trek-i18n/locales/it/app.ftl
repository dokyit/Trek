## Agent updates

agent-update-via-installer = Con il suo programma di installazione
agent-update-via-registry = Tramite l’ACP Registry
agent-update-via = Tramite { $source }
agent-update-via-admin = { $via } · Windows ti chiederà di consentirlo
agent-update-installing = Trek installa { $new } accanto a { $old }, poi la avvia una volta per verificarla
agent-update-new-version = la nuova versione
agent-update-version-in-use = quella in uso
agent-update-checks-first = Prima controlla che cosa è installato
agent-update-waits-turn = Attende la fine del turno di { $agent }
agent-update-waits-background = Attende la fine delle attività in background di { $agent }
agent-update-next = In coda dopo l’aggiornamento in corso
agent-update-running-admin = Esecuzione di { $command } come amministratore in corso
agent-update-running = Esecuzione di { $command } in corso
agent-update-new-sessions = Le nuove sessioni lo usano
agent-updates-why = I nuovi modelli spesso richiedono l’ultima versione.
agent-update-registry-tip = Lo scarica dall’ACP Registry, ne controlla lo SHA-256 e mantiene la versione in uso finché la nuova non si avvia
agent-update-admin-tip = Esegue { $command } come amministratore
agent-update-tip = Esegue { $command }
agent-update-install = Aggiorna
agent-update-updating = In aggiornamento
agent-update-updated = Aggiornato
agent-update-hide-output = Nascondi output
agent-update-show-output = Mostra output
agent-updates-all = Aggiorna tutti
agent-updates-available = Aggiornamenti degli agenti disponibili

## Why the ACP Registry couldn't be read, or an agent installed from it

registry-unreachable = Impossibile raggiungere l’ACP Registry

## Why an agent's newest version isn't known: after "Couldn't check Codex:", its first letter made small

agent-feed-limited = Troppe richieste al feed delle versioni. Trek riproverà più tardi
agent-feed-nothing = Nessuna fonte da consultare
agent-feed-no-version = Nessuna versione in { $url }
agent-feed-offline = Sei offline o il feed delle versioni non ha risposto
agent-feed-unreachable = Impossibile raggiungere { $url }: { $error }
agent-feed-none = Il suo produttore non pubblica un feed delle versioni che Trek possa leggere
agent-feed-unlisted = Non è più elencato nell’ACP Registry, quindi resta com’è
agent-feed-no-build = La versione { $version } nell’ACP Registry non è disponibile per { $pc ->
    [yes] questo PC
   *[no] questo Mac
}

## How an agent's update failed. { $command } is a command line, or one of the first two

agent-update-devin-steps = passaggi del programma di installazione di { $agent }, senza la configurazione guidata
agent-update-registry-download = download di { $version } dall’ACP Registry da parte di Trek
agent-update-put-back = Impossibile installare { $new }, quindi è stato ripristinato { $old }.
agent-update-not-put-back = Impossibile installare { $new } e ripristinare { $old }: ora { $agent } non è installato. Esegui { $command } per installarlo.
agent-update-left-registry = { $agent } non è più installato dall’ACP Registry.
agent-update-not-listed = { $agent } non compare nella copia dell’ACP Registry usata da Trek. Ripeti il controllo prima di aggiornare.
agent-update-install-too-long = L’installazione di { $agent } { $version } ha richiesto più di 15 minuti, quindi Trek si è fermato.
agent-update-unknown-how = Trek non dispone di un metodo per aggiornare { $agent }.
agent-update-too-long = { $command }: ha richiesto più di 15 minuti, quindi Trek l’ha interrotto.
agent-update-stopped-code = { $command }: terminato con il codice { $code }.
agent-update-stopped-signal = { $command }: terminato da un segnale.
agent-update-it-said = Ha risposto: { $words }
agent-update-declined = Windows non l’ha consentito (la richiesta è stata annullata).
agent-update-unanswered = La richiesta di Windows è rimasta senza risposta per due minuti. Riprova con «{ agent-update-install }» quando sei al computer.
agent-update-script-unwritten = Impossibile scrivere lo script che esegue { $command } come amministratore: { $error }
agent-update-script-failed = Trek non è riuscito a scrivere lo script: { $error }
agent-update-admin-not-run = Impossibile eseguire { $command } come amministratore: { $error }
agent-update-admin-too-long = { $command }: ha richiesto più di 15 minuti. Trek ha smesso di attendere, ma Windows non gli permette di terminare ciò che è in esecuzione come amministratore: potrebbe essere ancora in corso.
agent-update-admin-silent = { $command }: l’esito non è noto, perché lo script dell’amministratore si è interrotto prima di finire.
agent-update-not-treks = Trek ha interrotto l’aggiornamento di { $agent } perché il comando non corrisponde al metodo di installazione. Ripeti il controllo prima di aggiornare.
agent-update-files-open = npm non ha potuto sostituire i file di { $agent } perché sono in uso. Chiudi { $agent } nei terminali e negli editor o attendi la fine della scansione antivirus, poi riprova.
agent-update-still-at = { $agent } è ancora alla versione { $version } dopo l’aggiornamento.
agent-update-no-version = { $agent } non ha indicato la propria versione dopo l’aggiornamento.

## What WinGet's exit codes mean

winget-not-yet = L’elenco dei pacchetti di WinGet non ha ancora questa versione di { $agent }. Trek riproverà al prossimo controllo.
winget-needs-admin = WinGet ha bisogno di un amministratore per aggiornare { $agent }.
winget-no-installer = WinGet non ha un programma di installazione di { $agent } per questo computer.
winget-not-downloaded = WinGet non è riuscito a scaricare l’aggiornamento di { $agent }: sei offline, o il download è stato bloccato.
winget-source = WinGet non ha potuto accedere all’origine dei pacchetti. Potresti essere offline o l’origine potrebbe essere occupata. Riprova tra un minuto.
winget-sources = WinGet non ha potuto accedere alle origini dei pacchetti. Potresti essere offline o le origini potrebbero essere occupate. Riprova tra un minuto.
winget-running = { $agent } è già in esecuzione, ad esempio in un terminale. Chiudilo e riprova.
winget-in-use = Un altro programma sta usando i file di { $agent }. Chiudilo e riprova.
winget-busy = Su questo computer è in corso un’altra installazione. Riprova quando è finita.
winget-changed = WinGet non sostituisce { $agent }: i suoi file sono cambiati da quando WinGet li ha installati (potrebbe essersi aggiornato da solo), quindi WinGet non li riconosce più.
winget-another-copy = WinGet ha trovato un’altra copia di { $agent } dove installa la propria, e non la sovrascrive.
winget-pinned = La versione di { $agent } è bloccata in WinGet. Aggiornamento saltato.
winget-other-installer = WinGet non può aggiornare direttamente { $agent } perché la nuova versione richiede un metodo di installazione diverso.
winget-not-its = WinGet non trova { $agent } tra i pacchetti che ha installato.
winget-too-old = Questa versione di WinGet non supporta le opzioni usate da Trek. Aggiorna App Installer dal Microsoft Store.

## Why Trek couldn't install Devin's release

devin-other-folder = { $path } non è nella cartella di installazione di Devin.
devin-manifest-unread = Impossibile leggere il manifest delle versioni di Devin: { $error }
devin-no-bundle = Il manifest delle versioni di Devin non indica per { $target } un pacchetto che Trek possa verificare (un download da { $host } con il suo SHA-256), quindi Trek non l’ha installato.
devin-not-downloaded = Impossibile scaricare { $url }: { $error }
devin-cut-off = Il download di { $url } si è interrotto: { $error }
devin-too-large = { $url } supera 1 GB, quindi non è stato installato.
devin-bad-checksum = { $url } non corrisponde allo SHA-256 nel manifest di Devin, quindi non è stato installato.
devin-not-unpacked = Impossibile estrarre { $url }: { $error }
devin-no-program = { $url } non contiene { $file }.
devin-not-moved = Impossibile spostare Devin { $version } in { $folder }: { $error }
devin-not-a-file = { $path } non è un file.
devin-old-not-moved = Impossibile spostare il vecchio { $path }: { $error }
devin-not-copied = Impossibile copiare la nuova versione in { $path }: { $error }

## Why an agent of the user's own can't be added

agent-add-needs-name = Dai un nome all’agente.
agent-add-bad-id = L’ID può contenere lettere minuscole, cifre, punti, trattini e trattini bassi, e deve iniziare con una lettera o una cifra.
agent-add-built-in-id = { $id } è l’ID di un agente integrato in Trek. Scegline un altro.
agent-add-taken-id = Hai già un agente con l’ID { $id }.
agent-add-needs-program = Indica quale programma avvia l’agente: il suo nome nel PATH, o il percorso completo.
agent-add-bad-program = Indica il percorso completo del programma, o solo il suo nome se è nel PATH.
agent-add-bad-variable = { $name } non è un nome valido per una variabile d’ambiente.
agent-add-variable-twice = { $name } è impostata due volte.
agent-add-secret-not-kept = Impossibile conservare { $name } { -credential-store(case: "in") }: { $error }
registry-not-text = La risposta dell’ACP Registry non è in formato testuale
registry-not-index = L’ACP Registry ha restituito dati diversi dall’indice previsto
registry-no-build = { $agent } non ha una versione per { $pc ->
    [yes] questo PC
   *[no] questo Mac
}.
registry-command-outside = Il comando di { $agent } nel registro punta fuori dalla sua cartella.
registry-needs-npx = { $agent } si avvia con npx, che non è nel PATH. Installa Node.js, poi riprova.
registry-needs-uvx = { $agent } si avvia con uvx, che non è nel PATH. Installa uv, poi riprova.
registry-not-started = { $agent } non si è avviato
registry-stopped-early = { $agent } si è interrotto prima di rispondere
registry-refused-start = { $agent } ha rifiutato di avviarsi: { $why }
registry-no-reason = nessun motivo indicato
registry-no-answer = { $agent } non ha risposto entro { $seconds } s
registry-not-newer = L’ACP Registry elenca { $agent } { $version }, che non è più recente della versione { $installed } installata, quindi Trek l’ha lasciato com’è.
registry-kept = { $why }, quindi Trek ha mantenuto la versione { $version }.
registry-npx-cant-fetch = npx non può scaricare { $package }: { $why }
registry-npx-too-long = dopo 10 minuti npx stava ancora scaricando { $package }
registry-npx-not-fetched = npx non è riuscito a scaricare { $package }: { $why }
registry-npx-failed = npx non è riuscito
download-not-started = Impossibile avviare il download
download-too-large = Il download supera 1 GB
download-bad-checksum = Il download non corrisponde al checksum del registro, quindi non è stato installato
download-lacks = Il download non contiene { $file }
archive-outside = L’archivio contiene un file fuori dalla sua cartella ({ $name }), quindi non è stato installato
archive-other-kind = Formato di archivio non supportato. Trek apre file .tar.gz, .tgz, .tar e .zip
archive-not-unpacked = Impossibile estrarre il download: { $error }
## Background art

background-classic = Classico
background-paintings = Dipinti
background-light = Luce
background-classic-note = Crinali in dithering, dove preferisci.
background-paintings-note = Paesaggi di pubblico dominio nei colori di Trek, in tutta la chat.
background-ascii-note = Montagne disegnate con il testo. Solo nella sidebar: la chat resta senza sfondo.
background-light-note = Luce a lunga esposizione fatta di glifi, in tutta la chat.
background-dawn = Alba
background-ramp = Rampa
background-halftone = Mezzitoni
background-dense = Denso
background-streaks = Scie
background-window = Finestra
background-switchbacks = Tornanti

## The focus timer, a walk round the composer

focus-walk-done = Di nuovo all’inizio del sentiero, dopo { $minutes ->
    [one] 1 minuto
   *[other] { $minutes } minuti
} di concentrazione. Fai una pausa?
focus-break-done = Pausa finita: tutto pronto per la prossima camminata
focus-minutes = { $minutes ->
    [one] 1 minuto
   *[other] { $minutes } minuti
}
focus-done = Finita
focus-break = Pausa
focus-focus = Concentrazione
focus-change-length = Cambia la durata
focus-start = Inizia la camminata
focus-stop = Ferma e azzera
focus-resume = Riprendi
focus-take-break = Fai una pausa
focus-again = Un’altra camminata
## A plugin's page that isn't showing

plugin-page-not-running = Il plugin di questa pagina non è in esecuzione.
plugin-page-not-loaded = Impossibile caricare il plugin di questa pagina: { $why }
plugin-page-gone = Il plugin di questa pagina non è più installato.
plugin-page-stopped = { $name } è stato fermato: { $why }
plugin-page-waiting = { $name } è in attesa dei permessi richiesti.
plugin-page-off = { $name } è disattivato.
plugin-page-no-webview = Le pagine usano Microsoft Edge WebView2, che non è stato possibile avviare su questo PC.
plugin-page-not-shown = Impossibile mostrare questa pagina.
plugin-page-open-settings = Apri Impostazioni › Plugin
## Plugins that come, wait or stop

plugin-not-loaded = Plugin { $id } non caricato: { $why }
plugin-asks = { $name } richiede autorizzazioni. Concedile in Impostazioni › Plugin
plugin-added-date = { $day } { $month } { $year }
plugin-added = Aggiunto: { $date }
plugin-added-by = Aggiunto da { $agent }
plugin-added-both = Aggiunto da { $agent }: { $date }
plugin-added-thread = Aggiunto da { $agent } («{ $title }»): { $date }
plugin-new-asks = { $known ->
    [yes] { $agent } ha aggiunto { $name }, che chiede dei permessi.
   *[no] È stato aggiunto { $name }, che chiede dei permessi.
} Consentili in Impostazioni › Plugin.
plugin-new-on = { $known ->
    [yes] { $agent } ha aggiunto { $name }, che è attivo.
   *[no] È stato aggiunto { $name }, che è attivo.
} Gestiscilo in Impostazioni › Plugin.
plugin-new-off = { $known ->
    [yes] { $agent } ha aggiunto { $name }, che è disattivato.
   *[no] È stato aggiunto { $name }, che è disattivato.
} Attivalo in Impostazioni › Plugin.
plugin-new-several = { $known ->
    [yes] { $agent } ha aggiunto { $count } plugin:
   *[no] Sono stati aggiunti { $count } plugin:
} { $names }. Gestiscili in Impostazioni › Plugin.
plugin-too-many-files = Impossibile autorizzare { $name }. Il plugin contiene più di { $count } file o almeno un file che Trek non riesce a leggere
plugin-no-key = Impossibile autorizzare { $name }. Trek non ha potuto leggere la chiave del plugin { -credential-store(case: "in") }
plugin-turn-on-title = Attivare «{ $name }»?
plugin-stopped = { $name } si è fermato: { $why }. Resta disattivato finché non lo attivi in Impostazioni › Plugin.
## A project's year of commits, drawn as a climb

trail-commits = { $count ->
    [one] { $number } commit
   *[other] { $number } commit
}
trail-own-commits = { $count ->
    [one] { $number } tuo commit
   *[other] { $number } tuoi commit
}
trail-year = nell’ultimo anno
trail-busiest = settimana più intensa { $day } · { $count }
## Clone from GitHub

clone-title = Clona da GitHub
clone-repository = owner/repo o URL
clone-wants = Scrivi il repository come owner/repo, o incolla il suo URL.
clone-into = Clona in
clone-login-note = Usa l’accesso della CLI di GitHub, se è installata.
clone-submit = Clona

email-which-unnamed = che indichi tu
email-which-from = da { $people }
email-which-about = su { $topics }
email-which-either = da { $people } o su { $topics }
## Adding an agent

add-agent-search = Cerca nell’ACP Registry
add-agent-name-example = ad es. Il mio agente
add-agent-program-example = ad es. my-agent o /usr/local/bin/my-agent
add-agent-id-made = Ricavato dal nome
add-agent-registry-refresh = Controlla di nuovo il registro
add-agent-registry-reading = Lettura dell’ACP Registry in corso…
add-agent-registry-unread = L’ACP Registry non è ancora stato letto.
add-agent-registry-none = Nessun agente del registro corrisponde a «{ $query }».
add-agent-built-in = Integrato
add-agent-added = Aggiunto
add-agent-unavailable = Non per { -this-computer }
add-agent-website = Apri il suo sito web
add-agent-argument-example = ad es. --acp
add-agent-variable-example = NOME
add-agent-variable-secret = Segreto: conservato { -credential-store(case: "in") }
add-agent-variable-make-secret = Conservalo { -credential-store(case: "in") } invece che nelle impostazioni
add-agent-id-note = Identifica l’agente nei thread e nelle impostazioni. Lettere minuscole, cifre, punti, trattini e trattini bassi.
add-agent-environment-note = Un valore con il lucchetto è conservato { -credential-store(case: "in") }, mai in settings.toml.
add-agent-program = Programma
add-agent-program-note = Nome del programma nel PATH o percorso completo. Trek comunica con l’agente tramite l’Agent Client Protocol su stdin e stdout. L’agente gestisce il proprio accesso.
add-agent-arguments = Argomenti
add-agent-add-argument = Aggiungi argomento
add-agent-environment = Ambiente
add-agent-add-variable = Aggiungi variabile
add-agent-done = { $name } aggiunto
add-agent-failed = Impossibile aggiungere { $name }. { $why }
add-agent-api-key = Paghi a token? Aggiungi una chiave API
add-agent-add = Aggiungi agente
add-agent-title = Aggiungi un agente
add-agent-note = Qualsiasi agente che usa l’Agent Client Protocol funziona in Trek come quelli integrati, con l’accesso al proprio account.
add-agent-tab-command = Un tuo comando
add-agent-source-runs = ACP Registry · si avvia con { $kind }
background-use-unfold = Mostra l’immagine
background-use-watching = Osservazione di { $app }…
background-use-you-use = stai usando { $app }
background-use-working-in = Al lavoro in
background-use-next = Mostra il prossimo thread che usa il computer
background-use-fold = Riduci
background-use-stop-tip = Interrompi l’uso del computer. Il thread continua.
background-use-threads = { $thread } · { $count } thread
background-use-open = Apri il thread in Trek
## Links and files opened from elsewhere

link-names-nothing = Trek non riconosce la destinazione del link trek://.
link-not-whole-path = Il link indica un percorso incompleto ({ $path }). Trek non può identificare il file.
link-folder-title = Aprire una cartella da un’altra applicazione?
link-folder-note =
    { $path }

    Non è in uno dei tuoi progetti. Se la aggiungi, Trek può leggere la cartella con git e aprirne file e link senza chiedertelo di nuovo. Potrebbe avviare un language server. Aggiungi solo cartelle di cui ti fidi.
link-file-title = Aprire un file da un link?
link-file-note =
    { $path }

    Non è in uno dei tuoi progetti. Aprendolo, Trek legge la cartella con git e potrebbe avviarvi un language server. Apri solo file da cartelle di cui ti fidi.
link-folder-gone = In { $path } non c’è più nessuna cartella.
link-file-gone = In { $path } non c’è più nessun file.
## Send feedback

feedback-bug-placeholder = Che cosa è successo e che cosa ti aspettavi?
feedback-idea-placeholder = Che cosa vorresti che facesse Trek?
feedback-other-placeholder = Che cosa vuoi dirci?
feedback-email = Email, se vuoi una risposta (facoltativa)
feedback-empty = Prima scrivi che cosa è successo.
feedback-email-wrong = Questo indirizzo email non sembra corretto.
feedback-stopped = l’invio si è interrotto
feedback-copied = Segnalazione copiata
feedback-sends-message = Invia { $email ->
    [yes] il tuo messaggio e l’email
   *[no] il tuo messaggio
}, nient’altro.
feedback-sends-reading = Invia { $email ->
    [yes] il tuo messaggio, l’email
   *[no] il tuo messaggio
} e la diagnostica (lettura del log in corso…).
feedback-sends-all = Invia { $email ->
    [yes] il tuo messaggio e l’email
   *[no] il tuo messaggio
}, Trek { $version } su { $os } ({ $arch }), { $errors ->
    [0] nessun errore recente
    [one] 1 errore recente
   *[other] { $errors } errori recenti
} e le ultime { $lines } righe del log.
feedback-went = Lo sviluppatore di Trek ha ricevuto il messaggio.
feedback-went-reply = Lo sviluppatore di Trek ha ricevuto il messaggio e potrebbe risponderti all’indirizzo indicato.
feedback-thanks = Grazie, è stato inviato
feedback-goes-to = Va allo sviluppatore di Trek tramite PostHog ({ $host }).
feedback-title = Invia feedback
feedback-note = Un bug, un’idea o qualsiasi altra cosa su Trek.
feedback-bug = Bug
feedback-idea = Idea
feedback-other = Altro
feedback-diagnostics = Includi la diagnostica
feedback-diagnostics-note = Versione, sistema operativo, architettura, errori recenti e ultime righe del log di Trek, senza percorsi, email o chiavi.
feedback-github = Segnala un bug su GitHub
feedback-copy = Copia segnalazione
## The window

zoom-shown = Zoom { $zoom }
zoom-fits = Zoom { $zoom } · questa finestra arriva al { $here }
## The system around Trek

keep-awake-reason = Gli agenti sono al lavoro in Trek
app-needs-you = { $count ->
    [one] 1 thread richiede
   *[other] { $count } thread richiedono
} il tuo intervento
## The tray icon's menu

tray-idle = Nessun agente al lavoro
tray-working = { $count ->
    [one] 1 agente
   *[other] { $count } agenti
} al lavoro
tray-show-background = Mostra attività in background
tray-hide-background = Nascondi attività in background
tray-open = Apri Trek
## Release notes

release-installed = · Installata
## Opening Trek while it's already open and can't answer

launch-refused = { $process ->
    [none] Trek è già aperto con questa cartella dei dati,
   *[other] Trek è già aperto con questa cartella dei dati (processo { $process }),
} ma { $why }.
launch-unanswered = { $process ->
    [none] Trek è già aperto con questa cartella dei dati ({ $folder }),
   *[other] Trek è già aperto con questa cartella dei dati ({ $folder }) (processo { $process }),
} ma non risponde: { $why }.
launch-not-listening = non ha indicato dove è in ascolto
launch-quitting = Trek si sta chiudendo
launch-close-it = Chiudilo (se serve da Gestione attività: è «Trek», tra i processi in background quando non ha finestre, e trek.exe nella scheda Dettagli) e apri di nuovo Trek.
launch-no-window = { -os.kind ->
    [windows] Trek non ha potuto aprire la sua finestra: né la scheda grafica di questo PC né il rendering software di Windows offrono ciò che serve.
   *[other] Trek non ha potuto aprire la sua finestra.
}
launch-no-window-do = { -os.kind ->
    [windows] Chiudi altre app o riavvia il PC, aggiorna il driver grafico e apri di nuovo Trek.
   *[other] Aggiorna il driver grafico di questo computer e apri di nuovo Trek.
}
## Deleting all of Trek's data

wipe-title = Eliminare tutti i dati di Trek?
wipe-intro = Trek elimina tutto ciò che conserva per te su { -this-computer }, poi si chiude. Alla prossima apertura riparte da zero. L’operazione è irreversibile.
wipe-intro-running = Prima { $count ->
    [one] interrompe il thread in corso.
   *[other] interrompe i { $count } thread in corso.
}
wipe-goes = Eliminati
wipe-stays = Conservati
wipe-type = Digita { $word } per confermare
wipe-confirm = Elimina ed esci
wipe-phone-schedule = La pianificazione del programma che aggiorna l’iPhone ({ $label })
wipe-update-task = L’attività che aggiorna Trek quando è chiuso (Utilità di pianificazione › { $name })
wipe-logs-browser = Log, cookie, dati dei siti ed estensioni del Browser
wipe-logs = Log e note su blocchi e arresti anomali
wipe-caches = Cache: fotogrammi dei video, anteprime delle immagini, pagine web
wipe-site-data = Dati dei siti ed estensioni del Browser
wipe-cookies = Cookie del Browser
wipe-windows = Posizioni delle finestre di Trek
wipe-preferences = Il file di sistema con le preferenze di Trek
wipe-phone-folder = La cartella del programma che aggiorna l’iPhone: la sua copia dello script e l’ultima versione installata
wipe-phone-agent = La pianificazione del programma che aggiorna l’iPhone
wipe-phone-log = Il log del programma che aggiorna l’iPhone
wipe-secrets = Chiavi API e token salvati da Trek { -credential-store(case: "in") }
wipe-paired = Telefoni e computer abbinati: un telefono connesso ora viene avvisato che non è più abbinato, ogni altro dispositivo viene respinto alla prossima connessione
wipe-keep-projects = I tuoi progetti e tutti i loro file
wipe-keep-agents = Cronologia e accessi di Claude Code, Codex e degli altri agenti
wipe-keep-trek = Trek stesso
wipe-keep-worktrees = Worktree creati da Trek per i thread: il tuo lavoro, sui rispettivi branch trek/…. Rimuovine uno dal tool Git o con git worktree remove
wipe-keep-accounts = Account aggiuntivi di Claude Code o Codex configurati in Trek, con le relative credenziali e cronologie
wipe-keep-skills = Tue skill disattivate in Trek
wipe-keep-chats = Cartelle dei thread senza progetto, con ciò che gli agenti vi hanno creato
wipe-keep-study = La tua cartella di studio
wipe-keep-setup = La configurazione degli agenti per questo profilo
wipe-keep-secrets = Le chiavi restano: la cartella dei dati di questo profilo è altrove, e il profilo condivide l’archivio delle credenziali con quello abituale di Trek.
wipe-refused = { $path }: non eliminato ({ $why })
wipe-left-title = Alcuni dati di Trek sono ancora presenti
wipe-left-note = Tutto il resto è stato eliminato. Questi dati erano in uso o non spettava a Trek eliminarli. Trek riprova mentre si chiude, e puoi eliminare tu ciò che resta:
wipe-left-secrets = { $count ->
    [one] 1 chiave salvata { -credential-store(case: "in") } da un’altra build di Trek, che questa non può eliminare. Rimuovila
   *[other] { $count } chiavi salvate { -credential-store(case: "in") } da un’altra build di Trek, che questa non può eliminare. Rimuovile
} lì (cerca dev.trek.Trek)
wipe-quit = Esci da Trek
wipe-launchctl-failed = impossibile eseguire launchctl: { $why }
wipe-launchd-kept = l’attività risulta ancora registrata in launchd: { $why }
## Why feedback or usage totals didn't go. The ones without a capital go in "Couldn't send it (…)"

feedback-no-key = Questa build di Trek non ha un indirizzo per l’invio delle segnalazioni. Copia la segnalazione e inviala per email o apri una segnalazione su GitHub.
feedback-test-profile = Questo è un profilo di prova, quindi non viene inviato nulla. Copia la segnalazione.
feedback-not-sent = Impossibile inviarla ({ $why }). Riprova o copia la segnalazione.
posthog-answered = PostHog ha risposto { $status }
posthog-refused = PostHog ha rifiutato l’invio ({ $status })
posthog-late = tempo scaduto
posthog-offline = nessuna connessione
## What was changed outside Trek: the line in the sidebar

seal-locked = Trek non è riuscito a controllare i tuoi bot e i tuoi telefoni, perché non può leggere { -credential-store }: attendono una tua risposta.
seal-changed = Il registro dei permessi è stato modificato al di fuori di Trek. I tuoi bot e telefoni attendono conferma.
seal-elsewhere = Questi bot e telefoni provengono da un’altra installazione di Trek e attendono conferma.
seal-put-back = { $names } { $count ->
    [one] mancava dai file di Trek, che l’ha ripristinato.
   *[other] mancavano dai file di Trek, che li ha ripristinati.
}
seal-phone-added = Un telefono, «{ $phone }», è stato aggiunto fuori da Trek: non può connettersi finché non dici che è tuo.
seal-something = Qualcosa è stato modificato fuori da Trek: non viene usato finché non lo controlli.
seal-review = Controlla

## What was changed outside Trek: the sheet asking whose each thing is

seal-title = Sono tuoi?
seal-intro-locked = Trek ne tiene nota { -credential-store(case: "in") }, che ora non può leggere. Sblocca l’accesso, o indica qui quali sono tuoi. Nel frattempo non viene eliminato nulla.
seal-intro-elsewhere = Sono arrivati con questa cartella dei dati. Conferma quelli che riconosci: fino ad allora gli altri non possono fare nulla.
seal-intro-changed = Trek non può sapere quali hai configurato tu, perché ciò che ne aveva annotato è stato modificato o rimosso da qualcos’altro. Dopo il passaggio a un nuovo computer è normale. Conferma quelli che riconosci: fino ad allora gli altri non possono fare nulla.
seal-intro-program = Un altro programma ha modificato i file di Trek, quindi Trek ha seguito ciò che avevi impostato per ultimo al suo interno. Se la modifica è tua, confermala.
# Of a phone, a computer, a bot or a group chat.
seal-mine = È mio
seal-all-mine = Sono tutti miei
seal-bot-on = Un bot su { $platform }.
seal-bot-changes = Modifiche a { $bot }
seal-bot-meanwhile = Finché non scegli, funziona come l’avevi lasciato.
seal-use = Usale
seal-undo = Annullale
seal-group = Il gruppo «{ $group }»
seal-group-bots = { $count ->
    [one] { $count } bot.
   *[other] { $count } bot.
}
seal-permissions = Le tue impostazioni dei permessi
seal-threads = { $count ->
    [one] 1 thread che esegue comandi senza chiedere
   *[other] { $count } thread che eseguono comandi senza chiedere
}
seal-thread = «{ $thread }»
# $more is how many threads $names leaves out.
seal-threads-named = { $names }{ $more ->
    [0] { "" }
    [one] { " " }e un altro
   *[other] { " " }e altri { $more }
}. Nel frattempo chiedono prima.
seal-threads-let = Consenti
seal-threads-ask = Chiedi prima
seal-back = Mancava dai file di Trek, ed è stato ripristinato come l’avevi lasciato.
seal-waiting = In attesa…

## What was changed outside Trek: what a bot may do, a line each

seal-bot-asks = Chiede prima di modifiche e comandi
seal-bot-edits = Modifica file senza chiedere
seal-bot-runs = Esegue comandi senza chiedere
seal-bot-uses = Usa { $connection }
seal-bot-uses-phone = Usa tutto il tuo iPhone senza chiedere, messaggi compresi
# $kind is a service: "gmail".
seal-bot-uses-every = Usa tutti gli account { $kind }
seal-bot-uses-accounts = Usa { $connection }: { $accounts }
seal-bot-rule = Ha una regola propria: { $rule }
seal-bot-agent = Funziona con { $agent }
seal-bot-folder = Lavora in { $folder }
seal-bot-schedule = Quando è pianificato riceve la richiesta: «{ $ask }»
seal-bot-most = Si avvia da sé al massimo { $count ->
    [one] 1 volta
   *[other] { $count } volte
} al giorno
seal-bot-person = { $person } può scrivergli
seal-bot-person-approves = { $person } può scrivergli e approvare da lì
seal-bot-muse = Muse può usare Trek
seal-bot-on-error = Quando un errore in { $project } si è verificato più di { $over } volte, riceve la richiesta: «{ $ask }»
seal-bot-on-errors = Quando un errore si verifica troppo spesso, riceve la richiesta: «{ $ask }»
# $which is one of the `email-which-` or `bot-event-which-` messages.
seal-bot-on-email = Quando in { $inbox } arriva un’email { $which }, riceve la richiesta: «{ $ask }»
seal-bot-on-any-email = Quando arriva un’email { $which }, riceve la richiesta: «{ $ask }»
seal-bot-on-deadline = Quando qualcosa sta per scadere, riceve la richiesta: «{ $ask }»
seal-bot-on-clash = Quando due eventi si sovrappongono, riceve la richiesta: «{ $ask }»

## What was changed outside Trek: how a bot differs from the one Trek knows

# $what is one of the lines above.
seal-bot-no-longer = Non più: { $what }
seal-bot-instructions = Le sue istruzioni sono diverse
seal-bot-called = Si chiama { $name }
seal-bot-other = Altre sue impostazioni sono diverse

## What was changed outside Trek: the permission settings

seal-full-access = «{ palette-full }» nel composer: { $on ->
    [yes] attivo
   *[no] disattivato
}
seal-phone-rules = Il telefono può creare regole: { $on ->
    [yes] sì
   *[no] no
}
seal-phone-sessions = Il telefono può consentire per un’intera sessione: { $on ->
    [yes] sì
   *[no] no
}
seal-other-threads = Gli altri thread che gli agenti possono elencare e leggere, e a cui possono scrivere: { $to ->
    [off] nessuno
    [project] quelli dello stesso progetto
   *[all] quelli di tutti i progetti
}
seal-new-threads = I nuovi thread iniziano con il livello «{ $level }»
seal-new-threads-in = I nuovi thread in { $project } iniziano con il livello «{ $level }»
seal-chats-go-on = Le chat interrotte dalla chiusura di Trek riprendono da sole, con «{ $message }»
seal-chats-wait = Le chat interrotte dalla chiusura di Trek attendono te
seal-rule-removed = { $rule }: rimossa
seal-rules-order = L’ordine delle tue regole dei permessi

## Why the Trek already open didn't take a launch: after "but"

launch-said-no = l’istanza di Trek già aperta ha rifiutato la richiesta: { $why }
launch-late = l’istanza di Trek già aperta non ha risposto in tempo
launch-hung-up = ha chiuso la connessione senza rispondere
launch-not-json = la risposta non è in formato JSON
launch-unexpected = la risposta ha un formato inatteso
background-use-hide = Nascondi (richiamala dall’{ -tray-icon })
wipe-data = { -os.kind ->
    [mac] Thread e relative trascrizioni, impostazioni, note, immagini, file caricati dai telefoni, abbinamenti, password salvate, passkey e schede conservate del Browser, plugin e temi, e ciò che Trek ha scaricato (il suo Node.js, gli agenti, le estensioni del browser)
    [linux] Thread e relative trascrizioni, impostazioni, note, immagini, file caricati dai telefoni, abbinamenti, password salvate, schede conservate, cookie e dati dei siti del Browser, plugin e temi, e ciò che Trek ha scaricato (il suo Node.js, gli agenti, le estensioni del browser)
   *[other] Thread e relative trascrizioni, impostazioni, note, immagini, file caricati dai telefoni, abbinamenti, schede conservate del Browser, plugin e temi, e ciò che Trek ha scaricato (il suo Node.js, gli agenti, le estensioni del browser)
}
wipe-downloads = Download conservati solo su questo computer (gli strumenti video, il modello vocale)
