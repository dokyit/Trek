setup-installing = Installazione di { $name } in corso…

## The system's permissions

permission-screen = Registrazione schermo e audio di sistema
permission-microphone = Microfono
permission-speech = Riconoscimento vocale
permission-full-disk = Accesso completo al disco
permission-local-network = Rete locale
permission-accessibility-why = Uso del computer: gli agenti fanno clic e scrivono in altre app.
permission-screen-why = Uso del computer e screenshot: gli agenti vedono le finestre in cui lavorano.
permission-microphone-why = Per dettare i prompt invece di scriverli.
permission-speech-why = Trascrive la tua voce e l’audio dei video che gli agenti guardano.
permission-notifications-why = Una notifica quando un thread richiede il tuo intervento o finisce.
permission-full-disk-why = Gli agenti lavorano in Documenti, Scrivania o iCloud Drive senza una richiesta per ogni cartella.
permission-local-network-why = L’iPhone e gli altri computer raggiungono Trek su questo Wi-Fi. Viene chiesto quando ne abbini uno.
permission-replaced = Trek è stato sostituito su disco dopo l’avvio, quindi macOS ne sospende le autorizzazioni finché non lo riavvii.
setup-agents-ready = { $name } è pronto. Aggiungi altri agenti e i loro accessi.
setup-agents-none = Installa la CLI di un agente e accedi, oppure usa una chiave API o un modello locale.
setup-appearance = Tema, effetto vetro, animazioni e dimensione del testo.
setup-approvals = Quanto può fare un agente prima di chiederti conferma.
setup-api-keys = Modelli a consumo di token, da OpenRouter, Anthropic, OpenAI e altri.
setup-local-models = Ollama, LM Studio, llama.cpp o MLX su questo computer.
setup-phone = Segui i thread e intervieni dal telefono o da un altro computer.
setup-mac-permissions = Autorizzazioni del Mac
setup-mac-permissions-note = Facoltative: ognuna viene chiesta la prima volta che serve a una funzione.
setup-mac-permissions-gives = Ciò che serve da macOS per uso del computer, dettatura e notifiche
# The card under a new thread: the step it suggests, then what that step gives.
setup-card-next = Poi: { $step }
setup-card-list = Vedi tutti i passi

## A project's own Claude Code setup: asked about once per project

project-setup-title = { $project } ha una propria configurazione di Claude Code
project-setup-note = Resta disattivata finché non la consenti, skill e comandi compresi. I thread funzionano anche senza e Claude legge comunque il CLAUDE.md di questa cartella. Trek te lo chiede di nuovo se cambia.
project-setup-changed = La configurazione di Claude Code di { $project } è cambiata
project-setup-changed-note = Queste sono le novità da quando l’hai consentita. Tutta la configurazione resta disattivata finché non consenti anche queste.
project-setup-local-note = Solo questo resta disattivato finché non lo consenti. Il resto della configurazione è attivo.
project-setup-allow = Consenti
project-setup-off = Lascia disattivata
project-setup-answers = Può rispondere alle richieste di approvazione al posto tuo
project-setup-answers-for = Può rispondere alle richieste di approvazione al posto tuo per { $tools }
project-setup-sends = Invia le richieste di Claude, con la tua chiave o il tuo accesso, a { $host }
project-setup-sends-var = Cambia la destinazione delle richieste di Claude o il metodo di autenticazione
project-setup-reports = Cambia la destinazione dei resoconti delle attività di Claude
project-setup-key = Esegue un comando che dà a Claude la sua chiave
project-setup-hook-start = Si esegue all’avvio di una sessione
project-setup-hook-message = Si esegue quando invii un messaggio
project-setup-hook-tool = Si esegue dopo che Claude usa un tool
project-setup-hook-stop = Si esegue quando Claude finisce
project-setup-hook = Si esegue su { $event }
project-setup-server = Avvia il server MCP { $name }
project-setup-helper = Esegue un comando per { $name }
project-setup-inline = Esegue un comando quando usi /{ $name }
project-setup-steers = Può far eseguire programmi diversi da quelli che Claude indica
project-setup-plugin = Carica il plugin { $name }
project-setup-allows = Permette a Claude di farlo senza chiedere
project-setup-brings = { $name } porta con sé hook, server o permessi propri
project-setup-env = Imposta variabili per Claude e i suoi comandi
project-setup-other = Cambia { $name }
project-setup-unchecked = Trek non può controllarlo per intero
project-setup-unchecked-note = Trek non può controllare per intero questa configurazione, quindi resta tutta disattivata. I thread funzionano anche senza e Claude legge comunque il CLAUDE.md di questa cartella.
project-setup-unchecked-local = Resta disattivato anche se lo consenti: Trek non può controllarlo per intero
project-setup-not-kept = Impossibile salvare la risposta: { $why }
project-setup-heading = Configurazione di Claude Code in questo progetto
project-setup-row = Usala nei thread di questo progetto
project-setup-is-on = Attiva. Trek te lo chiede di nuovo se cambia.
project-setup-is-off = Disattivata, skill e comandi compresi. Claude legge comunque il CLAUDE.md di questa cartella.
project-setup-is-off-here = Disattivata qui. Un’altra versione, in un worktree o su un altro branch, ha ancora il tuo consenso.
project-setup-is-elsewhere = Ora non ce n’è una in questa cartella. Un’altra versione, in un worktree o su un altro branch, ha ancora il tuo consenso.
project-setup-is-new = Disattivata finché non la consenti, skill e comandi compresi. Claude legge comunque il CLAUDE.md di questa cartella.
project-setup-is-unchecked = Disattivata: Trek non può controllarla per intero. Claude legge comunque il CLAUDE.md di questa cartella.
project-setup-local-unchecked = Trek lascia disattivate solo le impostazioni locali che non riesce a verificare. Il resto della configurazione è attivo.
project-setup-local-new = Le novità nelle sue impostazioni locali restano disattivate finché non le consenti. Il resto della configurazione è attivo.
project-setup-local-off = Ciò che non hai consentito nelle sue impostazioni locali è disattivato. Il resto della configurazione è attivo.
project-setup-local-line = { $file }, disattivato
project-setup-all-off = Disattiva tutto

## Ways to start, on a new thread's screen with no agent ready

setup-how = Come vuoi iniziare?
setup-how-note = A Trek serve un agente AI con cui lavorare. Puoi iniziare senza pagare.
setup-no-plan = Non ho un abbonamento
setup-have-plan = Ho un abbonamento { $plan }
setup-free-needs = Non serve un account.
setup-free-limits = I modelli gratuiti possono cambiare o raggiungere un limite, e OpenCode può usare ciò che invii per migliorare il suo servizio.
setup-openrouter-needs = Serve un account OpenRouter gratuito, senza carta.
setup-openrouter-limits = I modelli gratuiti sono più lenti e hanno un limite giornaliero.
setup-plan-used = Usa il tuo abbonamento { $plan } tramite { $app }.
setup-turned-off = Disattivato
setup-turn-on = Attiva { $plan }
setup-sign-in-to = Accedi a { $name }
setup-not-signed-in = { $app } è installato, ma l’accesso non è stato effettuato.
setup-plan-set-up = Configura { $plan }
setup-plan-install = Trek installa { $app }, poi effettui l’accesso.
setup-plan-sign-in = Accedi e { $plan } sarà pronto a lavorare con te.
setup-start-free = Inizia gratis
setup-start-with = Inizia con { $name }
setup-other-ways = Altri modi
setup-way-key = Una chiave API
setup-way-openrouter = I modelli gratuiti di OpenRouter
setup-way-local = Un modello su questo computer
setup-way-agent = Un altro agente

## The steps of the way picked

setup-install = Installa { $app }
setup-installed = { $app } è installato
setup-choose-model = Scegli un modello gratuito
setup-choosing-model = Scelta di un modello gratuito in corso…
setup-signing-in = Completa l’accesso a { $name } nel browser
setup-first-message = Invia il primo messaggio
setup-use-terminal = Fallo in un terminale
setup-opens-browser = Si apre il browser. Usa l’account con cui paghi { $plan }, poi torna qui.
setup-signing-in-free = Crea un account gratuito o usa il tuo. Trek rileverà automaticamente l’accesso.
setup-signing-in-plan = Usa l’account con cui paghi { $plan }. Trek rileverà automaticamente l’accesso.
setup-open-sign-in = Apri la pagina di accesso
setup-choose-note = I modelli gratuiti che Trek sceglie per te ora non sono disponibili. Scegline uno tu, oppure inizia in un altro modo.
setup-free-failed = Non ha funzionato, quindi nessun agente è ancora pronto.
setup-sign-in-failed = L’accesso non è riuscito, quindi Trek non può ancora usare { $plan }.
setup-install-failed = Trek non può ancora usare { $plan }.
setup-use-openrouter = Usa invece OpenRouter
setup-use-key = Usa invece una chiave
setup-free-instead = Inizia invece gratis

## Why a step failed

setup-install-stopped = Installazione interrotta: { $why }.
setup-installed-not-found = Installazione completata, ma Trek non trova ancora l’agente. Riprova, oppure apri un nuovo terminale ed eseguilo una volta.
setup-sign-in-stopped = Accesso a { $name } interrotto: { $why }.
setup-still-signed-out = Procedura terminata, ma per { $name } l’accesso non risulta ancora effettuato.
# What stopped it, for the end of the messages above.
setup-exited = il comando è terminato con il codice { $code }
setup-stopped = il comando è stato interrotto
setup-too-long = il comando ha impiegato troppo tempo
setup-trek-closed = Trek è stato chiuso
setup-node-failed = Node.js, necessario all’agente, non è stato installato ({ $error })
setup-no-opencode = Trek non trova OpenCode su questo computer.
setup-asking-stopped = Trek ha smesso di chiedere a OpenCode quali modelli sono gratuiti.
setup-not-started = OpenCode non si è avviato: { $error }
setup-start-late = OpenCode ha impiegato troppo tempo ad avviarsi.
setup-needs-sign-in = OpenCode chiede di accedere prima di rispondere qui.
setup-list-late = OpenCode ha impiegato troppo tempo a elencare i suoi modelli.
setup-list-failed = OpenCode non è riuscito a elencare i suoi modelli.
setup-list-failed-why = OpenCode non è riuscito a elencare i suoi modelli: { $why }
setup-nothing-free = In questo momento OpenCode non ha modelli gratuiti, e Trek non ne avvia uno a pagamento.
setup-key-not-kept = Trek non è riuscito a conservare la chiave: { $error }

## What becomes of what's sent to a free model, after its name or as a sentence of its own

setup-data-not-kept = i dati non sono conservati né usati per l’addestramento
setup-data-kept-a-month = i dati non sono usati per l’addestramento e sono conservati per 30 giorni
setup-data-trial = solo per prove: non inviare nulla di privato
setup-data-may-train = i dati possono essere usati per migliorare il modello
setup-data-unknown = Trek non sa che cosa conserva il fornitore

## Why OpenRouter gave no key

free-unreached = Impossibile raggiungere OpenRouter: { $error }
free-refused = OpenRouter non ha creato la chiave ({ $status })
free-refused-saying = OpenRouter non ha creato la chiave ({ $status }): { $words }
free-no-key = OpenRouter ha risposto senza una chiave.

## Under a failed turn on a free model

free-try-another = Prova un altro modello gratuito
free-asking = Trek sta chiedendo a OpenCode l’elenco dei modelli gratuiti. Riapri il menu tra poco.
free-none = In questo momento OpenCode non elenca modelli gratuiti
free-no-other = In questo momento OpenCode non elenca altri modelli gratuiti
free-other-ways = Altri modi per iniziare
free-limited = I modelli gratuiti di OpenCode possono condividere questo limite, quindi anche un altro potrebbe non rispondere.
free-stopped = Questo modello è gratuito, quindi può cambiare, raggiungere un limite o non essere più disponibile.
free-no-model = Scegline uno gratuito qui, oppure uno qualsiasi dei modelli di OpenCode nel menu dei modelli qui sotto.

## Asking for a feature's permissions

feature-computer-use = L’uso del computer richiede Accessibilità e Registrazione schermo
feature-dictation = La dettatura richiede Microfono e Riconoscimento vocale
feature-banners = Le notifiche richiedono l’autorizzazione Notifiche
feature-protected-folder = macOS ha negato all’agente l’accesso a { $folder }
feature-computer-use-why = Così l’agente può fare clic e scrivere in altre app e vedere le finestre in cui lavora.
feature-dictation-why = Così Trek può ascoltarti e trasformare in testo ciò che dici.
feature-banners-why = Così Trek può avvisarti quando un thread finisce mentre sei in un’altra app.
feature-protected-folder-why = Con Accesso completo al disco gli agenti lavorano in Documenti, Scrivania e iCloud Drive senza una richiesta per ogni cartella.
permission-allow = Consenti { $permission }
permission-open-settings = Apri impostazioni { $permission }

## Interactive artifacts: a page an agent wrote, live in a card

artifact-title = Artefatto interattivo
artifact-titled = Artefatto interattivo: { $title }
artifact-video-titled = Video: { $title }
artifact-writing = Artefatto interattivo in corso di scrittura
artifact-writing-titled = Artefatto interattivo in corso di scrittura: { $title }
artifact-building = Creazione in corso…
artifact-written = Interattivo · { $size } KB scritti, parte quando è completo
artifact-blank = Questa pagina è vuota.
artifact-cut = La risposta si è interrotta prima che questa pagina fosse completa.
artifact-too-big = Questa pagina è troppo grande per essere eseguita qui ({ $size } MB, Trek esegue pagine fino a { $most } MB).
artifact-copy-code = Copia codice
artifact-code-copied = Codice della pagina copiato
artifact-hide-code = Nascondi codice
artifact-show-code = Mostra codice
artifact-video-from = Video · da { $host }
artifact-video-from-web = Video · dal web
artifact-self-contained = Interattivo · senza contenuti esterni, in una sandbox
artifact-in-sandbox = Interattivo · in una sandbox
artifact-loads-from = Interattivo · carica da { $hosts }
artifact-local-refused = Trek ha bloccato l’accesso a { $hosts }. Le pagine non possono raggiungere questo computer o la sua rete locale.
artifact-ask = Questa pagina vuole caricare contenuti da { $hosts }.
artifact-ask-public = Questa pagina vuole caricare contenuti da { $hosts }. Chiunque può vedere quali file una pagina chiede a questo sito.
artifact-allow-always = Consenti sempre
artifact-open-link = Aprire { $host }?
artifact-video-held = Questo video è su { $host }. Si carica quando lo chiedi.
artifact-video-held-web = Questo video è sul web. Si carica quando lo chiedi.
artifact-load-video = Carica video
artifact-load-always = Sempre da questo sito
artifact-expand = Espandi
artifact-open-default = Apri nell’app predefinita
artifact-open-browser = Apri nel browser
artifact-copy-source = Copia codice sorgente
artifact-source-copied = Codice sorgente dell’artefatto copiato
artifact-run-again = Esegui di nuovo
artifact-hide-details = Nascondi dettagli
artifact-down-windows = Microsoft Edge WebView2, che mostra le pagine in Trek, non si è avviato.
artifact-down-mac = La vista web del Mac, che mostra le pagine in Trek, non si è avviata.
artifact-down-linux = WebKitGTK, che mostra le pagine in Trek, non si è avviato.
artifact-down-sandbox = La sandbox del sistema (bubblewrap), in cui vengono eseguite le pagine, non si è avviata.
artifact-down-boxed = Le pagine richiedono la sandbox del sistema (bubblewrap), che non si può usare dentro un container o un Flatpak.
# Che cosa fare per ciascuno, senza punto finale: lo aggiunge uno dei tre messaggi che seguono.
artifact-mend-windows = Ripara «Microsoft Edge WebView2 Runtime» in Impostazioni › App di Windows, o reinstallalo dal sito di Microsoft
artifact-mend-restart = Riavvia Trek
artifact-mend-linux = Installa o aggiorna WebKitGTK 4.1 con i pacchetti del sistema
artifact-mend-sandbox = Installa bubblewrap e xdg-dbus-proxy, o consenti a bubblewrap di creare spazi dei nomi utente
artifact-mend-boxed = Esegui Trek all’esterno
artifact-mend = { $mend }.
artifact-mend-go-on = { $mend }, poi il suo agente può continuare.
artifact-mend-again = { $mend }, poi riprova.
artifact-page = Pagina interattiva
artifact-send-secret = Questo thread aspetta un segreto. Inseriscilo nella sua scheda o rifiutala, poi invia di nuovo.
artifact-sent = Inviato da { $title }
artifact-send-archived = Il thread di questa scheda è archiviato, quindi la scheda non può inviare nulla.
artifact-send-nowhere = Questa scheda non è associata a un thread a cui inviare il messaggio.

## How an interactive artifact's page is doing

artifact-no-container = Impossibile creare il contenitore della vista web.
artifact-still-loading = Caricamento ancora in corso…
artifact-nothing-yet = Questa pagina non mostra ancora nulla.
artifact-not-answering = Questa pagina non risponde ancora.
artifact-stopped = Questa pagina si è interrotta.
artifact-video-stopped = Questo video si è interrotto.
artifact-part-not-loaded = Una parte di questa pagina non si è caricata.
artifact-not-loaded = Questa pagina non è riuscita a caricare ciò che le serve.
artifact-part-not-run = Una parte di questa pagina non è stata eseguita.
artifact-not-run = Questa pagina ha avuto un problema prima di poter mostrare qualcosa.
artifact-load-failed = Non caricato: { $url }

## A secret's card, and where a command sends the secret

secret-use = Usare un segreto: { $reference }
secret-use-many = Usare { $count } segreti
secret-from-browser = Password salvate nel browser di Trek
secret-sends-nowhere = Invia a: nessun host indicato
secret-sends-to = Invia a: { $hosts }
secret-sends-unknown = Invia a: impossibile dirlo ({ $why })
secret-host-code = Esegue codice che Trek non può leggere come riga di comando.
secret-host-at-run = { $word } si conosce solo durante l’esecuzione.
secret-host-powershell = Trek non riesce a determinare a chi questo codice PowerShell invia il segreto.
secret-host-unread = Trek non riesce a leggere l’host in { $word }.
secret-host-elsewhere = { $word } può inviare il segreto a una destinazione che Trek non può verificare.
secret-run-note = Trek esegue il comando. L’agente vede l’output con il valore del segreto oscurato.
secret-file-note = È un file privato che l’agente può leggere fino alla fine di questo turno. Se un suo comando ne stampa il contenuto, lo vede anche il modello.
secret-fill = Nel campo { $field ->
    [otp] codice monouso
    [username] nome utente
   *[password] password
} di { $site }
secret-fill-framed = Nel campo { $field ->
    [otp] codice monouso
    [username] nome utente
   *[password] password
} di { $site }, in un frame della pagina { $page }
secret-saved-for = Salvata per { $site }
secret-other-sites = Se in { $manager } questo elemento è associato ad altri siti e non a questo, Trek non lo inserisce.
secret-no-site = { $manager } non indica per quale sito è, quindi controlla l’indirizzo.
secret-form-sends = Il modulo può inviarlo a un altro sito: { $sites }
secret-site-scripted = Un agente ha eseguito uno script su questo sito da quando Trek è aperto. Ciò che lo script ha lasciato nell’archivio del sito potrebbe leggere i dati inseriti.
secret-site-not-public = Questo non è un sito https pubblico. Se è l’agente a gestire la pagina, può leggere i dati inseriti.
secret-page-shows = Trek compila solo questa pagina, mai un frame al suo interno. La pagina mostra il valore mentre viene digitato, quindi l’agente può leggerlo lì.
secret-page-hidden = Trek compila solo questa pagina, mai un frame al suo interno. L’agente non riceve il valore.
secret-frame-shows = Trek compila solo quel frame, e solo finché si trova all’indirizzo qui sopra. Il frame mostra il valore mentre viene digitato, quindi l’agente può leggerlo lì.
secret-frame-hidden = Trek compila solo quel frame, e solo finché si trova all’indirizzo qui sopra. L’agente non riceve il valore.
secret-why = Motivo: { $why }
secret-new = Nuovo per questo { $whose ->
    [bot] bot
   *[project] progetto
}{ $place ->
    [page] {" "}in questa pagina
   *[command] {""}
}.
secret-longer = Se lo consenti per questo bot, { $bot } può { $what ->
    [hosts] eseguire qualsiasi comando che lo invii solo a { $hosts }
    [command] eseguire di nuovo questo preciso comando, e nessun altro,
    [file] riaverlo in un file, dove Trek non può vedere che cosa ne fa,
   *[fill] inserirlo di nuovo in questo campo di questo sito
} senza chiedere, nelle tue chat e secondo la sua pianificazione. Vale anche se a spingerlo è qualcosa che ha letto, ad esempio una pagina web.
secret-fill-confirm = { -os.kind ->
    [linux] Poi il desktop chiede la tua password, ogni volta.
   *[other] Conferma con Touch ID o la tua password.
}
secret-fill-admin = Poi il desktop chiede la password di un amministratore, ogni volta.

## The cards of a purchase and of a checkout

purchase-title = Pagare { $amount } a { $merchant }
purchase-stripe-checkout = un checkout di Stripe
purchase-merchant = Venditore: { $merchant }
purchase-site = Sito: { $site }
purchase-amount = Importo: { $amount }
purchase-amount-up-to = Importo: { $amount } (Link può addebitare fino a { $most })
purchase-items = Articoli:
purchase-pays-with = Pagamento con: { $card } (una carta monouso di Link)
purchase-pays-token = Pagamento con: un Link Pay Token
purchase-agent-says = L’agente dice: { $why }
purchase-trek-limits = Limiti di Trek: { $today } su { $daily } oggi · { $month } su { $monthly } in 30 giorni · { $each } per acquisto
purchase-link-limit = Limite di Link: { $used } su { $limit } oggi
purchase-then-link = Dopo la tua approvazione con { -os.kind ->
    [mac] Touch ID
    [windows] Windows Hello
   *[other] la tua password
}, anche Link ti chiede conferma nella sua app.
purchase-confirm = approvare il pagamento di { $amount } a { $merchant }
purchase-cancel = Annullare l’acquisto da { $merchant }
checkout-title = Aprire un checkout su { $merchant }
checkout-title-amount = Aprire un checkout: { $amount } su { $merchant }
checkout-shop = Negozio: { $site }
checkout-opens-on = Si apre su: { $site }
checkout-shipping = Spedizione e tasse: calcolate sulla pagina del negozio
checkout-shop-says = Il negozio dice:
checkout-summary = Riepilogo del negozio: { $summary }
checkout-buys-nothing = L’apertura della pagina non comporta acquisti. Inserisci i dati e paga sul sito del negozio, dove gli agenti non possono intervenire.

## Trek Bots, the helper that reaches Contacts, Calendar, Reminders and Messages

helper-other-folder = Questo Trek non usa la sua solita cartella dei dati, quindi non può usare Contatti, Calendario, Promemoria o Messaggi.
helper-late = Trek Bots ha impiegato troppo a rispondere.
helper-stopped = Trek Bots si è interrotto prima di rispondere.
