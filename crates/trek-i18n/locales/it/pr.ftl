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
pr-no-conflicts-all-passed = Nessun conflitto · tutti i { $count } controlli riusciti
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
pr-merge-unsure = Trek non è riuscito a chiedere a GitHub a che punto è. Riprova tra un minuto.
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
pr-something-failed = Qualcosa non è riuscito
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
worktree-already-gone = La cartella del worktree non c’è già più.
worktree-loses-changes = { $count ->
    [one] 1 modifica senza commit nel worktree andrebbe persa.
   *[other] { $count } modifiche senza commit nel worktree andrebbero perse.
}
worktree-branch-goes = Il branch { $branch } non ha nulla che manchi a { $base }, quindi viene eliminato anche quello.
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
worktree-archive-note = Il suo worktree può essere eliminato insieme al thread o restare per dopo.
worktree-archive-keep = Archivia, mantieni worktree
worktree-archive-remove = Archivia e rimuovilo
worktree-delete-note = Il thread e la sua trascrizione vengono eliminati da Trek, insieme al worktree. L’azione non può essere annullata.
worktree-removes = Rimuove { $path }. Da quel momento il thread lavora nella cartella del progetto.
worktree-remove-keep-branch = Rimuovi, mantieni branch
worktree-remove-with-branch = Rimuovi con il branch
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
