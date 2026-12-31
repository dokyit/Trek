connections-cancel = Annulla
connections-saving = Salvataggio in corso…
connections-save = Salva
passwords-no-user-name = nessun nome utente
passwords-error-no-key = Impossibile aprire le password salvate in Trek: la loro chiave non è più nel portachiavi del sistema.
passwords-error-key-locked = { -os.kind ->
    [linux] Il portachiavi del computer è bloccato e conserva la chiave delle password salvate in Trek. Sbloccalo per usarle.
   *[other] Il portachiavi del sistema conserva la chiave delle password salvate in Trek per un’altra copia di Trek. Consenti l’accesso per usarle qui.
}
passwords-error-changed = Impossibile aprire le password salvate in Trek: il file è stato modificato o è incompleto.
passwords-error-not-saved = Impossibile salvare le password in Trek: { $error }
passwords-error-keychain = il portachiavi del sistema non ha accettato la chiave ({ $error })
passwords-error-not-sealed = impossibile cifrare l’elenco
passwords-error-not-a-page = non è una pagina web
passwords-error-not-an-address = non è un indirizzo web
passwords-cannot-ask = Trek non può chiederlo qui.
passwords-not-confirmed = Trek non può confermare la tua identità: { $why }
passwords-off-here = Non disponibile qui: { $why }
passwords-no-keyring = nessun portachiavi è attivo (GNOME Keyring o KWallet), quindi Trek non ha un posto sicuro per le password.
passwords-no-polkit = manca polkit, che serve a Trek per chiederti la password. Quasi tutti i desktop lo includono.
passwords-never-asks = il computer autorizza automaticamente la richiesta. Trek non può verificare la tua identità.
passwords-no-agent = nessun agente polkit è disponibile per chiederti la password. Di solito si avvia automaticamente con l’ambiente desktop.
passwords-may-not-ask = questo computer non permette a Trek di chiederti la password.
passwords-polkit-silent = polkit non risponde.
passwords-keyring-note = Il portachiavi del computer protegge password e chiavi finché è bloccato. Quando è sbloccato, gli altri programmi che usi possono leggerne il contenuto.
passwords-copied = { -os.kind ->
    [linux] Password copiata. Tra un minuto viene tolta dagli appunti, ma un gestore degli appunti può conservarla nella cronologia.
   *[other] Password copiata. Tra un minuto viene tolta dagli appunti.
}
passwords-none-saved = Nessuna password salvata. Trek lo propone quando accedi a un sito.
passwords-none-saved-off = Nessuna password salvata. Trek non proporrà di salvarne.
passwords-saved-off = { $count ->
    [one] 1 salvata. Finché è disattivato, Trek non la inserisce.
   *[other] { $count } salvate. Finché è disattivato, Trek non le inserisce.
}
passwords-saved = { -os.kind ->
    [linux] Salvate: { $count }. Trek le inserisce solo nel sito a cui appartengono, dopo la password del computer. Restano su { -this-computer }.
   *[other] Salvate: { $count }. Trek le inserisce solo nel sito a cui appartengono, dopo Touch ID o la tua password. Restano su { -this-computer }.
}
passwords-saved-admin = Salvate: { $count }. Trek le inserisce solo nel sito a cui appartengono, dopo la password di un amministratore. Restano su { -this-computer }.
managers-key-place-keyring = Conservata nel portachiavi del computer
connections-installing = Installazione in corso…
connections-install = Installa
managers-or = { $first } o { $last }

## Shared by these pages: installing

connections-downloading = Download in corso…
connections-try-again = Riprova
asc-choose = Scegli
rules-allow = Consenti
plugins-reload = Ricarica

## Passwords & Keys: the passkey list on disk

passkeys-unreadable = Impossibile leggere l’elenco delle passkey di Trek: { $error }
passkeys-unsaved = Impossibile salvare l’elenco delle passkey di Trek: { $error }

connections-starting = Avvio in corso…
connections-show = Mostra
connections-delete = Elimina

## Shared by these pages: where a connection stands

connections-checking = Controllo in corso…
asc-building = Compilazione in corso…
plugins-delete-more = Elimina…
connections-copy = Copia
connections-edit = Modifica

connections-add = Aggiungi

## Connections: Paper, why it can't be used

paper-no-file = Paper non ha nessun file aperto.
paper-not-installed = Paper non è installato
## Phone & Machines: letting a phone in

mobile-connect = Consenti al telefono di connettersi

## Phone & Machines: pairing a phone

mobile-pair = Abbina un telefono
mobile-pair-show = Mostra codice di abbinamento
mobile-pair-iphone = Trek per iPhone
mobile-pair-browser = Browser del telefono
mobile-pair-web-scan = Scansiona il codice con la fotocamera del telefono
mobile-pair-scan = Scansiona il codice con Trek sul tuo iPhone
mobile-machine-add = Aggiungi un computer…
connections-hide = Nascondi
connections-not-installed = Non installato
connections-connected = Connesso
connections-set-up = Configura
managers-allow-access = Consenti l’accesso
asc-step-key = Chiave API

## Shared by these pages: signing in

connections-sign-in-more = Accedi…
plugins-remove-more = Rimuovi…
plugins-author = di { $author }
market-ask-optional = Facoltativo
rules-deny = Nega

## Shared by these pages

connections-copied = Copiato
connections-check-again = Controlla di nuovo
connections-copy-link = Copia link
## Notifications: alerts on your phone

mobile-alerts = Notifiche sul telefono
mobile-alerts-on = Inviami una notifica sul telefono quando un thread richiede il mio intervento
mobile-alerts-on-note = Ti avvisa anche quando un thread termina o non riesce, negli stessi casi in cui ti avviserebbe { -this-computer }. Tocca una notifica per aprire il thread sul telefono.
mobile-alerts-on-note-unreachable = Ti avvisa anche quando un thread termina o non riesce, negli stessi casi in cui ti avviserebbe { -this-computer }. Tocca una notifica per aprire il thread sul telefono. Il browser del telefono le riceve solo se «{ mobile-connect }» è attivo in { settings-page-mobile }.
mobile-alerts-when = Quando inviarle
mobile-alerts-when-note = Sei assente se non usi tastiera e mouse su { -this-computer } per due minuti o se lo schermo è bloccato.
mobile-alerts-away = Quando sono assente
mobile-alerts-always = Sempre
mobile-alerts-names = Indica il thread e il suo progetto
mobile-alerts-names-note = Se disattivi l’opzione, la notifica dice solo che un thread richiede il tuo intervento, è terminato o non è riuscito. Se la attivi, indica anche thread e progetto, come le notifiche di { -this-computer }.
mobile-icloud = Tramite iCloud
mobile-icloud-no-account = Accedi a iCloud su { -this-computer } per inviare le notifiche a Trek sul tuo iPhone.
mobile-icloud-no-phone = Apri Trek sul tuo iPhone con lo stesso account Apple di { -this-computer } e consenti le notifiche.
mobile-icloud-ready = Trek invia le notifiche al tuo iPhone tramite iCloud.
mobile-icloud-proving = Trek invia le notifiche al tuo iPhone tramite iCloud. Usa anche ntfy finché iCloud non ne consegna { $count } consecutive.
mobile-icloud-note = Passano dal tuo iCloud, gestito da Apple, senza server di Trek. I nomi di thread e progetti, se attivi, sono crittografati end-to-end.
mobile-browser = Sul telefono
mobile-browser-off = Nessun telefono le riceve se «{ mobile-connect }» è disattivato. Attivalo in { settings-page-mobile }, poi abbina lì il browser di un telefono.
mobile-browser-none = Nessun telefono le riceve ancora. In { settings-page-mobile }, abbina il telecomando web di Trek a un telefono Android con { mobile-pair-show } › { mobile-pair-browser }. Aggiungilo alla schermata Home del telefono e, nelle sue impostazioni, tocca «Turn on notifications».
mobile-browser-phones = Destinatari: { $phones }.
mobile-browser-note = Questo computer le invia tramite il servizio push del telefono, crittografate per il telefono. Non servono altri account o app.
mobile-alerts-test = Invia una prova
mobile-ntfy = Anche tramite l’app ntfy
mobile-ntfy-note = Facoltativo, per chi usa ntfy. Trek invia le stesse notifiche a un topic privato. Il server ntfy può leggerne il contenuto.
mobile-ntfy-subscribe = Iscriviti in ntfy
mobile-ntfy-subscribe-how = Nell’app ntfy, tocca + e iscriviti a questo topic:
mobile-ntfy-secret = Non condividere il topic: chiunque lo conosca può leggere i messaggi inviati.
mobile-ntfy-copy = Copia topic
mobile-ntfy-new = Nuovo topic
mobile-ntfy-server = Tramite { $server }
mobile-connect-note = Trek accetta connessioni dai telefoni abbinati sulla rete locale o sulla tailnet, tramite Trek per iPhone o il browser su Android. Disattiva l’opzione per bloccare le connessioni.
mobile-web = Consenti la connessione dal browser del telefono
mobile-web-note = Un telefono Android si abbina con la fotocamera e usa il telecomando web di Trek nel browser (iPhone e iPad vengono indirizzati a Trek per iPhone). Si connette direttamente a { -this-computer }, via UDP sulla stessa porta. Se disattivi l’opzione, può connettersi solo Trek per iPhone.
mobile-stay-reachable = Resta raggiungibile con l’alimentatore collegato
mobile-stay-note = { -os.kind ->
    [mac] Questo Mac
    [windows] Questo PC
   *[other] Questo computer
} non va in sospensione da solo finché è collegato all’alimentazione. Lo schermo può comunque spegnersi e puoi sempre sospenderlo tu o chiudere il coperchio.
mobile-stay-refused = { -os.kind ->
    [mac] Questo Mac
    [windows] Questo PC
   *[other] Questo computer
} non permette a Trek di tenerlo attivo. Trek riprova ogni pochi minuti.
mobile-session-approvals = Consenti approvazioni per l’intera sessione
mobile-session-approvals-note = Se disattivi l’opzione, dal telefono puoi consentire o negare le richieste di un agente una alla volta. Se la attivi, puoi anche consentire quel tipo di richiesta per il resto della sessione. Puoi modificarla solo su { -this-computer }, perché da qui Trek non può verificare chi ha in mano il telefono.
mobile-phone-rules = Consenti di scrivere regole di autorizzazione
mobile-phone-rules-note = Se disattivi l’opzione, dal telefono puoi leggere e provare le regole di Impostazioni › { settings-page-permissions }. Se la attivi, puoi anche aggiungerle, rimuoverle e consentire una richiesta con una regola dalla sua scheda. Una regola vale finché non la rimuovi. Puoi modificare l’opzione solo su { -this-computer }.
mobile-failed = Avvio non riuscito: { $why }. Trek riprova ogni { $seconds } secondi.
mobile-app-note = Su iPhone e iPad usi Trek dall’App Store. Su un telefono Android lo usi nel browser. Attiva questa opzione, poi abbina il telefono.
mobile-app-store = Trek sull’App Store
mobile-reach = Raggiungi { -this-computer } tramite
mobile-reach-both = I telefoni si connettono a { $advertise } su questo Wi-Fi e a { $tailnet } tramite Tailscale da qualsiasi luogo. Un telefono abbinato qui conserva entrambi gli indirizzi e usa quello che risponde.
mobile-reach-wifi = I telefoni si connettono a { $advertise }. Il Wi-Fi funziona sulla stessa rete. Tailscale ({ $ts }) funziona ovunque il telefono sia nella tua tailnet.
mobile-reach-tailscale = I telefoni si connettono a { $advertise } ovunque siano nella tua tailnet. Trek non accetta connessioni dal Wi-Fi.
mobile-address = Indirizzo
mobile-address-note = I telefoni su questa rete Wi-Fi si connettono a questo indirizzo. Con Tailscale su { -this-computer } e sul telefono, puoi scegliere qui l’indirizzo della tailnet per connetterti da qualsiasi luogo.
mobile-tailnet-no-phone = Nella tua tailnet{ $account ->
    [none] { "" }
   *[other] { " " }({ $account })
} non c’è ancora nessun iPhone, quindi i telefoni raggiungono { -this-computer } solo su questo Wi-Fi. Installa Tailscale sull’iPhone, accedi con lo stesso account e ripeti l’abbinamento qui (o basta riconnettersi: un telefono abbinato impara l’indirizzo della tailnet).
mobile-tailnet-phone-off = Il tuo iPhone è nella tua tailnet{ $account ->
    [none] { "" }
   *[other] { " " }({ $account })
}, ma ora Tailscale non è attivo. Attivalo nell’app Tailscale per raggiungere { -this-computer } lontano da questo Wi-Fi.
mobile-firewall = Windows Firewall
mobile-firewall-and = { $first } e { $second }
# $kind is Windows' kind of network: domain, private or public.
mobile-firewall-networks = { $count ->
    [0] { $kind ->
        [domain] una rete di dominio di questo PC
        [private] una rete privata di questo PC
       *[other] una rete pubblica di questo PC
    }
    [one] { $kind ->
        [domain] { $names } (rete di dominio)
        [private] { $names } (rete privata)
       *[other] { $names } (rete pubblica)
    }
   *[other] { $kind ->
        [domain] { $names } (reti di dominio)
        [private] { $names } (reti private)
       *[other] { $names } (reti pubbliche)
    }
}
mobile-firewall-not-asked = Windows Firewall blocca i telefoni su { $networks } finché non scegli Consenti nella sua richiesta.
mobile-firewall-blocked = Windows Firewall blocca i telefoni su { $networks }, quindi da lì non raggiungono questo PC. Nelle impostazioni del firewall consenti Trek sulle { $kind ->
    [domain] reti di dominio.
    [private] reti private.
   *[other] reti pubbliche.
}
mobile-firewall-blocked-public = { $count ->
    [0] Windows Firewall blocca i telefoni su { $networks }, quindi da lì non raggiungono questo PC. Nelle impostazioni del firewall consenti Trek sulle reti pubbliche, oppure rendila privata nelle impostazioni di rete di Windows.
   *[other] Windows Firewall blocca i telefoni su { $networks }, quindi da lì non raggiungono questo PC. Nelle impostazioni del firewall consenti Trek sulle reti pubbliche, oppure rendi { $name } una rete privata nelle impostazioni di rete di Windows.
}
mobile-firewall-open = Apri impostazioni del firewall
mobile-pair-note = Le connessioni sono crittografate e ogni telefono verifica di comunicare con { -this-computer } (il certificato è nel codice di abbinamento). Dal telefono puoi rispondere e intervenire nei thread, ma non cambiare l’autonomia degli agenti né eseguire i comandi di Trek. Nessuna risposta viene data al posto tuo.
mobile-pair-too-long = Il link di abbinamento è troppo lungo per un codice QR.
mobile-pair-web-note = Apre il telecomando web di Trek nel browser di un telefono Android, che si abbina a { -this-computer } e si connette direttamente. Quando il browser chiede di cercare dispositivi sulla rete, consentilo. Poi aggiungi la pagina alla schermata Home per aprirla come un’app.
mobile-pair-address = Indirizzo { $advertise } · valido una volta, per circa { $left } min
mobile-pair-web-link = Non hai la fotocamera?
mobile-pair-web-link-note = Apri questo link sul telefono (contiene il codice, quindi invialo solo a te):
mobile-pair-new-code = Nuovo codice
mobile-pair-type = Non hai la fotocamera? Scegli «Enter address and code» sul telefono e inserisci questi dati:
mobile-pair-code = Codice
mobile-pair-fingerprint = { -os.kind ->
    [mac] Impronta digitale di questo Mac
    [windows] Impronta digitale di questo PC
   *[other] Impronta digitale di questo computer
}
mobile-pair-machine = Abbina un altro computer
mobile-pair-machine-note = In Trek sull’altro computer, scegli «{ mobile-machine-add }» e incolla questo link:
## Phone & Machines: the paired phones

mobile-paired = Telefoni abbinati
mobile-paired-none = Ancora nessuno. Un telefono abbinato mostra i tuoi thread e ti permette di rispondere alle loro richieste, da Trek per iPhone o dal browser, mentre gli agenti continuano a lavorare su { -this-computer }. Scegli «{ mobile-pair-show }» qui sopra e scansiona il codice con il telefono.
mobile-paired-none-off = Ancora nessuno. Un telefono abbinato mostra i tuoi thread e ti permette di rispondere alle loro richieste, da Trek per iPhone o dal browser, mentre gli agenti continuano a lavorare su { -this-computer }. Per abbinarne uno, attiva «{ mobile-connect }» qui sopra, poi scegli «{ mobile-pair-show }».
mobile-unpair = Annulla abbinamento
# Under a device listed as a phone that says it's a computer. $seen: "Connected now".
mobile-pair-again = { $seen }. Dice di essere un computer, ma è stato abbinato con una versione molto vecchia di Trek, quindi viene trattato come un telefono. Se è tuo, abbinalo di nuovo: scegli «{ mobile-pair-show }» qui, poi «{ mobile-pair-iphone }» se è proposto, e copia il link sotto «{ mobile-pair-machine }». Su quel computer, scegli «{ mobile-machine-add }» in Impostazioni › { settings-page-mobile } e incollalo.
mobile-unpair-offline = «{ mobile-connect }» è disattivato, quindi un telefono o un computer di cui annulli l’abbinamento non riceve subito l’avviso. Trek lo rifiuterà al prossimo tentativo di connessione.
mobile-paired-machines = Computer abbinati a { -this-computer }
mobile-agent-threads = Consenti agli agenti di avviare thread qui
mobile-agent-threads-note = Gli agenti su questi computer possono avviare thread su { -this-computer } e inviare loro messaggi. Ogni thread ha al massimo le autorizzazioni dell’agente che lo richiede. Le regole Chiedi e Nega di quel computer valgono anche qui.
## Phone & Machines: updating Trek on the phone

mobile-update-on = Trek { $version } su { $name }
mobile-update-on-iphone = Trek { $version } sul tuo iPhone
mobile-update-iphone = Trek sul tuo iPhone
mobile-update-from-store = Gli aggiornamenti arrivano dall’App Store.
mobile-update-building = Compilazione di Trek{ $version ->
    [none] { "" }
   *[other] { " " }{ $version }
} in corso…
mobile-update-installing = Installazione di Trek{ $version ->
    [none] { "" }
   *[other] { " " }{ $version }
} sull’iPhone in corso…
mobile-update-installed = Trek{ $version ->
    [none] { "" }
   *[other] { " " }{ $version }
} installato.
mobile-update-auto = Trek lo aggiorna ogni mezz’ora quando è raggiungibile, con lo script per il telefono (ios/scripts/install-phone-update.sh).
mobile-update-now = Aggiorna subito il telefono
## Phone & Machines: the machines this one reaches

mobile-machines = Computer
mobile-machine-connected = Connesso adesso · { $route }
mobile-machines-none = Abbina un altro computer per avviarvi thread da Trek. I thread vengono eseguiti sul computer remoto e compaiono sotto il suo nome nella sidebar, con aggiornamenti in tempo reale come su { -this-computer }.
mobile-machine-forget = Dimentica
mobile-machines-note = I computer si abbinano come i telefoni. Puoi annullare l’abbinamento dall’elenco dei dispositivi sull’altro computer.
## Shared by these pages: a list's buttons

connections-reading = Lettura in corso…
## Passwords & Keys: website passwords

passwords-title = Password dei siti web
passwords-note = Il browser di Trek le usa per farti accedere.
passwords-save = Salva e inserisci le password
passwords-unreadable = Trek non è riuscito a leggerle.
passwords-search = Cerca password
passwords-export = Esporta…
passwords-address = Indirizzo
passwords-user-name = Nome utente
passwords-password = Password
passwords-field-note = Nota
passwords-more = { $count ->
    [one] Un’altra password. Usa la ricerca per trovarla.
   *[other] Altre { $count } password. Usa la ricerca per trovarle.
}
passwords-no-match = Nessuna password salvata corrisponde.
passwords-empty = Una password salvata non può essere vuota.
passwords-not-deleted = Eliminazione non riuscita: { $error }
passwords-exported = Password esportate in { $path }. È testo semplice: chi può aprire il file può leggere tutte le password. Importalo dove ti serve, poi eliminalo.
passwords-export-failed = Esportazione non riuscita: { $error }
passwords-delete-title = Eliminare la password di { $account } su { $site }?
passwords-delete-title-no-user-name = Eliminare la password senza nome utente su { $site }?
passwords-delete-note = Trek non la proporrà più su quel sito. L’account resta invariato.
passwords-reason-show = mostrare la password di { $account } su { $site }
passwords-reason-copy = copiare la password di { $account } su { $site }
passwords-reason-edit = modificare la password di { $account } su { $site }
passwords-reason-export = esportare { $count } password salvate come testo semplice
connections-install-failed = Installazione non riuscita
connections-details = Dettagli
connections-stopped = Trek si è fermato prima di finire.
connections-connect = Connetti
## Passwords & Keys: the password managers

managers-title = Il tuo gestore di password
managers-note = Gli agenti richiedono le credenziali per nome. Se acconsenti, Trek le inserisce per loro.
managers-more = Altri gestori di password
managers-line-bitwarden-secrets = Per team e server. Non è la cassaforte delle tue password.
managers-choose = Scegli…
managers-connect-title = Connetti { $name }
managers-docs = Documentazione della CLI
managers-get-cli = Ottieni la CLI
managers-unlock-more = Sblocca…
managers-from-releases = Dalle release di { $brand } su GitHub
managers-with = Con { $installer }
managers-install-size = Installa · { $size } MB
managers-install-with = Installa con { $installer }
managers-tip-download = Trek scarica la versione { $version } dalle release di { $brand } su GitHub
managers-tip-install = Trek la installa con { $installer } ({ $command })
## Passwords & Keys: what agents do with each manager

managers-about-trek = Gli agenti la usano come keychain://NAME, con il tuo consenso ogni volta.
managers-about-1password = Gli agenti usano i tuoi accessi e le tue chiavi come op://vault/item/field. 1Password ti chiede di sbloccarlo.
managers-about-bitwarden = Gli agenti usano la tua cassaforte come bw://item/field finché è sbloccata.
managers-about-bitwarden-secrets = Gli agenti usano i segreti del tuo account macchina come bws://<secret id>.
managers-about-doppler = Gli agenti usano le configurazioni che scegli come doppler://project/config/NAME.
managers-about-infisical = Gli agenti usano i segreti della tua machine identity come infisical://project/environment/NAME.
managers-about-vault = Trek inserisce nelle pagine le credenziali salvate su richiesta degli agenti.
## Passwords & Keys: where each manager stands

managers-1password-cli = Trek usa la CLI di 1Password (op)
managers-1password-locked = Il token dell’account di servizio è stato salvato da un’altra build di Trek
managers-1password-refused = Account di servizio rifiutato
managers-1password-account = Account di servizio su { $url }
managers-1password-integration = Attiva l’integrazione con la CLI
managers-1password-integration-how = Nell’app 1Password: Settings › Developer › Integrate with 1Password CLI
managers-bitwarden-cli = Trek usa la CLI di Bitwarden (bw)
managers-log-in = Accedi
managers-bitwarden-log-in-how = Accedi alla CLI di Bitwarden su questo computer
managers-locked = Bloccato
managers-bitwarden-locked = { $email } · sbloccalo per gli agenti fino alla chiusura di Trek
managers-bitwarden-unlocked = { $email } · sbloccato fino alla chiusura di Trek
managers-unlocked = Sbloccato
managers-bitwarden-until = { $email } · fino alla chiusura di Trek
managers-bitwarden-unreadable = Impossibile leggere Bitwarden
managers-bws-cli = Trek usa la CLI di Bitwarden Secrets Manager (bws)
managers-bws-needs-token = Serve un token di accesso
managers-bws-needs-token-how = Il token di accesso di un account macchina, da Bitwarden Secrets Manager
managers-bws-locked = Il token di accesso è stato salvato da un’altra build di Trek
managers-token-refused = Token rifiutato
managers-projects = { $count ->
    [one] 1 progetto
   *[other] { $count } progetti
}
managers-doppler-cli = Trek usa la CLI di Doppler (doppler)
managers-doppler-needs-token = Serve un token di servizio
managers-doppler-needs-token-how = Uno per ogni configurazione che gli agenti possono usare
managers-doppler-locked = I token di servizio sono stati salvati da un’altra build di Trek
managers-infisical-cli = Trek usa la CLI di Infisical (infisical)
managers-infisical-needs-identity = Serve una machine identity
managers-infisical-needs-identity-how = Il suo client ID e il suo client secret, da Infisical
managers-infisical-locked = La machine identity è stata salvata da un’altra build di Trek
managers-infisical-refused = Identità rifiutata
## Passwords & Keys: a manager's steps

managers-step-1password = Installa la CLI di 1Password
managers-step-bitwarden = Installa la CLI di Bitwarden
managers-step-doppler = Installa la CLI di Doppler
managers-step-infisical = Installa la CLI di Infisical
managers-step-bws = Installa la CLI di Bitwarden Secrets Manager
managers-on-this-computer = È su questo computer.
managers-installing-from = Installazione di { $program } dalle release di { $brand } su GitHub in corso…
managers-installing-with = Installazione di { $program } con { $installer } in corso…
managers-installing = Installazione di { $program } con il suo gestore di pacchetti in corso…
managers-install-failed = Installazione non riuscita: { $why }
managers-runs-download = È Trek a eseguire { $program }, mai gli agenti. Per installarlo, Trek scarica la versione { $version } dalle release di { $brand } su GitHub.
managers-runs-install = È Trek a eseguire { $program }, mai gli agenti. Per installarlo, Trek usa { $installer } ({ $command }).
managers-runs = È Trek a eseguire { $program }, mai gli agenti. Installalo, poi controlla di nuovo.
managers-how-to-install = Come si installa
managers-give = Rendilo disponibile agli agenti
managers-give-note = Per ogni uso Trek ti chiede comunque il consenso nella scheda del thread, a meno che tu non lo consenta per un progetto.
managers-1password-kept = Un account di servizio su { $url }. Il token è { -credential-store(case: "in") }. Raggiunge solo le casseforti che gli hai assegnato.
managers-1password-refused-why = 1Password ha rifiutato l’account di servizio: { $why }
managers-1password-app = Tramite l’app 1Password: { $accounts }. Ti chiede di sbloccarla ({ -os.kind ->
    [mac] Touch ID o la tua password
    [windows] Windows Hello o la tua password
   *[other] la tua password o lo sblocco del sistema
}) la prima volta che un uso consentito la richiede.
managers-1password-connect = Nell’app 1Password, apri Settings › Developer e attiva Integrate with 1Password CLI. Oppure usa qui sotto un account di servizio, per le casseforti che condividi con gli agenti.
managers-1password-use-account = Usa account di servizio
managers-1password-remove = Rimuovi l’account di servizio
managers-bitwarden-logged-in = Accesso effettuato come { $email }.
managers-bitwarden-log-in-note = Accedi alla CLI di Bitwarden nel terminale di Trek, con la tua email e la verifica in due passaggi. Questa finestra torna appena hai effettuato l'accesso.
managers-log-in-more = Accedi…
managers-bitwarden-unlock = Sblocca fino alla chiusura di Trek
managers-bitwarden-unlocked-note = Resta sbloccato finché non chiudi Trek o lo blocchi. Trek conserva la sessione solo in memoria.
managers-bitwarden-unlock-note = La password principale va alla CLI di Bitwarden e non viene conservata. La sessione resta nella memoria di Trek finché non lo chiudi.
managers-unlock = Sblocca
managers-lock = Blocca
managers-bws-token = Token di accesso
managers-bws-kept = Conservato { -credential-store(case: "in") }, per { $server }. Raggiunge { $count ->
    [one] 1 progetto
   *[other] { $count } progetti
}.
managers-bws-kept-us = Conservato { -credential-store(case: "in") }, per il cloud USA di Bitwarden. Raggiunge { $count ->
    [one] 1 progetto
   *[other] { $count } progetti
}.
managers-bws-refused = Bitwarden lo ha rifiutato: { $why }
managers-bws-connect = Crea un account macchina in Bitwarden Secrets Manager, assegnagli i progetti che gli agenti possono usare e incolla il suo token di accesso. Trek lo conserva { -credential-store(case: "in") }.
managers-bws-save = Salva token
managers-bws-remove = Rimuovi il token
managers-doppler-refused = Rifiutato: { $why }
managers-doppler-tokens = Token di servizio
managers-doppler-connect = In Doppler, apri una configurazione che gli agenti possono usare, poi Access › Service Tokens, e crea un token con accesso in lettura. Aggiungine uno per ogni configurazione. Trek li conserva { -credential-store(case: "in") }. Il tuo token personale viene rifiutato perché raggiunge tutti i tuoi progetti.
managers-doppler-remove = Rimuovi i token salvati
managers-infisical-identity = Machine identity
managers-infisical-kept = Accesso effettuato a { $server }. Client ID e client secret sono { -credential-store(case: "in") }. Raggiunge solo i progetti che le hai assegnato.
managers-infisical-refused-why = Infisical l’ha rifiutata: { $why }
managers-infisical-connect = In Infisical, crea una machine identity con Universal Auth, assegnale i progetti che gli agenti possono leggere e incolla il suo client ID e il suo client secret. Trek li conserva { -credential-store(case: "in") }.
managers-infisical-remove = Rimuovi la machine identity
managers-field-1password = Token dell’account di servizio (ops_…)
managers-field-bitwarden = Password principale
managers-field-doppler = Token di servizio (dp.st.…)
managers-field-client-id = Client ID
managers-field-client-secret = Client secret
managers-server-us = Cloud USA
managers-server-eu = Cloud UE
managers-server-own = Il tuo server
managers-how = Un agente indica un segreto con un riferimento. Trek ti mostra il riferimento, l’intero comando e il motivo dell’agente nella scheda del thread (e sul telefono). Recupera il valore solo se lo consenti: una volta, oppure in quel progetto per un’ora, fino alla chiusura di Trek o sempre. È Trek a eseguire il comando e a togliere il valore dall’output. Ogni richiesta e risposta è in { managers-activity }.
## Passwords & Keys: the keys saved in Trek

managers-keys = Salvate in Trek
managers-keys-note = Chiavi che hai dato a Trek per i tuoi agenti, come un token GitHub. Utili se non usi un gestore di password.
managers-key-add = Aggiungi una chiave
managers-key-add-note = Conservata { -credential-store(case: "in") }, solo per Trek
managers-add-more = Aggiungi…
managers-key-missing = Non è più { -credential-store(case: "in") }. Sostituiscila, o rimuovila da qui.
managers-key-locked = L’ha salvata un’altra build di Trek. Sostituiscila per usarla qui.
managers-key-asks = Ti chiede il consenso prima di ogni uso
managers-key-projects = Consentita in { $projects ->
    [one] 1 progetto
   *[other] { $projects } progetti
}
managers-key-bots = Consentita per { $bots } bot
managers-key-projects-bots = Consentita in { $projects ->
    [one] 1 progetto
   *[other] { $projects } progetti
} e per { $bots } bot
managers-key-replace = Sostituisci
managers-key-replace-title = Sostituisci { $name }
managers-key-name = Nome
managers-key-value = Valore
managers-key-paste = Incollalo qui
managers-key-name-empty = Solo lettere, cifre e _, come GITHUB_TOKEN.
managers-key-name-good = Gli agenti la chiedono come keychain://{ $name } e tu dai il consenso ogni volta.
managers-key-name-bad = Un nome contiene solo lettere, cifre e _ e non inizia con una cifra.
managers-key-remove-title = Rimuovere { $name }?
managers-key-remove-note = Gli agenti non potranno più usarla e il suo valore verrà eliminato { -credential-store(case: "da") }.
## Passwords & Keys: the activity

managers-activity = Attività
managers-activity-who = Chi ha usato cosa
managers-activity-note = Tutte le richieste di agenti e bot e ciò che hai consentito
managers-activity-export = Esporta CSV…
managers-activity-exported = Esportata in { $path }.
managers-activity-revoke = Revoca
managers-activity-grants = Autorizzazioni concesse
managers-activity-no-grants = Nessuna. Le crei con «Consenti in questo progetto…» in una scheda, o con «Consenti per questo bot…» nel thread di un bot.
managers-activity-requests = Richieste
managers-activity-none = Ancora niente.
managers-log-broken = Il log è stato modificato fuori da Trek: una riga non segue quella precedente.
managers-log-cut = Il log è stato troncato o sostituito fuori da Trek: le ultime righe non sono quelle scritte da Trek.
managers-log-unchecked = L’ultima scrittura del log è di un’altra build di Trek, quindi non è stato possibile verificarne la fine.
managers-event-time = { $date }, { $time }
managers-event-requested = Richiesta
managers-event-allowed = Consentita
managers-event-denied = Negata
managers-event-unanswered = Senza risposta
managers-event-used = Usata
managers-event-failed = Non riuscita
managers-event-refused = Rifiutata
managers-event-granted = Autorizzata
managers-event-revoked = Revocata
managers-event-purchase-requested = Acquisto richiesto
managers-event-purchase-approved = Acquisto approvato
managers-event-provider-approved = Approvato in Link
managers-event-checkout-opened = Checkout aperto
managers-event-card-issued = Carta emessa
managers-event-filled = Compilata
managers-event-purchase-ended = Acquisto terminato
managers-event-altered = Log modificato
managers-event-other = Evento
## Connections: App Store Connect

asc-downloading = asc-mcp { $version }, verificato con il suo SHA-256
asc-building-note = Swift impiega qualche minuto a compilarlo
asc-builds = Trek compila asc-mcp { $version } dal sorgente (serve Xcode)
asc-found = Trovato AuthKey_{ $key }.p8 ({ $source })
asc-needs-key = Serve una chiave API
asc-needs-key-how = Aggiungi una chiave API di App Store Connect
asc-locked = La chiave è stata salvata da un’altra build di Trek: consenti a questa di leggerla
asc-key-kept = Chiave { $key_id } nel Portachiavi
asc-key = Chiave { $key_id }
asc-not-saved = Il Portachiavi non l’ha accettata: { $error }
asc-not-removed = Il Portachiavi non l’ha rimossa: { $error }
asc-saved = Chiave di App Store Connect salvata nel Portachiavi.
asc-title = Connetti App Store Connect
asc-make-key = Crea una chiave
asc-about = Informazioni su asc-mcp
asc-issuer-field = Issuer ID (57246542-96fe-1a63-e053-…)
asc-key-field = Key ID (10 caratteri)
asc-step-downloading = Download del sorgente in corso…
asc-step-building = Compilazione con lo Swift di Xcode in corso. Richiede qualche minuto.
asc-step-installed = zelentsov-dev/asc-mcp { $version } (MIT), compilato dal sorgente e verificato con il suo SHA-256.
asc-step-install-note = Trek scarica zelentsov-dev/asc-mcp { $version } (MIT), lo verifica con il suo SHA-256 e lo compila con Xcode. Non installa altro.
asc-step-install = Installa asc-mcp
asc-step-locked = Un’altra build di Trek ha salvato una chiave. Consenti a questa di leggerla: macOS ti chiede prima il permesso.
asc-step-kept = Chiave { $key_id }, issuer { $issuer }, salvata { -credential-store(case: "in") }. Gli agenti non la vedono mai.
asc-found-with-issuer = AuthKey_{ $key }.p8, da { $source }, con il suo issuer
asc-found-no-issuer = AuthKey_{ $key }.p8, da { $source }: inserisci l’issuer ID qui sotto
asc-use-found = Usa questa chiave
asc-step-key-note = Creane una in App Store Connect › Users and Access › Integrations (basta il ruolo App Manager), poi scegli il suo file .p8. Trek la conserva nel Portachiavi e gli agenti non la vedono mai.
asc-step-key-found = Trek ha trovato una chiave su questo Mac. Usala o scegline un’altra. Trek la copia nel Portachiavi e gli agenti non la vedono mai.
asc-choose-file = Scegli .p8…
asc-save-key = Salva chiave
asc-areas = Cosa ricevono gli agenti
asc-areas-note = Ogni sezione aggiunge tool alle sessioni. Le nuove sessioni includono i tool delle sezioni attive.
asc-asked = Trek ti chiede conferma nella scheda di approvazione del thread (e sul telefono) prima di ogni chiamata che invia in revisione, rilascia, modifica un rilascio graduale, i prezzi, le offerte o i Paesi di vendita, elimina, fa scadere una build, attiva «In famiglia», scrive ai tester, dà una build ai tester o risponde pubblicamente a una recensione. Nemmeno «{ palette-full }» la evita.
asc-area-releases = Release e revisione
asc-area-releases-note = App, versioni, build, metadati, conformità all’esportazione, invii in revisione
asc-area-testflight = TestFlight
asc-area-testflight-note = Gruppi beta, tester, revisione beta, cosa provare, feedback
asc-area-reviews = Recensioni dei clienti
asc-area-reviews-note = Valutazioni e recensioni, e le tue risposte pubbliche
asc-area-pricing = Prezzo e disponibilità
asc-area-pricing-note = Il prezzo dell’app e i Paesi in cui è venduta
asc-area-purchases = Acquisti in-app e abbonamenti
asc-area-purchases-note = Prodotti, prezzi, offerte, «In famiglia» (circa 180 tool)
asc-area-store-page = Screenshot e pagina del prodotto
asc-area-store-page-note = Screenshot, anteprime, pagine del prodotto personalizzate, test delle pagine, eventi in-app
asc-area-reports = Resoconti
asc-area-reports-note = Vendite, dati finanziari, analisi e metriche delle prestazioni
## Connections: Payments, Link

link-payments = Pagamenti
link-payments-note = Paghi sulla pagina del negozio: gli agenti non possono acquistare nulla.
link-payments-note-link = Ogni acquisto richiede il tuo consenso, con { -os.kind ->
    [mac] Touch ID
    [windows] Windows Hello
   *[other] la tua password
}. Trek non conserva mai i dati della carta.
link-note = Gli agenti pagano con il tuo wallet Link, entro i limiti che imposti.
link-waiting = In attesa della tua conferma in Link
link-not-installed-note = «{ connections-connect }» scarica link-cli di Stripe ({ $size })
link-locked = Un’altra build di Trek ha effettuato l’accesso a Link
link-signed-out = Disconnesso da Link
link-not-signed-in = Accesso non effettuato
link-connected = Connesso · { $email }
link-verify = Link richiede una verifica
link-no-card = Nessuna carta in Link
link-no-card-note = Aggiungine una nel wallet di Link. Trek non ha un modulo per le carte
link-limits-first = { $connected } · Imposta prima i limiti
link-spent-trek = Trek: { $spent } di { $limit } oggi
link-spent-link = Link: { $spent } di { $limit } oggi
link-downloading = Download di Link in corso…
link-downloading-percent = Download di Link in corso · { $percent }%
link-downloading-size = Download di Link in corso · { $size } MB
link-setting-up = Configurazione di Link in corso…
link-connect = Connetti · { $size }
link-show-phrase = Mostra frase
link-open-wallet = Apri wallet di Link
link-open = Apri Link
link-limits = Limiti…
link-set-limits = Imposta limiti…
link-docs = Documentazione di Link
link-disconnect = Disconnetti
link-title = Connetti Link
link-how = È Trek a eseguire link-cli di Stripe. Gli agenti non ricevono mai link-cli, il tuo accesso o un numero di carta. Per ogni acquisto Trek ti mostra nella scheda del thread il venditore e l’importo indicati da Link, verifica i suoi limiti e chiede il tuo OK lì e poi nell’app Link. La carta monouso va direttamente da Link al checkout nel browser di Trek. Trek non ti chiede mai i dati della carta: aggiungi le carte nel wallet di Link.
link-step-download = Scarica la CLI di Link
link-step-installed = link-cli { $version } è installato e verificato con il suo SHA-256.
link-step-download-note = link-cli { $version } di Stripe, verificato con lo SHA-256 fissato da Trek. Il download parte solo quando premi il pulsante.
link-step-download-button = Scarica · { $size }
link-step-sign-in = Accedi a Link
link-step-sign-in-note = Quando approvi la frase, l’app Link mostra il nome Trek.
link-step-phrase-asked = Richiesta della frase a Link in corso…
link-step-phrase = Apri Link, controlla che la frase corrisponda e approva Trek.
link-step-signed-in-as = Accesso effettuato come { $email }. Trek conserva l’accesso { -credential-store(case: "in") } e lo scrive su disco solo durante una chiamata a Link.
link-step-signed-in = Accesso effettuato. Trek conserva l’accesso { -credential-store(case: "in") } e lo scrive su disco solo durante una chiamata a Link.
link-step-limits = Imposta i limiti di spesa di Trek
link-step-limits-note = In { $currency }. Trek li verifica prima di interrogare Link. Senza limiti non è possibile fare acquisti e solo tu puoi aumentarli, qui.
link-each-purchase = Per acquisto
link-each-day = Al giorno
link-each-month = Ogni 30 giorni
link-purchase-hint = Un acquisto, ad esempio 50
link-day-hint = Un giorno, ad esempio 100
link-month-hint = 30 giorni, ad esempio 300
link-limits-missing = Inserisci un importo per ogni limite.
link-saved = Salvati
link-save-limits = Salva limiti
## Connections: Payments, Shop

shop-ready = Pronto
shop-ready-note = Non serve l’accesso
shop-unreachable = Impossibile raggiungere Shop
shop-note = Gli agenti trovano i prodotti e riempiono il carrello. Paghi sulla pagina del negozio.
## Permissions: the rules

rules-title = Regole
rules-note = Le regole hanno la precedenza sul livello di autonomia del thread. L’ordine di priorità è «Nega», «Chiedi», «Consenti», indipendentemente dalla posizione nell’elenco. Se nessuna regola si applica, vale il livello di autonomia. «Nega» prevale anche su «{ palette-full }».
rules-none = Ancora nessuna regola.
rules-ask = Chiedi
rules-kind-command = Comando
rules-kind-edit = Modifica di file
rules-kind-fetch = Richiesta web
rules-kind-tool = Tool
rules-add = Aggiungi regola
rules-command-hint = Un comando, ad esempio rm o git push
rules-edit-hint = Un file o una cartella, ad esempio ~/.ssh/** o *.lock
rules-fetch-hint = Un indirizzo, ad esempio example.com
rules-tool-hint = Il nome di un tool, ad esempio WebSearch o mcp__github__*
rules-problem-empty = Scrivi a cosa si applica la regola.
rules-problem-option = Inizia con il nome del programma.
rules-problem-several = Un comando alla volta. Crea una regola per ciascuno.
rules-reading = Una regola sui comandi legge la riga come farebbe una shell, quindi «rm» intercetta anche «echo y; rm x», «FOO=1 rm x», «/bin/rm x» e «sh -c 'rm x'». Una riga che Trek non riesce a leggere conta come corrispondente a una regola Nega. Una regola Consenti deve coprire ogni comando della riga, esattamente come è scritto.
## Permissions: testing a rule

rules-test = Prova una regola
rules-command-try = Un comando da provare, ad esempio rm -rf build; echo done
rules-edit-try = Un percorso da provare, ad esempio src/main.rs
rules-fetch-try = Un indirizzo da provare, ad esempio https://example.com/x
rules-tool-try = Il nome di un tool da provare, ad esempio mcp__github__create_issue
rules-test-empty = Inserisci un esempio per vedere quale regola si applica e l’esito per ogni livello di autonomia.
rules-test-no-rule = Nessuna regola applicabile. Vale il livello di autonomia del thread.
rules-decides = Regola applicata: { $rule }.
rules-decides-part = Si applica la regola { $rule } perché il comando esegue «{ $part }».
rules-decides-unreadable = Si applica la regola { $rule }. { $why } In questo caso Trek presume che il comando corrisponda alla regola.
rules-quoted = «{ $part }»
rules-read-as = Letto come { $parts }.
rules-opaque = { $why } Una regola Nega la intercetterebbe e nessuna regola Consenti può coprirla.
rules-refused = Rifiuta
rules-asks = Chiede
rules-runs = Esegue
rules-test-direct = Senza regole, Direct si comporta così. Gli altri agenti applicano i propri controlli a ogni livello.
rules-test-first = Questi risultati valgono quando Trek riceve la richiesta prima dell’esecuzione. Per Codex nella sandbox, vedi sotto.
## Permissions: where rules reach

rules-reach = Ambito delle regole
rules-reach-direct = A ogni livello, le regole coprono comandi, modifiche, richieste web e chiamate ai tool MCP. Le letture di file e le ricerche non richiedono autorizzazione e sono escluse.
rules-reach-claude = Tutte le chiamate a tool, a ogni livello compreso «{ palette-full }», tramite un hook che Trek aggiunge alle sessioni.
rules-reach-codex = Con «{ palette-full }», se hai una regola «Nega» o «Chiedi», Trek controlla tutti i comandi e le modifiche ai file. Agli altri livelli controlla in anticipo solo le richieste di uscita dalla sandbox. Dentro la sandbox Codex agisce senza chiedere. Trek segnala l’operazione a posteriori e, se si applica «Nega», interrompe il turno senza poter annullare l’operazione. Le regole sui tool non si applicano ai tool MCP di Codex.
rules-reach-acp-agents = Agenti ACP
rules-reach-acp = Le regole hanno la precedenza a ogni livello di autonomia. Trek risponde per te solo alle richieste che riceve. Un agente configurato per agire senza chiedere non invia richieste a Trek.
rules-limits = Le regole controllano l’azione richiesta dall’agente. Un programma già avviato può comunque eliminare file, come nel caso di «python x.py» o «make clean», o eseguire le stesse operazioni di un programma bloccato. Le regole sui file non intercettano le scritture tramite comando. I thread remoti seguono le regole del computer su cui vengono eseguiti.
## Plugins

plugins-installed = Installati
plugins-none = Ancora nessun plugin. Chiedine uno a un agente (sopra) o installa un esempio qui sotto e modificalo.
plugins-problems = Caricamento non riuscito
plugins-remove-title = Rimuovere «{ $id }»?
plugins-remove-note = La sua cartella e i dati conservati verranno eliminati.
plugins-surfaces = Al posto degli elementi di Trek
plugins-surface-note = L’originale di Trek o quello di un plugin al suo posto. Se il plugin si ferma, torna l’originale.
plugins-surface-own = Originale di Trek
plugins-surface-thread-list = Elenco dei thread
plugins-surface-new-thread = Schermata del nuovo thread
plugins-examples = Esempi
plugins-install-folder = Installa da cartella…
plugins-folder = I plugin sono cartelle in
plugins-folder-agent = · un agente può installarne uno da una cartella o da un URL git
plugins-waiting = { $name } chiede di essere attivato
plugins-waiting-may = Potrà quindi:
plugins-may-see-threads = Vedere titoli, stati, agenti e orari dei thread (non il contenuto)
plugins-may-see-usage = Vedere token e costi, per thread e per giorno
plugins-may-read-git = Leggere il branch e la cronologia dei commit del progetto aperto
plugins-may-read-notes = Leggere le tue note
plugins-may-open-threads = Aprire thread e avviarne di nuovi
plugins-may-send = Inviare messaggi agli agenti dei thread
plugins-may-reach = Raggiungere { $host } su internet
plugins-allow = Consenti e attiva
plugins-linked = Collegato
plugins-themes = { $count ->
    [one] un tema
   *[other] { $count } temi
}
plugins-slots = { $count ->
    [one] uno slot
   *[other] { $count } slot
}
plugins-pages = { $count ->
    [one] una pagina
   *[other] { $count } pagine
}
plugins-panels = { $count ->
    [one] un pannello
   *[other] { $count } pannelli
}
plugins-replacements = { $count ->
    [one] una sostituzione
   *[other] { $count } sostituzioni
}
plugins-commands = { $count ->
    [one] un comando
   *[other] { $count } comandi
}
plugins-effects = { $count ->
    [one] un effetto di testo
   *[other] { $count } effetti di testo
}
plugins-logic = logica
plugins-look-used = Il suo stile è in uso.
plugins-look-unused = Il suo stile non è in uso: ne hai scelto un altro.
plugins-look-off = Il suo stile è disattivato: è in uso { $look }. Attiva il plugin per ripristinarlo.
plugins-look-use = Usa
plugins-stopped = Si è fermato: { $why }
plugins-log-empty = Log ancora vuoto.
plugins-log-hide = Nascondi log
plugins-log-show = Mostra log
plugins-delete-title = Eliminare «{ $name }»?
plugins-delete-linked = Trek smette di leggerlo e dimentica i dati conservati. La sua cartella resta dov’è.
plugins-delete-note = La sua cartella e i dati conservati verranno eliminati e tutto ciò che ha aggiunto sparirà da Trek.
plugins-look-delete-note = Il suo file verrà eliminato. Se è lo stile in uso, torna quello di Trek.
plugins-look = Stile
plugins-look-in-use = Uno stile · in uso
plugins-look-not-in-use = Uno stile · non in uso
plugins-ask = Personalizza Trek: chiedi a un agente
plugins-ask-note = Descrivi ciò che vuoi in una frase: uno stile, un animaletto nella sidebar, suoni, una schermata tutta tua. L’agente scrive il plugin, Trek lo carica mentre guardi e lo vedi comparire qui sotto. Fai clic su una frase per iniziare:
# What to ask an agent for a plugin with, sent as it is: each is how an example was made, as its README says.
plugins-ask-campfire = Trasforma Trek in un falò: colori caldi come la brace, risposte in un carattere con grazie, angoli morbidi e arrotondati, una piccola tenda come simbolo del prompt e uno zaino di tela per l’escursionista.
plugins-ask-marmot = Metti in fondo alla sidebar una piccola marmotta che sonnecchia quando non c’è niente in esecuzione, sta di guardia mentre gli agenti lavorano e fischia quando uno ha bisogno di me.
plugins-ask-chime = Riproduci un campanello leggero quando un agente finisce e un colpetto delicato quando uno ha bisogno di me, e lasciami scegliere altri suoni.
plugins-made-from = Creato da «{ $sentence }»
## Connections: shared by its rows

connections-not-open = Non aperto
connections-learn-more = Scopri di più
asc-app-about = Gli agenti controllano le build, TestFlight e lo stato della revisione e preparano bozze di versioni e metadati.
## Connections: Paper

connect-paper-about = Gli agenti disegnano nel canvas di Paper: leggono ciò che è aperto, creano frame e modificano testo e stili.
connect-paper-replaced = Sostituito dal tuo server
connect-paper-replaced-note = Le sessioni usano il server «paper» che hai configurato tu
connect-paper-open-file = Apri un file in Paper per connetterlo
connect-paper-port-taken = Un altro programma usa la porta di Paper
connect-paper-foreign = { $url } risponde, ma non è Paper
connect-paper-is-open = Paper è aperto
connect-paper-not-opened = Impossibile aprire Paper: { $error }
connect-paper-get = Scarica Paper
connect-paper-open = Apri Paper
connect-paper-server = Il server MCP di Paper, dalla sua app desktop. Non serve un account o una chiave: funziona su { -this-computer }.
connect-paper-step-install = Installa Paper Desktop
connect-paper-step-installed = È su { -this-computer }.
connect-paper-step-download = Si scarica gratis da paper.design.
connect-paper-step-file = Apri un file in Paper
connect-paper-file-open = { $file } è aperto.
connect-paper-step-open = Paper è aperto.
connect-paper-step-start = Il suo server si avvia con l’app. Gli agenti lavorano nel file in primo piano.
connect-paper-step-give = Rendilo disponibile agli agenti
connect-paper-step-give-note = Il server è disponibile in tutte le nuove sessioni, con Claude Code, Codex e gli altri agenti o modelli di Trek.
connect-paper-step-try = Prova un prompt
connect-paper-try = Prova
connect-paper-try-tip = Avvia un nuovo thread con questo prompt, pronto da inviare
connect-paper-can-do = Cosa possono fare gli agenti: { $count } tool
connect-paper-reads = Lettura
connect-paper-changes = Disegno e modifica
connect-paper-by-hand = Oppure configuralo a mano
connect-paper-by-hand-note = Per un agente esterno a Trek, aggiungi un server MCP HTTP chiamato paper a questo indirizzo. In Trek non devi aggiungere nulla: basta l’interruttore qui sopra.
## Connections: Figma

connect-figma-about = Gli agenti leggono i tuoi design: frame, variabili e componenti.
connect-figma-in = In { $one }
connect-figma-in-both = In { $one } e { $two }
connect-figma-app-and = La sua app desktop · { $through }
connect-figma-app = La sua app desktop
connect-figma-open-file = Apri un file di design in Figma per connetterlo
connect-figma-server = Le sessioni lo ricevono come { $server }
connect-figma-running = Il server di Figma è in esecuzione
connect-figma-turn-on = In Figma, apri un file di design, premi Shift-D e attiva Enable desktop MCP server
connect-figma-desktop = App desktop di Figma
connect-figma-desktop-note = Tutti gli agenti leggono il design che hai aperto. Serve una licenza Dev o Full.
connect-figma-claude-note = Dopo la connessione, scrivi /mcp in Claude Code, scegli figma, poi Authenticate.
connect-figma-codex-note = Si aprirà nel browser la pagina di accesso a Figma.
connect-figma-set-up = Configurato in { $name }
connect-figma-not-connected = Non connesso
connect-figma-no-agent = { $name } non è installato
connect-figma-then = Poi, in Claude Code, scrivi /mcp, scegli figma e Authenticate.
connect-figma-plugin = Usa il plugin
connect-figma-plugin-tip = Il plugin di Figma per Claude Code: lo stesso server con le skill di Figma
connect-figma-from-app = Dalla sua app desktop
connect-figma-from-account = Oppure con il tuo account Figma, in ogni agente
connect-figma-seat = Con una licenza View o Collab, Figma consente 20 chiamate al mese.
## Connections: MCP servers

mcp-not-signed-in = Accesso non ancora effettuato
mcp-not-signed-in-note = Gli agenti la ricevono dopo l’accesso.
mcp-needs-sign-in = Serve l’accesso
mcp-ended = L’accesso è scaduto
mcp-ended-note = L’accesso è scaduto.
mcp-needs-token = Serve un token
mcp-needs-token-note = Crealo nel tuo account, poi aggiungilo qui.
mcp-waiting = In attesa del browser
mcp-waiting-note = Autorizza Trek lì, poi torna qui.
mcp-on-phone = Accesso in corso su iPhone o iPad
mcp-code = Inserisci il codice { $code }
mcp-code-page = Su { $page }, aperta nel browser. Poi torna qui.
mcp-as = come { $who }
mcp-tools = { $count ->
    [one] 1 tool
   *[other] { $count } tool
}
mcp-tools-none = nessun tool
mcp-tools-off = { $tools }, { $off ->
    [one] 1 disattivato
   *[other] { $off } disattivati
}
mcp-tools-some = { $on } di { $count } tool
mcp-own-servers = { $count } server in { $agent }
mcp-own-more = { $count } in { $agent }
mcp-own-plugins = { $count } plugin in Claude Code
mcp-get-token = Ottieni un token
mcp-add-token = Aggiungi token
mcp-details-of = Dettagli di { $name }
mcp-check = Verifica che funzioni
mcp-add-account = Aggiungi account
mcp-sign-out = Esci
mcp-tools-empty = Non ha tool.
mcp-tools-reading = Lettura dei tool in corso…
mcp-tools-locked = I tool compaiono quando il server dà accesso a Trek.
mcp-tools-unknown = Il server non ha risposto, quindi i suoi tool non sono noti.
mcp-tools-on = { $on } di { $count } attivi. Gli agenti ricevono solo quelli attivi.
mcp-tools-on-next = { $on } di { $count } attivi. Gli agenti ricevono solo quelli attivi, dalla loro prossima sessione.
mcp-tools-all-on = Attiva tutti
mcp-tools-all-off = Disattiva tutti
mcp-sends = Invia { $headers }.
mcp-runs-with = Viene eseguito con { $names }.
mcp-value-kept = Un valore mostrato come … resta quello salvato, a meno che tu non lo sostituisca.
## Connections: adding one

mcp-add-connection = Aggiungi una connessione
mcp-add-connection-note = { $all } app, oppure un tuo server.
mcp-browse-all = Sfoglia tutte ({ $all })
mcp-in-passwords = { $names } { $count ->
    [one] si trova
   *[other] si trovano
} in «{ settings-page-passwords }»: gli agenti ne usano il contenuto per nome.
mcp-no-app = Nessuna app con questo nome. «{ connections-add }» esegue «{ $text }» come un tuo server.
mcp-found-more = { $shown } delle { $count } corrispondenti.
## Connections: what agents have already

mcp-own = Già nei tuoi agenti
mcp-own-note = Trek non li modifica.
mcp-own-claude-plugins = Plugin di Claude Code
## Connections: the accounts of an app or a family of them

mcp-unticked-app = Non selezionata
mcp-unticked = { $count ->
    [one] La casella di { $last } è rimasta deselezionata
   *[other] Le caselle di { $some } e { $last } sono rimaste deselezionate
}
mcp-use-own-client = Usa invece il tuo client
mcp-use-trek = Accedi invece come Trek
mcp-blocked-trek = Accesso bloccato su { $name }? La tua organizzazione potrebbe consentire solo il proprio client.
mcp-blocked-own = Accesso bloccato su { $name }? Il client potrebbe consentire solo l’account con cui è stato creato.
mcp-opening = Apertura del browser in corso…
mcp-waiting-you = Completa l’accesso nel browser
mcp-code-note = Nella pagina aperta nel browser.
mcp-app-needs-sign-in = { $app } richiede l’accesso
mcp-sign-in-to-name = Accedi di nuovo per identificare l’account
mcp-accounts = { $count } account
mcp-add-account-of = Aggiungi un account { $name }
mcp-finding = Identificazione degli account in corso…
mcp-for-agents = { $name }, per gli agenti
mcp-turn-on = Attiva { $name }
mcp-is-on = { $name } è attiva
mcp-open-again = Riapri la pagina
mcp-choose-apps = Scegli le app
mcp-new-account = Nuovo account
mcp-leave-off = Lascia disattivata
mcp-tools-of = Tool di { $name }
mcp-remove-account = Rimuovi account
mcp-edit-client = Modifica client
mcp-new-as = I nuovi account accedono come
mcp-new-as-own = I nuovi account accedono con il tuo client
## Connections: one sign-in for several apps

mcp-own-client-note = Un client creato con la configurazione personale di Google ammette solo l’account Google che lo ha creato. Gli account già presenti mantengono il loro accesso.
mcp-own-client = Il tuo client
mcp-client-id = Client ID (…apps.googleusercontent.com)
mcp-client-id-of = Client ID di { $name }
mcp-client-secret-kept = Client secret (resta quello salvato)
mcp-open-cloud = Apri { $name } Cloud
mcp-use-client = Usa questo client
mcp-forget-client = Dimentica questo client
mcp-make-client = Crea un client nel tuo progetto { $name } Cloud, poi incollalo qui.
mcp-as-client = Trek accede a { $name } con un client creato da te. Bastano pochi minuti, una volta sola.
mcp-family-note = Un solo accesso per le app che selezioni. Puoi cambiarle in seguito.
mcp-sign-in-as = Accedi come
mcp-sign-in-with = Accedi con { $name }
mcp-google-step-setup = Apri la configurazione personale di Google Cloud e scegli un progetto o creane uno. Un client creato lì ammette solo l’account Google che lo ha creato.
mcp-google-step-name = Dai un nome al client e lascia selezionato «Use this client for an AI-powered agent». Accetta le condizioni e continua: Google attiva le API di Workspace e i loro server MCP e crea un client Desktop app.
mcp-google-step-copy = Copia l’ID e il secret del client nei campi qui sotto.
mcp-google-otherwise = Per l’account di un’organizzazione Workspace: crea un client Desktop app su console.cloud.google.com/auth/clients/create, seleziona «Use this client for an AI-powered agent» e attiva le due API di ogni server (gmailmcp.googleapis.com e gmail.googleapis.com, e così via per Drive, Docs, Sheets, Slides e Calendar).
mcp-cloud-step-client = Nel progetto Google Cloud in cui lavori, crea un client OAuth di tipo Desktop app (va bene quello creato per Google Workspace, se è in quel progetto).
mcp-cloud-step-api = Attiva l’API del prodotto in quel progetto: così si attiva anche il suo server MCP. Esegui gcloud services enable bigquery.googleapis.com --project=PROJECT_ID (oppure run, logging, container, sqladmin, firestore).
mcp-cloud-otherwise = Il tuo account Google deve avere il ruolo MCP Tool User (roles/mcp.toolUser) nel progetto, oltre a un ruolo per il prodotto stesso (BigQuery User, Cloud Run Viewer e così via).
mcp-search-step-client = In un tuo progetto Google Cloud, crea un client OAuth di tipo Desktop app (va bene quello creato per Google Workspace o Google Cloud).
mcp-search-step-api = Attiva l’API di Search Console in quel progetto: console.cloud.google.com/apis/library/searchconsole.googleapis.com.
mcp-search-step-copy = Copia l’ID e il secret del client nei campi qui sotto, poi accedi con l’account Google che ha il tuo sito in Search Console. Nella pagina di Google, seleziona la voce che consente di vedere i dati di Search Console: all’inizio non è selezionata.
mcp-search-otherwise = Finché la schermata di consenso del progetto è in fase di test, aggiungi il tuo account come utente di test; Google fa scadere l’accesso dopo 7 giorni. Una volta pubblicata, l’accesso resta valido. In un’organizzazione Workspace, scegli «Internal».
## Connections: the integrations sheet

market-title = Integrazioni
market-note = Server MCP che i tuoi agenti possono usare, ognuno all’indirizzo documentato da chi lo produce. Quando ne aggiungi uno, Trek effettua l’accesso, lo conserva { -credential-store(case: "in") } e lo offre a tutti gli agenti.
market-search = Cerca tra { $count } integrazioni
market-found = { $count ->
    [one] 1 integrazione
   *[other] { $count } integrazioni
}
market-in-passwords = In «{ settings-page-passwords }»
market-set-up-in-passwords = Configura in «{ settings-page-passwords }»
market-all = Tutte
market-scope-added = Aggiunte
market-categories = Categorie
market-no-match = Nessuna integrazione corrisponde a «{ $query }».
market-no-match-note = Puoi aggiungere qualsiasi altro server con il suo indirizzo, in «{ mcp-add-connection }».
market-back = Tutte le integrazioni
market-add = Aggiungi { $name }
market-added = Aggiunta
market-ask-paste = Incolla qui
market-ask-optional-of = { $label } (facoltativo)
market-client-kept = Trek accede ai server di { $name } come il tuo client { $id }. Per usarne un altro, incollalo qui sotto.
market-client-needed = { $name } richiede un tuo client prima che Trek possa accedere:
market-client-save-again = Salva e accedi di nuovo
market-client-save = Salva e accedi
market-runtime-here = { $name }, già installato.
market-runtime-missing = { $name }, che non è ancora su { -this-computer }. Installalo, poi torna qui per aggiungere l’integrazione.
market-runtime-get = Scarica { $name }
market-get-from = Ottienilo da { $name }
market-own-address = A un tuo indirizzo
market-runs-here = Funziona su { -this-computer }, avviato con { $program } ({ $runtime }).
market-how-nothing = Non serve alcun accesso.
market-how-key = Usa una chiave del tuo account { $name }. Trek la conserva { -credential-store(case: "in") } e la passa solo al server: nessun agente la riceve.
market-how-token = Usa un token del tuo account { $name }. Trek lo conserva { -credential-store(case: "in") } e lo invia a ogni richiesta: nessun agente lo riceve.
market-how-cli = Agisce per tuo conto usando le credenziali della CLI di { $name }. Esegui { $login } una volta nel terminale.
market-how-browser = Usa una pagina del browser in cui hai già effettuato l’accesso con l’account { $account }. Trek non riceve le credenziali della sessione.
market-how-sign-in = Trek apre l’accesso a { $name } nel browser, si registra lì e conserva l’accesso { -credential-store(case: "in") }. Gli agenti raggiungono il server tramite Trek, quindi nessuno di loro riceve il token.
market-how-local = È su { -this-computer } e risponde a qualsiasi programma qui: non serve alcun accesso.
market-how-open = Risponde a chiunque: non serve alcun accesso.
market-how-own-token = Crea un token nel tuo account { $name } e aggiungilo qui al server. Trek lo conserva { -credential-store(case: "in") } e lo invia come Authorization: Bearer.
market-how-own-client = { $name } ammette solo le app registrate, quindi Trek accede come un client OAuth creato da te in { $name } Cloud (una volta, per tutti i server di { $name }). Trek ne conserva il secret e l’accesso { -credential-store(case: "in") }. Gli agenti raggiungono il server tramite Trek, quindi nessuno di loro riceve il token.
market-how-code = Funziona su { -this-computer } (tramite npx, incluso in Node.js) e gestisce da solo il proprio accesso. «{ settings-sign-in }» ti dà un codice da inserire nella pagina di Microsoft, nel tuo browser, con un account Microsoft personale, aziendale o scolastico.
market-docs-page = Pagina di { $name } su { $docs_host }
market-fact-signs-in = Accesso
market-fact-command = Comando
market-fact-docs = Documentazione
market-fact-category = Categoria
market-fact-accounts = Account
market-fact-regions = Altre regioni
market-fact-good-to-know = Da sapere
market-fact-client = Il tuo client
market-fact-needs = Richiede
market-fact-before = Prima di aggiungere
market-fact-status = Stato
market-access-sign-in = Accesso nel browser
market-access-open = Accesso non necessario
market-access-token = Usa un token del tuo account
market-access-client = Accesso con un client creato da te
market-access-code = Accesso con un codice nel browser
market-access-cli = Usa l’accesso della tua riga di comando
market-access-browser = Usa l’accesso del tuo browser
market-category-code = Codice e CI
market-category-cloud = Cloud e infrastruttura
market-category-databases = Database
market-category-ai = AI e ricerca
market-category-docs = Documenti e conoscenze
market-category-browsers = Browser e test
market-category-mobile = Mobile
market-category-work = Lavoro e progetti
market-category-design = Design e contenuti
market-category-comms = Comunicazione e riunioni
market-category-sales = CRM e assistenza
market-category-business = Pagamenti e finanza
market-category-analytics = Analisi e marketing
market-category-monitoring = Monitoraggio
market-category-security = Sicurezza e identità
market-category-automation = Automazione
market-category-essentials = Essenziali
## Connections: why a server's check, call or sign-in failed

mcp-why-not-on-path = { $command } non è installato o non è nel PATH.
mcp-why-not-on-path-node = { $command } non è installato o non è nel PATH (è incluso in Node.js).
mcp-why-denied = Impossibile eseguire { $command } (permesso negato).
mcp-why-not-started = Impossibile avviare { $command }: { $error }
mcp-why-stopped-saying = Si è interrotto: { $line }
mcp-why-stopped-code = Si è interrotto prima di rispondere (codice di uscita { $code }).
mcp-why-stopped = Si è interrotto prima di rispondere.
mcp-why-silent = Nessuna risposta entro { $seconds } secondi.
mcp-why-silent-after = Nessuna risposta entro { $seconds } secondi. L’ultimo messaggio è stato: { $line }
mcp-why-unanswered = Non ha risposto a { $method }.
mcp-why-unreached-running = Server irraggiungibile. Verifica l’indirizzo e controlla che il server sia in esecuzione.
mcp-why-unreached-online = Server irraggiungibile. Verifica l’indirizzo e la connessione a internet.
mcp-why-needs-sign-in = Serve l’accesso o un token (401).
mcp-why-not-found = Non c’è nulla a quell’indirizzo (404).
mcp-why-turned-away = Accesso rifiutato (403).
mcp-why-turned-away-token = Accesso rifiutato (403). Controlla il suo token.
mcp-why-not-mcp = Quell’indirizzo non accetta richieste MCP (405).
mcp-why-status = Il server ha risposto { $status }.
mcp-why-cut-off = La sua risposta si è interrotta: { $error }
mcp-why-not-json = Risposta MCP non valida. Il server non ha restituito dati in formato JSON.
mcp-why-answered-else = Risposta inattesa dal server.
mcp-why-stream-closed = Ha chiuso il flusso senza rispondere.
mcp-why-sign-in-again = { $server } richiede di accedere di nuovo: Impostazioni › { settings-page-connections } in Trek.
mcp-why-not-renewed = Impossibile rinnovare ora l’accesso a { $server } ({ $why }). Riprova tra poco.
mcp-why-unknown-way = Trek non riconosce il formato della risposta.
mcp-why-asks-nothing = Il server richiede una risposta senza specificare la domanda.
mcp-why-asks-too-much = Il server ha inviato troppe domande in una sola richiesta.
mcp-why-asks-else = Il server richiede un’operazione che Trek non supporta ({ $method }).
mcp-why-again-forever = Il server ha richiesto troppi tentativi consecutivi.
mcp-why-wants-yes = Il server richiede la tua conferma per procedere.
mcp-why-not-address = { $url } non è un indirizzo.
mcp-why-not-https = La connessione a { $host } non usa HTTPS. Trek non effettuerà l’accesso.
mcp-why-no-hello = Al primo contatto il server ha risposto { $status }, non una richiesta di accesso.
mcp-why-nowhere = { $host } richiede l’accesso ma non fornisce i metadati OAuth. Se il server accetta un token, aggiungilo come header nelle impostazioni del server.
mcp-why-elsewhere = L’accesso di { $host } è per un altro indirizzo ({ $address }), quindi Trek non lo usa.
mcp-why-undescribed = Il servizio di autenticazione di { $host } ({ $issuer }) non fornisce i metadati necessari a Trek.
mcp-why-lacks = Nei dati di autenticazione di { $host } manca { $field }.
mcp-why-no-pkce = Il servizio di autenticazione di { $host } non supporta PKCE (S256), richiesto da Trek.
mcp-why-no-random = Il sistema non ha fornito numeri casuali: { $error }
mcp-why-no-registering = { $host } non permette alle app di registrarsi per accedere. Se accetta un token del tuo account, modifica il server e aggiungilo come header (Authorization: Bearer …).
mcp-why-not-registered = { $host } non ha registrato Trek ({ $why }).
mcp-why-no-port = Impossibile aprire una porta per ricevere la risposta del browser: { $error }
mcp-why-port-closed = La porta per la risposta del browser si è chiusa: { $error }
mcp-why-browser-late = Nessuna risposta dal browser entro cinque minuti.
mcp-why-other-answered = La risposta proviene da un server di autorizzazione diverso da quello contattato da Trek.
mcp-why-nameless = Nella risposta manca l’identificativo del server di autorizzazione.
mcp-why-no-token = Il servizio di autenticazione non ha restituito un token: { $why }.
# After "The sign-in didn't give a token:"
mcp-why-token-status = ha risposto { $status }
mcp-why-declined = L’accesso è stato rifiutato nel browser.
mcp-why-sign-in-said = Il servizio di accesso ha risposto: { $words }.
mcp-why-browser-empty = Il browser non ha restituito né un codice né un messaggio di errore.
mcp-why-no-code = Procedura terminata senza un codice di accesso.
mcp-why-unfinished-saying = Accesso non completato: { $line }
mcp-why-unfinished = Accesso non completato.
mcp-why-code-late = Il codice non è stato inserito entro quindici minuti.
## The page the browser shows after a sign-in

mcp-back-signed-in-note = Puoi chiudere questa scheda e tornare a Trek.
mcp-back-not-signed-in-note = Torna a Trek per vedere il motivo. Puoi chiudere questa scheda.
rules-named = { $action ->
    [Deny] Nega
    [Ask] Chiedi conferma per
   *[Allow] Consenti
} { $kind ->
    [command] il comando
    [edit] la modifica di
    [fetch] la richiesta web a
   *[tool] il tool
} «{ $pattern }»
rules-unread-words = Alcuni argomenti del comando sono noti solo durante l’esecuzione.
rules-unread-address = Trek non riesce a leggere questo indirizzo.
## Models: your own endpoint

endpoint-title = Un tuo endpoint
endpoint-note = Qualsiasi server compatibile con l’API Chat Completions di OpenAI: il gateway di un’azienda, LiteLLM, vLLM oppure Ollama su un altro computer. I suoi modelli compaiono nel menu dei modelli.
endpoint-none = Nessun endpoint aggiunto
endpoint-another = Un altro endpoint
endpoint-add = Aggiungi endpoint…
endpoint-added = Endpoint aggiunto
endpoint-check = Verifica
endpoint-close = Chiudi
endpoint-works = { $count ->
    [one] Funziona · 1 modello
   *[other] Funziona · { $count } modelli
}
endpoint-no-list = Risponde, ma non elenca modelli. Scrivi gli ID di quelli che vuoi usare.
endpoint-name-example = Nome, ad esempio Gateway di lavoro
endpoint-name-note = Il nome mostrato nel menu dei modelli. Se è vuoto, si usa l’indirizzo.
endpoint-address-example = Indirizzo, ad esempio https://llm.example.com/v1
endpoint-address-note = https, oppure http per { -this-computer } e la tua rete. È il punto in cui inizia l’API e di solito termina con /v1.
endpoint-address-fixed = Per usare un altro indirizzo, aggiungi un altro endpoint.
endpoint-key = Chiave
endpoint-key-hint = Chiave, se la richiede
endpoint-key-note = Facoltativa. Conservata { -credential-store(case: "in") }, mai in un file.
endpoint-key-note-saved = Facoltativa. Conservata { -credential-store(case: "in") }, mai in un file. Se il campo è vuoto, resta la chiave salvata.
endpoint-models = Modelli
endpoint-models-example = ID dei modelli, se non ne elenca: a, b
endpoint-models-note = Solo per un server che non elenca modelli o ne elenca meno di quelli che usi: scrivi i loro ID separati da virgole.
endpoint-remove-key = Rimuovi chiave
endpoint-remove = Rimuovi endpoint
endpoint-remove-title = Rimuovere «{ $name }»?
endpoint-remove-note = La sua chiave verrà eliminata { -credential-store(case: "da") } e i thread in esecuzione su questo endpoint verranno interrotti. I suoi thread restano nella sidebar: per continuarli, scegli un altro modello.
endpoint-removed = Endpoint rimosso
endpoint-removed-key-left = Endpoint rimosso, ma la sua chiave è ancora { -credential-store(case: "in") }: { $error }
endpoint-key-removed = Chiave rimossa
endpoint-key-still-there = è ancora presente dopo l’eliminazione
endpoint-key-locked = La chiave salvata è bloccata: l’ha salvata una copia precedente di Trek e macOS la lascia leggere solo a quella. Incollala di nuovo.
endpoint-web-page = { $place } ha risposto con una pagina web, non con dei modelli. Controlla l’indirizzo: di solito termina con /v1.
endpoint-wants-key = { $place } richiede una chiave. Aggiungi quella con cui è stato configurato.
endpoint-key-refused = { $place } ha rifiutato questa chiave.
endpoint-own-error = { $place } ha risposto con un proprio errore ({ $status }). È ancora in fase di avvio?
endpoint-odd-answer = { $place } ha risposto { $status }. Controlla l’indirizzo: di solito termina con /v1.
endpoint-address-missing = Scrivi l’indirizzo del server.
endpoint-address-spaces = L’indirizzo non può contenere spazi.
endpoint-address-unread = Trek non riesce a leggere questo indirizzo.
endpoint-address-unread-example = Trek non riesce a leggere questo indirizzo. Dovrebbe essere simile a http://192.168.1.20:11434 o https://llm.example.com/v1.
endpoint-address-scheme = L’indirizzo deve iniziare con https://. Per un server sulla tua rete puoi usare anche http://.
endpoint-address-password = Non inserire nome e password nell’indirizzo. La chiave ha un campo a parte.
endpoint-address-public = { $host } non è sulla tua rete, quindi serve https://. Con http:// chiunque lungo il percorso potrebbe leggere i tuoi messaggi.

## Password managers: what went wrong

managers-service-account = un service account
managers-account-on = { $email } su { $server }
managers-err-no-install = Trek non può installare qui la CLI di { $name }: scaricala dalla pagina di { $name }.
managers-err-no-installer = { $installer } non è su questo computer.
managers-err-not-on-path = { $installer } ha finito, ma { $program } non è ancora nel PATH. Riavvia Trek, poi ricontrolla.
managers-err-folder = Trek non è riuscito a creare una cartella privata ({ $error }).
managers-err-copy-changed = La copia di Trek è stata modificata, quindi Trek l’ha rimossa: installala di nuovo in Impostazioni › { settings-page-passwords }.
managers-err-not-started = Trek non è riuscito ad avviare { $program }: { $error }
managers-err-silent = { $program } non ha risposto entro { $seconds } secondi.
managers-err-stopped = { $program } si è interrotto con il codice { $code }.
managers-err-stopped-signal = { $program } è stato interrotto da un segnale.
managers-err-key-name = Usa solo lettere, cifre e trattini bassi (_). Il nome non può iniziare con una cifra.
managers-err-key-empty = Non c’è alcun valore da salvare.
managers-err-not-json = La risposta di { $name } non era in JSON.
managers-err-no-cli = La CLI di { $name } non è installata.
managers-err-no-program = La CLI di { $name } ({ $program }) non è installata.
managers-err-no-bws = La CLI di Bitwarden Secrets Manager (bws) non è installata.
managers-err-not-taken = { $name } non l’ha accettato: { $why }
managers-err-unchecked = Trek non è riuscito a controllarlo.
managers-err-server = L’indirizzo di un server è simile a https://secrets.example.com.
managers-err-1password-token = Il token di un service account inizia con ops_.
managers-err-bitwarden-status = Lo stato di Bitwarden non era in JSON.
managers-err-bitwarden-unclear = Bitwarden non ha comunicato il suo stato.
managers-err-bitwarden-empty = Digita la tua password principale.
managers-err-bitwarden-password = Trek non è riuscito a passare la password a Bitwarden ({ $error }).
managers-err-bitwarden-locked = Bitwarden non si è sbloccato: { $why }
managers-err-bitwarden-session = Bitwarden non ha aperto una sessione.
managers-err-bws-token = Incolla il token di accesso dell’account macchina.
managers-err-doppler-token = Incolla un service token (dp.st.…).
managers-err-doppler-own = Questo è il tuo token personale: raggiunge tutti i tuoi progetti. Crea un service token per la sola configurazione che gli agenti possono usare (scheda «Access» della configurazione).
managers-err-doppler-other = Un service token inizia con dp.st., quello di un service account con dp.sa.
managers-err-doppler-unclear = Doppler non ha indicato per quale progetto e configurazione è.
managers-err-doppler-most = Trek conserva i token di { $most } configurazioni al massimo: prima rimuovine uno.
managers-err-infisical-unknown = non riconosce quel client ID e quel client secret
managers-err-infisical-no-token = non ha fornito un token di accesso
managers-err-infisical-not-taken = Infisical non l’ha accettato: { $why }.
managers-err-infisical-copy = La copia della machine identity conservata da Trek non è leggibile: aggiungila di nuovo in Impostazioni › { settings-page-passwords }.
managers-err-infisical-empty = Incolla il client ID e il client secret della machine identity.
managers-err-infisical-spaces = Il client ID e il client secret non possono contenere spazi.
managers-err-no-download = { $name } non ha una versione per questo computer.
managers-err-unreachable = Impossibile raggiungere GitHub per scaricare la CLI di { $name }. Controlla la connessione, poi riprova.
managers-err-checksum = Il file scaricato non è la CLI di { $name } { $version } che Trek si aspetta (il checksum è diverso), quindi Trek non l’ha conservato.
managers-err-other-program = Il file scaricato contiene un { $program } diverso da quello che Trek si aspetta.
download-missing = Il file da scaricare non c’è ({ $error }).
download-cut-off = Il download si è interrotto.
download-larger-than-its = Il download è più grande di quello di { $name }.

## Why Link or Shop didn't answer (Settings › Connections › Payments)

link-err-no-build = Stripe non ha una versione di link-cli per questo computer.
link-err-unreachable = Impossibile raggiungere GitHub per scaricare Link. Controlla la connessione, poi riprova.
link-err-checksum = Il file scaricato non è link-cli { $version } che Trek si aspetta (il checksum è diverso), quindi Trek non l’ha conservato.
link-err-node = Trek non è riuscito a preparare il suo Node per Link: { $error }
link-err-npm = Trek non è riuscito a eseguire npm: { $error }
link-err-npm-install = npm non è riuscito a installare Link.
link-err-npm-lockfile = npm non ha lasciato un lockfile con cui controllare Link.
link-err-npm-other = npm ha installato una versione di link-cli diversa dalla { $version } richiesta da Trek, quindi Trek l’ha rimossa.
link-err-tampered = La copia di link-cli di Trek non è quella che ha scaricato (il checksum è diverso), quindi Trek l’ha rimossa senza eseguirla. Collega di nuovo Link in Impostazioni › { settings-page-connections } › Link per riscaricarla.
link-err-not-installed = Link non è installato in Trek. Collegalo in Impostazioni › { settings-page-connections } › Link.
link-err-locked = Trek non può leggere il suo accesso a Link finché non lo consenti (Impostazioni › { settings-page-connections } › Link, «{ managers-allow-access }»).
link-err-start = Trek non è riuscito ad avviare link-cli: { $error }
link-err-timeout = Link non ha risposto entro { $seconds } secondi.
link-err-silent = link-cli si è interrotto senza indicare il motivo.
link-err-refused = Link ha rifiutato.
link-err-sign-in = L’accesso non è stato completato in Link. Riprova.
link-limits-no-key = Trek non è riuscito a leggere la sua chiave nel portachiavi, quindi non può proteggere i limiti dalle modifiche.
link-limits-zero = Ogni limite deve essere maggiore di zero.
link-limits-order = Il limite per acquisto non può superare quello giornaliero. Il limite giornaliero non può superare quello per 30 giorni.
shop-err-wait = Shop ha chiesto a Trek di ridurre la frequenza delle richieste. Riprova tra { $seconds } secondi.
shop-err-timeout = Shop non ha risposto in tempo.
shop-err-unreachable = Trek non riesce a raggiungere Shop: { $error }
shop-err-too-long = La risposta di Shop era troppo lunga.
shop-err-refused = Shop non l’ha accettato: { $why }
shop-err-no-reason = nessun motivo indicato
shop-err-http = Impossibile raggiungere Shop (HTTP { $code }).

## Why what was typed or pasted isn't an MCP server (Settings › Connections)

mcp-read-empty = Digita un comando o un URL, oppure incolla la configurazione JSON di un server.
mcp-read-name = Dai un nome al server.
mcp-read-quote = Mancano le virgolette di chiusura.
mcp-read-json = Questo JSON non è leggibile: { $error }.
mcp-read-not-config = Questo JSON non è la configurazione di un server MCP.
mcp-read-no-servers = Questo JSON non contiene server MCP: non c’è né command né url.
mcp-read-not-server = { $name } non è la configurazione di un server.
mcp-read-none-listed = Questa configurazione non elenca alcun server.
mcp-read-the-server = Il server
mcp-read-url = { $server } ha un url che non è un indirizzo http(s).
mcp-read-no-command = { $server } non ha né command né url.
mcp-read-line-no-name = Manca il nome del server nella riga { $line }.
mcp-read-claude-no-command = Questa riga claude mcp add non dà a { $name } né un comando né un URL.
mcp-read-codex-no-command = Questa riga codex mcp add non dà un comando a { $name }.
mcp-read-add-json = Questa riga claude mcp add-json richiede un nome e il JSON.

## Why App Store Connect's key or program wasn't taken (Settings › Connections)

asc-err-issuer = L’issuer ID è un UUID, come 57246542-96fe-1a63-e053-0824d011072a. Si trova sopra le chiavi in App Store Connect › Users and Access › Integrations.
asc-err-key-id = Il key ID è di 10 lettere e cifre, come nel nome del file della chiave (AuthKey_<key ID>.p8).
asc-err-key = Questa non è una chiave di App Store Connect: il file .p8 contiene una chiave privata (-----BEGIN PRIVATE KEY-----).
asc-err-no-issuer = Digita l’issuer ID: nessuno script lo indica.
asc-err-unread = Impossibile leggere { $path }: { $error }
asc-err-too-big = { $path } è troppo grande per essere una chiave.
asc-err-checksum = Il file scaricato non corrisponde al checksum di asc-mcp { $version } (atteso { $expected }, ottenuto { $got }), quindi non è stato installato nulla.
asc-err-unsafe-path = L’archivio contiene un percorso non sicuro: { $path }
asc-err-no-xcode = Per compilare asc-mcp serve Xcode (Swift 6.2 o successivo). Installa Xcode dall’App Store, aprilo una volta, poi riprova.
asc-err-download = Impossibile scaricare asc-mcp { $version }: { $error }
asc-err-too-large = è molto più grande della versione pubblicata
asc-err-swift = Impossibile eseguire swift build: { $error }
asc-err-build = swift build non è riuscito. Per asc-mcp serve Xcode 26 o successivo (Swift 6.2).
asc-err-build-said = swift build non è riuscito: { $why }
asc-err-copy = Impossibile copiare il programma: { $error }
asc-err-copy-resources = Impossibile copiare le risorse del programma: { $error }

## Connections: Paper's first prompts

connect-paper-prompt-frame = Crea un semplice frame Hello World in Paper
connect-paper-prompt-tokens = Crea 3 token di colore e una palette in Paper
connect-paper-prompt-card = Progetta una scheda dei prezzi in Paper, poi mostrami il frame
