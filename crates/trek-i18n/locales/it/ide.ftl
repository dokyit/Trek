git-branch-create = Crea

ide-chat-queued = In coda

## The tools panel

tool-terminal-note = Una shell nella cartella del progetto
tool-browser-note = Anteprima dell’app o di qualsiasi pagina
tool-simulator-note = Avvia e usa un simulatore iOS
tool-android-note = Avvia e usa un emulatore o un telefono Android
tool-phone-note = Usa il tuo iPhone in tempo reale, direttamente o tramite gli agenti
tool-explorer-note = Sfoglia i file del progetto
tool-side-chat-note = Chiedi a parte, fuori dal thread
tool-git-note = Modifiche, commit e branch
tool-plugin-note = Il pannello di un plugin
tool-design = Thread della lavagna
tool-design-note = Richieste e risultati di questa lavagna
tool-team = Team
tool-team-note = Tutti quelli che lavorano a questa attività
# Gli agenti che lavorano alla stessa attività e a che punto sono.
team-none = Nessun altro ci sta lavorando.
team-stop = Interrompi tutti
team-needs-you = Richiede il tuo intervento
team-paused = In pausa
team-failed = Non riuscito
team-stopped = Interrotto
team-finished = Completato
team-folded = { $count ->
    [one] 1 completato
   *[other] { $count } completati
}
team-steps = { $done } di { $all } passaggi
team-done = { $done } di { $all } completati
team-answer = Rispondi
team-shared = { $files }, modificato anche da { $who }
team-used = { $tokens } token
team-used-here = { $used } su questo computer
# La bacheca del team, da non confondere con una lavagna di Designs.
team-board = Bacheca
team-asks = chiede
team-asks-one = chiede a { $who }
team-tells-one = a { $who }
team-over-finished = { $who } ha finito
team-over-stopped = Lavoro di { $who } interrotto
team-over-failed = Lavoro di { $who } non riuscito
tools-open = Apri un tool
tools-all-tabs = Tutte le schede
tools-to-side = Riporta a lato
tools-fill-window = Riempi la finestra
tools-hide = Nascondi pannello (⌘J)

## A link clicked in a terminal, the first time

terminal-links-title = Apri i link del terminale in…
terminal-links-note = Trek ricorda la tua scelta. Puoi cambiarla in Impostazioni › { settings-page-general } › { settings-general-terminal }.

## A worktree's branch, drawn beside its base

branch-ready = Pronto per il merge
branch-working = In corso…
branch-blocked = Non pronto per il merge in { $base }
branch-merged = Merge eseguito in { $base }

## The Git tool

git-failure-more = { $line } Fai clic per vedere la risposta di git.
git-answer = Risposta di git
git-branch-name = Nome del branch
git-branch-new = Nuovo branch
git-branch-name-first = Prima dai un nome al branch
git-branch-made = Ora sei su un nuovo branch, { $name }
git-branch-failed = Impossibile creare il branch
git-pr-leaves-out = { $count ->
    [one] Una modifica senza commit è esclusa dalla pull request.
   *[other] La pull request esclude { $count } modifiche senza commit.
}
git-push-no-remote = Ancora nessun remote. Per il push aggiungine uno con git remote add origin <url>.
git-push-no-branch = Passa a un branch per eseguire il push.
git-message = Messaggio di commit
git-diff-cut = Mostrate le prime { $shown } righe su { $total }.
git-diff-failed = Impossibile leggere il diff: { $error }
git-gone = non è più un repository git
git-pr-done = Pull request creata
git-pr-failed = Impossibile creare la pull request
git-revert-done = File ripristinato
git-revert-failed = Ripristino non riuscito
git-init-done = Repository inizializzato
git-init-failed = Inizializzazione non riuscita
git-message-first = Prima scrivi un messaggio di commit
git-message-failed = Impossibile scrivere un messaggio: { $error }
git-revert-added = Il file è stato aggiunto dal thread: ripristinandolo viene eliminato. L’azione non può essere annullata.
git-revert-deleted = Il file è stato eliminato dal thread: ripristinandolo torna la versione su { $base }. L’azione non può essere annullata.
git-revert-changed = Verranno annullate tutte le modifiche rispetto a { $base }, comprese quelle già incluse nei commit. L’operazione è irreversibile.
git-revert-title = Ripristinare { $path }?
git-revert = Ripristina
git-detached-head = HEAD scollegato
git-base-ahead = { $base } ha { $count ->
    [one] 1 commit che manca
   *[other] { $count } commit che mancano
} a questo branch
git-refresh = Aggiorna
git-viewed = Visto
git-mark-viewed = Segna come visto ({ $keys })
git-revert-tip = Ripristina la versione di base
git-all-viewed = { $count ->
    [one] L’unico file è stato visto.
   *[other] Tutti i { $count } file sono stati visti.
}
git-pick-file = Seleziona un file per vederne il diff.
git-turn-title = Modifiche di questo turno
git-turn-close = Albero di lavoro
git-turn-files = { $count ->
    [one] 1 file modificato
   *[other] { $count } file modificati
}
git-turn-none = Questo turno non ha modificato file.
# Shown while a file's diff comes from the computer the thread runs on.
git-turn-reading = Lettura da { $name } in corso…
git-turn-cut = Il resto è troppo lungo da mostrare qui. Si trova su { $name }.
git-worktree-gone = La cartella di { $branch } non c’è più. Ricreala dal suo branch, oppure sposta il thread nella cartella del progetto.
git-worktree-making = Creazione del worktree per { $branch } in corso…
git-uncommitted = { $count } senza commit
git-message-write = Genera il messaggio di commit dalle modifiche
git-commit-all = Commit di tutto
git-pr-create = Crea pull request
git-merge-into = Merge in { $base }
git-merging = Merge in { $base } in corso…
git-pr-creating = Creazione della pull request in corso…
git-generating = Scrittura del messaggio in corso…
git-reverting = Ripristino in corso…
git-worktree-remove = Rimuovi worktree…
git-no-changes = Nessuna modifica
git-no-changes-base = Ancora nessuna modifica rispetto al branch di base.
git-elsewhere = I file di questo thread sono su { $name }. Per vedere cosa ha modificato un turno, premi Rivedi sotto la sua risposta.
git-no-project = Apri un progetto per vederne le modifiche.
git-no-repository = Questa cartella non è un repository Git.
git-init = Inizializza repository
git-clean = Nessuna modifica. L’albero di lavoro è pulito.

## What stands in the way of a git action

git-missing = A Trek serve Git. { -os.kind ->
    [windows] Installa Git per Windows (https://git-scm.com/download/win) o esegui `winget install Git.Git`, poi riavvia Trek.
    [mac] Installa gli strumenti da riga di comando di Xcode (`xcode-select --install`) o esegui `brew install git`, poi riavvia Trek.
   *[other] Installalo con il tuo gestore di pacchetti, poi riavvia Trek.
}
git-hook-refused = Un hook ha bloccato l’azione.
git-gh-signed-out = Non hai effettuato l’accesso alla CLI di GitHub. Esegui gh auth login in un terminale, poi riprova.
git-login-refused = Il remote ha rifiutato il tuo accesso. Accedi con un credential helper o una chiave SSH, poi riprova.
git-no-remote = Questo progetto non ha un remote per il push. Aggiungine uno con git remote add origin <url>.
git-no-origin = Questo repository non ha un remote origin per il push.
git-remote-ahead = Il branch remoto contiene nuovi commit. Esegui il pull prima di ripetere il push.
git-diverged = Il branch locale e quello remoto sono divergenti. Per il pull serve un merge. Chiedi all’agente di eseguirlo o usa il terminale.
git-not-tracking = Questo branch non segue ancora un branch remoto. Prima esegui il push.
git-conflicts-first = Ci sono conflitti di merge. Prima risolvili.
git-no-identity = Identità Git mancante. Configura user.name e user.email, poi ripeti il commit.
git-detached = La cartella non è su un branch (HEAD scollegato). Prima passa a un branch.
git-locked = In questa cartella è in corso un altro comando git. Riprova tra un momento.
git-nothing-to-commit = Nessuna modifica da includere nel commit.
git-message-needed = Prima scrivi un messaggio di commit.
git-base-gone = Il branch di base { $base } non c’è più, quindi non c’è nulla con cui confrontare.
git-pr-needs-gh = Per le pull request serve la CLI di GitHub (cli.github.com). Installala, poi riprova.
git-pr-needs-origin = Per le pull request serve un remote GitHub di nome origin.
git-merge-elsewhere = La cartella del progetto è su { $current }, non su { $base }. Per eseguire il merge qui, passa a { $base }.
git-merge-no-branch = La cartella del progetto non è su un branch. Per eseguire il merge qui, passa a { $base }.
git-merge-base-dirty = La cartella del progetto ha modifiche senza commit su { $base }. Prima esegui un commit o uno stash.
git-merge-uncommitted = { $count ->
    [one] 1 file è ancora senza commit. Prima esegui il commit o ripristinalo.
   *[other] { $count } file sono ancora senza commit. Prima esegui il commit o ripristinali.
}
git-merge-nothing = { $base } contiene già tutti i commit di questo branch.
git-merge-conflicts = Il merge ha conflitti con { $base } in { $files }. Non è cambiato nulla: esegui il merge a mano o chiedi all’agente un rebase su { $base }.

## A file whose diff can't be shown

git-file-binary = File binario
git-file-too-large = Troppo grande da mostrare
git-file-unreadable = File illeggibile

## The file tree

explorer-folder-gone = Questa cartella non c’è più.
explorer-folder-refused = Trek non ha il permesso di leggere questa cartella.
explorer-folder-unreadable = Impossibile leggere questa cartella: { $error }
explorer-name-needed = Serve un nome.
explorer-name-invalid = «{ $name }» non è un nome valido qui.
explorer-name-taken = Qui esiste già un file o una cartella «{ $name }». Scegli un altro nome.
explorer-no-project = Apri un progetto per sfogliarne i file.
explorer-no-folder = Apri una cartella o un file per iniziare.
explorer-cut = Mostrati i primi { $count } elementi. Chiudi una cartella per vedere gli altri.
explorer-empty = Questa cartella è vuota.
explorer-empty-inside = Vuota
explorer-file-name = Nome del file
explorer-folder-name = Nome della cartella
explorer-new-name = Nuovo nome
explorer-not-made = Impossibile creare «{ $name }»: { $error }
explorer-not-renamed = Impossibile rinominare in «{ $name }»: { $error }
explorer-trash-title = Spostare «{ $name }» nel Cestino?
explorer-trash-note = { $what ->
    [folder] La cartella può essere recuperata
   *[file] Il file può essere recuperato
} dal Cestino.
explorer-trash = Sposta nel Cestino
explorer-trash-failed = Impossibile spostare «{ $name }» nel Cestino: { $error }
ide-add-to-chat = Aggiungi alla chat
explorer-new-file = Nuovo file…
explorer-new-folder = Nuova cartella…
explorer-rename = Rinomina…
explorer-copy-path = Copia percorso
explorer-copy-relative = Copia percorso relativo
explorer-elsewhere = I file di questo thread sono su { $name }. Qui non è ancora possibile sfogliarli.
explorer-collapse = Comprimi cartelle

## Searching the folder's files

ide-search-invalid = Trek non riesce a leggere questa espressione regolare.
ide-search-too-big = Questa espressione regolare è troppo grande per la ricerca.
ide-search-folder = Cerca nella cartella
ide-search-cut = Mostrati i primi { $count } risultati. Restringi la ricerca per vedere gli altri.
ide-search-left-out = { $count ->
    [one] 1 file escluso: troppo grande o non di testo.
   *[other] { $count } file esclusi: troppo grandi o non di testo.
}
ide-search-hint = Scrivi per cercare in tutti i file della cartella.
ide-search-none = Nessun risultato.
ide-search-case = Maiuscole/minuscole
ide-search-word = Parola intera
ide-search-regex = Usa espressione regolare

## The terminal

terminal-ended = terminato con codice di uscita { $code }
terminal-exited = La shell è terminata.
terminal-stopped = Questo terminale si è interrotto per un errore di Trek.
# After either of the two above.
terminal-relaunch = Premi Invio per avviarne un’altra.
terminal-not-started = Impossibile avviare una shell: { $error }
terminal-more-below = { $count ->
    [one] 1 altra riga sotto
   *[other] Altre { $count } righe sotto
}
terminal-signed-in = { $title } · Accesso effettuato
terminal-new = Nuovo terminale
terminal-kill = Termina terminale
terminal-hide = Nascondi terminale ({ $keys })
terminal-close = Chiudi questo terminale
terminal-none = Nessun terminale. + ne avvia uno in questa cartella.

## A thread's tab

tab-awaiting-approval = In attesa di approvazione
tab-sub-agent-asking = Un subagente ha una richiesta
tab-close-tip = Chiudi scheda (⌘W)
tab-close-others = Chiudi le altre schede
tab-new-here = Nuovo thread in questo progetto

## The editor's side bar

ide-view-explorer = Esplora file (⌘⇧E)
ide-view-search = Cerca (⌘⇧F)
ide-view-scm = Controllo del codice sorgente (⌃⇧G)
ide-scm = Controllo del codice sorgente
ide-explorer-of = Esplora file · { $folder }
ide-open-folder = Apri cartella

## The editor's tabs

ide-tab-agent-tip = Modificato da un agente: mantieni o annulla le modifiche nella sidebar AI
ide-tab-close-others = Chiudi le altre
ide-tab-close-right = Chiudi a destra
ide-tab-close-saved = Chiudi salvate
ide-tab-keep = Mantieni aperta
ide-open-default = Apri nell’app predefinita

## The editor with nothing open: shortcuts and recent folders

ide-hint-file = Vai al file
ide-new-chat = Nuova chat
ide-hint-change = Mantieni / annulla
ide-hint-terminal = Mostra terminale
ide-hint-ai-bar = Sidebar AI
ide-recent-folders = Cartelle recenti
ide-recent-files = File recenti
ide-welcome-note = Una cartella, un file e gli agenti già connessi.
ide-open-file = Apri file

## The editor's bottom panel

ide-problems = Problemi
ide-output = Output
ide-tasks = Attività degli agenti
ide-terminal-to-chat = Aggiungi alla chat l’output più recente
ide-problems-none = Nessun problema nei file aperti.
ide-fix-with-agent = Correggi con l’agente
ide-language-servers = Language server
ide-no-servers = Nessun language server in esecuzione. Si avviano quando apri i file.
ide-no-stderr = L’agente di questa chat non ha scritto nulla su stderr nella sessione corrente.
ide-no-tasks = Nessun agente ha attività in background.

## The editor's status bar

ide-detached = scollegato
ide-caret = Riga { $line }, col. { $col }
ide-indent-tabs = Dimensione tabulazione: 4
ide-indent-spaces = Spazi: 4
ide-server-install = Installa { $program } per attivare il completamento del codice e la diagnostica per { $language ->
    [these] questi file
   *[other] i file { $language }
}.
ide-server-missing = { $program } non trovato

## Changes in the editor: a chat's to review, and git's

ide-git-failed = git { $command } non riuscito
ide-diff-no-newline = Nessun a capo alla fine del file
ide-diff-more-files = { $count ->
    [one] 1 altro file non mostrato
   *[other] Altri { $count } file non mostrati
}
ide-diff-no-lines = Nessuna modifica alle righe
ide-diff-gone = { $path } non è più un repository git
ide-review = Revisione
ide-review-of = Revisione · { $title }
ide-diff-index = { $name } (Indice)
ide-diff-working-tree = { $name } (Albero di lavoro)
ide-undo-unsaved = Prima salva o scarta le tue modifiche a { $file }: l’annullamento agisce sul file salvato.
ide-patch-title = { $title } · Patch
ide-diff-inline = In linea
ide-diff-side-by-side = Affiancato
ide-diff-as-patch = Apri come patch
ide-undo-all = Annulla tutto
ide-keep-all = Mantieni tutto
ide-mark-viewed = Segna come visto
ide-undo-file = Annulla le modifiche al file
ide-keep-file = Mantieni le modifiche al file
ide-unstage = Togli dallo stage
ide-stage = Aggiungi allo stage
ide-keep = Mantieni
ide-diff-fold = { $count ->
    [one] 1 riga invariata
   *[other] { $count } righe invariate
}
ide-diff-failed = Impossibile leggere le modifiche: { $error }
ide-review-done = Nulla da rivedere: ogni modifica è stata mantenuta o annullata.
ide-diff-none = Nessuna modifica.

## Source control in the editor

scm-message = Messaggio (⌘↩ per il commit)
scm-failed = { $action ->
    [stage] Aggiunta allo stage non riuscita.
    [unstage] Rimozione dallo stage non riuscita.
    [discard] Impossibile scartare le modifiche.
    [commit] Commit non riuscito.
    [push] Push non riuscito.
   *[init] Inizializzazione non riuscita.
}
scm-trash-title = Spostare { $file } nel Cestino?
scm-discard-title = Scartare le tue modifiche a { $file }?
scm-discard-files-title = Scartare le modifiche a { $count } file?
scm-discard-note = Verrà ripristinata la versione dei file presente nell’indice. L’operazione è irreversibile.
scm-discard-new-note = Git non tiene ancora traccia di questi file. Verranno spostati nel Cestino.
scm-discard-mixed-note = I file modificati verranno ripristinati alla versione presente nell’indice. L’operazione è irreversibile. I nuovi file verranno spostati nel Cestino.
scm-discard = Scarta
scm-discard-changes = Scarta modifiche
scm-unstage-changes = Togli modifiche dallo stage
scm-stage-changes = Aggiungi modifiche allo stage
scm-open-changes = Apri modifiche
scm-staged = Modifiche nello stage
scm-discard-all = Scarta tutte le modifiche
scm-stage-all = Aggiungi tutte le modifiche allo stage
scm-unstage-all = Togli tutte le modifiche dallo stage
scm-no-folder = Apri una cartella per vederne le modifiche.
scm-init = Inizializza repository
scm-commit-all = Commit di tutto

## A file that isn't text, in the editor

ide-kind-audio = Audio { $type }
ide-kind-binary = Binario
ide-preview-pdf-too-big = Un PDF così grande si apre solo nella sua app.
ide-preview-no-webview2 = PDF, video e audio si vedono in Microsoft Edge WebView2, che non si è avviato su questo PC.
ide-preview-no-web-view = PDF, video e audio si vedono nel componente web del sistema, che non è disponibile.
ide-preview-binary-file = file binario
ide-kind-image = Immagine { $type }
ide-kind-video = Video { $type }
ide-kind-file = File { $type }
ide-preview-file = file { $type }
ide-preview-cannot-show = Trek non può mostrare { $name } ({ $what }, { $size }).
ide-preview-cannot-show-unsized = Trek non può mostrare { $name } ({ $what }).
ide-preview-open-in = Apri in { $app }
ide-preview-unreadable = Impossibile leggere { $name }: { $error }
ide-preview-cloud-app-stopped = Questo file è conservato online da { $app }, che non è in esecuzione. Avvia { $app }, oppure fai clic con il tasto destro sul file in Esplora file e scegli «Mantieni sempre su questo dispositivo».
ide-preview-cloud-stopped = Questo file è conservato online da un’app di archiviazione cloud che non è in esecuzione. Avviala, oppure fai clic con il tasto destro sul file in Esplora file e scegli «Mantieni sempre su questo dispositivo».
ide-preview-fetching = Download di { $name } da { $app } in corso…
ide-preview-fetching-cloud = Download di { $name } dal cloud in corso…
ide-preview-fetching-slow = { $app } sta ancora scaricando { $name }. Si aprirà qui quando sarà su questo dispositivo.
ide-preview-fetching-cloud-slow = Download di { $name } dal cloud ancora in corso. Il file si aprirà qui al termine.

## A file open for editing

editor-read-only = Questo file è di sola lettura, quindi non c’è nulla da formattare
editor-no-formatter = Nessun formattatore per { $kind } su questo computer
editor-formatter-missing = Per formattare i file { $kind } serve { $program }, che non è su questo computer
editor-changed-while-formatting = Il file è cambiato durante la formattazione, quindi non è stato sostituito nulla
editor-already-formatted = Già formattato
editor-changed-on-disk = { $name } è cambiato su disco da quando l’hai aperto (un altro branch, un ripristino o un agente). Salva di nuovo per sovrascriverlo con la tua versione.
editor-removed-from-disk = { $name } è stato rimosso dal disco da quando l’hai aperto (un altro branch, un ripristino o un agente). Salva di nuovo per riscriverlo con la tua versione.
editor-not-saved = Impossibile salvare { $path }: { $error }
editor-too-big = Troppo grande da modificare: aprilo nel tuo editor.
editor-not-text = Non è testo: aprilo in un’altra app.
editor-not-a-file = Non è un file (è un dispositivo, una pipe o una cartella): Trek modifica solo file.
editor-unreadable = Impossibile leggerlo: { $error }
editor-undo-unsaved = Prima salva o scarta le tue modifiche a questo file: l’annullamento agisce sul file salvato.
editor-inline-placeholder = Modifica { $count ->
    [one] la riga { $first }
   *[other] le righe { $first }–{ $last }
}: di’ cosa cambiare…
editor-hunk-removed =
    Righe tolte:
    { $lines }
editor-file-position = File { $position } di { $count }
editor-inline-lines = { $count ->
    [one] Modifica riga { $first }
   *[other] Modifica righe { $first }–{ $last }
}
editor-inline-chat = · in { $chat }
editor-inline-note = Potrai mantenere o annullare la modifica
editor-save-tip = Salva (⌘S)
editor-open-default = Apri nell’app predefinita

## What a formatter answered

format-cannot-run = Impossibile eseguire { $program }: { $why }
format-not-run = Impossibile avviare { $program }: { $error }
format-too-long = { $program } ha impiegato troppo tempo, quindi il file è rimasto com’era
format-refused = { $program } non è riuscito a formattarlo: { $line }
format-refused-code = { $program } non è riuscito a formattarlo (si è fermato con il codice { $code })
format-refused-silent = { $program } non è riuscito a formattarlo
format-not-text = L’output di { $program } non è testo, quindi il file è rimasto com’era
format-nothing = { $program } non ha restituito nulla, quindi il file è rimasto com’era

## A language with no server to check its files

ide-files-unchecked = I file { $languages } non vengono controllati: installa { $programs } per vederne i problemi.
ide-preview-not-a-file = non è un file
## A chat in the editor: its cards

ide-question-hint = Oppure scrivi una risposta qui sotto.
ide-undo-file-tip = Riporta questo file com’era
## A chat in the editor: its changes over the input

ide-undo-all-tip = Annulla tutto (⌘⇧⌫, due volte)
ide-undo-all-confirm = Annullare tutto? Ripeti per confermare
## A chat in the editor: its input

ide-chat-placeholder = Chiedi, pianifica o crea… @ per il contesto, / per i comandi
ide-chat-placeholder-narrow = Chiedi, pianifica o crea…
ide-chat-file-in-front =
    { $path }
    Il file attivo verrà inviato insieme al messaggio
ide-chat-restate-tip = Prima di iniziare, l’agente ripete a parole sue ciò che hai chiesto (/restate)
ide-chat-consult = Consulta { $models }
ide-chat-consult-tip = Questi modelli vengono consultati con il prossimo messaggio (/consult)
ide-chat-mode-tip = Modalità (⇧Tab)
ide-chat-stop-tip = Interrompi (⌘.)
## A chat in the editor: its tabs and menus

ide-chat-name = Nome della chat
ide-chat-open-in-agents = Apri in Agenti
ide-chat-new-tip = Nuova chat (⌘N)
ide-chats-all = Tutte le chat
ide-chats-open = Chat aperte
ide-side-chats-project = Chat laterali di questo progetto
ide-chats-folder = Chat di questa cartella
ide-side-chats-none = Ancora nessuna chat laterale qui
ide-chats-none = Ancora nessuna chat in questa cartella
ide-chats-older = Meno recenti
ide-chat-rename = Rinomina chat…
ide-chat-fork = Crea una diramazione della chat
ide-chat-copy-transcript = Copia trascrizione
ide-chat-agent-settings = Impostazioni degli agenti…
ide-side-chat-in = Chat laterale in { $folder }
ide-chat-new-in = Nuova chat in { $folder }
ide-side-chat-note = Fai una domanda in una sessione separata. Il thread principale prosegue senza interruzioni.
ide-chat-note = Chiedi di questo codice, o fallo modificare all’agente.
## A chat in the editor: its transcript

ide-chat-handed-off = Passato a { $name }
ide-confirm-rewind-title = Ripristinare la chat a prima di questo messaggio?
ide-confirm-rewind-note = Questo messaggio e i successivi verranno rimossi dalla chat e dalla memoria di { $agent }. Ritroverai il tuo messaggio nella casella di testo.
ide-confirm-undo-note = Questo turno e i successivi verranno rimossi dalla chat e dalla memoria di { $agent }. Ritroverai il tuo messaggio nella casella di testo.
ide-confirm-retry-note = Questo turno e i successivi verranno rimossi dalla chat. { $agent } riceverà di nuovo il tuo messaggio.
ide-confirm-files-same = I file sono com’erano allora.
ide-chat-earlier = Mostra { $earlier ->
    [one] 1 precedente
   *[other] { $earlier } precedenti
}
ide-chat-you-aside = Tu (a parte)
ide-chat-edited = Modifica di
ide-chat-ran = Eseguito
ide-chat-open-terminal = Apri nel terminale
ide-chat-sub-agent-open = Apri il suo thread in una finestra
ide-chat-undo-running = Interrompi il turno in corso prima di annullarlo
ide-chat-thought-for = Ragionamento di { $seconds } s
ide-chat-references = { $count ->
    [one] Usato 1 riferimento
   *[other] Usati { $count } riferimenti
}
# What looking around did, on one line: the names of the files read follow this one.
ide-explore-read = lettura di
ide-explore-files = lettura di { $count } file
ide-explore-searched = ricerca di «{ $query }»
ide-explore-web = { $count ->
    [one] ricerca sul web
   *[other] { $count } ricerche sul web
}
ide-explore-fetched = apertura di { $page }
ide-chat-add-context = Aggiungi contesto (@)
