## A thread: its folder, its session and what it leaves running

notice-stopped = Interrotto
notice-private-answer = Risposta privata inviata
notice-handed-over = Passato da { $from } a { $to }
notice-task-stopped = { $task }: interrotto con la sessione
notice-tasks-stopped = { $count } attività in background interrotte con la sessione
notice-orphans-ended = Il lavoro rimasto in background si è fermato quando Trek è stato chiuso
notice-stopped-waiting = Trek non aspetta più la connessione. Invia un messaggio per continuare.
notice-recap = { $agent } non può riportare la sua sessione a questo punto, quindi il tuo prossimo messaggio avvierà una nuova sessione con un riepilogo della conversazione fin qui.
notice-worktree-left = Ora il thread lavora nella cartella del progetto. L’agente vi avvia una nuova sessione. Questa trascrizione resta.
notice-worktree-removed = Il suo worktree è stato rimosso. Ora il thread lavora nella cartella del progetto, in una nuova sessione dell’agente.
notice-worktree-left-out = { $files }{ $more ->
    [0] {""}
    [one] {" "}e un altro
   *[other] {" "}e altri { $more }
} { $count ->
    [one] non è stato copiato nel worktree: porta fuori dal progetto o è un link a una cartella.
   *[other] non sono stati copiati nel worktree: portano fuori dal progetto o sono link a una cartella.
}
notice-ci-still-failing = La CI fallisce ancora dopo { $tries } tentativi. Trek non invierà più da solo gli errori all’agente.
notice-machine-too-old = Per farlo da qui, su { $machine } serve Trek { $version } o successivo.
error-agent-stopped = L’agente si è fermato in modo imprevisto.
error-folder-gone = La cartella in cui lavora questo thread non c’è più: { $folder }. Se è stata spostata o rinominata, rimettila al suo posto e invia di nuovo, oppure avvia un nuovo thread nella cartella dove si trova ora.
error-thread-not-loaded = Impossibile caricare questo thread: { $why }
error-thread-not-opened = Impossibile aprire questo thread: { $why }
error-worktree-not-created = Impossibile creare il worktree: { $why }
error-sign-in-again = Accedi di nuovo a { $agent } in Impostazioni › { settings-page-agents }.

## Reports kept for a thread until the user's next message

notice-parked-threads = Trek ha salvato gli aggiornamenti dei thread avviati da { $agent }. L’agente li riceverà dopo aver risposto al tuo prossimo messaggio in questo thread.
notice-threads-woke = Le novità dei suoi thread hanno riattivato { $agent } { $count } volte dal tuo ultimo messaggio.
notice-parked-call = Trek ha salvato il risultato della chiamata in attesa di una tua risposta. { $agent } lo riceverà dopo aver risposto al tuo prossimo messaggio in questo thread.
notice-parked-reports = Trek ha salvato { $count } resoconti per questo thread. { $agent } li riceverà dopo aver risposto al tuo prossimo messaggio.
notice-parked-sub-agents = { $count ->
    [one] Il resoconto di un subagente è conservato per questo thread: { $agent } lo riceve
   *[other] I resoconti di { $count } subagenti sono conservati per questo thread: { $agent } li riceve
} dopo aver risposto al tuo prossimo messaggio qui.

## Usage limits

limit-session = Limite di 5 ore
limit-weekly = Limite settimanale
limit-model = Limite di { $model }
limit-other = Limite di utilizzo
notice-wrap-up = { $limit } ({ $percent }% utilizzato): Trek ha chiesto all’agente di concludere
notice-wrap-up-resets = { $limit } ({ $percent }% utilizzato · Reset { $at }): Trek ha chiesto all’agente di concludere
limit-daily = Limite giornaliero
limit-monthly = Limite mensile
limit-window-of = { $window ->
    [session] 5 ore
    [daily] Giornaliero
    [monthly] Mensile
   *[weekly] Settimanale
} · { $name }

## What an MCP server asked the user

notice-server-asked = Richiesta di { $server } prima di «{ $tool }»
notice-server-answered = hai risposto
notice-server-unanswered = nessuna risposta
notice-server-unanswered-undone = nessuna risposta, non è stato fatto nulla

## Secrets and purchases

notice-secret-saved = { $name } salvato per questa sessione. L’agente ha il percorso del file, non il valore.
notice-secret-used = Utilizzo di { $secrets } · { $how }
notice-secret-not-used = Impossibile usare { $secrets }
notice-secret-filled = Inserimento di { $secrets } in { $site } · { $how }
notice-secret-not-filled = Impossibile inserire { $secrets }
secret-once = consentito una volta
secret-once-bot-removed = consentito una volta (il bot è stato rimosso)
secret-once-no-project = consentito una volta (questo thread non ha un progetto in cui concederlo)
secret-once-each-time = consentito una volta (qui Trek lo chiede ogni volta)
secret-once-not-public = consentito una volta (Trek lo chiede ogni volta in una pagina che non è un sito https pubblico)
secret-once-not-granted = consentito una volta (non è stato possibile creare l’autorizzazione)
secret-allowed-bot = consentito a { $bot } { $length }
secret-allowed-project = consentito in questo progetto { $length }
secret-grant = autorizzazione { $pattern } ({ $length })
secret-an-hour = per un’ora
secret-until-quit = fino alla chiusura di Trek
secret-always = sempre
secret-this-command = solo per questo comando
secret-to-hosts = verso { $hosts }
secret-to-no-host = senza host di destinazione indicati nel comando
notice-purchase-approved = Acquisto approvato in Trek. Approvalo anche nell’app Link.
notice-purchase-approved-link = Acquisto approvato in Trek. Approvalo anche in Link: { $url }

## Trek's own commands: /permissions, /usage, /context, /cost, /model

notice-level = Il livello di autonomia è **{ $level }**. Cambialo con `/permissions supervised`, `/permissions edits`, `/permissions auto` o `/permissions full`.
notice-level-unknown = Livello «{ $level }» sconosciuto. Usa supervised, edits, auto o full.
notice-level-set = Livello di autonomia impostato su **{ $level }**. { $means }
level-supervised = Chiede prima di ogni modifica e comando.
level-edits = Applica le modifiche ai file in automatico. Chiede prima di eseguire comandi.
level-auto = Lavora da solo. Ti chiede conferma prima delle azioni rischiose.
level-full = Nessuna richiesta e nessuna sandbox. Solo per lavori di cui ti fidi.
error-full-access-off = «{ palette-full }» è disattivato. Attiva prima «Consenti accesso completo» in Impostazioni → { settings-page-permissions }.
error-bot-level = Questo thread è di { $bot }: usa il livello di autonomia del bot ({ $level }). Cambialo in Accesso, nelle impostazioni del bot.
notice-usage-unknown = { $agent } non ha ancora comunicato il suo utilizzo.
notice-no-plan = nessun piano comunicato
notice-usage-limit = { $limit }: { $percent }% utilizzato
notice-usage-limit-resets = { $limit }: { $percent }% utilizzato · Reset { $at }
notice-context = { $used } token su { $window } nel contesto ({ $percent }%).
notice-context-empty = Il contesto è ancora vuoto: questo thread non è iniziato.
notice-default-model = modello predefinito
notice-cost-unstarted = Ancora nessuna spesa: questo thread non è iniziato.
notice-cost-local = Questa sessione usa un modello locale, quindi non viene addebitato nulla.
notice-cost-unused = Nessun consumo registrato. L’agente non ha ancora comunicato il numero di token usati in questo thread.
notice-cost-unused-plan = Ancora nessun utilizzo. Questo thread è incluso { $plan }.

## What a thread cost: `/cost` and the tooltip of the estimate under the composer

cost-plan = nel tuo piano { $plan }
cost-subscription = nel tuo abbonamento
cost-included = Incluso { $plan }
cost-metered = Addebitato a token dal tuo provider API
cost-at-api-prices = ≈ { $cost } ai prezzi API
cost-so-far = { $cost } finora
cost-tokens-free = { $tokens } token · gratis
cost-tokens-unpriced = { $tokens } token · prezzo sconosciuto
cost-unnamed-model = Modello senza nome
cost-price-unknown = prezzo sconosciuto
cost-input = Input
cost-output = Output
cost-cache-write = Scrittura cache
cost-cache-read = Lettura cache
cost-rate-free = gratis
cost-rate-long = { $rate } (1 h: { $long })
cost-consults = { $count ->
    [one] 1 consulto
   *[other] { $count } consulti
}
cost-sub-agents = { $count ->
    [one] 1 subagente
   *[other] { $count } subagenti
}
cost-subs = + { $cost } da { $who }
cost-subs-metered = + ≈ { $cost } da { $who } ai prezzi API
cost-subs-free = + { $tokens } token da { $who }, gratis
cost-subs-unpriced = + { $tokens } token da { $who }, prezzo sconosciuto
cost-not-counted = Non conteggiati: { $tokens } token senza un prezzo noto
cost-agent-prices = { $agent } calcola direttamente i costi di utilizzo
cost-provider-prices = Prezzi di { $provider } (aggiornati: { $day }) · { $site }

## The user's permission rules

notice-rule-command = { $action ->
    [Deny] Nega
    [Ask] Chiedi conferma per
   *[Allow] Consenti
} il comando `{ $pattern }`
notice-rule-edit = { $action ->
    [Deny] Nega
    [Ask] Chiedi conferma per
   *[Allow] Consenti
} la modifica di `{ $pattern }`
notice-rule-fetch = { $action ->
    [Deny] Nega
    [Ask] Chiedi conferma per
   *[Allow] Consenti
} la richiesta web a `{ $pattern }`
notice-rule-tool = { $action ->
    [Deny] Nega
    [Ask] Chiedi conferma per
   *[Allow] Consenti
} il tool `{ $pattern }`
notice-rule-own-files = la regola di Trek per cui nessun bot cambia i dati di Trek sui tuoi bot e telefoni
notice-rule-own-pages = la regola di Trek per cui un bot che cerca lavoro legge le pagine tramite Trek
notice-rule-own-push = la regola di Trek per cui un bot modifica il tuo profilo GitHub solo con il tool di Trek
notice-rule-own-keychain = la regola di Trek per cui nessuno legge i suoi dati nel portachiavi
notice-rule-own-apps = la regola di Trek per cui nessun comando di un bot usa i tuoi messaggi, contatti, calendario o promemoria
notice-rule-stopped = La tua regola ha bloccato `{ $what }` ({ $rule }).
notice-rule-stopped-own-files = Trek ha bloccato una modifica a `{ $what }`: i bot non cambiano i dati di Trek sui tuoi bot e telefoni.
notice-rule-stopped-push = Trek ha bloccato `{ $what }`: questo bot modifica il tuo profilo GitHub solo con il tool che ti chiede conferma.
notice-rule-stopped-pages = Trek ha bloccato `{ $what }`: questo bot legge le pagine tramite Trek.
notice-rule-stopped-own-apps = Trek ha bloccato `{ $what }`: i comandi di un bot non usano i tuoi messaggi, contatti, calendario o promemoria.
notice-rule-stopped-keychain = Trek ha bloccato `{ $what }`: gli agenti non leggono i dati di Trek nel portachiavi.
notice-rule-stopped-long = Trek ha bloccato `{ $what }`: è troppo lungo o complesso perché Trek possa controllarlo tutto.
notice-rule-stopped-unsure = Trek ha bloccato `{ $what }`: è troppo lungo o complesso per verificarlo con la tua regola ({ $rule }).

## A turn cut off, and what Trek does about one that failed

notice-interrupted = Interrotto
notice-interrupted-by-quit = Interrotto: Trek è stato chiuso prima della fine di questo turno
notice-offline = Trek riprende quando torna la connessione.
notice-restarted = Trek ha riavviato { $agent } per continuare.
notice-asked-to-carry-on = Trek gli ha chiesto di continuare.
error-gave-up = Trek ha riprovato più volte, poi si è fermato. Invia un messaggio per riprovare.
error-disk-full = Il disco è pieno, quindi l’agente non ha potuto avviare i suoi tool. Libera un po’ di spazio, poi invia di nuovo.
error-too-many-files = Trek ha troppi file aperti, quindi l’agente non ha potuto avviarsi. Interrompi qualche agente, o esci da Trek e riaprilo, poi invia di nuovo.
error-provider-refused = Il provider ha rifiutato la richiesta: { $message }
error-provider-refused-status = Il provider ha rifiutato la richiesta ({ $status }): { $message }
error-other-model = Scegli un altro modello per questo thread, oppure accedi all’agente con un account che lo include.

## An agent that can't start

error-not-installed = { $agent } non è installato. Installalo in Impostazioni › { settings-page-agents }.
error-not-installed-command = { $agent } non è installato. Installalo in Impostazioni › { settings-page-agents } oppure esegui: { $command }
error-not-installed-hint = { $agent } non è installato ({ $command })
error-unknown-agent = Agente ACP sconosciuto: { $agent }
error-cant-start = { $agent } non può avviarsi: { $why }
error-needs-node = npx non è nel PATH: installa Node.js per eseguirlo.
error-needs-uv = uvx non è nel PATH: installa uv per eseguirlo.
error-download-gone = I file scaricati non ci sono più. Rimuovilo e aggiungilo di nuovo dall’ACP Registry.
error-no-such-file = { $path } non esiste.
error-not-on-path = { $command } non è nel PATH.
error-batch-line-break = { $script } è uno script batch, che Windows esegue tramite cmd.exe, e cmd.exe non accetta un argomento con un’interruzione di riga (l’argomento { $argument } ne ha una).
error-batch-too-long = { $script } è uno script batch, che Windows esegue tramite cmd.exe, e la sua riga di comando avrebbe { $length } caratteri, oltre il limite di { $limit } di cmd.exe.
error-batch-name = { $script } è uno script batch, che l’agente può avviare solo tramite cmd.exe, e cmd.exe interpreterebbe un carattere del suo nome (uno tra & | < > ^ % o le virgolette).
error-batch-argument = { $script } è uno script batch, che l’agente può avviare solo tramite cmd.exe, e cmd.exe interpreterebbe un carattere dell’argomento { $argument } (uno tra & | < > ^ % o le virgolette).
error-batch-space = { $script } è uno script batch in una cartella con uno spazio nel nome, che non si può passare a cmd.exe. Usa solo il suo nome, perché è nel PATH.
error-start-failed = impossibile avviare { $program }: { $why }
error-session-crashed = la sessione dell’agente si è interrotta per un errore: { $why }
error-agent-exited = { $agent } si è chiuso: { $why }
error-agent-exited-silently = { $agent } si è chiuso in modo imprevisto
error-no-answer = { $agent } non ha risposto a { $method } entro { $seconds } s
error-needs-sign-in = { $agent } richiede prima l’accesso: { $how }
error-sign-in-from-cli = accedi dalla sua CLI

## An agent's session: what it's given and what it goes on from

notice-server-left-out = Il server MCP { $server } non è stato avviato: { $why }
notice-remote-servers-left-out = { $agent } non può connettersi a server MCP remoti, quindi questa sessione procede senza { $servers }. Claude Code e Codex possono { $count ->
    [one] usarlo
   *[other] usarli
}.
notice-lost-session = { $agent } non ha potuto riaprire questa conversazione, quindi continua in una nuova sessione senza il contesto precedente.
notice-lost-session-recap = { $agent } non ha potuto riaprire questa conversazione, quindi continua in una nuova sessione con un suo riepilogo.
notice-project-config-off = La configurazione di Claude Code di questo progetto (hook, server, skill o impostazioni) resta disattivata finché non la consenti: in Trek sul computer in cui si trova, sopra il composer o in Impostazioni › Progetto. Il CLAUDE.md di questa cartella viene comunque letto.
notice-project-config-changed = La configurazione di Claude Code del progetto è cambiata. Il thread userà la nuova configurazione solo dopo la tua approvazione.
notice-project-config-unchecked = Trek non può controllare per intero la configurazione di Claude Code di questo progetto (hook, server, skill o impostazioni), quindi resta tutta disattivata. Il CLAUDE.md di questa cartella viene comunque letto.
notice-project-config-changed-unchecked = La configurazione di Claude Code del progetto è cambiata. Trek non riesce a verificarla per intero e la disattiva per questo thread.
notice-project-local-off = Le novità nelle impostazioni locali di Claude Code di questo progetto restano disattivate finché non le consenti: in Trek sul computer in cui si trova, sopra il composer o in Impostazioni › Progetto. Il resto della configurazione è attivo.
notice-project-local-changed = Le impostazioni locali di Claude Code del progetto sono cambiate. Il thread userà le nuove impostazioni solo dopo la tua approvazione.
notice-project-local-unchecked = Trek non può controllare per intero le impostazioni locali di Claude Code di questo progetto, quindi ciò che non può controllare resta disattivato. Il resto della configurazione è attivo.
notice-project-local-changed-unchecked = Le impostazioni locali di Claude Code del progetto sono cambiate. Trek esclude dal thread quelle che non riesce a verificare.
notice-claude-not-cut-back = Claude Code non ha potuto riportare la sessione a quel punto, quindi continua in una nuova sessione con un riepilogo di questa conversazione.
notice-codex-reads-anywhere = Qui Codex non può essere limitato ai file del progetto, quindi i suoi comandi possono leggerne altri senza chiedere. Una versione più recente di Codex potrebbe evitarlo.
notice-codex-not-cut-back = Codex non ha potuto riportare il suo thread a quel punto, quindi continua in un nuovo thread con un riepilogo di questa conversazione.
notice-image-left-out = Immagine esclusa: { $why }
error-image-type = tipo di immagine .{ $type } non supportato ({ $path })
error-image-unread = impossibile leggere l’immagine { $path }: { $why }
error-image-unseen = { $path }: questo modello non può vedere le immagini
notice-model-refused = { $agent } non è passato a { $model }: { $why }.
notice-model-now = Questa sessione usa { $model }.
error-plan-not-entered = { $agent } non è passato alla modalità piano, quindi potrebbe modificare i file. Disattiva la modalità piano per inviare il messaggio.
error-plan-not-entered-read-only = { $agent } non è passato alla modalità piano, quindi potrebbe modificare i file, e questa attività è in sola lettura. Chiedi consiglio a un altro agente.
error-plan-missing = { $agent } non ha una modalità piano, quindi potrebbe modificare i file. Disattiva la modalità piano per inviare il messaggio.
error-plan-missing-read-only = { $agent } non ha una modalità piano, quindi potrebbe modificare i file, e questa attività è in sola lettura. Chiedi consiglio a un altro agente.

## A turn, whoever runs it

error-turn-failed = Il turno non è riuscito.
error-refused-to-continue = L’agente si è rifiutato di continuare.
error-output-limit = L’agente ha raggiunto il limite di output.
error-request-limit = L’agente ha raggiunto il limite di richieste per questo turno.
error-empty-turn = { $agent } ha chiuso il turno senza rispondere. Controlla di aver effettuato l’accesso a { $agent } e che risponda se eseguito in un terminale.
error-empty-turn-opencode = { $agent } ha chiuso il turno senza rispondere. Controlla di aver effettuato l’accesso al suo provider: `{ $command }` in un terminale dovrebbe rispondere.
error-empty-turn-free = { $agent } ha chiuso il turno senza rispondere. { $model } è un modello gratuito: può essere sovraccarico, raggiungere un limite o essere ritirato.
error-free-limit = Hai raggiunto il limite di utilizzo gratuito di OpenCode.
error-free-limit-wait = Hai raggiunto il limite di utilizzo gratuito di OpenCode. Riprova tra { $minutes } min.
error-free-model-gone = OpenCode non offre più { $model }, quindi il tuo messaggio non è stato inviato. Trek non usa un altro modello se non lo scegli tu.
error-no-model-to-start-on = Nessuno dei modelli selezionati automaticamente da Trek è disponibile su OpenCode. Scegli un modello per questo thread e invia di nuovo il messaggio.
error-free-model-refused = OpenCode non è passato a { $model } ({ $why }), quindi il tuo messaggio non è stato inviato. Trek non usa un altro modello se non lo scegli tu.
notice-sent-again = Trek ha inviato di nuovo il tuo messaggio: { $agent } lo ha annullato insieme al passaggio in corso e potrebbe averlo già visto una volta.
notice-message-not-taken = Un messaggio inviato durante il turno non è stato accettato: { $why }
notice-and = { $first } e { $last }

## Claude Code

notice-claude-not-taken = Claude Code non ha letto { $messages }. Invia di nuovo.
notice-claude-task-not-stopped = Claude Code non ha potuto interrompere l’attività in background: { $why }
notice-claude-change-refused = Claude Code non ha applicato la modifica: { $why }
error-claude-no-reason = non ha detto perché
error-claude-rejected = Claude Code ha rifiutato la modifica.
# { $model }: a model's name, "Opus 5". The row has Retry with another model under it.
error-claude-model = Claude Code non può eseguire { $model } con il tuo account. Potrebbe essere stato ritirato, oppure il tuo piano potrebbe non includerlo. Il tuo messaggio è ancora qui: riprova con un altro modello.

## Codex

error-codex-not-sent = Non inviato a Codex: { $messages }
notice-codex-unread = Turno interrotto prima che Codex leggesse: { $messages }
notice-codex-sub-agent-finished = Il subagente aveva finito prima di ricevere il tuo messaggio.
notice-codex-command-no-terminal = Codex non ha potuto interrompere il comando in background: nessun terminale lo stava eseguendo
notice-codex-command-not-stopped = Codex non ha potuto interrompere il comando in background: { $why }
notice-codex-sub-agent-not-stopped = Codex non ha potuto interrompere il suo subagente: { $why }
notice-codex-sub-agent-not-told = Codex non ha potuto passare il tuo messaggio al suo subagente: { $why }
notice-codex-ran = Codex ha eseguito `{ $command }` nella sua sandbox senza chiedere, quindi non è stato possibile applicare prima { $rule }.
notice-codex-ran-stopped = Codex ha eseguito `{ $command }` nella sua sandbox senza chiedere, quindi non è stato possibile applicare { $rule }. Trek ha interrotto il turno.
notice-rule-yours = la tua regola ({ $rule })
notice-codex-sandbox-setup = La sandbox di Codex per Windows va configurata una volta, altrimenti i suoi comandi falliscono prima di partire. Esegui codex in un terminale e accetta la configurazione della sandbox che ti propone («{ notice-codex-set-up }» lo fa in quello di Trek), oppure imposta l’accesso di questo thread su Accesso completo.
notice-codex-set-up = Configura nel terminale

## OpenCode's two versions on one history

notice-opencode-shared = Ora OpenCode 1.x e 2 tengono le sessioni in un solo opencode.db: Trek ha aggiunto le tabelle di 1.x a quello creato da OpenCode 2, così 1.x lo riapre, anche in un terminale. Una copia precedente è in { $path }.
notice-opencode-moved-in = { $count ->
    [one] La sessione che 1.x teneva in opencode-1x.db è stata spostata lì.
   *[other] Le { $count } sessioni che 1.x teneva in opencode-1x.db sono state spostate lì.
}
notice-opencode-merged = { $count ->
    [one] La sessione che OpenCode 1.x teneva in opencode-1x.db è stata spostata
   *[other] Le { $count } sessioni che OpenCode 1.x teneva in opencode-1x.db sono state spostate
} in opencode.db. Una copia precedente di opencode.db è in { $path }.
notice-opencode-refused = OpenCode 1.x tiene le sue sessioni in opencode-1x.db: Trek non ha potuto aggiungere le tabelle di 1.x all’opencode.db creato da OpenCode 2 ({ $why }). Trek mostra le sessioni di entrambi. In un terminale, a 1.x serve OPENCODE_DB=opencode-1x.db.
error-opencode-made-by-2 = OpenCode 1.x non può aprire la cronologia iniziata da OpenCode 2 («{ $error }»). Usa OpenCode 2, oppure fai puntare OPENCODE_DB a un database solo per 1.x. Se OPENCODE_DB non è impostata, Trek rende opencode.db leggibile da entrambi.

## Models Trek runs itself: keys and the provider's answers

error-key-locked = La chiave di { $provider } che hai salvato è bloccata: l’ha salvata una copia precedente di Trek e macOS la fa leggere solo a quella. Apri Impostazioni → { settings-page-models } per consentire l’accesso o incollarla di nuovo.
error-no-key = Nessuna chiave API per { $provider }. Aggiungine una in Impostazioni → { settings-page-models }.
error-no-model = Prima scegli un modello
error-key-refused = Controlla la chiave in Impostazioni → { settings-page-models }, oppure incollane una nuova se è stata revocata.
error-unreachable-host = Impossibile raggiungere { $host }. Controlla la connessione a internet
error-unreachable = Impossibile raggiungere il provider: { $why }
error-server-down = Nessuna risposta da { $address }. Il server è in esecuzione?
error-headers-timeout = Nessun header di risposta dopo { $seconds } secondi
error-connection-dropped = La connessione è caduta mentre arrivava la risposta: { $why }
error-connection-closed = La connessione si è chiusa prima della fine della risposta
error-provider-silent = Il provider non ha inviato nulla per { $seconds } secondi
error-provider-reported = Il provider ha segnalato un errore
error-content-filter = Il filtro dei contenuti del provider ha bloccato questa risposta.
error-declined = Il controllo di sicurezza di Claude ha fermato questa risposta{ $about ->
    [cyber] , in base alle sue regole sulla sicurezza informatica
    [cryptanalysis] , in base alle sue regole sulla crittoanalisi
    [bio] , in base alle sue regole sulla biologia
    [frontier_llm] , in base alle sue regole sulla creazione di grandi modelli di IA
   *[other] {""}
}. Può fermare anche richieste innocue: riformula la richiesta o scegli un altro modello.
error-declined-reasoning = Il controllo di sicurezza di Claude ha fermato questa risposta: ha letto la richiesta come se chiedesse, parola per parola, il ragionamento privato del modello. Chiedi invece una breve spiegazione.
error-answer-unfit = La risposta del modello non rispettava il formato richiesto
error-declined-again = Il controllo ha bloccato anche la risposta precedente. Il lavoro già svolto resta nella conversazione e potrebbe causare un altro blocco. Puoi proseguire con un altro modello.
notice-declined-asked-again = Il controllo di sicurezza di Claude ha bloccato anche questa risposta. Trek riprova dopo aver escluso dalla conversazione il messaggio bloccato in precedenza.
notice-model-fell-back = Il controllo di sicurezza di { $from } ha fermato la sua risposta, quindi ora risponde { $to }.
notice-another-model = un altro modello
notice-trying-again = { $error }. Nuovo tentativo tra { $seconds } secondi ({ $attempt } di { $attempts }).
notice-no-tools = Questo modello può rispondere solo con testo perché non supporta i tool.
notice-no-tools-vllm = Questo server non è configurato per i tool, quindi il modello può rispondere solo a parole. Con vLLM, avvialo con --enable-auto-tool-choice e --tool-call-parser.
notice-no-tools-llama = Questo server non è configurato per i tool, quindi il modello può rispondere solo a parole. Con llama.cpp, avvialo con --jinja.

## Models Trek runs itself: how an answer goes

notice-nothing-to-compact = Non c’è ancora nulla da compattare: prima invia un messaggio.
error-compact-failed = Impossibile compattare: { $why }. La conversazione è rimasta com’era.
error-no-notes = il modello non ha scritto appunti
error-notes-cut = gli appunti del modello sono stati troncati
error-context-too-full = il contesto è troppo pieno per riassumerlo
notice-fresh-context = { $why }, quindi questa risposta continua in un nuovo contesto.
notice-fresh-context-searchable = { $why }, quindi questa risposta continua in un nuovo contesto: la conversazione precedente resta consultabile nella trascrizione.
notice-context-refused = Il provider ha rifiutato la conversazione così com’era
notice-context-full = Il contesto era quasi pieno ({ $percent }%)
notice-max-rounds = Fermato dopo { $rounds } cicli di chiamate ai tool in una sola risposta. Invia un messaggio e riprenderà da dove si è interrotto.
notice-stuck = Fermato: il modello ripeteva le stesse chiamate e otteneva gli stessi risultati.
error-keeps-hitting-limit = Il modello continua a raggiungere il limite di output, quindi la risposta si è fermata qui.
notice-asked-to-check = Il modello ha detto di aver finito, ma { $files }, quindi Trek gli ha chiesto di controllare.
notice-file-empty = { $path } è vuoto
notice-file-missing = { $path } non c’è ancora
notice-empty-more-room = Il modello ha speso i suoi { $sent } token di output nel ragionamento e non ha scritto nulla, quindi Trek ripete la richiesta con spazio per { $raised }.
notice-empty-less-effort = Il modello non ha scritto nulla, quindi Trek ripete la richiesta con { $effort }.
notice-empty-nudge = Il modello non ha scritto nulla neanche stavolta, quindi Trek ripete la richiesta e gli dice di rispondere.
notice-effort = { $effort ->
    [off] il ragionamento disattivato
    [minimal] un livello di ragionamento minimo
    [low] un livello di ragionamento basso
    [medium] un livello di ragionamento medio
    [high] un livello di ragionamento alto
    [xhigh] un livello di ragionamento molto alto
   *[max] il livello di ragionamento massimo
}
error-empty-no-credit = Il modello ha speso nel ragionamento tutto l’output coperto dal tuo credito { $provider } ({ $tokens } token) e non ha scritto nulla{ $tried }. Aggiungi credito o scegli un livello di ragionamento più basso.
error-empty-output-limit = Il modello ha usato tutto il suo limite di output nel ragionamento e non ha scritto nulla{ $tried }. Prova un livello di ragionamento più basso o un altro modello.
error-empty = Il modello ha restituito una risposta vuota{ $tried }.
notice-even-with = , anche con { $tried }
notice-tried-room = più spazio per rispondere
notice-tried-nudge = un invito a rispondere

error-endpoint-removed = L’endpoint di questo thread è stato rimosso. Per continuare, scegli un altro modello dal menu dei modelli.
error-endpoint-certificate-own = { $place } non offre una connessione sicura che Trek considera attendibile. Sulla tua rete va bene anche http://.
error-endpoint-certificate = Questo computer non considera attendibile il certificato di { $place }, quindi Trek non ha inviato nulla.
error-endpoint-timeout-own = Nessuna risposta da { $place }. Verifica che il computer sia acceso, che sia sulla tua rete e che il firewall consenta la connessione.
error-endpoint-timeout = { $place } non ha risposto in tempo. Riprova o controlla l’indirizzo.
error-endpoint-nothing-answers = Nessuna risposta da { $place }. Il server è in esecuzione e accetta connessioni anche da altri computer?
error-endpoint-not-connected = { $place } non ha accettato la connessione. Controlla l’indirizzo e la porta.
error-endpoint-unreachable = Impossibile raggiungere { $place }: { $error }
error-endpoint-wants-key = { $name } richiede una chiave. Aggiungi quella con cui è stato configurato in Impostazioni → Modelli.
error-endpoint-key-refused = { $name } ha rifiutato questa chiave. Controllala in Impostazioni → Modelli.
error-endpoint-no-model = { $name } non ha un modello chiamato { $model }. Scegline uno dal suo elenco nel menu dei modelli o scrivine l’ID in Impostazioni → Modelli.
error-endpoint-no-chat = { $name } non ha un endpoint per la chat in { $url }. L’indirizzo è l’URL di base dell’API? Di solito finisce con /v1.
error-endpoint-moved = { $name } reindirizza questo indirizzo a { $place }. L’indirizzo di un endpoint non si può cambiare: aggiungi un nuovo endpoint con quell’indirizzo.
error-endpoint-moved-elsewhere = un’altra destinazione
error-endpoint-not-a-reply = { $name } ha restituito dati inattesi che iniziano con «{ $start }». Verifica l’URL di base dell’API. Di solito termina con /v1.
error-endpoint-empty-reply = { $name } ha restituito una risposta vuota. Verifica l’URL di base dell’API. Di solito termina con /v1.

# Sending a thread, or a test, to the phone as a notification.
push-turn-on-first = Prima attiva le notifiche sul telefono: il thread arriva come una notifica, che lo apre quando la tocchi.
push-thread-sent = Inviato al telefono. Tocca la notifica per aprire lì il thread.
push-thread-not-sent = Impossibile inviarlo al telefono
push-test-sent = Inviato. Dovrebbe arrivare sul telefono a momenti.
push-test-not-sent = Impossibile inviarlo
# $failed is `push-thread-not-sent` or `push-test-not-sent`.
push-failed-why = { $failed }: { $error }
push-failed-no-phone = { $failed }: nessun telefono riceve ancora le notifiche
