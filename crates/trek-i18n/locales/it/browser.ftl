## The Browser's tabs and toolbar

browser-tab-new = Nuova scheda
browser-new-tab = Nuova scheda
browser-tab-keep-awake = Mantieni attiva
browser-tab-close = Chiudi scheda
browser-tab-bot = Profilo browser di { $name }
browser-address-hint = Cerca o inserisci un indirizzo
browser-empty = Cerca o inserisci un indirizzo
browser-nav-back = Indietro
browser-nav-forward = Avanti
browser-nav-stop = Interrompi
browser-more = Altro
browser-pick = Seleziona un elemento per la chat
browser-pick-hint = Fai clic su un elemento della pagina per aggiungerlo alla chat
browser-pick-cancel = Esc per annullare
browser-pick-unchecked = Trek non è riuscito a verificare cosa hai selezionato in questa pagina.
browser-get-webview2 = Scarica WebView2

## The Browser's ⋯ menu

browser-scheme = Pagine
browser-scheme-auto = Auto
browser-scheme-light = Chiaro
browser-scheme-dark = Scuro
browser-scheme-auto-tip = Pagine: Auto, come il tema di Trek (clic per Chiaro)
browser-scheme-light-tip = Pagine: Chiaro (clic per Scuro)
browser-scheme-dark-tip = Pagine: Scuro (clic per Auto)
browser-force-dark = Scurisci le pagine senza tema scuro
browser-block-networks = Blocca reti pubblicitarie e tracker
browser-block-trackers = Blocca i tracker
browser-copy-url = Copia URL
browser-hard-reload = Ricarica senza cache
browser-open-default = Apri nel browser predefinito
browser-open-safari = Apri in Safari
browser-passwords = Password…
browser-devtools = Strumenti di sviluppo
browser-devtools-extension = Pannelli di { $name }
browser-clear-data = Cancella cookie e dati dei siti
browser-data-cleared = Dati di navigazione cancellati

## The ad blocker

browser-block-ads-lists = Blocca la pubblicità (elenchi di uBlock Origin)
browser-block-ads-with = Blocca la pubblicità ({ $name })
browser-block-ads-everywhere = Blocca la pubblicità su tutti i siti…
browser-allow-ads = Consenti la pubblicità su { $site }
browser-block-element = Blocca un elemento…
browser-webview2-silent = WebView2 non ha risposto.
browser-adblock-installed = { $name } installato: blocca la pubblicità in ogni scheda
browser-adblock-install-failed = Installazione del blocco della pubblicità non riuscita: { $error }

## Screenshots and downloads

browser-capture = Cattura uno screenshot della pagina per la chat
browser-capture-permission = Cattura dello schermo non riuscita. Controlla che Trek abbia l’autorizzazione Registrazione schermo.
browser-capture-too-large = immagine troppo grande
browser-capture-nothing = Niente da catturare.
browser-capture-failed = Impossibile catturare la pagina: { $error }
browser-capture-closed = La pagina si è chiusa prima della cattura.
browser-capture-blank = Impossibile acquisire lo screenshot. La pagina non è ancora visibile.
browser-downloading = Download di { $name } in corso…
browser-downloaded = { $name } scaricato in { $folder }
browser-downloaded-unnamed = File scaricato
browser-download-failed = Impossibile scaricare { $name }. Riprova con il link.
browser-download-failed-unnamed = Impossibile scaricare il file. Riprova con il link.
browser-downloads-folder = Download

## What a page asks of the user

browser-sheet-tab = Mostra come scheda
browser-site-outside = Apri nel tuo browser
browser-site-back = Torna a { $site }
browser-ask-this-page = Questa pagina
browser-ask-its-app = la sua app
browser-ask-says = { $site } dice
browser-ask-camera = { $site } vuole usare la fotocamera
browser-ask-microphone = { $site } vuole usare il microfono
browser-ask-camera-microphone = { $site } vuole usare la fotocamera e il microfono
browser-ask-location = { $site } vuole conoscere la tua posizione
browser-ask-app = { $site } vuole aprire { $app }
browser-ask-no-app = { $site } ha provato ad aprire un link { $scheme }: che nessuna app su { -this-computer } può aprire
browser-ask-file = { $site } vuole aprire { $file }, un file su { -this-computer }
browser-ask-deny = Non consentire

## The page shown when a load fails: its heading, the heading on its tab, and why

browser-error-reach = Impossibile raggiungere questa pagina
browser-error-reach-tab = Pagina non raggiungibile
browser-error-open = Impossibile aprire questa pagina
browser-error-open-tab = Pagina non aperta
browser-error-secure = Connessione sicura non riuscita
browser-error-crashed = Questa pagina ha smesso di funzionare
browser-error-check = Controlla l’indirizzo o assicurati che il server sia in esecuzione.
browser-error-port = La porta { $port } è riservata a un altro tipo di servizio, quindi i browser non aprono pagine lì. Se il server è tuo, usa un’altra porta.
browser-error-not-found = Trek non trova il server { $host }. Controlla che l’indirizzo non contenga errori.
browser-error-refused = { $host } ha rifiutato la connessione. Se il server è tuo, assicurati che sia in esecuzione.
browser-error-unreached = { $host } non è raggiungibile. Se il server è tuo, assicurati che sia in esecuzione.
browser-error-slow = { $host } ha impiegato troppo tempo a rispondere.
browser-error-lost = La connessione di rete si è interrotta durante il caricamento della pagina.
browser-error-offline = { -os.kind ->
    [mac] Questo Mac
    [windows] Questo PC
   *[other] Questo computer
} non è connesso a Internet.
browser-error-certificate = Il certificato di { $host } non è valido. Potresti essere connesso a un altro server. Anche { $browser } mostrerebbe un avviso.
browser-error-certificate-date = Il certificato di { $host } è scaduto o non è ancora valido. Controlla data e ora di { -this-computer }.
browser-error-no-tls = Non è stato possibile stabilire una connessione sicura con { $host }.
browser-error-unreadable = { $host } ha inviato una risposta che il browser non è riuscito a leggere.
browser-error-redirects = { $host } ha reindirizzato troppe volte. Può essere utile cancellarne i cookie (menu ⋯).
browser-error-sign-in = { $host } richiede un accesso che il browser non può mostrare qui. Apri la pagina nel browser predefinito dal menu ⋯.
browser-error-plain = { $host } non offre una connessione sicura (https) e macOS blocca quella non protetta.
browser-error-no-file = Non c’è nessun file a questo indirizzo.
browser-error-scheme = Gli indirizzi { $scheme }: non si possono aprire nel browser di Trek.
browser-error-kind = La pagina ha inviato un tipo di file che il browser non può mostrare.
browser-error-forbidden = Il browser non consente questo indirizzo, quindi non si può aprire qui.
browser-error-scripts = Questa scheda ha accumulato più script di pagina di quanti il browser possa passare a una nuova pagina. Chiudila e apri la pagina in un’altra scheda.
browser-error-blocked = Il blocco di pubblicità e tracker ha fermato questa pagina. Per caricarla, consenti la pubblicità su questo sito dal menu ⋯.
browser-error-other = Il caricamento si è interrotto con un errore ({ $error }).
browser-error-process = Il processo che mostra la pagina si è chiuso più di una volta. Riprova o apri la pagina nel browser predefinito dal menu ⋯.

## The page a new tab opens on

browser-start-search = Cerca con Google o inserisci un indirizzo
browser-start-port = Scrivi una porta come { $port } per aprire { $address }
browser-start-servers = Server locali
browser-start-rescan = Cerca di nuovo
browser-start-looking = Ricerca dei server di sviluppo in corso…
browser-start-no-servers = Nessun server di sviluppo in esecuzione sulle porte più comuni.
browser-start-links = Link rapidi

## An agent using the Browser

browser-agent-using = L’agente sta usando il browser
browser-agent-used = L’agente ha usato il browser
browser-agent-stop-tip = Riprendi il controllo del browser e disattiva i relativi tool dell’agente per il resto del turno
browser-agent-taken = Hai il controllo del browser
browser-agent-taken-note = L’agente potrà usarlo di nuovo dal prossimo turno
browser-agent-hand-back = Restituisci il controllo
browser-agent-waiting = In attesa della tua approvazione…
browser-agent-opening = Apertura di una pagina…
browser-agent-reading = Lettura della pagina…
browser-agent-clicking = Clic in corso…
browser-agent-typing = Scrittura in corso…
browser-agent-signing-in = Inserimento delle credenziali…
browser-agent-pressing = Pressione di un tasto…
browser-agent-choosing = Scelta di un’opzione…
browser-agent-pointing = Spostamento del puntatore…
browser-agent-scrolling = Scorrimento in corso…
browser-agent-waiting-page = In attesa della pagina…
browser-agent-screenshot = Cattura di uno screenshot…
browser-agent-script = Esecuzione di uno script…
browser-agent-history = Navigazione nella cronologia…
browser-agent-tabs = Gestione delle schede…

## What an agent asks to do, on its thread's approval card (after "<Agent> wants to:")

browser-allow-page = una pagina
browser-allow-other-site = un altro sito
browser-allow-this-computer = questo computer
browser-allow-element = un elemento
browser-allow-the-element = un elemento
browser-allow-framed = Si trova in un frame di { $frame } nella pagina su { $page }.
browser-allow-unchecked-click = Fare clic su { $element } su { $site }
browser-allow-unchecked-type = Scrivere in { $element } su { $site }
browser-allow-unchecked-press = Premere un tasto in { $element } su { $site }
browser-allow-unchecked-click-note = Trek non ha potuto controllare questa pagina nel proprio ambiente script (l’ambiente isolato non si è avviato), quindi non può garantire cosa fa { $element }. L’agente vuole comunque fare clic.
browser-allow-unchecked-type-note = Trek non ha potuto controllare questa pagina nel proprio ambiente script (l’ambiente isolato non si è avviato), quindi non può garantire cosa fa { $element }. L’agente vuole comunque scriverci.
browser-allow-unchecked-press-note = Trek non ha potuto controllare questa pagina nel proprio ambiente script (l’ambiente isolato non si è avviato), quindi non può garantire cosa fa { $element }. L’agente vuole comunque premere lì un tasto.
browser-allow-untrusted = Il controllo di Trek è stato eseguito nell’ambiente della pagina stessa, quindi non può garantire cosa fa { $element }.
browser-allow-untrusted-unnamed = Il controllo di Trek è stato eseguito nell’ambiente della pagina stessa, quindi non può garantire cosa farà l’azione.
browser-allow-outgoing-open = Aprire una pagina su { $site }
browser-allow-outgoing-open-note = L’indirizzo viene inviato a { $site }, quindi controlla che non contenga dati tuoi.
browser-allow-outgoing-type = Scrivere in una pagina su { $site }
browser-allow-outgoing-type-note = { $site } può leggere ciò che viene scritto, anche senza invio.
browser-allow-file = Aprire un file di questo computer
browser-allow-file-note = L’agente vuole aprire { $file } nel browser e leggerlo.
browser-allow-script = Eseguire uno script su { $site }
browser-allow-password = Scrivere in un campo password su { $site }
browser-allow-password-note = L’agente vuole scrivere in { $element } su { $page }.
browser-allow-download = Scaricare un file da { $site }
browser-allow-download-note = L’agente vuole fare clic su { $element }, che scarica { $file }.
browser-allow-form = Inviare un modulo da { $from } a { $to }
browser-allow-form-click = Il clic dell’agente su { $element } invia un modulo di { $page } a { $action } (un altro sito).
browser-allow-form-space = Premendo la barra spaziatrice su { $element }, l’agente invierà un modulo da { $page } a { $action }, un altro sito.
browser-allow-form-enter = Premendo Invio in { $element }, l’agente invierà un modulo da { $page } a { $action }, un altro sito.
browser-allow-script-buys = Uno script potrebbe avviare un acquisto o un pagamento da questa pagina. Trek chiede conferma ogni volta.
browser-allow-script-may-buy = Trek chiede conferma perché non ha potuto verificare su tutta la pagina se uno script possa avviare un acquisto o un pagamento.
browser-allow-purchase = Procedere con un acquisto su { $site }
browser-allow-purchase-click = L’agente vuole fare clic su { $element } su { $site }. Potrebbe effettuare un ordine o un pagamento, quindi Trek chiede ogni volta.
browser-allow-purchase-enter = L’agente vuole premere Invio in { $element } su { $site }. Potrebbe effettuare un ordine o un pagamento, quindi Trek chiede ogni volta.
browser-allow-screenshot = Catturare uno screenshot di { $site }
browser-allow-screenshot-note = Se la pagina mostra la password, la mostra anche lo screenshot.
browser-allow-filled-page = Questa pagina contiene una password inserita da Trek per te e uno script può leggerla. Consenti solo se sai cosa fa lo script.
browser-allow-filled-tab = Un’altra scheda di questo sito contiene una password inserita da Trek per te e uno script può leggerla. Consenti solo se sai cosa fa lo script.

## A site's request for a passkey, on the bar above its page

browser-passkey-offer = Accedi a { $site } con una passkey salvata in Trek
browser-not-now = Non ora
browser-passkey-use-password = Usa password salvata
browser-passkey-sign-in = Accedi
browser-passkey-confirm-create = Su { $site }: conferma la tua identità per creare la passkey
browser-passkey-confirm-use = Su { $site }: conferma la tua identità per usare la passkey
browser-system-prompt = Touch ID o la password del Mac, nella richiesta del sistema.
browser-passkey-on-thread = Su { $site }: la richiesta di passkey di un agente è in attesa nel suo thread
browser-passkey-on-thread-note = Consentila o negala nella scheda di approvazione del thread.
browser-passkey-already = Su { $site }: Trek ha già una passkey per questo account
browser-passkey-already-note = Non verrà aggiunto nulla. Usala per accedere oppure eliminala prima in Impostazioni › { settings-page-passwords }.
browser-passkey-create = Su { $site }: creare una passkey per «{ $account }»?
browser-passkey-create-note = Trek la conserva su { -this-computer } e la usa per farti accedere in questo browser. Non viene salvata nel Portachiavi iCloud né in un gestore di password.
browser-passkey-replace-note = Trek la conserva su { -this-computer } e la usa per farti accedere in questo browser, al posto della passkey che ha ora per questo account. Non viene salvata nel Portachiavi iCloud né in un gestore di password.
browser-passkey-none = Su { $site }: Trek non ha passkey per questo sito
browser-passkey-none-note = Accedi in un altro modo e aggiungi una passkey dalle impostazioni di sicurezza dell’account: Trek la conserva per la prossima volta.
browser-passkey-sign-in-as = Su { $site }: accedere come «{ $account }»?
browser-passkey-sign-in-which = Su { $site }: accedi con una passkey. Con quale account?
browser-passkey-kept-note = Conferma con Touch ID o la tua password. La passkey è conservata da Trek su { -this-computer }.
browser-passkey-your-account = il tuo account
browser-passkey-an-account = un account
browser-passkey-saved = Passkey per { $account } su { $site } salvata in Trek su { -this-computer }
browser-passkey-saved-keychain = Passkey per { $account } su { $site } salvata in Trek su { -this-computer } ({ -credential-store(case: "in") }, perché { -the-computer } non ha il Secure Enclave)
browser-passkey-reason-create = creare una passkey per { $account } su { $site }
browser-passkey-reason-sign-in = accedere a { $site } come { $account }
browser-passkey-not-verified = questo Mac non è riuscito a verificare la tua identità: { $error } ({ $code })
browser-allow-passkey-create = Creare una passkey su { $site } per «{ $account }»
browser-allow-passkey-create-note = Una pagina nel browser ({ $page }) l’ha chiesta mentre l’agente usava il browser. Se consenti, all’account viene aggiunta una passkey conservata in Trek su questo Mac. Confermi con Touch ID. Viene chiesto ogni volta.
browser-allow-passkey-use = Accedere a { $site } con la tua passkey per «{ $account }»
browser-allow-passkey-use-one = Accedere a { $site } con una delle tue passkey
browser-allow-passkey-use-note = Una pagina nel browser ({ $page }) l’ha chiesto mentre l’agente usava il browser. Se consenti, il browser accede a quell’account. Confermi con Touch ID. Viene chiesto ogni volta.

## Filling and saving a password, on the bar above a page

browser-password-offer = Compila con una password salvata in Trek per { $site }
browser-password-unlock = Sblocca il portachiavi del computer per usare le password salvate in Trek
browser-password-framed-site = { $site } in un frame su { $page }
browser-password-framed-note = Il modulo di accesso appartiene a { $site } ed è incorporato in { $page }.
browser-password-fill = Compila
browser-password-fill-saved-for = Su { $site }: compilare con l’account «{ $account }», salvato per { $saved }?
browser-password-fill-account = Su { $site }: compilare con l’account «{ $account }»?
browser-password-fill-which = Quale password vuoi inserire su { $site }?
browser-password-fill-frame-note = Trek compila solo quel frame, con una password salvata per { $sites }. { $confirms }
browser-password-fill-other-note = È una password salvata per { $sites }. { $confirms }
browser-password-fill-note = { -os.kind ->
    [linux] Conferma con la password del computer.
   *[other] Conferma con Touch ID o la tua password.
}
browser-password-fill-admin = Trek chiederà al sistema di verificare prima la password di un amministratore.
browser-password-fill-lately = Hai inserito da poco la password del computer, quindi non viene chiesta di nuovo.
browser-password-save-account = Su { $site }: salvare «{ $account }»?
browser-password-update-account = Su { $site }: aggiornare «{ $account }»?
browser-password-save-note = { -os.kind ->
    [linux] Trek la conserva su { -this-computer }, cifrata con una chiave nel portachiavi del computer, e la propone solo su questo sito. In Impostazioni › { settings-page-passwords } trovi tutto ciò che conserva.
   *[other] Trek la conserva su { -this-computer }, cifrata con una chiave nel tuo portachiavi di login, e la propone solo su questo sito. In Impostazioni › { settings-page-passwords } trovi tutto ciò che conserva.
}
browser-password-save-frame-note = { -os.kind ->
    [linux] Trek la conserva per { $site } su { -this-computer }, cifrata con una chiave nel portachiavi del computer, e la propone solo a quel sito. In Impostazioni › { settings-page-passwords } trovi tutto ciò che conserva.
   *[other] Trek la conserva per { $site } su { -this-computer }, cifrata con una chiave nel tuo portachiavi di login, e la propone solo a quel sito. In Impostazioni › { settings-page-passwords } trovi tutto ciò che conserva.
}
browser-password-update = Aggiorna
browser-password-windows = Su { $site }: chiudi prima le altre finestre
browser-password-windows-note = Un agente ha eseguito uno script in questa pagina o in una finestra che condivide con un’altra scheda e potrebbe leggere una password inserita da Trek. Chiudi l’altra finestra, ricarica questa pagina e usa l’icona della chiave per compilare.
browser-password-reload = Su { $site }: ricarica la pagina, poi compila
browser-password-reload-note = Un agente ha eseguito uno script in questa pagina o in un’altra scheda di questo sito e potrebbe leggere una password inserita da Trek. Ricarica per ripartire da zero, poi usa l’icona della chiave per compilare.
browser-password-reload-frame-note = Un agente ha eseguito uno script in questa pagina o in un’altra scheda del sito { $site } e potrebbe leggere una password inserita da Trek. Ricarica per ripartire da zero, poi usa l’icona della chiave per compilare.
browser-password-confirm = Su { $site }: conferma la tua identità
browser-password-confirm-desktop = Se il sistema lo richiede, inserisci la password del computer nella finestra di sistema.
browser-password-confirm-admin = Se il sistema lo richiede, inserisci la password di un amministratore nella finestra di sistema.
browser-password-saved = Password salvata
browser-password-updated = Password aggiornata
browser-password-reason = inserire la password di { $account } su { $site }
browser-password-reason-saved-for = inserire la password di { $account }, salvata per { $saved }, su { $site }

## Why a rule of an imported uBlock Origin was skipped, after a count

browser-skip-redirects = reindirizzamenti che riscrivono l’URL
browser-skip-methods = metodi di richiesta
browser-skip-conditions = altre condizioni
browser-skip-regexes = espressioni regolari
browser-skip-patterns = pattern
browser-skip-domains = domini
browser-skip-actions = azioni sconosciute
browser-skip-unreadable = illeggibili

## Importing uBlock Origin, and Trek's own blocker

browser-adblock-extension = Installato come estensione del browser
browser-adblock-rules = Regole: { $total } → { $active } attive, { $skipped } ignorate
browser-adblock-rules-redirects = Regole: { $total } → { $active } attive, { $skipped } ignorate ({ $redirects } reindirizzamenti convertiti in blocchi)
browser-adblock-hiding = regole per nascondere elementi: { $count }
browser-adblock-no-manifest = La cartella non contiene manifest.json: scegli quella dell’estensione.
browser-adblock-too-large = Il file è troppo grande per essere un’estensione.
browser-adblock-archive = L’archivio non contiene manifest.json.
browser-adblock-unreadable = Impossibile leggere { $path }: { $error }
browser-adblock-not-json = { $path } non è un JSON valido: { $error }
browser-adblock-not-rules = { $path } non è un elenco di regole.
browser-adblock-no-rules = { $name } non contiene regole declarativeNetRequest, le uniche che il blocco della pubblicità di Trek legge. Scegli una versione di uBlock Origin con una cartella rulesets (o uBlock Origin Lite).
browser-adblock-copy-failed = Impossibile copiare l’estensione: { $error }
browser-adblock-damaged = Le regole del blocco della pubblicità sono danneggiate: importale di nuovo.
browser-adblock-importing = Importazione in corso…
browser-adblock-import-failed = Importazione non riuscita: { $error }
browser-adblock-compiling = Compilazione in corso…
browser-webkit-silent = WebKit non ha risposto.
browser-adblock-compile-failed = Compilazione delle regole per bloccare la pubblicità non riuscita: { $error }
browser-blocker-first-download = Prima scarica gli elenchi, circa { $size } MB
browser-blocker-fetching = Download degli elenchi di uBlock Origin in corso…
browser-blocker-stopped = Il download si è interrotto.
browser-blocker-scriptlets-reading = Lettura degli scriptlet di uBlock Origin in corso…
browser-blocker-building = Preparazione del blocco della pubblicità in corso…
browser-blocker-no-lists = Non è stato possibile scaricare nessun elenco di filtri.
browser-blocker-compiling = Compilazione delle regole per bloccare la pubblicità in corso…
browser-blocker-rules = { $lists } elenchi · { $filters } filtri di rete → { $rules } regole WebKit
browser-blocker-filters = { $lists } elenchi · { $filters } filtri di rete
browser-blocker-scriptlets = { $count } scriptlet (uBlock Origin { $version })
browser-blocker-stale = Elenchi non aggiornati: { $count }
browser-adblock-import-button = Importa
browser-adblock-not-compiled = WebKit non è riuscito a compilare le regole.
browser-adblock-no-store = Impossibile aprire l’archivio delle regole di WebKit.

## The Extensions page's starter list

browser-starter-ublock = Blocca pubblicità e tracker con regole declarativeNetRequest.
browser-starter-dark = Un tema scuro per ogni sito web.
browser-starter-grammarly = Segnala gli errori mentre scrivi. Per le sue correzioni serve un account Grammarly.
browser-starter-passwords = Gestore di password.
browser-starter-vimium = Scorciatoie da tastiera per navigare, in stile Vim.
browser-starter-badger = Impara a bloccare i tracker invisibili.
browser-starter-react = Ispeziona i componenti React.
browser-starter-row = { $blurb } Qui { $why }.
browser-starter-verdict = { $verdict }: { $why }.
browser-starter-ublock-webview2 = blocca pubblicità e tracker, ma il suo popup (con le impostazioni di un sito) non si apre: WebView2 non mostra i popup delle estensioni
browser-starter-dark-webview2 = scurisce le pagine, ma il suo popup (con le impostazioni) non si apre: WebView2 non mostra i popup delle estensioni
browser-starter-grammarly-webview2 = richiede l’accesso dal suo popup, che WebView2 non mostra
browser-starter-bitwarden-webview2 = apre la cassaforte nel suo popup, che WebView2 non mostra
browser-starter-1password-webkit = accedi al tuo account nella sua pagina di configurazione; lo sblocco con l’app 1Password potrebbe non funzionare, perché si abbina solo ai browser che conosce
browser-starter-1password-webview2 = richiede il suo popup e la comunicazione con l’app 1Password, che WebView2 non offre

## What an extension may do, listed under “It can:”, “It will be able to:” and “… wants to:”

browser-extension-no-manifest = Non contiene manifest.json: non è un’estensione decompressa.
browser-extension-bad-manifest = Il suo manifest.json non è leggibile ({ $error }).
browser-can-all-sites = Leggere e modificare tutto su ogni sito web
browser-can-sites = Leggere e modificare i tuoi dati su { $sites }
browser-can-sites-more = Leggere e modificare i tuoi dati su { $sites } e { $count ->
    [one] un altro sito
   *[other] altri { $count } siti
}
browser-can-tabs = Vedere le schede aperte e i loro indirizzi
browser-can-history = Leggere e modificare la cronologia di navigazione
browser-can-bookmarks = Leggere e modificare i preferiti
browser-can-cookies = Leggere e modificare i cookie
browser-can-read-clipboard = Leggere ciò che copi
browser-can-write-clipboard = Modificare il contenuto degli appunti
browser-can-downloads = Gestire i download
browser-can-other-apps = Comunicare con altre app installate
browser-can-navigation = Vedere le pagine che visiti
browser-can-requests = Vedere le richieste inviate dalle pagine
browser-can-block = Bloccare contenuti in qualsiasi pagina
browser-can-script = Eseguire i suoi script nelle pagine
browser-can-notify = Mostrare notifiche
browser-can-privacy = Modificare le impostazioni di privacy
browser-can-manage = Gestire le altre estensioni
browser-can-identity = Sapere con quale account hai effettuato l’accesso
browser-can-location = Conoscere la tua posizione
browser-can-start-program = Avviare { $program }, un programma su { -this-computer } esterno a Trek, e scambiare messaggi con esso ({ $path })
browser-extension-unnamed = Estensione { $id }

## Updating an extension

browser-extension-manifest-changes = modifiche al suo manifest: { $keys }
browser-extension-update-waits = La versione { $version } richiede nuove autorizzazioni: { $asks }. Per concederle, reinstalla l’estensione dallo store.
browser-extension-folder-gone = La sua cartella non esiste più.
browser-extension-unreadable = WebKit non è riuscito a leggerla.
browser-extension-translated-part = Il manifest usa un testo tradotto per «{ $part }». Sono traducibili solo i testi visibili nell’interfaccia.
browser-extension-background-outside = Il suo script in background è fuori dalla sua cartella.
browser-extension-background-unreadable = Il suo script in background non è leggibile ({ $error }).
browser-extension-background-odd = Il suo script in background non si avvia come previsto da Trek. Rimuovi l’estensione e installala di nuovo.
browser-extension-asks-other-pages = Chiede di funzionare nelle pagine di altre estensioni.
browser-extension-folder-unreadable = La sua cartella non è leggibile ({ $error }).
browser-extension-manifest-unreadable = WebKit non è riuscito a leggere il suo manifest.
browser-extension-not-cleared = Non è stato possibile eliminare i dati salvati prima della rimozione. Disattivala e riattivala per riprovare.
browser-extensions-need-macos = Le estensioni richiedono macOS 15.4 o successivo.
browser-extension-sign-in = { $name }: accesso

## Why an extension's package was refused, after “The store's package was refused: ”

browser-package-header-cut = L’intestazione del pacchetto è incompleta.
browser-package-header-damaged = L’intestazione del pacchetto è danneggiata.
browser-package-not-one = Non è il pacchetto di un’estensione.
browser-package-cut = Il pacchetto è incompleto.
browser-package-not-crx3 = Sono accettati solo pacchetti CRX3.
browser-package-proof = La prova di una chiave è incompleta.
browser-package-no-id = Il pacchetto non indica un ID.
browser-package-other = Il pacchetto è di un’altra estensione ({ $id }).
browser-package-unsigned = Il pacchetto non è firmato.
browser-package-signature = Una firma del pacchetto non è valida.
browser-package-own-key = Il pacchetto non è firmato con la chiave dell’estensione.
browser-package-store-key = Il pacchetto non è firmato dal Chrome Web Store.
browser-package-archive = L’archivio del pacchetto è danneggiato.

## The Extensions page, and installing an extension

browser-download-cut = Il download è incompleto.
browser-download-not-package = Il file scaricato non è il pacchetto di un’estensione.
browser-download-version = Formato dei pacchetti di estensioni non supportato (versione { $version }).
browser-download-damaged = Il pacchetto dell’estensione è danneggiato.
browser-download-no-manifest = Il pacchetto non contiene manifest.json.
browser-store-not-sent = Lo store non ha inviato l’estensione ({ $error }).
browser-store-not-downloaded = Impossibile scaricare l’estensione: { $error }.
browser-store-too-large = è troppo grande
browser-store-refused = Il pacchetto dello store è stato rifiutato: { $error }
browser-extensions-old-webview2 = Questa versione di WebView2 non può eseguire estensioni: aggiorna Microsoft Edge WebView2 Runtime.
browser-extensions-not-listed = WebView2 non ha restituito nessun elenco.
browser-extension-not-added = WebView2 non ha aggiunto nulla.
browser-extension-gone = L’estensione non esiste più.
browser-extension-from-store = { $name } proviene da uno store di estensioni. Per installarla da qui, prima rimuovila.
browser-extensions-no-view = Apri prima una pagina nel browser.
browser-extensions-none-here = Questo browser non supporta le estensioni.
browser-extensions-summary = Puoi cercare, installare e gestire le estensioni del Chrome Web Store in «{ settings-extensions }», anche dal menu ⋯ del browser.
browser-extensions-count = { $count ->
    [one] { $count } installata
   *[other] { $count } installate
}, { $on ->
    [one] { $on } attiva
   *[other] { $on } attive
}.
browser-extensions-hidden = { $count ->
    [one] Un’altra estensione
   *[other] Altre { $count } estensioni
}
browser-extension-wants = { $name } vuole:
browser-extension-deny = Non consentire
browser-extensions-search = Cerca oppure incolla un link del Chrome Web Store o l’ID di un’estensione
browser-extensions-silent = Il browser non ha risposto.
browser-extensions-loading = Caricamento in corso…
browser-extensions-block-ads = Blocca la pubblicità su tutti i siti
browser-extensions-block-ads-note = uBlock Origin Lite blocca pubblicità e tracker, anche su YouTube, nella modalità consigliata su tutti i siti. Proviene dal Chrome Web Store. Prima dell’installazione vedrai cosa può fare.
browser-extensions-block-ads-button = Blocca pubblicità
browser-extensions-ads-off = La pubblicità non è bloccata
browser-extensions-ads-off-note = L’estensione che blocca la pubblicità è installata ma disattivata.
browser-extensions-ads-turn-on = Attivala
browser-extensions-unpacking = Decompressione in corso…
browser-extension-works = Funziona
browser-extension-partly = Funziona in parte
browser-extension-fails = Non funziona qui
browser-extension-problem = Non funziona: { $problem }
browser-extension-can = Può:
browser-extension-problems = Errori durante l’esecuzione:
browser-extension-installed = Installata
browser-extension-install-ask = Installare { $name }?
browser-extension-asks-nothing = Non chiede autorizzazioni.
browser-extension-will = Potrà:
browser-extension-apart = Non può leggere le altre estensioni, così non vede il gestore di password e simili. Sui siti funziona comunque, ma alcune funzioni potrebbero averne bisogno.
browser-extension-let-read = Consenti di leggere altre estensioni
browser-extension-reads-others = Può leggere le altre estensioni, perché lo hai consentito. Revoca l’autorizzazione se preferisci che non veda il gestore di password e simili.
browser-extension-stop-reading = Non consentire più di leggere altre estensioni
browser-extension-let-read-ask = Consenti di leggere le altre estensioni
browser-extension-let-read-note = Potrebbe leggere ciò che fai nelle pagine delle altre estensioni, compreso il gestore di password. Se non ti fidi, lascia l’opzione disattivata: sui siti funziona comunque.
browser-extension-ads-note = { -os.kind ->
    [windows] Questo accesso le permette di nascondere la pubblicità dentro le pagine, oltre a impedirne il caricamento. La blocca nella modalità consigliata (Optimal) su tutti i siti, dalla prossima pagina che apri.
   *[other] Questo accesso le permette di nascondere la pubblicità dentro le pagine, oltre a impedirne il caricamento. La blocca nella modalità consigliata (Optimal) su tutti i siti, dalla prossima pagina che apri. Il suo pulsante accanto all’indirizzo cambia la modalità per un sito.
}
browser-extensions-about = { -os.kind ->
    [windows] Estensioni Chromium dal Chrome Web Store o da Componenti aggiuntivi di Edge, da un file .zip o .crx o da una cartella decompressa. Funzionano in ogni pagina, ma WebView2 non ne mostra i pulsanti sulla barra né i popup.
   *[other] Estensioni di Chrome dal Chrome Web Store, da un file .zip o .crx o da una cartella decompressa, eseguite da WebKit: script nelle pagine, regole di blocco, pulsanti sulla barra e popup. Alcune richiedono API di Chrome che WebKit non ha: l’elenco qui sotto dice quali.
}
browser-extensions-folder = Cartella…
browser-extensions-file = File…
browser-extensions-installed = Installate
browser-extensions-empty = Ancora nessuna estensione.
browser-extensions-from-store = Dal Chrome Web Store
browser-extensions-search-store = Cerca «{ $query }» nel Chrome Web Store, poi incolla qui il link dell’estensione
