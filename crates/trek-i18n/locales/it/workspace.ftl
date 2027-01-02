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
    [stable] Stabile riceverai la prossima versione stabile.
   *[beta] Beta riceverai la prossima versione beta o stabile.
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

## The update card: its heading, the words under it and its buttons. { $work } and { $many } as above

updater-card-close = Chiudi
updater-card-found = Una nuova versione di Trek
updater-card-have = Hai la { $version }.
updater-card-skip = Salta questa versione
updater-card-downloading = Download in corso · { $percent }%
updater-card-downloading-note = Puoi chiudere: il download continua.
updater-card-checking = Verifica del download
updater-card-checking-note = Trek controlla che sia firmato, poi lo estrae.
updater-card-ready = Pronto da installare
updater-card-ready-note = Trek si chiude e torna in pochi secondi. Se aspetti, si installa quando esci.
updater-card-on-quit-whenever = Si installa quando esci. Riavvia quando preferisci.
updater-card-on-quit = Si installa quando esci.
updater-card-never-mid-turn = Trek non si riavvia mai a metà di un turno, quindi aspetta.
updater-card-waits = Trek aspetta che sia finito.
updater-card-install-when = Installa quando { $many ->
    [yes] finiscono
   *[no] finisce
} { $work }
updater-card-stop = Interrompi { $work } e installa
updater-card-unsaved = { $files ->
    [one] 1 file ha modifiche non salvate.
   *[other] { $files } file hanno modifiche non salvate.
}
updater-card-can-wait = Trek può aspettare che { $files ->
    [one] lo salvi
   *[other] li salvi
}.
updater-card-install-saved = Installa appena { $files ->
    [one] è salvato
   *[other] sono salvati
}
updater-card-lose = Installa ora e perdi { $files ->
    [one] le sue modifiche
   *[other] le loro modifiche
}
updater-card-edits-too = Procedendo ora si perdono anche le modifiche non salvate in { $files ->
    [one] 1 file
   *[other] { $files } file
}.
updater-card-carry-on = Continua a lavorare. Prima Trek conta dieci secondi, e puoi ancora fermarlo.
updater-card-not-yet = Non installare ancora
updater-card-check-failed = Impossibile cercare aggiornamenti
updater-card-download-failed = L’aggiornamento non è stato scaricato
updater-card-install-failed = L’aggiornamento non è stato installato
updater-card-restart-failed = Trek non si è riavviato
updater-card-blocked = Trek non può aggiornarsi da qui
updater-card-up-to-date = Niente di nuovo da installare
updater-card-idle = Aggiornamenti
updater-card-installed-today = Installato oggi. Avevi la { $from }.
updater-card-had = Avevi la { $from }.
updater-card-everything = Vedi tutte le modifiche
updater-card-details = Dettagli
updater-card-back = Indietro

## Why this copy of Trek can't update itself, and what to do

blocker-dev = Questa è una build di sviluppo.
blocker-dev-do = Si aggiorna quando la ricompili.
blocker-translocated = macOS esegue Trek da una copia in sola lettura.
blocker-translocated-do = Per ricevere gli aggiornamenti, sposta Trek in Applicazioni.
blocker-read-only = Trek non può scrivere nella cartella in cui si trova, quindi non può aggiornarsi.
blocker-read-only-do = Per ricevere gli aggiornamenti, sposta Trek in una cartella in cui puoi scrivere.
blocker-protected = Trek non può aggiornarsi nella cartella Programmi perché servono i permessi di amministratore.
blocker-protected-do = Per ricevere gli aggiornamenti, sposta la cartella di Trek in una posizione in cui puoi scrivere.
blocker-shared = La cartella di Trek contiene altri file e un aggiornamento la sostituisce per intero, quindi lì Trek non può aggiornarsi.
blocker-shared-do = Per ricevere gli aggiornamenti, metti i tre file di Trek in una cartella a parte.
blocker-linked = Trek è stato avviato da un collegamento alla sua cartella, quindi non può aggiornarsi.
blocker-linked-do = Per ricevere gli aggiornamenti, avvia Trek dalla cartella vera e propria.
blocker-guarded = Trek è in { $guarded }, una cartella che la protezione ransomware di Windows (Accesso alle cartelle controllato) sorveglia, quindi lì non può aggiornarsi.
blocker-guarded-do = Per ricevere gli aggiornamenti, sposta la cartella di Trek in un posto a parte, ad esempio { $folder }.
blocker-package = Trek è stato installato da un pacchetto .deb, quindi non si aggiorna da solo.
blocker-package-do = Qui vedrai un avviso quando sarà disponibile una nuova versione da scaricare e installare.
blocker-package-out = È uscito Trek { $version }. Questa copia viene da un .deb: per aggiornarla scarica il nuovo .deb e installalo.
blocker-tarball = Questa copia di Trek non si aggiorna da sola.
blocker-tarball-do = Qui vedrai un avviso quando sarà disponibile una nuova versione da scaricare. L’AppImage si aggiorna automaticamente.
blocker-tarball-out = È disponibile Trek { $version }. Scarica la nuova versione o passa all’AppImage per gli aggiornamenti automatici.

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
update-error-cant-write = Trek non può scrivere in { $folder }, spostalo in una cartella in cui puoi scrivere
update-error-cant-write-appimage = Trek non può scrivere in { $folder }, sposta l’AppImage in una cartella in cui puoi scrivere
update-error-app-aside = non è stato possibile installare l’aggiornamento ({ $error }) né rimettere al suo posto l’app attuale ({ $back }), che ora è in { $path }
update-error-unknown-folder = Trek non riesce a individuare la cartella di avvio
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
update-error-unknown-place = Trek non riesce a individuare il percorso di avvio

## Trek's move to its own folder

move-copying = Copia di Trek in { $folder } in corso…
move-waiting = Trek si sposta in { $folder } quando gli agenti finiscono i loro turni. Se lo sposti ora, li interrompi.
move-failed = Trek non è riuscito a spostarsi nella propria cartella: { $error }. Non è cambiato nulla.
move-copied = Trek è stato copiato in { $folder }. Si sposta lì quando gli agenti finiscono i loro turni.
move-countdown = Trek si sposta in { $folder } tra { $seconds } secondi.
move-start-failed = Trek non è riuscito ad avviarsi da { $folder }: { $error }. È ancora in esecuzione qui e non è cambiato nulla.
old-copy-removed = La vecchia copia di Trek in { $folder } è stata rimossa.
old-copy-gone = La vecchia copia in { $folder } è già stata rimossa.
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
} tra { $seconds } secondi e interrompe { $task }.
restart-stops = { $why ->
    [update] Trek si riavvia per aggiornarsi
   *[plain] Trek si riavvia
} tra { $seconds } secondi e interrompe { $count } attività in background.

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
worktree-merged = Merge di { $branch } in { $base } eseguito
worktree-merged-settled = Merge di { $branch } in { $base } eseguito e thread segnato come concluso
worktree-removed-branch = Worktree e branch { $branch } rimossi
worktree-removed-only = Worktree rimosso, branch { $branch } mantenuto
worktree-remove-failed = Impossibile rimuovere il worktree: { $error }

## The card for a change in App Store Connect: what it does, and why it's asked

asc-card = App Store Connect: { $what }
asc-tool = Tool: { $tool }
asc-submit = Inviare ad App Review
asc-submit-why = Apple lo esamina e, una volta approvato, può andare online.
asc-release = Pubblicare sull’App Store
asc-release-why = I clienti ricevono questa versione.
asc-phased = Modificare il rilascio graduale
asc-phased-why = Cambia chi riceve l’aggiornamento e quando.
asc-prices = Modificare prezzi o offerte
asc-prices-why = I clienti pagano il nuovo prezzo o possono usare l’offerta.
asc-availability = Modificare dove è in vendita
asc-availability-why = Può essere ritirata dalla vendita in alcuni paesi o in tutti.
asc-family = Attivare «In famiglia»
asc-family-why = Una volta attivata, Apple non permette di disattivare «In famiglia».
asc-delete = Eliminare in App Store Connect
asc-delete-why = Non si può annullare.
asc-expire = Far scadere una build
asc-expire-why = I tester perdono la build, che non si può recuperare.
asc-cancel = Annullare in App Store Connect
asc-cancel-why = Viene ritirata e torna in fondo alla coda.
asc-reply = Rispondere pubblicamente a una recensione
asc-reply-why = Chiunque legga la recensione vede la risposta.
asc-mail = Inviare email da App Store Connect
asc-mail-why = Apple invia un’email a queste persone e non si può annullare.
asc-team = Modificare gli accessi del tuo team
asc-team-why = Cambia chi può fare cosa nell’account del tuo team.
asc-test = Modificare un test della pagina prodotto
asc-test-why = I clienti possono vedere il test della pagina prodotto.
asc-assets = Applicare una modifica agli elementi dello store
asc-assets-why = Può caricare, posizionare, archiviare o eliminare elementi dello store.
asc-distribute = Distribuire una build ai tester
asc-distribute-why = I tester ricevono la build e TestFlight li avvisa.
asc-link = Aprire un link pubblico di TestFlight
asc-link-why = Chiunque abbia il link può partecipare e installare la build.
asc-other = Modificare App Store Connect
asc-other-why = Modifica App Store Connect in un modo difficile da annullare.

## Connections: adding and changing a server. The ones without a capital end a sentence

mcp-sign-in-not-moved = impossibile spostare il suo accesso
mcp-name-taken = c’è già un server di nome { $server }
mcp-removed-meanwhile = nel frattempo è stato rimosso
mcp-gone-meanwhile = { $server } nel frattempo è stato rimosso
mcp-still-saving = il salvataggio di { $server } è ancora in corso, quindi riprova
mcp-tokens-not-saved = impossibile salvare i suoi token { -credential-store(case: "in") } ({ $error })

## Connections: signing in, and what a check found

mcp-client-first = Prima aggiungi il tuo client OAuth di { $vendor }: { settings-page-connections } › Sfoglia › { $server }.
mcp-account-client-first = Prima aggiungi il tuo client di { $vendor }.
mcp-enter-code = Inserisci { $code } per accedere
mcp-sign-in-not-kept = Accesso riuscito, ma non è stato possibile salvare le credenziali.
mcp-sign-in-not-kept-in = Accesso riuscito, ma non è stato possibile salvare le credenziali { -credential-store(case: "in") }. { $error }
mcp-sign-in-locked = Il suo accesso è bloccato: lo ha salvato una copia precedente di Trek. Consenti l’accesso qui sopra o accedi di nuovo.
mcp-saved-locked = Dati salvati bloccati ({ $names }): li ha salvati una copia precedente di Trek. Consenti l’accesso qui sopra, oppure modifica il server e incollali di nuovo.
mcp-no-address = Non ha un indirizzo.
mcp-pick-app = Scegli almeno un’app.
mcp-asked-no-sign-in = Non ha chiesto di accedere.
mcp-none-ticked = Non hai selezionato nessuna app nella pagina di { $family }, quindi non c’è nulla da connettere. Riprova e seleziona quelle che vuoi.
mcp-other-account = Nel browser hai scelto { $picked } invece di { $account }. Riprova con { $account } o usa «{ mcp-add-account }» per { $picked }.
mcp-page-closed = La sua pagina è stata chiusa prima che accedessi.
## Why Trek can't read some of a command line: a secret's card, and Settings › Permissions' tester

shell-unread-bracket = Manca una parentesi di chiusura.
shell-unread-quote = Mancano le virgolette di chiusura.
shell-unread-backtick = Manca il backtick di chiusura.
shell-unread-backslash = Il comando termina con una barra rovesciata.
shell-unread-heredoc = Manca il delimitatore finale di un here-document.
shell-unread-heredoc-inside = Un here-document in una sostituzione o in un’espressione aritmetica non finisce al suo interno.
shell-unread-heredoc-past = Il testo di un here-document prosegue oltre le parentesi che lo contengono.
shell-unread-heredoc-shift = Apre un here-document in un’espressione aritmetica, che bash e zsh possono leggere come uno scorrimento di bit.
shell-unread-heredocs = Troppi here-document aperti contemporaneamente per l’analisi di Trek.
shell-unread-length = È troppo lungo perché Trek possa leggerlo tutto.
shell-unread-depth = Troppi livelli di comandi annidati per l’analisi di Trek.
shell-unread-readings = bash e zsh interpretano il comando in troppi modi diversi perché Trek possa analizzarlo.
shell-unread-arithmetic = Troppe espressioni aritmetiche per l’analisi di Trek.
shell-unread-preprocessors = Troppi preprocessori per l’analisi di Trek.
shell-unread-redirect = Un reindirizzamento non ha una destinazione.
shell-unread-glob = Esegue codice in un qualificatore glob di zsh.
shell-unread-hash = Ha un `#` in un test, che zsh legge come pattern e bash come commento.
shell-unread-quote-inside = Contiene virgolette in un `$[…]`, di cui Trek non riesce a trovare la fine.
shell-unread-brace = bash e zsh farebbero finire uno dei suoi `${ "{" }…{ "}" }` in punti diversi.
shell-unread-pattern = Può espandere un pattern contenuto in una variabile, e zsh ne esegue il codice.
shell-unread-value = Valuta un valore che contiene un `$` o un backtick tra virgolette, di cui Trek non può conoscere il codice.
shell-unread-at-run = Il codice da eseguire è noto solo al momento dell’esecuzione.
shell-unread-encoded = Il suo comando è codificato.
shell-unread-source = Legge i comandi da una fonte che Trek non può controllare.
shell-unread-renamed = Fa sì che un nome esegua un altro programma, e Trek non può seguirlo.
shell-unread-history = Esegue un comando dalla cronologia della shell, che Trek non può vedere.

## Taking back and forking while a turn runs

stop-turn-first = Prima interrompi il turno in corso.
fork-turn-running = Aspetta la fine del turno, oppure crea una diramazione da un messaggio precedente.

## Why a sub-agent can't be stopped or written to

sub-agent-no-thread = Il thread non esiste.
sub-agent-finished = Ha già finito.
sub-agent-write-in-thread = Scrivi invece nel suo thread.
sub-agent-old-trek = Per inviare messaggi ai subagenti da qui, aggiorna Trek su { $machine }.
## The checks of a thread's pull request

ci-stopped-sending = { $checks }. Trek ha smesso di inviarli dopo { $tries } tentativi.
ci-none-failing = Nessuno dei controlli indicati segnala più errori.
ci-not-watching = Trek non segue i controlli della tua pull request. { $why }

## Keeping and undoing what a chat changed

review-keep-failed = Impossibile mantenere le modifiche: { $error }
review-turn-running = Interrompi il turno in corso per annullarne le modifiche.
review-undo-all-again = { $count ->
    [one] Fai clic di nuovo per annullare le modifiche di questa chat a 1 file.
   *[other] Fai clic di nuovo per annullare le modifiche di questa chat a tutti i { $count } file.
}
review-undid = { $count ->
    [1] Modifiche a { $first } annullate
    [2] Modifiche a { $first } e { $second } annullate
   *[other] Modifiche a { $count } file annullate
}
review-undo-kept = { $count ->
    [1] { $first } è cambiato dopo la fine del turno e resta com’è: annulla o mantieni le modifiche una alla volta
    [2] { $first } e { $second } sono cambiati dopo la fine del turno e restano come sono: annulla o mantieni le modifiche una alla volta
   *[other] { $count } file sono cambiati dopo la fine del turno e restano come sono: annulla o mantieni le modifiche una alla volta
}
review-undo-some-failed = Impossibile annullare { $what }{ $more ->
    [0] { "" }
    [one] { " " }e un altro file
   *[other] { " " }e altri { $more }
}
review-undo-failed = Impossibile annullare le modifiche: { $error }
review-keep-hunk-failed = Impossibile mantenere la modifica a { $file }: { $error }
review-undid-hunk = Modifica a { $file } annullata
review-undo-hunk-failed = Impossibile annullare la modifica a { $file }: { $error }

## A project's verification skill

verification-guide-failed = Impossibile scrivere la guida di verifica di Trek: { $error }
verification-found = { $project } ora ha una skill di verifica: «{ $skill }». La useranno tutti gli agenti che ci lavorano.
verification-due = { $days ->
    [0] L’ultima manutenzione della skill di verifica di { $project } è di oggi.
    [1] L’ultima manutenzione della skill di verifica di { $project } è di ieri.
   *[other] L’ultima manutenzione della skill di verifica di { $project } è di { $days } giorni fa.
}
verification-never = La skill di verifica di { $project } non è mai stata sottoposta a manutenzione.

## Worktrees

worktrees-adopted = Da { $app }: { $projects ->
    [one] 1 progetto
   *[other] { $projects } progetti
}, { $worktrees } worktree, { $threads } thread. I worktree restano dove sono.
worktrees-adopt-failed = Impossibile importarli da { $app }: { $error }

## Cloning from GitHub

clone-already-there = { $name } era già in { $folder } ed è stato aperto.
clone-folder-taken = { $folder } esiste già e non è una cartella Git.
clone-started = Clonazione di { $repository } in { $folder } in corso. Il progetto si aprirà al termine.
clone-done = { $name } clonato
clone-failed = Impossibile clonare { $repository }: { $why }
clone-not-seen = verifica il nome e i permessi di accesso. Per un repository privato, accedi con gh auth login

## Agents, as the model menu and Settings find them

unready-signed-out = Devi accedere a { $name }.
unready-not-running = { $name } non è in esecuzione.
plan-mode-missing = { $agent } non ha una modalità piano.
plan-agent-updating = Aggiornamento di { $agent } in corso. Approva il piano quando è finito.
agent-installed-sign-in = { $name } è installato. Accedi per iniziare a usarlo.
answer-session-ended = La sessione dell’agente era finita prima di ricevere la risposta. Invia un messaggio per continuare.
## Plan limits: using a reset

reset-in-use = Ripristino già in corso
reset-used = Limiti di utilizzo ripristinati
reset-failed = Impossibile ripristinare i limiti: { $error }
## Files as they were: checkpoints and what putting them back does

checkpoint-not-git = Questa cartella non è un repository git, quindi Trek non ne conserva checkpoint dei file.
checkpoint-steered = Questo messaggio è stato inviato durante un turno, quindi non ha un suo checkpoint dei file. Per riportarli com’erano, annulla quel turno.
checkpoint-failed = Trek non ha potuto creare un checkpoint dei file all’invio di questo messaggio ({ $why }), quindi i file restano come sono.
checkpoint-missing = Non c’è un checkpoint dei file precedente a questo messaggio (inviato prima che Trek li conservasse, fuori da Trek o in un worktree poi rimosso), quindi i file restano come sono.
checkpoint-worktree-missing = Manca il worktree di questo thread, quindi ora i suoi file non si possono ripristinare. Per riportare indietro anche quelli, prima ricrealo dal suo branch.
checkpoint-not-taken = Impossibile creare il checkpoint dei file: { $error }
restore-failed = Impossibile ripristinare i file: { $error }
restore-some-failed = Impossibile ripristinare { $what }{ $more ->
    [0] {""}
    [one] {" "}e un altro
   *[other] {" "}e altri { $more }
}
restore-done = { $count ->
    [one] Ripristinato 1 file
   *[other] Ripristinati { $count } file
}
restore-folder-busy = «{ $thread }» sta lavorando in questa cartella: ripristinare ora i file li cambierebbe mentre li usa. Aspetta che finisca, oppure torna indietro senza ripristinarli.
note-not-restored = Impossibile recuperare la nota: { $error }
## Threads

thread-folder-not-made = Impossibile creare una cartella per il thread: { $error }
thread-worktree-not-started = Impossibile avviare un worktree: { $error }
thread-not-created = Impossibile creare il thread: { $error }
thread-not-deleted = Impossibile eliminare: { $error }
fork-failed = Impossibile creare la diramazione: { $error }
thread-settled = «{ $title }» segnato come concluso
thread-settled-unnamed = Segnato come concluso
thread-snoozed-hours = Rimandato di { $hours } h
thread-snoozed-until-time = Rimandato alle { $time }
thread-snoozed-until-day = Rimandato a { $weekday } alle { $time }
thread-snoozed-unsettled = { $snoozed }. Non è più tra i conclusi.
thread-archived = Archiviato
threads-archived = { $count ->
    [one] Archiviato 1 thread concluso
   *[other] Archiviati { $count } thread conclusi
}
# { $archived } is threads-archived
threads-archived-some-kept = { $archived }. { $kept ->
    [one] 1 resta qui: la sua pull request è aperta
   *[other] { $kept } restano qui: le loro pull request sono aperte
}
title-no-claude = Claude Code non è disponibile per generare il titolo. Trek usa il primo messaggio.
title-failed = Impossibile scrivere un titolo: { $error }
## Alerts about a thread: a toast, a banner and a phone's notification

alert-finished = Completato: { $title }
alert-failed = Non riuscito: { $title }
alert-thread-finished = Thread completato · { $title }
alert-thread-failed = Thread non riuscito · { $title }
## Trek's own commands, in the / menu

command-new = Avvia un nuovo thread in questo progetto
command-usage = Mostra il consumo del piano e quando si ripristinano i limiti
command-context = Mostra quanto della finestra di contesto è occupato
command-cost = Mostra il costo stimato di questa sessione
command-model = Mostra il modello che usa questo thread
command-permissions = Mostra o modifica il livello di autonomia dell’agente
command-supervised = Chiede prima di ogni modifica e comando
command-edits = Applica le modifiche ai file e chiede prima dei comandi
command-auto = Lavora da solo e chiede conferma prima delle azioni rischiose
command-full = Nessuna richiesta e nessuna sandbox
command-consult = Chiedi prima ad altri modelli: /consult sol high, opus max: il tuo messaggio
command-arena = Fai valutare le proposte dei modelli senza rivelarne gli autori: /consult arena: il tuo messaggio
command-restate = L’agente ripete ciò che hai chiesto prima di iniziare: /restate il tuo messaggio, o solo /restate per il thread fin qui
## Why compact now: the chip on an idle thread

compact-why-key =
    La cache del prompt è scaduta: con una chiave API dura circa 5 minuti.
    Al prossimo messaggio, tutti i { $tokens } token saranno addebitati a prezzo pieno.
    Compatta prima per inviarne meno.
compact-why-plan =
    La cache del prompt è scaduta: con un abbonamento dura circa un’ora.
    Al prossimo messaggio, tutti i { $tokens } token verranno conteggiati ai fini dei limiti del piano.
    Compatta prima per inviarne meno.
## The keys that jump to a thread, when there's nowhere to go

jump-nothing = Niente richiede il tuo intervento.
jump-only-this = Solo questo thread richiede il tuo intervento.
jump-no-prompt = Nessun prompt inviato da quando Trek è aperto.
jump-prompt-gone = Il thread a cui hai inviato l’ultimo prompt non c’è più.
jump-already-there = Hai inviato l’ultimo prompt proprio qui.
## Why a card is asked every time: { $what } is one of the asks-always- messages below it, or a secret-reason-

asks-always = Trek chiede sempre conferma per { $what }.
asks-always-rule = Una tua regola lo chiede ogni volta: { $rule }.
asks-always-app-store = modifiche su App Store Connect che pubblicano qualcosa o non si possono annullare
asks-always-paid = tutto ciò che pagheresti tu
asks-always-described = un comando che il suo agente descrive soltanto
secret-reason-muse = un segreto in un lavoro chiesto da Muse
secret-reason-bot = un segreto usato da un bot
secret-reason-group = un segreto che un bot usa in un gruppo
secret-reason-staff = un segreto che un bot usa nel lavoro dello staff
secret-reason-others = un segreto nella chat di un bot in cui scrive anche qualcun altro
secret-reason-event = un segreto in un lavoro iniziato da un bot da solo
secret-reason-unread = il comando di un bot quando non si capisce dove va un segreto
secret-reason-fill = l’inserimento delle credenziali da parte di Trek su richiesta di un agente
## The card for a secret the agent asks the user for

secret-card-name = Segreto: { $name }
secret-in-card = Il segreto va nella scheda, non nella chat. Per dire altro, rifiuta la scheda.
secret-not-saved = Trek non è riuscito a salvare { $name }.
## A connection's question: what's wrong with an answer to it

server-over = Non sta più chiedendo nulla.
server-field-unknown = Questo non è uno dei campi richiesti.
server-field-needed = Manca { $field }.
server-field-secret = { $field } sembra contenere una password o una chiave. Questo modulo non accetta credenziali.
server-field-short = { $field }: { $min ->
    [one] serve almeno 1 carattere
   *[other] servono almeno { $min } caratteri
}.
server-field-long = { $field }: al massimo { $max ->
    [one] 1 carattere
   *[other] { $max } caratteri
}.
server-field-email = { $field } non è un indirizzo email.
server-field-address = { $field } non è un indirizzo web.
server-field-date = { $field } deve essere una data, ad esempio 2026-12-24.
server-field-date-time = { $field } deve indicare data e ora, ad esempio 2026-12-24T09:30:00Z.
server-field-number = { $field } non è un numero.
server-field-whole = { $field } deve essere un numero intero.
server-field-least = { $field } deve essere almeno { $min }.
server-field-most = { $field } non può superare { $max }.
server-field-choice = { $field }: non è una delle scelte.
server-field-pick-least = { $field }: scegline almeno { $min }.
server-field-pick-most = { $field }: scegline al massimo { $max }.
## Plan limits: threads that wait for a reset

limit-paused-until = In pausa · Reset { $time }: { $title }
limit-reached-resets = Limite di utilizzo raggiunto · Reset { $time }: { $title }
limit-reached = Limite di utilizzo raggiunto: { $title }
limit-continued = Continuato su { $account }: { $title }
limit-resumed = Ripreso: { $title }
limit-overdue = { $count ->
    [one] Un limite di utilizzo si è ripristinato mentre Trek era chiuso: il suo thread riprende tra un attimo.
   *[other] Alcuni limiti di utilizzo si sono ripristinati mentre Trek era chiuso: { $count } thread riprendono tra un attimo.
}
## Toasts of a thread: its queue, a hand-off, the split view

queue-removed = Tolto dalla coda
handed-off = Continua in un nuovo thread · { $title }
## Setting up an agent

setup-hidden = Se ti serve ancora, la configurazione è in Impostazioni › { settings-page-general }.
setup-free-ready = È tutto pronto, con un modello gratuito. Chiedigli quello che vuoi.
setup-agent-ready = { $agent } è pronto. Chiedigli quello che vuoi.
## A message sent into a running turn: what it waits on. { $step } is a command, or one of the steer-its- names

steer-its-sub-agent = il suo subagente
steer-its-command = il suo comando
steer-its-step = questo passaggio
steer-steps = { $step } e { $more ->
    [one] un altro
   *[other] altri { $more }
}
steer-after-answer = Verrà letto dopo la tua risposta
steer-stopping = Interruzione in corso: { $step }
steer-sending = Invio in corso
steer-waiting = In attesa: { $step }
steer-next-step = Verrà letto al prossimo passaggio
## Turns cut off by a quit or a crash

resume-recap = Riparte da un riepilogo di questo thread
resume-session = Riapre la sua sessione di { $agent }
resume-session-or-recap = Riapre la sua sessione di { $agent } se può, altrimenti parte da un riepilogo
resume-at-launch = { $count ->
    [one] Ripresa di 1 thread interrotto in corso.
   *[other] Ripresa di { $count } thread interrotti in corso.
}
resume-worktree-missing = Il suo worktree non c’è. Ripristinalo, poi riprova.
interrupted-waiting = { $count ->
    [one] 1 thread ti aspetta
   *[other] { $count } thread ti aspettano
}
interrupted-working = { $count ->
    [one] 1 thread è stato interrotto
   *[other] { $count } thread sono stati interrotti
}
interrupted-waiting-too = { $count ->
    [one] 1 ti aspetta
   *[other] { $count } ti aspettano
}
## A switch of agent or account: where it goes, what the new agent isn't given

switch-to-account = l’account { $account }
account-default = Predefinito
account-folder-failed = Impossibile creare la cartella di questo account
handover-outputs = output di { $count ->
    [one] 1 chiamata a tool
   *[other] { $count } chiamate a tool
}
handover-thinking = ragionamento
handover-images = { $count ->
    [one] 1 immagine
   *[other] { $count } immagini
}
handover-messages = { $count ->
    [one] 1 messaggio precedente
   *[other] { $count } messaggi precedenti
}
handover-secrets = { $count ->
    [one] 1 segreto
   *[other] { $count } segreti
}
handover-left-out = Elementi esclusi: { $list }.
handover-left-out-searchable = Elementi esclusi: { $list }. Se necessario, il nuovo agente può cercarli nella trascrizione su { -this-computer }. I segreti restano esclusi.
## What a thread waits on

waiting-on-one = In attesa di { $model }
waiting-on-two = In attesa di { $model } e { $other }
waiting-on-mixed = In attesa di { $model } e di un subagente
waiting-on-count = { $count ->
    [one] In attesa di un subagente
   *[other] In attesa di { $count } subagenti
}
## Why another model can't be consulted: it follows a colon and a full stop follows it

consult-tools-off = i tool per i subagenti sono disattivati in Impostazioni → { settings-page-tools }
consult-no-channel = Trek non è riuscito ad aprire il canale per i subagenti in questa sessione
consult-agent-cannot = { $agent } non può usare i tool di Trek: per consultare scegli Claude Code, Codex o un agente ACP
consult-no-server = in questa build manca il server dei tool di Trek (trek-mcp)
google-refused = { $agent } usa un piano Google personale e Google non permette { $who ->
    [sub-agent] a un altro agente di affidargli lavoro come subagente
    [consult] a un altro agente di consultarlo
    [start-thread] a un altro agente di avviare un thread con questo modello
    [send] a un altro agente di inviargli messaggi
    [handoff] a un agente di passargli il lavoro
    [orchestrator] a Trek di riattivarlo con i resoconti di subagenti e thread avviati
    [schedule] di avviarlo con un’attività pianificata
    [bot] a un bot di eseguirlo
    [plugin] a un plugin di inviargli messaggi
   *[auto-resume] a Trek di riprenderlo da solo
}: puoi farlo solo tu, in un tuo thread. Usa invece Gemini con una chiave API (l’agente Gemini API di Trek, o Gemini CLI impostato su una chiave API) o un altro agente. Perché: { $url }
## What happens to a thread's sub-agents when it goes

sub-agents-archived = { $count ->
    [one] Il suo subagente viene archiviato
   *[other] I suoi { $count } subagenti vengono archiviati
} con il thread{ $stop ->
    [none] .
    [it] . L’esecuzione del subagente viene interrotta.
   *[some] . Quelli ancora al lavoro ({ $running }) vengono interrotti.
}
sub-agents-deleted = { $count ->
    [one] Il suo subagente viene eliminato
   *[other] I suoi { $count } subagenti vengono eliminati
} con il thread{ $stop ->
    [none] .
    [it] . L’esecuzione del subagente viene interrotta.
   *[some] . Quelli ancora al lavoro ({ $running }) vengono interrotti.
}
## Stopping a sub-agent or writing to it

sub-agent-not-its = Quel subagente non è di questo thread.
sub-agent-session-ended = La sua sessione è terminata.
sub-agent-no-stop = { $agent } non permette a Trek di interrompere i suoi subagenti.
sub-agent-no-message = { $agent } non accetta messaggi per i suoi subagenti mentre lavorano. Scrivi nel thread e il suo agente può passarglielo.
sub-agent-write-something = Scrivi qualcosa da inviare.
## Why an agent's account, usage or models couldn't be read

usage-signed-out = Accedi all’agente per consentire a Trek di leggere i dati di utilizzo del piano.
usage-read-failed = Impossibile leggere ora l’utilizzo del piano. Trek riproverà a breve.
usage-late = I dati di utilizzo non sono arrivati in tempo. Trek li chiederà di nuovo tra poco.
usage-old-reading = Questi dati sono di { $time } fa. Trek non è riuscito a ottenerne di più recenti.
usage-old-reading-on = Questi dati sono del { $date }. Trek non è riuscito a ottenerne di più recenti.
usage-no-answer = { $agent } non ha risposto in tempo
usage-exited = { $agent } è terminato
usage-quota-failed = { $agent } non è riuscito a leggere la sua quota
usage-quota-none = { $agent } non ha comunicato la sua quota
usage-part-account = account: { $error }
usage-part-limits = limiti di utilizzo: { $error }
usage-part-skills = skill: { $error }
usage-part-models = modelli: { $error }
usage-timed-out = tempo scaduto
usage-codex-late = codex app-server non ha risposto in tempo
usage-managed-by-team = I limiti di utilizzo sono gestiti dal tuo team.
usage-devin-trust = Devin ha chiesto di considerare attendibile una cartella prima di mostrare la sua quota
usage-devin-not-started = L’interfaccia di Devin nel terminale non si è avviata
usage-devin-status = devin auth status non riuscito
usage-grok-not-opened = La dashboard di Grok Build non si è aperta

## Agents

# Cursor was renamed Grok Build. The older of its two programs, listed beside the new one.
agent-grok-build-old = Grok Build (vecchia app Cursor)

agent-not-installed = { $name } non è stato installato. Il terminale mostra il motivo.
agent-installed = { $name } è installato.
agent-signed-in = Accesso a { $agent } effettuato
agent-sign-in-failed = Impossibile accedere a { $agent }: { $why }
agent-no-answer = non ha risposto
## Keys, as the provider finds them

key-refused-toast = Per { $name } questa chiave non è valida. È salvata: incollane un’altra per sostituirla.
key-needs-workspace-toast = Questa chiave Anthropic è di un’organizzazione. Incolla l’ID del suo workspace (wrkspc_…) sotto la chiave in Impostazioni › { settings-page-models }. La chiave in sé è valida.
key-works = Funziona
key-works-models = Funziona · { $count ->
    [one] 1 modello
   *[other] { $count } modelli
}
key-refused = Non valida per { $name }
key-needs-workspace = Serve l’ID di un workspace. La chiave è valida.
key-unchecked = Salvata, non controllata
## Trek's data and settings

save-failed-full = Trek non ha potuto salvare il tuo lavoro: il disco è pieno. Libera un po’ di spazio e Trek riprende a salvare.
save-failed-read-only = Trek non ha potuto salvare il tuo lavoro: non può scrivere nella sua cartella dei dati ({ $folder }). Controlla che la cartella sia tua e non in sola lettura.
save-failed = Trek non ha potuto salvare il tuo lavoro: { $why }. Finché non ci riesce, ciò che cambia ora potrebbe andare perso dopo un riavvio.
launch-newer-data = Una versione più recente di Trek ha usato questa cartella dati. I thread salvati potrebbero apparire incompleti. Aggiorna Trek per poterli modificare o tornare a un messaggio precedente.
launch-another-trek = Un’altra istanza di Trek usa questa cartella dati e gestisce i bot. Le modifiche alle impostazioni e ai bot effettuate qui non verranno salvate.
launch-settings-unreadable = Impossibile leggere settings.toml ({ $why }). Trek usa le impostazioni predefinite e non salva le modifiche finché il file non viene corretto o rimosso e Trek riavviato.
launch-settings-dropped = Impossibile leggere alcune impostazioni, che per ora hanno il valore predefinito: { $settings }{ $more ->
    [0] {""}
    [one] {" "}e un’altra
   *[other] {" "}e altre { $more }
}. Restano nel file finché non le cambi.
launch-settings-copy = Ne trovi una copia in { $path }.
background-not-used = Impossibile usare quell’immagine: { $error }
background-use = Usa come sfondo
## Projects

project-not-renamed = Impossibile rinominare: { $error }
project-removed = { $project } rimosso da Trek
open-folder = Apri cartella
open-project = Apri progetto
project-not-opened = Impossibile aprire la cartella: { $error }
import-in-sidebar = «{ $title }» è nella sidebar
import-not-shown = Impossibile mostrarlo: { $error }
secret-saved-confirm = consentire a un agente di inserire la tua password per { $account } su { $site }
## A secret allowed for longer than once, as Settings and a bot's page list it

grant-for-bot = { $pattern } per { $bot }
grant-in-project = { $pattern } in { $project }
grant-bot-removed = un bot rimosso
grant-project-gone = un progetto
grant-in-file = in un file
grant-only-command = solo per eseguire: { $command }
split-no-room = Non c’è spazio per due thread. Allarga la finestra, nascondi la sidebar o chiudi il pannello dei tool.
## The modes of a chat in the editor

ide-mode-agent = Agente
ide-mode-ask = Domande
ide-mode-agent-note = Legge, modifica ed esegue comandi per completare il lavoro.
ide-mode-plan-note = Prima pianifica e aspetta il tuo via libera per modificare qualcosa.
ide-mode-ask-note = Risponde alle domande sul codice. Non modifica nulla.
ide-inline-asks = La chat per le modifiche inline di questo file è in modalità { ide-mode-ask }, che non modifica nulla. Per modificare passa a { ide-mode-agent }.
agent-sign-in-done = Accesso a { $agent } effettuato.
agent-sign-in-done-terminal = Accesso a { $agent } effettuato. Puoi chiudere il terminale.
media-starting = Avvio del download di { $tool } in corso…
media-downloading = Download di { $tool } in corso · { $percent }%
media-downloading-size = Download di { $tool } in corso · { $size } MB
media-finishing = Installazione di { $tool } in corso…
media-installed = { $tool } è installato per Trek
node-installed = Node.js è installato per gli agenti di Trek
update-error-no-mcp = trek-mcp non è accanto a Trek
