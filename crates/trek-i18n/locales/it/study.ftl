## Kinds of session

study-kind-learn = Impara
study-kind-practice = Esercitati
study-kind-quiz = Quiz
study-kind-solve = Risolvi
study-kind-research = Ricerca
study-kind-read = Leggi
study-kind-book = Libro
study-kind-lesson = Lezione

## Study's pages

study-back = Torna a { mark-study }
study-back-tip = Torna a { mark-study } (Esc)
study-learn-more = Approfondisci
study-count-ideas = { $count ->
    [one] 1 idea
   *[other] { $count } idee
}
study-count-links = { $count ->
    [one] 1 collegamento
   *[other] { $count } collegamenti
}
study-count-cards = { $count ->
    [one] 1 carta
   *[other] { $count } carte
}
study-count-practised = { $count ->
    [one] 1 esercizio svolto
   *[other] { $count } esercizi svolti
}
study-count-due = { $count } da ripassare
study-count-learning = { $count } in apprendimento
study-count-new = { $count ->
    [one] 1 nuova
   *[other] { $count } nuove
}
study-count-missed = { $count ->
    [one] 1 risposta errata
   *[other] { $count } risposte errate
}
study-interval-months = { $count ->
    [one] 1 mese
   *[other] { $count } mesi
}
study-interval-years = { $count ->
    [one] 1 anno
   *[other] { $count } anni
}
study-interval-years-tenths = { $years },{ $tenths } anni
study-card-question = D
study-card-answer = R

## A map

study-mark-new = Nuova
study-mark-learning = In apprendimento
study-mark-solid = Consolidata
study-mark-due = Da ripassare
study-mark-bare = Senza carte
study-map-practise = Esercitati
study-map-practise-count = { $count ->
    [one] Esercitati su 1 idea
   *[other] Esercitati su { $count } idee
}
study-map-practise-tip = Esercizi su questa mappa o sulle idee che selezioni
study-map-pick-idea = Esercitati su questa
study-map-open-file = Apri il file della mappa
study-map-legend-how = Fai clic su un’idea per vedere su cosa si basa. Selezionane alcune per esercitarti.
study-map-empty = La mappa è ancora vuota. Avvia una sessione «{ study-kind-learn }» per aggiungere le idee man mano che le studi.
study-memory-solid = Consolidata · { $percent }% di probabilità di ricordarla ora
study-memory-due = Da ripassare
study-memory-learning = In apprendimento: torna tra pochi minuti
study-memory-new = Ha carte mai ripassate
study-memory-none = Ancora nessuna carta di ripasso
study-idea-rests-on = Si basa su
study-idea-leads-to = Porta a
study-idea-cards = Carte di ripasso
study-idea-practice = Esercizi
study-idea-taught-in = Insegnata in
study-idea-practise = Esercitati su questa
study-outcome-solved = risolto
study-outcome-hints = risolto con suggerimenti
study-outcome-moved-on = saltato
study-outcome-gave-up = abbandonato
study-outcome-not-yet = non ancora
study-attempt-hint = suggerimento R{ $rung }

## A book

study-book-progress = { $read } di { $total } capitoli letti
study-book-ask = Fai una domanda sul capitolo
study-book-open-folder = Apri la cartella del libro
study-book-chapter-unwritten = Capitolo ancora da scrivere. Chiedi al tutor di scriverlo nella sessione del libro
study-book-empty = Non c’è ancora nessun capitolo. La sessione «{ study-kind-book }» li scrive uno alla volta.
study-book-read-next = Letto · capitolo successivo
study-book-mark-read = Segna come letto
study-book-next = Capitolo successivo
study-book-missing = Questo libro non è più nella cartella di studio.
study-book-cards-note = { $count ->
    [one] 1 carta · fai clic per girarla
   *[other] { $count } carte · fai clic su una per girarla
}

## Review

study-review = Ripasso
study-review-of = Ripasso · { $deck }
study-review-start = Ripassa
study-review-place = { $place } di { $total }
study-review-none-left = Per oggi non resta nulla
study-review-menu = Impostazioni del ripasso ed esportazione
study-review-remember = Percentuale di carte da ricordare
study-review-fewer = { $percent }% (meno ripassi)
study-review-more = { $percent }% (più ripassi)
study-review-new-per-day = { $count ->
    [one] 1 carta nuova al giorno per mappa
   *[other] { $count } carte nuove al giorno per mappa
}
study-review-a-day = { $count } al giorno
study-review-export = Esporta in Anki…
study-review-card-new = { $card } · nuova
study-rate-again = Ripeti
study-rate-hard = Difficile
study-rate-good = Bene
study-rate-easy = Facile
study-review-show-answer = Mostra risposta
study-review-space = Spazio
study-option-true = Vero
study-option-false = Falso
study-review-missed = Sbagliata in un quiz · { $topic }
study-review-right = Questa volta è giusta.
study-review-wrong = Risposta errata. Riprova tra dieci minuti.
study-review-next = Avanti
study-review-nothing = Niente da ripassare per ora
study-review-finished = Per ora è tutto
study-review-nothing-note = Le carte vengono dalle tue mappe: il tutor ne scrive alcune per ogni idea che insegna e Trek te le ripropone poco prima che tu le dimentichi.
study-review-finished-note = { $count ->
    [one] 1 carta ripassata. Tornerà poco prima che tu la dimentichi.
   *[other] { $count } carte ripassate. Ognuna tornerà poco prima che tu la dimentichi.
}
study-export-none = Ancora nessuna carta da esportare
study-exported = { $count ->
    [one] 1 carta salvata per Anki: in Anki scegli File › Importa
   *[other] { $count } carte salvate per Anki: in Anki scegli File › Importa
}
study-export-failed = Impossibile salvare le carte: { $error }

## Study's home

study-tab-maps = Mappe
study-tab-sessions = Sessioni
study-tab-notebook = Quaderno
study-tab-books = Libri
study-tab-plan = Piano
study-tab-progress = Progressi
study-learner-switch-failed = Impossibile cambiare studente: { $error }
study-learner-name = Nome dello studente
study-learner-add-failed = Impossibile aggiungere { $name }: { $error }
study-learners = Studenti
study-learners-tip = Chi studia: ogni studente ha una propria cartella di studio
study-learner-add = Aggiungi studente…
study-learner-about = Informazioni su { $name }
study-folder = Cartella di studio
study-folder-tip = Le tue mappe, il quaderno, i libri, le note su di te e le fonti da cui imparare
study-add-files = File o cartelle
study-add-files-tip = Appunti, PDF, foto, fogli di esercizi o un’intera cartella. I link puoi metterli nel testo.
study-add-note = Una nota
study-add-note-tip = Dai al tutor una delle tue note di Trek
study-talk = A voce
study-talk-tip = Detta il testo da inserire nella casella qui sopra
study-file-note = Nota di Trek
study-files-title = Dalla tua cartella di studio
study-files-included = { $count ->
    [one] 1 incluso
   *[other] { $count } inclusi
}
study-files-more = { $count ->
    [one] Mostrane un altro
   *[other] Mostra altri { $count }
}
study-files-fewer = Mostra meno
study-count-retry = { $count } da riprovare
study-review-done-until = Tutto fatto · altre carte tra { $time }
study-review-done-today = Tutto fatto per oggi
study-review-due-label = oggi
study-review-why = Ripassa ciò che hai imparato, poco prima di dimenticarlo
study-continue-on-map = { $count ->
    [one] 1 idea sulla tua mappa
   *[other] { $count } idee sulla tua mappa
}
study-continue = Continua
study-today = Oggi
study-today-plan = In programma oggi: { $tasks }

## Its maps

study-maps-empty = Ogni sessione «{ study-kind-learn }» lascia una mappa di ciò che hai imparato: le idee, su cosa si basa ognuna e le carte per ricordarle. Le mappe compaiono qui.
study-map-notes = Crea mappa dalle note
study-map-notes-tip = Una sessione «{ study-kind-learn }» che trasforma in mappa le note e i file che hai selezionato
study-map-notes-none = Prima seleziona le note o i file da trasformare in mappa, sotto la casella di testo qui sopra.
study-maps-how = Apri una mappa per vedere i collegamenti tra le idee. Selezionala per usarla come punto di partenza della prossima sessione.
study-count-solid = { $count ->
    [one] 1 consolidata
   *[other] { $count } consolidate
}
study-map-use = Basa la prossima sessione su questa mappa
study-map-open = Apri la mappa

## Its sessions, notebook and books

study-sessions-empty = Ogni sessione si apre come thread nella sidebar e compare in questo elenco.
study-notebook-empty = Qui si raccolgono i riepiloghi delle sessioni, i resoconti delle ricerche, gli svolgimenti e le risposte che conservi («{ answer-save-note }» sotto una risposta di una sessione).
study-notebook-all = Tutto
study-entry-summary = Riepilogo
study-entry-ideas = Idee
study-entry-solve = Svolgimento
study-entry-saved = Salvato
study-entry-video = Videolezione
study-podcast = Podcast
study-book-write = Scrivi un libro
study-books-empty = Una sessione «{ study-kind-book }» scrive un libro per te, un capitolo alla volta, con quiz, carte di ripasso e dimostrazioni da seguire. Di’ cosa deve insegnare e a chi si rivolge.
study-book-read-count = Letti { $read } di { $total }

## The study plan

study-plan-add = Nuova attività, ad esempio un test entro venerdì
study-plan-add-failed = Impossibile aggiungere l’attività al piano: { $error }
study-plan-todo = Da fare
study-plan-doing = In corso
study-plan-done = Fatto
study-plan-reviews-due = { $count ->
    [one] 1 carta da ripassare
   *[other] { $count } carte da ripassare
}
study-plan-day-empty = Niente in programma
study-plan-calendar = Aggiungi al calendario
study-plan-calendar-tip = Crea e apri un file di calendario con il piano e le date dei ripassi
study-plan-calendar-failed = Impossibile creare il file di calendario: { $error }
study-plan-calendar-how = Prossime due settimane · i punti sono attività, i numeri carte da ripassare
study-plan-by = entro { $date }
study-plan-date = { $weekday } { $day } { $month }
study-plan-move = Sposta in «{ $column }»

## Progress

study-progress-streak = Giorni di fila
study-progress-week = Ripassi questa settimana
study-progress-month = Sessioni questo mese
study-progress-solid = Idee consolidate
study-report = Resoconto dei progressi
study-report-tip = Riepilogo per genitori e insegnanti con argomenti studiati, competenze acquisite e prossimi passi
study-report-failed = Impossibile creare il resoconto: { $error }
study-about = Su di te
study-about-tip = Cosa sa di te il tutor: obiettivi, formazione, come impari e una riga per ogni sessione
study-progress-activity = Dodici settimane: sessioni, ripassi ed esercizi di ogni giorno
study-progress-maps = Quanto è consolidata ogni mappa
study-count-no-cards = { $count ->
    [one] 1 idea, ancora senza carte
   *[other] { $count } idee, ancora senza carte
}

## Before a first session

study-first-time = «{ study-kind-learn }» parte da ciò che sai già. «{ study-kind-practice }» e «{ study-kind-quiz }» lo mettono alla prova. «{ study-kind-solve }», «{ study-kind-research }», «{ study-kind-read }», «{ study-kind-book }» e «{ study-kind-lesson }» creano materiale da cui imparare. Ogni sessione si apre come thread nella sidebar e lascia una mappa di ciò che hai imparato, con carte da ripassare per non dimenticarlo.
study-cards-off = Le schede interattive necessarie per le domande di { mark-study } sono disattivate.
study-cards-turn-on = Attiva { settings-general-artifacts }
study-no-agent = Per studiare serve un agente che possa leggere i file, ma non hai effettuato l’accesso a nessuno.
study-agents-open = Apri le impostazioni degli agenti

## A session's options

study-count-questions = { $count ->
    [one] 1 domanda
   *[other] { $count } domande
}
study-difficulty-any = Qualsiasi difficoltà
study-difficulty-easy = Facile
study-difficulty-medium = Media difficoltà
study-difficulty-hard = Difficile
study-type-choice = Scelta multipla
study-type-truefalse = Vero o falso
study-type-fill = Completamento
study-type-short = Risposta breve
study-type-code = Codice
study-type-written = Risposta estesa
study-types-mixed = Tipi misti
study-types-count = { $count ->
    [one] 1 tipo
   *[other] { $count } tipi
}
study-option-mimic = Come una prova precedente
study-option-mimic-tip = Allega una prova precedente per ottenere domande simili. Ogni domanda indica a quale si ispira
study-option-ideas = Idee
study-option-ideas-tip = Nuove idee da approfondire, ognuna con il motivo per cui ne vale la pena, invece di un resoconto
study-option-deep = Più a fondo
study-option-deep-tip = Più sottoargomenti e più fonti, quindi serve più tempo
study-option-pages = Una pagina per idea
study-option-pages-tip = Una pagina interattiva per ogni idea, oltre alla conversazione
study-lesson-video = Video
study-lesson-video-narrated = Video narrato
study-lesson-podcast-voices = Podcast a due voci
study-chapters-any = Capitoli: li propone il tutor
study-count-chapters = { $count ->
    [one] 1 capitolo
   *[other] { $count } capitoli
}

## In a session's thread

answer-save-note = Salva nel quaderno
study-trail-planned = { $count ->
    [one] 1 passo previsto
   *[other] { $count } passi previsti
}
study-trail-step = Passo { $step } di { $total } · { $label }
study-trail-step-unnamed = Passo { $step } di { $total }
study-intro-learn-on = { study-kind-learn } · continua da { $map }
study-intro-on = { $kind } · su { $map }
study-intro-easy = facile
study-intro-medium = media difficoltà
study-intro-hard = difficile
study-intro-choice = scelta multipla
study-intro-truefalse = vero o falso
study-intro-fill = completamento
study-intro-short = risposta breve
study-intro-code = codice
study-intro-written = risposta estesa
study-intro-mimic = come la prova allegata
study-intro-ideas = idee di ricerca, non un resoconto
study-intro-deep = a fondo
study-intro-pages = una pagina per ogni idea
study-intro-audio = un podcast, non un video
study-sent-answer = Risposta
study-sent-result = Esito
study-sent-confidence = Sicurezza
study-sent-status = Stato
study-sent-asking = Richiesta
study-sent-working = Svolgimento

## Starting a session, and keeping an answer

study-say-what = Scrivi cosa vuoi studiare.
study-needs-artifacts = Per rispondere alle domande di { mark-study } nelle schede interattive, attiva «{ settings-general-artifacts }» in Impostazioni › { settings-page-general }.
study-needs-agent = Per studiare serve un agente che possa leggere i file. Accedi a uno in Impostazioni › { settings-page-agents }.
study-sources-failed = Impossibile aggiungere { $files } alle fonti della sessione.
study-saved = Salvato nel tuo quaderno: { $title }
study-save-failed = Impossibile salvarlo nel quaderno: { $error }

## The progress report, a page for a parent or teacher

study-report-title = Progressi nello studio
study-report-title-of = Progressi nello studio · { $learner }
study-report-date = { $day } { $month ->
    [1] gennaio
    [2] febbraio
    [3] marzo
    [4] aprile
    [5] maggio
    [6] giugno
    [7] luglio
    [8] agosto
    [9] settembre
    [10] ottobre
    [11] novembre
   *[12] dicembre
} { $year }
study-report-streak = { $count ->
    [one] giorno di fila
   *[other] giorni di fila
}
study-report-sessions = sessioni in 12 settimane
study-report-reviews = ripassi in 12 settimane
study-report-due-today = carte da ripassare oggi
study-report-missed = domande da riprovare
study-report-weeks = Ultime 12 settimane
study-report-heat = Studio di ogni giorno, ultime 12 settimane
study-report-day = { $date }: sessioni { $sessions }, ripassi { $reviews }, esercizi { $practised }
study-report-less = Meno
study-report-more = Più
study-report-topics = Argomenti
study-report-no-topics = Ancora nessun argomento.
study-report-topic = Argomento
study-report-ideas = Idee
study-report-solid = Consolidate
study-report-practised = Esercizi
study-report-last = Ultimo studio
study-report-and-more = { $count ->
    [one] e un’altra
   *[other] e altre { $count }
}
study-report-recent = Sessioni recenti
study-report-no-sessions = Ancora nessuna sessione.
study-report-when = Data
study-report-kind = Tipo
study-report-made = Creato da Trek dalla cartella di studio. Carte pronte per il ripasso: { $learning } in apprendimento, { $due } da ripassare, { $new } nuove.

## A question card, in a session or a book

study-question-guessing = Ho risposto a caso
study-question-unsure = Ho molti dubbi
study-question-fairly-sure = Ho pochi dubbi
study-question-sure = Non ho dubbi
study-question-your-code = Il tuo codice
study-question-your-answer = La tua risposta
study-question-your-working = Il tuo svolgimento
study-question-your-prediction = La tua previsione
study-question-your-thinking = Il tuo ragionamento
study-question-fill = completa lo spazio vuoto
study-question-few-lines = qualche riga
study-question-write-code = Scrivi qui il tuo codice
study-question-in-pieces = invialo un pezzo alla volta
study-question-optional = facoltativo · anche in forma di appunti
study-question-messy = anche in forma di appunti
study-question-ask-problem = Cosa noti? Cosa hai provato? Dove ti blocchi?
study-question-ask-predict = Quale pensi che sia la prossima mossa, e perché?
study-question-ask-why = Perché questa risposta? Che cosa ti ha fatto dubitare?
study-question-ask-written = Scrivi la risposta e il ragionamento che hai seguito.
study-question-ask-thinking = Pensa ad alta voce: che cosa ti viene in mente, su che cosa hai dubbi.
study-question-stop-dictating = Interrompi la dettatura
study-question-no-dictation = Impossibile avviare la dettatura: fai di nuovo clic sul microfono.
study-question-how-sure = Con quanta sicurezza rispondi?
study-question-the-answer = La risposta
study-question-why = Perché
study-question-solution = Soluzione di riferimento
study-question-dont-know = Non lo so
study-question-in-thinking = (nel mio ragionamento)
study-question-not-given = sicurezza non indicata
study-question-think-solved = Credo di averlo risolto
study-question-sent-code = il tuo codice
study-question-answered-here = Risposta data qui, non inviata
study-question-answered = Risposta data
study-question-sent = Inviato
study-question-sent-once = Inviato · continua pure
study-question-sent-times = Inviato { $count } volte · continua pure
study-question-not-sent = Impossibile inviare: copia il tuo svolgimento nel composer.
study-question-in-session = Rispondi in una sessione
study-question-hint = Suggerimento
study-question-send-working = Invia svolgimento
study-question-give-up = Abbandona
study-question-solved = Risolto
study-question-answer = Rispondi
