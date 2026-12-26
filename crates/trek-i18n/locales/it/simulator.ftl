## The Simulator tool's bars: the device and what it can do

simulator-choose = Scegli un dispositivo
simulator-boot = Avvia
simulator-open-app = Apri in Simulator.app
simulator-lock = Blocca (tasto laterale)
simulator-needs-axe = Per l’input tattile serve AXe: installalo dall’avviso qui sotto
simulator-appearance-light = Passa all’aspetto chiaro
simulator-appearance-dark = Passa all’aspetto scuro
simulator-appearance-fixed = Questo runtime non può cambiare aspetto
simulator-appearance-reading = Lettura dell’aspetto in corso…
simulator-screenshot-tip = Screenshot nella chat
simulator-url-tip = Apri un URL o un deep link
simulator-url-note = Apri un link web o lo schema URL della tua app
simulator-url-example = https://example.com o myapp://path
simulator-install-tip = Installa una .app e aprila
simulator-typing = Ciò che scrivi va al simulatore · esc
simulator-typing-needs-axe = Per scrivere serve AXe

## The banner that offers AXe, which sends the touches

simulator-axe-title = Per l’input tattile serve AXe
simulator-axe-note = Tocchi, scorrimenti, digitazione e tasti fisici
simulator-axe-needs-brew = Si installa con Homebrew, che non è ancora su questo Mac
simulator-get-brew = Scarica Homebrew

## The devices, and the screen of the one on show

simulator-note = Avvia un dispositivo per vederlo qui. Fai clic per toccare, trascina per scorrere e scrivi direttamente nell’app.
simulator-looking = Ricerca dei simulatori in corso…
simulator-none-found = Nessun simulatore iOS trovato. Aggiungi un runtime iOS in Xcode ▸ Settings ▸ Components.
simulator-booted = Avviato
simulator-off = Spento
simulator-shown = Mostrato qui
simulator-display-connecting = Connessione allo schermo in corso…
simulator-display-failed = Impossibile mostrare lo schermo di questo dispositivo: { $e }
simulator-first-boot = Il primo avvio di un dispositivo può richiedere un minuto.

## What a device is doing

simulator-booting = Avvio in corso…
simulator-shutting-down = Spegnimento in corso…
simulator-renaming = Ridenominazione in corso…
simulator-erasing = Inizializzazione in corso…
simulator-duplicating = Duplicazione in corso…
simulator-deleting = Eliminazione in corso…
simulator-booting-device = Avvio di { $device } in corso…
simulator-erasing-device = Inizializzazione di { $device } in corso…
simulator-duplicating-device = Duplicazione di { $device } in corso…

## What was done, and what went wrong

simulator-installed = { $name } installata
simulator-installed-launched = { $name } installata e aperta
simulator-install-error = Installazione: { $e }
simulator-pick-app = Installazione: scegli un bundle .app compilato (ad es. DerivedData/…/Debug-iphonesimulator/MyApp.app)
simulator-app-quit = { $name } si è chiusa subito dopo l’apertura. Trovi il resoconto del crash nell’app Console, tra i resoconti dei crash.
simulator-appearance-failed = Cambio di aspetto non riuscito: { $e }
simulator-url-failed = Apertura dell’URL non riuscita: { $e }
simulator-not-booted = Avvio non riuscito: { $e }
simulator-not-shut-down = Spegnimento non riuscito: { $e }
simulator-app-not-opened = Impossibile aprire Simulator.app: { $e }
simulator-open-failed = comando open non riuscito
simulator-link-error = Simulatore: { $e }
simulator-no-xcode = Il simulatore iOS fa parte di Xcode, che qui non è configurato. Installa Xcode dall’App Store e aprilo una volta per completarne la configurazione, poi torna qui.
simulator-list-failed = Impossibile elencare i simulatori. { $e }
simulator-simctl-not-run = Impossibile eseguire simctl (Xcode è installato?): { $e }
simulator-simctl-failed = simctl { $command } non riuscito
simulator-simctl-unexpected = Output inatteso di simctl: { $e }
simulator-program-not-run = Impossibile eseguire { $program }: { $e }
simulator-no-frame = Il simulatore non ha fornito un’immagine
simulator-frame-undecoded = Impossibile decodificare l’immagine del simulatore: { $e }
simulator-axe-failed = Errore di AXe: { $e }
simulator-axe-command-failed = AXe { $command }: { $e }
simulator-axe-no-reason = non riuscito

## An agent's test run

simulator-tests = Test · { $label }
simulator-test-running = Esecuzione di { $test }
simulator-testing = Test in corso…
simulator-tests-passed = Tutti i test superati
simulator-run-failed = Esecuzione non riuscita
simulator-tests-hide = Nascondi l’esecuzione dei test
simulator-test-unfinished = Non completato

## Adding a device

simulator-add = Aggiungi dispositivo…
simulator-manage = Gestisci dispositivi…
simulator-more-runtimes = Scarica altri runtime…
simulator-none = Ancora nessun simulatore
simulator-none-note = Aggiungi un iPhone, un iPad o un altro dispositivo per cui Xcode ha un runtime.
simulator-add-title = Aggiungi un simulatore
simulator-add-note = Scegli un dispositivo e il suo sistema operativo. Trek lo crea, lo avvia e lo mostra qui.
simulator-runs = Sistema
simulator-device = Dispositivo
simulator-name = Nome del dispositivo
simulator-name-missing = Dai un nome al dispositivo.
simulator-creating = Creazione in corso…
simulator-created = { $name } creato
simulator-create-failed = Impossibile creare il dispositivo: { $e }
simulator-create-unsaid = simctl non ha indicato quale dispositivo ha creato.
simulator-catalog-reading = Lettura dei simulatori di Xcode in corso…
simulator-catalog-failed = Impossibile leggere i simulatori di Xcode: { $e }
simulator-runtimes-looking = Ricerca di nuovi runtime in corso…
simulator-runtime-none = Nessun runtime { $platform } installato
simulator-runtime-note = I simulatori { $family } usano il runtime { $platform } per simulatori, che Xcode scarica e installa: sono diversi gigabyte, quindi può volerci un po’. Segui l’avanzamento nel terminale di Trek. Questo elenco lo rileva appena è installato.
simulator-runtime-download = Scarica { $platform }
simulator-runtime-downloading = Download in corso nel terminale. Questo elenco si aggiorna ogni pochi secondi.
simulator-runtime-started = Download di { $platform } in corso nel terminale: Trek ti avvisa quando è installato
simulator-runtime-in = Il runtime { $platform } è installato: aggiungi un dispositivo dal menu dei dispositivi

## Managing the devices

simulator-manage-title = Simulatori
simulator-manage-note = Tutti i simulatori di Xcode, compresi quelli creati fuori da Trek. Le modifiche fatte qui agiscono sul simulatore stesso, come nella finestra Devices di Xcode.
simulator-list-none = Ancora nessun simulatore.
simulator-duplicate = Duplica
simulator-duplicate-booted = Duplica (lo spegne durante la copia)
simulator-erase-more = Inizializza…
simulator-erase = Inizializza
simulator-erase-ask = Inizializzare «{ $name }»? App, dati e impostazioni vengono cancellati, come su un dispositivo nuovo.
simulator-erase-ask-booted = Inizializzare «{ $name }»? App, dati e impostazioni vengono cancellati, come su un dispositivo nuovo. Il simulatore si spegne e poi si riavvia.
simulator-delete-ask = Eliminare «{ $name }»? Il simulatore e tutto ciò che contiene vengono eliminati. L’azione non può essere annullata.
simulator-delete-refused = Spegnilo per eliminarlo: è quello mostrato qui
simulator-duplicated = { $name } creato
simulator-erased = { $name } inizializzato
simulator-deleted = { $name } eliminato
simulator-rename-failed = Impossibile rinominarlo: { $e }
simulator-erase-failed = Impossibile inizializzarlo: { $e }
simulator-duplicate-failed = Impossibile duplicarlo: { $e }
simulator-delete-failed = Impossibile eliminarlo: { $e }
simulator-unavailable-delete = { $count ->
    [0] Nessun dispositivo non disponibile
    [one] Elimina 1 dispositivo non disponibile
   *[other] Elimina { $count } dispositivi non disponibili
}
simulator-unavailable-tip = Dispositivi il cui runtime non è più installato
simulator-unavailable-deleted = { $count ->
    [one] { $count } dispositivo non disponibile eliminato
   *[other] { $count } dispositivi non disponibili eliminati
}
simulator-unavailable-failed = Impossibile eliminare i dispositivi non disponibili: { $e }
