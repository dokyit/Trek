## A toast's button

toast-not-now = Non ora
toast-maintain = Esegui manutenzione
toast-move-trek = Sposta Trek
toast-remove-old-copy = Rimuovi la vecchia copia
toast-open-thread = Apri thread
toast-manage = Gestisci
toast-open-settings = Apri Impostazioni
toast-when-they-finish = Quando finiscono
toast-undo = Annulla

## The title bar

window-editor = Editor
window-agents-tip = Agenti (⌥⌘E)
window-editor-tip = Editor (⌥⌘E)
window-editor-close-tip = Chiudi ({ $keys })
window-go-to = Vai a un file o a un comando…
window-primary-bar-tip = Sidebar principale (⌘B)
window-panel-tip = Pannello (⌘J)
window-ai-bar-tip = Sidebar AI (⌥⌘B)

## Closing it with files not saved

window-save-file = Vuoi salvare le modifiche a { $file }?
window-save-files = Vuoi salvare le modifiche a { $count } file?
window-save-not = Non salvare
window-save-all = Salva tutto
window-save-note = Se non le salvi, le modifiche andranno perse.

## The editor beside the thread

window-format-nothing = Apri un file per formattarlo

window-quit = Esci
window-plugin-page = Pagina
window-settle-tip = Segna come concluso (⌘E)
window-sidebar-tip = Mostra o nascondi la sidebar (⌘B)
window-tools-tip = Pannello dei tool (⌘J)
## A database that can't be opened

window-database-detail =
    { $error }

    Ciò che fai ora non verrà salvato. Esci, chiudi ogni altra copia di Trek e riaprilo. Se ancora non riesce ad aprirlo, il file potrebbe essere danneggiato: è { $file }. Se lo sposti altrove, Trek riparte con uno nuovo e vuoto, e il vecchio resta per provare a recuperare i tuoi thread.
window-database-title = Trek non ha potuto aprire il suo database
window-continue-unsaved = Continua senza salvare
## Closing it with work under way

window-keep-working = Continua a lavorare
window-updating-title = Un agente è in aggiornamento
window-updating = Trek sta aggiornando un agente.
window-working-title = { $count ->
    [one] Un agente è ancora al lavoro
   *[other] Alcuni agenti sono ancora al lavoro
}
window-working-one = Un agente sta lavorando a «{ $thread }».
window-working-two = Alcuni agenti stanno lavorando a «{ $first }» e «{ $second }».
window-working-more = Alcuni agenti stanno lavorando a «{ $first }», «{ $second }» e { $count ->
    [one] un altro thread
   *[other] altri { $count } thread
}.
window-working-detail = { $work } Trek può { $count ->
    [one] lasciarlo
   *[other] lasciarli
} continuare a finestre chiuse e uscire quando { $count ->
    [one] ha
   *[other] hanno
} finito. Se intanto riapri Trek, la finestra torna. Se esci ora, { $count ->
    [one] si ferma
   *[other] si fermano
}.
window-tray-title = Trek è ancora in esecuzione
window-tray-note = È nell’area di notifica, dietro la freccia ^ se Windows ha nascosto l’icona. Fai clic sull’icona per riaprire Trek, o clic destro per uscire. Puoi cambiarlo in Impostazioni › { settings-page-general }.
## Two threads side by side

window-split-narrow = Allarga la finestra per vederli entrambi
window-split-close-tip = Chiudi riquadro (⌘W)
window-split-here = Apri qui
window-split-no-thread = Prima apri un thread, poi affiancane un altro
