server-continue = Continua
tool-agent = Agente
hub-pull-blocked = Un thread sta lavorando in questa cartella: esegui il pull quando ha finito.
hub-git-done = { $command } completato
hub-git-failed = { $command } non riuscito
hub-publish = Pubblica branch
hub-changes = Modifiche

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
hub-handed-over = Passaggio di agente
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
hub-usage-resets = { $left }% rimanente · si azzera { $when }
hub-agents = Subagenti · { $count }
hub-agents-running = { $count } in esecuzione
hub-agents-waiting = { $count } in attesa
hub-agents-done = { $count ->
    [one] 1 completato
   *[other] { $count } completati
}
hub-agents-stopped = { $count ->
    [one] 1 fermato
   *[other] { $count } fermati
}
hub-this-thread = Questo thread
hub-sources = Fonti
hub-source-fetched = Consultata
hub-sources-fewer = Mostra meno
hub-sources-all = Mostra tutte ({ $count })
hub-lineage = Thread collegati
hub-source-gone = { $path } non c’è più
