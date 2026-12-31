## Notes: the editor and its toolbar

note-color-red = Rosso
note-color-orange = Arancione
note-color-yellow = Giallo
note-color-purple = Viola
note-color-pink = Rosa
note-bold-tip = Grassetto (⌘B)
note-italic-tip = Corsivo (⌘I)
note-underline-tip = Sottolineato (⌘U)
note-strike-tip = Barrato (⌘⇧X)
note-heading-tip = Titolo (⌘⌥1)
note-subheading-tip = Sottotitolo (⌘⌥2)
note-bullets-tip = Elenco puntato (⌘⇧8)
note-numbers-tip = Elenco numerato (⌘⇧7)
note-checklist-tip = Elenco di controllo (⌘⇧9) · spunta con ⌘↩
note-quote-tip = Citazione (⌘⇧.)
note-code-tip = Codice (⌘E)
note-placeholder = Scrivi una nota… Puoi usare Markdown
note-search = Cerca nelle note
note-not-saved-open = Impossibile salvare la nota: { $error }. Resta aperta finché non viene salvata.
note-not-made = Impossibile creare la nota: { $error }
note-not-deleted = Impossibile eliminare la nota: { $error }
note-deleted = «{ $title }» eliminata
note-not-saved-again = Impossibile salvare la nota: { $error }. Trek ci riprova.
note-not-added = Impossibile aggiungere { $file }: { $error }
note-text-color = Colore del testo
note-highlight = Evidenziatore
note-colors-tip = Colore ed evidenziatore
note-undo-tip = Annulla (⌘Z)
note-redo-tip = Ripeti (⇧⌘Z)
note-more-tip = Altra formattazione
note-attach-tip = Allega foto, video o file… (oppure incollali o trascinali sulla nota)
note-delete-tip = Elimina nota
note-mode-write = Scrivi
note-mode-split = Affianca
note-mode-preview = Anteprima
note-mode-split-tip = Affianca: scrivi accanto all’anteprima
note-editor-label = Nota
note-preview-empty = Ancora niente da mostrare.

## Notes: the list

note-folder-tip = Mostra la cartella delle note
note-new-tip = Nuova nota (⌘N)
note-list-empty = Ancora nessuna nota. Inizia a scrivere o premi ⌘N.
note-search-none = Nessuna nota contiene «{ $query }».
note-untitled = Senza titolo

## Notes: images and files in the preview

note-image-loading = Caricamento dell’immagine in corso…
note-image-not-loaded = Impossibile caricare questa immagine
note-file-missing = File non trovato

## Long pictures

long-picture-see-all = Mostra tutto
long-picture-unnamed = Immagine
long-picture-label = { $name } è un’immagine molto alta. Aprila per vederla per intero

## Paper: the card of the frames an agent drew

paper-card-open = Apri in Paper
paper-card-frame = Frame
paper-card-loading = Recupero dei frame da Paper in corso…
paper-card-not-said = Paper non ha indicato quali frame sono cambiati. { $why }
paper-card-no-frame = Ciò che è cambiato non è in un frame a sé.
paper-card-no-pictures = Nessuna immagine: { $why }

## Paper: why it couldn't be read

paper-not-reached = Questa istanza di Trek non è connessa a Paper.
paper-other-server = Alla porta del server di Paper risponde un altro servizio.
paper-open-a-file = Prima apri un file in Paper.
paper-selection-summary = { $count ->
    [0] { $file }, nessuna selezione
    [one] { $count } livello in { $file }
   *[other] { $count } livelli in { $file }
}

## Photos from the Photos library

photos-not-copied = la copia da Foto non è riuscita
photos-no-free-name = in { $folder } non c’è un nome libero per il file
photos-a-video = un video
photos-a-photo = una foto
photos-offered-as = Foto offre il file solo come { $types }
photos-not-handed = Foto non ha consegnato il file

## Videos an agent watched

video-cleared = Il video e i suoi fotogrammi sono stati rimossi dalla cache.
video-frame-at = Fotogramma a { $time }
video-no-frames = (nessun fotogramma: il video non aveva immagini, oppure sono stati rimossi)
video-frames-seen = { $count ->
    [one] Il fotogramma che l’agente ha visto
   *[other] I { $count } fotogrammi che l’agente ha visto
}

## Themes

theme-no-such-look = questo stile non esiste
theme-look-built-in = uno stile incluso in Trek non si può eliminare
theme-look-of-plugin = è lo stile di un plugin: elimina il plugin
theme-look-not-deleted = impossibile eliminare { $file }: { $error }
theme-not-loaded-why = Il tema { $name } non è stato caricato: { $why }
theme-not-loaded = { $name } non è stato caricato
theme-files-in = I tuoi temi, e quelli creati dai tuoi agenti, sono file in
theme-about-trek = Night e Paper, i temi predefiniti di Trek.
theme-about-console = Testo a spaziatura fissa, angoli retti e verde fosforo su fondo nero opaco.
theme-about-journal = Carta dai toni caldi, testo della conversazione con grazie e dettagli verde oliva.
theme-about-alpenglow = Il Cervino all’alba sullo sfondo della chat, con una cornice blu e dettagli rosa.

## Visualizations: the card

viz-drawing = Disegno in corso…
viz-copy-table-tip = Copia come tabella Markdown
viz-table-copied = Tabella copiata
viz-copy-json-tip = Copia i dati come JSON
viz-json-copied = Dati della visualizzazione copiati
viz-copy-csv-tip = Copia come CSV
viz-csv-copied = CSV copiato
viz-view-chart = Grafico
viz-show-chart-tip = Mostra il grafico
viz-show-data-tip = Mostra i valori in una tabella

## Visualizations: what each kind is called

viz-kind-bar = Grafico a barre
viz-kind-line = Grafico a linee
viz-kind-donut = Grafico a ciambella
viz-kind-stats = Indicatori
viz-kind-table = Tabella
viz-kind-heatmap = Mappa di calore
viz-kind-treemap = Mappa ad albero
viz-kind-timeline = Cronologia
viz-kind-flow = Diagramma di flusso
viz-kind-layers = Livelli
viz-kind-mockup = Mockup
viz-kind-text = Testo

## Visualizations: the columns of their data

viz-column-label = Etichetta
viz-column-value = Valore
viz-column-part = Parte
viz-column-share = Quota
viz-column-figure = Indicatore
viz-column-change = Variazione
viz-column-item = Elemento
viz-column-weight = Peso
viz-column-event = Evento
viz-column-lane = Corsia
viz-column-start = Inizio
viz-column-end = Fine
viz-column-step = Passo
viz-column-group = Gruppo
viz-column-leads-to = Porta a
viz-column-detail = Dettaglio
viz-column-layer = Livello
viz-column-contains = Contiene

## Visualizations: what a screen reader says of one

viz-arriving = Creazione della visualizzazione in corso
viz-arriving-titled = Creazione di «{ $title }» in corso
viz-pending-titled = Creazione della visualizzazione «{ $title }» in corso
viz-pending = Creazione della visualizzazione in corso
viz-described = Visualizzazione: { $what }
viz-device-phone = schermo di telefono
viz-device-browser = finestra di browser
viz-device-window = finestra
viz-device-tablet = schermo di tablet
viz-arrow-labelled = da { $from } a { $to } ({ $label })
viz-arrow = da { $from } a { $to }

## Visualizations: words in the drawing

viz-total = Totale
viz-no-value = nessun valore
viz-lane-other = Altro
viz-others = Altri { $count }
viz-and-more = { $count ->
    [one] e un altro
   *[other] e altri { $count }
}
viz-mockup-app = app

## Themes: what's wrong with a theme's file, after its name

theme-unreadable = impossibile leggerlo: { $error }
theme-file-unnamed = nel suo nome serve una lettera o una cifra
theme-name-built-in = "{ $id }" è il nome di un tema incluso in Trek: dai un altro nome al file
theme-name-taken = un altro file è già il tema "{ $id }"
theme-none-called = non c’è un tema "{ $id }" a cui passare (lo stile di un plugin c’è solo quando il plugin è attivo)
theme-line = riga { $line }: { $what }
theme-other-format = format = { $format } non è un formato che questo Trek legge (legge format = { $known })
theme-name-length = name deve avere da 1 a 32 caratteri
theme-description-length = description deve avere al massimo 120 caratteri
theme-not-a-colour = { $setting } = "{ $value }" non è un colore: scrivi "#RRGGBB" o "#RRGGBBAA"
theme-pack-not-a-colour = [hiker] pack = "{ $value }" non è un colore
theme-no-such-colour = [{ $table }.kit] "{ $key }" non è uno dei colori del kit (li elenca la skill trek-theme)
theme-out-of-range = { $setting } è { $value }, ma deve andare da { $low } a { $high }
theme-mark-too-long = { $setting } = "{ $mark }": un segno ha da 1 a 3 caratteri
theme-hard-to-read = { $setting } #{ $colour } su window #{ $window } ha un contrasto di { $contrast }:1, ma per leggersi serve almeno { $least }:1
theme-hard-to-read-on-accent = { $setting } #{ $colour } su accent #{ $accent } ha un contrasto di { $contrast }:1, ma serve almeno 3:1
theme-no-such-art = [background] art = "{ $art }" non è una delle opere di Trek (le elenca la skill trek-theme)
theme-art-name = [background] art = "{ $art }": le opere incluse si scrivono "builtin:<name>" o "builtin:<collection>/<name>", con lettere minuscole, cifre e trattini
theme-art-not-built-in = [background] art: un tema incluso usa un’opera inclusa
theme-art-missing = [background] art: non c’è un’immagine in { $path }

## Visualizations: what a drawing left out or had to change

viz-note-showing = { $what ->
    [parts] Parti mostrate: { $shown } su { $total }
    [items] Elementi mostrati: { $shown } su { $total }
    [rows] Righe mostrate: { $shown } su { $total }
    [columns] Colonne mostrate: { $shown } su { $total }
    [figures] Indicatori mostrati: { $shown } su { $total }
    [lines] Linee mostrate: { $shown } su { $total }
    [points] Punti mostrati: { $shown } su { $total }
    [events] Eventi mostrati: { $shown } su { $total }
    [boxes] Riquadri mostrati: { $shown } su { $total }
    [arrows] Frecce mostrate: { $shown } su { $total }
    [layers] Livelli mostrati: { $shown } su { $total }
    [pieces] Parti mostrate: { $shown } su { $total }
    [tabs] Schede mostrate: { $shown } su { $total }
    [entries] Voci mostrate: { $shown } su { $total }
   *[bars] Barre mostrate: { $shown } su { $total }
}
viz-note-showing-in = Elementi mostrati in «{ $name }»: { $shown } su { $total }
viz-note-not-a-number = «{ $name }» non è un numero: «{ $text }»
viz-note-no-value = «{ $name }» non ha un valore
viz-note-no-values = «{ $name }» non ha valori
viz-note-unusable-bars = { $count ->
    [one] Una barra non ha un valore utilizzabile
   *[other] { $count } barre non hanno un valore utilizzabile
}
viz-note-unusable-parts = { $count ->
    [one] Una parte non ha un valore utilizzabile
   *[other] { $count } parti non hanno un valore utilizzabile
}
viz-note-unusable-items = { $count ->
    [one] Un elemento non ha un valore utilizzabile
   *[other] { $count } elementi non hanno un valore utilizzabile
}
viz-note-figures-no-value = { $count ->
    [one] Manca il valore di un indicatore
   *[other] Mancano i valori di { $count } indicatori
}
viz-note-cells-no-value = { $count ->
    [one] Una cella non ha un valore
   *[other] { $count } celle non hanno un valore
}
viz-note-points-no-value = { $count ->
    [one] Un punto non ha un valore
   *[other] { $count } punti non hanno un valore
}
viz-note-lines-no-values = { $count ->
    [one] Una linea non ha valori
   *[other] { $count } linee non hanno valori
}
viz-note-points-no-label = { $count ->
    [one] Un punto non ha l’etichetta x
   *[other] { $count } punti non hanno l’etichetta x
}
viz-note-points-share-place = { $count ->
    [one] Un punto si sovrappone a un altro e non è mostrato
   *[other] { $count } punti si sovrappongono ad altri e non sono mostrati
}
viz-note-short-rows = { $count ->
    [one] Una riga ha meno celle di quante sono le colonne
   *[other] { $count } righe hanno meno celle di quante sono le colonne
}
viz-note-zero = «{ $name }» vale 0, quindi non ha un riquadro
viz-note-zeros = { $count } elementi valgono 0, quindi non hanno un riquadro
viz-note-listed-units = Dati in elenco perché le unità di misura sono diverse
viz-note-listed-times = Dati in elenco perché le unità di tempo sono diverse
viz-note-no-such-kind = Dati in elenco perché il tipo di visualizzazione «{ $name }» non è supportato
viz-note-values = Valori: { $what }
viz-note-trend-not-drawn = Impossibile disegnare l’andamento di «{ $name }»
viz-note-trend-last = L’andamento di «{ $name }» mostra gli ultimi { $count } valori
viz-note-event-no-start = «{ $name }» non ha un inizio, quindi non è mostrato
viz-note-events-no-start = { $count ->
    [one] Un evento non ha un inizio
   *[other] { $count } eventi non hanno un inizio
}
viz-note-lanes = Le sue { $count } corsie non sono mostrate
viz-note-event-off-axis = «{ $name }» non è mostrato: «{ $time }» non è sull’asse
viz-note-events-off-axis = { $count } eventi non sono sull’asse
viz-note-end-first = Per «{ $name }» la fine precede l’inizio
viz-note-same-name = Due riquadri si chiamano «{ $name }»: le frecce portano a «{ $label }»
viz-note-arrow-one-end = Una freccia indica un solo estremo: «{ $name }»
viz-note-arrows-one-end = { $count ->
    [one] Una freccia non indica entrambi gli estremi
   *[other] { $count } frecce non indicano entrambi gli estremi
}
viz-note-to-itself = «{ $name }» porta anche a sé stesso
viz-note-flat = I riquadri annidati troppo in profondità sono disegnati senza livelli
viz-note-no-such-tab = «{ $name }» non è una delle sue schede
viz-note-toggle = «{ $name }» non è né attivo né disattivato: «{ $text }»
viz-note-progress = Una barra di avanzamento non ha una percentuale
viz-note-placeholders = Le immagini di un mockup sono segnaposto
viz-note-beginning = È mostrato solo l’inizio
viz-note-cut-off = Contenuto troncato
viz-note-too-deep = Ciò che è annidato troppo in profondità non è mostrato
viz-note-more-text = Attorno c’era altro testo
viz-note-not-shown = Non mostrati: { $names }
viz-note-name = «{ $name }»
viz-note-more = altri { $count }
viz-note-left-out = Altri { $count } elementi omessi
viz-note-empty = Questo blocco è vuoto
viz-note-no-data = Questo blocco non ha dati
