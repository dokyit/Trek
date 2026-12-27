unready-not-installed = { $name } non è installato.
old-copy-in-use = Trek ora è in esecuzione da { $folder }, quindi non l’ha toccata.
old-copy-not-trek = { $folder } non è più una cartella di Trek, quindi Trek non l’ha toccata.
agent-update-lost = Trek ha perso traccia di questo aggiornamento.
agent-updated = { $agent } aggiornato alla versione { $version }.
agent-update-failed = Impossibile aggiornare { $agent }: { $why }
## Trek's own updates: the updater's line and its buttons, in the sidebar and in Settings › Updates

updater-restart-update = Riavvia per aggiornare
updater-restart-now = Riavvia ora
updater-install-now = Installa ora
updater-later = Più tardi
updater-download = Scarica
updater-move = Sposta Trek nella propria cartella
updater-move-now = Sposta ora
updater-open-page = Apri la pagina di download
updater-every-15 = Trek cerca aggiornamenti ogni 15 minuti.
updater-checks-off = La ricerca automatica degli aggiornamenti è disattivata.
updater-checking = Ricerca di aggiornamenti in corso…
updater-current = Trek { $version } è aggiornato.
updater-current-beta = Non ci sono versioni beta o stabili più recenti.
updater-current-nightly = Non ci sono versioni nightly, beta o stabili più recenti.
updater-other-channel = È una build { $kind ->
    [nightly] nightly
   *[beta] beta
}: sul canale { $channel ->
    [stable] Stabile il prossimo aggiornamento sarà la prossima versione stabile.
   *[beta] Beta il prossimo aggiornamento sarà la prossima versione beta o stabile.
}
updater-coming = È uscito Trek { $version }. La build per { -os.kind ->
    [mac] Mac
    [windows] Windows
   *[other] Linux
} è in arrivo: controlla di nuovo tra un po’.
updater-version-available = È disponibile Trek { $version }.
updater-steadier = È { $kind ->
    [stable] una versione stabile
   *[beta] una beta
}: non c’è una { $channel ->
    [beta] beta
   *[nightly] nightly
} più recente.
updater-downloading-percent = Download di Trek { $version } in corso · { $percent }%
updater-ready-restart = Trek { $version } è pronto. Riavvia ora, oppure si installa quando esci.
updater-restarts-when-done = Trek si riavvia con la versione { $version } quando gli agenti finiscono i loro turni. «{ updater-restart-now }» li interrompe.
updater-check-failed = Impossibile cercare aggiornamenti: { $error }
updater-update-failed = Impossibile aggiornare a Trek { $version }: { $error }
## An update that waits for running work. { $work } is one of the updater-work messages; { $many } says whether it's plural

updater-work-threads = { $count ->
    [one] 1 thread
   *[other] { $count } thread
}
updater-work-phone = l’aggiornamento dell’iPhone
updater-work-both = { $threads } e { updater-work-phone }
updater-work-trek = il lavoro di Trek
updater-installs-when = Si installa quando { $many ->
    [yes] finiscono
   *[no] finisce
} { $work }
updater-version-installs-when = Trek { $version } si installa quando { $many ->
    [yes] finiscono
   *[no] finisce
} { $work }.
updater-threads-running = { $count ->
    [one] 1 thread è in corso.
   *[other] { $count } thread sono in corso.
}
updater-both-running = { $threads } e { updater-work-phone } sono in corso.
updater-phone-running = L’aggiornamento dell’iPhone è in corso.
updater-trek-running = Il lavoro di Trek è in corso.
updater-now-stops = «{ updater-install-now }» prima interrompe { $work }.
updater-now-stops-edits = «{ updater-install-now }» prima interrompe { $work }, e le modifiche non salvate in { $files ->
    [one] 1 file
   *[other] { $files } file
} vanno perse.
updater-now-edits = Con «{ updater-install-now }», le modifiche non salvate in { $files ->
    [one] 1 file
   *[other] { $files } file
} vanno perse.
updater-on-quit-whenever = Trek { $version } si installa quando esci. Riavvia quando preferisci.
updater-on-quit = Trek { $version } si installa quando esci.
updater-is-ready = Trek { $version } è pronto.
updater-once-saved = Si installa appena salvi le modifiche
updater-version-once-saved = Trek { $version } si installa appena salvi le modifiche.
updater-once-typed = Si installa appena smetti di scrivere
updater-version-once-typed = Trek { $version } si installa appena smetti di scrivere.
updater-in-a-moment = Si installa tra un attimo
updater-version-in-a-moment = Trek { $version } si installa tra un attimo.
## Why this copy of Trek can't update itself, and what to do

blocker-dev = Questa è una build di sviluppo.
blocker-dev-do = Si aggiorna quando la ricompili.
blocker-translocated = macOS esegue Trek da una copia in sola lettura.
blocker-translocated-do = Per ricevere gli aggiornamenti, sposta Trek in Applicazioni.
blocker-read-only = Trek non può scrivere nella cartella in cui si trova, quindi non può aggiornarsi.
blocker-read-only-do = Per ricevere gli aggiornamenti, spostalo in una cartella tua.
blocker-protected = Trek è in Programmi, che solo un amministratore può modificare, quindi lì non può aggiornarsi.
blocker-protected-do = Per ricevere gli aggiornamenti, sposta la cartella di Trek in una cartella tua.
blocker-shared = La cartella di Trek contiene altri file e un aggiornamento la sostituisce per intero, quindi lì Trek non può aggiornarsi.
blocker-shared-do = Per ricevere gli aggiornamenti, metti i tre file di Trek in una cartella a parte.
blocker-linked = Trek è stato avviato da un collegamento alla sua cartella, quindi non può aggiornarsi.
blocker-linked-do = Per ricevere gli aggiornamenti, avvia Trek dalla cartella vera e propria.
blocker-guarded = Trek è in { $guarded }, una cartella che la protezione ransomware di Windows (Accesso alle cartelle controllato) sorveglia, quindi lì non può aggiornarsi.
blocker-guarded-do = Per ricevere gli aggiornamenti, sposta la cartella di Trek in un posto a parte, ad esempio { $folder }.
blocker-package = Trek è stato installato da un pacchetto .deb, quindi non si aggiorna da solo.
blocker-package-do = Quando esce una nuova versione lo dice qui, e sta a te scaricarla e installarla.
blocker-package-out = È uscito Trek { $version }. Questa copia viene da un .deb: per aggiornarla scarica il nuovo .deb e installalo.
blocker-tarball = Questa copia di Trek non si aggiorna da sola.
blocker-tarball-do = Quando esce una nuova versione lo dice qui, e sta a te scaricarla. L’AppImage invece si aggiorna da sola.
blocker-tarball-out = È uscito Trek { $version }. Questa copia non si aggiorna da sola: scarica la nuova versione, oppure usa l’AppImage, che lo fa.
## Windows' own folders, as File Explorer names them

folder-documents = Documenti
folder-desktop = Desktop
folder-pictures = Immagini
folder-videos = Video
folder-music = Musica
folder-favorites = Preferiti
## Why a check, a download or an install failed: after "Couldn't …:"

update-error-server = il server degli aggiornamenti
update-error-connect = connessione a { $host } non riuscita
update-error-slow = { $host } ci ha messo troppo a rispondere
update-error-answered = { $host } ha risposto { $status }
update-error-no-release = su questo canale non è ancora uscita nessuna versione
update-error-gone = l’aggiornamento scaricato non c’è più, controlla di nuovo
update-error-cant-write = Trek non può scrivere in { $folder }, spostalo in una cartella tua
update-error-cant-write-appimage = Trek non può scrivere in { $folder }, sposta l’AppImage in una cartella tua
update-error-app-aside = non è stato possibile installare l’aggiornamento ({ $error }) né rimettere al suo posto l’app attuale ({ $back }), che ora è in { $path }
update-error-unknown-folder = Trek non sa da quale cartella è in esecuzione
update-error-cant-start = impossibile avviare { $program }
update-error-scheduler = l’Utilità di pianificazione ha rifiutato: { $error }
update-failed-last = { $version ->
    [none] La nuova versione non è stata installata
   *[other] Trek { $version } non è stato installato
}: { $why }.
update-error-still-running = dopo un minuto Trek era ancora in esecuzione, e non è cambiato nulla
update-error-guarded = la protezione ransomware di Windows (Accesso alle cartelle controllato) non ha permesso a Trek di mettere l’aggiornamento accanto a { $install }. Sposta la cartella di Trek fuori da { $guarded } e aggiorna di nuovo. Non è cambiato nulla
update-error-maybe-guarded = non è stato possibile mettere l’aggiornamento accanto a { $place }. Se la protezione ransomware di Windows (Accesso alle cartelle controllato) sorveglia quella cartella, sposta la cartella di Trek in un posto a parte e aggiorna di nuovo. Non è cambiato nulla
## Trek's move to its own folder: what it says before and after, and why it failed

move-will = Trek si sposterà in { $folder } e si avvierà da lì.
move-runs-from = Ora Trek è in esecuzione da { $folder }{ $shortcuts ->
    [0] .
    [one] , e 1 collegamento ora punta alla nuova copia.
   *[other] , e { $shortcuts } collegamenti ora puntano alla nuova copia.
}
move-old-unneeded = La copia in { $folder } non serve più{ $shortcuts ->
    [0] .
    [one] , e 1 collegamento ora punta alla nuova copia.
   *[other] , e { $shortcuts } collegamenti ora puntano alla nuova copia.
}
move-old-refused = Windows non ha permesso a Trek di rimuovere la copia in { $folder }. Eliminala quando ti è comodo.
shortcut-start-menu = «{ $name }» nel menu Start
shortcut-taskbar = «{ $name }» sulla barra delle applicazioni
shortcut-desktop = «{ $name }» sul desktop
move-error-no-programs = Trek non sa dove si trova la tua cartella dei programmi
move-error-missing = { $file } non è in { $folder }
move-error-there = Trek è già in esecuzione da { $folder }
move-error-inside = { $one } e { $other } sono una dentro l’altra
move-error-make = impossibile creare { $folder }
move-error-taken = tutte le cartelle da { $name } a { $name }-{ $last } sono già occupate
move-error-copy = impossibile copiare { $file } in { $folder }
move-error-copy-wrong = la copia di { $file } in { $folder } non è corretta
move-error-place = impossibile mettere { $file } al suo posto in { $folder }
move-error-note = impossibile lasciare una nota per la nuova copia
update-error-unknown-place = Trek non sa da dove è in esecuzione

## Trek's move to its own folder

move-copying = Copia di Trek in { $folder } in corso…
move-waiting = Trek si sposta in { $folder } quando gli agenti finiscono i loro turni. Se lo sposti ora, li interrompi.
move-failed = Trek non è riuscito a spostarsi nella propria cartella: { $error }. Non è cambiato nulla.
move-copied = Trek è stato copiato in { $folder }. Si sposta lì quando gli agenti finiscono i loro turni.
move-countdown = Trek si sposta in { $folder } tra { $seconds } secondi.
move-start-failed = Trek non è riuscito ad avviarsi da { $folder }: { $error }. È ancora in esecuzione qui e non è cambiato nulla.
old-copy-removed = La vecchia copia di Trek in { $folder } è stata rimossa.
old-copy-gone = La vecchia copia in { $folder } non c’è già più.
old-copy-refused = Windows non ha permesso a Trek di rimuoverla. Elimina { $folder } quando ti è comodo.
old-copy-unknown-here = Trek non sa da quale cartella è in esecuzione, quindi non ha toccato la vecchia copia.
move-guarded = Trek è in { $guarded }, una cartella che la protezione ransomware di Windows sorveglia, quindi lì non può aggiornarsi. Può spostarsi in { $folder } e avviarsi da lì.
## Agents and tools Trek installs

install-downloading = Download in corso: { $percent }%
install-downloading-size = Download in corso: { $size } MB
install-fetching = Recupero con npx in corso…
agent-up-to-date = { $agent } è aggiornato
agent-added = { $agent } è pronto in Trek
agent-removed = { $agent } rimosso
shortcuts-left = { $refused ->
    [yes] Windows non ha permesso a Trek di modificare
   *[no] Trek non è riuscito a modificare
} { $count ->
    [one] il collegamento { $shortcuts }, che quindi avvia
   *[other] i collegamenti { $shortcuts }, che quindi avviano
} ancora la vecchia copia.

launch-updated = Trek è stato aggiornato alla versione { $version } (dalla { $from }). Le modifiche sono in «{ updater-whats-new }», in fondo alla sidebar.
update-closed-not-set-up = Impossibile attivare l’aggiornamento a Trek chiuso: { $error }
update-closed-not-stopped = Impossibile disattivare l’aggiornamento a Trek chiuso: { $error }
update-ready = Trek { $version } è pronto. Si installa quando esci da Trek.
update-not-installed = Impossibile installare l’aggiornamento: { $error }
update-installed = L’aggiornamento è installato. Esci da Trek e riaprilo per usarlo.
restart-later = Trek si riavvia quando gli agenti hanno finito.
restart-failed = Impossibile riavviare Trek: { $error }
restart-in = { $why ->
    [update] Trek si riavvia per aggiornarsi
   *[plain] Trek si riavvia
} tra { $seconds } secondi.
restart-stops-one = { $why ->
    [update] Trek si riavvia per aggiornarsi
   *[plain] Trek si riavvia
} tra { $seconds } secondi e ferma { $task }.
restart-stops = { $why ->
    [update] Trek si riavvia per aggiornarsi
   *[plain] Trek si riavvia
} tra { $seconds } secondi e ferma { $count } attività in background.

open-file = Apri file

## Branches

branch-switching = Cambio di branch in corso…
branch-folder-busy = Un thread sta lavorando in questa cartella: cambia branch quando ha finito.
git-named-files = { $what } { $files }{ $more ->
    [0] {""}
    [one] {" "}e un altro
   *[other] {" "}e altri { $more }
}.
git-commit-first = Prima esegui un commit o uno stash.
comments-wait-secret = L’agente aspetta un segreto. Inseriscilo nella sua scheda o rifiutala, poi invia i commenti.
comments-wait-question = L’agente aspetta una risposta alla sua domanda. Prima rispondi, poi invia i commenti.
worktree-merged = { $branch } unito a { $base }
worktree-merged-settled = { $branch } unito a { $base } e thread segnato come concluso
worktree-removed-branch = Worktree e branch { $branch } rimossi
worktree-removed-only = Worktree rimosso, branch { $branch } mantenuto
worktree-remove-failed = Impossibile rimuovere il worktree: { $error }
