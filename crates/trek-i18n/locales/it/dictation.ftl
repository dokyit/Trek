## Dictation, wherever Trek runs

dictation-microphone-refused = Per dettare, Trek ha bisogno dell’accesso al microfono.
dictation-speech-refused = Per dettare, Trek ha bisogno del riconoscimento vocale.
dictation-progress = { $done } di { $total } MB
dictation-model = Whisper base (multilingue)
dictation-model-downloading = Il download del modello vocale è in corso. Riprova quando è finito.
dictation-model-not-deleted = Impossibile eliminare il modello vocale: { $error }

## On a Mac

dictation-unbundled = La dettatura funziona solo nell’app Trek completa.
dictation-no-recognizer = Il riconoscimento vocale non è disponibile su questo Mac.
dictation-no-setup = Impossibile preparare la registrazione.
dictation-no-start = Impossibile avviare la registrazione.
dictation-recognizer-silent = Il riconoscimento vocale non ha risposto.
dictation-recognizer-stopped = Il riconoscimento vocale si è interrotto.

## On Windows, and the on-device engine's: why it couldn't start, or stopped

dictation-online-off = La dettatura usa il riconoscimento vocale online di Windows, che è disattivato. Attivalo in Impostazioni › Privacy e sicurezza › Comandi vocali.
dictation-online-managed = La tua organizzazione ha disattivato il riconoscimento vocale online, che serve alla dettatura.
dictation-microphone-off = Windows non permette a Trek di usare il microfono. Attiva l’accesso al microfono per le app desktop in Impostazioni › Privacy e sicurezza › Microfono.
dictation-no-microphone = Non c’è nessun microfono. Collegane uno, oppure sceglilo in Impostazioni › Sistema › Audio.
dictation-microphone-busy = Un’altra app usa il microfono in esclusiva. Chiudila, poi riprova.
dictation-microphone-muted = Il microfono è disattivato in Windows. Riattivalo (con il suo tasto o in Impostazioni › Sistema › Audio › Input), poi riprova.
dictation-offline = Impossibile raggiungere il riconoscimento vocale online di Windows. Controlla la connessione a Internet, poi riprova.
dictation-language-unnamed = Windows non può dettare nella sua lingua di riconoscimento vocale. Scegline un’altra in Impostazioni › Data/ora e lingua › Riconoscimento vocale.
dictation-language = Windows non può dettare in questa lingua: { $language }. Scegli un’altra lingua di riconoscimento vocale in Impostazioni › Data/ora e lingua › Riconoscimento vocale.
dictation-unavailable = Il riconoscimento vocale di Windows non è disponibile su questo PC. Premi Win+H per dettare.
dictation-no-answer = Il riconoscimento vocale di Windows non ha risposto. Riprova tra un momento.
dictation-unclear = L’audio del microfono era troppo disturbato perché Windows lo capisse.
dictation-ended-unexplained = Il riconoscimento vocale di Windows si è interrotto senza dire perché.
dictation-code = Riconoscimento vocale di Windows non riuscito (errore { $code }).
dictation-model-offline = La dettatura funziona su questo PC, ma prima va scaricato il suo modello vocale ({ $size }) e Trek non è riuscito a raggiungere Internet. Connettiti, poi riprova.
dictation-model-stopped = Il download del modello vocale si è interrotto ({ $why }). Riprova: riparte da dove si è fermato.
dictation-model-corrupt = Il modello vocale non è stato scaricato correttamente, quindi è stato eliminato. Riprova per scaricarlo da capo.
dictation-no-room = Su questo PC non c’è spazio per il modello vocale della dettatura ({ $size }). Libera un po’ di spazio, poi riprova.
dictation-model-unusable = Trek non è riuscito a caricare il suo modello vocale, quindi lo ha eliminato. Riprova per scaricarlo da capo.
dictation-no-folder = La dettatura non ha una cartella in cui tenere il suo modello vocale.
dictation-not-transcribed = La dettatura non è riuscita a trasformare la registrazione in testo ({ $why }).
dictation-unmade = Trek ti ha sentito, ma non è riuscito a capire le parole. Riprova.
dictation-cant-run = Il processore di questo PC non può eseguire la dettatura di Trek, che richiede AVX2. Premi Win+H per dettare con la digitazione vocale di Windows.
dictation-not-agreed = Alla dettatura serve prima il suo modello vocale ({ $size }). Fai clic sul microfono nella casella del messaggio per scaricarlo.
dictation-no-sound = Il servizio audio non risponde. Riprova tra un momento.

## Why the speech model's download stopped

dictation-model-status = il server ha risposto { $status }
dictation-model-dropped = la connessione è caduta
dictation-model-not-saved = impossibile salvarlo: { $error }
dictation-model-not-yet = non è ancora stato scaricato

## On Linux

dictation-linux-microphone-off = Il server audio non permette a Trek di usare il microfono. Consentilo nelle impostazioni di privacy o dell’audio del tuo desktop, poi riprova.
dictation-linux-no-microphone = Non c’è nessun microfono. Collegane uno, oppure sceglilo nelle impostazioni dell’audio del tuo desktop.
dictation-linux-microphone-muted = Il microfono è disattivato. Riattivalo (con il suo tasto o nelle impostazioni dell’audio del tuo desktop), poi riprova.
dictation-linux-no-sound = Trek registra tramite PipeWire o PulseAudio, e nessuno dei due risponde. Con PipeWire, installa pipewire-pulse, poi riprova.
dictation-linux-model-offline = La dettatura funziona su questo computer, ma prima va scaricato il suo modello vocale ({ $size }) e Trek non è riuscito a raggiungere Internet. Connettiti, poi riprova.
dictation-linux-no-room = Su questo computer non c’è spazio per il modello vocale della dettatura ({ $size }). Libera un po’ di spazio, poi riprova.
dictation-linux-cant-run = Il processore di questo computer non può eseguire la dettatura di Trek, che richiede AVX2.
dictation-linux-code = Impossibile registrare dal microfono (errore { $code } del server audio).
dictation-linux-no-answer = Il microfono non ha risposto. Riprova tra un momento.
dictation-linux-none = Trek non può usare la dettatura su questo computer
