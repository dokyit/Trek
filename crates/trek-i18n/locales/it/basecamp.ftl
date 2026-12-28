## Basecamp: the range and what runs now

basecamp-week = Settimana
basecamp-month = Mese
basecamp-all = Tutto
basecamp-days-to = –
basecamp-day-weekday = { $weekday } { $day } { $month }
basecamp-day-year = { $day } { $month } { $year }
basecamp-none-running = Nessun agente al lavoro
basecamp-running-now = { $count } al lavoro adesso
basecamp-needs-none = Niente richiede il tuo intervento
basecamp-needs-count = { $count ->
    [one] 1 richiede il tuo intervento
   *[other] { $count } richiedono il tuo intervento
}
basecamp-needs-nothing = Niente è in attesa di te.
basecamp-review = Da rivedere

## Counts

basecamp-count-threads = { $count } thread
basecamp-count-turns = { $count ->
    [one] 1 turno
   *[other] { $count } turni
}
basecamp-count-days = { $count ->
    [one] 1 giorno
   *[other] { $count } giorni
}
basecamp-count-prompts = { $count } prompt
basecamp-count-calls = { $count ->
    [one] 1 chiamata
   *[other] { $count } chiamate
}

## The range, after a figure's name

basecamp-during-today = oggi
basecamp-during-week = questa settimana
basecamp-during-month = questo mese
basecamp-during-all = finora
basecamp-during-custom = in questi giorni
basecamp-figure-when = { $figure } · { $when }

## The range's totals, and the same figures in the tables

basecamp-turns = Turni
basecamp-tokens = Token
basecamp-api-cost = Costo API
basecamp-failures = Errori
basecamp-agent-time = Tempo agenti
basecamp-failed-turns = Turni non riusciti
basecamp-tokens-tip = Token di input, output e cache, come indicati dagli agenti. { $note }
basecamp-tokens-partial = Da { $reported } thread su { $threads }
basecamp-tokens-from-cache = { $tokens } dalla cache
basecamp-tokens-read-from-cache = { $tokens } letti dalla cache
basecamp-tokens-reported = Come indicati dagli agenti
basecamp-tokens-unpriced = { $tokens } token senza prezzo
basecamp-tokens-threads = { $reported } thread su { $threads }
basecamp-failure-rate = { $percent }% dei turni
basecamp-failure-rate-under = Meno dello 0,1% dei turni

## The chart

basecamp-over-time = Nel tempo
basecamp-others = Altri
basecamp-per = { $metric } per { $step }
basecamp-step-hour = ora
basecamp-step-day = giorno
basecamp-step-week = settimana
basecamp-step-weeks = { $count } settimane
basecamp-week-of = Settimana da lunedì { $date }
basecamp-weekday-date = { $weekday } { $date }
basecamp-month-year = { $month } { $year }
basecamp-hour = { $hour }:00
basecamp-noon = 12:00

## The other machines

basecamp-machine-running = { $count } al lavoro
basecamp-machine-tip = I suoi dati restano su quel computer: apri lì il suo Basecamp

## The longest and costliest threads

basecamp-top-time = Thread più lunghi
basecamp-top-cost = Thread più costosi

## How the work went

basecamp-work = Com’è andato il lavoro
basecamp-finished = Completati
basecamp-failed = Non riusciti
basecamp-stopped = Fermati
basecamp-finished-turns = Turni completati
basecamp-stopped-turns = Turni fermati
basecamp-average-turn = Turno medio
basecamp-longest-turn = Turno più lungo
basecamp-longest-turn-tip = Apre il suo thread
basecamp-files = File modificati
basecamp-lines = Righe modificate
basecamp-files-tip = File toccati dalle modifiche degli agenti nei thread di Trek, con le righe aggiunte e rimosse
basecamp-prs-merged = { $count ->
    [one] 1 merge
   *[other] { $count } merge
}
basecamp-prs-opened = Pull request aperte
basecamp-prs-tip = Aperte dalle schede delle pull request di Trek, con quanti merge sono stati eseguiti
basecamp-tool-calls = Chiamate ai tool
basecamp-tool-calls-short = { $calls } · { $failed ->
    [one] 1 non riuscita
   *[other] { $failed } non riuscite
} · { $denied ->
    [one] 1 negata
   *[other] { $denied } negate
}
basecamp-tool-commands = Comandi
basecamp-tool-edits = Modifiche
basecamp-tool-reads = Letture
basecamp-tool-searches = Ricerche
basecamp-tool-web = Web
basecamp-tool-other = Altri tool

## The user and the agents

basecamp-together = Tu e i tuoi agenti
basecamp-waited = In attesa di te
basecamp-waited-median = mediana di { $count ->
    [one] 1 richiesta
   *[other] { $count } richieste
}
basecamp-waited-tip = Da quando un agente chiede qualcosa (un’approvazione, una domanda, un piano, un segreto) alla tua risposta
basecamp-waited-average = Attesa media
basecamp-longest = massimo { $time }
basecamp-approvals-note = { $allowed ->
    [one] 1 consentita
   *[other] { $allowed } consentite
} · { $denied ->
    [one] 1 negata
   *[other] { $denied } negate
}
basecamp-streak = Giorni di fila
basecamp-streak-title = I tuoi giorni di fila
basecamp-streak-tip = Giorni consecutivi con un prompt o un turno
basecamp-active-days = Giorni attivi
basecamp-heat = Quando lavori

## Plans and the cache

basecamp-plans = Piani e limiti
basecamp-plan-used = { $percent }% utilizzato
basecamp-plan-used-resets = { $percent }% utilizzato · si azzera { $when }
basecamp-plans-none = Nessun piano con accesso effettuato ha ancora comunicato i suoi limiti (Claude Code e Codex lo fanno dopo il primo utilizzo).
basecamp-cache = Letti dalla cache
basecamp-cache-reads = Letture dalla cache
basecamp-cache-tip = Le letture dalla cache costano una frazione dell’input nuovo: una quota alta significa lavoro economico

## The threads behind a figure

basecamp-finding = Ricerca dei thread in corso…
basecamp-no-threads = Nessun thread.
basecamp-no-reason = Motivo non registrato

## Nothing to show

basecamp-not-read = Impossibile leggere la cronologia: { $why }
basecamp-empty-today = Nessuna attività oggi.
basecamp-empty-week = Nessuna attività questa settimana.
basecamp-empty-month = Nessuna attività questo mese.
basecamp-empty-all = Ancora nessuna attività.
basecamp-empty-custom = Nessuna attività in questi giorni.

## What a thread waits for

basecamp-waiting-approval = Approvazione
basecamp-waiting-secret = Segreto
basecamp-paused-offline = Offline · riprova al ritorno della connessione
basecamp-paused-until = In pausa fino all’azzeramento ({ $time })
basecamp-paused-reset = Limite azzerato, pronto a riprendere
basecamp-paused = In pausa per il limite
