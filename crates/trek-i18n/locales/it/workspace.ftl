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
asc-mail = Inviare email alle persone da App Store Connect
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
mcp-sign-in-not-kept = Accesso effettuato, ma impossibile conservarlo.
mcp-sign-in-not-kept-in = Accesso effettuato, ma impossibile conservarlo { -credential-store(case: "in") }: { $error }.
mcp-sign-in-locked = Il suo accesso è bloccato: lo ha salvato una copia precedente di Trek. Consenti l’accesso qui sopra o accedi di nuovo.
mcp-saved-locked = Dati salvati bloccati ({ $names }): li ha salvati una copia precedente di Trek. Consenti l’accesso qui sopra, oppure modifica il server e incollali di nuovo.
mcp-no-address = Non ha un indirizzo.
mcp-pick-app = Scegli almeno un’app.
mcp-asked-no-sign-in = Non ha chiesto di accedere.
mcp-none-ticked = Non hai selezionato nessuna app nella pagina di { $family }, quindi non c’è nulla da connettere. Riprova e seleziona quelle che vuoi.
mcp-other-account = Nel browser hai scelto { $picked }, ma questo è { $account }. Riprova e scegli quello, oppure usa { mcp-add-account } per { $picked }.
mcp-page-closed = La sua pagina è stata chiusa prima che accedessi.
## Why Trek can't read some of a command line: a secret's card, and Settings › Permissions' tester

shell-unread-bracket = Una parentesi non si chiude.
shell-unread-quote = Le virgolette aperte non si chiudono.
shell-unread-backtick = Un backtick non si chiude.
shell-unread-backslash = Dopo un backslash non c’è nulla.
shell-unread-heredoc = Un here-document non finisce.
shell-unread-heredoc-inside = Un here-document in una sostituzione o in un’espressione aritmetica non finisce al suo interno.
shell-unread-heredoc-past = Il testo di un here-document prosegue oltre le parentesi che lo contengono.
shell-unread-heredoc-shift = Apre un here-document in un’espressione aritmetica, che bash e zsh possono leggere come uno scorrimento di bit.
shell-unread-heredocs = Apre troppi here-document insieme perché Trek possa seguirli.
shell-unread-depth = Annida troppi comandi perché Trek possa seguirli.
shell-unread-readings = bash e zsh lo leggono in troppi modi diversi perché Trek possa seguirli.
shell-unread-arithmetic = Contiene più espressioni aritmetiche di quante Trek possa seguirne.
shell-unread-preprocessors = Indica più preprocessori di quanti Trek ne segua.
shell-unread-redirect = Un reindirizzamento non ha una destinazione.
shell-unread-glob = Esegue codice in un qualificatore glob di zsh.
shell-unread-hash = Ha un `#` in un test, che zsh legge come pattern e bash come commento.
shell-unread-quote-inside = Contiene virgolette in un `$[…]`, di cui Trek non riesce a trovare la fine.
shell-unread-brace = bash e zsh farebbero finire uno dei suoi `${ "{" }…{ "}" }` in punti diversi.
shell-unread-pattern = Può espandere un pattern contenuto in una variabile, e zsh ne esegue il codice.
shell-unread-value = Valuta un valore che contiene un `$` o un backtick tra virgolette, di cui Trek non può conoscere il codice.
shell-unread-at-run = Esegue testo che si conosce solo durante l’esecuzione.
shell-unread-encoded = Il suo comando è codificato.
shell-unread-source = Legge i comandi da dove Trek non può vedere.
shell-unread-renamed = Fa sì che un nome esegua un altro programma, e Trek non può seguirlo.
shell-unread-history = Esegue un comando dalla cronologia della shell, che Trek non può vedere.

## Taking back and forking while a turn runs

stop-turn-first = Prima ferma il turno in corso.
fork-turn-running = Aspetta la fine del turno, oppure crea una diramazione da un messaggio precedente.

## Why a sub-agent can't be stopped or written to

sub-agent-no-thread = Il thread non esiste.
sub-agent-finished = Ha già finito.
sub-agent-write-in-thread = Scrivi invece nel suo thread.
sub-agent-old-trek = Per guidare i suoi subagenti da qui, { $machine } richiede un Trek più recente.

## The checks of a thread's pull request

ci-stopped-sending = { $checks }. Trek ha smesso di inviarli dopo { $tries } tentativi.
ci-none-failing = Ora nessuno di quei controlli fallisce.
ci-not-watching = Trek non segue i controlli della tua pull request. { $why }

## Keeping and undoing what a chat changed

review-keep-failed = Impossibile mantenere le modifiche: { $error }
review-turn-running = Ferma il turno in corso per annullarne le modifiche.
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
verification-never = La skill di verifica di { $project } non ha ancora avuto manutenzione.

## Worktrees

worktrees-adopted = Da { $app }: { $projects ->
    [one] 1 progetto
   *[other] { $projects } progetti
}, { $worktrees } worktree, { $threads } thread. I worktree restano dove sono.
worktrees-adopt-failed = Impossibile importarli da { $app }: { $error }

## Cloning from GitHub

clone-already-there = { $name } era già in { $folder } ed è stato aperto.
clone-folder-taken = { $folder } esiste già e non è una cartella Git.
clone-started = Clonazione di { $repository } in { $folder } in corso. Alla fine si apre.
clone-done = { $name } clonato
clone-failed = Impossibile clonare { $repository }: { $why }
clone-not-seen = controlla il nome e di avervi accesso (per uno privato, accedi con gh auth login)
