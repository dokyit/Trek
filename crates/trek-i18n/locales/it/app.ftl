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
agent-update-next = Il prossimo, dopo l’aggiornamento in corso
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

agent-feed-limited = Il feed delle versioni ha un limite di richieste, quindi Trek riproverà più tardi
agent-feed-nothing = Nessuna fonte da consultare
agent-feed-no-version = Nessuna versione in { $url }
agent-feed-offline = Offline, o il feed delle versioni non ha risposto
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
agent-update-not-listed = { $agent } non è nella copia dell’ACP Registry che ha Trek. Controlla di nuovo, poi aggiorna.
agent-update-install-too-long = L’installazione di { $agent } { $version } ha richiesto più di 15 minuti, quindi Trek si è fermato.
agent-update-unknown-how = Trek non sa come aggiornare { $agent }.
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
agent-update-not-treks = Trek non ha eseguito l’aggiornamento di { $agent }: il suo comando non è quello che Trek ricava da come è installato. Controlla di nuovo, poi aggiorna.
agent-update-files-open = npm non è riuscito a sostituire i file di { $agent } perché qualcosa li tiene aperti: { $agent } in esecuzione in un terminale o in un editor, o la scansione di un antivirus. Chiudilo e riprova.
agent-update-still-at = { $agent } è ancora alla versione { $version } dopo l’aggiornamento.
agent-update-no-version = { $agent } non ha indicato la propria versione dopo l’aggiornamento.

## What WinGet's exit codes mean

winget-not-yet = L’elenco dei pacchetti di WinGet non ha ancora questa versione di { $agent }. Trek riproverà al prossimo controllo.
winget-needs-admin = WinGet ha bisogno di un amministratore per aggiornare { $agent }.
winget-no-installer = WinGet non ha un programma di installazione di { $agent } per questo computer.
winget-not-downloaded = WinGet non è riuscito a scaricare l’aggiornamento di { $agent }: sei offline, o il download è stato bloccato.
winget-source = WinGet non è riuscito ad aprire la sua origine dei pacchetti: sei offline, o è occupata. Riprova tra un minuto.
winget-sources = WinGet non è riuscito ad aprire le sue origini dei pacchetti: sei offline, o sono occupate. Riprova tra un minuto.
winget-running = { $agent } è in esecuzione da un’altra parte (in un terminale?). Chiudilo e riprova.
winget-in-use = I file di { $agent } sono usati da qualcos’altro. Chiudilo e riprova.
winget-busy = Su questo computer è in corso un’altra installazione. Riprova quando è finita.
winget-changed = WinGet non sostituisce { $agent }: i suoi file sono cambiati da quando WinGet li ha installati (potrebbe essersi aggiornato da solo), quindi WinGet non li riconosce più.
winget-another-copy = WinGet ha trovato un’altra copia di { $agent } dove installa la propria, e non la sovrascrive.
winget-pinned = { $agent } è bloccato alla sua versione in WinGet, quindi WinGet non lo aggiorna.
winget-other-installer = WinGet non può aggiornare { $agent } sul posto: la nuova versione si installa in modo diverso da quella installata.
winget-not-its = WinGet non trova { $agent } tra i pacchetti che ha installato.
winget-too-old = Questa versione di WinGet è precedente alle opzioni con cui Trek lo esegue. Aggiorna App Installer dal Microsoft Store per averne una più recente.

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
registry-not-text = L’ACP Registry ha inviato qualcosa che non è testo
registry-not-index = L’ACP Registry ha inviato qualcosa che non è il suo indice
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
archive-other-kind = Trek apre i download .tar.gz, .tgz, .tar e .zip, e questo è compresso in un altro modo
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
plugin-page-waiting = { $name } attende che tu consenta ciò che chiede.
plugin-page-off = { $name } è disattivato.
plugin-page-no-webview = Le pagine usano Microsoft Edge WebView2, che non è stato possibile avviare su questo PC.
plugin-page-not-shown = Impossibile mostrare questa pagina.
plugin-page-open-settings = Apri Impostazioni › Plugin
## Plugins that come, wait or stop

plugin-not-loaded = Plugin { $id } non caricato: { $why }
plugin-asks = { $name } chiede dei permessi: consentili in Impostazioni › Plugin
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
plugin-too-many-files = Impossibile consentire { $name }: ha più di { $count } file, o uno che Trek non riesce a leggere
plugin-no-key = Impossibile consentire { $name }: Trek non è riuscito a leggere la sua chiave { -credential-store(case: "in") }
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
