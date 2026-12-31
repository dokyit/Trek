bot-muse-connecting = Connessione in corso…
bot-look-again = Cerca di nuovo
bot-study-folder-failed = Impossibile preparare la cartella di studio: { $error }

bot-cv-paste = Incolla
bot-error-unreachable = Impossibile raggiungerlo: { $why }
bot-pause = Metti in pausa
bot-is-paused = { $bot } è in pausa.

## The platforms a bot can live on

bot-platform-trek = Scegli un agente o un modello di Trek, assegnagli un ruolo e dagli istruzioni permanenti. Puoi anche pianificarne l’esecuzione.
bot-platform-telegram = Raggiungi uno dei tuoi bot di Trek da Telegram: gli scrivi dal telefono, lui lavora su questo computer e ti risponde lì.
bot-platform-openai = Dai istruzioni a un modello e usa la tua chiave API di OpenAI. OpenAI conserva la conversazione.
bot-platform-xai = Dai istruzioni a un modello Grok e usa la tua chiave API di xAI. xAI conserva la conversazione.
bot-platform-manus = Scambia messaggi con i tuoi agenti Manus usando una chiave API di Manus.
bot-platform-grok = Avvia da Trek una routine di Grok Bot con il suo webhook. Con le risposte attive, la risposta torna qui.
bot-platform-mausbot = Autorizza Trek in MausBot per scambiare messaggi con i bot di MausBot su questo computer.
bot-platform-muse = Il tuo Muse, con i suoi connettori, le approvazioni e i file. Accedi una volta, sulla sua pagina.
bot-platform-custom = Qualsiasi bot dietro un endpoint compatibile con OpenAI: il gateway di OpenClaw, la Model API di Meta, un server locale.
bot-credential-telegram = Token del bot da @BotFather
bot-credential-openai = Chiave API di OpenAI
bot-credential-xai = Chiave API di xAI
bot-credential-manus = Chiave API di Manus
bot-credential-grok = Chiave del webhook della routine
bot-credential-mausbot = Un accesso che consenti in MausBot
bot-credential-custom = Token bearer (facoltativo)
bot-endpoint-custom = URL di base (https://…/v1)
bot-endpoint-grok = URL «POST to» della routine
bot-pause-trek = La pausa ferma la sua pianificazione. Puoi comunque scrivergli.
bot-pause-manus = La pausa interrompe l’esecuzione in corso su Manus e la lettura dei messaggi da parte di Trek. Invia un messaggio per riprendere.
bot-pause-telegram = Durante la pausa Trek non legge i messaggi. Restano in attesa su Telegram finché non riattivi il bot.
bot-pause-mausbot = La pausa interrompe l’attività del bot in MausBot. Trek riprende a leggere i messaggi quando riattivi il bot.
bot-pause-other = Durante la pausa Trek non invia messaggi al bot e non ne legge le risposte.
bot-role-career = Carriera
bot-role-own = Personalizzato
## What a platform refused, or what went wrong with it

bot-error-credential = Le credenziali sono state rifiutate: { $why }
bot-error-limited = La piattaforma ha chiesto a Trek di aspettare { $seconds } s prima di riprovare.
bot-error-webhook = I messaggi di questo bot vanno a un webhook. «Prendi il controllo» li porta in Trek.
bot-error-conflict = Un altro programma sta leggendo i messaggi di questo bot, quindi arrivano a lui e non a Trek. Fermalo dove è in esecuzione, poi premi «Prendi il controllo».
bot-error-too-slow = ci ha messo troppo a rispondere
bot-error-no-connection = connessione non riuscita (controlla la rete)
bot-error-too-large = la risposta era troppo grande
bot-telegram-unknown-token = Telegram non conosce questo token. Copialo di nuovo da @BotFather.
bot-telegram-command-undescribed = «{ $line }» ha bisogno di una descrizione: scrivilo come `comando - che cosa fa`.
bot-telegram-command-refused = «/{ $cmd }» non è un comando accettato da Telegram: 1–32 lettere, cifre o _.
bot-telegram-command-length = /{ $cmd } ha bisogno di una descrizione di 256 caratteri al massimo.
bot-telegram-token-shape = Il token di un bot è simile a 123456789:AA… — copialo per intero da @BotFather.
bot-telegram-webhook = Ora i suoi messaggi vanno a un webhook. Dopo averlo aggiunto, «Prendi il controllo» li porta in Trek.
bot-telegram-no-chat = Scegli la chat in cui scrivere.
bot-telegram-file-size = Telegram accetta da un bot file fino a 50 MB.
bot-file-unread = Impossibile leggere il file: { $why }
bot-telegram-name-length = Telegram accetta nomi di 64 caratteri al massimo.
bot-pictures-only = Questo bot accetta immagini (PNG, JPEG, GIF, WebP). Gli altri file non vengono inviati.
bot-picture-size = L’immagine supera i 20 MB.
bot-picture-unread = Impossibile leggere l’immagine: { $why }
bot-account-key = Chiave API di { $platform }
bot-account-models = La chiave funziona ({ $count ->
    [one] 1 modello
   *[other] { $count } modelli
}). { $platform } non ha bot da importare: creane uno con un modello e istruzioni.
bot-no-such-model = Il modello «{ $model }» non è disponibile con questa chiave.
bot-manus-refused = Manus ha rifiutato la chiave.
bot-account-manus = Account Manus
bot-manus-no-agents = Questo account non ha ancora agenti: creane uno in Manus.
bot-manus-no-files = Trek non carica ancora file su Manus.
bot-manus-no-task = Trek non conosce l’attività principale di questo agente: importalo di nuovo.
bot-manus-held = Manus trattiene il messaggio finché il proprietario dell’attività non lo controlla.
bot-mausbot-closed = MausBot non è in esecuzione. Aprilo, poi riprova.
bot-mausbot-missing = MausBot non è su questo computer. Installalo da mausbot.com, aprilo, poi riprova.
bot-mausbot-old = Questa versione di MausBot non supporta l’accesso da Trek. Aggiorna MausBot e riprova.
bot-mausbot-ended = MausBot ha interrotto l’accesso prima che fosse consentito. Riprova.
bot-mausbot-denied = L’accesso è stato negato in MausBot.
bot-mausbot-signed-out = MausBot ha chiuso l’accesso di Trek. Connetti di nuovo MausBot (Nuovo bot › Connetti).
bot-mausbot-lost = Trek non sa dove si trova MausBot: connettilo di nuovo.
bot-mausbot-no-bot = MausBot non ha più questo bot.
bot-account-mausbot = MausBot su questo computer
bot-mausbot-no-bots = MausBot non ha ancora bot: creane uno in MausBot.
bot-mausbot-text-only = Trek invia a MausBot solo testo.
bot-custom-url = L’URL di base inizia con https:// (o http://localhost per un server su questo computer).
bot-custom-no-list = L’indirizzo ha risposto, ma non con un elenco di modelli ({ "{" }"data": […]{ "}" }): è l’URL di base dell’API?
bot-custom-no-models = Non elenca modelli: indica tu il modello dopo averlo aggiunto.
bot-custom-no-model = Imposta prima il modello di questo bot (Configura).
bot-custom-no-message = Il bot ha risposto senza un messaggio (manca choices[0].message.content).
bot-grok-url = Incolla l’URL «POST to» della routine: inizia con https://.
bot-grok-key = Incolla anche la chiave della routine.
bot-account-grok = Routine di Grok Bot
bot-grok-note = Bot salvato. Per verificarlo serve un’esecuzione, quindi la verifica avverrà la prima volta che premi «Esegui ora». Per ricevere qui le risposte, attivale nelle impostazioni del bot.
bot-grok-no-note = Scrivi la nota con cui eseguirlo.
bot-grok-refused = Grok Bot ha rifiutato la chiave della routine.
bot-grok-not-started = Grok Bot non ha avviato un’esecuzione (HTTP { $status })
bot-relay-address = Il relay è l’indirizzo https del tuo Worker, come https://trek-replies.<tu>.workers.dev.
bot-relay-https = Un relay su un altro computer richiede https, così le risposte non viaggiano in chiaro.
bot-relay-status = Il relay delle risposte ({ $relay }) ha risposto HTTP { $status }.
bot-relay-not-one = { $relay } non è un relay di risposte di Trek: configura il Worker descritto in docs/bot-replies.md.
## Muse's line to Trek, after "Can't reach it: "

bot-line-dropped = il collegamento è caduto
bot-line-quiet = dal collegamento non arriva più nulla
bot-line-closed = il Worker ha chiuso il collegamento
bot-muse-worker-refused = Il Worker non accetta ancora la chiave di Muse.
bot-muse-worker-status = Il Worker ha risposto HTTP { $status }.
bot-muse-worker-odd = La risposta non corrisponde a quella prevista per il Worker di Trek.
bot-muse-worker-silent = Non ha risposto.
## A bot's settings: what it may do

bot-rule-empty = Scrivi a cosa si applica la regola, ad esempio tool mcp__github__* o command git push
bot-access = Accesso
bot-access-note = Che cosa può fare { $bot }, qualunque sia l’impostazione del composer. Inviare messaggi o moduli, eliminare, spendere, condividere e modificare un calendario richiedono ogni volta la tua conferma, a qualsiasi livello. Un tool di cui Trek non riconosce lo scopo viene bloccato.
bot-access-changed-ok = Ho capito
bot-level-held-career = Un bot che può leggere la tua posta, il tuo CV o il tuo profilo chiede prima di ogni modifica e comando.
bot-level-held-mail = Un bot che può leggere la tua posta chiede prima di ogni modifica e comando.
bot-level-note = { $level } «{ palette-full }» non è disponibile per i bot.
bot-connection-had = Il bot aveva già accesso. Puoi ripristinarlo qui.
bot-connection-trek = Tool di Trek, con le proprie approvazioni
bot-connection-mail-account = { $account } · legge la posta e prepara bozze senza mai inviarle
bot-connection-mail = Legge la posta e prepara bozze senza mai inviarle
bot-connection-read = { $connection }: ogni chiamata viene prima controllata
bot-connection-account = { $account } · tramite Trek: ogni chiamata viene prima controllata
bot-connection-yours = Una tua connessione, tramite Trek: ogni chiamata viene prima controllata
bot-connection-every = Tutti gli account { $kind }
bot-connection-every-now = { $count ->
    [one] 1 account ora
   *[other] { $count } account ora
} e quelli che aggiungerai
bot-connection-every-later = Ora nessuno. Vale per quelli che aggiungerai
bot-connections-none = In Trek non è ancora attivo nessun tool né alcuna connessione (Impostazioni › { settings-page-connections }).
bot-connections-note = Nei thread dei bot non sono disponibili i subagenti né i connettori dell’agente, compresi quelli di claude.ai e quelli della sua configurazione MCP.
bot-rules = Regole solo per questo bot
bot-rules-note = Solo nei thread di questo bot, queste regole hanno la precedenza su quelle in Impostazioni › { settings-page-permissions }. «Nega» vale a ogni livello. «Consenti» non esonera dalla conferma per le azioni che la richiedono sempre.
bot-secrets = Segreti che può usare senza chiedere
bot-secrets-note = Nelle tue chat con lui e nelle esecuzioni pianificate. Nei gruppi, nei compiti dello staff, nei lavori chiesti da Muse e nelle chat in cui ha scritto un’app di chat o un plugin, Trek chiede ogni volta.
bot-phone-means = Tutto il tuo iPhone, senza chiederti prima: può aprire qualsiasi app, leggere i tuoi messaggi e inviare SMS
bot-tool-contacts = Contatti
bot-tool-calendar = Calendario
bot-tool-reminders = Promemoria
bot-tool-feeds = Feed di calendario
bot-tool-cv = CV e bozze
## What changed for a bot from before access was its own

bot-access-moved = Ora ogni bot ha permessi propri. Per questo bot è cambiato quanto segue: { $lost }. Puoi regolare i permessi nelle impostazioni del bot, in { bot-access }.
bot-access-lost-level = il livello di accesso è passato da «{ $before }» (ereditato dal composer) a «{ $level }»
bot-access-lost-connections = il bot non ha più accesso a { $connections }
bot-access-lost-connectors = i connettori dell’agente (claude.ai e la sua configurazione MCP) sono esclusi
bot-access-now-asks = ora serve la tua conferma ogni volta che il bot vuole inviare messaggi o moduli, eliminare dati, spendere o condividere contenuti
## A bot's activity

bot-activity-looks = { $count } chiamate che non hanno cambiato nulla
bot-activity-undone = Annullata
## A chat app a bot is reached from: who answers, who is paired

bot-new = Nuovo bot
bot-answers-you = Tu, da Trek
bot-pair-title = Abbina { $app }
bot-pair-note = Inquadra questo codice con il telefono o apri il link dove c’è { $app }. Poi premi Avvia.
bot-pair-code = Oppure invia questo codice a { $bot }. Funziona una sola volta. Scade: { $time }.
bot-pair-open = Apri { $app }
bot-hello-paired = Abbinato a { $person }. Scrivi a { $bot } in { $app }. { $answers } esegue il lavoro qui e risponde nell’app.
bot-hello-answered = Scrivi a { $bot } da { $app }. { $answers } esegue il lavoro su questo computer e risponde nell’app.
bot-hello-unanswered = Scegli quale dei tuoi bot risponde per { $bot }. Fino ad allora i messaggi compaiono qui e rispondi tu come bot.
bot-answered-by = Risponde
bot-this-chat = questa chat
bot-chat-answered = { $answers } risponde a { $title } qui.
bot-chat-unpaired = Abbina { $title } per permettere a { $answers } di rispondere.
bot-pair = Abbina
bot-answered-by-note = Chi fa il lavoro quando una persona abbinata gli scrive in { $app }.
bot-approve-chat = Approva da { $app }
bot-approve-chat-note = Approvazioni e domande arrivano nella chat con i pulsanti, e in Trek come sempre. Vale la prima risposta.
bot-people = Persone · { $count }
bot-pair-another = Abbina un’altra persona
bot-chat-apps = App di chat
bot-chat-apps-note = Scrivi a { $bot } dal telefono: fa il lavoro su questo computer e risponde nella chat.
bot-reached-none = Ancora nessuna persona abbinata
bot-reached-people = { $count ->
    [one] 1 persona abbinata
   *[other] { $count } persone abbinate
}
bot-connect-telegram = Connetti Telegram
## A bot and the user's career: the CV, drafts and jobs

bot-desk-cv = Legge il CV che tieni qui e ne ricava bozze: LinkedIn, lettere di presentazione, risposte. L’invio e la pubblicazione restano a te.
bot-desk-profile = Legge il README del tuo profilo GitHub e può aprirvi una pull request. Ogni volta vedi prima l’intera modifica, e il merge lo esegui tu.
bot-desk-jobs = Cerca sul web offerte di lavoro adatte a ciò che vuoi e prepara le candidature. L’invio resta a te.
bot-desk-words = { $count ->
    [one] 1 parola
   *[other] { $count } parole
}
bot-cv-not-text = Trek conserva un CV in Markdown o testo semplice. Apri quel file, copia tutto il testo, poi premi «{ bot-cv-paste }».
bot-cv-too-long = È troppo lungo per un CV.
bot-cv-unread = Trek non è riuscito a leggere il file come testo.
bot-desk-open = Apri { bot-tool-cv }
bot-weekly-next = Confronta i tuoi profili con il tuo CV ed elenca che cosa non è aggiornato. Prossima volta: { $next }.
bot-weekly-note = Ogni lunedì alle 09:00 confronta i tuoi profili con il tuo CV ed elenca che cosa non è aggiornato. Non modifica nulla.
bot-weekly = Controllo settimanale
bot-cv-pick = Usa come CV
bot-cv-clipboard-empty = Negli appunti non c’è testo. Copia prima il testo del tuo CV.
bot-cv-replace = Sostituisci…
bot-cv-choose = Scegli un file…
bot-cv = Il tuo CV
bot-cv-none = Non ancora aggiunto
bot-cv-none-note = Markdown o testo semplice. Per le bozze il bot usa solo le informazioni del CV e quelle che gli dai tu.
bot-criteria = Il lavoro che cerchi
bot-drafts = Bozze · { $count }
bot-drafts-none = Chiedine una a { $bot } e la trovi qui.
bot-draft-unsaid = Non compare nel tuo CV né nelle tue parole: { $facts }
bot-draft-used = { $kind } · { $made } · usata { $used }
bot-draft-check = Controlla prima di usarla
bot-open-linkedin = Apri LinkedIn
bot-draft-unmark = Segna come non usata
bot-draft-mark = Segna come usata
bot-jobs = Offerte · { $count }
bot-jobs-none = Chiedi a { $bot } di cercare e trovi qui i risultati.
bot-job-applied = { $site } · candidatura inviata { $when }
bot-job-open = Apri l’annuncio
bot-job-unmark = Segna come non inviata
bot-job-mark = Ho inviato la candidatura
bot-draft-headline = Sommario di LinkedIn
bot-draft-about = Informazioni di LinkedIn
bot-draft-experience = Esperienza di LinkedIn
bot-draft-readme = README di GitHub
bot-draft-letter = Lettera di presentazione
bot-draft-email = Risposta a un’email
bot-draft-cv = Per il tuo CV
bot-draft-application = Candidatura
bot-desk-empty-cv = Non contiene nulla.
bot-desk-unread = Trek non è riuscito a leggere l’elenco delle bozze ({ $why }).
bot-desk-not-saved = Trek non è riuscito a salvarlo ({ $why }).
bot-desk-bot-removed = Questo bot è stato rimosso.
bot-wears-plain = Senza accessori
## A bot's memory

bot-memory = Memoria · { $count }
bot-memory-note = Quello che { $bot } ha imparato, conservato solo su questo computer. { $bot } lo riceve all’inizio di ogni thread, prima le note fissate, con qualsiasi agente o modello.
bot-memory-none = Ancora niente. Quando { $bot } scrive in una risposta una riga che inizia con «Remember:», la trovi qui.
bot-memory-unpin = Rimuovi dai fissati
bot-memory-pin = Fissa: letta sempre per prima
bot-memory-learned = Imparata: { $when }
bot-memory-added = Aggiunta: { $when }
## Muse's use of Trek: the Worker between them

bot-muse-moved = Ora è su { $address }. Premi «{ bot-muse-turn-off }», poi «{ bot-muse-turn-on }» con quell’indirizzo.
bot-muse-not-deployed = La pubblicazione non è riuscita. Il terminale dice perché.
bot-muse-no-node = Trek non è riuscito a installare Node.js: { $error }
bot-muse-copy-command = Copia comando
bot-muse-deploy = Pubblica
bot-muse-node-first = Prima si installa Node.js…
bot-from-muse = Da Muse
bot-muse-refused = Il Worker ha un’altra chiave. Pubblicalo di nuovo.
bot-muse-locked = macOS ha bisogno del tuo permesso per leggere le sue chiavi.
bot-muse-not-there = A quell’indirizzo non c’è il Worker di Trek.
bot-muse-unreachable = Impossibile raggiungere il Worker: { $why }.
bot-muse-replaced = Un’altra istanza di Trek è già connessa con queste chiavi.
bot-muse-control = Permetti a Muse di usare Trek
bot-muse-step-deploy = 1. Pubblica il Worker
bot-muse-step-deploy-note = Collega Muse a Trek dal tuo account Cloudflare.
bot-muse-step-check = 2. Controlla l’indirizzo
bot-muse-step-address = 2. Indirizzo visualizzato
bot-muse-worker = Indirizzo del Worker
bot-muse-turn-on = Attiva
bot-muse-turn-off = Disattiva
bot-muse-message = Messaggio per Muse
bot-muse-message-note = Invialo nella chat di Muse per collegare Trek e sostituire l’eventuale collegamento precedente. Invialo di nuovo dopo «{ managers-key-replace }».
bot-muse-key-note = Incollala solo dove Muse la chiede in modo sicuro, mai nella chat.
bot-muse-always = Consenti sempre questo sito
bot-muse-always-note = Sceglilo quando Muse chiede di contattare il tuo indirizzo, altrimenti chiede ogni volta. Vale solo per quell’indirizzo.
bot-muse-test = Prova
bot-muse-test-note = Chiama Trek come farebbe Muse, con la sua chiave.
bot-muse-testing = Chiamata a Trek in corso…
bot-muse-test-took = Funziona: { $ms } ms tra andata e ritorno.
bot-muse-may = Muse può
bot-muse-may-read = Non cambia nulla in Trek.
bot-muse-may-ask = Muse ti chiede conferma prima di ogni azione.
bot-muse-may-run = Muse esegue subito le azioni di routine, inclusi l’avvio e l’interruzione dei thread. Puoi annullarne quasi tutte con «{ toast-undo }» in { managers-activity }. Per le azioni più rischiose ti chiede conferma.
bot-muse-reads = Muse può leggere
bot-muse-reads-note = I thread e le loro modifiche, nei progetti attivati. Anche utilizzo, bot, connessioni e impostazioni, senza chiavi.
bot-muse-all-projects-note = Anche quelli che aggiungerai. Ciò che Muse legge arriva a Meta.
bot-muse-notes-note = Quello che tieni nelle note di Trek.
## What a bot starts by itself

bot-event-error = Un errore si verifica troppo spesso
bot-event-email = Un’email che aspetti
bot-event-deadline = Una scadenza si avvicina (entro 48 ore)
bot-event-clash = Due impegni si sovrappongono
bot-event-own-calendars = i suoi calendari
bot-event-error-note = Trek conta gli errori aperti di un progetto Sentry.
bot-event-email-note = Ogni 15 minuti Trek controlla una casella di posta e legge solo mittente, oggetto e orario di arrivo. Non apre né modifica le email.
bot-event-deadline-note = Trek legge { $places }.
bot-event-clash-note = Trek legge { $places } per i prossimi 7 giorni.
bot-event-which-named = da un mittente o su un argomento specifico
bot-event-which-bill = che sembra una fattura
bot-event-which-invitation = che sembra un invito
bot-event-which-recruiter = che sembra provenire da un recruiter
bot-events = Si avvia da solo
bot-events-note = Quando si verifica uno di questi eventi, { $bot } avvia un nuovo thread e segue le istruzioni che scrivi qui. Ti chiede conferma prima di ogni modifica e di ogni comando. Gli eventi precedenti all’attivazione non contano.
bot-events-most = Si avvia al massimo
bot-events-a-day = al giorno, a distanza di almeno un’ora.
bot-events-between = Il bot gestisce insieme gli eventi che si verificano nel frattempo.
bot-event-then = Poi { $bot } fa questo:
bot-event-ask = Che cosa fa il bot
bot-event-projects-unlisted = Impossibile elencare i tuoi progetti: { $why }
bot-event-error-in = Un errore in
bot-event-more-than = si è verificato più di
bot-event-over = volte.
bot-looking = Ricerca in corso…
bot-event-no-project = Nessun progetto trovato
bot-event-choose-project = Scegli il progetto
bot-event-look-projects = Cerca i tuoi progetti
bot-event-an-email = Un’email
bot-event-names-empty = Compila uno dei due campi. Il bot si avvierà all’arrivo delle email corrispondenti.
bot-event-from = Da
bot-event-about = O su
bot-event-choose-inbox = Scegli la casella di posta
bot-event-inbox-of = La casella di
bot-event-times = { $count ->
    [1] una volta
   *[other] { $count } volte
}
bot-event-last = Ultimo avvio: { $when }. { $what }.
bot-event-next-waits = La prossima esecuzione inizierà al termine di quella in corso.
bot-event-next = Può avviarsi di nuovo { $when }.
bot-event-school-calendars = i suoi feed di calendario
bot-event-apple-calendar = Calendario di Apple
## What started one

bot-event-or-more = { $count } o più
bot-event-error-came = Un errore si è verificato più di { $over } volte
bot-event-errors-came = { $many } errori si sono verificati più di { $over } volte
bot-event-email-came = È arrivata un’email che aspetti
bot-event-emails-came = Email che aspetti arrivate: { $many }
bot-event-bill-came = Un’email sembra una fattura
bot-event-bills-came = Email che sembrano fatture: { $many }
bot-event-invitation-came = Un’email sembra un invito
bot-event-invitations-came = Email che sembrano inviti: { $many }
bot-event-recruiter-came = Un’email sembra provenire da un recruiter
bot-event-recruiters-came = Email che sembrano provenire da recruiter: { $many }
bot-event-deadlines-came = Scadenze entro 48 ore: { $many }
bot-event-clash-came = Due impegni si sovrappongono nel calendario
bot-event-clashes-came = Coppie di impegni sovrapposti nel calendario: { $many }
## Why it stopped looking

bot-event-too-many-errors = Troppi errori superano la soglia perché Trek possa distinguere quelli nuovi. Alza la soglia.
bot-event-too-many = Troppi risultati perché Trek possa distinguere quelli nuovi.
bot-event-other-account = Trek ha smesso di controllare la casella dopo un nuovo accesso o la sua rimozione. Riattiva il controllo per la casella che vuoi usare.
## A bot and the user's day: contacts, calendars, reminders, texts and school

bot-day-contacts = Trova una persona per nome, numero o email. Non può modificare i tuoi contatti.
bot-day-calendar = Legge i calendari nell’app Calendario di Apple, inclusi quelli di iCloud. Ti chiede conferma per ogni modifica.
bot-day-reminders = Legge Promemoria di Apple. Ti chiede conferma per ogni modifica.
bot-day-texts = Invia un SMS da Messaggi a una persona. Ogni volta vedi prima a chi va e tutto il testo. Non può leggere i tuoi messaggi.
bot-day-school = Legge i calendari dal loro indirizzo, ad esempio quelli di una classe o di un’associazione, e ti ricorda le scadenze. Non può modificarli.
bot-day-page-contacts = Privacy e sicurezza › Contatti
bot-day-page-calendars = Privacy e sicurezza › Calendari
bot-day-page-reminders = Privacy e sicurezza › Promemoria
bot-day-messages = Messaggi
bot-day-page-automation = Privacy e sicurezza › Automazione
bot-day-ask-messages = macOS ti chiede una sola volta se «{ $trek }» può controllare { bot-day-messages }.
bot-day-ask = macOS ti chiede una sola volta se «{ $trek }» può usare { $app }.
bot-day-denied-messages = Hai già negato il permesso e macOS non te lo chiederà di nuovo. In { $page }, attiva { bot-day-messages } sotto { $trek }.
bot-day-denied-calendar = Hai già negato il permesso e macOS non te lo chiederà di nuovo. In { $page }, concedi a { $trek } l’accesso completo.
bot-day-denied = Hai già negato il permesso e macOS non te lo chiederà di nuovo. In { $page }, attiva { $trek }.
bot-day-restricted = Questo Mac non permette a nessuna app di usare { $app }: lo impedisce un profilo di una scuola o di un’azienda.
bot-day-routes = Per evitare eventi duplicati, qui sono esclusi gli account già accessibili tramite { $connections }.
bot-day = La tua giornata
bot-day-unsigned = Questa copia di Trek non è firmata, quindi macOS le impedisce di usare Contatti, Calendario, Promemoria e Messaggi. Per accedervi, usa la versione scaricabile di Trek.
bot-day-asking = Richiesta in corso…
bot-day-open-settings = Apri Impostazioni di Sistema
bot-feed-deadlines = Scadenze
bot-feed-events = Eventi
bot-feed-remind = Avvisami una settimana prima della scadenza, due giorni prima e la sera prima
bot-feed-another = Aggiungi un altro calendario
bot-feed-note = Dove vedi il calendario, cerca «Feed del calendario», «Iscriviti» o «iCal» e copia l’indirizzo. Resta { -credential-store(case: "in") } e il bot non lo vede mai.
bot-feed-add = Aggiungi calendario
## The staff's digest: how the product is doing

bot-digest-every-day = Ogni giorno
bot-digest-weekdays = Dal lunedì al venerdì
bot-digest-asked = Solo quando lo chiedo
bot-post-open = Apri il post su { $place }
bot-place-open = Apri { $place }
bot-digest-your-bot = il tuo bot
bot-digest-note = Un riepilogo sull’andamento del prodotto per { $who }. Trek legge i dati su questo computer e rimuove i nomi, gli indirizzi e le chiavi che riconosce.
bot-digest-reads = Che cosa legge
bot-digest-when = Quando
bot-digest-one = Creane uno
bot-digest-next = Il prossimo è { $when }.
bot-digest-no-news = Se non c’è niente di nuovo, viene saltato.
bot-digest-unasked = Invia senza chiedere
bot-digest-unasked-note = { $who } lavora fuori da Trek. Se è disattivato, ogni riepilogo aspetta il tuo OK.
bot-digest-make = Creane uno ora
bot-digest-staff = Scegli lo staff
bot-digest-unlisted = Impossibile elencarli: { $why }
bot-digest-vendor = Numero venditore
bot-post-answer = { $bot } ha scritto una risposta per { $place }
bot-post-new = { $bot } ha scritto un post per { $place }
bot-post-done = Togli da questo elenco
bot-digest-said = { $when }: { $what }
bot-digest-connect = { -os.kind ->
    [mac] Connetti Sentry, GitHub o App Store Connect e attivalo qui.
   *[other] Connetti Sentry o GitHub e attivalo qui.
}
bot-digest-reads-sentry = Errori nuovi ed errori in aumento
bot-digest-reads-app-store = Recensioni, arresti anomali e feedback di TestFlight, download e ricavi
bot-digest-reads-github = Issue nuove, pull request di altri, stelle, esecuzioni non riuscite sul branch principale
bot-digest-no-app = Nessuna app trovata
bot-digest-no-repo = Nessun repository trovato
bot-digest-choose-app = Scegli l’app
bot-digest-choose-repo = Scegli il repository
bot-digest-look-apps = Cerca le tue app
bot-digest-look-repos = Cerca i tuoi repository
bot-someone = Un bot
bot-posts-full = Non c’è spazio per tutti i post di { $bot }. Li trovi nella sua risposta. Per fare spazio, premi «{ settings-setup-done }» sugli altri post.
bot-posts-new = { $count ->
    [one] { $bot } ha scritto un post da farti vedere
   *[other] { $bot } ha scritto { $count } post da farti vedere
}
## Why no digest is made

bot-staff-paused = Lo staff è in pausa.
bot-digest-no-reader = Per riceverlo, dai a un bot dello staff il ruolo { $role }. Il coordinatore non può averlo.
bot-digest-no-replies = Attiva prima «{ bot-replies }» nelle impostazioni di { $bot }.
bot-digest-reads-nothing = Attiva almeno una fonte di dati.
bot-digest-waits-for-you = L’ultimo riepilogo attende la tua conferma in { managers-activity-requests }.
bot-digest-still-read = { $bot } sta ancora leggendo l’ultimo riepilogo.
## How the last digest went

bot-digest-put-back = Il prossimo riepilogo includerà anche il contenuto dell’ultimo, che non è stato inviato.
bot-digest-unread = Non è stato possibile leggere nulla.
bot-digest-retry = Trek riprova tra mezz’ora.
bot-digest-nothing-new = Niente di nuovo, quindi non è stato inviato nulla.
bot-digest-skipped = L’ultimo era ancora in sospeso, quindi non ne è stato creato un altro.
## What went wrong where it reads

bot-digest-error = Ha risposto con un errore.
bot-digest-answer-unread = Impossibile leggere la sua risposta.
bot-digest-no-list = Nella sua risposta mancava un elenco: { $list }.
bot-digest-no-summary = Nella sua risposta mancava il riepilogo.
bot-digest-no-repository = Repository non trovato. Sceglilo di nuovo.
bot-event-sentry-unread = Impossibile leggere la risposta di Sentry.
bot-mailbox-error = La casella di posta ha risposto con un errore.
bot-mailbox-answered = La casella di posta ha risposto: { $why }
bot-mailbox-unread = Impossibile leggere la risposta della casella di posta.
bot-mailbox-not-given = Il bot non ha quella casella di posta.
bot-mailbox-no-address = La connessione non ha un indirizzo.
bot-digest-no-address = La sua connessione non ha un indirizzo.
bot-digest-not-called = Trek non usa { $tool } per un riepilogo.
bot-digest-tool-off = { $tool } è disattivato in Impostazioni › { settings-page-connections }.
bot-digest-first-sentry = Scegli prima un progetto.
bot-digest-first-app-store = Scegli prima un’app.
bot-digest-first-github = Scegli prima un repository.
bot-digest-no-sales = Vendite non disponibili: { $why }
bot-digest-no-runs = Esecuzioni non disponibili: { $why }
bot-digest-connection-off = La connessione { $source } non c’è più o è disattivata: vedi Impostazioni › { settings-page-connections }.
bot-digest-connection-gone = La connessione non c’è più.
## A bot's activity: what it starts by itself

bot-log-inbox-gone = Controllo della posta interrotto dopo un nuovo accesso alla casella o la sua rimozione
bot-log-events-stopped = Esecuzione automatica interrotta: { $why }
bot-log-event-error-on = Attivato: si avvia per gli errori che superano una soglia
bot-log-event-error-off = Disattivato: non si avvia più per gli errori che superano una soglia
bot-log-event-email-on = Attivato: si avvia per le email
bot-log-event-email-off = Disattivato: non si avvia più per le email
bot-log-event-deadline-on = Attivato: si avvia per le scadenze
bot-log-event-deadline-off = Disattivato: non si avvia più per le scadenze
bot-log-event-clash-on = Attivato: il bot si avvia quando due impegni si sovrappongono
bot-log-event-clash-off = Disattivato: il bot non si avvia più quando due impegni si sovrappongono
bot-log-mail-missed = Le nuove email superavano il limite per singolo controllo. Trek ha saltato le più vecchie
bot-log-started-itself = Si è avviato da solo: { $what }
bot-event-not-saved = { $what }, ma Trek non è riuscito a prenderne nota, quindi non si è avviato: { $why }
bot-feed-not-yet = Non è stato ancora letto.
bot-feed-unread = Impossibile leggere «{ $feed }»: { $why }
bot-feed-earlier = I dati mostrati risalgono a un controllo precedente.
## What went wrong with the user's day or a school calendar

bot-day-not-allowed = macOS non permette ancora a Trek Bots di usare { $app }. Il proprietario lo consente nelle impostazioni di questo bot › { bot-access }.
bot-day-allow-first = macOS non permette ancora a Trek Bots di usare { $app }. Consentilo in { bot-day }.
bot-day-changed = È cambiato mentre veniva chiesta la conferma, quindi non è stato fatto nulla. Va letto di nuovo prima di richiederla.
bot-day-gone = L’elemento non esiste più. Aggiorna l’elenco.
bot-day-not-trek = Questa copia di Trek non è firmata, quindi macOS qui non può dare il permesso a Trek Bots.
bot-day-failed = Non ha funzionato: { $why }
bot-day-other-answer = Risposta inattesa da Trek Bots.
bot-feed-most = Un bot ha al massimo { $most } calendari.
bot-feed-not-address = Non è l’indirizzo di un calendario. Inizia con https:// o webcal://.
bot-feed-http = La connessione a quell’indirizzo non è protetta (http). Usa quello che inizia con https.
bot-feed-refused = Trek non può leggere un calendario da lì.
bot-feed-not-started = Trek non è riuscito ad avviare la richiesta.
bot-feed-too-slow = Tempo di risposta scaduto.
bot-feed-unreachable = Trek non è riuscito a raggiungerlo.
bot-feed-dead = L’indirizzo non funziona più. Prendine uno nuovo dalla pagina del calendario della tua scuola.
bot-feed-error = Ha risposto con un errore ({ $status }).
bot-feed-partway = Download interrotto.
bot-feed-too-big = È troppo grande da leggere.
bot-feed-no-calendar = Nessun calendario all’indirizzo indicato.
bot-feed-no-address = Il suo indirizzo non è su questo computer. Aggiungilo di nuovo.
bot-feed-not-kept = Trek non è riuscito a conservare l’indirizzo { -credential-store(case: "in") }.
## Reminders of what's due at school

bot-due = { $what }: scade { $when }
bot-due-several = { $count } scadenze: { $first }
bot-due-several-more = { $count } scadenze: { $first } e { $more ->
    [one] un’altra
   *[other] altre { $more }
}
bot-due-today = oggi
bot-due-tomorrow = domani
bot-due-on = { $day }
bot-due-at = { $day } alle { $time }
bot-long-date = { $weekday } { $day } { $month }
bot-weekday = { $weekday ->
    [1] lunedì
    [2] martedì
    [3] mercoledì
    [4] giovedì
    [5] venerdì
    [6] sabato
   *[7] domenica
}
bot-month = { $month ->
    [1] gennaio
    [2] febbraio
    [3] marzo
    [4] aprile
    [5] maggio
    [6] giugno
    [7] luglio
    [8] agosto
    [9] settembre
    [10] ottobre
    [11] novembre
   *[12] dicembre
}
## The card a bot asks with

bot-wants-send-text = { $bot } vuole inviare un SMS
bot-wants-add-event = { $bot } vuole aggiungere un evento al tuo calendario
bot-wants-change-event = { $bot } vuole modificare un evento
bot-wants-delete-event = { $bot } vuole eliminare un evento
bot-wants-add-reminder = { $bot } vuole aggiungere un promemoria
bot-wants-change-reminder = { $bot } vuole modificare un promemoria
bot-card-date = { $weekday } { $day } { $month } { $year }
bot-card-all-day = { $day }, tutto il giorno
bot-card-all-days = da { $from } a { $to }, tutto il giorno
bot-card-at = { $day }, { $time }
bot-card-from-to = { $day }, dalle { $from } alle { $to }
bot-card-days-from-to = da { $day }, { $from } a { $last }, { $to }
bot-card-no-date = Nessuna data
bot-card-to = A: { $to }
bot-card-known = Nei tuoi { bot-tool-contacts } come { $names }
bot-card-or = { $some } o { $last }
bot-card-unknown = Non è nei tuoi { bot-tool-contacts }
bot-card-cant-say = Trek non può identificare il destinatario perché Trek Bots non ha accesso a { bot-tool-contacts }
bot-card-sent-as = Inviato come: { $kind }
bot-card-whole-text = Il testo completo:
bot-card-title = Titolo: { $title }
bot-card-when = Quando: { $when }
bot-card-guests = Altre persone invitate: { $guests }
bot-card-calendar = Calendario: { $calendar }
bot-card-where = Dove: { $location }
bot-card-notes = Note: { $notes }
bot-card-untitled = Un evento senza titolo
bot-card-others = { $count ->
    [one] Partecipa un’altra persona, che potrebbe ricevere un avviso.
   *[other] Partecipano altre { $count } persone, che potrebbero ricevere un avviso.
}
bot-card-series = L’azione riguarda tutte le occorrenze dell’evento ricorrente.
bot-card-once = L’azione riguarda solo questa occorrenza dell’evento ricorrente.
bot-card-nothing = (niente)
bot-card-changes = Che cosa cambia:
bot-card-event-now = L’evento ora:
bot-card-event-whole = L’evento completo:
bot-card-list = Elenco: { $list }
bot-card-reminder = Promemoria: { $title }
bot-card-due = Scadenza: { $when }
bot-card-done = Segnato come completato
bot-card-not-done = Segnato come non completato
bot-card-reminder-now = Il promemoria ora:
bot-card-cut-short = { $text }… (il resto è tagliato)
bot-card-unread = Trek non riesce a verificare chi altro partecipa all’evento né se l’azione riguarda una sola occorrenza o l’intera serie. Altre persone potrebbero ricevere un avviso.
bot-log-did = Eseguito { $tool }
bot-log-failed = { $tool } non ha funzionato: { $why }
bot-log-feed = Ha ricevuto il calendario { $feed }
bot-log-reminded = Promemoria per te: { $what }
bot-open = Apri bot
## How Muse may use Trek

bot-muse-mode-read = Solo lettura
bot-muse-mode-ask = Chiedi prima
bot-muse-mode-run = Gestisci Trek per me
## When a bot of Trek's runs

bot-schedule-not-a-time = «{ $text }» non è un orario: scrivilo come 09:00.
bot-schedule-hours = Da 1 a 24 ore: scrivilo come «every 4h».
bot-schedule-shape = Scrivi una pianificazione come «daily 09:00», «weekdays 08:30», «mondays 09:00» o «every 4h».
## Which computer runs a bot's schedule

bot-runs-there = Si avvia { $when } su { $computer }
bot-runs-on-pick = Scegli un computer
bot-runs-on-back-first = Prima riportalo qui
bot-runs-on-unread = Trek non riesce a stabilire a quale computer è assegnato il bot. L’esecuzione è sospesa.
bot-there-telling = Connessione a { $computer } in corso…
bot-there-will-pause = { $computer } non è raggiungibile. Il bot andrà in pausa appena si ristabilirà la connessione.
bot-there-will-resume = { $computer } non è raggiungibile. Il bot riprenderà appena si ristabilirà la connessione.
bot-there-held = In pausa su { $computer }. Riprendilo lì.
bot-there-paused = In pausa su { $computer }.
bot-there-due = L’esecuzione prevista { $when } partirà una sola volta, appena { $computer } sarà di nuovo raggiungibile.
bot-there-starting = Avvio su { $computer } in corso…
bot-there-next = Prossima esecuzione: { $when }. Se { $computer } è spento, l’esecuzione partirà alla riaccensione.
bot-there-runs = Si avvia { $when }.
bot-move-asking = In attesa di conferma su { $computer }. Nel frattempo il bot continua a funzionare qui.
bot-move-going = Spostamento su { $computer } in corso…
bot-move-going-stuck = Esecuzioni sospese in attesa di una risposta da { $computer }.
bot-move-returning = Ritorno da { $computer } in corso…
bot-move-returning-stuck = Il bot tornerà qui quando { $computer } risponderà. Fino ad allora non verrà eseguito qui.
bot-move-shut-out = Questo computer non può più connettersi a { $computer }, che forse lo esegue ancora. Scegli «{ machine-this-computer }» per eseguirlo qui.
bot-move-lost = { $computer } ha smesso di eseguire il bot. Per riavviarlo qui, scegli «{ machine-this-computer }».
bot-from-ending = Il bot verrà rimosso al termine dell’ultima esecuzione.
bot-from-going = Sta tornando a { $computer }.
bot-from-next = Da { $computer }. Prossima esecuzione: { $when }.
bot-from-runs = Da { $computer }. Si avvia { $when }.
bot-here-now = Eseguilo qui adesso
bot-here-title = Eseguirlo qui adesso?
bot-here-note = Anche { $computer } potrebbe continuare a eseguire il bot finché non riceve la conferma del trasferimento.
bot-here-note-unknown = Anche un altro computer potrebbe continuare a eseguire il bot finché non riceve la conferma del trasferimento.
bot-here-run = Eseguilo qui
bot-send-title = Eseguirlo su { $computer }?
bot-send-note = Le istruzioni, le note e le regole dei permessi vengono trasferite su { $computer }. Ogni esecuzione apre un thread su quel computer. Se è spento, l’esecuzione partirà alla riaccensione.
bot-send-run = Esegui su { $computer }
bot-forget-title = Dimenticare { $computer }?
bot-forget-note = Il computer remoto continuerà a eseguire le attività pianificate di { $bots } finché non rimuovi questo computer dall’elenco su quello remoto. Per eseguirle qui, trasferisci prima la pianificazione.
bot-ask-title = Eseguire qui le pianificazioni di { $computer }?
bot-ask-note = «{ $bot }» si avvierà { $when } in { $project } con { $agent }. { bot-access }: { $access }. La conferma vale per tutte le pianificazioni inviate da { $computer } con permessi uguali o più limitati.
bot-stays-no-schedule = Prima imposta una pianificazione e assegna un compito al bot.
bot-stays-no-project = Solo un bot che lavora in un progetto può essere eseguito su un altro computer.
bot-stays-staff = Viene eseguito solo qui: fa parte dello staff.
bot-stays-group = Viene eseguito solo qui: fa parte di un gruppo.
bot-stays-chat = Viene eseguito solo qui: risponde alle persone in un’app di chat.
bot-stays-connections = Viene eseguito solo qui: usa delle connessioni.
bot-stays-events = Viene eseguito solo qui perché si avvia in risposta a un evento.
bot-stays-own = Viene eseguito solo qui perché gestisce dati personali.
bot-schedule-no-reach = Non raggiungibile
bot-schedule-needs-newer = Richiede un Trek più recente
bot-schedule-no-agent = { $agent } non è configurato lì
bot-schedule-not-on = { $project } non è su { $computer }
bot-schedule-no-project = Non ha un progetto.
bot-schedule-missing = Non ha una pianificazione.
bot-schedule-no-zone = Trek non riesce a determinare il fuso orario di questo computer, quindi un altro non può rispettarlo.
bot-schedule-on-its-way = Trasferimento della pianificazione già in corso.
bot-schedule-refused = Richiesta rifiutata da { $computer }.
bot-schedule-not-gone = L’invio non è riuscito.
bot-schedule-not-saved = Trek non è riuscito a salvarlo: { $error }
bot-schedule-learned-not-saved = Trek non è riuscito a salvare ciò che ha imparato su { $computer }: { $error }
bot-schedule-from = Viene da { $computer }. Modificalo lì.
bot-schedule-asking = A { $computer } è stato chiesto di eseguirlo.
bot-schedule-say-where = Prima indica dove viene eseguito.
bot-schedule-away = Viene eseguito su { $computer }. Riportalo qui per modificarlo.
bot-schedule-held = È stato messo in pausa su { $computer }. Riprendilo lì.
bot-schedule-stops-there = { $computer } smette di eseguirlo quando torna raggiungibile.
bot-schedule-shut-out = Trek non riesce più a connettersi a { $computer }, che eseguiva le attività pianificate del bot. Scegli un computer nelle impostazioni del bot.
bot-schedule-dropped = { $computer } non esegue più le attività pianificate del bot. Scegli un computer nelle impostazioni del bot.
bot-schedule-still-here = La sua pianificazione viene ancora eseguita qui. { $computer }: { $why }
bot-schedule-stays-here = La sua pianificazione resta qui. { $computer }: { $why }
bot-schedules-unread = Trek non riesce ancora a leggere le sue pianificazioni.
bot-schedule-bot-unread = Trek ora non riesce a leggere il suo bot.
bot-log-schedule-there = La sua pianificazione ora viene eseguita su { $computer }
bot-log-schedule-here = La sua pianificazione viene di nuovo eseguita qui
bot-log-schedule-came = La sua pianificazione è arrivata da { $computer }
bot-log-schedule-ended = La pianificazione ricevuta da { $computer } è stata rimossa. Il bot conserva in memoria ciò che ha imparato qui.
## A group of bots

bot-group-too-few = Scegli almeno due bot.
bot-group-too-many = Un gruppo ha al massimo { $most } bot.
bot-group-lead-outside = Il coordinatore deve essere uno dei bot del gruppo.
bot-group-nobody-named = Nessun bot è stato menzionato e il gruppo non ha un coordinatore: scrivi @ e il nome di un bot.
bot-group-held-report = Richiesta non inoltrata a { $bot }. Il resoconto conclude il ciclo di lavoro. Invia una nuova richiesta per avviarne un altro.
bot-group-held-loop = Richiesta non inoltrata a { $bot }. È il bot che ha assegnato il compito e lo riceverebbe di nuovo.
bot-group-held-deep = Richiesta non inoltrata a { $bot }. Può passare al massimo per { $most } bot.
bot-group-held-often = Richiesta non inoltrata a { $bot }. Può essere inoltrata al massimo { $most } volte.
bot-group-no-answer = (nessuna risposta)
bot-group-failed = { $bot } non ha risposto: { $why }
bot-group-settings = Impostazioni del gruppo
bot-group-hello-lead = Scrivi @ e il nome di un bot per dargli un compito. Senza @, { $lead } prende la richiesta, la divide in parti per gli altri e riferisce.
bot-group-hello = Scrivi @ e il nome di un bot per dargli un compito. Indica un bot come coordinatore nelle sue impostazioni perché divida le richieste più grandi per gli altri.
bot-group-to = A { $names }
bot-group-gone-said = Un bot che non c’è più ha detto: { $text }
bot-group-handed = { $bot } ha affidato parti a { $names }
bot-group-reported = { $bot } ha riferito
bot-group-answered = Risposta a { $names }
bot-group-open-thread = Apri il thread di { $bot }
bot-group-stopped = { $bot } si è fermato prima di rispondere
bot-group-next = { $bot } si occuperà della richiesta appena avrà terminato il compito precedente
bot-group-needs-you = { $bot } richiede il tuo intervento: { $ask }
bot-group-approval = un’approvazione
bot-group-doing = { $bot } è al lavoro: { $doing }
bot-group-working = { $bot } è al lavoro
bot-group-skip = Continua senza di lui
bot-group-mention = Menziona { $bot }
bot-message-to = Messaggio a { $bot }
bot-group-new = Nuovo gruppo
bot-group-note = Fino a dodici dei tuoi bot in una sola chat. Scrivi @ e il nome di un bot per dargli un compito. Senza @, il coordinatore divide la richiesta in parti per gli altri e riferisce. Ogni bot lavora in un thread suo.
bot-group-bots = Bot · { $picked } di { $most }
bot-group-needs-two = Un gruppo ha bisogno di due bot di Trek. Creane un altro con «{ bot-new }».
bot-lead = Coordinatore
bot-group-make-lead = Rendi coordinatore
bot-group-make = Crea gruppo
bot-group-remove-sure = Rimuovere? I thread dei suoi bot restano
bot-group-remove = Rimuovi gruppo
bot-group-many-work = { $bots } sono al lavoro
bot-group-label = { $new ->
    [0] { $group }, un gruppo di { $count } bot
    [one] { $group }, un gruppo di { $count } bot, 1 nuovo
   *[other] { $group }, un gruppo di { $count } bot, { $new } nuovi
}
bot-group-size = { $count } bot
bot-group-size-lead = { $count } bot · coordina { $lead }
bot-group-composer = { $count } bot · Digita @ e il nome di un bot per assegnargli il compito
bot-group-picked = { $bot }, nel gruppo
bot-group-said = { $who }: { $text }
## The staff: what it can't do now, and what Trek didn't carry between its bots

bot-staff-nothing-typed = Scrivi che cosa vuoi che faccia.
bot-staff-not-set-up = Scegli prima un coordinatore e almeno un altro bot.
bot-staff-paused-ask = Lo staff è in pausa. Riprendilo per chiedere.
bot-staff-too-many-open = Ci sono già { $count } richieste in corso. Aspetta che una finisca, o fermane una.
bot-digest-still-out = L’ultimo riepilogo è ancora in sospeso.
bot-digest-nobody = Nessuno nello staff ha il ruolo { $role }.
bot-refused-over = Quella richiesta è conclusa. La prossima la avvia il proprietario.
bot-refused-self = Un bot non può affidare lavoro a sé stesso.
bot-refused-loop = Il compito tornerebbe a chi l’ha assegnato. Rispondi qui per inviare la risposta al coordinatore.
bot-refused-not-lead = Solo il coordinatore può assegnare compiti. Indica nella risposta chi altro deve intervenire.
bot-refused-unknown = Questo bot non fa parte dello staff. Usa staff_status per vedere l’elenco dei membri.
bot-refused-paused = Il proprietario ha messo in pausa lo staff. Concludi il tuo turno: riprenderai quando lo farà ripartire.
bot-refused-empty = Scrivi il compito.
bot-refused-long = Un compito ha al massimo { $count } caratteri, perché il proprietario possa leggerlo tutto. Accorcialo.
bot-refused-many = Hai raggiunto il limite di { $count } compiti per questa richiesta. Comunica al proprietario i risultati disponibili.
bot-refused-repeat = Quel bot ha ricevuto lo stesso compito negli ultimi dieci minuti. Aspetta la sua risposta, o chiedi altro.
bot-refused-quote = Quel compito ripete la risposta di un altro bot («{ $text }»). Una risposta è solo per te, perché può contenere parole di altri: scrivi quello che ti serve con parole tue, senza i suoi link.
bot-staff-not-sent = Il proprietario non l’ha inviato.
bot-staff-request-stopped = La richiesta è stata interrotta.
## The staff at work: why it waits, what its trail and its alerts say

bot-log-you-for-muse = Tu, su richiesta di Muse
bot-staff-needs-replies = Attiva prima «{ bot-replies }» nelle sue impostazioni, così le sue risposte arrivano qui.
bot-staff-not-this-kind = Nello staff possono stare i bot di Trek e le routine di Grok Bot, non quelli di { $platform }.
bot-staff-lead-own = Il coordinatore è uno dei bot di Trek.
bot-staff-lead-agent = { $bot } usa { $agent }. Il coordinatore usa Claude Code o Codex, che Trek può limitare alla lettura. Cambia il suo agente nelle impostazioni, o scegli un altro coordinatore.
bot-staff-too-few = Scegli un coordinatore e almeno un altro bot.
bot-staff-one-gone = Uno di quei bot non c’è più.
bot-staff-bot-cannot = { $bot }: { $why }
bot-staff-note-digest = Per il riepilogo del prodotto creato da Trek, che cita altre persone.
bot-staff-note-lead = { $asker ->
    [muse] Per la richiesta di Muse
   *[you] Per la tua richiesta
} «{ $request }».
bot-staff-note-task = { $asker ->
    [muse] Chiesto da { $bot } per la richiesta di Muse
   *[you] Chiesto da { $bot } per la tua richiesta
} «{ $request }».
bot-staff-note-heard = Nel frattempo erano arrivate risposte da altri bot.
bot-staff-paused-resume = Lo staff è in pausa. Riprendilo da Staff.
bot-staff-waits-locked = Il tuo staff aspetta, perché { -credential-store } è bloccato.
bot-starts-nothing-locked = Non avvia nulla da solo finché { -credential-store } è bloccato.
bot-spent-all-today = I tuoi bot hanno speso { $spent } di { $limit } oggi. Gli eventi potranno avviare di nuovo il lavoro domani.
bot-spent-today = { $bot } ha speso { $spent } di { $limit } oggi. Gli eventi potranno avviare di nuovo il lavoro domani.
bot-starts-nothing-changed = Non avvia nulla da solo finché non guardi che cosa è stato modificato fuori da Trek.
bot-staff-some-wait = Conferma prima che i bot dello staff in attesa di verifica siano tuoi.
bot-staff-spent-all = Oggi lo staff ha speso { $spent } su { $limit }. Riprenderà domani o quando aumenterai il limite.
bot-staff-spent = Oggi { $bot } ha speso { $spent } su { $limit }. Riprenderà domani o quando aumenterai il limite.
bot-staff-reached-all = Lo staff ha raggiunto { $limit } per oggi e si è fermato
bot-staff-reached = { $bot } ha raggiunto { $limit } per oggi e si è fermato
bot-staff-near-all = Lo staff ha speso { $spent } di { $limit } oggi
bot-staff-near = { $bot } ha speso { $spent } di { $limit } oggi
bot-open-staff = Apri Staff
bot-staff-you-stopped = L’hai interrotta tu.
bot-staff-skipped = Il proprietario è andato avanti senza.
bot-staff-bot-paused = { $bot } è in pausa. Riprendilo per continuare.
bot-staff-leaves = L’invio del compito fuori da Trek richiede la tua conferma
bot-staff-grok-hour = In quest’ora sono già state avviate { $count } esecuzioni di Grok Bot. Parte tra { $minutes } min.
bot-staff-digest-ready = Il riepilogo del prodotto è pronto per la revisione
bot-staff-wants-to-send = { $lead } vuole inviare un compito a { $bot }
bot-staff-bot-gone = Non è più in Trek.
bot-staff-not-trek = Non è uno dei bot di Trek.
bot-staff-over = Quella richiesta è conclusa.
bot-cannot-run = Qui non può funzionare.
bot-staff-no-thread = Il suo thread non è partito: { $error }
bot-log-staff-task = Ha ricevuto un compito dallo staff
bot-staff-replies-off = Le sue { bot-replies } sono disattivate, quindi nessuna risposta potrebbe tornare.
bot-staff-lead-stopped = { $bot } si è fermato: { $why }
bot-staff-was-stopped = È stato interrotto.
bot-staff-thread-failed = Il suo thread non è riuscito.
bot-staff-silent = Non ha detto nulla.
bot-staff-no-answer = Non ha risposto entro un’ora.
bot-staff-not-finished = Non ha finito entro un’ora.
bot-refused-no-request = Questi tool servono per una richiesta che il proprietario ha fatto in Staff. Di’ che cosa chiederesti, e potrà chiederlo lì.
bot-refused-no-lead = Solo il coordinatore dei bot del proprietario ha questi tool.
bot-refused-not-waiting = Questa richiesta non aspetta te: concludi il tuo turno.
bot-refused-replies-off = { $bot } non può rispondere: le sue { bot-replies } sono disattivate.
bot-log-refused = Ha provato ad affidare del lavoro: Trek l’ha rifiutato
bot-refused-only-lead = Solo il coordinatore ha questi tool.
bot-refused-no-name = Nello staff nessuno si chiama «{ $name }». staff_status elenca chi ne fa parte.
bot-refused-two-names = Due bot dello staff hanno quel nome: il proprietario può rinominarne uno.
bot-elsewhere = I bot sono attivi in un’altra finestra di Trek. Usa quella finestra per scrivere ai bot o modificarli.
## The staff's page

bot-ask-bot = Chiedi a { $bot }
bot-ask-staff = Chiedi allo staff
bot-staff-pitch = Fai lavorare insieme i tuoi bot
bot-waiting-on-you = Serve il tuo intervento
bot-staff-nothing-asked = Ancora nessuna richiesta
bot-staff-nothing-yet = Ancora niente
bot-staff-row = { bot-staff }, { $words }
bot-staff = Staff
bot-staff-headline = Chiedi a un bot. Gli altri aiutano.
bot-staff-how = Scegli un coordinatore. Distribuisce i compiti agli altri bot, legge le risposte e ti riferisce i risultati. Ogni bot mantiene i propri permessi e puoi vedere tutti i messaggi che si scambiano.
bot-staff-hello = Scrivi qui sotto a { $lead }. Assegnerà i compiti a { $bots } e ti riferirà i risultati.
bot-staff-leads = { $lead } coordina { $count ->
    [one] un bot
   *[other] { $count } bot
}
bot-staff-no-lead = Nessun coordinatore
bot-staff-waiting = { $count } in attesa di una tua risposta
bot-trail = Registro
bot-digest = Riepilogo
bot-staff-resume = Riprendi lo staff
bot-staff-pause = Metti in pausa lo staff
bot-staff-settings = Chi ne fa parte e i limiti
bot-staff-altered = Il file dello staff è stato modificato fuori da Trek, quindi lo staff è in pausa e nessun limite è aumentato. Controlla chi ne fa parte e che cosa aspetta prima di riprendere.
bot-staff-paused-note = Lo staff è in pausa. Per far riprendere ai bot le attività interrotte, premi «{ bot-staff-resume }».
bot-staff-allow-more = Concedi altri { $amount } per oggi
bot-request-fold = { $request }: comprimi
bot-request-unfold = { $request }: espandi
bot-staff-line = { $bot }: { $words }
bot-staff-go-on = Continua
bot-digest-made = Creato da Trek.
bot-digest-made-hidden = Creato da Trek. { $count ->
    [one] 1 dettaglio privato rimosso
   *[other] { $count } dettagli privati rimossi
}.
bot-staff-answered-of = { $done } su { $all } { $done ->
    [one] ha risposto
   *[other] hanno risposto
}
bot-staff-the-lead = Il coordinatore
bot-task-fold = Nascondi il compito e la risposta di { $bot }
bot-task-show = Mostra il compito e la risposta di { $bot }
bot-task-sent = Che cosa gli è stato inviato
bot-task-decline = Non inviare
bot-task-send = Invia
bot-task-skip = Continua senza { $bot }
bot-task-gets = Che cosa riceve { $bot }
bot-task-got = Che cosa ha ricevuto { $bot }
bot-task-asks = { $bot } chiede
bot-task-answered-outside = { $bot } ha risposto, da fuori Trek
bot-task-answered = { $bot } ha risposto
bot-staff-today = { $spent } di { $limit } oggi
bot-staff-today-grok = { $spent } di { $limit } oggi · Grok Bot { $runs } di { $most } in quest’ora
bot-trail-all-requests = Tutte le richieste
bot-trail-everyone = Tutti
bot-trail-export = Esporta CSV
bot-trail-saved = Salvato in { $path }
bot-trail-not-saved = Salvataggio non riuscito: { $error }
bot-trail-empty = Qui vedi ogni messaggio fra i tuoi bot, e quello che Trek ha rifiutato.
bot-trail-no-match = Nel registro non c’è niente di questo tipo.
bot-trail-earlier = Mostra i precedenti
bot-trail-route = { $from } a { $to }
bot-trail-line = { $kind }, { $route }: { $words }
bot-trail-outside = Da fuori Trek
bot-trail-asked = Richiesta
bot-trail-task = Compito
bot-trail-answer = Risposta
bot-trail-report = Resoconto
bot-trail-refused = Rifiutato
bot-trail-allowed = Consentito
bot-trail-declined = Negato
bot-trail-failed = Nessuna risposta
bot-trail-limit = Limite
bot-trail-resumed = Ripreso
bot-trail-changed = Staff modificato
bot-trail-changed-outside = Modificato fuori da Trek
## Choosing the staff

bot-staff-current = Lo staff
bot-staff-choose-note = Rivolgi le richieste al coordinatore, un bot di Trek con accesso in sola lettura. Non può modificare file né eseguire comandi. Solo il coordinatore può assegnare compiti agli altri bot, che mantengono i propri permessi.
bot-staff-needs-two = Uno staff ha almeno due bot. Creane un altro con «{ bot-new }».
bot-staff-routine = Una routine di Grok Bot: i suoi compiti escono da Trek
bot-staff-on-it = { $bot }, nello staff
bot-staff-limits = Limiti
bot-staff-limits-note = { $each } al giorno per ogni bot e { $all } per tutti insieme, poi si fermano fino a domani o finché non ne concedi altri. Le routine di Grok Bot avviano al massimo { $runs } esecuzioni all’ora.
bot-staff-limits-today = Oggi: { $spent } di { $limit }.
bot-staff-start = Avvia lo staff
bot-staff-role = Il suo ruolo nello staff
bot-role-lead = Capo dello staff
bot-role-digest = Riepilogo del prodotto
bot-role-writing = Scrittura
bot-role-research = Ricerca
bot-role-everyday = Attività quotidiane
bot-staff-role-own = Scegli un nome…
bot-staff-role-use = Usa
bot-staff-lead-left = Il suo coordinatore ha lasciato lo staff.
bot-staff-left = Ha lasciato lo staff.
## How a request stands

bot-staff-nobody-answered = Nessuno ha risposto
bot-staff-reported-back = Ha riferito
bot-staff-cut-off = Trek è stato chiuso mentre era in corso
bot-staff-at-limit = Al limite di oggi
bot-some-bot = un bot
bot-staff-waiting-on = In attesa di { $bots }
bot-staff-reading = Lettura delle risposte
bot-staff-planning = Suddivisione del lavoro
bot-staff-handing-out = Assegnazione delle parti
bot-needs-you = Richiede il tuo intervento: { $ask }
bot-task-done-outside = Risposta ricevuta, da fuori Trek
bot-task-done = Risposta ricevuta
bot-task-failed = Nessuna risposta: { $why }
bot-task-unfinished = Non finito
bot-task-cut-off = Interrotto alla chiusura di Trek
bot-task-next = In coda dopo il compito in corso
bot-task-on-grok = In esecuzione su Grok Bot
bot-task-doing = Al lavoro: { $doing }
## The bots page: its fields

bot-field-instructions = Che cosa deve fare sempre
bot-field-description = Che cosa vede chi non ha ancora avviato il bot
bot-field-short = Una riga per il suo profilo
bot-field-commands =
    start - Avvia il bot
    help - Che cosa sa fare
bot-field-role = Il suo compito, ad es. Riepilogo settimanale
bot-field-staff-role = ad es. Assistenza
bot-field-schedule = daily 09:00, weekdays 08:30 o every 4h (vuoto: nessuna)
bot-field-routine = Che cosa fa quando si avvia da solo
bot-field-group = Note di rilascio
bot-field-memory = Aggiungi una nota, ad es. Le note di rilascio restano sotto le 200 parole
bot-field-rule = tool mcp__github__* o command git push
bot-field-vendor = Per download e ricavi
bot-field-feed-name = Come chiamarlo, ad es. Squadra di calcio
bot-field-feed = Incolla l’indirizzo del calendario (https o webcal)
bot-field-criteria = Quale lavoro, dove, con quale compenso e che cosa escludere
bot-field-people = Nomi, indirizzi o domini, separati da virgole
bot-field-about = Parole nell’oggetto, ad es. affitto, gita scolastica
bot-picture-use = Usa immagine
bot-paste-first = Incolla prima: { $credential }.
bot-credential = credenziali
bot-inbox-unread = Trek non può ancora cercare in quella casella: aprila prima in Impostazioni › { settings-page-connections }, o non indicare i mittenti delle email che lo avviano.
bot-inbox-pick = Scegli la casella in cui cerca, o non indicare i mittenti delle email che lo avviano.
bot-saved = Salvato.
## The list of bots

bot-row = { $bot }, { $status }
bot-row-new = { $bot }, { $status }, { $count ->
    [one] { $count } nuovo
   *[other] { $count } nuovi
}
bot-board = Colonne
bot-list-empty = Qui trovi i tuoi bot.
bot-list-no-match = Nessun bot con quel nome.
bot-platform-answered-by = { $platform } · risponde { $bot }
bot-row-settings = { $bot }: impostazioni
bot-browser-tip = Il browser di { $bot }: accedi ai siti al posto suo, o guardalo lavorare
## A bot's chat

bot-asked-from = Da { $chat }
bot-attached = Allegati: { $files }
bot-run-started = Esecuzione avviata: { $when }.
bot-run-replies-off = Esecuzione avviata: { $when }. La risposta è in Grok Bot: attiva «{ bot-replies }» nelle impostazioni per vedere qui le risposte.
bot-run-elsewhere = Esecuzione avviata: { $when }. La risposta è in Grok Bot.
bot-run-awaited = Esecuzione avviata: { $when }. La risposta arriva qui.
bot-run-unanswered = Esecuzione avviata: { $when }. Non è arrivata nessuna risposta: controlla che la routine abbia le istruzioni di Trek per rispondere (impostazioni › { bot-replies }).
bot-chat = Chat
bot-take-over = Prendi il controllo
bot-hello-trek = Chiedigli qualcosa: la risposta arriva qui.
bot-hello-trek-scheduled = { $bot } si avvia da solo, { $when }. Puoi chiedergli qualcosa anche adesso.
bot-hello-telegram = Quando qualcuno scrive a { $bot }, il messaggio compare qui e tu rispondi come il bot.
bot-hello-grok-replies = Invia per avviare la routine di { $bot } in Grok Bot. Quello che scrivi accompagna l’esecuzione come nota, e la risposta arriva qui.
bot-hello-grok = Invia per avviare la routine di { $bot } in Grok Bot. Quello che scrivi accompagna l’esecuzione come nota. Attiva «{ bot-replies }» nelle sue impostazioni per vedere qui le risposte.
bot-hello-mausbot = Chiedi qualcosa a { $bot }. Lavora in MausBot su questo computer, e la risposta compare qui.
bot-hello-other = Ancora niente con { $bot }.
bot-next-new-thread = Il tuo prossimo messaggio inizia un nuovo thread.
bot-attach-files = Allega file
bot-default-model = Il suo modello predefinito
bot-send-to = Invia a { $bot }
bot-board-back = Torna all’elenco
bot-board-note = Il bot che hai scelto e quelli più attivi di recente
## A routine's replies

bot-replies = Risposte
bot-replies-on = Le risposte arrivano qui
bot-replies-on-note = Tramite { $relay }. Ogni esecuzione include l’indirizzo a cui rispondere e il token di risposta del bot. Trek accetta solo risposte in testo semplice firmate con quel token.
bot-replies-why = Trek non ha modo di leggere in Grok Bot la risposta di un’esecuzione, quindi il bot la invia a un tuo relay, che Trek legge. Trek non gestisce server propri.
bot-relay = Relay
bot-relay-note = Il relay è un piccolo Worker di Cloudflare nel tuo account (docs/bot-replies.md): qui va il suo indirizzo. Conserva le risposte perché Trek le legga, e non può falsificarle.
bot-replies-turn-on = Attiva le risposte
bot-replies-paste = Chiedi a Grok Bot di modificare la routine e incolla questo testo nelle istruzioni. Il testo non contiene segreti. L’indirizzo a cui rispondere viene fornito a ogni esecuzione.
## A bot's settings

bot-of-trek = Uno dei bot di Trek
bot-on-platform = Su { $platform }
bot-role = Ruolo
bot-instructions = Istruzioni permanenti
bot-description = Descrizione
bot-short = Descrizione breve
bot-schedule-none = Nessuna pianificazione: si avvia quando gli chiedi qualcosa.
bot-schedule-paused = In pausa: la pianificazione aspetta finché non lo riprendi.
bot-schedule-next = Prossima esecuzione: { $when }.
bot-schedule = Pianificazione
bot-routine = Routine
bot-routine-each-time = Che cosa fa ogni volta
bot-routine-when = Quando si avvia
bot-save-to = Salva su { $platform }
bot-read-from = Leggi da { $platform }
bot-controls = Controlli
bot-lead-note = In una chat di gruppo riceve quello che scrivi senza @, e divide le richieste più grandi in parti per gli altri.
bot-run-now = Esegui ora
bot-run-now-replies = Avvia la routine in Grok Bot. La risposta arriva nella chat.
bot-run-now-grok = Avvia la routine in Grok Bot. La risposta compare lì.
bot-run-now-trek = Esegue subito l’attività pianificata.
bot-take-over-webhook = Rimuove il webhook del bot, così i suoi messaggi arrivano a Trek.
bot-take-over-other = Ferma prima l’altro programma. Poi Trek legge i messaggi del bot.
bot-open-grok = Apri in Grok Bot
bot-open-grok-note = La chat, la pianificazione e quello che fa la routine.
bot-remove-trek = Trek rimuove il bot e conserva i suoi thread.
bot-remove-told = Trek rimuove il bot. { $what }
bot-remove-muse = Trek rimuove il bot e chiude la sessione locale. Muse resta invariato.
bot-remove-other = Trek rimuove il bot ed elimina le sue credenziali { -credential-store(case: "da") }. Il bot resta disponibile sulla sua piattaforma.
bot-remove-sure = Rimuovere davvero?
bot-shuffle = A caso
bot-picture-yours = La tua immagine
## A new bot

bot-mail-none = Gli serve un account Gmail aggiunto a Trek.
bot-mail-add = Aggiungi Gmail
bot-mail-inbox = Casella
bot-can-use = Può usare
bot-starts-on-mail = Si avvia con un’email
bot-role-line = { $role }: { $note }
bot-works-in = Lavora in
bot-study-folder = { $folder } (la tua cartella di studio: le sue conversazioni sono sessioni di studio)
bot-agent-default = { $agent } (il tuo predefinito)
bot-runs-on = Eseguito su
bot-make = Crea { $bot }
bot-make-scheduled = Eseguilo secondo una pianificazione
bot-have-one = Hai già un bot?
bot-connect-it = Connettilo
bot-connect-one = Connettine uno da Telegram, MausBot, Manus, OpenAI, xAI, Grok Bot o dal tuo endpoint
bot-kinds = Tipi di bot
bot-kinds-note = Scegli un tipo da cui partire.
bot-kinds-all = Tutti i tipi
bot-all-kinds = Tutti i tipi di bot
bot-pick-kind = Scegli un altro tipo
bot-kind-first = Ideale per iniziare
bot-kind-first-row = { $role }: { $what }. Ideale per iniziare
bot-kind-does = Che cosa fa
bot-kind-make = Crea questo bot
bot-kind-change = Puoi cambiare tutto.
bot-kind-preview = { $role }, anteprima
bot-kind-said = { $role }. { $what } Si avvia: { $when }.
bot-hire-project-first = Scegli il progetto in cui lavora.
## A bot that looks after a project's code each week

bot-upkeep-study-folder = È la tua cartella di studio. Scegli un progetto di codice.
bot-upkeep-choose = Scegli progetto
bot-upkeep-choose-one = Scegli un progetto
bot-upkeep-folder = Un’altra cartella…
bot-upkeep-may-do = Che cosa può fare
bot-upkeep-every = { $weekday ->
    [1] Ogni lunedì
    [2] Ogni martedì
    [3] Ogni mercoledì
    [4] Ogni giovedì
    [5] Ogni venerdì
    [6] Ogni sabato
   *[7] Ogni domenica
}
bot-upkeep-at = Alle { $time }
bot-upkeep-ends = Ha una propria copia del progetto e apre al massimo una pull request in bozza. Non esegue merge, non rilascia e non commenta mai.
bot-upkeep-may = { $access } { bot-upkeep-ends }
bot-not-a-repository = { $folder } non è un repository git. Scegli un progetto che lo sia.
## Connecting a bot from elsewhere

bot-mausbot-get = Scarica MausBot
bot-mausbot-kept = Solo chat. L’accesso resta { -credential-store(case: "in") }, mai in un file o in un log.
bot-mausbot-connect = Connetti a MausBot
bot-mausbot-allow = Premi Consenti in MausBot
bot-mausbot-code = MausBot mostra questo codice nella richiesta di accesso per Trek. Verifica che i codici coincidano e premi «Consenti».
bot-mausbot-waiting = In attesa di autorizzazione
bot-back-to-new = Torna a { bot-new }
bot-connect = Connetti un bot
bot-connect-note = Scegli dove si trova. La sua chiave va { -credential-store(case: "in") } e da nessun’altra parte.
bot-back-to-platforms = Torna alle piattaforme
bot-connect-platform = Connetti un bot di { $platform }
bot-credential-label = Credenziali
bot-credential-note = Resta solo { -credential-store(case: "in") }. Mai in un file o in un log.
bot-credential-page = Dove si ottiene
bot-check = Controlla
bot-check-list = Controlla ed elenca i bot
bot-models = Può usare: { $models }
bot-grok-id-label = ID del bot (per «{ bot-open-grok }»)
bot-grok-id = ID del bot
bot-add = Aggiungi bot
bot-add-count = { $count ->
    [one] Aggiungi 1 bot
   *[other] Aggiungi { $count } bot
}
bot-empty-title = Dai un compito a un bot, e continuerà a svolgerlo.
bot-empty-note = Ricorda quello che gli dici, lavora quando glielo chiedi o secondo una pianificazione, e ti avvisa quando richiede il tuo intervento.
## A bot's state

bot-group-placeholder = Messaggio al gruppo · @ menziona un bot
bot-runs = Si avvia { $when }
bot-scheduled = Pianificato
bot-muse-role = L’assistente di Meta
bot-steps-before = { $count ->
    [one] e 1 passaggio precedente
   *[other] e { $count } passaggi precedenti
}
bot-steps = { $count ->
    [one] 1 passaggio
   *[other] { $count } passaggi
}
bot-steps-failed = { $steps }, { $failed ->
    [one] 1 non riuscito
   *[other] { $failed } non riusciti
}
bot-steps-said = Che cosa ha detto prima
bot-steps-hide = { $steps }: nascondi
bot-steps-show = { $steps }: mostra
bot-interrupted = Interrotto alla chiusura di Trek
bot-thinking = Ragionamento in corso…
bot-working = Al lavoro…
bot-status-idle = Inattivo
bot-status-timer = Pianificato
bot-finished-in = Finito in { $took }
bot-ask-run = Avvia { $bot } con una nota
bot-ask-as = Scrivi come { $bot }
bot-list-more = { $items } e { $count ->
    [one] un altro
   *[other] altri { $count }
}
bot-next-today = oggi alle { $time }
bot-next-day = { $weekday } { $day } { $month } alle { $time }
bot-next-soon = a breve
bot-clock-day = { $day } { $month }
bot-when-daily = ogni giorno alle { $time }
bot-when-weekdays = dal lunedì al venerdì alle { $time }
bot-when-weekly = { $weekday ->
    [1] ogni lunedì
    [2] ogni martedì
    [3] ogni mercoledì
    [4] ogni giovedì
    [5] ogni venerdì
    [6] ogni sabato
   *[7] ogni domenica
} alle { $time }
bot-when-hours = { $hours ->
    [1] ogni ora
   *[other] ogni { $hours } ore
}
bot-when-scheduled = Secondo una pianificazione
bot-when-email = Quando arriva un’email
bot-when-email-awaited = Quando arriva un’email che aspetti
bot-when-asked = Quando glielo chiedi
bot-when-asked-and-review = Quando glielo chiedi, e { $when } per il ripasso
bot-when-asked-or-set = Quando glielo chiedi, o secondo una pianificazione che imposti tu
## What a bot is doing now

bot-now-answered = Ha risposto, ed è ancora al lavoro
bot-now-writing = Scrittura della risposta
bot-now-next = Ragionamento sul prossimo passaggio
bot-now-offline = In attesa della connessione
bot-now-failed = Non è riuscito a finire
bot-now-reply-wanted = { $who } aspetta una risposta
bot-allow-early = L’ha chiesto solo ora. Leggi, poi premi di nuovo «{ rules-allow }».
bot-again-early = È appena finito. Premi «{ connections-try-again }» per inviarlo di nuovo.
bot-file-show = Mostra { $file } nella sua cartella
bot-files-more = { $count ->
    [one] e un altro
   *[other] e altri { $count }
}
## Bots at work: what goes wrong, and what their Activity and alerts say

bot-key-not-saved = Impossibile salvare la sua chiave: { $error }
bot-file-kept = Trek non è riuscito a leggere ciò che ha salvato per i tuoi bot. Riapri Trek, poi riprova.
bot-agent-cant-run = Il suo agente, { $agent }, ora non può essere eseguito. Accedi o attivalo in Impostazioni, oppure scegli un altro agente per questo bot.
bot-run-waits = La sua esecuzione è in attesa: { $why }
bot-run-not-written = Esecuzione in attesa. Trek non è riuscito a registrare l’avvio previsto: { $error }
bot-name-needed = Dai un nome al bot.
bot-no-credential-needed = I bot di Trek non hanno bisogno di credenziali.
bot-not-here = Quel bot non è più qui.
bot-key-needed = Incolla prima la sua chiave.
bot-log-connected-again = Riconnesso
bot-log-added = Aggiunto
bot-log-added-from = Aggiunto da { $platform }
bot-agent-refused = { $agent } usa anche le connessioni configurate nelle proprie impostazioni. Trek non può limitarne l’accesso alle sole connessioni autorizzate per il bot. Scegli Claude Code o Codex.
bot-log-made = Creato in Trek
bot-log-key-again = Credenziali fornite di nuovo
bot-log-task = Ha ricevuto un compito
bot-paused-send = Questo bot è in pausa: riprendilo per inviare.
bot-replies-no-token = Il suo token di risposta non è disponibile. Sblocca { -credential-store }, oppure disattiva e riattiva «{ bot-replies }» nelle impostazioni.
bot-mausbot-sign-in-gone = L’accesso di Trek a MausBot non è più { -credential-store(case: "in") }. Connetti di nuovo MausBot (Nuovo bot › Connetti).
bot-credential-gone-again = Le sue credenziali non sono più { -credential-store(case: "in") }: rimuovi il bot e aggiungilo di nuovo.
bot-credential-gone = Le sue credenziali non sono più { -credential-store(case: "in") }.
bot-platform-unreached = Trek non riesce a raggiungere la sua piattaforma.
bot-gone = Quel bot non c’è più.
bot-picture-not-copied = Impossibile copiare l’immagine: { $error }
bot-folder-gone = Avvio non riuscito: la sua cartella { $folder } non c’è più. Rimettila al suo posto, o scegline un’altra nelle sue impostazioni.
bot-thread-not-started = Impossibile avviare il suo thread: { $error }
bot-log-routine = Ha eseguito la sua routine
bot-log-conversation = Ha iniziato una conversazione
bot-log-setup = Configurazione modificata
bot-no-adapter = Nessun adattatore per questa piattaforma.
bot-log-setup-failed = Impossibile modificare la sua configurazione: { $error }
bot-trek-closed = Trek è stato chiuso.
bot-routine-needed = Dagli prima una routine (Configura): che cosa fare quando si avvia.
bot-log-run = Ha avviato un’esecuzione
bot-log-took-over = Trek ne ha preso il controllo
bot-replies-only-grok = Solo una routine di Grok Bot risponde in questo modo.
bot-log-replies-on = Risposte attivate, tramite { $relay }
bot-log-replies-off = Risposte disattivate
bot-log-replies-set-aside = { $count ->
    [one] Scartato 1 messaggio
   *[other] Scartati { $count } messaggi
} dal suo relay di risposte: non è la sua risposta firmata a un’esecuzione avviata da Trek
bot-alert-someone = Qualcuno
bot-alert-wrote = { $who } ha scritto a { $bot }
## A bot in a chat app: how Trek reads it

bot-reading-paused = In pausa. I messaggi aspettano su { $app } finché non lo riprendi.
bot-reading-connected = Connesso a { $app }.
bot-reading-retrying = Impossibile raggiungere { $app }: { $why }. Nuovo tentativo tra { $seconds } s. Nel frattempo i messaggi aspettano lì.
bot-reading-connecting = Connessione a { $app } in corso…
bot-conflict-still = Un altro programma legge ancora i messaggi di questo bot, quindi «{ bot-take-over }» non ha funzionato. Fermalo dove è in esecuzione (un altro computer o un server), poi premi di nuovo «{ bot-take-over }».
bot-unreached = Impossibile raggiungere { $app }. Nuovo tentativo tra { $seconds } s. Nel frattempo i messaggi aspettano lì.
bot-log-answers = Risponde { $bot } al posto suo
bot-log-you-answer = Rispondi tu al posto suo, da Trek
bot-log-unpaired = Abbinamento con { $name } annullato
bot-log-reached-again = { $platform } è di nuovo raggiungibile
bot-log-unreached = Impossibile raggiungere { $platform }: { $why }
bot-log-paired = Abbinato a { $person }
bot-alert-paired = Nuovo abbinamento a { $bot } su { $platform }: { $person }
bot-log-no-answer = Impossibile rispondere nella chat: { $error }
bot-log-chat-allowed = Consentito dalla chat: { $what }
bot-log-chat-denied = Negato dalla chat: { $what }
bot-log-remembered = Ha memorizzato: { $note }
## A group's chat: why it stopped

bot-group-only-trek = Solo i bot di Trek possono stare in un gruppo.
bot-group-gone = Quel gruppo non c’è più.
bot-group-cannot-run = qui non può funzionare.
bot-log-joined-group = Si è unito al gruppo { $group }
bot-group-no-thread = il suo thread non è partito: { $error }
bot-group-skipped = si è fermato prima di rispondere.
bot-group-was-stopped = è stato interrotto.
bot-group-thread-failed = il suo thread non è riuscito.
## The card for a bot's call to a connection, and what its Activity keeps of it

asks-always-bot = ciò che un bot invia, rende definitivo, elimina, compra o condivide
bot-card-who-unsaid = La chiamata non specifica il destinatario.
bot-card-address-out = L’indirizzo viene inviato all’esterno: controlla che non contenga nulla di tuo.
bot-wants-open-address = { $bot } vuole aprire un indirizzo con { $server }
bot-wants-change-shared-event = { $bot } vuole modificare un evento con altre persone
bot-wants-send = { $bot } vuole inviare qualcosa che arriva a un’altra persona
bot-wants-submit = { $bot } vuole inviare un modulo o confermare un’operazione definitiva
bot-wants-delete = { $bot } vuole eliminare qualcosa
bot-wants-spend = { $bot } vuole spendere denaro
bot-wants-share = { $bot } vuole cambiare chi può vedere o fare qualcosa
bot-wants-calendar = { $bot } vuole modificare il tuo calendario
bot-log-connection-removed = Non ha più { $name }: è stata rimossa dalle connessioni
bot-log-access-changed = Accesso modificato
bot-log-changed-outside = Le modifiche fatte fuori da Trek ora sono in uso
bot-log-blocked = Bloccato { $tool } su { $server }: { $why }
bot-log-you-allowed = Hai consentito { $tool }
bot-log-you-declined = Hai negato { $tool }
bot-log-you-silent = Non hai risposto a { $tool }
## The cards of a bot with the Career template

bot-wants-read-cv = { $bot } vuole leggere il tuo CV e le tue bozze
bot-card-cv-started = Il bot si è avviato automaticamente in risposta a un messaggio altrui. Potrebbe includere nei suoi testi i dati che legge qui. Autorizza l’accesso solo se il compito richiede il tuo CV.
bot-card-cv-chat = Il bot potrebbe includere i dati che legge qui nella risposta in chat. Autorizza l’accesso solo se il destinatario sei tu o una persona a cui mostreresti il tuo CV.
bot-wants-open-page = { $bot } vuole aprire una pagina
bot-card-page = Trek legge questa pagina per il bot, senza accedere. L’indirizzo viene inviato a { $site }: controlla che non contenga nulla di tuo.
bot-wants-profile-pr = { $bot } vuole aprire una pull request sul tuo profilo GitHub
bot-card-profile-pr = Apre una pull request su { $repository }. Tutti possono vederla, e sul tuo profilo non cambia nulla finché non esegui il merge.
bot-card-profile-file = { $file } (− tolto, + aggiunto):
bot-card-profile-endings = Anche i caratteri di fine riga verranno uniformati.
bot-card-description = Descrizione: { $description }
bot-log-read-page = Ha letto una pagina su { $site }
bot-log-opened = Ha aperto { $address }
bot-log-weekly-on = Controllo settimanale attivato
bot-log-weekly-off = Controllo settimanale disattivato
bot-log-weekly = Il suo controllo settimanale
## Muse using Trek: what goes wrong, and what its Activity keeps

asks-always-muse = ciò che Muse fa qui
asks-always-muse-threads = ciò che fanno i thread di Muse
bot-muse-allow-first = macOS ha bisogno del tuo permesso perché Trek legga le sue chiavi: premi «{ managers-allow-access }».
bot-muse-add-first = Aggiungi prima Muse.
bot-muse-no-worker = Impossibile creare il Worker: { $error }
bot-muse-reading-keys = Trek sta ancora leggendo le chiavi di Muse. Riprova tra un attimo.
bot-muse-bad-address = L’indirizzo è quello mostrato da wrangler, come { $example }.
bot-muse-keys-kept = Impossibile sostituire le chiavi: { $error }
bot-muse-trouble = Non raggiunge Trek
bot-log-muse-on = Attivato
bot-log-muse-off = Disattivato
bot-log-muse-off-phone = Disattivato dal telefono
bot-log-muse-key = Chiave di Muse sostituita
bot-log-muse-was-off = Muse è stato disattivato.
bot-log-muse-key-replaced = La chiave di Muse è stata sostituita.
bot-log-muse-changed = Messaggio «{ $title }»: non eseguito. Il suo agente o il suo accesso è cambiato mentre Muse aspettava.
bot-log-muse-unanswered = { $what }: nessuna risposta
bot-log-muse-old-key = Rifiutata una chiamata con una chiave che Trek non accetta più
bot-log-muse-too-many = Rifiutate: troppe chiamate in un minuto
bot-log-muse-unreadable = Rifiutata una chiamata che Trek non è riuscito a leggere
bot-log-muse-again = { $what }: chiesto di nuovo
bot-log-muse-refused = { $what }: rifiutato. { $why }
bot-log-muse-allowed = { $what }: consentito
bot-muse-in-project = { $what } in «{ $project }»
## What Muse did in Trek, in its Activity: before ": allowed", ": refused" and the like

bot-muse-list-projects = Elencare i progetti
bot-muse-list-threads = Elencare i thread
bot-muse-read-thread = Leggere un thread
bot-muse-read-transcript = Leggere una trascrizione
bot-muse-look-files = Visualizzare i file modificati
bot-muse-read-diff = Leggere un diff
bot-muse-look-sub-agents = Consultare l’elenco dei subagenti
bot-muse-look-background = Consultare le attività in background
bot-muse-list-needs-you = Elencare ciò che richiede il tuo intervento
bot-muse-see-new = Vedere le novità
bot-muse-search = Cercare nei thread
bot-muse-look-usage = Controllare l’utilizzo
bot-muse-look-basecamp = Aprire { sidebar-basecamp }
bot-muse-read-notes = Leggere le note
bot-muse-look-bots = Consultare l’elenco dei bot
bot-muse-look-staff = Consultare i dati dello staff
bot-muse-look-settings = Consultare le impostazioni
bot-muse-list-models = Elencare i modelli
bot-muse-look-connections = Consultare le connessioni
bot-muse-search-catalog = Cercare nel catalogo
bot-muse-list-computers = Elencare i computer
bot-muse-list-requests = Elencare le sue richieste
bot-muse-start-thread = Avviare un thread
bot-muse-send-message = Inviare un messaggio
bot-muse-message-bot = Scrivere a un bot
bot-muse-stop-thread = Interrompere un thread
bot-muse-change-thread = Modificare un thread
bot-muse-change-setting = Modificare un’impostazione
bot-muse-write-note = Scrivere una nota
bot-muse-change-note = Modificare una nota
bot-muse-pause-bot = Mettere in pausa un bot
bot-muse-pause-staff = Mettere in pausa lo staff
bot-muse-connection-off = Disattivare una connessione
bot-muse-answer-agent = Rispondere a un agente
bot-muse-change-access = Modificare l’accesso
bot-muse-act-thread = Intervenire su un thread
bot-muse-use-git = Usare git
bot-muse-change-connection = Modificare una connessione
bot-muse-hire-bot = Aggiungere un bot
bot-muse-change-bot = Modificare un bot
bot-muse-ask-staff = Chiedere allo staff
bot-muse-answer-for-bot = Rispondere al posto di un bot
bot-muse-change-staff = Modificare lo staff
bot-muse-change-trek = Modificare Trek
## What Muse has done in Trek

bot-deed-rename = { $how ->
    [wants] Muse vuole rinominare { $name } in { $to }
    [did] Rinominato { $name } in { $to }.
   *[does] Rinominare { $name } in { $to }
}
bot-deed-pin = { $how ->
    [wants] Muse vuole fissare { $name }
    [did] Fissato { $name }.
   *[does] Fissare { $name }
}
bot-deed-unpin = { $how ->
    [wants] Muse vuole rimuovere { $name } dai fissati
    [did] Rimosso { $name } dai fissati.
   *[does] Rimuovere { $name } dai fissati
}
bot-deed-settle = { $how ->
    [wants] Muse vuole segnare { $name } come concluso
    [did] Segnato { $name } come concluso.
   *[does] Segnare { $name } come concluso
}
bot-deed-unsettle = { $how ->
    [wants] Muse vuole togliere { $name } dai conclusi
    [did] Tolto { $name } dai conclusi.
   *[does] Togliere { $name } dai conclusi
}
bot-deed-archive = { $how ->
    [wants] Muse vuole archiviare { $name }
    [did] Archiviato { $name }.
   *[does] Archiviare { $name }
}
bot-deed-wake = { $how ->
    [wants] Muse vuole riattivare { $name }
    [did] Riattivato { $name }.
   *[does] Riattivare { $name }
}
bot-deed-at-reset = { $how ->
    [wants] Muse vuole far continuare { $name } al ripristino del limite
    [did] { $name } continua al ripristino del limite.
   *[does] Far continuare { $name } al ripristino del limite
}
bot-deed-not-at-reset = { $how ->
    [wants] Muse vuole lasciare { $name } in attesa anche dopo il ripristino del limite
    [did] { $name } resta in attesa anche dopo il ripristino del limite.
   *[does] Lasciare { $name } in attesa anche dopo il ripristino del limite
}
bot-deed-try-again = { $how ->
    [wants] Muse vuole riprovare subito nel thread { $name }
    [did] Nuovo tentativo avviato nel thread { $name }.
   *[does] Riprovare subito nel thread { $name }
}
bot-deed-resume = { $how ->
    [wants] Muse vuole riprendere { $name }
    [did] Ripreso { $name }.
   *[does] Riprendere { $name }
}
bot-deed-compact = { $how ->
    [wants] Muse vuole compattare { $name }
    [did] Chiesto all’agente di { $name } di compattarlo.
   *[does] Compattare { $name }
}
bot-deed-unqueue = { $how ->
    [wants] Muse vuole rimuovere un messaggio dalla coda di { $name }
    [did] Rimosso un messaggio dalla coda di { $name }.
   *[does] Rimuovere un messaggio dalla coda di { $name }
}
bot-deed-agent = { $how ->
    [wants] Muse vuole spostare { $name } su { $agent }
    [did] { $name } continua con { $agent } dal prossimo messaggio.
   *[does] Spostare { $name } su { $agent }
}
bot-deed-model = { $how ->
    [wants] Muse vuole passare { $name } a { $model }
    [did] Passato { $name } a { $model }.
   *[does] Passare { $name } a { $model }
}
bot-deed-effort = { $how ->
    [wants] Muse vuole impostare il ragionamento di { $name } su { $effort }
    [did] Impostato il ragionamento di { $name } su { $effort }.
   *[does] Impostare il ragionamento di { $name } su { $effort }
}
bot-deed-plan-on = { $how ->
    [wants] Muse vuole attivare la modalità piano di { $name }
    [did] Attivata la modalità piano di { $name }.
   *[does] Attivare la modalità piano di { $name }
}
bot-deed-plan-off = { $how ->
    [wants] Muse vuole disattivare la modalità piano di { $name }
    [did] Disattivata la modalità piano di { $name }.
   *[does] Disattivare la modalità piano di { $name }
}
bot-deed-delete = { $how ->
    [wants] Muse vuole eliminare { $name }
    [did] Eliminato { $name }.
   *[does] Eliminare { $name }
}
bot-deed-undo-turn = { $how ->
    [wants] Muse vuole annullare l’ultimo turno di { $name }
    [did] Annullato l’ultimo turno di { $name }.
   *[does] Annullare l’ultimo turno di { $name }
}
bot-deed-retry-turn = { $how ->
    [wants] Muse vuole riprovare l’ultimo turno di { $name }
    [did] Riprovato l’ultimo turno di { $name }.
   *[does] Riprovare l’ultimo turno di { $name }
}
bot-deed-fork = { $how ->
    [wants] Muse vuole creare una diramazione di { $name }
    [did] Creata una diramazione di { $name }.
   *[does] Creare una diramazione di { $name }
}
bot-deed-stop-background = { $how ->
    [wants] Muse vuole interrompere un’attività in background di { $name }
    [did] Interrotta un’attività in background di { $name }.
   *[does] Interrompere un’attività in background di { $name }
}
bot-deed-stop-sub-agent = { $how ->
    [wants] Muse vuole interrompere un subagente di { $name }
    [did] Interrotto un subagente di { $name }.
   *[does] Interrompere un subagente di { $name }
}
bot-deed-send-checks = { $how ->
    [wants] Muse vuole inviare i controlli non riusciti a { $name }
    [did] Inviati i controlli non riusciti a { $name }.
   *[does] Inviare i controlli non riusciti a { $name }
}
bot-deed-other-account = { $how ->
    [wants] Muse vuole far continuare { $name } con un altro account
    [did] { $name } continua con un altro account.
   *[does] Far continuare { $name } con un altro account
}
bot-deed-new-access = { $how ->
    [wants] Muse vuole avviare ogni nuovo thread con «{ $level }»
    [did] I nuovi thread si avviano con «{ $level }».
   *[does] Avviare ogni nuovo thread con «{ $level }»
}
bot-deed-access = { $how ->
    [wants] Muse vuole impostare il livello di accesso di { $name } su «{ $level }»
    [did] Livello di accesso di { $name } impostato su «{ $level }».
   *[does] Impostare il livello di accesso di { $name } su «{ $level }»
}
bot-deed-answer = { $how ->
    [wants] Muse vuole rispondere a { $name }
    [did] Risposto a { $name }.
   *[does] Rispondere a { $name }
}
bot-deed-plan-approve = { $how ->
    [wants] Muse vuole approvare il piano di { $name }
    [did] Approvato il piano di { $name }.
   *[does] Approvare il piano di { $name }
}
bot-deed-plan-change = { $how ->
    [wants] Muse vuole chiedere modifiche al piano di { $name }
    [did] Chieste modifiche al piano di { $name }.
   *[does] Chiedere modifiche al piano di { $name }
}
bot-deed-push = { $how ->
    [wants] Muse vuole fare il push di { $name }
    [did] Fatto il push di { $name }.
   *[does] Fare il push di { $name }
}
bot-deed-switch-branch = { $how ->
    [wants] Muse vuole passare { $name } a un altro branch
    [did] Passato { $name } a un altro branch.
   *[does] Passare { $name } a un altro branch
}
bot-deed-merge-worktree = { $how ->
    [wants] Muse vuole eseguire il merge del worktree di { $name }
    [did] Eseguito il merge del worktree di { $name }.
   *[does] Eseguire il merge del worktree di { $name }
}
bot-deed-remove-worktree = { $how ->
    [wants] Muse vuole rimuovere il worktree di { $name }
    [did] Rimosso il worktree di { $name }.
   *[does] Rimuovere il worktree di { $name }
}
bot-deed-new-model = { $how ->
    [wants] Muse vuole cambiare il modello dei nuovi thread di { $agent } in { $model }
    [did] Cambiato il modello dei nuovi thread di { $agent } in { $model }.
   *[does] Cambiare il modello dei nuovi thread di { $agent } in { $model }
}
bot-deed-own-model = { $how ->
    [wants] Muse vuole usare il modello predefinito nei nuovi thread di { $agent }
    [did] Impostato il modello predefinito nei nuovi thread di { $agent }.
   *[does] Usare il modello predefinito nei nuovi thread di { $agent }
}
bot-deed-new-effort = { $how ->
    [wants] Muse vuole impostare il ragionamento dei nuovi thread su { $effort }
    [did] Impostato il ragionamento dei nuovi thread su { $effort }.
   *[does] Impostare il ragionamento dei nuovi thread su { $effort }
}
bot-deed-write-note = { $how ->
    [wants] Muse vuole scrivere una nota
    [did] Scritta la nota { $title }.
   *[does] Scrivere una nota
}
bot-deed-change-note = { $how ->
    [wants] Muse vuole sovrascrivere la nota { $title }
    [did] Modificata la nota { $title }.
   *[does] Sovrascrivere la nota { $title }
}
bot-deed-delete-note = { $how ->
    [wants] Muse vuole eliminare la nota { $title }
    [did] Eliminata la nota { $title }.
   *[does] Eliminare la nota { $title }
}
bot-deed-pause-bot = { $how ->
    [wants] Muse vuole mettere in pausa il bot { $bot }
    [did] Messo in pausa il bot { $bot }.
   *[does] Mettere in pausa il bot { $bot }
}
bot-deed-resume-bot = { $how ->
    [wants] Muse vuole riprendere il bot { $bot }
    [did] Ripreso il bot { $bot }.
   *[does] Riprendere il bot { $bot }
}
bot-deed-remove-bot = { $how ->
    [wants] Muse vuole rimuovere il bot { $bot }
    [did] Rimosso il bot { $bot }.
   *[does] Rimuovere il bot { $bot }
}
bot-deed-hire-bot = { $how ->
    [wants] Muse vuole aggiungere il bot { $bot }
    [did] Aggiunto il bot { $bot }.
   *[does] Aggiungere il bot { $bot }
}
bot-deed-tell-bot = { $how ->
    [wants] Muse vuole inviare un messaggio al bot { $bot }
    [did] Inviato un messaggio al bot { $bot }.
   *[does] Inviare un messaggio al bot { $bot }
}
bot-deed-pause-staff = { $how ->
    [wants] Muse vuole mettere in pausa lo staff
    [did] Messo in pausa lo staff.
   *[does] Mettere in pausa lo staff
}
bot-deed-resume-staff = { $how ->
    [wants] Muse vuole riprendere lo staff
    [did] Ripreso lo staff.
   *[does] Riprendere lo staff
}
bot-deed-ask-staff = { $how ->
    [wants] Muse vuole inviare una richiesta allo staff
    [did] Richiesta inviata allo staff.
   *[does] Inviare una richiesta allo staff
}
bot-deed-staff-more = { $how ->
    [wants] Muse vuole aumentare di { $amount } il limite di spesa di oggi per lo staff
    [did] Limite di spesa di oggi per lo staff aumentato di { $amount }.
   *[does] Aumentare di { $amount } il limite di spesa di oggi per lo staff
}
bot-deed-bot-more = { $how ->
    [wants] Muse vuole aumentare di { $amount } il limite di spesa di oggi per { $bot }
    [did] Limite di spesa di oggi per { $bot } aumentato di { $amount }.
   *[does] Aumentare di { $amount } il limite di spesa di oggi per { $bot }
}
bot-deed-staff-stop = { $how ->
    [wants] Muse vuole interrompere una richiesta a cui lo staff sta lavorando
    [did] Interrotta la richiesta allo staff.
   *[does] Interrompere una richiesta a cui lo staff sta lavorando
}
bot-deed-staff-go-on = { $how ->
    [wants] Muse vuole far riprendere allo staff una richiesta interrotta
    [did] Lo staff ha ripreso la richiesta interrotta.
   *[does] Far riprendere allo staff una richiesta interrotta
}
bot-deed-part-send = { $how ->
    [wants] Muse vuole inviare il compito a { $bot }
    [did] Compito inviato a { $bot }.
   *[does] Inviare il compito a { $bot }
}
bot-deed-part-refuse = { $how ->
    [wants] Muse vuole rifiutare l’invio di un compito a { $bot }
    [did] Invio del compito a { $bot } rifiutato.
   *[does] Rifiutare l’invio di un compito a { $bot }
}
bot-deed-part-skip = { $how ->
    [wants] Muse vuole far continuare lo staff senza { $bot }
    [did] Lo staff continua senza { $bot }.
   *[does] Far continuare lo staff senza { $bot }
}
bot-deed-staff-set-up = { $how ->
    [wants] Muse vuole configurare lo staff
    [did] Configurato lo staff.
   *[does] Configurare lo staff
}
bot-deed-staff-change = { $how ->
    [wants] Muse vuole modificare la composizione dello staff
    [did] Composizione dello staff modificata.
   *[does] Modificare la composizione dello staff
}
bot-deed-connection-off = { $how ->
    [wants] Muse vuole disattivare { $name }
    [did] Disattivata { $name }.
   *[does] Disattivare { $name }
}
bot-deed-connection-on = { $how ->
    [wants] Muse vuole attivare { $name }
    [did] Attivata { $name }.
   *[does] Attivare { $name }
}
bot-deed-connection-fill = { $how ->
    [wants] Muse vuole compilare i campi di { $name }
    [did] Compilati i campi di { $name }.
   *[does] Compilare i campi di { $name }
}
bot-deed-connection-sign-in = { $how ->
    [wants] Muse vuole accedere a { $name }
    [did] Avviato l’accesso a { $name }.
   *[does] Accedere a { $name }
}
bot-deed-connection-sign-out = { $how ->
    [wants] Muse vuole uscire da { $name }
    [did] Disconnessione da { $name } effettuata.
   *[does] Uscire da { $name }
}
bot-deed-connection-remove = { $how ->
    [wants] Muse vuole rimuovere { $name }
    [did] Rimossa { $name }.
   *[does] Rimuovere { $name }
}
bot-deed-connection-add = { $how ->
    [wants] Muse vuole aggiungere la connessione { $name }
    [did] Aggiunta la connessione { $name }.
   *[does] Aggiungere la connessione { $name }
}
bot-deed-rule-add = { $how ->
    [wants] Muse vuole aggiungere una regola: { $rule }
    [did] Aggiunta una regola: { $rule }.
   *[does] Aggiungere una regola: { $rule }
}
bot-deed-rule-remove = { $how ->
    [wants] Muse vuole rimuovere una regola: { $rule }
    [did] Rimossa una regola: { $rule }.
   *[does] Rimuovere una regola: { $rule }
}
bot-deed-reset = { $how ->
    [wants] Muse vuole usare un ripristino del limite di { $agent }
    [did] Usato un ripristino del limite di { $agent }.
   *[does] Usare un ripristino del limite di { $agent }
}
bot-deed-default-agent = { $how ->
    [wants] Muse vuole avviare i nuovi thread con { $agent }
    [did] I nuovi thread si avviano con { $agent }.
   *[does] Avviare i nuovi thread con { $agent }
}
bot-deed-follow-steer = { $how ->
    [wants] Muse vuole inviare i messaggi durante il turno in corso
    [did] Ora l’agente riceve i messaggi durante il turno in corso.
   *[does] Inviare i messaggi durante il turno in corso
}
bot-deed-follow-queue = { $how ->
    [wants] Muse vuole mettere in coda i messaggi mentre l’agente lavora
    [did] I messaggi ora vanno in coda mentre l’agente lavora.
   *[does] Mettere in coda i messaggi mentre l’agente lavora
}
bot-deed-push-on = { $how ->
    [wants] Muse vuole attivare le notifiche sul tuo telefono
    [did] Attivate le notifiche sul tuo telefono.
   *[does] Attivare le notifiche sul tuo telefono
}
bot-deed-push-off = { $how ->
    [wants] Muse vuole disattivare le notifiche sul tuo telefono
    [did] Disattivate le notifiche sul tuo telefono.
   *[does] Disattivare le notifiche sul tuo telefono
}
bot-deed-push-away = { $how ->
    [wants] Muse vuole inviare le notifiche al tuo telefono solo quando non ci sei
    [did] Le notifiche arrivano al tuo telefono solo quando non ci sei.
   *[does] Inviare le notifiche al tuo telefono solo quando non ci sei
}
bot-deed-push-always = { $how ->
    [wants] Muse vuole inviare sempre le notifiche al tuo telefono
    [did] Le notifiche arrivano sempre al tuo telefono.
   *[does] Inviare sempre le notifiche al tuo telefono
}
bot-deed-push-server = { $how ->
    [wants] Muse vuole inviare le notifiche del tuo telefono tramite un altro server
    [did] Le notifiche del tuo telefono passano da un altro server.
   *[does] Inviare le notifiche del tuo telefono tramite un altro server
}
bot-deed-push-topic = { $how ->
    [wants] Muse vuole sostituire l’indirizzo a cui arrivano le notifiche del tuo telefono
    [did] Sostituito l’indirizzo a cui arrivano le notifiche del tuo telefono.
   *[does] Sostituire l’indirizzo a cui arrivano le notifiche del tuo telefono
}
bot-deed-settle-never = { $how ->
    [wants] Muse vuole impedire a Trek di segnare automaticamente i thread come conclusi
    [did] Trek non segnerà più automaticamente i thread come conclusi.
   *[does] Impedire a Trek di segnare automaticamente i thread come conclusi
}
bot-deed-interrupted-on = { $how ->
    [wants] Muse vuole attivare la ripresa automatica dei thread interrotti alla chiusura di Trek
    [did] Trek riprenderà automaticamente i thread interrotti alla chiusura.
   *[does] Attivare la ripresa automatica dei thread interrotti alla chiusura di Trek
}
bot-deed-interrupted-off = { $how ->
    [wants] Muse vuole disattivare la ripresa automatica dei thread interrotti alla chiusura di Trek
    [did] Trek non riprenderà automaticamente i thread interrotti alla chiusura.
   *[does] Disattivare la ripresa automatica dei thread interrotti alla chiusura di Trek
}
bot-deed-accounts-on = { $how ->
    [wants] Muse vuole far continuare i thread con un altro account quando raggiungono un limite
    [did] I thread continuano con un altro account quando raggiungono un limite.
   *[does] Far continuare i thread con un altro account quando raggiungono un limite
}
bot-deed-accounts-off = { $how ->
    [wants] Muse vuole che i thread non continuino con un altro account quando raggiungono un limite
    [did] I thread non continuano con un altro account quando raggiungono un limite.
   *[does] Non far continuare i thread con un altro account quando raggiungono un limite
}
bot-deed-snooze = { $how ->
    [wants] Muse vuole rimandare
    [did] Rimandato
   *[does] Rimandare
} { $name } { $until ->
    [hour] di un’ora
    [hours] di tre ore
    [tomorrow] a domattina
    [week] di una settimana
    [reset] al ripristino del limite
   *[time] a { $time }
}{ $how ->
    [did] .
   *[other] {""}
}
bot-deed-merge = { $how ->
    [wants] Muse vuole eseguire il merge
    [did] Ha avviato il merge
   *[does] Eseguire il merge
} { $kind ->
    [pr] della pull request
   *[run] dell’esecuzione
}{ $number } { $title }{ $how ->
    [did] .
   *[other] {""}
}
bot-deed-conflicts = { $how ->
    [wants] Muse vuole affidare a un agente la risoluzione dei conflitti e il push per
    [did] Un agente si occupa di risolvere i conflitti e fare il push per
   *[does] Affidare a un agente la risoluzione dei conflitti e il push per
} { $kind ->
    [pr] la pull request
   *[run] l’esecuzione
}{ $number } { $title }{ $how ->
    [did] .
   *[other] {""}
}
bot-deed-rerun = { $how ->
    [wants] Muse vuole rieseguire i controlli non riusciti
    [did] Rieseguiti i controlli non riusciti
   *[does] Rieseguire i controlli non riusciti
} { $kind ->
    [pr] della pull request
   *[run] dell’esecuzione
}{ $number } { $title }{ $how ->
    [did] .
   *[other] {""}
}
bot-deed-commit = { $how ->
    [wants] Muse vuole fare il commit di
    [did] Fatto il commit di
   *[does] Fare il commit di
} { $count } file in { $name }{ $how ->
    [did] .
   *[other] {""}
}
bot-deed-theme = { $how ->
    [wants] Muse vuole cambiare il tema di Trek in
    [did] Cambiato il tema di Trek in
   *[does] Cambiare il tema di Trek in
} { $theme ->
    [night] { settings-theme-night }
    [paper] { settings-theme-paper }
   *[system] quello del sistema
}{ $how ->
    [did] .
   *[other] {""}
}
bot-deed-notifications = { $how ->
    [wants] Muse vuole impostare le notifiche di Trek su
    [did] Impostate le notifiche di Trek su
   *[does] Impostare le notifiche di Trek su
} «{ $mode ->
    [off] { settings-notify-off }
    [banner] { settings-notify-banner }
    [sound] { settings-notify-sound }
   *[banner_and_sound] { settings-notify-banner-sound }
}»{ $how ->
    [did] .
   *[other] {""}
}
bot-deed-clone = { $how ->
    [wants] Muse vuole clonare il progetto
    [did] Clonato
   *[does] Clonare il progetto
} { $name }{ $how ->
    [did] .
   *[other] {""}
}{ $told ->
    [shared] {" "}È condiviso con Muse, come tutti i progetti.
    [not-shared] {" "}Per consentire a Muse di accedervi, devi condividerlo.
   *[no] {""}
}
bot-deed-settle-after = { $how ->
    [wants] Muse vuole che Trek segni i thread come conclusi dopo
    [did] Trek segna i thread come conclusi dopo
   *[does] Far segnare a Trek i thread come conclusi dopo
} { $days ->
    [one] 1 giorno
   *[other] { $days } giorni
}{ $how ->
    [did] .
   *[other] {""}
}
bot-muse-thread = { $name } ({ $project })
bot-muse-account = { $name } di { $account }
bot-muse-effort = { $effort ->
    [off] { effort-off }
    [minimal] { effort-minimal }
    [low] { effort-low }
    [medium] { effort-medium }
    [high] { effort-high }
    [xhigh] { effort-xhigh }
   *[max] { effort-max }
}
bot-muse-when = { $weekday } { $day } { $month }, { $time }
bot-muse-rule = { $verdict ->
    [allow] consentire sempre
    [ask] chiedere sempre conferma per
   *[deny] rifiutare sempre
} { $kind ->
    [command] il comando
    [edit] le modifiche a
    [fetch] la richiesta web a
   *[tool] il tool
} { $pattern }
bot-muse-wants-start = Muse vuole avviare questo thread
bot-muse-wants-send = Muse vuole inviare questo messaggio
bot-muse-wants-stop = Muse vuole interrompere questo thread
bot-log-muse-yes = { $what }: hai dato il consenso
bot-log-muse-yes-hour = { $what }: hai autorizzato anche i messaggi successivi nella stessa conversazione per un’ora
bot-log-muse-no = { $what }: hai rifiutato
bot-log-muse-not-done = { $what }: non eseguito. { $why }
bot-log-muse-with-yes = Lo hai consentito tu.
bot-log-muse-sent = Inviato un messaggio a { $name }.
bot-log-muse-hour = Hai consentito i messaggi per un’ora.
bot-log-muse-stopped = Interrotto { $name }.
## The lines of Muse's cards

bot-muse-card-project = Progetto: { $project }
bot-muse-card-agent = Agente: { $agent }
bot-muse-card-any-agent = Agente: quello che scegli per i nuovi thread, ora { $agent }
bot-muse-card-access = Accesso: { $level }
bot-muse-card-access-more = Accesso: { $level }, con le tue connessioni e i tool di Trek
bot-muse-card-gets-more = Avrà anche le tue connessioni e i tool di Trek.
bot-muse-card-effort = Ragionamento: { $effort }
bot-muse-card-plan = Modalità piano: attiva
bot-muse-card-worktree = Lavora in: un nuovo worktree
bot-muse-card-thread = Thread: { $name }
bot-muse-card-renamed = Muse l’ha rinominato: prima era { $name }.
bot-muse-card-turn = Richiesta del turno: { $text }
bot-muse-card-files-back = I file di cui Trek ha conservato una copia tornano com’erano prima del turno.
bot-muse-card-files-again = I file di cui Trek ha conservato una copia tornano com’erano prima del turno, e l’agente ricomincia.
bot-muse-card-failing = Non riusciti: { $checks }
bot-muse-card-account = Account: { $account }
bot-muse-card-now = Ora: { $now }
bot-muse-card-then = Poi: { $then }
bot-muse-card-commit = Ultimo commit: { $commit }
bot-muse-card-into = { $head } in { $base }
bot-muse-card-merged = Il suo branch viene eliminato dopo il merge.
bot-muse-card-branch = Branch: { $branch }
bot-muse-card-branch-stays = Branch: { $branch } (verrà mantenuto)
bot-muse-card-no-branch = nessun branch
bot-muse-card-branch-new = Il branch verrà creato sulla destinazione.
bot-muse-card-from = Da: { $from }
bot-muse-card-goes-to = Verso: { $to }
bot-muse-card-into-line = In: { $into }
bot-muse-card-commits = Commit: { $count }
bot-muse-card-file = - { $path }, { $is ->
    [new] nuovo
    [changed] modificato
    [deleted] eliminato
   *[renamed] rinominato
}, +{ $added } −{ $removed }
bot-muse-card-files-more = - e { $count ->
    [one] 1 altro
   *[other] altri { $count }
}
bot-muse-card-bot-goes = Trek eliminerà definitivamente i messaggi e i dati salvati dal bot.
bot-muse-card-bot-leaves = Il bot lascerà lo staff e interromperà i compiti assegnati dallo staff.
bot-muse-card-role = Ruolo: { $role }
bot-muse-card-runs = Pianificazione: { $schedule }
bot-muse-card-routine = Che cosa fa ogni volta:
bot-muse-card-instructions = Le sue istruzioni:
bot-muse-card-on = Su: { $platform }
bot-muse-card-uses = Può usare: { $connections }
bot-muse-card-staff-stops = Tutti i bot dello staff si fermano. Per avviare altre attività, riattiva lo staff.
bot-muse-card-its-request = Richiesta di Muse: { $request }
bot-muse-card-request = Richiesta: { $request }
bot-muse-card-staff-to = La richiesta viene inviata a { $bot }, che coordina lo staff e può assegnare compiti a:
bot-muse-card-bot-as = { $bot } come { $role }
bot-muse-card-bot-leads = { $bot } lo coordina
bot-muse-card-bot-new = { $bot } (nuovo membro). Permessi: { $can }
bot-muse-card-staff-gone = Questi bot lasceranno lo staff e interromperanno i compiti in corso per lo staff: { $bots }
bot-muse-card-staff-resumes = I bot riprendono le attività interrotte, tornano a ricevere messaggi e seguono di nuovo le pianificazioni.
bot-muse-card-limit = Nuovo limite per oggi: { $amount }
bot-muse-card-request-ends = I bot si fermeranno e non sarà possibile riprendere la richiesta.
bot-muse-card-leaves = { $agent }. Il compito verrà inviato fuori da questo computer.
bot-muse-card-address = Indirizzo: { $address }
bot-muse-card-runs-here = Viene eseguito su questo computer: { $command }
bot-muse-card-sign-in = L’accesso si apre nel browser di Trek.
bot-muse-card-keys-go = Vengono rimosse anche le sue chiavi e il suo accesso.
bot-muse-card-next-session = I tuoi agenti possono usarla dalla loro prossima sessione.
bot-muse-card-key-read = { $field }: { $reference }, letta da Trek
bot-muse-card-key-sent = La chiave viene inviata a { $host }.
bot-muse-card-clone-runs = Il codice del progetto potrebbe essere eseguito appena un agente inizia a lavorarci.
bot-muse-card-clone-shared = È condiviso con Muse, come tutti i progetti.
bot-muse-card-rule-holds = Vale per ogni agente, in ogni progetto.
bot-muse-card-rule-held = Valeva per ogni agente, in ogni progetto.
bot-muse-card-reset-spent = Il ripristino verrà consumato e non potrai recuperarlo.
bot-muse-card-push-says = Le notifiche indicano cosa stanno facendo i tuoi agenti.
bot-muse-card-push-new = Il nuovo indirizzo va inserito nell’app ntfy.
## Why a change of Muse's can't be undone

bot-undo-no-muse = Muse non è più in Trek.
bot-undo-already = È già stata annullata.
bot-undo-no-thread = Quel thread non c’è più.
bot-undo-not-paused = Non è più in pausa.
bot-undo-failed = Trek non è riuscito a ripristinarlo.
bot-undo-no-note = Quella nota non c’è più.
bot-undo-note-changed = La nota è stata modificata nel frattempo, quindi resta com’è.
bot-undo-no-bot = Quel bot non c’è più.
bot-undo-staff-look = Guardalo prima in Staff.
bot-undo-staff-resumed = Lo staff è stato ripreso nel frattempo, quindi resta com’è.
bot-undo-no-connection = Quella connessione non c’è più.
## The roles a new bot can start from

bot-role-brief = Controllo mattutino
bot-role-brief-note = Ogni mattina elenca ciò che richiede il tuo intervento nei tuoi progetti.
bot-role-brief-short = Elenca ciò che richiede il tuo intervento
bot-role-weekly = Riepilogo settimanale
bot-role-weekly-note = Ogni venerdì dice che cosa è stato fatto e che cosa resta aperto.
bot-role-weekly-short = Dice che cosa è stato fatto e che cosa resta aperto
bot-role-inbox = Assistente della posta
bot-role-inbox-note = Si avvia quando arriva un’email che aspetti e prepara la bozza della risposta.
bot-role-inbox-short = Prepara la bozza della tua risposta
bot-role-researcher = Fonti e fatti
bot-role-researcher-note = Cerca informazioni e risponde citando le fonti.
bot-role-researcher-short = Cerca informazioni e cita le fonti
bot-role-docs = Documenti e note
bot-role-docs-note = Tiene aggiornati README, changelog e note di rilascio.
bot-role-docs-short = Tiene aggiornati README e changelog
bot-role-reviewer = Revisione del codice
bot-role-reviewer-note = Cerca bug reali in diff e pull request.
bot-role-reviewer-short = Cerca bug reali in diff e pull request
bot-role-issues = Smistamento delle issue
bot-role-issues-note = Legge le nuove issue, riproduce i problemi segnalati e prepara bozze di risposta.
bot-role-issues-short = Riproduce i problemi segnalati e prepara bozze di risposta
bot-role-release = Controllo dei rilasci
bot-role-release-note = Controlla i merge e le esecuzioni non riuscite agli orari previsti.
bot-role-release-short = Controlla i merge e le esecuzioni non riuscite
bot-role-flaky = Correzione dei test instabili
bot-role-flaky-note = Ogni settimana trova un test che ogni tanto fallisce e ne corregge la causa.
bot-role-flaky-short = Corregge un test che ogni tanto fallisce
bot-role-dead-code = Rimozione del codice inutilizzato
bot-role-dead-code-note = Ogni settimana rimuove un po’ di codice inutilizzato.
bot-role-dead-code-short = Rimuove un po’ di codice inutilizzato
bot-role-stale-docs = Aggiornamento della documentazione
bot-role-stale-docs-note = Ogni settimana corregge la documentazione che non corrisponde più al codice.
bot-role-stale-docs-short = Corregge la documentazione che non corrisponde più al codice
bot-role-study = Compagno di studio
bot-role-study-note = Ti fa da tutor come { palette-study }, anche dal telefono.
bot-role-study-short = Ti fa da tutor, anche dal telefono
bot-role-career-note = Prepara bozze dal tuo CV, tiene aggiornati i tuoi profili e cerca offerte di lavoro. L’invio e le candidature restano a te.
bot-role-career-short = Prepara bozze dal tuo CV e cerca offerte di lavoro
bot-role-own-note = Scegli il ruolo e scrivi le istruzioni.
bot-role-own-short = Ruolo e istruzioni personalizzati
## What a bot can be given, by name

bot-tool-iphone = iPhone
bot-tool-app-store = App Store Connect
bot-tool-texts = Invio di SMS
bot-tool-profile = Profilo GitHub
bot-tool-jobs = Ricerca di lavoro
## The characters a bot can look like

bot-pal-kitten = Gattino
bot-pal-bunny = Coniglietto
bot-pal-axolotl = Axolotl
bot-pal-yeti = Yeti
bot-pal-frog = Rana
bot-pal-bear = Orso
bot-pal-dragon = Drago
bot-pal-fox = Volpe
bot-wears-scarf = Sciarpa
bot-wears-bow = Fiocco
bot-wears-headphones = Cuffie
bot-wears-glasses = Occhiali
bot-wears-bow-tie = Papillon
bot-wears-beanie = Berretto
