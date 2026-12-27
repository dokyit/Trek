## Navigation

settings-title = Impostazioni
settings-open-tooltip = Impostazioni (⌘,)
settings-back = Torna ai thread
settings-palette-page = Impostazioni: { $page }
settings-open-page = Apri { $page }
settings-group-project = Progetto
settings-group-app = App
settings-group-agents = Agenti
settings-group-your-data = I tuoi dati
settings-group-trek = Trek

settings-page-project = Progetto
settings-page-get-set-up = Configurazione
settings-page-general = Generali
settings-page-appearance = Aspetto
settings-page-notifications = Notifiche
settings-page-shortcuts = Scorciatoie da tastiera
settings-page-snapshots = Screenshot delle app
settings-page-plugins = Plugin
settings-page-agents = Agenti e abbonamenti
settings-page-models = Modelli
settings-page-permissions = Autorizzazioni
settings-page-skills = Skill
settings-page-connections = Connessioni
settings-page-tools = Tool
settings-page-passwords = Password e chiavi
settings-page-mobile = Telefono e computer
settings-page-import = Importa thread
settings-page-updates = Aggiornamenti
settings-page-privacy = Privacy
settings-page-about = Informazioni

## Page descriptions

settings-blurb-get-set-up = Completa la configurazione di Trek nell’ordine che preferisci. Puoi già avviare un thread.
settings-blurb-general = Impostazioni iniziali dei thread e comportamento del composer mentre un agente lavora.
settings-blurb-appearance = Tema, dimensione del testo, sfondo e animazioni.
settings-blurb-notifications = Come Trek ti avvisa quando un agente ha finito o aspetta una tua decisione.
settings-blurb-shortcuts = Tutte le scorciatoie da tastiera di Trek. Puoi modificarle una per una.
settings-blurb-snapshots = Screenshot che alleghi dal menu + del composer o con ⌘⇧S.
settings-blurb-plugins = Personalizza Trek con stili, animaletti, suoni e schermate.
settings-blurb-agents = Trek avvia gli agenti ufficiali dei provider con gli account che usi già, così puoi sfruttare i tuoi abbonamenti. Trek non legge né salva le credenziali.
settings-blurb-models = Oltre ai modelli in abbonamento nella sezione Agenti, puoi usarne altri a pagamento con una chiave API o gratis su { -this-computer }.
settings-blurb-permissions = Cosa può fare ogni agente senza chiederti il permesso.
settings-blurb-skills = Istruzioni che gli agenti possono caricare al bisogno. Se disattivi una skill, nessun agente la vedrà finché non la riattivi.
settings-blurb-connections = Altre app che gli agenti possono usare. Le connessioni attive qui sono disponibili in ogni nuovo thread.
settings-blurb-tools = { -os.kind ->
    [mac] Trek offre agli agenti i tool per usare il computer, il simulatore iOS, il browser, i video e i subagenti.
    [windows] Trek offre agli agenti i tool per usare il computer, il browser, i video e i subagenti.
   *[other] Trek offre agli agenti i tool per usare il browser, i video e i subagenti.
}
settings-blurb-passwords = Dove conservi password e chiavi. Gli agenti possono usarle solo con il tuo consenso.
settings-blurb-mobile = Segui i thread dal telefono, controlla il lavoro degli agenti, rispondi alle richieste e dai nuove istruzioni. Gli agenti continuano a lavorare su { -this-computer }.
settings-blurb-import = Trek legge i thread salvati dagli altri agenti su { -this-computer } senza modificarli. Puoi consultarli e continuarli qui.
settings-blurb-updates = Trek cerca aggiornamenti firmati, li prepara in background e li installa quando riavvii o chiudi l’app.
settings-blurb-updates-by-hand = Trek ti avvisa quando esce una nuova versione. La scarichi e la installi tu.
settings-blurb-privacy = Cosa condivide Trek con il suo sviluppatore se lo consenti e cosa non condivide mai.

## General

settings-general-language = Lingua
settings-general-language-note = Lingua dei menu e delle impostazioni di Trek. Gli agenti rispondono nella lingua in cui scrivi.
settings-general-language-system = Come il sistema
settings-general-language-system-is = Come il sistema ({ $language })

settings-general-agent = Agente
settings-general-agent-note = I nuovi thread partono con questo agente. Dal composer puoi scegliere qualsiasi agente installato.
settings-general-agent-last = Ultimo selezionato
settings-general-agent-last-note = I nuovi thread partono con l’agente, l’account, il modello e il livello di ragionamento selezionati per ultimi nel composer.
settings-general-model = Modello
settings-general-model-note = Lascia il modello predefinito per seguire le raccomandazioni dell’agente.
settings-general-model-default = Predefinito dell’agente
settings-general-effort = Livello di ragionamento
settings-general-effort-note = A livelli più alti il modello ragiona più a lungo prima di rispondere e consuma una quota maggiore del piano.
settings-general-recap = Chiedi un riepilogo agli agenti
settings-general-recap-note = Se ha apportato modifiche, l’agente apre la risposta finale con un riepilogo di cosa ha fatto, cosa resta da fare e cosa ha scoperto. Vale per le nuove sessioni.
settings-general-artifacts = Artefatti interattivi
settings-general-artifacts-note = Gli agenti possono includere HTML interattivo nella risposta, come un modello 3D, una simulazione o un resoconto a schede. Trek lo esegue in una vista web isolata. La pagina può caricare librerie da cdnjs e Google Fonts. Per altri siti ti chiede il permesso. Se disattivi l’opzione, gli agenti non ricevono queste istruzioni e vedi i blocchi come codice. Vale per le nuove sessioni.
settings-general-artifact-sites = Siti da cui le pagine possono caricare contenuti
settings-general-artifact-sites-note = Hai scelto «Consenti sempre» per questi siti. Ogni pagina creata da un agente può caricarne i contenuti senza chiederti il permesso.
settings-remove = Rimuovi

effort-off = Disattivato
effort-minimal = Minimo
effort-low = Basso
effort-medium = Medio
effort-high = Alto
effort-xhigh = Molto alto
effort-max = Massimo

settings-general-composer = Composer
settings-general-send-with = Invia con
settings-general-send-with-return = ↩ invia il messaggio, ⇧↩ va a capo.
settings-general-send-with-command = ↩ va a capo, ⌘↩ invia il messaggio.
settings-general-send-return = ↩ Invio
settings-general-send-command = ⌘↩ Comando-Invio
settings-general-send-enter = Invio
settings-general-send-ctrl-enter = Ctrl+Invio
settings-general-follow-up = Messaggi inviati mentre un agente lavora
settings-general-follow-up-note = Con «Guida» l’agente riceve il messaggio al prossimo passaggio. Con «Metti in coda» lo riceve a fine turno. Usa ⌥↩ per inviare un messaggio nell’altra modalità.
settings-general-steer = Guida
settings-general-queue = Metti in coda
settings-general-voice-send = Invia a voce
settings-general-voice-send-note = Se chiudi un messaggio dettato con «send it», Trek lo invia. Se disattivi l’opzione, quelle parole restano nel messaggio e lo invii tu.
settings-general-predict = Suggerisci mentre scrivo
settings-general-predict-what = Il testo grigio nel prompt completa la parola che stai scrivendo e compare solo quando è probabile che sia giusto. Tab o { $word } lo accetta, Esc lo scarta.
settings-general-predict-on-device = Il modello di Apple genera il suggerimento gratis su { -this-computer }. I dati restano qui.
settings-general-predict-local = Il modello { $model } genera il suggerimento tramite { $server } su { -this-computer }. I dati restano qui.
settings-general-predict-remote = Il modello { $model } usa { $server } all’indirizzo { $at }, esterno a { -this-computer }. Se attivi l’opzione, Trek invia gli ultimi messaggi del thread e ciò che digiti a { $at }.
settings-general-predict-none = Serve un modello locale. Su { -this-computer } nessun modello è pronto. { $why }
settings-general-compact = Compatta il contesto di Claude a
settings-general-compact-note = I modelli Claude riassumono la conversazione vicino a questa soglia di token, anche con un contesto da 1 milione. Se disattivi l’opzione, decide l’agente. La finestra impostata in Claude Code ha la precedenza. Vale per le nuove sessioni.
settings-off = Disattivato
settings-general-usage-limit = Al raggiungimento di un limite di utilizzo
settings-general-usage-limit-ask = Il thread va in pausa. Una barra sopra il prompt ti propone di riprenderlo quando il limite si azzera.
settings-general-usage-limit-resume = Il thread va in pausa e riprende da solo un minuto dopo l’azzeramento del limite.
settings-general-usage-limit-ask-option = Chiedi
settings-general-usage-limit-resume-option = Riprendi in automatico all’azzeramento
settings-general-wrap-up = Concludi prima di raggiungere il limite
settings-general-wrap-up-note = Quando l’agente si avvicina al limite, Trek gli chiede di completare la modifica in corso e indicare cosa resta da fare. Il thread va in pausa fino all’azzeramento. Vale per gli agenti che comunicano i consumi: Claude Code, Codex e Devin.
settings-general-resume = Riprendi i thread interrotti all’avvio
settings-general-resume-note = Se Trek si chiude durante un turno, al riavvio ti propone di riprendere i thread interrotti. Con questa opzione ripartono da soli. I thread in attesa di una risposta restano in attesa e quelli che hai fermato restano fermi.
settings-general-resume-message = Messaggio alla ripresa
settings-general-resume-message-note = Trek invia questo messaggio quando riprende un thread. Con «Riprendi» puoi modificarlo prima dell’invio.
settings-general-usage-card = Provider nella scheda Utilizzo
settings-general-usage-card-note = La scheda Utilizzo nella sidebar mostra fino a tre provider. «Automatico» mostra i primi tre con dati disponibili. Puoi sceglierli anche dal pulsante … della scheda.
settings-general-usage-automatic = Automatico
settings-general-usage-automatic-with = Automatico · { $names }
settings-general-usage-none = Nessuno
settings-general-usage-up-to-three = Fino a 3 alla volta
settings-general-usage-up-to-three-full = Fino a 3 alla volta. Prima deselezionane uno
settings-general-dictation = Dettatura
settings-general-dictation-downloading-note = { $model } trascrive la voce su { -this-computer }. Download del modello vocale in corso ({ $progress }).
settings-general-dictation-on-disk-note = { $model } trascrive la voce su { -this-computer }. L’audio resta qui. Il modello vocale occupa { $size }. Se lo rimuovi, al prossimo clic sul microfono Trek chiede prima di scaricarlo di nuovo.
settings-general-dictation-not-downloaded-note = { $model } trascrive la voce su { -this-computer }. L’audio resta qui. Al primo clic sul microfono Trek chiede prima di scaricare il modello vocale ({ $size }).
settings-general-dictation-downloading = Download in corso
settings-general-dictation-not-downloaded = Da scaricare

settings-general-inbox = Inbox
settings-general-auto-title = Assegna un titolo automatico ai thread
settings-general-auto-title-note = Dopo la prima risposta, un modello leggero e veloce genera un breve titolo usando il tuo account Claude Code. Se disattivi l’opzione, il titolo riprende l’inizio del primo messaggio.
settings-general-settle = Segna come conclusi i thread terminati
settings-general-settle-note = Dopo questo intervallo i thread già letti escono dall’inbox. I thread che aspettano una tua risposta non si concludono mai da soli.
settings-general-settle-never = Mai
settings-general-settle-days = { $days ->
    [one] 1 giorno
   *[other] { $days } giorni
}
settings-general-settle-week = 1 settimana
settings-general-settle-on-merge = Segna i thread come conclusi al merge
settings-general-settle-on-merge-note = Se un thread ha creato commit su un branch, si conclude quando unisci quel branch a quello predefinito, qui o su origin, oppure quando unisci il worktree dal tool Git.

settings-general-terminal = Terminale
settings-general-open-links = Apri link in
settings-general-open-links-ask = Fai ⌘-clic su un link nel terminale per aprirlo. La prima volta Trek ti chiede dove.
settings-general-open-links-built-in = Fai ⌘-clic su un link nel terminale per aprirlo nel tool Browser accanto alla chat.
settings-general-open-links-default = Fai ⌘-clic su un link nel terminale per aprirlo nel browser predefinito.
settings-general-open-links-ask-option = Chiedi
settings-general-open-links-built-in-option = Browser integrato
settings-general-open-links-default-option = Browser predefinito

settings-general-system = Sistema
settings-general-keep-awake = Mantieni attivo { -the-computer } mentre gli agenti lavorano
settings-general-keep-awake-note = Impedisce la sospensione per inattività finché non sono finiti tutti i turni in corso, e fino a 4 ore per una build o un test lasciati in esecuzione da un agente. Lo schermo può comunque spegnersi.
settings-general-stay-in-tray = Mantieni Trek nell’area di notifica quando chiudi la finestra
settings-general-stay-in-tray-note = { -os.kind ->
    [linux] Gli agenti continuano a lavorare e ricevi ancora le notifiche. Per tornare alla finestra, fai clic sull’icona nell’area di notifica o riapri Trek. Se disattivi l’opzione o manca l’area di notifica, chiudendo la finestra esci da Trek appena termina il lavoro in corso.
   *[other] Gli agenti continuano a lavorare e ricevi ancora le notifiche. Per tornare alla finestra, fai clic sull’icona nell’area di notifica o riapri Trek. Se disattivi l’opzione, chiudendo la finestra esci da Trek appena termina il lavoro in corso.
}
settings-general-stay-in-tray-needs-icon = Attiva l’{ -tray-icon } in Notifiche.
settings-general-setup = Configurazione
settings-general-setup-note = Configura agenti, chiavi, autorizzazioni e telefono nell’ordine che preferisci. Le impostazioni attuali restano valide.
settings-general-setup-again = Ripeti configurazione
settings-general-delete-all = Elimina tutti i dati di Trek
settings-general-delete-all-note = Trek elimina thread, impostazioni, note, chiavi, abbinamenti, log e tutti gli altri dati che conserva su questo computer, poi si chiude. I progetti e i relativi file restano. Prima di procedere, Trek elenca cosa eliminerà e cosa conserverà.
settings-general-delete-all-button = Elimina tutti i dati di Trek…

## Why the prediction is off (General › Predict what I'm typing)

predict-why-looking = Ricerca del modello locale di Apple in corso.
predict-why-off = Apple Intelligence è disattivata. Attivala in Impostazioni di Sistema › Apple Intelligence e Siri.
predict-why-downloading = Il download del modello locale di Apple è in corso. I suggerimenti saranno disponibili appena termina.
predict-why-ineligible = Questo Mac non può eseguire il modello locale di Apple.
predict-why-old = Il modello locale di Apple richiede macOS 26 o versioni successive.
predict-why-unavailable = Il modello locale di Apple non è disponibile.
predict-why-or-a-server = { $why } Puoi anche usare un server di modelli. Avvia Ollama, LM Studio o llama.cpp e attiva questa opzione.
predict-why-a-server = Avvia Ollama, LM Studio o llama.cpp e attiva questa opzione.

settings-scan-again = Cerca di nuovo
settings-shortcuts-refused-ok = OK
settings-browser-keep-tabs = Conserva le schede tra un avvio e l’altro
settings-adblock-import = Importa uBlock Origin…
settings-extensions-open = Estensioni…
settings-extensions = Estensioni
settings-keys-removing = Rimozione in corso…

settings-accounts-rename = Rinomina
settings-local-models-start = Avvia

## Get Set Up

settings-setup-done = Fatto

## Tools: the iOS Simulator, Android and the iPhone

settings-simulator = Simulatore iOS
settings-simulator-install-axe = Installa AXe
settings-project-name = Nome

settings-iphone-tools = Tool per iPhone
settings-iphone-tools-note = { -os.kind ->
    [windows] Gli agenti usano il tuo iPhone reale collegato via cavo: lo schermo (screenshot, elementi visibili, tocchi, scorrimenti, digitazione, tasti e Home, dopo aver montato l’immagine disco per sviluppatori nel tool iPhone), le app (per aprirne una o installarne una firmata per l’iPhone) e i file, tramite l’Apple Mobile Device Service installato da Dispositivi Apple. Un agente alla volta. L’installazione di app e la modifica dei file seguono il livello di accesso del thread. Vale per le nuove sessioni.
   *[other] Gli agenti usano il tuo iPhone reale collegato via cavo: lo schermo via USB, i tocchi e la digitazione come tastiera e mouse Bluetooth da abbinare una volta, le app e i file via cavo. Non servono Xcode né la modalità sviluppatore. Un agente alla volta. L’installazione di app e la modifica dei file seguono il livello di accesso del thread. Vale per le nuove sessioni.
}
settings-iphone-follow = { -os.kind ->
    [windows] Mostra il tool iPhone
   *[other] Mostra l’iPhone dal vivo
}
settings-iphone-follow-note = { -os.kind ->
    [windows] Quando l’agente del thread aperto inizia a usare l’iPhone, il tool iPhone si apre accanto alla chat con ciò che sta facendo e il pulsante «Ferma» per riprendere il telefono.
   *[other] Quando l’agente del thread aperto inizia a usare l’iPhone, il tool iPhone si apre accanto alla chat con lo schermo dal vivo e il pulsante «Ferma» per riprendere il telefono.
}

## Agent updates

settings-check-now = Controlla ora
settings-agent-updates-note = All’avvio e ogni 12 ore Trek confronta la CLI di ogni agente con la sua origine (npm, { $manager } o il produttore) e ogni agente aggiunto dall’ACP Registry con il registro. Gli aggiornamenti aspettano la fine dei turni in corso. { $last }
agent-updates-checking = Controllo in corso…
agent-updates-never-checked = Ancora nessun controllo.
agent-updates-checked = Controllato { $ago }.
agent-updates-checked-current = Controllato { $ago }: tutti gli agenti sono aggiornati.
agent-updates-checked-current-some = Controllato { $ago }: tutti gli agenti che Trek controlla sono aggiornati.
agent-updates-unchecked = Impossibile controllare { $names }.
agent-updates-unchecked-why = Impossibile controllare { $names }: { $why }.
agent-updates-unchecked-version = Impossibile controllare { $names }: { $count ->
    [one] non ha
   *[other] non hanno
} indicato la propria versione.
agent-updates-own-command = { $names } { $count ->
    [one] usa un tuo comando, che Trek non controlla.
   *[other] usano tuoi comandi, che Trek non controlla.
}
agent-updates-not-yet = { $names } { $count ->
    [one] non è ancora stato controllato: «Controlla ora» lo confronta.
   *[other] non sono ancora stati controllati: «Controlla ora» li confronta.
}
agent-updates-unknown = { $count ->
    [one] Trek non riesce a capire come è stato installato { $names }, quindi non lo controlla.
   *[other] Trek non riesce a capire come sono stati installati { $names }, quindi non li controlla.
}

## When something happened

share-link-when = Condiviso { $when }. «Aggiorna link» lo sostituisce con il thread com’è ora.
share-link-update = Aggiorna link
passwords-added = aggiunta { $when }
passwords-last-filled = ultimo utilizzo { $when }
settings-passkeys-used = ultimo uso { $when }
managers-key-used = { $allowed } · usata { $when }
managers-key-unused = { $allowed } · non ancora usata
settings-privacy-last-sent-what = { $when }, { $count ->
    [one] 1 evento, come è stato inviato
   *[other] { $count } eventi, come sono stati inviati
} (chiave del progetto di Trek abbreviata).
add-agent-registry-updated-now = Aggiornato adesso
add-agent-registry-updated-ago = Aggiornato { $time } fa
add-agent-registry-updated-on = Aggiornato: { $date }

## Paired phones, machines and people

mobile-connected-now = Connesso adesso
mobile-seen-now = Ultima connessione: adesso
mobile-seen-ago = Ultima connessione: { $time } fa
mobile-seen-on = Ultima connessione: { $date }
mobile-web-seen = Telecomando web · { $seen }
mobile-update-last = Ultimo aggiornamento: { $line } · { $when }
mobile-update-last-failed = Ultimo aggiornamento non riuscito: { $line } · { $when }
bot-paired-ago = Abbinamento: { $when }
seal-device = { $kind ->
    [phone] Un telefono abbinato
   *[computer] Un computer abbinato
} { $when ->
    [now] adesso
    [ago] { $time } fa
   *[on] in data { $time }
}. Potrebbe leggere i tuoi thread e dare il consenso al posto tuo.

## Liquid glass

settings-glass = Liquid Glass
settings-glass-covered = Il desktop traspare sfocato dalla finestra. L’effetto è nascosto mentre lo sfondo riempie la finestra.
settings-glass-frost = Satinatura
settings-glass-frost-note = «{ settings-glass-clear }» lascia vedere di più il desktop, «{ settings-glass-frosted }» mantiene di più il colore del tema.
settings-glass-clear = Trasparente
settings-glass-frosted = Satinato
settings-agent-updates-check = Cerca aggiornamenti degli agenti
## Updates

settings-updates-old-copy = La vecchia copia di Trek
settings-updates-channel = Canale
settings-updates-channel-note = Stabile riceve le versioni finite. Beta e Nightly ricevono prima le novità, con qualche imperfezione, e anche tutte le versioni stabili.
settings-updates-stable = Stabile
settings-updates-beta = Beta
settings-updates-nightly = Nightly
settings-updates-check = Cerca aggiornamenti in automatico
settings-updates-check-note = Ogni 15 minuti, in background.
settings-updates-download = Scarica in automatico
settings-updates-download-note = Prepara l’aggiornamento in background. Si installa quando riavvii o chiudi Trek, mai mentre un agente lavora.
settings-updates-closed = Aggiorna anche quando Trek è chiuso
settings-updates-closed-note = Ogni mezz’ora, mentre hai effettuato l’accesso a Windows, Trek si aggiorna da chiuso all’ultima versione del suo canale (un’attività nell’Utilità di pianificazione, sotto Trek).
settings-updates-history = Cronologia delle versioni
settings-updates-all = Tutte le versioni

settings-signed-in = Accesso effettuato
settings-skills-read-only = Sola lettura
settings-project-action-run = Esegui

## Tools: video and sub-agents

settings-video = Video
settings-color-green = Verde
settings-color-teal = Verde acqua
settings-color-blue = Blu
