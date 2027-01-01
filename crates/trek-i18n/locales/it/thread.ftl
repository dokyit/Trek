server-continue = Continua
tool-agent = Agente
hub-pull-blocked = Un thread sta lavorando in questa cartella: esegui il pull quando ha finito.
hub-git-done = { $command } completato
hub-git-failed = { $command } non riuscito
hub-publish = Pubblica branch
hub-changes = Modifiche
approval-messages-hour = Consenti messaggi a questo thread per un’ora

## Comments on a diff

diff-comment-placeholder = Lascia un commento
diff-comments-cleared = { $count ->
    [one] 1 commento eliminato
   *[other] { $count } commenti eliminati
}
diff-comment = Commento
diff-comment-save = Commenta
diff-lines = { $count ->
    [one] Riga { $first }
   *[other] Righe { $first }-{ $last }
}
diff-lines-removed = { $count ->
    [one] Riga { $first }, rimossa
   *[other] Righe { $first }-{ $last }, rimosse
}
diff-on-lines = { $count ->
    [one] alla riga { $first }
   *[other] alle righe { $first }-{ $last }
}
diff-on-lines-removed = { $count ->
    [one] alla riga rimossa { $first }
   *[other] alle righe rimosse { $first }-{ $last }
}
diff-comment-on = Commento { $lines }
diff-comment-editing-on = Modifica del commento { $lines }
diff-comment-editing = Modifica di un commento
diff-comment-tip = Commenta ({ $keys })
diff-send-tip = Invia all’agente ({ $keys })
diff-comments = { $count ->
    [one] 1 commento
   *[other] { $count } commenti
}
diff-viewed = · { $viewed } di { $of } visti

answer-image-missing = Immagine non trovata
answer-image-unreadable = Impossibile mostrare qui questa immagine
server-yes = Sì
server-no = No

## Which computer something is on, or from

answer-on-machine = Su { $machine }: { $path }
hub-source-on = Su { $machine }
hub-source-image = Immagine { $number }
## What an agent asks

tool-question = Domanda

## The context card, from the ring under the composer

context-title = Contesto

## Archiving or deleting a thread

thread-archive-title = Archiviare «{ $title }»?
thread-archive-confirm = Archivia
thread-delete-title = Eliminare «{ $title }»?
thread-delete-note = Il thread e la sua trascrizione vengono eliminati da Trek. L’azione non può essere annullata.

## The files a turn changed, under its answer

changes-edited = { $count ->
    [one] 1 file modificato
   *[other] { $count } file modificati
}
changes-review = Rivedi
changes-estimated = Conteggio basato sulle modifiche dell’agente (nessun checkpoint git per questo turno): quelle fatte dai comandi non sono incluse.
changes-binary = binario
changes-renamed = { $path } · rinominato da { $from }
changes-show-diff = Mostra le modifiche

## The overview: where a thread works and what it has to hand

hub-title = Panoramica
hub-hide = Nascondi panoramica
hub-show = Mostra panoramica
hub-source-attached = Allegato
hub-source-mentioned = Menzionato
hub-source-edited = Modificato
hub-source-read = Letto
hub-lineage-gone = Un thread non più in Trek
hub-handed-over = Cambio di agente
hub-where = Dove
hub-open-in-file-manager = { -os.kind ->
    [mac] Apri nel Finder
    [windows] Apri in Esplora file
   *[other] Apri nel gestore file
}
hub-open-more = Altri modi per aprire
hub-run-add = Aggiungi un’azione del progetto…
hub-run = Esegui { $action }
hub-run-more = Altre azioni da eseguire
hub-run-edit = Modifica azioni…
hub-branch-elsewhere = in un altro worktree
hub-branch-default = predefinito
hub-no-remote = Nessun remote
hub-no-branch = Nessun branch attivo
hub-no-remote-note = serve per pull e push
hub-no-branch-note = passa a un branch per il pull
hub-git-more = Altre azioni Git
hub-context = { $percent }% · { $used } su { $window }
hub-usage-resets = { $left }% rimanente · Reset { $when }
hub-agents = Subagenti · { $count }
hub-team = Team · { $count }
hub-agents-running = { $count } in esecuzione
hub-agents-waiting = { $count } in attesa
hub-agents-done = { $count ->
    [one] 1 completato
   *[other] { $count } completati
}
hub-agents-stopped = { $count ->
    [one] 1 interrotto
   *[other] { $count } interrotti
}
hub-this-thread = Questo thread
hub-sources = Fonti
hub-source-fetched = Consultata
hub-sources-fewer = Mostra meno
hub-sources-all = Mostra tutte ({ $count })
hub-lineage = Thread collegati
hub-source-gone = { $path } non c’è più

## Reading an answer aloud

speech-voice-mac = la voce del Mac
speech-voice-windows = la voce di Windows
speech-failed = Impossibile leggere ad alta voce con { $voice }.
speech-failed-why = Impossibile leggere ad alta voce con { $voice }: { $why }
speech-nothing = Non c’è nulla da leggere ad alta voce.
speech-no-voice = Nessuna voce disponibile per la lettura su questo computer.
## What came back from a sub-agent, a thread or a call

wake-thread = Il thread «{ $title }» { $how ->
    [failed] non è riuscito
    [approval] attende la tua approvazione
    [paused] è in pausa per il limite di utilizzo
    [resumed] riprende
    [interrupted] è stato interrotto
    [lost] non può più essere seguito
   *[finished] ha finito
}
wake-threads = { $count } thread e subagenti hanno risposto
wake-a-thread = un thread
wake-call = Esito di { $tool } su { $server }
wake-call-more = Esito di { $tool } su { $server } e { $count ->
    [one] di un’altra chiamata
   *[other] di altre { $count }
}
wake-a-server = un server
wake-sub-agent = { $model } { $how ->
    [failed] non ha completato il compito
    [stopped] è stato interrotto durante il compito
   *[done] ha risposto alla richiesta
} «{ $title }»
wake-sub-agents = { $count } subagenti hanno risposto
wake-a-sub-agent = Un subagente
wake-a-task = un’attività
team-news-one = { $post }
team-news = { $count ->
    [one] 1 messaggio dal team
   *[other] { $count } messaggi dal team
}
## Where a thread came from, and where its work went

lineage-started = Thread avviato
lineage-continued-in = Continua in
lineage-started-by = Avviato da
lineage-continued-from = Continua da
lineage-continued-on = Continua su
carry-worked-on = Lavoro svolto su { $machine }
carry-home-in = in { $branch }, perché nel frattempo la cartella qui è cambiata
carry-stayed-there = Restano lì: { $left }
carry-home-key-left-out = Una chiave in un messaggio in attesa è stata omessa
lineage-tip-sent-here = Questo thread è stato inviato qui da un altro computer abbinato a Trek
handoff-tip = Il nuovo agente riprende la conversazione da un riepilogo
handoff-title = Passaggio di contesto
lineage-tip-elsewhere = Questo thread è stato avviato da un agente su un altro computer abbinato a Trek
lineage-tip-gone = Quel thread è stato archiviato o eliminato
lineage-tip-started = Apri il thread avviato da questo agente
lineage-tip-continued-in = Apri il nuovo thread in cui è proseguito il lavoro
lineage-tip-started-by = Apri il thread da cui l’agente ha avviato quello attuale
lineage-tip-continued-from = Apri il thread in cui è iniziato il lavoro
## The turn, for a screen reader

turn-needs-you = { $name } ha bisogno di te. { $why }
turn-needs-you-more = { $name } ha bisogno di te. { $why } { $more ->
    [one] Dopo ce n’è un’altra.
   *[other] Dopo ce ne sono altre { $more }.
}
approval-spoken-cut = { $heading }. { $start }… Il resto è nella scheda.
## The bar over the composer while a turn runs

steps-earlier = +{ $count } precedenti
background-use-waiting = In attesa: stai usando { $app }
background-use-chip = { $app } in background
## A thread's background work

background-strip = In background
background-strip-count = · { $count } in corso
background-strip-stopping = Interruzione in corso…
background-strip-stop-tip = Interrompi
background-strip-hide = Nascondi
background-strip-full-output = Output completo
background-strip-not-shared = { $agent } non condivide l’output di questa attività mentre è in corso.
background-strip-output-note = Ultime righe dell’output, aggiornate ogni pochi secondi.
background-strip-no-output = Ancora nessun output.
background-strip-reading = Lettura dell’output in corso…
background-strip-running = in corso
background-strip-watching = Monitoraggio
background-strip-task = Attività
## A group of calls, in one line

activity-commands = { $place ->
    [first] { $count ->
        [one] Eseguito 1 comando
       *[other] Eseguiti { $count } comandi
    }
   *[later] { $count ->
        [one] eseguito 1 comando
       *[other] eseguiti { $count } comandi
    }
}
activity-edits = { $place ->
    [first] { $count ->
        [one] Modificato 1 file
       *[other] Modificati { $count } file
    }
   *[later] { $count ->
        [one] modificato 1 file
       *[other] modificati { $count } file
    }
}
activity-reads = { $place ->
    [first] { $count ->
        [one] Letto 1 file
       *[other] Letti { $count } file
    }
   *[later] { $count ->
        [one] letto 1 file
       *[other] letti { $count } file
    }
}
activity-searches = { $place ->
    [first] { $count ->
        [one] Eseguita 1 ricerca
       *[other] Eseguite { $count } ricerche
    }
   *[later] { $count ->
        [one] eseguita 1 ricerca
       *[other] eseguite { $count } ricerche
    }
}
activity-web-searches = { $place ->
    [first] { $count ->
        [one] Eseguita 1 ricerca sul web
       *[other] Eseguite { $count } ricerche sul web
    }
   *[later] { $count ->
        [one] eseguita 1 ricerca sul web
       *[other] eseguite { $count } ricerche sul web
    }
}
activity-fetches = { $place ->
    [first] { $count ->
        [one] Aperta 1 pagina web
       *[other] Aperte { $count } pagine web
    }
   *[later] { $count ->
        [one] aperta 1 pagina web
       *[other] aperte { $count } pagine web
    }
}
activity-tools = { $place ->
    [first] { $count ->
        [one] Usato 1 tool
       *[other] Usati { $count } tool
    }
   *[later] { $count ->
        [one] usato 1 tool
       *[other] usati { $count } tool
    }
}
activity-agents = { $place ->
    [first] { $count ->
        [one] Avviato 1 agente
       *[other] Avviati { $count } agenti
    }
   *[later] { $count ->
        [one] avviato 1 agente
       *[other] avviati { $count } agenti
    }
}
activity-list = { $some } e { $last }
activity-thought = Ragionamento
activity-denied = { $denied ->
    [one] 1 negato
   *[other] { $denied } negati
}
activity-failed-and-denied = { $failed ->
    [one] 1 non riuscito
   *[other] { $failed } non riusciti
}, { $denied ->
    [one] 1 negato
   *[other] { $denied } negati
}
activity-tools-looked-for = { $when ->
    [now] Ricerca di tool
   *[done] Tool cercati
}
activity-tools-loaded = { $when ->
    [now] Caricamento di tool
   *[done] Tool caricati
}
activity-tools-loaded-count = { $when ->
    [now] Caricamento di { $count } tool
   *[done] { $count ->
        [one] 1 tool caricato
       *[other] { $count } tool caricati
    }
}
activity-tools-loaded-of = { $when ->
    [now] Caricamento dei tool di { $server }
   *[done] Tool di { $server } caricati
}
activity-tools-loaded-of-s = { $when ->
    [now] Caricamento dei tool di { $server }
   *[done] Tool di { $server } caricati
}
## A call's row: its kind, before what it acted on

tool-run = Comando
tool-read = Lettura
tool-edit = Modifica
tool-write = Scrittura
tool-delete = Eliminazione
tool-move = Spostamento
tool-list = Elenco di file
tool-search = Ricerca
tool-search-web = Ricerca sul web
tool-fetch = Pagina web
tool-update-plan = Aggiornamento del piano
tool-plan = Piano
tool-think = Ragionamento
tool-other = Tool
tool-find = Ricerca
## What the agent is doing, in a few words

doing-threads = Lavoro con i thread
doing-sub-agents = Lavoro con i subagenti
doing-browser = Uso del browser
doing-phone = Uso del tuo iPhone
doing-paper = Progettazione in Paper
doing-writing = Scrittura di { $file }
doing-editing = Modifica di { $file }
doing-web-search = Ricerca sul web
doing-reading-site = Lettura di { $site }
doing-reading-web = Lettura di una pagina web
doing-agents = Avvio di agenti
doing-planning = Pianificazione
doing-thinking = Ragionamento
doing-asking = Domanda per te
doing-tool = Uso di { $tool }
doing-exploring = Esplorazione del progetto
doing-commands = Esecuzione di comandi
doing-tests = Esecuzione dei test
doing-building = Compilazione
doing-checking = Controllo del codice
doing-formatting = Formattazione
doing-installing = Installazione delle dipendenze
doing-app = Esecuzione dell’app
doing-committing = Commit
doing-pushing = Push
doing-pulling = Pull
doing-git = Lavoro con git
doing-reviewing = Revisione delle modifiche
doing-github = Controllo su GitHub
doing-network = Richieste di rete
doing-containers = Lavoro con i container
doing-script = Esecuzione di uno script
## Trek's tools for sub-agents and threads

threads-models = Modelli elencati
threads-task-status = Subagente controllato
threads-task-result = Risposta di un subagente letta
threads-task-cancel = Subagente interrotto
threads-list = Thread elencati
team-tool-post = Messaggio inviato al team
team-tool-read = Bacheca del team letta
threads-status = Thread controllato
threads-read = Risposta di un thread letta
threads-send = Messaggio inviato a un thread
threads-search = Ricerca nella trascrizione
threads-transcript = Trascrizione letta
threads-no-sub-agent = Impossibile avviare un subagente
threads-no-thread = Impossibile avviare un thread
threads-no-handoff = Impossibile passare il lavoro
## Trek's browser and iPhone tools

browser-open = Pagina aperta
browser-tabs = Schede del browser elencate
browser-switch = Scheda cambiata
browser-close = Scheda chiusa
browser-back = Ritorno alla pagina precedente
browser-forward = Passaggio alla pagina successiva
browser-reload = Pagina ricaricata
browser-snapshot = Pagina letta
browser-click = Clic nella pagina
browser-type = Testo scritto nella pagina
browser-fill-secret = Credenziali inserite da Trek
browser-press = Tasto premuto nella pagina
browser-select = Opzione scelta
browser-hover = Puntatore spostato nella pagina
browser-scroll = Pagina fatta scorrere
browser-wait = Attesa della pagina
browser-screenshot = Screenshot della pagina
browser-text = Testo della pagina letto
browser-script = Script eseguito nella pagina
phone-status = iPhone controllato
phone-screenshot = Schermata dell’iPhone visualizzata
phone-elements = Schermo dell’iPhone letto
phone-wait = Attesa dell’iPhone
phone-tap = Tocco sull’iPhone
phone-swipe = Scorrimento sull’iPhone
phone-type = Testo scritto sull’iPhone
phone-key = Tasto premuto sull’iPhone
phone-home = Schermata Home dell’iPhone aperta
phone-open-app = App aperta sull’iPhone
phone-apps = App dell’iPhone elencate
phone-install = App installata sull’iPhone
phone-files = File sull’iPhone elencati
phone-push-file = File copiato sull’iPhone
phone-pull-file = File copiato dall’iPhone
phone-remove-file = File rimosso dall’iPhone
phone-release = Controllo dell’iPhone terminato
## Paper's tools

paper-guide = Guida di Paper letta
paper-file-info = File visto in Paper
paper-selection = Selezione letta in Paper
paper-layers = Livelli letti in Paper
paper-tree = Albero dei livelli letto in Paper
paper-screenshot = Frame visto in Paper
paper-code = Codice di un frame letto da Paper
paper-styles = Stili letti da Paper
paper-image = Immagine letta da Paper
paper-find = Ricerca nel progetto in Paper
paper-font = Font cercato in Paper
paper-tokens = Design token di Paper letti
paper-files = File elencati in Paper
paper-comments = Commenti letti in Paper
paper-comment = Commento letto in Paper
paper-commenters = Autori dei commenti letti in Paper
paper-artboard = Artboard creata in Paper
paper-draw = Disegno in Paper
paper-restyle = Stili modificati in Paper
paper-text = Testo modificato in Paper
paper-rename-layers = Livelli rinominati in Paper
paper-duplicate = Livelli duplicati in Paper
paper-move-layers = Livelli spostati in Paper
paper-delete = Livelli eliminati da Paper
paper-finish = Lavoro concluso in Paper
paper-open-file = File aperto in Paper
paper-create-file = File creato in Paper
paper-create-folder = Cartella creata in Paper
paper-rename-file = File rinominato in Paper
paper-archive = File archiviati in Paper
paper-restore = File ripristinati in Paper
paper-move-files = File spostati in Paper
paper-add-page = Pagina aggiunta in Paper
paper-rename-pages = Pagine rinominate in Paper
paper-reorder-pages = Pagine riordinate in Paper
paper-resolve-comment = Commento risolto in Paper
paper-create-tokens = Design token creati in Paper
paper-change-tokens = Design token modificati in Paper
paper-export = Esportazione da Paper
paper-export-pdf = PDF esportato da Paper
paper-other = Paper usato: { $tool }
## What the thread cost, under the composer

cost-in-plan = ≈ { $cost } ai prezzi API · inclusi nel piano
cost-with-consults = { $own } + ≈ { $consults } dai consulti
cost-with-sub-agents = { $own } + ≈ { $sub_agents } dai subagenti
cost-local = Eseguito su { -this-computer }, senza addebiti
cost-cached = { $percent }% dalla cache
cost-cached-detail = { $read } token del prompt su { $all } vengono dalla cache, che è più rapida ed economica di un nuovo invio.
cost-cached-written = Altri { $written } sono stati salvati nella cache per i turni successivi.
context-used = { $used } su { $window }
context-system = Sistema
context-skills = Skill
context-messages = Messaggi
context-free = Liberi
context-reserved = Riservati
context-system-detail = Il prompt dell’agente e le definizioni dei suoi tool
context-system-note = Stima: ciò che l’agente conta oltre a messaggi, skill e server.
context-instructions = Istruzioni
context-mcp-note = Stima: circa { $tokens } token per server.
context-skills-detail = { $count ->
    [one] 1 skill che puoi chiedere all’agente
   *[other] { $count } skill che puoi chiedere all’agente
}
context-skills-note = { $skills } · stima: circa { $tokens } token ciascuna.
context-messages-detail = { $count ->
    [one] 1 messaggio o risultato di tool
   *[other] { $count } messaggi e risultati di tool
}
context-messages-summarized = La trascrizione supera la finestra: l’agente l’ha riassunta.
context-messages-note = Stima basata sul testo ({ $characters } caratteri per token).
context-free-detail = Spazio per la conversazione, prima che l’agente debba compattare.
context-reserved-detail = Spazio tenuto libero per poter compattare
context-reserved-at = L’agente compatta a { $tokens } token.
context-reserved-note = Stima: questo agente non comunica la sua riserva.
context-summarizing = Riepilogo dei messaggi in corso
context-freed = { $tokens } token liberati
context-unchanged = L’agente ha lasciato il contesto com’era
context-full = Finestra di contesto piena
context-left = { $tokens } prima della compattazione
context-compact = Compatta ora
context-compacted = Compattato
context-cant-compact = { $agent } non può compattare su richiesta. Lo fa da solo quando serve.
context-compact-running = Interrompi il turno in corso per compattare.
context-compact-paused = Il thread è in pausa per un limite di utilizzo.
context-compact-tip = Chiedi a { $agent } di riassumere la conversazione e proseguire dal riepilogo.
context-paused-until = In pausa per un limite · Reset { $time }
context-limit-was-reset = In pausa · il limite si è ripristinato
context-paused = In pausa per un limite
context-resets-in = Reset tra { $time }
context-reset-unknown = Orario del reset sconosciuto
limit-even-pace = Consumo previsto a questo punto se usassi la quota a ritmo costante
context-session = Sessione
context-weekly = Settimana
context-under-a-minute = <1 min
context-minutes = { $minutes } min
context-hours = { $hours } h { $minutes } min
context-days = { $days ->
    [one] 1 giorno
   *[other] { $days } giorni
}
context-day-clock = { $weekday } { $time }
## A thread's menu

thread-copy-text = Copia come testo semplice
thread-copy-answer = Copia l’ultima risposta
thread-copy-folder = Copia percorso di lavoro
thread-copy-resume = Copia comando di ripresa
thread-copy-id = Copia ID del thread
thread-copy-title = Copia titolo
thread-copied-link = Link del thread copiato
thread-copied-markdown = Thread copiato come Markdown
thread-copied-text = Thread copiato come testo semplice
thread-copied-answer = Ultima risposta copiata
thread-copied-folder = Percorso di lavoro copiato
thread-copied-resume = Comando di ripresa copiato
thread-copied-id = ID del thread copiato
thread-copied-title = Titolo copiato
thread-copy-no-answer = Non c’è ancora una risposta da copiare
thread-copy-no-folder = Questo thread non ha un percorso di lavoro
thread-copy-no-resume = L’agente di questo thread non ha un comando per riprenderlo
thread-copy-nothing = Niente da copiare
thread-open-window = Apri in una nuova finestra
thread-open-beside = Apri a fianco
thread-archive-ask = Archivia thread…
thread-archive = Archivia thread
thread-unsettle = Sposta nell’inbox
thread-snooze-hour = Di 1 ora
thread-snooze-hours = Di 3 ore
thread-snooze-tomorrow = A domattina
thread-snooze-week = Alla prossima settimana
thread-wake = Riattiva ora
thread-regenerate-title = Rigenera titolo
thread-mark-unread = Segna come non letto
thread-delete = Elimina…
thread-delete-imported = Il thread viene rimosso definitivamente da Trek. L’originale resta nella cronologia dell’agente.
thread-open-in = Apri in
thread-title = Titolo del thread
thread-to-phone = Continua sul telefono
## What an MCP server asks the user

server-asks = { $server } chiede prima di «{ $tool }»
server-optional = { $field } (facoltativo)
server-kept = Una scelta «sempre» viene salvata in { $server }, non in Trek.
server-kept-elsewhere = Una scelta «sempre» viene salvata in { $server }, non in Trek. Si fa sul computer in cui è in esecuzione questo thread.
server-answer = Rispondi
server-more = C’è altro: scorri per leggere tutto
server-asks-again = { $server } lo chiede di nuovo: la richiesta precedente è scaduta, oppure ha altro da chiedere.
server-more-fields = C’è altro da compilare: scorri per vedere tutto
ask-count = 1 di { $waiting }
server-close = Chiudi senza fare nulla
## Where a sub-agent or a thread an agent started stands

task-running = In esecuzione
task-needs-you = Attende la tua approvazione
task-done = Completato
thread-paused-at-limit = In pausa per un limite di utilizzo
## A turn, and what can be done with it from its end

turn-working = { $name } sta lavorando
turn-finished = { $name } ha finito
turn-undo = Annulla questo turno
turn-undo-running = Interrompi il turno in corso per annullare
turn-retry-running = Interrompi il turno in corso per riprovare
turn-not-yours = Questo turno non è partito da un tuo messaggio
turn-retry-model = Riprova con un altro modello
turn-retry-with = Riprova con
turn-fork = Crea una diramazione da qui: un nuovo thread con la conversazione fino a questo punto
verify-passed = Controllato con la skill di verifica del progetto ({ $count ->
    [one] 1 esecuzione
   *[other] { $count } esecuzioni
}):
verify-failed = L’ultimo controllo con la skill di verifica del progetto non è riuscito:
verify-passed-label = Verificato
verify-failed-label = Verifica non riuscita
limit-row-resets = { $limit } · Reset { $at }
limit-row-reset = { $limit } · Ultimo reset { $at }
thread-jump-latest = Vai all’ultimo messaggio
## Messages, answers and thoughts

message-edit-running = Interrompi il turno in corso per modificare
message-edit = Modifica e invia di nuovo
message-rewind-running = Interrompi il turno in corso per tornare a questo punto
message-rewind = Torna a questo punto
message-fork = Crea una diramazione da qui: un nuovo thread con la conversazione prima di questo messaggio
message-copy = Copia messaggio
message-from-you = Tu
message-restate = Prima deve riformulare la richiesta
restate-ask = È questo che intendevi?
restate-yes = Esatto, procedi
restate-no = Non proprio…
answer-read-stop = Interrompi lettura
answer-read-aloud = Leggi ad alta voce
answer-copy = Copia risposta
thought-title = Ragionamento
error-sign-in-to = Accedi a { $agent }
error-copy = Copia errore
files-not-git = i file non vengono ripristinati: non è un repository git
files-steered = i file non vengono ripristinati: inviato durante il turno
files-checkpoint-failed = i file non vengono ripristinati: checkpoint non riuscito
files-no-checkpoint = i file non vengono ripristinati: nessun checkpoint
files-worktree-missing = i file non vengono ripristinati: manca il worktree
## Who a message consults, under it

consult-advise = Consulto di { $models } · { $then ->
    [implement] consiglio, poi implementa
   *[report] solo consiglio
}
consult-discuss = Consulto di { $models } · discussione, poi { $then ->
    [implement] implementa
   *[report] resoconto
}
consult-arena = Arena: { $models } · poi { $then ->
    [implement] implementa
   *[report] resoconto
}
consult-arena-judged = Arena: { $models } · giudice: { $judge } · poi { $then ->
    [implement] implementa
   *[report] resoconto
}
## A sub-agent's row

sub-agent-message-placeholder = Scrivi al subagente
sub-agent-stop = Interrompi questo subagente
sub-agent-message = Invia un messaggio al subagente
sub-agent-onward = Vai all’attività in corso
sub-agent-open-window = Apri il thread del subagente in una finestra
sub-agent-steps = { $count ->
    [one] 1 passaggio
   *[other] { $count } passaggi
}
sub-agent-woken-working = Il lavoro riprende più avanti nella conversazione
sub-agent-woken = Riattivato più avanti nella conversazione · { $state }
sub-agent-asking = Il subagente «{ $name }» ha una richiesta
sub-agent-asking-open = Apri
## Confirming a rewind, an undo or a retry

confirm-rewind-title = Tornare a prima di questo messaggio?
confirm-rewind = Riavvolgi
confirm-undo-title = Annullare questo turno?
confirm-undo = Annulla turno
confirm-retry-title = Riprovare questo turno?
confirm-retry-with-title = Riprovare con { $name }?
confirm-rewind-note = Questo messaggio e i successivi verranno rimossi dalla conversazione e dalla memoria di { $agent }. Ritroverai il tuo messaggio nel composer.
confirm-undo-note = Questo turno e i successivi verranno rimossi dalla conversazione e dalla memoria di { $agent }. Ritroverai il tuo messaggio nel composer.
confirm-retry-note = Questo turno e i successivi verranno rimossi dalla conversazione. { $agent } riceverà di nuovo il tuo messaggio.
confirm-recap = { $agent } non può riportare la sua sessione a questo punto, quindi continua in una nuova con un riepilogo.
confirm-files-unchanged = Niente da ripristinare: i file modificati in questi turni sono com’erano.
confirm-restore-files = Ripristina anche i file
confirm-file-revert = ripristina
confirm-file-delete = elimina
confirm-file-bring-back = recupera
confirm-file-left = resta com’è
confirm-file-kept = resta com’è (più recente, non nei checkpoint)
## An agent's question or plan

question-secret-placeholder = Scrivilo qui
question-hint-several = Oppure scrivi qui sotto la risposta alla prima domanda rimasta aperta.
question-hint = Oppure scrivi la tua risposta qui sotto e inviala.
question-multi = Scegli tutte le opzioni valide.
question-secret-note = Riservato: Trek lo invia all’agente senza mostrarlo né salvarlo.
question-title = { $agent } ha una domanda
question-skip = Salta
plan-title = Piano di { $agent }
plan-untouched = Non è stato ancora modificato nulla.
plan-keep = Continua a pianificare
plan-approve = Approva e inizia
## An approval

approval-wants = { $agent } chiede di approvare: { $title }
approval-lines = { $lines } righe: scorri per leggerle tutte
approval-for-this-bot = Consenti per questo bot…
approval-for-bot = Consenti per { $bot }
approval-in-project-ask = Consenti in questo progetto…
approval-in-project = Consenti in questo progetto
approval-hour = Per un’ora
approval-until-quit = Fino alla chiusura di Trek
approval-always-reference =Sempre, per questo riferimento
approval-with-presence = Approva con { -os.kind ->
    [mac] Touch ID
    [windows] Windows Hello
   *[other] la tua password
}
approval-checkout = Apri checkout
approval-once = Consenti una volta
approval-key-too-soon = La scheda è appena comparsa. Leggila, poi premi di nuovo il tasto.
approval-key-unread = Prima scorri fino in fondo, poi premi di nuovo il tasto.
approval-rule-stopped = Un’altra delle tue regole la bloccherebbe comunque.
approval-rule-not-covering = La regola non si applica alla richiesta di questa scheda.
approval-rule-allow = Consenti { $kind ->
    [command] il comando
    [edit] la modifica di file
    [fetch] la richiesta web a
   *[tool] il tool
}
approval-rule-note = D’ora in poi Trek autorizzerà automaticamente l’operazione. Puoi rimuovere la regola in Impostazioni › { settings-page-permissions }.
approval-rule-add = Aggiungi regola e consenti
## An agent asks for a secret

secret-card-title = { $agent } ha bisogno di un segreto
secret-card-note = Trek lo tiene in un file privato fino alla chiusura e dice all’agente dove si trova. Resta fuori dalla conversazione.
secret-card-decline = Rifiuta
thread-to-machine = Continua su { $name }
answer-open-program-note =
    { $path }

    Aprirlo avvia un programma. Aprilo solo se sai cosa fa.
answer-open-program = Aprire un file che avvia un programma?
answer-open-link-note =
    { $url }

    Questo link si apre nell’app che gestisce i link { $scheme }:. Aprilo solo se sai dove porta.
answer-open-link = Aprire un link in un’altra app?
answer-link-refused = Trek non apre i link { $scheme }:
answer-link-nowhere = Nessun file o URL in { $url }
## Links, paths and images in an answer

answer-path-missing = Non trovato: { $shown }
answer-path-unavailable = Non disponibile: { $shown }
answer-image-web = Immagine web non caricata
