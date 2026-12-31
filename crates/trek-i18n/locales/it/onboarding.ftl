## The window whose icon is dragged into a list of System Settings

onboarding-drag-title = Trascina Trek nell’elenco
onboarding-drag-how = In «{ $permission }», trascina l’icona nell’elenco (oppure fai clic su + e scegli Trek), poi attivalo.

## The steps' names

onboarding-step-welcome = Benvenuto
onboarding-step-local-models = Modelli locali
onboarding-step-approvals = Approvazioni
onboarding-step-phone = Telefono e computer
onboarding-step-finish = Fine

## Moving between the steps

onboarding-progress = { $step } · { $index } di { $count }
onboarding-skip = Salta configurazione
onboarding-skip-tip = Termina subito. Trovi tutto anche nelle Impostazioni
onboarding-start-thread = Avvia un thread

## The agents found here

onboarding-login-subscription = Abbonamento
onboarding-agent-version = Versione { $version }
onboarding-models-count = { $count ->
    [one] 1 modello
   *[other] { $count } modelli
}

## The local model servers

onboarding-local-no-models = In esecuzione, ancora senza modelli. { $how }
onboarding-local-get-ollama = Scaricane uno, ad es. con ollama pull qwen3-coder
onboarding-local-get-lmstudio = Scaricane uno in { $server } e caricalo.
onboarding-local-get-other = Avvia { $server } con un file di modello.

## Node.js, for the agents that need it

onboarding-node-installing = Node.js non è installato. Trek lo sta installando per i suoi agenti…
onboarding-node-missing = { $agent } richiede Node.js, che manca su { -this-computer }
onboarding-node-missing-note = Trek non ha trovato npm, quindi l’installazione non è partita. Trek può installare Node.js per i suoi agenti (da nodejs.org, in una sua cartella, senza chiedere password) e ripetere l’installazione.
onboarding-node-install = Installa Node.js
onboarding-node-failed = Trek non è riuscito a installare Node.js

## Appearance

onboarding-text-sample = Questa è la dimensione del testo dei messaggi e delle risposte degli agenti.
onboarding-motion-note = Dissolvenze al posto degli scorrimenti. Le animazioni di attività restano ferme. Trek segue anche l’impostazione del sistema.
onboarding-appearance-title = L’aspetto di Trek
onboarding-appearance-note = Scegli un tema e personalizza la finestra. Vedrai subito le modifiche. Puoi cambiarle in Impostazioni › { settings-page-appearance }.

## Permissions, on a Mac

onboarding-permission-installed-app = Nell’app installata
onboarding-permission-allow = Consenti…
onboarding-permission-open = Apri Impostazioni…
onboarding-permission-denied = { $why } Disattivato: attiva Trek in Impostazioni di Sistema.
onboarding-permission-drop = Non è nell’elenco? Trascinaci Trek, poi attivalo.
onboarding-permissions-title = Consenti ciò che serve a Trek
onboarding-permissions-note = macOS chiede ogni autorizzazione una sola volta. Puoi decidere più tardi e continuare a usare Trek senza le funzioni che richiedono quei permessi. Autorizzazioni concesse: { $granted } su { $count }.
onboarding-permissions-how = «{ onboarding-permission-allow }» mostra la richiesta di macOS. «{ onboarding-permission-open }» apre l’elenco giusto in Impostazioni di Sistema, con accanto l’icona di Trek da trascinarci. Questa pagina si aggiorna appena cambia un’autorizzazione. Dopo aver attivato Registrazione schermo, macOS può chiederti di riaprire Trek.

## Agents

onboarding-agents-looking = Ricerca su { -this-computer } degli agenti che usi già…
onboarding-agents-none = Su { -this-computer } non c’è ancora nessuno degli agenti che Trek può usare. Installane uno qui sotto e accedi: Trek usa la CLI ufficiale di ogni produttore con il tuo account.
onboarding-agents-found = Agenti trovati su { -this-computer }: { $found }, di cui { $connected } già { $connected ->
    [one] pronto
   *[other] pronti
}. Trek usa la CLI ufficiale di ogni produttore con l’accesso che hai già, quindi gli abbonamenti funzionano subito. Le tue credenziali non passano mai da Trek.
onboarding-agent-not-signed-in = Accesso non effettuato · { $detail }
onboarding-agents-title = I tuoi agenti e abbonamenti
onboarding-agents-scanning = Ricerca delle CLI degli agenti e dei loro account in corso…
onboarding-agents-not-installed = Non installati
onboarding-agents-add = Aggiungi un altro agente…
onboarding-agents-note = Installazione e accesso avvengono nel terminale qui sotto. Quando finiscono, Trek ripete la ricerca.

## API keys

onboarding-key-saved-in-note = Salvata { -credential-store(case: "in") } · { $note }
onboarding-key-saved-in = Salvata { -credential-store(case: "in") }
onboarding-key-get = Ottieni una chiave ↗
onboarding-keys-title = Usa le tue chiavi API
onboarding-keys-note = Facoltativo. Usa i modelli direttamente da un provider, con addebito sulla tua chiave. Le chiavi restano { -credential-store(case: "in") }, mai nei file di Trek. Con l’abbonamento di uno degli agenti precedenti non servono.
onboarding-keys-more = { $count ->
    [one] Un altro provider
   *[other] Altri { $count } provider
}

## Local models

onboarding-local-running = In esecuzione · { $count ->
    [one] 1 modello
   *[other] { $count } modelli
}
onboarding-local-use = Usa in Trek
onboarding-local-installed = Installato, non in esecuzione. Avvialo e Trek lo trova sulla sua porta abituale.
onboarding-local-not-installed = Non installato.
onboarding-local-title = Modelli su questo computer
onboarding-local-found = Gratuiti, privati e offline. { $count ->
    [one] 1 modello trovato su { -this-computer }: sceglilo
   *[other] { $count } modelli trovati su { -this-computer }: sceglili
} dal composer come qualsiasi altro.
onboarding-local-none = Gratuiti, privati e offline. Trek trova { -local-servers } su { -this-computer } sulle loro porte abituali, senza nulla da configurare.

## Approvals

onboarding-approvals-locked = Senza richieste e senza sandbox. Puoi sbloccarlo in seguito in Impostazioni › { settings-page-permissions }.
onboarding-approvals-title = Quanta autonomia vuoi dare agli agenti?
onboarding-approvals-note = È il livello predefinito dei nuovi thread. Puoi cambiarlo per ogni thread dal composer.

## Phone and other machines

onboarding-phone-starting = Avvio del server per il telefono in corso…
onboarding-pair-web-how = Apre il telecomando web di Trek nel browser di un telefono Android, che si abbina a { -this-computer }. Quando il browser chiede di cercare dispositivi sulla rete, consentilo. Non hai la fotocamera? Apri questo link sul telefono (contiene il codice, quindi invialo solo a te):
onboarding-pair-type = Non hai la fotocamera? Scegli «Enter address and code» sul telefono e inserisci:
onboarding-phones-paired = { $count ->
    [one] 1 abbinato
   *[other] { $count } abbinati
}
onboarding-pair-note = Un codice da scansionare con il telefono, in Trek per iPhone o nel browser. Vale una volta sola, per pochi minuti.
onboarding-connect-note = Segui tutti i thread, rispondi a richieste e domande e avvia nuovi lavori dal telefono. Se disattivi l’opzione, Trek non accetta connessioni.
onboarding-machines-paired = Altri computer · { $count ->
    [one] 1 abbinato
   *[other] { $count } abbinati
}
onboarding-machine-another = Un altro computer
onboarding-machine-note = Da { -this-computer } puoi avviare thread su un altro computer con Trek e seguirli qui.
onboarding-phone-title = Il tuo telefono e altri computer
onboarding-phone-note = Facoltativo. Gli agenti continuano a lavorare su { -this-computer }: questi dispositivi li raggiungono da altrove. Le connessioni sono crittografate e ogni dispositivo verifica di comunicare con { -this-computer }.
onboarding-phone-where = Su iPhone e iPad usi Trek dall’App Store. Su un telefono Android lo usi nel browser. Trovi tutto in Impostazioni › { settings-page-mobile }.

## The summary at the end

onboarding-theme-system = Come il sistema
onboarding-agents-none-yet = Ancora nessuno
onboarding-keys-none = Nessuna
onboarding-local-server = { $server } · { $count ->
    [one] 1 modello
   *[other] { $count } modelli
}
onboarding-local-none-running = Nessuno in esecuzione
onboarding-phone-on = Attivato
onboarding-imported = { $count ->
    [one] 1 thread degli altri tuoi agenti è nella sidebar.
   *[other] { $count } thread degli altri tuoi agenti sono nella sidebar.
}
onboarding-permissions-allowed = { $on } di { $count } consentite
onboarding-summary-phone = Telefono
onboarding-change = Modifica
onboarding-finish-title = È tutto pronto
onboarding-finish-note = Ecco cosa hai scelto. Puoi cambiare tutto nelle Impostazioni.
onboarding-first-thread = Avvia il primo thread in
onboarding-coming-from-note = In { $folder }. Nulla viene spostato e { $app } continua a funzionare.
onboarding-choose-project = Scegli progetto

## Installing Node.js, step by step

onboarding-node-finding = Ricerca della versione LTS attuale di Node.js in corso…
onboarding-node-downloading = Download di Node.js { $version } da nodejs.org in corso · { $percent }%
onboarding-node-downloading-size = Download di Node.js { $version } da nodejs.org in corso · { $size } MB
onboarding-node-unpacking = Estrazione di Node.js { $version } in corso…

## The intro

onboarding-welcome-title = Ti diamo il benvenuto in Trek
onboarding-welcome-note = Trek riunisce in un solo posto agenti di programmazione come Claude Code e Codex.
onboarding-welcome-plans = Puoi usare un piano AI che paghi già o iniziare gratis.
onboarding-start = Inizia
onboarding-setup-first = Prima configura Trek
onboarding-setup-first-tip = Tema, agenti, chiavi, modelli locali, approvazioni e telefono, un passo alla volta

## The picture of Trek beside the welcome: a made-up shop's threads

onboarding-picture = Un’immagine di Trek: tre agenti al lavoro fianco a fianco, e uno di loro aspetta che tu scelga una correzione.
onboarding-picture-fix = Correggi il timeout del checkout
onboarding-picture-notes = Scrivi le note di rilascio
onboarding-picture-docs = Aggiorna la documentazione
onboarding-picture-asked = Il checkout va in timeout quando il carrello è molto pieno. Puoi correggerlo?
onboarding-picture-answered = Ho trovato la causa. Il checkout carica le spese di spedizione un articolo alla volta. Se il carrello contiene molti articoli, supera il limite di 30 secondi.
onboarding-picture-which = Quale correzione preferisci?
onboarding-picture-at-once = Carica tutti i prezzi insieme
onboarding-picture-at-once-note = Più veloce per ogni carrello. Modifica 2 file.
onboarding-picture-limit = Porta il limite a 60 secondi
onboarding-picture-limit-note = Modifica rapida, ma i carrelli grandi restano lenti.
onboarding-picture-own = O scrivi la tua risposta
onboarding-point-agents = I tuoi agenti
