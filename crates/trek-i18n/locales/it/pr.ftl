pr-commits = { $count } commit
pr-conflicts-with = { $count ->
    [0] Conflitti
    [one] 1 conflitto
   *[other] { $count } conflitti
} con { $base }

share-not-saved = Impossibile salvare: { $why }

## Where a pull request, a workflow run or a release stands

pr-creating = In creazione
pr-open = Aperta
pr-checking = In verifica
pr-ready = Pronta per il merge
pr-merging = Merge in corso
pr-merged = Merge eseguito
pr-closed = Chiusa
pr-releasing = Rilascio in corso
pr-published = Pubblicata
pr-passed = Riuscita
pr-failed = Non riuscita
pr-cancelled = Annullata
pr-starting = Avvio in corso
pr-publishing = Pubblicazione in corso
pr-building = Build { $number } di { $count }
pr-jobs-passed-of = { $passed } di { $count } riusciti
pr-jobs-failed-count = { $count ->
    [one] 1 non riuscito
   *[other] { $count } non riusciti
}
pr-conflicts = { $count ->
    [0] Conflitti
    [one] 1 conflitto
   *[other] { $count } conflitti
}
pr-resolving = Risoluzione in corso
pr-resolved = Risolti
pr-checks-failing = { $count ->
    [one] 1 controllo non riuscito
   *[other] { $count } controlli non riusciti
}
pr-checks-left = { $count } da finire
pr-checks-cancelled = Controlli annullati
pr-checks-cancelled-mark = Annullati

## The card's head: what it stands for, and what's in it

pr-pull-request = Pull request
pr-release = Release
pr-workflow = Workflow
pr-dry-run = Esecuzione di prova
pr-dry-run-of = Esecuzione di prova di v{ $version }
pr-jobs = { $count } job
pr-event-push = Push
pr-event-manual = Manuale
pr-event-scheduled = Pianificata
pr-open-on-github = Apri su GitHub
pr-job-failed-mark = { $job } · non riuscito
pr-job-skipped-mark = { $job } · saltato
pr-job-publish = Pubblicazione

pr-checks-passed-of = Controlli riusciti: { $passed } su { $count }
pr-checks-running-count = { $count } in corso
pr-checks-waiting-count = { $count } in attesa
pr-checks-skipped-count = { $count ->
    [one] 1 saltato
   *[other] { $count } saltati
}
pr-still-running = In corso: { $checks }
pr-still-waiting = In attesa: { $checks }
pr-still-running-and-waiting = In corso: { $checks } · { $count } in attesa
pr-check-skipped = Saltato

## The card's foot: how it went, and what to do next

pr-conflicts-resolved = Conflitti risolti
pr-conflicts-why = Le stesse righe sono cambiate in { $base }
pr-files-more = { $count ->
    [one] +1 altro
   *[other] +{ $count } altri
}
pr-resolve = Risolvi conflitti
pr-merge = Merge
pr-no-conflicts = Nessun conflitto
pr-no-conflicts-passed = Nessun conflitto · controlli riusciti: { $checks }
pr-branch-deleted = eliminato · { $ago }
pr-landed = { $count ->
    [one] Merge di 1 commit
   *[other] Merge di { $count } commit
} · { $ago }
pr-merged-into = Merge eseguito in { $base }
pr-closed-unmerged = Chiusa senza merge
pr-not-opened = Impossibile aprire la pull request
pr-not-created = Impossibile creare la pull request
pr-lost-pull-request = Impossibile continuare a seguire questa pull request
pr-lost-run = Impossibile continuare a seguire questa esecuzione
pr-lost-release = Impossibile continuare a seguire questa release
pr-merge-failed = Merge non riuscito
pr-merge-refused = impossibile eseguire il merge
pr-merge-unsure = Trek non è riuscito a recuperare lo stato da GitHub. Riprova tra un minuto.
pr-checks-failing-of = { $failing ->
    [one] 1 controllo su { $count } non riuscito
   *[other] { $failing } controlli su { $count } non riusciti
}
pr-checks-cancelled-count = { $count ->
    [one] 1 controllo annullato
   *[other] { $count } controlli annullati
}
pr-checks-passed = { $count ->
    [0] Nessuno riuscito
    [one] 1 riuscito
   *[other] { $count } riusciti
}
pr-all-checks-passed = Tutti i controlli riusciti
pr-published-to = Pubblicata sul canale { $channel }
pr-downloads-up = I download sono disponibili · { $ago }
pr-downloads-up-for = Download per { $platforms } disponibili · { $ago }
pr-release-notes = Note di rilascio
pr-open-run = Apri esecuzione
pr-rerun = Riesegui
pr-run-again = Esegui di nuovo
pr-rerun-failed = Impossibile rieseguire: { $why }
pr-view-log = Vedi log
pr-run-not-started = Impossibile avviare il workflow
pr-release-failed = Release non riuscita
pr-something-failed = Operazione non riuscita
pr-job-failed = { $job } non riuscito
pr-jobs-failed = { $count } job non riusciti
pr-other-jobs-passed = Gli altri job sono riusciti
pr-no-job-passed = Nessun job riuscito
pr-jobs-passed = { $passed ->
    [one] 1 job riuscito
   *[other] { $passed } job riusciti
} su { $count }
pr-gh-signed-out = Non hai effettuato l’accesso alla CLI di GitHub. Esegui gh auth login in un terminale.
pr-gh-missing = La CLI di GitHub non è installata (cli.github.com).
pr-gh-unavailable = gh non è disponibile

## A thread's worktree, and what goes with it

worktree-folder-gone = { $branch }: la sua cartella non c’è più
worktree-off = { $branch }, in un worktree da { $base }
worktree-already-gone = La cartella del worktree è già stata rimossa.
worktree-loses-changes = { $count ->
    [one] 1 modifica senza commit nel worktree andrebbe persa.
   *[other] { $count } modifiche senza commit nel worktree andrebbero perse.
}
worktree-branch-goes = Verrà eliminato anche il branch { $branch } perché tutti i suoi commit sono già in { $base }.
worktree-branch-stays = Il branch { $branch } mantiene { $count ->
    [one] il commit che manca
   *[other] i { $count } commit che mancano
} a { $base }.
worktree-branch-has = Il branch { $branch } ha { $count ->
    [one] 1 commit che manca
   *[other] { $count } commit che mancano
} a { $base }.
worktree-stays = Il suo worktree resta: { $more ->
    [0] ci lavora anche «{ $title }»
    [one] ci lavorano anche «{ $title }» e un altro
   *[other] ci lavorano anche «{ $title }» e altri { $more }
}.
worktree-moves-too = { $more ->
    [0] Ci lavora anche «{ $title }», che passa anch’esso alla cartella del progetto.
    [one] Ci lavorano anche «{ $title }» e un altro, che passano anch’essi alla cartella del progetto.
   *[other] Ci lavorano anche «{ $title }» e altri { $more }, che passano anch’essi alla cartella del progetto.
}
worktree-archive-note = Puoi rimuovere il worktree quando archivi il thread o conservarlo per usarlo in seguito.
worktree-archive-keep = Archivia e conserva il worktree
worktree-archive-remove = Archivia e rimuovi il worktree
worktree-delete-note = Il thread e la sua trascrizione vengono eliminati da Trek, insieme al worktree. L’azione non può essere annullata.
worktree-removes = Rimuove { $path }. Da quel momento il thread lavora nella cartella del progetto.
worktree-remove-keep-branch = Rimuovi solo il worktree
worktree-remove-with-branch = Rimuovi anche il branch
worktree-remove = Rimuovi worktree
worktree-remove-title = Rimuovere il worktree di questo thread?

## Bringing over what another worktree app left

worktree-app-counts = { $projects ->
    [one] 1 progetto
   *[other] { $projects } progetti
}, { $worktrees } worktree, { $sessions ->
    [one] 1 sessione di un agente
   *[other] { $sessions } sessioni degli agenti
}
worktree-app-sessions = { $count ->
    [0] nuovo thread
    [one] 1 sessione
   *[other] { $count } sessioni
}
worktree-app-note = Ogni worktree resta dov’è, sul suo branch. Trek legge soltanto le cartelle di { $app }, che continua a funzionare come prima, e non le rimuove mai.
worktree-app-moving = { $count ->
    [one] 1 thread già in Trek passa sotto il suo progetto.
   *[other] { $count } thread già in Trek passano sotto i loro progetti.
}
worktree-app-left-out = Non importati: { $list }.
worktree-app-archived = { $count ->
    [one] 1 workspace archiviato
   *[other] { $count } workspace archiviati
}
worktree-app-cloud = { $count } workspace nel cloud
worktree-app-no-repo = { $count } worktree il cui repository non c’è più
worktree-app-detached = { $count } worktree senza un branch attivo
worktree-app-other-agents = { $count ->
    [one] 1 sessione di un agente
   *[other] { $count } sessioni di agenti
} che Trek non può importare
worktree-app-title = Importare da { $app }?
worktree-app-bring = Importa
## Sharing a thread: a link, a file, another app or computer

share-title = Condividi «{ $title }»
share-note = Una copia di sola lettura di questo thread. L’originale resta { -os.kind ->
    [mac] sul tuo Mac
    [windows] sul tuo PC
   *[other] sul tuo computer
}.
share-tab-link = Link
share-tab-export = Esporta
share-tab-send = Invia a
share-tools = Includi chiamate ai tool e diff
share-thinking = Includi il ragionamento
share-hide = Nascondi percorsi e segreti
share-hide-note = La tua cartella Home compare come ~, i file fuori dal progetto solo con il nome, e chiavi e token vengono rimossi.
share-anyone = Chiunque abbia il link può vederlo
share-anyone-on = Un gist segreto su GitHub: non compare in nessun elenco, ma chi ha il link può aprirlo.
share-anyone-off = Disattivato: non viene creato alcun link.
share-link-creating = Creazione del link in corso…
share-link-updating = Aggiornamento del link in corso…
share-link-deleting = Eliminazione del link in corso…
share-link-copied = Link copiato
share-markdown = Markdown (.md)
share-markdown-note = Testo formattato per note e repository.
share-html = Pagina HTML
share-html-note = Un solo file che si apre in qualsiasi browser, chiaro o scuro.
share-json = Trascrizione (JSON)
share-json-note = Ogni elemento come lo conserva Trek, per script e tool.
share-saved = { $file } salvato
share-phone-note = Invia al telefono una notifica che apre il thread in Trek.
share-phone-off = Prima attiva le notifiche sul telefono in Impostazioni › { settings-page-mobile }.
share-machine-note = Un nuovo thread su { $name } che parte da questa conversazione.
share-machine-off = Al momento { $name } non è raggiungibile.
share-more = Altro…
share-more-note = { -os.kind ->
    [windows] Condivisione in prossimità, Outlook, Teams e le altre app nella finestra di condivisione di Windows.
   *[other] AirDrop, Messaggi, Mail, Note e il resto del menu Condividi.
}
share-windows-failed = Impossibile aprire la finestra di condivisione di Windows
## What went wrong with a thread's link

share-gh-signed-out = Non hai effettuato l’accesso alla CLI di GitHub. Esegui `gh auth login` in un terminale, poi riprova.
share-gh-no-scope = Il tuo accesso alla CLI di GitHub non può creare gist. Esegui `gh auth refresh -s gist`, poi riprova.
share-gist-gone = Quel gist non esiste più su GitHub.
share-gh-failed = Operazione non riuscita nella CLI di GitHub.
share-gh-said = La CLI di GitHub ha risposto: { $line }
share-gh-missing = La CLI di GitHub (gh) non è installata. Installala da cli.github.com, poi esegui `gh auth login`.
share-gh-not-run = Impossibile eseguire la CLI di GitHub: { $why }
share-gh-not-given = Impossibile passare il thread alla CLI di GitHub: { $why }
share-gh-not-finished = La CLI di GitHub non ha terminato: { $why }
share-gh-no-link = La CLI di GitHub non ha creato alcun link.
share-link-create = Crea link
share-link-delete = Elimina link
share-save = Salva…
