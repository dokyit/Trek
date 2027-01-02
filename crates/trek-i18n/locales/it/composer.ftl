composer-stop = Interrompi

composer-dismiss = Ignora
attachment-names = { $first }, { $second } e { $count ->
    [one] un’altra
   *[other] altre { $count }
}

composer-dictate = Detta
composer-dictate-windows = Detta con il riconoscimento vocale online di Windows
composer-dictate-system = Premi Win+H per dettare
composer-dictation-starting = Avvio della dettatura in corso…
composer-dictation-offer = La dettatura richiede un modello vocale su { -this-computer }
composer-dictation-download = Scarica { $size } MB
composer-dictation-download-tip = Scaricalo, poi avvia la dettatura
composer-dictation-not-now = Non ora (esc)
composer-dictation-preparing = Preparazione della dettatura in corso…
composer-dictation-downloading = Preparazione della dettatura: { $progress }
composer-dictation-getting-ready = Preparazione in corso…
composer-listening = In ascolto…
composer-dictation-discard = Scarta (esc)
composer-dictation-insert = Inserisci il testo (↩)
composer-dictation-insert-send = Inserisci il testo e invia (↩)
composer-dictation-finishing = Conclusione in corso…
composer-dictation-sending = Invio in corso…
composer-dictation-sending-in = Invio tra { $seconds }…
composer-dictation-send-now = Invia ora (↩)
composer-dictation-keep = Continua a modificare
composer-dictation-keep-tip = Continua a modificare (esc)
composer-dictation-stopped = Dettatura interrotta: { $why }
composer-dictation-background = La dettatura si è interrotta quando la finestra è passata in secondo piano.
composer-dictation-nothing = Non ho sentito nulla.
composer-dictation-ended = Dettatura terminata.
artifact-no-dictation = Qui Trek non può usare la dettatura.

## What it says while empty

composer-placeholder-session = Pensa ad alta voce, fai una domanda o di’ dove ti blocchi
composer-study-learn = Cosa vuoi imparare? Si parte da ciò che sai già
composer-study-practice = Su cosa vuoi esercitarti? I problemi si adattano a come lavori
composer-study-quiz = Su quale argomento vuoi fare il quiz? Allega una prova precedente per riprenderne lo stile
composer-study-solve = Quale problema vuoi risolvere? Incollalo o allega una foto
composer-study-research = A quale domanda deve rispondere la ricerca?
composer-study-read = Allega un documento, poi di’ cosa vuoi ricavarne
composer-study-book = Cosa deve insegnare il libro e a chi si rivolge?
composer-study-lesson = Cosa deve spiegare la lezione?

## What each kind of study session does

composer-study-learn-tip = Scopre cosa sai già e insegna il resto passo dopo passo
composer-study-practice-tip = Problemi che si adattano a come lavori, con suggerimenti quando ti blocchi
composer-study-quiz-tip = Una serie di domande su un argomento, o nello stile di una vecchia prova che alleghi
composer-study-solve-tip = Affronta un problema con passaggi verificati e fonti
composer-study-research-tip = Un resoconto con fonti o nuove idee per rispondere a una domanda
composer-study-read-tip = Leggi il documento con un tutor che cita le pagine di riferimento
composer-study-book-tip = Un libro a capitoli con quiz e dimostrazioni da seguire
composer-study-lesson-tip = Una lezione narrata in video o audio

composer-aside = A parte
composer-aside-tip = Fai una domanda in una chat laterale senza svelare la soluzione dell’esercizio in corso

composer-changes = { $count } file
composer-worktree = Worktree
composer-worktree-base = da { $base }
composer-branch-changed = { $changed ->
    [one] { $changed } modificato
   *[other] { $changed } modificati
}
composer-worktree-missing = Worktree mancante
composer-worktree-recreate = Ricrea dal branch
composer-worktree-run-local = Lavora nella cartella del progetto

## Its buttons and pills

composer-awaiting-plan = Piano da rivedere
composer-awaiting-question = Una domanda per te
composer-awaiting-secret = Segreto richiesto
composer-consult-clear = Svuota
attachment-bytes = { $count } byte
composer-muse = Muse può scrivere
composer-muse-end = Richiedi di nuovo la conferma per i messaggi di Muse

attachment-folder-not-made = non è stato possibile creare { $folder }
attachment-not-written = non è stato possibile scrivere { $path }
attachment-pasted-image = l’immagine incollata
composer-snapshot-impossible = Trek non può catturare screenshot in questa sessione: nessun portale per gli screenshot risponde sul bus di sessione (xdg-desktop-portal, quello di GNOME e KDE) e non c’è un server X di cui leggere lo schermo.

## Where a new thread runs

composer-place-worktree = Nuovo worktree
composer-place-local = Locale
composer-snapshot = Cattura uno screenshot
composer-mention-file = Menziona un file
composer-use-skill = Usa una skill
composer-source-control = Controllo del codice sorgente

composer-ask-again = Chiedi di nuovo

## What a message or its box says

composer-message = Messaggio
composer-images = { $count ->
    [one] { $count } immagine
   *[other] { $count } immagini
}
composer-restore-machine-away = Il suo computer non è connesso.

## Which computer a thread is on

composer-on-this-computer = Su { -this-computer }
composer-machine-title = Il nuovo thread lavora su
composer-machine-add = Aggiungi a un altro computer…
composer-machine-reconnecting = riconnessione in corso…
composer-machine-asleep = in sospensione

## Attachments on their way to another computer

composer-upload-packing = Preparazione di una cartella da inviare a { $machine }…
composer-upload-sending = Invio di { $count } file a { $machine } · { $sent } di { $total }
composer-upload-too-big = { $name } è troppo grande per inviarlo a { $machine }: il limite per ogni file è { $limit }.
composer-upload-failed = Impossibile inviare { $name } a { $machine }: { $why }
composer-upload-dropped = Impossibile inviare { $name } a { $machine }. Riprova quando la connessione sarà di nuovo disponibile.
## No connection

composer-offline = Offline

## A thread's branch

composer-detached-head = HEAD scollegato
composer-branch-new = Nuovo branch…

## The checks of a thread's pull request

composer-checks-failed = CI non riuscita
composer-checks-open = Vedi su GitHub

## Counts of tokens

composer-switch-tokens = { $tokens } token
composer-switch-size = { $tokens } token su { $budget }

composer-no-agent-looking = Trek sta ancora cercando i tuoi agenti. Il messaggio resta qui.
composer-no-agent-send = Prima configura un agente. Fino ad allora il messaggio resta qui.
composer-plan-heard-on = Modalità piano attiva
composer-plan-heard-off = Modalità piano disattivata
composer-worktree-branch-tip = { $branch }, da { $base }
composer-worktree-base-branch-tip = Il worktree parte da { $branch }, il branch attivo nella cartella del progetto
composer-source-control-changes = Controllo del codice sorgente: { $changes }
composer-no-agent-send-tip = Configura un agente qui sopra per inviare
composer-agents-looking = Ricerca degli agenti…
composer-no-agent = Ancora nessun agente
composer-placeholder-no-agent = Scrivi ora e invia quando un agente è pronto
## Sending a message

composer-plan-off-to-send-this = { $why } Disattiva Piano per inviarlo.
composer-consult-refused = Impossibile consultare: { $why }.
composer-edit-while-running = Interrompi il turno in corso per inviare il messaggio modificato.
composer-edit-too-late = Quel messaggio non si può più modificare.
composer-arena-too-few = L’arena richiede almeno due proposte. Scegli un altro modello.
composer-arena-too-many = L’arena accetta fino a { $most } proposte contemporaneamente. Rimuovine { $extra }.
composer-arena-no-judge = Nessun modello disponibile come giudice. Deve essere diverso da quello del thread.
composer-consult-unknown = Nessun modello «{ $query }» da consultare.
composer-arena-name-up-to = L’arena accetta fino a { $most } proposte contemporaneamente. Scegli al massimo { $most } modelli.
composer-consult-name-one = Indica un modello da consultare: /consult sol high: la tua domanda
## A turn Trek's closing cut off

composer-was-waiting = Ti aspettava quando Trek è stato chiuso
composer-question-gone = La domanda è andata persa alla chiusura di Trek. Chiedi all’agente di ripeterla.
composer-edit-message = Modifica messaggio
composer-restore-files = Ripristina file
composer-restore-unchanged = I file sono come quando questo messaggio è stato inviato la prima volta.
composer-restore-checking = Ricerca dei file modificati in corso…
composer-restore-unchecked = Impossibile controllare i file: { $why }
composer-restore-tip = Riporta i file com’erano quando questo messaggio è stato inviato la prima volta:
composer-restore-deletes = elimina { $path }
composer-restore-brings-back = ripristina { $path }
composer-restore-reverts = annulla le modifiche a { $path }
composer-restore-more = { $count ->
    [one] e un altro
   *[other] e altri { $count }
}
composer-restore-count = { $n ->
    [one] Ripristina { $n } file
   *[other] Ripristina { $n } file
}
composer-editing = Modifica del messaggio · Esc per annullare
composer-edit-cancel = Annulla modifica
## The chips above it

composer-pr-creating = Creazione della PR in corso
composer-pr-create = Crea PR
## A usage limit

composer-limit-clock = { $clock } (tra { $countdown })
composer-limit-reset = Limite ripristinato
composer-limit-wrapped = Concluso prima del limite
composer-limit-reached = Limite raggiunto
composer-limit-resumes = Riprende: { $when }
composer-limit-resets = Reset { $when }
composer-limit-ready = Pronto a continuare
composer-limit-continue = Continua su { $account }
composer-limit-continue-tip = Continua con questo account in una nuova sessione a partire da un riepilogo del thread
composer-limit-resume = Riprendi in automatico
composer-snooze = Rimanda
composer-snooze-until-reset = Rimanda fino al ripristino
composer-switch = Cambia…
composer-switch-agent = Cambia agente…
composer-queued-for-reset = Invio al ripristino del limite
composer-queued-for-retry = Invio al prossimo tentativo
composer-move-up = Sposta su
composer-move-down = Sposta giù
composer-limit-unqueue = Non inviare al ripristino del limite
composer-offline-now = Nuovo tentativo in corso
composer-offline-seconds = Nuovo tentativo tra { $seconds } s
composer-offline-minutes = Nuovo tentativo tra { $minutes } min
composer-offline-queued = { $count } in attesa di invio
composer-offline-tries = { $count ->
    [one] { $count } tentativo finora
   *[other] { $count } tentativi finora
}
composer-offline-try-now = Riprova ora
composer-offline-stop-tip = Lascia il turno al punto in cui si è fermato
## The + menu and what it attaches

composer-attach = Allega
composer-attach-photos-videos = Foto e video…
composer-attach-files = File…
composer-attach-photos-files = Aggiungi foto e file
composer-attach-folder = Aggiungi cartella
composer-from-paper = Da Paper: { $selection }
composer-snapshot-failed = Impossibile allegare lo screenshot: { $why }.
composer-snipping-tool-failed = Impossibile aprire lo strumento di cattura: { $why }.
composer-snapshot-timed-out = È trascorso un minuto senza selezioni. Premi ⌘⇧S per riprovare ad allegare uno screenshot.
composer-snapshot-pick = Seleziona un’area… ⌘⇧S per annullare
composer-snapshot-window = Screenshot di una finestra
composer-snapshot-area = Screenshot di un’area
composer-snapshot-screen = Screenshot dello schermo
composer-paper-selection = Selezione di Paper
composer-run-command = Esegui un comando
composer-restate = Fai riformulare la richiesta
composer-restate-note = L’agente riformula la richiesta e aspetta la tua conferma prima di iniziare
## Consulting other models

composer-consult-others = Consulta altri modelli
composer-consult-pinned = Valgono per ogni messaggio: fai clic per toglierli dopo l’invio
composer-consult-pin = Mantienili anche per i prossimi messaggi
composer-consult-advise-note = Esaminano e suggeriscono. Decide { $agent }.
composer-consult-discuss-note = { $agent } ne discute con gli altri modelli fino a raggiungere un accordo (massimo { $rounds } scambi).
composer-consult-arena-note = { $agent } inquadra il problema. Ogni modello prepara una proposta. Un modello di un’altra famiglia valuta le proposte senza conoscerne gli autori. { $agent } combina le idee migliori.
composer-consult-arena-note-any = { $agent } inquadra il problema. Ogni modello prepara una proposta. Un altro modello valuta le proposte senza conoscerne gli autori. { $agent } combina le idee migliori.
composer-consult-arena-full = { $note } Al massimo { $most } proposte.
composer-consult-no-judge = Nessun altro modello disponibile
composer-consult-judge = Giudice
composer-consult-advise = Consiglio
composer-consult-discuss = Discussione
composer-consult-arena = Arena
composer-consult-implement = Poi implementa
composer-consult-report = Solo resoconto
composer-consult-no-judges = Nessun altro modello disponibile come giudice.
composer-consult-tip = Fai consultare altri modelli prima della risposta
composer-consulting = Da consultare: { $models }
composer-consulting-pinned = Da consultare: { $models } · per ogni messaggio
composer-consult-refused-tip = Impossibile consultare: { $why }
composer-consult = Consulta
composer-place-title = Il nuovo thread lavora in
composer-place-local-option = Locale: la cartella del progetto
composer-place-worktree-option = Nuovo worktree con un branch dedicato
composer-place-no-branch = La cartella del progetto non è su un branch da cui partire.
composer-place-no-commits = Il repository non ha commit da cui partire.
composer-worktree-tip = Lavora in un worktree dedicato ({ $path })
composer-place-local-tip = Lavora su { -this-computer }, nella cartella del progetto
composer-worktree-from = da
composer-worktree-base-tip = Il branch del worktree parte da quello della cartella del progetto
composer-branch-changed-ahead = { $changed ->
    [one] { $changed } modificato
   *[other] { $changed } modificati
} · ↑{ $ahead }
composer-branch-switch = Cambia branch
composer-branch-taken = { $branch }  (in un altro worktree)
composer-branch-default = { $branch }  (predefinito)
composer-not-git = Non è un repository Git
composer-worktree-missing-note = La cartella di { $branch } non esiste più. I messaggi restano in attesa finché il thread non avrà di nuovo una cartella.
composer-worktree-creating = Creazione del worktree in corso…
composer-folder-shared = Anche un altro thread sta modificando questa cartella
composer-folder-use-worktree = Usa un worktree la prossima volta
composer-awaiting-plan-note = In attesa che tu approvi il piano
composer-awaiting-question-note = In attesa della tua risposta
composer-awaiting-secret-note = In attesa di un segreto
composer-awaiting-approval = Serve il tuo consenso
composer-awaiting-approval-note = In attesa della tua approvazione
composer-awaiting-tip = { $waiting } · ⌘. interrompe il turno
composer-stop-which = Quale interrompere?
composer-stop-all = Interrompi tutti e { $count }
composer-stop-tip = Interrompi ⌘. · { $hint }
composer-agent-updating = Aggiornamento di { $name } in corso. I messaggi verranno inviati al termine.
composer-restate-tip = L’agente riformula la richiesta e aspetta la tua conferma prima di iniziare. Fai clic per disattivare.
composer-plan-off-to-send = { $why } Disattiva Piano per inviare.
composer-plan-on-tip = Modalità piano attiva: l’agente pianifica prima di modificare qualsiasi cosa (⇧⇥)
composer-plan-tip = Modalità piano: l’agente pianifica prima di modificare qualsiasi cosa (⇧⇥)
composer-plan = Piano
composer-terminal-hide-tip = Nascondi il terminale (⌃`)
composer-terminal-show-tip = Un terminale sotto la chat (⌃`)
composer-placeholder = Chiedi o crea · / comandi · @ file
composer-placeholder-steer = Intervieni nel turno in corso · ⌥↩ per mettere in coda
composer-placeholder-queue = Metti in coda per la fine del turno · ⌥↩ per intervenire subito
composer-placeholder-declines = Rispondi per rifiutare e dire perché
composer-placeholder-keeps-planning = Rispondi per continuare a pianificare e dire cosa cambiare
composer-placeholder-secret = Inserisci il segreto nella scheda qui sopra
composer-placeholder-answers = Scrivi la tua risposta alla prima domanda
## What sending does: the send button's tooltip

composer-send-tip = Invia { $send } · Nuova riga { $line }
composer-steers = { $send } per intervenire nel turno in corso · ⌥↩ per mettere in coda
composer-queues = { $send } per mettere in coda · ⌥↩ per intervenire subito
composer-reply-secret = Il segreto va nella scheda qui sopra
composer-reply-answers = { $send } per rispondere alla prima domanda
composer-reply-declines-or-queues = { $send } per rifiutare e inviare il messaggio · ⌥↩ per metterlo in coda
composer-reply-declines = { $send } per rifiutare e inviare il messaggio
## A pull request's failing checks

composer-checks-still-failing = La CI fallisce ancora
composer-checks-reading = Lettura del log in corso…
## The chip that compacts a thread

composer-compact-spoken = Compatta la conversazione
composer-compact = Compatta
## The model menu

composer-model-fast = Veloce
composer-model-effort = Ragionamento
composer-model-account = Account
composer-account-note = Un altro account continua in una nuova sessione, da un riepilogo di questo thread.
composer-model-search = Cerca modelli
composer-models-favorite = Modelli preferiti
composer-models-through = Modelli tramite { $agent }
composer-models-older = Modelli precedenti
composer-model-use = Usa «{ $model }»
composer-model-favorites = Preferiti
composer-models-loading = Caricamento dei modelli in corso…
composer-models-no-favorites = Passa il puntatore su un modello e premi la stella per tenerlo qui.
composer-models-no-match = Nessun modello corrisponde.
composer-models-none-key = Nessun modello ricevuto da { $name }. Controlla la sua chiave.
composer-models-unlisted = { $agent } non ha ancora elencato i suoi modelli.
composer-models-none-running = Nessun modello ricevuto da { $name }. È in esecuzione?
composer-models-none-ollama = Ancora nessun modello. In un terminale: ollama pull qwen3-coder
composer-models-none-lm-studio = Ancora nessun modello. In { $name }, scaricane uno e lascia attivo il server.
composer-models-none-file = Ancora nessun modello. Avvia { $name } con il file di un modello.
## How much of the context is used

composer-context = Contesto { $percent }% · { $used } su { $window }
## How much the agent may do without asking

composer-full-access-locked = Bloccato su { $name }. Solo { $name } può sbloccarlo, nelle sue Impostazioni → { settings-page-permissions }: niente che lo raggiunga dalla rete può farlo. Da qui puoi scegliere al massimo { palette-auto }.
composer-full-access-off = Attivalo in Impostazioni → { settings-page-permissions } per usarlo.
## The lists of files, skills and commands

composer-files-no-project = Apri un progetto per menzionarne i file
composer-files-indexing = Indicizzazione dei file del progetto in corso…
composer-files-no-match = Nessun file corrispondente
composer-skills-no-match = Nessuna skill corrispondente
composer-commands-no-match = Nessun comando corrispondente
## The suggested end of a message

composer-suggestion-accept = Premi Tab per accettare
composer-suggestion-spoken = Suggerimento: { $text } Tab per accettare.
## Messages waiting for the turn to end

composer-files = { $count } file
composer-queued-from = Da { $name }
composer-send-now = Invia ora
composer-steer-now-tip = Interrompi l’attesa e invia subito il messaggio all’agente
composer-queued-editing = In modifica · Esc per annullare
## The agent's list of steps

composer-steps-on = Passo { $step } di { $total }
composer-steps-part = { $total ->
    [one] { $done } di 1 passo completato
   *[other] { $done } di { $total } passi completati
}
composer-steps-all = { $total ->
    [one] 1 passo completato
   *[other] Tutti i { $total } passi completati
}
composer-steps-added = aggiunto
composer-steps-before = { $count ->
    [one] 1 passaggio precedente
   *[other] { $count } passaggi precedenti
}
composer-steps-spoken = { $title }: { $step }
composer-steps-list = Passi
composer-steps-row-done = Completato: { $step }
composer-steps-row-on = In corso: { $step }
composer-steps-row-left = Da fare: { $step }
## Moving a thread to another agent

composer-switch-next = Il prossimo messaggio passa a { $agent }
composer-switch-next-stops = Il prossimo messaggio interrompe il turno e passa a { $agent }
composer-switch-your-next = Il tuo prossimo messaggio passa a { $agent }.
composer-switch-goes-along = Porta con sé la conversazione fin qui.
composer-switch-stops-turn = Interrompe questo turno e porta con sé la conversazione fin qui.
composer-switch-stay = Resta
composer-switch-stay-on = Resta su { $from }
composer-switch-preview-tip = Vedi cosa verrà inviato con il prossimo messaggio
composer-switch-preview = Incluso nel prossimo messaggio
## Attaching files and pictures

attachment-failed = Impossibile allegare { $label }: { $why }.
attachments-failed = Impossibile allegare { $count } immagini ({ $names }): { $why }.
attachment-svg = l’SVG non è supportato, incolla un PNG o un JPEG
attachment-unreadable = non è stato possibile leggerne i dati
attachment-not-converted = non è stato possibile convertirla in PNG
attachment-heif = Windows legge le foto HEIC solo con le Estensioni per immagini HEIF del Microsoft Store
attachment-too-big-to-read = pesa { $size } e Trek non riesce a leggerla per ridurla
attachment-still-too-big = pesa ancora più di { $size } dopo la riduzione
attachment-not-reduced = non è stato possibile ridurla
attachment-folder = Cartella
attachment-not-found = Non trovato
## An image shown large

preview-copied = Immagine copiata
preview-not-copied = Impossibile copiare l’immagine: { $why }
preview-position = { $index } di { $count }
preview-previous-tip = Precedente (←)
preview-next-tip = Successiva (→)
preview-copy-tip = Copia immagine (⌘C)
preview-remove-tip = Rimuovi dal messaggio (⌘⌫)
preview-close-tip = Chiudi (Esc)
