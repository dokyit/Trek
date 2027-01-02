## What a thread's mark says

mark-working = Al lavoro
mark-needs-you = Richiede il tuo intervento
mark-failed = Non riuscito
mark-unread = Non letto
mark-background = Attività in background
mark-study = Studio
mark-pinned = Fissato
mark-snoozed = Rimandato
mark-unsent = Non inviato

## The list

sidebar-inbox = Inbox
sidebar-phone-connected = Connesso
sidebar-phone-paired = Abbinato: { $when }

## A thread's sub-agents and background work, on hover

workers-model-on = { $m } su { $agent }
workers-spoken-asks = richiede il tuo intervento: { $asks }
workers-spoken-needs-you = richiede il tuo intervento
workers-spoken-working = al lavoro da { $time }
workers-count = { $count ->
    [one] 1 subagente
   *[other] { $count } subagenti
}
workers-need-you = { $count ->
    [one] { $who } richiede il tuo intervento
   *[other] { $who } richiedono il tuo intervento
}
workers-working = { $who } al lavoro
workers-more = { $count ->
    [one] un altro
   *[other] altri { $count }
}
workers-failed = { $failed ->
    [one] 1 non riuscito
   *[other] { $failed } non riusciti
}
workers-finished = { $finished ->
    [one] 1 ha finito
   *[other] { $finished } hanno finito
}
workers-and-more = { $line } e { $more }
workers-spoken-background = In background: { $b }
workers-one = Subagente
workers-under-a-minute = meno di un minuto
workers-minutes = { $count ->
    [one] 1 minuto
   *[other] { $count } minuti
}
workers-hours = { $count ->
    [one] 1 ora
   *[other] { $count } ore
}
workers-list = { $some } e { $last }
job-more = { $count ->
    [one] un altro
   *[other] altri { $count }
}
job-checks = controlli CI
job-dev-server = { $count ->
    [one] server di sviluppo
   *[other] { $count } server di sviluppo
}
job-test-watcher = { $count ->
    [one] test in continuo
   *[other] { $count } test in continuo
}
job-tests = { $count ->
    [one] esecuzione di test
   *[other] { $count } esecuzioni di test
}
job-build = { $count ->
    [one] build
   *[other] { $count } build
}
job-log = { $count ->
    [one] log
   *[other] { $count } log
}
job-timer = { $count ->
    [one] timer
   *[other] { $count } timer
}
job-watcher = { $count ->
    [one] monitoraggio
   *[other] { $count } monitoraggi
}
job-command = { $count ->
    [one] 1 comando
   *[other] { $count } comandi
}
job-task = { $count ->
    [one] 1 attività
   *[other] { $count } attività
}
workers-open-to-answer = Apri per rispondere
workers-label = Subagenti e attività in background
workers-background = In background
workers-runs-on = In esecuzione su { $what }

## Searching and filtering

sidebar-search = Cerca
sidebar-search-projects = Cerca progetti…
sidebar-chats-without-project = chat senza progetto
sidebar-only = Solo { $name }
sidebar-show-every-project = Mostra tutti i progetti
sidebar-filter = Filtra i thread per progetto
sidebar-all-projects = Tutti i progetti
sidebar-no-project = Nessun progetto
sidebar-filter-by = Filtra per { $name }
sidebar-nothing-matches = Nessun risultato per «{ $q }»
sidebar-search-covers = La ricerca riguarda titoli e messaggi.

## Its buttons

sidebar-add-project = Aggiungi progetto
sidebar-open-folder = Apri cartella…
sidebar-clone = Clona da GitHub…
sidebar-new-without-project = Nuovo thread senza progetto
sidebar-basecamp = Basecamp
sidebar-basecamp-tip = Basecamp (⌘⇧H)
sidebar-notes = Note
sidebar-notes-tip = Appunti al volo (⌘⇧J)
sidebar-study-tip = Impara qualsiasi cosa con un tutor (⌘⇧U)
sidebar-bots = Bot
sidebar-bots-waiting = { $bots_waiting ->
    [one] Bot, 1 richiede il tuo intervento
   *[other] Bot, { $bots_waiting } richiedono il tuo intervento
}
sidebar-bots-tip = Bot di Telegram, Manus, OpenAI e altri, oltre a quelli di Trek
sidebar-new-thread-tip = Nuovo thread (⌘N)
sidebar-new-here = Nuovo thread qui
sidebar-keep-writing = Continua a scrivere
sidebar-project-settings = Impostazioni del progetto

## A thread's row

sidebar-interrupted = Interrotto
sidebar-resume = Riprendi
sidebar-waiting-for-you = In attesa di una tua risposta
sidebar-resuming = Ripresa in corso…
sidebar-not-resumed = Ripresa non riuscita
sidebar-retry = Riprova
sidebar-send-to-agent = Invia all’agente
sidebar-waiting-on-sub-agents = In attesa dei subagenti
sidebar-waiting = In attesa
sidebar-paused = In pausa
sidebar-auto-settle = Conclusione automatica
sidebar-auto-settle-default = Segui l’impostazione di Trek
sidebar-auto-settle-never = Non concludere mai questo thread

# On hover, a line each under the row's own icon.
row-working-for = Al lavoro da { $time }
row-unsent = Messaggio non inviato
row-pull-request = Pull request
row-pull-request-number = Pull request { $number }
# After the branch's name.
row-branch-from = worktree da { $base }
row-on-computer = Su { $machine }

## What a waiting thread's row says

waiting-for = In attesa: { $what }
waiting-approval = { $what }?
waiting-question = una domanda per te
waiting-plan = un piano da rivedere
waiting-sub-agent = Un subagente richiede il tuo intervento
waiting-failed = Non riuscito: { $error }
waiting-cut-short = Interrotto alla chiusura di Trek
thread-finished = Completato

## What an approval would do, after waiting-for: no capital, no full stop

asks-run = eseguire { $command }
asks-file = { $action ->
    [read] leggere
    [edit] modificare
   *[write] scrivere
} { $files }
asks-files-more = { $file } e { $count ->
    [one] un altro
   *[other] altri { $count }
}
asks-search = cercare { $query }
asks-fetch = aprire { $url }
asks-list = elencare i file { $pattern }
asks-web = cercare sul web { $query }
asks-network = accesso di rete a { $host }
asks-tool = usare { $tool }
asks-unnamed = { $action ->
    [run] eseguire un comando
    [permissions] concedere autorizzazioni
    [read] leggere un file
    [edit] modificare un file
   *[write] scrivere un file
}

## A pull request's failing checks

ci-failed-named = CI non riuscita: { $check }{ $more ->
    [0] {""}
    [one] {" "}e un altro
   *[other] {" "}e altri { $more }
}
ci-check-failed = { $check }{ $more ->
    [0] {""}
    [one] {" "}e un altro
   *[other] {" "}e altri { $more }
} in errore
ci-still-failing = CI ancora non riuscita

## A project's menu

sidebar-only-this-project = Mostra solo questo progetto
sidebar-copy-path = Copia percorso
sidebar-archive-finished = { $count ->
    [one] Archivia 1 thread concluso
   *[other] Archivia { $count } thread conclusi
}
sidebar-remove-project-ask = Rimuovi progetto…
sidebar-remove-project-title = Rimuovere «{ $name }» da Trek?
sidebar-remove-project-note = Il progetto esce dalla sidebar e i suoi thread vengono archiviati. Puoi ripristinarli dall’elenco Archiviati. I file su disco e la cronologia degli agenti restano intatti.
sidebar-remove-project = Rimuovi progetto
sidebar-settled = Conclusi
sidebar-archived = Archiviati
sidebar-restore = Ripristina
sidebar-resume-all = Riprendi tutti
sidebar-leave-interrupted = Lasciali come sono
sidebar-projects = Progetti
sidebar-mark-all-read = Segna tutti come letti
sidebar-show-less = Mostra meno
sidebar-show-count-more = { $count ->
    [one] Mostrane un altro
   *[other] Mostra altri { $count }
}
sidebar-show-more = Mostra altri
sidebar-project-empty = Ancora nulla
sidebar-project-empty-note = Qui compariranno i thread avviati in questo progetto.
sidebar-finding-threads = Ricerca dei tuoi thread in corso…
sidebar-inbox-zero = Inbox vuota
sidebar-inbox-zero-note = Qui compariranno gli agenti al lavoro e tutto ciò che richiede il tuo intervento.
sidebar-devices-tip = Impostazioni di telefono e computer
sidebar-devices = Dispositivi
sidebar-plugin-pages = Pagine

## Usage card

usage-title = Utilizzo
usage-runs-out = A questo ritmo, { $name } si esaurisce tra circa { $time }.
usage-lasts = A questo ritmo, { $name } dura fino al prossimo ripristino.
usage-out = { $name } ha esaurito il limite.
usage-out-until = { $name } ha esaurito il limite. Torna disponibile tra { $time }.
usage-most-room = { $name } ha più margine: { $left }% rimanente.
usage-name-account = { $name } ({ $account })
usage-tip = Utilizzo · { $agent }: { $limit }, { $left }% rimanente
usage-left = { $left }% rimanente
usage-left-until = { $left }% rimanente · { $until }
usage-show = Mostra in Utilizzo
usage-picked = Fine
usage-choose = Scegli provider
usage-none-picked = Nessun provider selezionato. Usa il pulsante … qui sopra per sceglierne uno.
usage-none-yet = Ancora nessun limite da mostrare. Accedi a Claude Code o Codex e i limiti del piano compariranno qui.
usage-no-limits = Questo piano non ha limiti di utilizzo.
usage-resets = Reset { $resets }
usage-today-cost = Oggi in Trek: { $tokens } token, cache inclusa · ≈ { $cost }
usage-today = Oggi in Trek: { $tokens } token, cache inclusa
usage-today-none = Nessun utilizzo oggi.
usage-as-of-now = Aggiornato ora
usage-as-of-ago = Aggiornato { $time } fa
usage-as-of = Aggiornato: { $date }
usage-limit-resets = Ripristini dei limiti
usage-resets-available = { $n ->
    [one] 1 disponibile
   *[other] { $n } disponibili
}
usage-reset-expires = Scade { $when }
usage-use-reset = Ripristina
usage-use-reset-title = Usare «{ $title }»?
usage-use-reset-note = I limiti di utilizzo vengono ripristinati subito. Il credito utilizzato non è rimborsabile.
usage-full = Fino a 3 alla volta. Prima deselezionane uno.
usage-up-to-three = Fino a 3 alla volta.
usage-picked-by-you = Scelti da te
usage-picked-automatically = Scelti in automatico
usage-pick-automatically = Scegli in automatico

## Trek's updates

updater-ready = Trek { $version } è pronto
updater-restart = Riavvia
updater-options = Opzioni
updater-available = È uscito Trek { $version }
updater-get = Scarica
updater-downloading = Download di Trek { $version } in corso…
updater-whats-new-in-trek = Novità di Trek { $version }
updater-updated = Aggiornato alla { $version }
agent-updates-title = Aggiornamenti degli agenti
agent-updates-count = { $n ->
    [one] 1 aggiornamento degli agenti
   *[other] { $n } aggiornamenti degli agenti
}
updater-whats-new-in = Novità della versione { $version }
updater-changes = Cosa è cambiato · { $count } versioni
updater-compare = Confronta su GitHub
updater-release = Versione su GitHub
updater-whats-new = Novità
