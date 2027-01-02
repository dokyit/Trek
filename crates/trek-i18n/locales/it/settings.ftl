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
settings-general-language-note = Lingua dei testi di Trek. Gli agenti rispondono nella lingua in cui scrivi.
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
settings-general-follow-up-note = Con «Intervieni» l’agente riceve il messaggio al prossimo passaggio. Con «Metti in coda» lo riceve a fine turno. Premi ⌥↩ per usare l’altra modalità.
settings-general-steer = Intervieni
settings-general-queue = Metti in coda
settings-general-voice-send = Invia a voce
settings-general-voice-send-note = Se chiudi un messaggio dettato con «send it», Trek lo invia. Se disattivi l’opzione, quelle parole restano nel messaggio e lo invii tu.
settings-general-predict = Suggerisci mentre scrivo
settings-general-predict-what = Il testo grigio suggerisce come completare la parola che stai scrivendo. Compare solo se il suggerimento è abbastanza affidabile. Premi Tab o { $word } per accettarlo, Esc per scartarlo.
settings-general-predict-on-device = Il modello di Apple genera il suggerimento gratis su { -this-computer }. I dati restano qui.
settings-general-predict-local = Il modello { $model } genera il suggerimento tramite { $server } su { -this-computer }. I dati restano qui.
settings-general-predict-remote = Il modello { $model } usa { $server } all’indirizzo { $at }, esterno a { -this-computer }. Se attivi l’opzione, Trek invia gli ultimi messaggi del thread e ciò che digiti a { $at }.
settings-general-predict-none = Serve un modello locale. Su { -this-computer } nessun modello è pronto. { $why }
settings-general-compact = Compatta il contesto di Claude a
settings-general-compact-note = I modelli Claude riassumono la conversazione vicino a questa soglia di token, anche con un contesto da 1 milione. Se disattivi l’opzione, decide l’agente. La finestra impostata in Claude Code ha la precedenza. Vale per le nuove sessioni.
settings-off = Disattivato
settings-general-usage-limit = Al raggiungimento di un limite di utilizzo
settings-general-usage-limit-ask = Il thread va in pausa. Dalla barra sopra il prompt puoi scegliere di farlo ripartire quando la quota torna disponibile.
settings-general-usage-limit-resume = Il thread va in pausa e riprende da solo un minuto dopo il ripristino del limite.
settings-general-usage-limit-ask-option = Chiedi
settings-general-usage-limit-resume-option = Riprendi automaticamente
settings-general-wrap-up = Concludi prima di raggiungere il limite
settings-general-wrap-up-note = Quando l’agente si avvicina al limite, Trek gli chiede di completare la modifica in corso e indicare cosa resta da fare. Il thread va in pausa fino al ripristino. Vale per gli agenti che comunicano i consumi: Claude Code, Codex e Devin.
settings-general-resume = Riprendi all’avvio i thread interrotti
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
settings-general-dictation-language = Lingua di dettatura
settings-general-dictation-language-note = La lingua in cui parli. Con «Rileva» Trek la riconosce dalle tue prime parole. Sceglierne una è più sicuro.
settings-general-dictation-language-note-apple = La lingua in cui parli. Il riconoscimento vocale di Apple ascolta una lingua alla volta.
settings-general-dictation-language-note-windows = La lingua in cui parli. Il riconoscimento vocale di Windows ascolta una lingua alla volta.
settings-general-dictation-detect = Rileva
settings-general-dictation = Dettatura
settings-general-dictation-downloading-note = { $model } trascrive la voce su { -this-computer }. Download del modello vocale in corso ({ $progress }).
settings-general-dictation-on-disk-note = { $model } trascrive la voce su { -this-computer }. L’audio resta qui. Il modello vocale occupa { $size }. Se lo rimuovi, al prossimo clic sul microfono Trek chiede prima di scaricarlo di nuovo.
settings-general-dictation-not-downloaded-note = { $model } trascrive la voce su { -this-computer }. L’audio resta qui. Al primo clic sul microfono Trek chiede prima di scaricare il modello vocale ({ $size }).
settings-general-dictation-downloading = Download in corso
settings-general-dictation-not-downloaded = Da scaricare

settings-general-inbox = Inbox
settings-general-auto-title = Assegna un titolo automatico ai thread
settings-general-auto-title-note = Dopo la prima risposta, un modello leggero e veloce genera un breve titolo usando il tuo account Claude Code. Se disattivi l’opzione, il titolo riprende l’inizio del primo messaggio.
settings-general-settle = Segna automaticamente come conclusi i thread letti
settings-general-settle-note = Dopo questo intervallo i thread già letti escono dall’inbox. I thread che aspettano una tua risposta non si concludono mai da soli.
settings-general-settle-never = Mai
settings-general-settle-days = { $days ->
    [one] 1 giorno
   *[other] { $days } giorni
}
settings-general-settle-week = 1 settimana
settings-general-settle-on-merge = Segna i thread come conclusi al merge
settings-general-settle-on-merge-note = Se un thread ha creato commit su un branch, si conclude al merge di quel branch in quello predefinito, qui o su origin, oppure al merge del worktree dal tool Git.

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
    [windows] Gli agenti usano il tuo iPhone collegato via cavo: lo schermo (screenshot, elementi visibili, tocchi, scorrimenti, digitazione, tasti e Home, dopo aver montato l’immagine disco per sviluppatori nel tool iPhone), le app (per aprirne una o installarne una firmata per l’iPhone) e i file, tramite l’Apple Mobile Device Service installato da Dispositivi Apple. Un agente alla volta. L’installazione di app e la modifica dei file seguono il livello di accesso del thread. Vale per le nuove sessioni.
   *[other] Gli agenti usano il tuo iPhone collegato via cavo: lo schermo via USB, i tocchi e la digitazione come tastiera e mouse Bluetooth da abbinare una volta, le app e i file via cavo. Non servono Xcode né la modalità sviluppatore. Un agente alla volta. L’installazione di app e la modifica dei file seguono il livello di accesso del thread. Vale per le nuove sessioni.
}
settings-iphone-follow = { -os.kind ->
    [windows] Mostra il tool iPhone
   *[other] Mostra l’iPhone in tempo reale
}
settings-iphone-follow-note = { -os.kind ->
    [windows] Quando l’agente del thread aperto inizia a usare l’iPhone, il tool iPhone si apre accanto alla chat con ciò che sta facendo e il pulsante «Interrompi» per riprendere il telefono.
   *[other] Quando l’agente del thread aperto usa l’iPhone, il tool iPhone si apre accanto alla chat. Mostra lo schermo in tempo reale e il pulsante «Interrompi» per riprendere il controllo.
}

## Agent updates

settings-check-now = Controlla ora
settings-agent-updates-note = All’avvio e ogni 12 ore Trek confronta la CLI di ogni agente con la sua origine (npm, { $manager } o il produttore) e ogni agente aggiunto dall’ACP Registry con il registro. Gli aggiornamenti aspettano la fine dei turni in corso. { $last }
agent-updates-checking = Controllo in corso…
agent-updates-never-checked = Ancora nessun controllo.
agent-updates-checked = Controllato { $ago }.
agent-updates-checked-current = Controllato { $ago }: tutti gli agenti sono aggiornati.
agent-updates-checked-current-some = Ultimo controllo { $ago }. Tutti gli agenti verificati da Trek sono aggiornati.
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
settings-glass-covered = La finestra lascia intravedere il desktop sfocato. L’effetto scompare quando lo sfondo occupa tutta la finestra.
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
settings-updates-closed-note = Se hai effettuato l’accesso a Windows, un’attività pianificata controlla ogni mezz’ora se Trek è chiuso e lo aggiorna all’ultima versione del canale scelto. La trovi in Utilità di pianificazione › Trek.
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
## Words several pages use

settings-not-signed-in = Accesso non effettuato
settings-signing-in = Accesso in corso…
settings-sign-in = Accedi
settings-installed = Installato
settings-ready = Pronto
settings-reset = Reimposta
settings-open = Apri

## Agents & Subscriptions: an agent's further accounts

settings-accounts-add = Aggiungi un altro account
settings-accounts-checking = Verifica dell’account in corso…
settings-accounts-sign-in-again = Accedi di nuovo
settings-accounts-remove-title = Rimuovere «{ $label }»?
settings-accounts-remove-note = Trek esce dall’account ed elimina la sua cartella, comprese le sessioni dell’agente. I thread restano e continuano con il tuo account predefinito a partire da un riepilogo. L’account predefinito non cambia.

## Appearance: the background

settings-background = Sfondo
settings-background-note = Disattivato all’inizio. Dipinti e Luce riempiono la chat, l’arte ASCII resta nella sidebar con lo stile classico di Trek e Classico va dove preferisci.
settings-background-place = Mostra in
settings-background-place-ascii = L’arte ASCII compare solo nella sidebar. La chat resta senza sfondo.
settings-background-place-sidebar = Sidebar
settings-background-place-new-thread = Nuovo thread
settings-background-place-chat = Tutta la chat
settings-background-dim = Oscuramento
settings-background-dim-note-classic = Scurisce lo sfondo per mantenere leggibile il testo.
settings-background-dim-note = Il testo mantiene il contrasto a ogni livello. Questa opzione scurisce ulteriormente lo sfondo.
settings-background-dim-none = Nessuno
settings-background-dim-light = Leggero
settings-background-dim-medium = Medio
settings-background-dim-strong = Forte
settings-background-none = Nessuno
settings-background-yours = Il tuo
settings-background-own = Il tuo sfondo
settings-background-own-note = Una tua immagine, dove preferisci.
settings-choose-image = Scegli immagine…

## Import Threads: coming from another app

settings-coming-from = Passaggio da { $app }
settings-coming-from-any = Passaggio da un’altra app
settings-coming-from-found = { $counts } in { $folder }
settings-review-ask = Controlla…
settings-coming-from-note = Importa i worktree dell’app come progetti e thread, con le relative sessioni degli agenti. I file restano al loro posto e l’app continua a funzionare.

## Models: the servers on this computer

settings-local-models = Su { -this-computer }
settings-local-models-note = Trek li trova da solo quando sono in esecuzione.
settings-local-models-none = Ancora nessun modello
settings-local-models-count = { $count ->
    [one] 1 modello
   *[other] { $count } modelli
}
settings-local-models-count-at = { $count ->
    [one] 1 modello
   *[other] { $count } modelli
}, all’indirizzo { $address }
settings-local-models-not-running = Non in esecuzione
settings-local-models-installed = Installato, non in esecuzione
settings-get-ask = Scarica…
settings-local-models-get = Scarica { $name }

## Privacy

settings-privacy-share-do-not-track = Disattivato. DO_NOT_TRACK è impostato, quindi Trek non condivide nulla.
settings-privacy-share-test-profile = Questo è un profilo di prova. Trek non invia nulla, qualunque sia l’impostazione.
settings-privacy-share-nowhere = Questa build non ha ancora una destinazione, quindi non invia nulla.
settings-privacy-share-note = Trek li invia in background, pochi eventi al giorno.
settings-privacy-share = Condividi dati di utilizzo anonimi
settings-privacy-shared = Cosa condivide Trek
settings-privacy-totals = Condividi i totali di utilizzo
settings-privacy-never = Cosa non condivide mai
settings-privacy-install = Questa installazione
settings-privacy-install-id-note = { $id }. L’identificativo casuale è l’unico dato che distingue questa installazione. «Reimposta» ne genera uno nuovo.
settings-privacy-install-id-none = Ancora nessuno. Trek lo crea quando dai il consenso.
settings-privacy-destination = PostHog ({ $host }).
settings-privacy-destination-key = PostHog ({ $host }), con la chiave in { $path }.
settings-privacy-destination-none = Ancora nessuna. Questa build non ha una chiave PostHog.
settings-privacy-install-id = ID installazione
settings-privacy-destination-title = Destinazione
settings-privacy-crashes = Segnalazioni di crash ed errori
settings-privacy-crashes-note = Sentry (ingest.us.sentry.io), in base alla stessa scelta. Gli errori sono ripuliti come gli altri dati. I crash contengono solo indirizzi dello stack.
settings-privacy-waiting-count = { $count ->
    [one] 1 evento, inviato appena Trek può raggiungere PostHog.
   *[other] { $count } eventi, inviati appena Trek può raggiungere PostHog.
}
settings-privacy-waiting-failed = Ultimo tentativo non riuscito: { $why }.
settings-privacy-waiting = In attesa di invio
settings-privacy-sent = Dati inviati
settings-privacy-last-sent-none = Trek non ha inviato nulla da qui.
settings-privacy-last-sent = Ultimo invio
settings-privacy-copied = Dati inviati copiati
settings-privacy-details = Tutti gli eventi e i dati che contengono
settings-privacy-key-note = api_key è la chiave pubblica del progetto di Trek. È in ogni copia di Trek e può solo aggiungere eventi al progetto PostHog di Trek, mai leggerli.
settings-setup-all-done = Tutto fatto
settings-setup-progress = { $done } di { $total } completati
settings-setup-step-by-step = Procedi passo per passo
settings-setup-finish = Termina configurazione
settings-setup-finish-note = Nasconde questa pagina e la sua scheda

## Appearance: text size

settings-size-interface = Interfaccia
settings-size-small = Piccola
settings-size-default = Predefinita
settings-size-large = Grande
settings-size-larger = Molto grande
settings-size-custom = Personalizzata…
settings-size-text = Testo della conversazione
settings-size-text-note = Messaggi tuoi e degli agenti.
settings-size = Dimensione del testo
settings-size-custom-interface = Dimensione personalizzata dell’interfaccia
settings-size-custom-interface-note = Qualsiasi dimensione da { $from } a { $to }.
settings-size-custom-text = Dimensione personalizzata del testo della conversazione
settings-size-custom-text-note = Qualsiasi dimensione da { $lo } a { $hi } punti.
settings-size-no-keys = nessun tasto
settings-size-interface-note = Dimensioni di testo, controlli e spazi nelle finestre di Trek. Usa { $larger } e { $smaller } anche per superare i valori elencati. { $reset } ripristina le dimensioni predefinite.

## Keyboard Shortcuts

settings-shortcuts-search = Cerca scorciatoie
settings-shortcuts-note = Fai clic su una scorciatoia e premi i tasti da assegnarle. Premi Esc per annullare. Trek salva solo le personalizzazioni e usa i valori predefiniti per le altre scorciatoie, comprese quelle nuove.
settings-shortcuts-reset-all = Reimposta tutto
settings-shortcuts-press = Premi i tasti…
settings-shortcuts-none = Nessuna
settings-shortcuts-default-none = nessuna
settings-shortcuts-taken-by-trek = Trek usa già questi tasti per una sua scorciatoia. Il comando resta nella palette, senza scorciatoia.
settings-shortcuts-changed = Predefinita: { $default }
settings-shortcuts-clear = Nessuna scorciatoia
settings-shortcuts-reset = Ripristina la predefinita
settings-shortcuts-refused = { $label } non può essere una scorciatoia. { $why }
settings-shortcuts-taken = { $label } è già in uso per { $title }.
settings-shortcuts-taken-and = { $titles } e { $title }
settings-shortcuts-take = Usa qui

## Saved keys macOS keeps to another copy of Trek

settings-keys-locked = Alcune chiavi salvate sono bloccate. Le ha salvate una copia precedente di Trek e macOS le lascia leggere solo a quella. Trek non te le chiede mai di sua iniziativa. Incolla di nuovo una chiave, oppure scegli «Consenti l’accesso» e inserisci la password di accesso del Mac quando macOS la chiede. Trek ne conserva poi una copia propria e non te la chiede più.
settings-keys-locked-names = Bloccate: { $names }.
settings-keys-waiting = In attesa di macOS…
settings-keys-paste = Incolla la chiave

## Connections: the fields of a server

settings-mcp-name = Nome, ad es. github
settings-mcp-find = Cerca app o incolla l’indirizzo di un server
settings-mcp-command = Il suo indirizzo o il comando da eseguire
settings-mcp-header-name = Nome dell’header
settings-mcp-header-value = Valore, conservato { -credential-store(case: "in") } (facoltativo)
settings-mcp-header-has-spaces = Il nome dell’header non deve contenere spazi. Esempio: Authorization.
settings-mcp-stand-ins = { $server }: il valore di { $values } è ancora quello di esempio del README, non quello reale. Modifica il server per inserire il tuo.
settings-mcp-gone = { $was } è stato rimosso nel frattempo. Trek non ha salvato nulla.
settings-mcp-too-many = I server sono { $count }. Modificane uno alla volta, oppure annulla e aggiungili.
settings-mcp-not-saved = Non salvato: { $error }.
settings-mcp-skipped = { $count ->
    [one] { $names } non è stato aggiunto: esiste già un server con quel nome. Modificalo o rimuovilo per cambiarlo.
   *[other] { $names } non sono stati aggiunti: esistono già server con quei nomi. Modificali o rimuovili per cambiarli.
}
settings-mcp-not-added = { $name } non è stato aggiunto: { $error }.
settings-mcp-added = { $count } server aggiunti: { $names }.

## Skills: the fields

settings-skills-filter = Filtra skill
settings-skills-name = Nome, ad es. Revisiona pull request
settings-skills-when = Quando deve usarla un agente?

## Project: the fields

settings-project-name-placeholder = Nome del progetto
settings-project-action-name = Nome, ad es. Test
settings-project-copied-none = Nessun file da copiare
settings-project-action-command = Comando, ad es. cargo test

## Agents & Subscriptions

settings-agents-signed-in-models = Accesso effettuato · { $count ->
    [one] 1 modello
   *[other] { $count } modelli
}
settings-agents-sign-in-first = Accedi per usare questo agente
settings-agents-start-failed = Avvio non riuscito
settings-agents-google-note = Con i piani Google personali puoi usarlo solo nei tuoi thread, non per bot o attività pianificate.
settings-agents-default-account = Predefinito · { $account }
settings-agents-just-signed-in-close = { $account } · Fatto, puoi chiudere il terminale
settings-agents-just-signed-in = { $account } · Fatto
settings-agents-remove-named = Rimuovi { $name }…
settings-agents-switch-account = Cambia account…
settings-agents-manage-plan = Gestisci piano
settings-agents-other-account = Continua con un altro account al raggiungimento del limite
settings-agents-other-account-note = Se un limite ferma un thread e un altro account dello stesso agente ha ancora margine, il thread continua lì da solo in una nuova sessione, a partire da un riepilogo. Se disattivi l’opzione, la barra sopra il prompt te lo propone e scegli tu.
settings-agents-looking = Ricerca di agenti su { -this-computer } in corso…
settings-agents-none = Nessun agente trovato. Installa la CLI di un agente, come Claude Code o Codex, e scegli «Cerca di nuovo». Funziona con l’accesso che ha già. Puoi anche aggiungerne uno dall’ACP Registry.
settings-agents-add = Aggiungi agente…
settings-agents-sign-in-method = Accedi ({ $method })
settings-agents-update-to = Aggiorna a { $version }
settings-agents-website = Sito web
settings-agents-remove-title = Rimuovere { $name }?
settings-agents-remove-download = Trek elimina i file scaricati.
settings-agents-remove-note = I thread restano nella sidebar e potrai continuarli se lo aggiungi di nuovo.

## Tools: computer use

settings-allowed = Consentito
settings-restart-trek = Riavvia Trek
settings-allow-accessibility = Consenti Accessibilità
settings-allow-screen-recording = Consenti registrazione schermo
settings-computer-use = Uso del computer
settings-computer-use-tools = Tool per l’uso del computer
settings-computer-use-tools-note = Questi tool MCP di Trek sono disattivati per impostazione predefinita. Se li attivi, gli agenti possono vedere lo schermo, fare clic, scrivere e passare da un’app all’altra secondo il livello di autonomia scelto.
settings-accessibility = Accessibilità
settings-accessibility-note = Consente a Trek di fare clic e scrivere per l’agente.
settings-screen-recording-note = Consente a Trek di catturare screenshot di altre app.
settings-computer-background = Lavora in background
settings-computer-background-note = Gli agenti fanno clic e scrivono in una finestra dietro le tue. Puntatore e tastiera restano a te e ciò che aprono resta dietro. L’app in primo piano è tua finché sei al Mac, anche se stai solo leggendo. Se serve a loro, aspettano e te la chiedono. Usano un’app già aperta invece di aprirne una seconda copia. Se disattivi l’opzione, usano puntatore e tastiera reali, in primo piano. Vale per le nuove sessioni.
settings-computer-pip = Mostra cosa stanno facendo
settings-computer-pip-note = Una piccola anteprima mobile mostra in tempo reale la finestra usata dall’agente e il pulsante «Interrompi». Puoi ridurla, nasconderla o riaprirla dall’{ -tray-icon }.
settings-simulator-needs-a-mac = Il simulatore iOS richiede macOS, quindi Trek non lo offre su { -os }.
settings-simulator-tools = Tool per il simulatore
settings-simulator-tools-note = Gli agenti possono avviare simulatori, installare e aprire la tua app, catturare screenshot e usarla con i tocchi.
settings-simulator-touch = Input tattile (AXe)
settings-simulator-touch-note = Tocchi, scorrimenti e digitazione nel simulatore, per te e per gli agenti.
settings-simulator-follow = Mostra il simulatore in tempo reale
settings-simulator-follow-note = Quando l’agente del thread aperto inizia a usare un simulatore o ne esegue i test, il tool Simulatore si apre accanto alla chat con lo schermo del dispositivo e il risultato di ogni test.
settings-android-tools = Tool per Android
settings-android-tools-note = Gli agenti possono avviare emulatori Android, leggerne lo schermo, toccare, scrivere, installare e aprire la tua app. Il tool Android accanto alla chat installa l’emulatore se manca su questo computer.

## Tools: the browser

settings-browser = Browser
settings-browser-tools = Tool per il browser
settings-browser-tools-note = Gli agenti usano il browser di Trek come faresti tu: aprono pagine, le leggono, fanno clic, scrivono e catturano screenshot mentre guardi. Per inserire password, inviare moduli a un altro sito, scaricare file ed eseguire script vale il livello di accesso del thread. Vale per le nuove sessioni.
settings-browser-keep-tabs-note = { -os.kind ->
    [mac] Quando Trek si chiude, si arresta in modo anomalo o si riavvia per un aggiornamento, il browser riapre le schede con la cronologia Avanti e Indietro. Carica solo la scheda in primo piano, le altre quando le apri. Non conserva i file locali, ciò che hai scritto nei moduli e le pagine aperte da un agente che non hai guardato. Se disattivi l’opzione, elimina le schede conservate. Gli accessi ai siti restano comunque. Per uscire usa ⋯ › «Cancella cookie e dati dei siti».
   *[other] Quando Trek si chiude, si arresta in modo anomalo o si riavvia per un aggiornamento, il browser riapre le schede sulla pagina che mostravano (la cronologia Avanti e Indietro riparte da zero). Carica solo la scheda in primo piano, le altre quando le apri. Non conserva i file locali, ciò che hai scritto nei moduli e le pagine aperte da un agente che non hai guardato. Se disattivi l’opzione, elimina le schede conservate. Gli accessi ai siti restano comunque. Per uscire usa ⋯ › «Cancella cookie e dati dei siti».
}
settings-browser-suspend = Sospendi le schede inattive
settings-browser-suspend-note = Una scheda che non guardi da 10 minuti libera la memoria della pagina e la ricarica quando ci torni. Nel frattempo vedi la pagina come l’hai lasciata. Se la memoria scarseggia, Trek sospende subito tutte le schede tranne le ultime. Restano attive quelle che riproducono audio, contengono testo che hai scritto, scaricano file, aspettano una tua risposta, sono usate da un agente o impostate su «Mantieni attiva» (clic destro sulla scheda).
settings-browser-follow = Mostra il browser in tempo reale
settings-browser-follow-note = Quando l’agente del thread aperto inizia a usare il browser, il tool Browser si apre accanto alla chat. Evidenzia ogni elemento su cui agisce e ha il pulsante «Interrompi» per riprendere il controllo.
settings-adblock = Blocco della pubblicità
settings-adblock-skipped = Ignorate: { $reasons }
settings-adblock-allowed = Pubblicità consentita su { $sites }
settings-adblock-reimport = Importa di nuovo
settings-passkeys-made = Passkey create in Trek
settings-passkeys-made-note = Accedi con le passkey che crei nel browser di Trek, protette da Touch ID. Apple consente solo ai browser web approvati di usare quelle dell’app Password. Vale per le nuove schede.
settings-video-watcher = Visione dei video
settings-video-ffmpeg-download = Legge il video ed estrae fotogrammi e audio. Trek scarica ffmpeg (circa { $size } MB) la prima volta che un agente guarda un video, oppure subito con il pulsante.
settings-video-ffmpeg-install = Legge il video ed estrae fotogrammi e audio. Trek non ha una versione di ffmpeg da scaricare per questo computer. Installalo con { $with }.
settings-video-ytdlp-download = Ricava il video da un link di YouTube o X. Trek scarica yt-dlp (circa { $size } MB) la prima volta che un agente riceve un link di questo tipo, oppure subito con il pulsante.
settings-video-ytdlp-install = Ricava il video da un link di YouTube o X. Trek non ha una versione di yt-dlp da scaricare per questo computer. Installalo con { $with }.
settings-video-use-manager = Usa { $manager }
settings-video-download-failed = Trek non è riuscito a scaricare { $name }: { $error }
settings-video-install = Installa { $tool }
settings-subagents = Subagenti
settings-subagents-tools = Tool per i subagenti
settings-subagents-tools-note = Gli agenti possono affidare una revisione o un’implementazione ad altri agenti e modelli che hai in Trek e riceverne la risposta. Ognuno compare nel thread con il suo logo. Aprilo per seguirne il lavoro.
settings-team-board = Bacheca del team
settings-team-board-note = Mentre lavorano alla stessa attività, gli agenti si dicono che cosa hanno scoperto e quali file stanno modificando. Ognuno usa più token.
settings-claude-extras = Workflow e riattivazioni di Claude Code
settings-claude-extras-note = Claude Code usa i propri script Workflow, le riattivazioni di /loop, il cambio di worktree e la scheda dei risultati della revisione del codice. Se disattivi l’opzione, Trek gestisce queste attività con subagenti, thread e worktree e risparmia circa 3.700 token per richiesta.
settings-tools-no-server = Il server MCP di Trek (trek-mcp) non è accanto a questa build. Esegui cargo build -p trek-mcp, oppure usa l’app completa.

## Passwords & Keys: passkeys

settings-passkeys = Passkey
settings-passkeys-note = Create nel browser di Trek, che le usa per farti accedere ai siti.
settings-passkeys-kept = { $place ->
    [se] conservata nel Secure Enclave
    [imported] conservata nel Portachiavi (importata)
    [keychain] conservata nel Portachiavi
    [plain] conservata nel profilo di prova
   *[other] posizione sconosciuta
}
settings-passkeys-delete-title = Eliminare la passkey di { $account } per { $site }?
settings-passkeys-delete-note = Trek non potrà più usarla per farti accedere a { $site }. La chiave viene eliminata da { -this-computer } e non si può recuperare. L’account continua a elencare la passkey finché non la rimuovi dalle impostazioni di sicurezza del sito.

## Import Threads

settings-import-since = Periodo da importare
settings-import-year = 1 anno
settings-import-all = Tutto
settings-import-now = Importa ora
settings-import-left-out-count = { $count ->
    [one] 1 sessione di supporto esclusa
   *[other] { $count } sessioni di supporto escluse
}
settings-left-out = Escluse
settings-left-out-note = Le sessioni che non sono tue conversazioni non diventano thread. Se una è stata esclusa per errore, puoi recuperarla. Le importazioni successive la lasceranno nella sidebar.
settings-left-out-show = Mostra nella sidebar
settings-left-out-trek = Avviate da Trek
settings-left-out-trek-note = Sono già nella sidebar come thread di Trek.
settings-left-out-subagents = Subagenti
settings-left-out-subagents-note = Lavoro svolto da un subagente per un altro thread.
settings-left-out-forks = Diramazioni non modificate
settings-left-out-forks-note = Copie di una sessione a cui non è stato aggiunto nulla. L’originale viene importato.
settings-left-out-titles = Generatori di titoli
settings-left-out-titles-note = Altre app che chiedono a un agente di dare un titolo a un loro thread.
settings-left-out-temp = Esecuzioni in cartelle temporanee
settings-left-out-temp-note = Avviate da un programma, o con un solo prompt, in una cartella temporanea del sistema.
settings-left-out-one-shot = Esecuzioni singole
settings-left-out-one-shot-note = Un solo prompt eseguito dalla riga di comando, con codex exec o opencode run.
settings-left-out-empty = Sessioni vuote
settings-left-out-empty-note = Senza messaggi né risposte, o solo con comandi come /clear.

## Appearance

settings-appearance-mode = Chiaro o scuro
settings-theme-night = Night
settings-theme-paper = Paper
settings-app-icon = Icona dell’app
settings-app-icon-night = Night
settings-app-icon-lavender = Lavanda
settings-app-icon-glass = Vetro
settings-motion = Animazioni
settings-motion-reduce = Riduci animazioni
settings-motion-reduce-note = Dissolvenze al posto degli scorrimenti. Le animazioni di attività restano ferme.

## Notifications

settings-notify-refused = Le notifiche sono disattivate
settings-notify = Avvisi
settings-notify-note = Quando un turno termina o un agente aspetta la tua approvazione.
settings-notify-banner-sound = Notifica e suono
settings-notify-banner = Notifica
settings-notify-sound = Suono
settings-notify-off = Disattivati
settings-notify-unfocused = Solo quando Trek è in background
settings-notify-unfocused-note = Mentre usi Trek, gli altri thread mostrano un avviso nella finestra invece di una notifica o di un suono.
settings-notify-badges = Badge
settings-notify-tray-note = Il sentiero si riempie mentre gli agenti lavorano e mostra un punto quando uno richiede il tuo intervento.

## Models: API keys

settings-keys = Chiavi API
settings-keys-kept-at = { -os.kind ->
    [mac] Nel tuo portachiavi di login (Accesso Portachiavi › login › { $service })
    [windows] Conservata { -credential-store(case: "in") } (Credenziali Windows › { $id }.{ $service })
   *[other] Conservata { -credential-store(case: "in") } (servizio { $service }, account { $id })
}
settings-keys-saved = Salvata
settings-keys-saved-locked = La chiave salvata è bloccata. Incollala di nuovo o scegli «Consenti l’accesso»
settings-keys-unlocking = In attesa di macOS. Inserisci la password di accesso del Mac
settings-keys-from-shell = In uso ${ $variable } dalla tua shell
settings-keys-not-set = Non impostata
settings-keys-get = Ottieni una chiave
settings-keys-workspace = ID workspace
settings-keys-workspace-note = Per la chiave di un’organizzazione. Nella Claude Console apri Workspaces e copia l’ID (wrkspc_…).
settings-keys-more = { $count ->
    [one] Un altro
   *[other] Altri { $count }
}
settings-keys-show-all = Mostra tutto
settings-keys-workspace-empty = Prima incolla un ID workspace
settings-keys-workspace-saved = Workspace salvato
settings-keys-workspace-not-saved = Impossibile salvare il workspace: { $error }
settings-keys-workspace-not-removed = Impossibile rimuovere il workspace: { $error }
settings-keys-copied = Chiave copiata
settings-keys-copy-locked = Questa chiave è bloccata. Prima scegli «Consenti l’accesso»
settings-keys-copy-none = Nessuna chiave salvata
settings-keys-not-removed = Impossibile rimuovere la chiave: { $error }
settings-keys-empty = Prima incolla una chiave
settings-keys-saved-to = Chiave salvata { -credential-store(case: "in") }
settings-keys-not-saved = Impossibile salvare la chiave: { $error }

## Permissions

settings-level-default = Predefinito per i nuovi thread
settings-level-default-note = Puoi cambiarlo per ogni thread dal composer.
settings-level-locked = Per sceglierlo, attiva «Consenti accesso completo» qui sotto.
settings-full-access = Consenti accesso completo
settings-full-access-note = Rende disponibile il livello senza richieste di conferma e senza sandbox. L’opzione è disattivata per impostazione predefinita.
settings-full-access-title = Consentire l’accesso completo?
settings-full-access-warning = Gli agenti eseguiranno comandi e modificheranno file ovunque su { -this-computer } senza chiedere il permesso. Usalo solo per lavori che lasceresti eseguire senza controllo.
settings-other-threads = Altri thread
settings-other-threads-access = Accesso agli altri thread
settings-other-threads-access-note = I thread che gli agenti possono elencare e leggere, e a cui possono scrivere, oltre a quelli che avviano.
settings-other-threads-project = Stesso progetto
settings-other-threads-all = Tutti i progetti
settings-level-table = Cosa significa ogni livello
settings-level-table-note = Trek traduce la tua scelta nelle impostazioni di autorizzazione di ogni agente.
settings-level-column = Livello

## About

settings-about-version = Versione { $version } · { $channel }
settings-about-motto = Ogni agente, un solo sentiero.
settings-about-data = Cartella dei dati
settings-about-settings = File delle impostazioni
settings-about-diagnostics = Diagnostica
settings-about-diagnostics-note = Versione, { -os } e dettagli degli agenti, per segnalare un bug.
settings-about-diagnostics-copied = Diagnostica copiata
settings-about-links = Link
settings-about-source = Codice sorgente
settings-about-licenses = Licenze
settings-about-support = Assistenza
settings-about-feedback = Feedback
settings-about-feedback-note = Segnala un bug o proponi un’idea.

## App Snapshots

settings-snapshots-takes = ⌘⇧S cattura
settings-snapshots-takes-both = Il menu + del composer offre entrambe le opzioni.
settings-snapshots-takes-all = Il menu + del composer offre tutte e tre le opzioni.
settings-snapshots-pick = Ciò che scegli
settings-snapshots-area = Un’area
settings-snapshots-window = Una finestra
settings-snapshots-screen = Lo schermo
settings-snapshots-hide = Nascondi Trek durante la cattura
settings-snapshots-hide-desktop-note = Le finestre di Trek si riducono a icona per farti scegliere ciò che c’è dietro, poi tornano.
settings-snapshots-hide-note = Trek si nasconde per farti selezionare la finestra sottostante.
settings-snapshots-format = Formato
settings-snapshots-format-note = PNG è nitido per le interfacce. JPEG occupa meno per foto e schermate complesse.
settings-snapshots-shadow = Ombra delle finestre
settings-snapshots-sound = Suono dell’otturatore
settings-snapshots-portal = La scelta avviene con lo strumento per gli screenshot del desktop: una finestra, un’area o lo schermo. Ne conserva una copia dove salva gli screenshot (GNOME in ~/Pictures, KDE in un file temporaneo in /tmp). Il portale non permette di evitarlo e Trek non la tocca.
settings-snapshots-x11 = In questa sessione non risponde nessun portale per gli screenshot, quindi Trek cattura l’intero schermo dal server X. Per scegliere una finestra o un’area serve il portale del desktop (xdg-desktop-portal con un backend che cattura screenshot, come in GNOME e KDE).
settings-snapshots-permission = Autorizzazione
settings-snapshots-storage = Archiviazione
settings-snapshots-keep = Conserva screenshot
settings-snapshots-keep-note = Trek elimina i più vecchi all’avvio. I messaggi che li usavano conservano il testo.
settings-snapshots-keep-two-weeks = 2 settimane
settings-snapshots-keep-month = 1 mese
settings-snapshots-keep-forever = Per sempre
settings-snapshots-folder = Cartella degli screenshot
settings-snapshots-counting = Conteggio in corso…
settings-snapshots-empty = Vuota
settings-snapshots-count = { $count ->
    [one] 1 screenshot
   *[other] { $count } screenshot
} · { $size }
settings-snapshots-clear = Svuota
settings-snapshots-cleared = Screenshot eliminati
settings-snapshots-saved-note = Trek salva gli screenshot nella sua cartella dei dati e li allega come immagini al prossimo messaggio.

## Skills

settings-skills-add = Aggiungi da cartella
settings-skills-copy-into = Copia la skill in…
settings-skills-shared-folder = Tutti gli agenti (~/.agents)
settings-skills-new = Nuova skill
settings-skills-isolated = Profilo isolato: queste skill sono in { $folder }, non nella tua cartella home.
settings-skills-looking = Ricerca delle skill in corso…
settings-skills-count = { $count } skill
settings-skills-count-off = { $count } skill · { $off ->
    [one] 1 disattivata
   *[other] { $off } disattivate
}
settings-skills-shared = Tutti gli agenti
settings-skills-project = Questo progetto
settings-skills-synced = Sincronizzate da Claude
settings-skills-codex = Integrate in Codex
settings-skills-plugin = Plugin · { $plugin }
settings-skills-trek = Integrate in Trek
settings-skills-suggested = Consigliate
settings-skills-anatomy = Descrivi un’idea e l’agente disegna la macchina che la spiega: wireframe isometrici interattivi da ruotare, esaminare e avviare, con fuoco, acqua e plasma in WebGL.
settings-skills-none = Ancora nessuna skill. Creane una o aggiungi una cartella che contiene un file SKILL.md.
settings-skills-no-match = Nessuna skill corrisponde.
settings-skills-open = Apri SKILL.md
settings-skills-move = Sposta nel { $trash }
settings-skills-move-title = Spostare «{ $name }» nel { $trash }?
settings-skills-move-note = Nessun agente la caricherà più. Puoi ripristinarla dal { $trash }.
settings-skills-moved = { $name } è nel { $trash }
settings-skills-installs-with = Si installa con { $command }.
settings-skills-prompt = Aggiungi skill
settings-skills-save-to = Salva in
settings-skills-create = Crea e apri

## Project

settings-project-none = Ancora nessun progetto.
settings-project-add = Aggiungi progetto…
settings-project-for = Impostazioni di
settings-project-name-note = Compare nella sidebar e negli elenchi dei thread. La cartella non viene rinominata.
settings-project-icon = Icona
settings-project-icon-automatic = Automatica, con due lettere del nome.
settings-project-icon-gone = La tua immagine non c’è più. Al suo posto vedi le due lettere. Scegline un’altra.
settings-project-icon-yours = La tua immagine.
settings-project-icon-trek = Una delle icone di Trek.
settings-project-icon-choose = Scegli icona
settings-project-icon-prompt = Usa come icona
settings-project-icon-not-image = Trek non può usare questo file come icona.
settings-project-icon-unreadable = Impossibile leggere l’immagine: { $error }
settings-project-icon-too-big = L’immagine è troppo grande per un’icona (il limite è 20 MB).
settings-project-icon-not-saved = Impossibile salvare l’icona: { $error }
settings-project-color = Colore
settings-project-color-note = Del badge e delle cartelle del progetto nelle risposte, in Esplora file e nel composer.
settings-project-color-automatic = Automatico, scelto in base al nome
settings-color-sky = Celeste
settings-color-violet = Viola
settings-color-magenta = Magenta
settings-color-rose = Rosa
settings-project-folder = Cartella
settings-verification = Verifica
settings-verification-note = Una skill che permette agli agenti di controllare il proprio lavoro in questo progetto. Contiene una piccola CLI per usare l’app ed eseguirne il debug, note per preparare l’ambiente di sviluppo e una Feature Map che indica cosa fa l’app e come raggiungere ogni parte. Trek dice a ogni agente che lavora qui di usarla.
settings-verification-under-way = Configurazione in corso in «{ $title }».
settings-verification-none = Non ancora configurata. Trek avvia un thread con il tuo agente predefinito, che ne crea una seguendo la guida di Trek.
settings-verification-set-up = Configura verifica
settings-verification-skill = Skill di verifica
settings-verification-maintained = { $days ->
    [0] ultima manutenzione oggi
    [1] ultima manutenzione ieri
   *[other] ultima manutenzione { $days } giorni fa
}
settings-verification-never-maintained = nessuna manutenzione finora
settings-verification-ready = Pronta
settings-verification-maintaining = Manutenzione in corso…
settings-verification-where = «{ $name }» in { $folder }
settings-verification-copy = Copia comando
settings-verification-copied = Comando copiato
settings-verification-cli = CLI della skill
settings-verification-cli-note = Gli agenti la eseguono dalla loro cartella di lavoro per usare e controllare l’app. Un turno che l’ha eseguita è contrassegnato come «Verificato».
settings-verification-no-cli-note = La skill non specifica una CLI. Trek non può quindi rilevare le verifiche eseguite durante un turno. Scegli «Esegui manutenzione» per aggiungere la voce `cli:` ai metadati della skill.
settings-verification-no-cli = Nessuna
settings-verification-remind = Ricordamelo ogni settimana
settings-verification-remind-note = Una settimana dopo l’ultima manutenzione, Trek mostra il pulsante «Esegui manutenzione» come promemoria.
settings-project-new-threads = Nuovi thread
settings-project-new-threads-note = Impostazioni iniziali dei nuovi thread di questo progetto. Ciò che resta su «Predefinito di Trek» segue Impostazioni → Generali e Autorizzazioni.
settings-project-trek-default-is = Predefinito di Trek ({ $value })
settings-project-trek-default = Predefinito di Trek
settings-project-level = Livello di autonomia
settings-project-runs-in = Posizione
settings-project-runs-in-note = La cartella del progetto, oppure un worktree separato su un nuovo branch, così i thread non modificano gli stessi file. Puoi cambiarla per ogni thread dal composer.
settings-project-copy = Copia nei nuovi worktree
settings-project-copy-note = Elenca, separati da virgole, i file da copiare nei nuovi worktree. Trek copierà solo quelli ignorati da git.
settings-project-pull-requests = Pull request
settings-project-checks = Invia all’agente i controlli non riusciti
settings-project-checks-note = Se i controlli di una pull request aperta da un thread falliscono, Trek invia automaticamente gli errori all’agente. Ogni tentativo richiede un turno a pagamento, fino a due per pull request. Se disattivi l’opzione, Trek ti chiede prima conferma.
settings-project-actions = Azioni
settings-project-actions-note = Comandi che esegui spesso in questo progetto, come test, build o server di sviluppo. Li trovi nel menu «Esegui» della barra del titolo e si aprono in una scheda del terminale.
settings-project-action-empty = Dai all’azione un nome e un comando.
settings-project-remove-note = I suoi thread vengono archiviati (puoi ripristinarli dall’elenco Archiviati della sidebar) e il progetto esce dalla sidebar. I file su disco e la cronologia degli agenti restano intatti. Per recuperarlo, apri di nuovo la cartella.
settings-project-remove-what = { $count ->
    [one] Archivia il suo unico thread e toglie il progetto da Trek. Non elimina nulla dal disco.
   *[other] Archivia i suoi { $count } thread e toglie il progetto da Trek. Non elimina nulla dal disco.
}

## Project: the icons to pick from

settings-icon-rocket = Razzo
settings-icon-star = Stella
settings-icon-heart = Cuore
settings-icon-flame = Fiamma
settings-icon-zap = Fulmine
settings-icon-leaf = Foglia
settings-icon-mountain = Montagna
settings-icon-tent = Tenda
settings-icon-compass = Bussola
settings-icon-map = Mappa
settings-icon-globe = Globo
settings-icon-cloud = Nuvola
settings-icon-sun = Sole
settings-icon-moon = Luna
settings-icon-code = Codice
settings-icon-terminal = Terminale
settings-icon-database = Database
settings-icon-server = Server
settings-icon-smartphone = Smartphone
settings-icon-gamepad = Gamepad
settings-icon-music = Musica
settings-icon-camera = Fotocamera
settings-icon-book = Libro
settings-icon-box = Scatola
settings-icon-package = Pacco
settings-icon-bug = Insetto
settings-icon-flask = Beuta
settings-icon-brain = Cervello
settings-icon-lightbulb = Lampadina
settings-icon-hammer = Martello
settings-icon-wrench = Chiave inglese
settings-icon-shield = Scudo
settings-icon-key = Chiave

## The usage data card

privacy-question = Condividere dati di utilizzo anonimi e segnalazioni di crash?
privacy-why = Mostrano che cosa non funziona e come viene usato Trek. Non viene condiviso nulla se non dici di sì.
privacy-why-yes = L’elenco di ciò che Trek può condividere è cresciuto, quindi lo chiediamo di nuovo a tutti, una volta sola. Finché non rispondi, viene condiviso solo ciò a cui avevi già detto di sì.
privacy-why-no = L’elenco di ciò che Trek può condividere è cresciuto, quindi lo chiediamo di nuovo a tutti, una volta sola. Avevi detto di no e non viene condiviso nulla se non dici di sì.
privacy-shared-label = Condivisi
privacy-shared = Conteggi di utilizzo anonimi (quanto spesso apri Trek, quali agenti e tool usi), segnalazioni di crash ed errori, versione dell’app, sistema operativo e architettura.
privacy-totals-label = E i totali di utilizzo
privacy-totals = Per ogni giorno, il numero di token e il loro costo ai prezzi dell’API, per agente e modello. Le funzioni di Trek che usi, fin dove è arrivata la configurazione di un agente e perché un turno non è riuscito, in una parola. Quanti progetti, thread e agenti hai, e il tuo tema.
privacy-totals-before = Per ogni giorno, il numero di token e il loro costo ai prezzi dell’API, per agente e modello. Le funzioni di Trek che usi. Quanti progetti, thread e agenti hai, e il tuo tema.
privacy-totals-new = Ora Trek può contare anche fin dove arriva la configurazione di un agente e perché un turno non è riuscito, in una parola. Per aggiungerli, disattiva e riattiva questa opzione.
privacy-added-label = Novità nei totali di utilizzo
privacy-added = Avanzamento della configurazione di un agente, fase per fase, e motivo del fallimento di un turno, in una parola.
privacy-never-label = Mai condivisi
privacy-never = Prompt, codice, nomi di file, percorsi, trascrizioni, chiavi o email degli account.
privacy-details = Privacy: tutti gli eventi e i dati che contengono
privacy-one-answer = Con «Sì» condividi i dati di utilizzo e le segnalazioni di crash elencati qui. Con «No» non condividi né gli uni né le altre, e ciò che non è ancora stato inviato viene eliminato. Puoi cambiare la scelta in Impostazioni › Privacy.
settings-adblock-note = { -os.kind ->
    [windows] Blocca la pubblicità con la tua copia di uBlock Origin. Scegli la sua cartella. Funziona finché Edge non abbandona le estensioni Manifest V2, cosa prevista per il 2027.
    [linux] Blocca la pubblicità con la tua copia di uBlock Origin. Scegli la sua cartella.
   *[other] Blocca la pubblicità con la tua copia di uBlock Origin. Scegli la sua cartella oppure il file .zip o .crx.
}
settings-material = Materiale
settings-about-legal = Trek non è affiliato ai produttori degli agenti che esegue, né approvato da loro. Nomi e loghi di agenti e provider sono marchi dei rispettivi proprietari e servono solo a indicare quale agente usa un thread.

## Why a skill couldn't be added, moved or made (Settings › Skills)

skill-err-no-name = Dai un nome alla skill
skill-err-name-taken = Esiste già una skill di nome { $name }
skill-err-name-there = Lì c’è già una skill di nome { $name }
skill-err-there = Esiste già una skill in { $path }
skill-err-exists = { $path } esiste già
skill-err-no-md = Questa cartella non contiene SKILL.md
skill-err-not-folder = Non è una cartella
skill-err-trash = Impossibile spostare { $path } nel Cestino
skill-err-copy = Impossibile copiare la skill: { $why }
skill-err-move = Impossibile spostare { $path }: { $why }
skill-err-move-link = Impossibile spostare { $path }: { $why }
skill-err-link-unread = è un collegamento illeggibile: { $error }
skill-err-link-folder = è un collegamento alla cartella { $target } che non si può conservare: { $why }
skill-err-link-file = è un collegamento al file { $target } che non si può conservare: non si può copiare il file al suo posto ({ $error }) e Windows crea collegamenti solo in modalità sviluppatore
skill-err-junction = questo Windows non segue le giunzioni create senza un amministratore (Redirection Guard) e crea collegamenti solo in modalità sviluppatore
mobile-no-avahi = Quando l’indirizzo di questo computer cambia, un telefono abbinato non può ritrovarlo da solo: Avahi, che lo annuncia sulla rete, non è in esecuzione. Per averlo, installa Avahi (Ubuntu o Debian: sudo apt install avahi-daemon; Fedora: sudo dnf install avahi; Arch: sudo pacman -S avahi) e avvialo con sudo systemctl enable --now avahi-daemon. Fino ad allora il telefono conserva gli indirizzi con cui è stato abbinato.
mobile-start-failed = Impossibile avviare il server per i telefoni: { $error }. Nuovo tentativo in corso.
mobile-unpair-failed = Impossibile annullare l’abbinamento: { $error }.
mobile-phone-not-saved = Impossibile salvare il telefono: { $error }.
mobile-update-not-started = Impossibile avviare l’aggiornamento: { $error }
keyring-none = Nessun portachiavi ha risposto: Trek conserva le chiavi nel portachiavi del desktop (GNOME Keyring o KWallet, tramite Secret Service) e in questa sessione non ne è attivo nessuno. Avviane uno, oppure esporta la chiave nella shell da cui parte Trek ({ $error })
keychain-shut-save = Impossibile salvare { $account } finché questo Mac non viene sbloccato
keychain-shut-delete = Impossibile eliminare { $account } finché questo Mac non viene sbloccato
