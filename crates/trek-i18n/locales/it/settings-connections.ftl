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
passwords-never-asks = questo computer risponde sì senza chiedere, quindi Trek non può sapere se sei tu.
passwords-no-agent = nel desktop non è attivo nulla che possa chiederti la password (un agente polkit, che quasi tutti i desktop avviano da soli).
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
