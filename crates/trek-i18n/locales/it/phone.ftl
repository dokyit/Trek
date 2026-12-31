## An Android device's panel

android-screen-undecoded = Impossibile leggere l’immagine dello schermo: { $e }
android-stopping = Spegnimento in corso
android-screenshot = Screenshot
device-screenshot-attached = Screenshot allegato al tuo prossimo messaggio
android-screenshot-failed = Screenshot non riuscito: { $e }
android-drop-apk = Trascina qui un file .apk compilato per installarlo.
android-installing = Installazione in corso
android-installed = App installata
android-install-failed = Installazione non riuscita: { $e }
android-all-devices = Tutti i dispositivi
android-home = Home
android-recent-apps = App recenti
device-screenshot-tip = Screenshot nel messaggio
android-shut-down = Spegni
android-screen-failed = Impossibile mostrare lo schermo di questo dispositivo: { $e }
phone-screen-connecting = Connessione allo schermo in corso…
android-virtual = Dispositivo virtuale
android-usb = Telefono via USB
android-note = Avvia un dispositivo virtuale o collega un telefono con il debug USB attivo. Fai clic per toccare, trascina per scorrere, scrivi direttamente nell’app e trascina qui un .apk per installarlo.
android-looking = Ricerca dei dispositivi Android in corso…
android-starting-device = Avvio di { $device } in corso…
android-slow-start = Senza l’hypervisor possono volerci diversi minuti.
android-first-start = Il primo avvio di un dispositivo richiede circa un minuto.

## Setting up Android's emulator

android-make-device = Crea un dispositivo virtuale
android-install-emulator = Installa l’emulatore di Android
android-setup-emulator-note = Trek scarica da Google l’emulatore e un’immagine di sistema Android nel tuo SDK Android, poi crea uno smartphone virtuale.
android-setup-sdk-note = Trek scarica l’SDK Android di Google (adb, emulatore e immagine di sistema) in una cartella dedicata e crea uno smartphone virtuale. Android Studio non è necessario.
android-set-up = Configura…
android-setup-plan = { $parts } ({ $size }), da dl.google.com. Scaricandoli accetti la licenza dell’SDK Android.
android-accept-install = Accetta e installa
android-read-license = Leggi la licenza
android-setup-reading = Lettura del repository di Google in corso…
android-setup-downloading = Download di { $what } · { $percent }%
android-setup-downloading-size = Download di { $what } · { $megabytes } MB
android-setup-unpacking = Estrazione di { $what } in corso…
android-setup-making = Creazione del dispositivo virtuale in corso…
android-size-gigabytes = circa { $size } GB
android-size-megabytes = circa { $size } MB
android-repository-unreachable = Impossibile raggiungere il repository Android di Google. Controlla la connessione a Internet, poi riprova.
android-download-unreachable = Impossibile raggiungere il download. Controlla la connessione a Internet, poi riprova.
android-download-missing = Il download non è disponibile
android-download-cut = Il download si è interrotto
android-download-checksum = { $what } non corrisponde al checksum pubblicato e non è stato installato
android-download-no-archive = Trek non riesce ad aprire l’archivio scaricato
android-unpack-failed = Impossibile estrarlo: { $error }
android-no-package = Il repository di Google non ha { $package } per questo computer
android-no-image = Il repository di Google non ha un’immagine di sistema per il processore di questo computer
android-image-no-download = Nessun download disponibile per l’immagine di sistema

## A device's state and errors

android-state-off = spento
android-state-booting = avvio in corso
android-state-ready = pronto
android-state-unauthorized = in attesa che il debug USB sia consentito sul telefono
android-state-offline = non raggiungibile
android-no-emulator = Questo SDK Android non ha l’emulatore. Installalo in Impostazioni › { settings-page-tools } › Android.
android-emulator-not-started = Impossibile avviare l’emulatore
android-emulator-stopped = si è chiuso subito
android-emulator-failed = L’emulatore non si è avviato ({ $reason }, uscita { $status }). Il suo log: { $log }
android-screenshot-no-picture = Lo screenshot del dispositivo non è un’immagine (lo schermo è bloccato o il dispositivo si sta avviando?)
android-no-hypervisor = L’emulatore non può usare l’hypervisor di questo computer, quindi sarebbe molto lento. { $fix }
android-no-hypervisor-said = L’emulatore non può usare l’hypervisor di questo computer ({ $said }), quindi sarebbe molto lento. { $fix }
android-hypervisor-windows = Attiva Piattaforma Windows Hypervisor (Impostazioni › Sistema › Funzionalità facoltative › Altre funzionalità Windows, oppure `Enable-WindowsOptionalFeature -Online -FeatureName HypervisorPlatform` in una PowerShell da amministratore) e riavvia il PC.
android-hypervisor-linux = Attiva la virtualizzazione nel firmware e consenti al tuo utente di usare /dev/kvm (aggiungilo al gruppo kvm).
android-hypervisor-mac = L’emulatore non può usare l’hypervisor di questo Mac.

## The iPhone's strip: its screen and how taps reach it

iphone-screen = Schermo
iphone-taps = Tocchi
iphone-fix-check = Controlla di nuovo
iphone-fix-install = Installa driver
iphone-fix-renew = Rinnova
iphone-fix-update = Aggiorna driver
iphone-fix-reinstall = Reinstalla driver
iphone-fix-get-xcode = Scarica Xcode
iphone-fix-open-xcode = Apri Xcode
iphone-fix-get-source = Scarica il sorgente
iphone-fix-open-mirroring = Apri Duplicazione iPhone
iphone-none = Nessun iPhone
iphone-screen-untrusted = Non autorizzato
iphone-screen-mirrored = In diretta in Duplicazione iPhone
iphone-screen-reconnecting = Riconnessione in corso…
iphone-screen-live-wifi = In diretta · Wi-Fi
iphone-screen-live = In diretta
iphone-screen-locked = Bloccato
iphone-screen-none-wifi = Non rilevato via Wi-Fi
iphone-camera-allow = Consenti la fotocamera
iphone-camera-denied = Fotocamera non consentita
iphone-screen-none-cable = Non rilevato via cavo
iphone-screen-locked-idle = Bloccato o inattivo
iphone-taps-unlock = Sblocca l’iPhone per controllarlo
iphone-setup-checking = Controllo degli strumenti di questo Mac per compilare il driver…
iphone-taps-installing = Installazione del driver in corso…
iphone-setup-building = Compilazione dell’app di Trek per iPhone con il suo driver. Richiede qualche minuto.
iphone-setup-installing = Installazione sull’iPhone. Tienilo sbloccato e vicino.
iphone-taps-install-failed = Installazione del driver non riuscita
iphone-driver-not-built = L’app di Trek per iPhone è installata, ma la compilazione del driver non è riuscita. Riprova o blocca l’iPhone per controllarlo tramite Duplicazione iPhone.
iphone-assistive-on = Attivo
iphone-assistive-waiting = Disattivato fino a un tocco
iphone-ask-failed = Impossibile chiedere a macOS quali iPhone sono collegati: { $e }
iphone-plug-in = Collega l’iPhone con un cavo dati, sbloccalo e tocca Autorizza.
iphone-camera-settings = Consenti Trek in Impostazioni di Sistema › Privacy e sicurezza › Fotocamera per vedere lo schermo.
iphone-taps-starting = Avvio del driver in corso…
iphone-taps-not-started = Il driver non si è avviato
iphone-taps-ready = Pronti · { $link }
iphone-taps-ready-mirroring = Pronti · Duplicazione iPhone
iphone-driver-expiring = La firma gratuita di Trek Driver scade { $left }. Rinnovala per continuare a controllare l’iPhone.
iphone-taps-not-set-up = Non configurati
iphone-choose-allow = Se usi lo stesso account Apple del Mac, autorizza Trek in Privacy e sicurezza › Accessibilità per controllare il telefono tramite Duplicazione iPhone. Se usi un altro account, apri Impostazioni › Bluetooth sull’iPhone e tocca «Trek».
iphone-taps-pair = Abbina una volta via Bluetooth
iphone-bluetooth-off = Il Bluetooth è disattivato
iphone-bluetooth-on = Attiva il Bluetooth per consentire a Trek di inviare tocchi all’iPhone.
iphone-bluetooth-denied = Bluetooth non consentito
iphone-bluetooth-allow = Consenti Trek in Impostazioni di Sistema › Privacy e sicurezza › Bluetooth.
iphone-bluetooth-missing = Bluetooth non disponibile
iphone-taps-lock = Blocca l’iPhone per controllarlo
iphone-taps-need-mirroring = Serve Duplicazione iPhone
iphone-accessibility = Consenti Accessibilità
iphone-accessibility-allow = Consenti Trek in Impostazioni di Sistema › Privacy e sicurezza › Accessibilità.
iphone-mirroring-unlock = Sblocca Duplicazione iPhone
iphone-mirroring-password = Duplicazione iPhone chiede Touch ID o la tua password.
iphone-mirroring-unreachable = Duplicazione iPhone non lo raggiunge
iphone-mirroring-check = Controlla Duplicazione iPhone
iphone-mirroring-says = Duplicazione iPhone dice: «{ $said }». Completa lì, poi riprova.
iphone-expires-now = ora
iphone-expires-hour = entro un’ora
iphone-expires-one-hour = tra un’ora
iphone-expires-hours = tra { $h } ore
iphone-taps-expired = Driver scaduto
iphone-driver-expired = La firma gratuita di Trek Driver è scaduta dopo 7 giorni. Rinnovala per controllare l’iPhone anche quando è sbloccato.
iphone-taps-outdated = Il driver va aggiornato
iphone-driver-cable-only = Il driver installato sull’iPhone funziona solo via cavo. Aggiornalo per usare i controlli via Wi-Fi.
iphone-taps-not-installed = Driver non installato
iphone-driver-install = Installa Trek Driver per controllare l’iPhone via { $link } quando è sbloccato.
iphone-or-lock = In alternativa, blocca l’iPhone per controllarlo tramite Duplicazione iPhone.
iphone-lock = Blocca l’iPhone per consentire a Trek di controllarlo.
iphone-view-only = Quando l’iPhone è sbloccato puoi solo visualizzarne lo schermo. Bloccalo per controllarlo tramite Duplicazione iPhone.
iphone-choose = Stesso account Apple di questo Mac? Blocca l’iPhone e apri Duplicazione iPhone. Un altro account? Sull’iPhone apri Impostazioni › Bluetooth e tocca «Trek».
iphone-untrusted = Sblocca l’iPhone e tocca Autorizza quando compare la richiesta di connessione del Mac.
iphone-unreachable = Attiva Wi-Fi e Bluetooth su entrambi, sulla stessa rete, con l’iPhone vicino.
iphone-pair = Sull’iPhone apri Impostazioni › Bluetooth e tocca «Trek» in Altri dispositivi.
iphone-unlock-wifi = Sblocca l’iPhone per consentire a Trek di controllarlo via Wi-Fi.

## How the iPhone tool works

iphone-how-screen = Quando l’iPhone è sbloccato, Trek riceve l’immagine via USB. iOS mostra le 9:41 nella barra di stato anche sul telefono. Trek sovrappone l’ora effettiva. Quando controlli l’iPhone bloccato tramite Duplicazione iPhone, l’immagine proviene da quell’app.
iphone-how-mirroring-title = Tocchi tramite Duplicazione iPhone
iphone-how-mirroring = Se il Mac e l’iPhone usano lo stesso account Apple, l’iPhone non accetta Trek come tastiera Bluetooth. Trek invia quindi i tocchi in background tramite Duplicazione iPhone. Tieni il telefono bloccato e vicino al Mac. Per evitare di usare Touch ID ogni volta, scegli «Autentica automaticamente» nelle impostazioni di Duplicazione iPhone.
iphone-how-bluetooth-title = Tocchi via Bluetooth
iphone-how-bluetooth = Se l’iPhone usa un altro account Apple, abbinalo una volta a Trek come tastiera e mouse Bluetooth. Apri Impostazioni › Bluetooth e seleziona «Trek» in Altri dispositivi. Trek attiva AssistiveTouch solo durante l’invio dei tocchi.
iphone-how-usb-title = Tocchi via USB
iphone-how-usb = Mentre l’iPhone è sbloccato, Trek tocca, scorre e scrive tramite Trek Driver, un piccolo test runner dentro l’app di Trek per iPhone. Si avvia al primo tocco (circa 10 secondi) e si ferma quando non serve più. La sua firma gratuita dura 7 giorni. Il tool ti avvisa quando rinnovarla.
iphone-how-others-title = Altri modi
iphone-how-others-driver = Mentre l’iPhone è bloccato, i tocchi passano da Duplicazione iPhone (un iPhone con l’account Apple di questo Mac) o dal Bluetooth (un altro account).
iphone-how-others-mirroring-driver = Quando l’iPhone è sbloccato, Trek Driver gestisce i tocchi. Se usi un altro account Apple, puoi anche abbinare l’iPhone a Trek via Bluetooth.
iphone-how-others-mirroring = Un iPhone con un altro account Apple può invece abbinarsi a Trek via Bluetooth, e allora riceve i tocchi anche mentre è sbloccato.
iphone-how-others-bluetooth-driver = Un iPhone con l’account Apple di questo Mac riceve invece i tocchi da Duplicazione iPhone, e da Trek Driver mentre è sbloccato.
iphone-how-others-bluetooth = Un iPhone con l’account Apple di questo Mac riceve invece i tocchi da Duplicazione iPhone, mentre è bloccato.
iphone-how-files-title = App e file
iphone-how-files = L’installazione delle app e la copia dei file passano dal cavo (o dal Wi-Fi), senza nulla da configurare.
iphone-how-wifi-title = Via Wi-Fi
iphone-how-wifi = Dopo il primo collegamento via cavo e l’autorizzazione, puoi usare il Wi-Fi se nel Finder hai attivato «Mostra questo iPhone se è attiva la connessione al Wi-Fi» e Xcode si connette al telefono in rete. Con l’iPhone sbloccato, Trek Driver gestisce schermo e tocchi con un leggero ritardo rispetto al cavo. Con l’iPhone bloccato, i tocchi passano da Duplicazione iPhone.
iphone-how-hands-title = Il tuo mouse e la tua tastiera
iphone-how-hands = Fai clic per simulare un tocco o tieni premuto per un tocco prolungato. Al rilascio, l’iPhone riproduce il trascinamento con le stesse pause. Duplicazione iPhone lo converte in uno scorrimento rettilineo. Usa il trackpad o la rotella del mouse per scorrere. Dopo un clic, la tastiera controlla l’iPhone. Premi Esc o fai clic fuori dal tool per tornare a scrivere sul computer.

## What keeps iPhone Mirroring from the iPhone

iphone-blocker-mac-region = Duplicazione iPhone non è offerta nel paese o nella regione del Mac (nell’UE è disattivata), quindi qui Trek non può usarla per toccare.
iphone-blocker-restricted = Il profilo di gestione del Mac disattiva Duplicazione iPhone: chiedi a chi gestisce il Mac di consentirla.
iphone-blocker-wifi-off = Attiva il Wi-Fi del Mac: serve a Duplicazione iPhone.
iphone-blocker-bluetooth-off = Attiva il Bluetooth del Mac: Duplicazione iPhone lo usa per trovare l’iPhone.
iphone-blocker-handoff = Attiva Handoff in Impostazioni di Sistema › Generali › AirDrop e Continuity: serve a Duplicazione iPhone sul Mac e sull’iPhone.
iphone-blocker-sharing = Disattiva Condivisione internet in Impostazioni di Sistema › Generali › Condivisione: Duplicazione iPhone non può connettersi mentre il Mac condivide la connessione.
iphone-blocker-wifi-network = Connetti il Mac alla rete Wi-Fi dell’iPhone.
iphone-blocker-unlocked = Blocca l’iPhone: Duplicazione iPhone si connette solo mentre è bloccato.
iphone-blocker-phone-wifi = Connetti l’iPhone alla rete Wi-Fi del Mac, con Wi-Fi e Bluetooth attivi: ora non è su quella rete.
iphone-blocker-firewall = Consenti le connessioni in entrata nel firewall del Mac: in Impostazioni di Sistema › Rete › Firewall › Opzioni disattiva «Blocca tutte le connessioni in entrata».
iphone-blocker-vpn = Duplicazione iPhone trova l’iPhone ma perde la connessione: disattiva { $vpn } sul Mac e sull’iPhone, poi riprova.
iphone-blocker-drops = Duplicazione iPhone trova l’iPhone ma perde la connessione: tienilo vicino, sul Wi-Fi del Mac, poi riprova.
iphone-blocker-not-set-up = Riconfigura Duplicazione iPhone: aprila sul Mac con l’iPhone bloccato e vicino, e segui i passaggi.
iphone-blocker-phone-region = L’iPhone rifiuta Duplicazione iPhone nel suo paese o nella sua regione (nell’UE è disattivata), quindi Trek non può usarla per toccare.
iphone-blocker-not-offering = L’iPhone è vicino ma non offre Duplicazione iPhone. Sull’iPhone, in Impostazioni › Generali › AirPlay e Continuity, attiva Handoff e verifica che il Mac sia elencato in Duplicazione iPhone. Poi riavvia l’iPhone e bloccalo.

## Setting up Trek Driver

iphone-driver-needs-mac = Trek Driver si compila e si installa con Xcode, su un Mac. Su un PC il tool iPhone mostra le app e i file, e lo schermo una volta montata la sua immagine disco per sviluppatori.
iphone-driver-needs-xcode = Per compilare l’app di Trek per iPhone con il suo driver serve Xcode, che non è su questo Mac.
iphone-driver-needs-apple-id = A Xcode serve il tuo Apple ID per firmare l’app di Trek per iPhone: aggiungilo in Xcode › Settings › Accounts.
iphone-driver-needs-source = Trek compila la sua app per iPhone dal codice sorgente, che non è ancora su questo Mac.
iphone-driver-unlock = Sblocca l’iPhone: Trek Driver si avvia solo mentre è sbloccato.
iphone-driver-developer-mode = Attiva la modalità sviluppatore sull’iPhone (Impostazioni › Privacy e sicurezza › Modalità sviluppatore).
iphone-driver-ui-automation = Attiva Enable UI Automation sull’iPhone (Impostazioni › Sviluppatore), poi riprova.
iphone-driver-signing-ended = La firma gratuita di Trek Driver è scaduta dopo 7 giorni: reinstalla il driver.
iphone-driver-trust = Autorizza lo sviluppatore sull’iPhone: Impostazioni › Generali › VPN e gestione dispositivi.
iphone-driver-too-many-apps = L’iPhone ha già il numero massimo di app di un Apple ID gratuito (tre).
iphone-driver-xcode-unreachable = Xcode non raggiunge l’iPhone: collegalo una volta (poi Xcode lo raggiunge anche via Wi-Fi), oppure connetti entrambi allo stesso Wi-Fi.
iphone-driver-stopped-said = Trek Driver non si è avviato: { $l }
iphone-driver-stopped = Trek Driver non si è avviato (xcodebuild è terminato senza dire perché).
iphone-driver-over-cable = Trek Driver funziona solo via cavo. Reinstalla il driver per controllare l’iPhone via Wi-Fi.
iphone-driver-no-address = Impossibile determinare l’indirizzo di questo Mac sulla rete dell’iPhone ({ $ip }): connetti entrambi allo stesso Wi-Fi.
iphone-driver-other-build = L’app di Trek per iPhone è la build { $app }, ma Trek Driver è stato compilato con la { $driver }: reinstalla il driver.
iphone-driver-no-folder = Impossibile creare { $folder }: { $e }
iphone-driver-unreadable = Impossibile leggere { $file }: { $e }
iphone-driver-no-xcodebuild = Impossibile eseguire xcodebuild (per Trek Driver serve Xcode): { $e }
iphone-driver-late = Trek Driver non si è avviato entro { $seconds } s. Il suo log: { $log }
iphone-driver-only-mac = Per avviare Trek Driver serve Xcode, quindi per ora si avvia solo da Trek su un Mac.
iphone-not-connected = Nessun iPhone collegato: collegalo, sbloccalo e autorizza { $computer ->
    [mac] questo Mac
   *[pc] questo PC
}.
iphone-setup-stopped = L’installazione si è interrotta prima di finire.

## The iPhone tool on a PC

iphone-service-start = Avvia Apple Mobile Device Service (in Servizi, oppure riavvia il PC): Trek raggiunge l’iPhone tramite quel servizio.
iphone-service-install = Installa Dispositivi Apple dal Microsoft Store: Trek raggiunge l’iPhone tramite l’Apple Mobile Device Service che include.
iphone-service-start-title = Avvia Apple Mobile Device Service
iphone-service-start-detail = È installato ma non è in esecuzione. Avvialo in Servizi (Win+R, services.msc) oppure riavvia il PC.
iphone-service-install-title = Installa Dispositivi Apple dal Microsoft Store
iphone-service-install-detail = Su questo PC Trek raggiunge un iPhone tramite l’Apple Mobile Device Service incluso in quell’app. Poi collega l’iPhone.
iphone-cable-title = Collega il tuo iPhone con un cavo e sbloccalo.
iphone-cable-detail = Usa un cavo dati, non uno di sola ricarica. L’iPhone compare qui un attimo dopo.
iphone-trust-title = Tocca Autorizza sull’iPhone.
iphone-trust-detail = Sbloccalo per vedere la richiesta e inserisci il codice se lo chiede. Nessuna richiesta? Apri Dispositivi Apple con l’iPhone collegato: l’app chiede all’iPhone di autorizzare questo PC.
iphone-unlock-title = Sblocca l’iPhone.
iphone-unlock-detail = Non è stato sbloccato dopo il riavvio. Quando lo sblocchi, Trek ne raggiunge app e file.
iphone-unreachable-title = Trek non raggiunge l’iPhone
iphone-developer-mode-off = La modalità sviluppatore è disattivata sull’iPhone, e qui serve per il suo schermo: attivala in Impostazioni › Privacy e sicurezza › Modalità sviluppatore (l’iPhone si riavvia e ti chiede conferma), poi riprova.
iphone-screen-needs-image = Per mostrare qui lo schermo dell’iPhone e toccarlo, Trek monta la sua immagine disco per sviluppatori. Copia su questo PC la cartella iOS_DDI di un Mac con Xcode (/Library/Developer/DeveloperDiskImages/iOS_DDI) e sceglila. Resta montata finché l’iPhone non si riavvia.
iphone-image-choose = Scegli la cartella…
iphone-image-mounting = Montaggio dell’immagine disco per sviluppatori, firmata da Apple per questo iPhone, in corso…
iphone-screen-looking = Ricerca dello schermo dell’iPhone in corso…
iphone-screen-hint = Fai clic per simulare un tocco e trascina per scorrere. Scrivi nella casella e premi Invio per trasferire il testo all’iPhone. Con Shift+Invio invii anche il tasto Invio.
iphone-type-placeholder = Scrivi sull’iPhone…

## The iPhone's services: what went wrong, before ": " and the system's own words

iphone-usbmuxd-unreachable = Impossibile raggiungere usbmuxd (servizio Apple Mobile Device)
iphone-not-connected-udid = L’iPhone { $udid } non è collegato: collegalo, sbloccalo e autorizza { $computer ->
    [mac] questo Mac
   *[pc] questo PC
}.
iphone-runtime-failed = Impossibile avviare il runtime del dispositivo
iphone-lockdown-unreachable = Impossibile aprire lockdown
iphone-lockdown-session = Impossibile avviare una sessione di lockdown
iphone-not-paired = Questo { $computer ->
    [mac] Mac
   *[pc] PC
} non è abbinato all’iPhone (sbloccalo e tocca Autorizza)
iphone-assistive-unread = Impossibile leggere AssistiveTouch
iphone-assistive-not-set = Impossibile impostare AssistiveTouch
iphone-apps-unreachable = Impossibile aprire installation_proxy
iphone-apps-not-listed = Impossibile elencare le app
iphone-clock-unread = Impossibile leggere il fuso orario dell’iPhone
iphone-clock-unsaid = L’iPhone non ha indicato il suo fuso orario
iphone-package-missing = { $path } non esiste
iphone-install-failed = Installazione non riuscita
iphone-install-late = L’iPhone ha smesso di rispondere durante l’installazione: sbloccalo, tienilo collegato o sullo stesso Wi-Fi e riprova.
iphone-files-unreachable = Impossibile aprire i file dell’iPhone (AFC)
iphone-house-arrest-unreachable = Impossibile aprire house_arrest
iphone-documents-unreachable = I documenti di { $app } non sono raggiungibili (solo app con condivisione dei file)
iphone-file-not-created = Impossibile creare il file sull’iPhone
iphone-file-not-written = Impossibile scrivere sull’iPhone
iphone-file-not-finished = Impossibile completare il file
iphone-file-not-opened = Impossibile aprire il file sull’iPhone
iphone-file-unread = Impossibile leggere dall’iPhone
iphone-file-not-saved = Impossibile scrivere { $file }
iphone-folder-not-listed = Impossibile elencare la cartella
iphone-file-not-removed = Impossibile rimuoverlo

## The iPhone's screen on a PC: what went wrong

iphone-type-us-keyboard = Per ora su questo PC si scrive come con una tastiera americana, che non ha { $character }. Scrivi il resto, oppure incollalo sull’iPhone.
iphone-image-no-chip = L’immagine disco per sviluppatori non supporta questo iPhone (chip { $chip }). Copia l’immagine da un Mac con una versione più recente di Xcode.
iphone-image-no-place = { $manifest } non specifica il percorso dell’immagine per questo iPhone.
iphone-image-bad-manifest = { $manifest } non è il manifest di un’immagine disco per sviluppatori.
iphone-image-not-there = { $folder } non ha un’immagine disco per sviluppatori: scegli la cartella iOS_DDI copiata da un Mac con Xcode (/Library/Developer/DeveloperDiskImages/iOS_DDI).
iphone-image-incomplete = In { $folder } manca { $file }, che il suo manifest indica: copia di nuovo l’intera cartella iOS_DDI.
iphone-screen-stopped = La connessione di Trek allo schermo dell’iPhone si è interrotta. Riprova.
iphone-screen-late = L’iPhone non ha risposto in tempo.
iphone-mounter-unreachable = Impossibile raggiungere il servizio dell’iPhone che monta le immagini disco
iphone-image-not-asked = Impossibile chiedere all’iPhone la sua immagine disco per sviluppatori
iphone-cryptex-unread = Impossibile leggere il cryptex dell’immagine disco per sviluppatori
iphone-chip-unread = Impossibile leggere l’ID del chip dell’iPhone
iphone-chip-not-number = L’ID del chip dell’iPhone non è un numero.
iphone-image-not-installed = Impossibile installare l’immagine disco per sviluppatori ({ $e }). Usa un’immagine di Xcode compatibile con la versione di iOS installata su questo iPhone.
iphone-image-not-mounted = Impossibile montare l’immagine disco per sviluppatori ({ $e }). Usa un’immagine di Xcode compatibile con la versione di iOS installata su questo iPhone.
iphone-image-signing-unread = Impossibile leggere per cosa è firmata l’immagine dell’iPhone
iphone-chip-key-unsaid = L’iPhone non ha indicato il suo { $key }.
iphone-tunnel-not-opened = Impossibile aprire il tunnel CoreDevice dell’iPhone (iOS 17 o successivo)
iphone-tunnel-not-started = Impossibile avviare il tunnel
iphone-services-unreachable = Impossibile raggiungere i servizi dell’iPhone
iphone-services-silent = I servizi dell’iPhone non hanno risposto
iphone-service-missing = L’iPhone non ha offerto il suo servizio { $service ->
    [screenshot] per gli screenshot
    [touch] per i tocchi
    [keyboard] per la tastiera
    [app] per le app
   *[display] per lo schermo
} ({ $e }). La sua immagine disco per sviluppatori potrebbe non essere montata, o il suo iOS potrebbe non averlo.
iphone-screenshot-missing = Lo screenshot non è arrivato
iphone-screenshot-not-png = Lo screenshot non è un PNG.
iphone-touch-failed = Tocco non riuscito
iphone-typing-failed = Digitazione non riuscita
iphone-home-failed = Ritorno alla schermata Home non riuscito
iphone-stream-port = Una porta UDP per il flusso
iphone-stream-audio-offer = L’offerta audio del flusso
iphone-stream-audio = L’audio del flusso
iphone-stream-video-offer = L’offerta video del flusso
iphone-stream-video = Il video del flusso

## The iPhone tool: finding the iPhone, and who has it

iphone-look-again = Cerca di nuovo l’iPhone
iphone-looking = Ricerca dell’iPhone in corso…
iphone-open-store = Apri il Microsoft Store
iphone-agent-using = L’agente sta usando il tuo iPhone
iphone-agent-has = L’agente ha il controllo dell’iPhone
iphone-agent-stop-tip = Riprendi il controllo dell’iPhone e disattiva i relativi tool dell’agente per il resto del turno
iphone-agent-taken = Hai di nuovo il controllo dell’iPhone. L’agente potrà usarlo dal prossimo turno.
iphone-agent-looking = Acquisizione dello screenshot…
iphone-agent-reading = Lettura dello schermo…
iphone-agent-tapping = Tocco in corso…
iphone-agent-swiping = Scorrimento in corso…
iphone-agent-home = Ritorno alla schermata Home…
iphone-agent-opening = Apertura di un’app…
iphone-agent-installing = Installazione di un’app…
iphone-agent-copying = Copia di un file…
iphone-agent-removing = Rimozione di un file…
iphone-agent-files = Consultazione dei suoi file…
iphone-agent-apps = Elenco delle sue app…
iphone-agent-releasing = Restituzione del controllo dell’iPhone…
iphone-agent-checking = Controllo dell’iPhone…

## An agent's request to install an app or change files, on the thread's card

iphone-ask-install = Installare { $file } sul tuo iPhone
iphone-ask-remove = Rimuovere { $file } dal tuo iPhone
iphone-ask-copy-from = Copiare { $file } dal tuo iPhone su questo computer
iphone-ask-copy-to = Copiare { $file } sul tuo iPhone
iphone-ask-place = { $path } in { $app }

## The iPhone tool: its screen

iphone-picture-unread = Impossibile leggere l’immagine dello schermo: { $e }
iphone-assistive-on-failed = Impossibile attivare AssistiveTouch: { $e }
iphone-assistive-off-failed = Impossibile disattivare AssistiveTouch: { $e }

## The iPhone tool: its apps

iphone-apps = App
iphone-apps-count = App · { $count }
iphone-install-app = Installa un’app…
iphone-not-an-app = { $name } non è un’app: scegli un .ipa firmato per questo iPhone.
iphone-installed = { $name } è sull’iPhone. Se è un’app firmata per lo sviluppo, si apre dopo che ne autorizzi lo sviluppatore sull’iPhone (Impostazioni › Generali › VPN e gestione dispositivi).
iphone-not-installed = Impossibile installare { $name }: { $e }
iphone-apps-failed = { iphone-apps-not-listed }: { $e }
iphone-apps-none = { -os.kind ->
    [mac] Nessuna tua app su questo iPhone. Installane una firmata per questo dispositivo con «{ iphone-install-app }» o trascina qui un file .ipa.
   *[other] Nessuna tua app su questo iPhone. Installane una firmata per questo dispositivo con «{ iphone-install-app }»
}
iphone-app-files-tip = Questa app accetta file: apri i suoi Documenti

## The iPhone tool: its files

iphone-add-file = Aggiungi un file…
iphone-add-file-tip = Copia un file da { -this-computer } in questa cartella
iphone-open-folder-first = Prima apri una cartella in cui copiare (per esempio Downloads, non il Rullino foto)
iphone-media-folder = iPhone (la sua cartella multimediale)
iphone-app-documents = Documenti di { $name }
iphone-up-folder = Cartella superiore
iphone-folder-failed = Impossibile elencare { $path }: { $e }
iphone-folder-empty = Ancora nulla qui.
iphone-copy-to = Copia sull’iPhone
iphone-copying = Copia di { $name } sull’iPhone in corso…
iphone-copied = { $name } ({ $size }) copiato sull’iPhone.
iphone-not-copied = Impossibile copiare { $name }: { $e }
iphone-save-file = Salva su { -this-computer }…
iphone-saving = Salvataggio di { $name } in corso…
iphone-saved = { $name } salvato in { $path }.
iphone-not-saved = Impossibile salvare { $name }: { $e }
iphone-remove = Rimuovi dall’iPhone
iphone-remove-ask = Rimuovere?
iphone-remove-again = Fai di nuovo clic per rimuoverlo dall’iPhone
iphone-removing = Rimozione di { $name } in corso…
iphone-removed = { $name } rimosso dall’iPhone.
iphone-not-removed = Impossibile rimuovere { $name }: { $e }
iphone-open-folder-first-notice = { iphone-open-folder-first }.

## The iPhone tool on a Mac: its header, and what stands in for the picture

iphone-home-screen = Schermata Home
iphone-home-bar-tip = Schermata Home (o trascina verso l’alto per il selettore app)
iphone-how = Come funziona
iphone-typing-keys = Ciò che scrivi va all’iPhone · esc
iphone-none-yet = In attesa di un iPhone via cavo. Collegalo con un cavo dati, sbloccalo e tocca Autorizza se lo chiede.
iphone-picture-locked = iPhone bloccato. Lo schermo compare qui quando lo sblocchi o quando Trek lo controlla.
iphone-picture-wifi-starting = Via Wi-Fi lo schermo arriva tramite Trek Driver, che si sta avviando…
iphone-picture-wifi-plug = Collega l’iPhone per vederne lo schermo: via Wi-Fi arriva tramite Trek Driver.
iphone-picture-unlock = Sblocca l’iPhone per vederne lo schermo.
iphone-helper-not-started = Impossibile avviare l’helper dell’iPhone: { $e }
iphone-helper-not-built = Impossibile compilare l’helper dell’iPhone: { $e }
iphone-helper-no-compiler = Impossibile eseguire il compilatore Swift: { $e }
iphone-helper-no-tools = swiftc non riuscito (installa gli strumenti da riga di comando: xcode-select --install)
