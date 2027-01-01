## Taking back, forking, snoozing and deleting a machine's thread

machine-refused = Impossibile { $what } su { $name }: { $why }
machine-needs-version = Per { $what } da qui, { $name } richiede Trek { $since } o successivo.
machine-needs-newer = Per { $what } da qui, { $name } richiede una versione più recente di Trek.
machine-preview-needs-newer = { $name } richiede una versione più recente di Trek per dire quali file ripristinerebbe, quindi i file restano come sono.
machine-no-checkpoint = { $name } non ha un checkpoint dei file.
machine-preview-unexpected = Impossibile controllare i file su { $name }: risposta inattesa ({ $reply })
machine-fork-no-turn = Non ci sono ancora turni conclusi da cui creare una diramazione. Apri il thread e riprova dopo la risposta dell’agente.
machine-fork-unnamed = Diramazione creata, ma il computer remoto non ha indicato l’ID del nuovo thread.
machine-fork-not-seen = La diramazione è stata creata, ma qui non è ancora comparsa. La trovi nell’elenco del computer.
machine-delete-title = Eliminare «{ $title }» su { $name }?

## What a machine was asked: a verb inside machine-refused, machine-needs-version and machine-needs-newer

machine-do-check-files = controllare i file
machine-do-undo-turn = annullare il turno
machine-do-rewind = riavvolgere
machine-do-retry = riprovare
machine-do-resend = inviare il messaggio modificato
machine-do-fork = creare una diramazione del thread
machine-do-snooze = rimandare i suoi thread
machine-do-delete-threads = eliminare i suoi thread
machine-do-delete-thread = eliminare il thread
machine-do-send = inviare il messaggio
machine-do-send-now = inviarlo subito
machine-do-stop = interromperlo
machine-do-answer = rispondere
machine-do-change = modificarlo
machine-do-thread-action = farlo
machine-do-merge = eseguire il merge della pull request
machine-do-resolve = far risolvere i conflitti
machine-do-rerun = rieseguire i controlli
machine-do-send-failed-checks = inviare i controlli non riusciti
machine-do-dismiss-failed-checks = ignorare i controlli non riusciti
machine-do-stop-sub-agent = interrompere il subagente
machine-do-message-sub-agent = inviare un messaggio al subagente
machine-do-show-rest = mostrare il resto
machine-do-read-rest = leggere il resto
machine-do-show-turn = mostrare cosa ha cambiato un turno

## Whether a machine can be reached

machine-this-computer = { -os.kind ->
    [mac] Questo Mac
    [windows] Questo PC
   *[other] Questo computer
}
machine-place = { $project } su { $machine }
machine-not-connected = { $name } non è connesso.
machine-offline = { $name } è offline. Riprova quando torna.
machine-not-paired = Quel computer non è più abbinato.
machine-offline-since = Offline, ultima connessione: { $when }
machine-connecting = Connessione in corso…
machine-stopped = Connessione non riuscita: { $why }. Scegli «{ mobile-machine-forget }» e abbinalo di nuovo.
machine-local-only-account = { $name } è raggiungibile solo sulla sua rete locale. Per raggiungerlo da ovunque, installaci Tailscale con l’account { $account }, lo stesso di { -this-computer }.
machine-local-only = { $name } è raggiungibile solo sulla sua rete locale. Per raggiungerlo da ovunque, installaci Tailscale con lo stesso account di { -this-computer }.
machine-local-only-both = { $name } è raggiungibile solo sulla sua rete locale. Per raggiungerlo da ovunque, installa Tailscale lì e su { -this-computer }, con lo stesso account.
machine-tailscale-off = { $name } è nella tua tailnet, ma Tailscale non è attivo su { -this-computer }. Attivalo per raggiungere { $name } da qui.
machine-tailnet-offline = { $name } è offline nella tua tailnet. Il computer potrebbe essere in sospensione o spento, oppure Tailscale potrebbe essere disattivato.

## Why a connection to a machine ended: { $why } inside other messages

machine-stop-unpaired = questo computer non è più abbinato a quello: { $why }
machine-stop-pairing = abbinamento non riuscito: { $why }
machine-stop-certificate = il certificato del computer è cambiato (previsto { $expected }, ricevuto { $seen })
machine-stop-protocol = i due computer usano versioni diverse del protocollo: { $why }
machine-stop-protocol-versions = questa installazione di Trek usa il protocollo { $here }, quella remota usa { $there }
machine-stop-closed = connessione chiusa

## Why a request to a machine failed: { $why } inside other messages

machine-error-dropped = la connessione è caduta prima della risposta
machine-error-stopped = la connessione è terminata: { $why }
machine-error-too-large = { $bytes } byte sono troppi per un solo messaggio
machine-error-unexpected = risposta inattesa: { $reply }
machine-error-fingerprint = L’impronta digitale deve essere uno SHA-256, 64 caratteri esadecimali
machine-error-no-address = Nessun indirizzo a cui connettersi
machine-error-unreadable = impossibile leggere { $path }: { $why }
machine-error-changed = { $path } è cambiato durante l’invio: { $why }
machine-error-kept-nowhere = il computer ha salvato il file senza comunicarne il percorso
machine-error-not-in = il computer ha ricevuto tutti i byte ma non ha confermato il file
machine-error-unwritten = Impossibile scriverlo qui: { $why }
machine-error-piece = una parte non è in base64: { $why }
machine-error-length = il computer ha inviato una lunghezza diversa da quella annunciata

## Starting a thread on a machine, and what's sent with a message

machine-lacks-project = { $project } non è ancora su { $machine }. Scegli «{ composer-machine-add }» per clonarlo lì.
machine-start-unexpected = { $machine } non ha avviato il thread ({ $reply })
machine-start-failed = Impossibile avviare il thread su { $machine }: { $why }
machine-picture-not-sent = Impossibile inviare { $name } a { $machine }.
machine-pictures-not-sent = Impossibile inviare { $count } immagini a { $machine }.
machine-files-needs-version = Per ricevere file, { $name } richiede Trek { $since } o successivo. Aggiorna Trek lì o avvia il thread su { -this-computer }.
machine-file-gone = { $file } non esiste più. Rimuovilo e allegalo di nuovo.
machine-file-too-big = { $file } è di { $size }: a { $machine } si possono inviare file fino a { $limit }.
machine-folder-empty = { $folder } non ha file da inviare a { $machine } (quelli ignorati da git restano qui).
machine-folder-too-big = { $folder } è di { $size }: a { $machine } si possono inviare cartelle fino a { $limit }.
machine-folder-too-many = { $folder } ha più di { $count } file: troppi da inviare a { $machine } in una volta.
machine-folder-unreadable = Nessun file di { $folder } è leggibile, quindi la cartella non è stata inviata a { $machine }. Controllane i permessi.
machine-folder-failed = Impossibile preparare { $folder } per l’invio a { $machine }: { $why }
machine-folder-skipped = { $count ->
    [one] Escluso { $count } elemento illeggibile da { $folder }.
   *[other] Esclusi { $count } elementi illeggibili da { $folder }.
}

## A machine's pictures and files, shown here

machine-other = un altro computer
machine-file-coming = { $name } · { $got } di { $total } da { $machine }
machine-file-getting = { $name } · download da { $machine } in corso…
machine-file-get = { $name } · { $size } · Scarica da { $machine }
machine-file-held = È troppo grande per il download automatico
machine-file-silent = Download non riuscito.
machine-file-disconnected = Quel computer non è più connesso a questo.
machine-file-needs-newer = Per mostrarlo qui, { $name } richiede una versione più recente di Trek
machine-file-offline = { $name } è offline
machine-file-no-room = Impossibile preparare la cartella dei download: { $why }
machine-file-no-answer = { $name } non ha risposto
machine-file-lost = Connessione a { $name } interrotta
machine-file-not-found = Non trovato su { $name }
machine-file-unexpected = { $name } ha inviato qualcosa di diverso da quanto richiesto
machine-file-over-limit = È di { $size }: da { $machine } si aprono file fino a { $limit }
machine-file-changed = È cambiato durante il download
machine-file-unwritten = Impossibile salvarlo qui: { $why }
machine-image-from = Da { $machine }…
machine-image = Immagine
machine-images-not-kept = Non è stato possibile copiare qui tutte le immagini: allegale di nuovo
machine-images-not-come = { $count ->
    [one] Un’immagine non è ancora arrivata, quindi non è allegata
   *[other] Alcune immagini non sono ancora arrivate, quindi non sono allegate
}
machine-link-elsewhere = Quel link si apre in Trek su { $machine }

## Adding a machine

machine-pair-address-hint = 192.168.1.20 o studio.local
machine-pair-fingerprint-hint = 64 caratteri esadecimali
machine-pair-address = Indirizzo
machine-pair-code = Codice
machine-pair-fingerprint = Impronta digitale (intera, come nel link)
machine-pair-link = Link di abbinamento
machine-pair-title = Aggiungi un computer
machine-pair-how = Sull’altro computer, apri Impostazioni › { settings-page-mobile }, consenti ai telefoni di connettersi e scegli «{ mobile-pair-show }». Se propone «{ mobile-pair-iphone }», sceglilo. Copia il link sotto «{ mobile-pair-machine }» e incollalo qui. I thread che avvii lì compaiono poi anche qui, nella sidebar, sotto il suo nome. Puoi anche abbinare { -this-computer } a sé stesso.
machine-pair-typed = Indirizzo e codice
machine-pair-submit = Abbina
machine-pairing = Abbinamento in corso…
machine-pair-done = Abbinamento con { $name } riuscito
machine-pair-closed = la connessione è stata chiusa
machine-pair-no-answer = Nessuna risposta da { $address }. Lì «{ mobile-connect }» di Trek è attivo, e { -this-computer } è sulla stessa rete o tailnet?
# The two were paired before Trek told computers from phones. Shown on the computer that asks.
machine-pair-again = { $machine } considera { -this-computer } un telefono, perché i due sono stati abbinati con una versione molto vecchia di Trek. Abbinali di nuovo: non perdi nulla. Su { $machine }, apri Impostazioni › { settings-page-mobile } e scegli «{ mobile-pair-show }». Se propone «{ mobile-pair-iphone }», sceglilo. Copia il link sotto «{ mobile-pair-machine }», poi scegli «{ mobile-machine-add }» nella stessa pagina qui e incollalo.
machine-link-not-one = Non è un link di abbinamento: inizia con trek://pair?
machine-link-no-address = Il link non indica un indirizzo (host=)
machine-link-no-code = Il link non ha un codice di abbinamento (code=)
machine-link-no-fingerprint = Il link non ha un’impronta digitale (fp=): il server dell’altro computer è senza TLS
machine-pair-type-address = Inserisci l’indirizzo dell’altro computer
machine-pair-type-code = Inserisci il codice di abbinamento mostrato sull’altro computer
machine-pair-fingerprint-short = Questa è l’impronta digitale breve, per i telefoni. Per un computer serve quella intera: copia il link di abbinamento, che la contiene
machine-pair-fingerprint-wrong = L’impronta digitale è di 64 caratteri esadecimali (è nel link di abbinamento)

## Cloning a project to another machine

machine-clone-ignored-looking = Ricerca dei file ignorati in corso…
machine-clone-ignored-failed = Impossibile elencare i file ignorati: { $why }
machine-clone-ignored-none = Nessun file ignorato da git da copiare.
machine-clone-ignored-ticked = { $ticked } di { $count } selezionati, { $size }. Le cartelle ignorate per intero (node_modules, target) non vengono copiate.
machine-clone-title = Aggiungi a un altro computer
machine-clone-none-paired = Qui nessun computer è ancora abbinato a Trek. Abbinane uno in Impostazioni › { settings-page-mobile }, poi torna qui.
machine-clone-open-page = Apri { settings-page-mobile }
machine-clone-origin-reading = Lettura del remote origin in corso…
machine-clone-no-origin = Il progetto non ha un remote origin da cui clonarlo. Prima esegui il push su un repository accessibile dall’altro computer.
machine-clone-cloning = Clonazione in corso…
machine-clone-copying = { $files ->
    [one] Copia di { $files } file ignorato in corso…
   *[other] Copia di { $files } file ignorati in corso…
}
machine-clone-failed = Clonazione non riuscita
machine-clone-note = Trek clona lì il progetto con git, copia i file ignorati da git che selezioni (come un .env) e avvia lì il tuo thread.
machine-clone-from = Da
machine-clone-over = Tramite
machine-clone-to = A
machine-clone-folder = Cartella su { $machine }
machine-clone-folder-unnamed = Cartella di destinazione
machine-clone-ignored = Copia i file ignorati
machine-clone-submit = Clona su { $machine }
machine-clone-submit-unnamed = Clona
machine-clone-offline = { $name } (offline)
machine-clone-url-refused = Clona da un URL https://, ssh://, git:// o utente@host:percorso
machine-clone-folder-refused = La cartella deve avere un percorso assoluto o sotto ~/, senza ..
machine-clone-unnamed = Il progetto deve avere un nome
machine-clone-not-a-file = { $path } non è un file
machine-clone-unread = Clonazione riuscita, ma è impossibile leggere i file ignorati: { $why }
machine-clone-not-copied = Clonazione riuscita, ma la copia dei file ignorati non è riuscita: { $why }
machine-clone-forgotten = L’abbinamento con il computer è stato rimosso prima del termine della clonazione.

## Asleep, or paused by it

machine-asleep = In sospensione dalle { $when }. Windows ha messo in pausa Trek. Per continuare, premi un tasto su quel computer.
machine-asleep-battery = In sospensione dalle { $when }. Quando il computer è alimentato a batteria, Windows mette in pausa Trek durante la sospensione. Per continuare, premi un tasto su quel computer.
machine-maybe-asleep = Ultima connessione alle { $when }. Se il computer è in sospensione, premi un tasto per riattivarlo. Durante la sospensione Windows mette in pausa Trek.
machine-maybe-asleep-battery = Ultima connessione alle { $when }. Se il computer è in sospensione, premi un tasto per riattivarlo. A batteria Windows mette in pausa Trek durante la sospensione.

## Waking one that's asleep

wake-button = Riattiva
wake-button-waking = Riattivazione…
wake-cancel = Annulla
wake-waking = Riattivazione di { $computer } in corso…
wake-slept-at = In sospensione dalle { $time }
# Over a message that waits to be sent to it.
wake-asleep-and-send = { $computer } è in sospensione. Riattivarlo e inviare?
wake-and-send = { $computer } non risponde. Riattivarlo e inviare?
wake-not-answering = { $computer } non risponde.
wake-no-answer = { $computer } non ha risposto entro 90 secondi. Potrebbe essere spento o non impostato per la riattivazione, oppure Trek potrebbe essere chiuso su quel computer.
# $why is one of the reasons below, or that of the computer asked to do it.
wake-not-sent = Impossibile riattivare { $computer }: { $why }.
wake-why-not-here = al momento non sei sulla sua stessa rete
wake-why-local-network = macOS non ha permesso a Trek di inviare la richiesta. Consenti l’accesso a Trek in Impostazioni di Sistema › Privacy e sicurezza › Rete locale
wake-why-error = invio non riuscito ({ $error })
wake-why-no-word = il computer che poteva farlo non ha risposto
wake-why-nobody = nessun computer ha potuto inviare la richiesta
# $line is what that computer says to turn on, in English: "turn on Wake for network access in …".
wake-advice = Su { $computer }, { $line }
wake-advice-first = { $advice } per riattivarlo da qui.

## What a machine's thread left out of its transcript, asked for as it's looked at

machine-output-end = Ultimi { $size }.
machine-output-end-of = Ultimi { $size } di { $total }.
machine-output-so-far = Ultimi { $size } di { $total } finora.
machine-output-getting = Download del resto da { $name } in corso…
machine-turn-unread = Impossibile leggerlo da { $name }: { $why }
machine-turn-none = Questo turno non esiste.

## Continuing a thread on another machine: the sheet

carry-menu = Continua su { $machine }…
carry-title = Continua su { $machine }
carry-another = un altro computer
carry-reading = Lettura dei file in corso…
carry-goes-label = Viene inviato
carry-stays-label = Resta qui
carry-access-label = Autonomia
carry-goes = La conversazione e { $branch }
carry-goes-with = La conversazione e { $branch } con { $what }
carry-goes-with-both = La conversazione e { $branch } con { $files } e { $commits }
carry-goes-keys = { $goes } ({ $keys } compresi)
carry-goes-changed = { $count ->
    [one] { $count } file modificato
   *[other] { $count } file modificati
}
carry-goes-unpushed = { $count ->
    [one] { $count } commit di cui non hai fatto il push
   *[other] { $count } commit di cui non hai fatto il push
}
carry-current-commit = il commit corrente
carry-more = { $count ->
    [one] { $count } altro
   *[other] altri { $count }
}
carry-stays = { $files } e i file ignorati da git
carry-stays-ignored = I file ignorati da git
carry-access-lowered = { $level } («{ palette-full }» è disattivato su { $machine })
carry-access-plan = { $level }, prima in modalità piano
carry-stops = { $agent } si ferma qui e continua lì.
carry-message-hint = Cosa fare dopo
carry-on = Continua da dove avevi interrotto.
carry-go = Continua lì
carry-add-project = Aggiungilo a { $machine }…

## Why a thread can't go to another machine

carry-lacks-project-there = { $project } non è ancora su { $machine }.
carry-lacks-project = { $project } non è ancora su quel computer.
carry-say-what = Scrivi cosa fare lì.
carry-not-paired = Quel computer non è più abbinato.
carry-not-connected = Quel computer non è connesso.
carry-needs-newer = Per questo, { $machine } richiede una versione più recente di Trek.
carry-cannot = Questo thread non può continuare su un altro computer.
carry-came-from = Arriva da { $machine }. Prima riportalo lì.
carry-muse = In questo thread è intervenuto Muse, quindi resta su questo computer.
carry-worktree-coming = La creazione del suo worktree è ancora in corso.
carry-folder-busy = «{ $title }» sta lavorando nella stessa cartella. Aspetta che finisca o interrompilo.
carry-no-agent = { $agent } non è configurato su { $machine }.
carry-no-project = Questo thread non ha un progetto.
carry-no-folder = Questo thread non ha una cartella.
carry-not-now = Ora non può continuare lì: { $why }
carry-not-git = la sua cartella non è un repository git.
carry-no-commit = il suo repository non ha ancora commit. Prima fanne uno.
carry-halfway = è in corso un merge o un rebase nella cartella. Prima completalo.

## Where a thread that another machine has is, in place of its composer

carry-packing = Preparazione per { $machine } in corso…
carry-sending = Invio a { $machine } in corso… { $percent }%
carry-starting = Avvio su { $machine } in corso…
carry-bringing = Rientro da { $machine } in corso…
carry-bringing-percent = Rientro da { $machine } in corso… { $percent }%
carry-opening = Apertura qui in corso…
carry-keep-on = Lascia acceso { -this-computer }
carry-can-close = Puoi chiudere { -this-computer }
carry-no-answer = { $machine } non risponde
carry-waiting = In attesa di { $machine }
carry-waiting-why = Il computer non ha confermato la ricezione del thread prima di disconnettersi
carry-going-back = Ritorno su { $machine } in corso
carry-back-there = Di nuovo su { $machine }
carry-left = Il thread prosegue su { $machine } senza le modifiche locali
carry-left-why = Il lavoro svolto qui resta su questo computer
carry-elsewhere = Su un altro computer
carry-open = Aprilo lì
carry-bring-back = Riportalo qui
carry-bring-back-to = Riporta su { -this-computer }
carry-keep = Tienilo qui
carry-keep-too = Continua anche qui
carry-without = Continua senza recuperare le modifiche
carry-without-title = Continuare qui senza { $machine }?
carry-without-title-unknown = Continuare qui senza l’altro computer?
carry-without-note = Il lavoro svolto su { $machine } resterà su quel computer. Trek non potrà più trasferirlo in questo thread.
carry-without-note-unknown = Il lavoro svolto sull’altro computer resterà lì. Trek non potrà più trasferirlo in questo thread.
carry-without-go = Continua qui

## Why a thread that another machine has takes no messages here

carry-closed-coming = Questo thread sta tornando da { $machine }.
carry-closed-opening = Questo thread è in apertura qui.
carry-closed-moving = Questo thread si sta spostando su { $machine }.
carry-closed-there = Questo thread ora è su { $machine }.
carry-closed-back = Questo thread è di nuovo su { $machine }.
carry-closed-left = Il thread prosegue su { $machine } senza le modifiche locali.
carry-closed-going-back = Questo thread sta tornando su { $machine }.
carry-closed-elsewhere = Questo thread è su un altro computer.
carry-placing = I file di «{ $title }» sono in arrivo in questo worktree.
carry-another-thread = Un altro thread
carry-delete-note = Il suo lavoro più recente è su { $machine }, e dopo non potrai più riportarlo qui.

## How going there and coming back went

carry-stayed = Restano qui: { $files }
carry-key-left-out = Una chiave nel tuo messaggio è stata omessa
carry-kept-too = Anche { $machine } conserva una copia del thread. D’ora in poi le due copie proseguiranno separatamente.
carry-goes-on-here = Continua qui. { $machine } non può più riportarlo lì.
carry-folder-changed = Nel frattempo la sua cartella è cambiata, quindi resta com’è. I file com’erano alla partenza sono in { $kept }.
carry-archived-unsaved = Trek non è riuscito a salvare dove si trova il lavoro arrivato da { $machine }, quindi il thread resta archiviato. Riprova
carry-failed = Impossibile continuare su { $machine }: { $why }
carry-back-failed = Impossibile riportarlo da { $machine }: { $why }
carry-open-failed = Impossibile aprirlo qui: { $why }

## Why that failed: { $why } in the three above, or beside where the thread is

carry-not-saved = Trek non è riuscito a salvare.
carry-dropped = la connessione è caduta a metà. Riprova.
carry-silent = ha smesso di rispondere.
carry-unread = impossibile leggere la conversazione
carry-no-common = le due copie del progetto non hanno commit in comune. Esegui il pull su { $machine } o il push da qui, poi riprova.
carry-too-large = Supera { $size }, il massimo che Trek invia in una volta
carry-gone = Non è più su { $machine }
carry-not-work = quello che ha inviato non è il lavoro di un thread.
