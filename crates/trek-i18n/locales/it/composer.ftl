composer-stop = Ferma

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
composer-study-quiz = Che argomento copre il quiz? Allega una vecchia prova per seguirne lo stile
composer-study-solve = Quale problema vuoi risolvere? Incollalo o allega una foto
composer-study-research = A quale domanda deve rispondere la ricerca?
composer-study-read = Allega un documento, poi di’ cosa vuoi ricavarne
composer-study-book = Cosa deve insegnare il libro, e a chi si rivolge?
composer-study-lesson = Cosa deve spiegare la lezione?

## What each kind of study session does

composer-study-learn-tip = Scopre cosa sai già e insegna il resto passo dopo passo
composer-study-practice-tip = Problemi che si adattano a come lavori, con suggerimenti quando ti blocchi
composer-study-quiz-tip = Una serie di domande su un argomento, o nello stile di una vecchia prova che alleghi
composer-study-solve-tip = Affronta un problema con passaggi verificati e fonti
composer-study-research-tip = Un resoconto con le fonti o nuove idee su una domanda
composer-study-read-tip = Leggi il tuo documento con il tutor accanto, che cita le pagine
composer-study-book-tip = Un libro a capitoli con quiz e dimostrazioni da seguire
composer-study-lesson-tip = Una lezione narrata in video o audio

composer-aside = A parte
composer-aside-tip = Chiedilo a parte: una chat laterale risponde senza svelare la risposta alla domanda in corso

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
composer-machine-asleep = in stop

## Attachments on their way to another computer

composer-upload-packing = Preparazione di una cartella da inviare a { $machine }…
composer-upload-sending = Invio di { $count } file a { $machine } · { $sent } di { $total }
composer-upload-too-big = { $name } è troppo grande per inviarlo a { $machine }: il limite per ogni file è { $limit }.
composer-upload-failed = Impossibile inviare { $name } a { $machine }: { $why }
composer-upload-dropped = Impossibile inviare { $name } a { $machine }: la connessione è caduta. Invia di nuovo quando torna.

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
