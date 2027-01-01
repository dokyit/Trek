# Designs: boards of screens an agent draws, changes and builds. A board (lavagna) holds screens
# (schermate); a screen is a page (pagina) or a picture (immagine). A page can have versions, of
# which one is kept, and parts.

## What can be done with a screen: its buttons, its menu and their tooltips

designs-run-again = Riavviala
designs-close = Torna alla lavagna
designs-five = Cinque versioni
designs-its-versions = Le sue versioni
designs-improve = Migliora una copia
designs-point = Indica una parte
designs-build-this = Realizzala
designs-its-thread = Il suo thread
designs-answer = Rispondi
designs-look = Guarda
designs-keep = Tieni
designs-keep-none = Nessuna di queste
designs-go-on = Continua
designs-pick-model = Scegli un modello
designs-let-go = Lascia perdere
designs-remove-page = Rimuovi pagina
designs-as-it-is = La pagina com’è ora
# $action is "The page as it is".
designs-held = { $action } · tieni premuto per confrontare
designs-more = Altro
designs-more-of = Cosa puoi fare con { $screen }

## What a screen is, and how it stands: beside its name

designs-kind-web = Web
designs-kind-tablet = Tablet
designs-kind-phone = Telefono
designs-kind-part = Parte
designs-kind-picture = Immagine
designs-still-to-come = In arrivo
designs-unreadable = Impossibile leggere la sua immagine
designs-asks-you = Ti chiede qualcosa
designs-offline = Offline
designs-at-limit = Al limite del piano
designs-improving = Miglioramento in corso
designs-looking-over = Revisione in corso
designs-looking-over-all = Revisione in corso
designs-drawing = Disegno in corso
designs-changing = Modifica in corso
designs-pages-of = { $here } di { $all } pagine
designs-versions-of = { $here } di { $all } versioni
# $time is a length of time: "2 min 5 s".
designs-drawn-in = disegnata in { $time }
designs-not-done = Non completata

## What a screen reader is told as the keyboard walks the board

# $stands is empty, or a comma and how it stands: ", Ready". $kind is "web".
designs-spoken = { $screen }{ $stands }, { $kind }, { $width } per { $height }
# $screen is what designs-spoken says, $n which of the $all screens it is.
designs-spoken-place = { $screen }, { $n } di { $all }
designs-spoken-return = Invio: { $action }.
designs-board-screens = { $board }, { $count ->
    [one] 1 schermata
   *[other] { $count } schermate
}
designs-none-left = Niente a sinistra.
designs-none-right = Niente a destra.
designs-none-above = Niente sopra.
designs-none-below = Niente sotto.
designs-nothing-to-undo = Niente da annullare.
designs-nothing-to-redo = Niente da ripetere.
designs-undone = Annullato.
designs-redone = Ripetuto.
designs-archived-one = { $screen }: schermata archiviata.
designs-archived = { $count ->
    [one] 1 schermata archiviata.
   *[other] { $count } schermate archiviate.
}
designs-on-board = { $screen } è sulla lavagna.
designs-stopped = Fermato.
designs-let-go-said = Richiesta ignorata.
designs-told-agent = Messaggio inviato all’agente.
designs-versions-ready = Le versioni di { $screen } sono pronte.
designs-part-changed = { $part }: parte modificata.
designs-pages-ready = { $screen } e le altre pagine sono pronte.
designs-screen-ready = { $screen } è pronta.
designs-choosing = Versioni di { $screen }. Premi Invio per confermare la scelta.
designs-version-not-here = Questa versione non è ancora pronta.
designs-is-that-version = { $screen } ora usa questa versione.
designs-pointing = Puoi indicare una parte di { $screen }.
designs-nobody-on-part = Nessuno sta modificando questa parte.
designs-where-to-build = Dove vuoi realizzarla? Premi Invio per iniziare.
designs-pick-to-build = Scegli una schermata da realizzare.
designs-only-just-started = Il lavoro è appena iniziato.
designs-nothing-asked = Non hai ancora chiesto nulla su questa schermata.
# $job is what was asked ("Change Home"), $why what went wrong, a sentence.
designs-job-failed = { $job }: { $why }

## Names Trek gives until there's a better one. They're kept with the board

designs-unnamed-board = Lavagna senza nome
designs-another-board = Altra lavagna
designs-new-page = Nuova pagina
designs-another-way = Un’altra soluzione
designs-a-page = Una pagina
designs-a-version = Una versione
designs-as-it-was = Com’era prima
designs-pasted-picture = Immagine incollata
# A copy of $screen, to be improved.
designs-improved = { $screen }, migliorata

## What was asked, as a title

designs-title-new = Disegna: { $what }
designs-title-improve = Migliora { $screen }
designs-title-change = Modifica { $screen }
designs-title-versions = Cinque versioni di { $screen }
# $screens is one name, or two: "Home and Tickets".
designs-title-build = Realizza { $screens }
designs-title-build-more = Realizza { $screen } e { $more ->
    [one] un’altra
   *[other] altre { $more }
}
designs-two-screens = { $first } e { $second }

## Things on a page that can be pointed at

designs-part-button = Pulsante
designs-part-link = Link
designs-part-field = Campo
designs-part-picture = Immagine
designs-part-heading = Titolo
designs-part-text = Testo

## The board's own commands and menus

designs-in-folder = Nella sua cartella
designs-unlock-access = Sblocca nelle Impostazioni
designs-say-what = Descrivi cosa disegnare
designs-whole-board = Tutta la lavagna
designs-selection = Selezione
designs-new-screen = Nuova pagina
designs-find = Cerca una pagina
# Beside the board that's open: how it stands, not what a click does.
designs-board-open = Aperta
designs-new-board = Nuova lavagna
designs-rename-board = Rinomina questa lavagna…
designs-archived-screens = Schermate archiviate…
# A menu's rows as a screen reader says them: $row and how it stands.
designs-row-open = { $row }, aperta
designs-row-picked = { $row }, scelta attuale
designs-row-unlock = { $row }, da sbloccare nelle Impostazioni
# The menus' names, for a screen reader.
designs-menu-screen = Questa schermata
designs-menu-boards = Lavagne
designs-menu-archived = Schermate archiviate
designs-add = Aggiungi
designs-none-by-name = Nessuna schermata con questo nome
designs-name-board = Dai un nome a questa lavagna
designs-name-screen = Dai un nome a questa schermata
designs-from-browser = Dal Browser
designs-click-part = Fai clic su una parte della pagina
designs-taking = Acquisizione della pagina in corso…
designs-in-view = Parte visibile
designs-whole-page = Tutta la pagina
designs-a-part = Una parte
designs-done = Fine
designs-picked = { $count ->
    [one] 1 schermata selezionata
   *[other] { $count } schermate selezionate
}
designs-build-these = Realizzale
designs-versions = Versioni
# $zoom is a percentage: "75%".
designs-zoom-at = Zoom, { $zoom }
designs-shortcuts = Scorciatoie

## The sheet of the board's shortcuts

designs-keys-walk = Muoviti sulla lavagna
designs-keys-next = Passa tra le schermate
designs-keys-pick = Seleziona più schermate
designs-keys-move = Sposta la selezione
designs-keys-open = Apri una schermata
designs-keys-leave = Chiudila
designs-keys-name = Dai un nome a una schermata
designs-keys-change = Descrivi cosa modificare
designs-keys-as-it-is = Rivedi la pagina com’è ora
designs-keys-all = Tutte queste azioni
designs-keys-follow = Segui l’agente o fermalo
designs-keys-paste = Incolla un’immagine
designs-keys-boards = Passa a un’altra lavagna
designs-keys-undo = Annulla e ripeti
# What's pressed: $key is a modifier key.
designs-press-arrow = { $key } e una freccia
designs-press-hold = tieni { $key }

## A board with nothing on it: what to begin with. The first three are sent to the agent as they are

designs-start-web = La home page di chi vende bulbi per posta, con un solo tulipano
designs-start-phone = La marea, su un telefono
designs-start-three = Il programma di un museo, in tre versioni
designs-start-three-kind = Telefono, 3 pagine
designs-start-lead = Inizia da una di queste idee, o scrivi la tua

## The message box: what it's about, and why nothing can be sent

designs-box-pick-one = Seleziona una pagina per descrivere cosa modificare
designs-box-pick-one-first = Prima seleziona una pagina, poi descrivi cosa modificare.
designs-box-starting = Il lavoro su { $screen } è appena iniziato.
designs-box-more = Aggiungi qualcosa
designs-box-more-about = Aggiungi qualcosa su { $screen }
designs-box-more-version = Aggiungi qualcosa su questa versione
designs-box-more-page = Aggiungi qualcosa su questa pagina
designs-box-change = Descrivi cosa modificare
designs-box-change-version = Descrivi cosa modificare in questa versione
designs-box-change-on = Descrivi cosa modificare in { $screen }
designs-box-change-on-page = Descrivi cosa modificare in questa pagina
designs-box-version-waits = Questa versione non è ancora pronta.
designs-worked-on = Un agente sta già lavorando a { $screen }.
designs-worked-on-whole = Un agente sta lavorando a tutta la pagina { $screen }.
designs-part-being-changed = { $part }: la modifica di questa parte è già in corso.
designs-page-being-read = La lettura della pagina è ancora in corso. Invia di nuovo tra un attimo.
designs-no-parts = In questa pagina non c’è nulla da indicare.
# $agent and why it can't work ("Codex is signed out."), then what to do about it.
designs-agent-sign-in = Accedi o scegli un altro agente qui.
designs-agent-start = Avvialo o scegli un altro agente qui.
designs-agent-pick = Scegli un altro agente qui.

## New versions, to choose from

designs-count-versions = { $count ->
    [1] Una versione
    [2] Due versioni
    [3] Tre versioni
    [4] Quattro versioni
   *[other] Cinque versioni
}
# $versions is the message above.
designs-versions-so-far = { $versions } finora, di { $agent }
designs-versions-by = { $versions }, di { $agent }

## Building a screen in a project

designs-build-what = Realizza { $what }
designs-count-screens = { $count ->
    [one] 1 schermata
   *[other] { $count } schermate
}
designs-build-gets = La pagina e l’immagine verranno inviate a un nuovo thread.
designs-pick-project = Scegli un progetto
designs-its-project = il suo progetto
designs-build = Realizza
designs-keep-one-first = Prima scegli una versione da conservare.
designs-add-project-first = Prima aggiungi un progetto. I file verranno creati nella sua cartella.

## The board's chat in the side panel

designs-chat = Chat di Designs, { $board }
designs-chat-title = Chat
designs-chat-back = Torna alla chat
designs-chat-empty = Qui trovi ciò che chiedi per questa lavagna.
designs-chat-about = Riguarda { $screen }
designs-chat-follow = Cosa sta facendo il suo agente
designs-chat-go-to = Vai a { $screen }
designs-chat-screen-gone = Quella schermata non è più sulla lavagna.
designs-chat-undo-change = Annulla questa modifica
designs-chat-undone = Annullata
designs-chat-built = Apri il thread in cui viene realizzata
designs-chat-open-thread = Apri il suo thread
designs-chat-versions-ready = Le versioni sono pronte. Scegline una.
designs-chat-choosing = Stai scegliendo.
designs-chat-choosing-picked = Scelta in corso. Versione selezionata: { $version }.
designs-chat-none-chosen = Non ne hai ancora scelta una
designs-chat-kept = Hai scelto { $version }.
designs-chat-look = Guarda le versioni

## What's being done, in the board's chat

designs-works-answer = { $screen } attende la tua risposta
designs-works-connection = { $screen } attende la connessione
designs-works-limit = { $screen } attende il ripristino del limite del piano
designs-works-improving = Miglioramento di { $screen } in corso
designs-works-looking = Revisione di { $screen } in corso
designs-works-page = Disegno di una pagina in corso
designs-works-changing = Modifica di { $screen } in corso
designs-works-looking-versions = Revisione delle versioni di { $screen } in corso
designs-works-versions = Disegno di cinque versioni di { $screen } in corso

## What's written in the board's chat: what was asked with a button, in the person's words, and what came of it

designs-asked-improve = Migliora una copia di { $screen }
designs-asked-more-versions = Altre cinque versioni di { $screen }
designs-asked-build = Realizza { $what } in { $project }
designs-said-done = Fatto.
designs-said-nothing = Non ha prodotto nulla.
designs-said-building = La realizzazione è in corso in { $project }, in un thread a parte.

## What went wrong with the board or a screen. $why is a sentence with its full stop, or a system's words

designs-not-opened-named = Impossibile aprire la lavagna «{ $board }»: { $why }
designs-not-opened = Impossibile aprire quella lavagna: { $why }
designs-not-made = Trek non ha potuto creare una lavagna: { $why }
designs-not-saved = Impossibile salvare questa lavagna: { $why }
designs-not-added = La schermata non è stata aggiunta: nel frattempo hai aperto un’altra lavagna.
designs-not-brought = Impossibile aggiungerla: { $why }
designs-not-handed = Impossibile affidarla a un agente: { $why }
designs-parts-unread = Impossibile leggere le sue parti: { $why }
designs-page-not-run = Impossibile avviare questa pagina: { $why }
designs-page-stopped-memory = Questa pagina è stata interrotta: usava più di { $gigabytes } GB di memoria.
designs-page-stopped = La pagina si è chiusa inaspettatamente.
designs-open-page-first = Prima apri una pagina nel Browser.

## Why, after a colon: "That couldn’t be brought in: the picture is too large."

designs-cause-file-large = il file è troppo grande.
designs-cause-picture-large = l’immagine è troppo grande.
designs-cause-not-picture = non è un’immagine che Trek può leggere.
designs-cause-picture-cut = la sua immagine è incompleta.
designs-cause-window = la finestra di Trek è stata chiusa.
designs-cause-memory = la pagina usava più di { $gigabytes } GB di memoria.
designs-cause-page-stopped = la pagina si è interrotta.
designs-cause-loading = la pagina non ha finito di caricarsi.
designs-cause-silent = la pagina non ha risposto.
designs-cause-no-pictures = qui non è possibile ottenere l’immagine di una pagina.
designs-cause-not-pictured = impossibile ottenere l’immagine della pagina.
designs-cause-stopped = è stata interrotta.
designs-cause-off-board = non è più sulla lavagna.
designs-cause-trek-closed = Trek è stato chiuso.
designs-cause-page-files = la pagina ha troppi file.
designs-cause-page-list = impossibile leggere l’elenco dei suoi file.
designs-cause-page-missing = manca { $file }.
designs-cause-page-elsewhere = il percorso di un file rimanda a un’altra posizione.
designs-cause-not-page = non è una pagina.
designs-cause-page-large = la pagina e i suoi file sono troppo grandi.
designs-cause-none-picked = nessuna schermata selezionata.
designs-cause-moved = nel frattempo un’altra pagina è passata in primo piano.
designs-cause-no-answer = la pagina non ha risposto. Forse il caricamento è ancora in corso.
designs-cause-not-on-screen = per aggiungerla, la pagina deve essere visibile sullo schermo.
designs-cause-picture-unread = impossibile leggere l’immagine della pagina: { $error }
designs-cause-still-taken = l’acquisizione della pagina è ancora in corso.
designs-cause-part-out-of-view = quella parte non è visibile.

## Why what was asked for isn't done. $agent is a name, or "The agent"; $why ends as a sentence does

designs-the-agent = L’agente
designs-why-closed = Trek è stato chiuso prima che il lavoro finisse.
designs-why-no-model = Nessun modello scelto per questo agente.
designs-why-no-model-was = Nessun modello era stato scelto per questo agente.
designs-why-signed-out = { $agent } non ha effettuato l’accesso.
designs-why-refused = { $agent } non ha potuto completare il lavoro con quel modello.
designs-why-refused-as = { $agent } non è riuscito a farlo: { $why }
designs-why-offline = Connessione assente per troppo tempo.
designs-why-busy = { $agent }: servizio sovraccarico o non disponibile.
designs-why-limit = { $agent } ha raggiunto il limite di utilizzo.
designs-why-crashed = { $agent } si è chiuso prima di finire.
designs-why-too-long = { $agent } ha superato il limite di output del modello per una singola risposta.
designs-why-disk-full = Il disco di questo computer è pieno.
designs-why-unsaved = Impossibile salvare il risultato.
designs-why-unsaved-as = Impossibile salvare il risultato: { $why }
designs-why-never-began = { $agent } non si è avviato.
designs-why-agent = { $agent } si è fermato senza dire perché.
designs-why-agent-as = { $agent } si è fermato: { $why }
designs-why-stopped = Il lavoro è stato interrotto nel suo thread.
designs-why-thread-gone = Il thread in cui si svolgeva il lavoro non c’è più.
designs-why-no-page = { $agent } ha finito senza creare una pagina.
designs-why-unshown = Impossibile mostrare la pagina creata.
designs-why-unshown-as = Impossibile mostrare la pagina creata: { $why }
designs-why-no-fit = La nuova parte non entra al posto della vecchia.
designs-why-part-gone = Quella parte non è più nella pagina.
designs-why-part-large = Quella parte è troppo grande per modificarla da sola.
designs-why-other = Non ha funzionato.
designs-why-other-as = Non ha funzionato: { $why }

## What to do about it: a sentence after one of those above

designs-do-go-on = Il suo agente può riprendere da dove era arrivato.
designs-do-again = Riprova per ricominciare da capo.
# $other is another agent or model than the one it was asked of.
designs-do-other-picked = Ora hai scelto { $other }: riprova.
designs-do-pick-model = Scegline uno e riprova.
designs-do-signed-in-go-on = Ora che hai effettuato l’accesso a { $agent }, puoi far riprendere il lavoro all’agente.
designs-do-signed-in-again = Ora che hai effettuato l’accesso a { $agent }, riprova.
designs-do-sign-in = Accedi e riprova.
designs-do-sign-in-or-pick = Accedi, oppure scegli un altro agente nel menu dei modelli, e riprova.
designs-do-refused = Scegli un altro modello, oppure risolvi il problema e riprova.
designs-do-limit = Scegli un altro agente, o riprova più tardi.
designs-do-never-began = Riprova, o scegli un altro agente.
designs-do-busy-go-on = Fai continuare il suo agente tra un po’, o scegline un altro.
designs-do-busy-again = Riprova tra un po’, o scegli un altro agente.
designs-do-agent-go-on = Fai continuare il suo agente, o scegline un altro.
designs-do-offline-go-on = L’agente potrà continuare quando tornerà la connessione.
designs-do-offline-again = Riprova quando tornerà la connessione.
designs-do-room-go-on = Libera un po’ di spazio, poi il suo agente può continuare.
designs-do-room-again = Libera un po’ di spazio, poi riprova.
designs-do-no-page-go-on = L’agente può proseguire. Trovi la sua risposta nel thread.
designs-do-no-page-again = Trovi la risposta dell’agente nel thread. Riprova per ricominciare da capo.
designs-do-unshown = Il suo agente può rimediare.
designs-do-no-fit = Riprova, o indica una parte più grande che contenga questa.
designs-do-part-gone = Indica quella che intendi e ripeti la richiesta.
designs-do-part-large = Indicane una più piccola, o descrivi cosa modificare in tutta la pagina.

# The message box, about a part of a page.
designs-only-part = Solo questa parte: { $part }
designs-not-only-part = Non solo questa parte

# G is the key.
designs-boards-tip = Lavagne (G)

## Designs: taking screens off the board

designs-export = Esporta…
designs-export-board = Esporta questa lavagna…
designs-export-of = Esporta { $what }. Scegli il formato.
designs-export-web =
    { $count ->
        [one] Come pagina web
       *[other] Come { $count } pagine web
    }
designs-export-picture =
    { $count ->
        [one] Come immagine
       *[other] Come { $count } immagini
    }
designs-export-pdf =
    { $count ->
        [one] Come PDF
       *[other] Come PDF unico, { $count } pagine
    }
designs-export-whole = Tutta la lavagna…
designs-export-here = Salva qui
designs-export-nothing = Non c’è ancora nessuna schermata da esportare.
designs-export-saved = { $file } salvato
designs-export-failed = Impossibile esportare: { $why }
designs-copy-picture = Copia l’immagine
designs-copy-html = Copia l’HTML
designs-copy-one = Seleziona una sola schermata per copiarla.
designs-copy-no-html = { $name } è un’immagine: non ha HTML da copiare.
designs-copied-picture = Immagine di { $name } copiata
designs-copied-html = HTML di { $name } copiato
designs-copied-html-bare = HTML di { $name } copiato senza le immagini: sono troppo grandi da incollare. Per averle, esporta come pagina web.
designs-copy-failed = Impossibile copiare: { $why }
designs-keys-export = Esporta
designs-keys-copy = Copia l’immagine o il codice HTML

## Designs: the real page first

designs-bring-browser = Una pagina dal Browser
designs-bring-files = Immagini o una pagina HTML…
designs-plus-board = Sulla lavagna
designs-plus-words = Con quello che scrivi
designs-plus-photos = Foto…
designs-asked = La tua richiesta
designs-asked-label = { $name }. La tua richiesta: { $words }. { $plan }
designs-asked-label-files = { $name }. La tua richiesta: { $words }. Con { $files }. { $plan }
designs-chat-first = Disegno della prima di { $count } pagine in corso
designs-chat-drawn = { $here ->
    [one] 1 pagina disegnata
   *[other] { $here } pagine disegnate
} su { $count }
designs-chat-looking = Revisione delle { $count } pagine in corso
designs-real-looking = Apertura di { $what } in corso
designs-real-nowhere = indirizzo non raggiungibile o connessione assente
designs-real-inside = il nome rimanda a un indirizzo della rete locale
designs-real-silent = nessuna risposta dal server
designs-real-status = il server risponde { $status }
designs-which-one = Trek non ha ancora iniziato a disegnare perché non ha identificato il sito.
designs-which-one-of = Non c’è ancora nessun disegno: Trek non ha trovato un sito o un indirizzo attivo per { $name }.
designs-which-one-do = Scrivi qui sotto l’indirizzo, o aggiungi una pagina o delle immagini.
designs-which-one-hint = Il suo indirizzo, come lamps.example
designs-not-seen = Impossibile vedere { $at }, quindi non c’è ancora nessun disegno.
# $why ends as a sentence does.
designs-not-seen-why = Impossibile vedere { $at }: { $why } Non c’è ancora nessun disegno.
designs-not-seen-any = Impossibile visualizzare la pagina originale. Il disegno non è ancora iniziato.
designs-not-seen-do = Riprova, o aggiungi una pagina o delle immagini.
designs-behind = Trek non ha iniziato a disegnare perché { $at } richiede l’accesso.
designs-behind-any = Trek non ha iniziato a disegnare perché la pagina originale richiede l’accesso.
designs-behind-do = Accedi nel Browser e aggiungila da lì, o aggiungi delle immagini.
designs-real-brought = Ora Trek ha un riferimento per il disegno. Riprova.
designs-first = Questa è la prima di { $count } pagine. Mancano ancora: { $names }.
designs-first-do = Se approvi la prima pagina, Trek la userà come modello per le altre. Altrimenti, descrivi qui sotto le modifiche da fare.
designs-first-waits = In attesa della tua conferma
designs-first-hint = Descrivi cosa modificare, o scrivi che va bene
designs-more-pages = Non ancora disegnate: { $names }.
designs-more-do = Puoi disegnare subito le pagine mancanti con lo stesso stile.
designs-names-more = { $names } e altre { $count }
designs-do-rest = Continua con le altre
designs-do-enough = Basta così
designs-do-add = Aggiungi una pagina o immagini
designs-do-unseen = Disegna senza riferimenti
designs-picture-hint = Descrivi come creare una pagina a partire da { $name }
designs-picture-hint-version = Descrivi come modificare questa versione per creare una pagina
designs-picture-hint-page = Descrivi come modificare questa pagina per crearne un’altra
designs-point-page = Indica (serve una pagina)
designs-point-picture = { $name } è un’immagine, quindi non ha parti da indicare. Prima migliorala: la copia è una pagina.

## Designs: the list of pages, the tools and the counts in the title bar

designs-start-others = Oppure trascina un’immagine, incolla un indirizzo o porta una pagina dal Browser.
designs-pages = Pagine
designs-pages-show = Mostra le pagine
designs-pages-fold = Riduci le pagine
designs-group-open = { $group }, { $count ->
    [one] 1 pagina
   *[other] { $count } pagine
}, aperto
designs-group-folded = { $group }, { $count ->
    [one] 1 pagina
   *[other] { $count } pagine
}, chiuso
designs-group-spoken = { $group }, { $count ->
    [one] 1 pagina
   *[other] { $count } pagine
}
designs-to-group = Raggruppa…
designs-name-group = Un nome per il gruppo, o niente per toglierle
designs-tools = Strumenti
designs-select = Seleziona
designs-hand = Sposta la vista
designs-space = Spazio
designs-undo = Annulla
designs-keys-list = L’elenco delle pagine
designs-new = Nuova
designs-pick-one = Scegline una
designs-n-working = { $count } in corso
designs-n-need-you = { $count ->
    [one] 1 ti aspetta
   *[other] { $count } ti aspettano
}
designs-n-new = { $count ->
    [one] 1 nuova
   *[other] { $count } nuove
}
designs-to-next = Vai alla prossima
