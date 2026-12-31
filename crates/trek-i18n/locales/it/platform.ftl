## The file manager

platform-file-manager = { -os.kind ->
    [mac] Finder
    [windows] Esplora file
   *[other] Gestore file
}
platform-show-in-file-manager = { -os.kind ->
    [mac] Mostra nel Finder
    [windows] Mostra in Esplora file
   *[other] Mostra nel gestore file
}
platform-show-folder-in-file-manager = { -os.kind ->
    [mac] Mostra cartella nel Finder
    [windows] Mostra cartella in Esplora file
   *[other] Mostra cartella nel gestore file
}
platform-reveal-in-file-manager = { -os.kind ->
    [mac] Mostra nel Finder
    [windows] Mostra in Esplora file
   *[other] Mostra nel gestore file
}
platform-trash = Cestino
platform-open-in-viewer = { -os.kind ->
    [mac] Apri in Anteprima
    [windows] Apri nell’app predefinita
   *[other] Apri nell’app predefinita
}

## The app itself

platform-quit = Esci da Trek
platform-badge = { -os.kind ->
    [mac] Badge nel Dock
    [windows] Badge sulla barra delle applicazioni
   *[other] Badge nel launcher
}
platform-badge-note = { -os.kind ->
    [mac] Numero di thread che richiedono il tuo intervento, sull’icona di Trek nel Dock.
    [windows] Numero di thread che richiedono il tuo intervento, sul pulsante di Trek nella barra delle applicazioni.
   *[other] Numero di thread che richiedono il tuo intervento, sull’icona di Trek nel launcher, se il desktop lo mostra (il Dock di Ubuntu, il gestore dei processi di KDE).
}
platform-app-icon-note = { -os.kind ->
    [mac] Compare nel Dock mentre Trek è in esecuzione. Quando Trek è chiuso, il Finder e il Dock mostrano Night.
    [windows] Compare sulla barra delle applicazioni e in Alt+Tab mentre Trek è in esecuzione. Il file di Trek e i suoi collegamenti mostrano sempre Night.
   *[other] Compare nel selettore delle app e nell’elenco delle finestre mentre Trek è in esecuzione. Il launcher mostra sempre Night.
}
platform-tray = { -os.kind ->
    [mac] Icona nella barra dei menu
    [windows] Icona nell’area di notifica
   *[other] Icona nell’area di notifica
}
platform-banners-off = { -os.kind ->
    [mac] Le notifiche di Trek sono disattivate in macOS e non compaiono. I suoni restano attivi. Attivale in Impostazioni di Sistema › Notifiche.
    [windows] Le notifiche di Trek sono disattivate in Windows e non compaiono. I suoni restano attivi. Attivale in Impostazioni › Sistema › Notifiche.
   *[other] Le notifiche di Trek sono disattivate nel desktop, oppure manca un servizio di notifica, e non compaiono. I suoni restano attivi. Attivale nelle impostazioni di notifica del desktop.
}

## Appearance

platform-match-theme = { -os.kind ->
    [mac] Come macOS
    [windows] Come Windows
   *[other] Come il sistema
}
platform-glass-note = { -os.kind ->
    [mac] La scrivania traspare sfocata dalla finestra, sotto pannelli traslucidi. L’effetto si disattiva quando macOS riduce la trasparenza.
    [windows] Il desktop e le finestre retrostanti traspaiono dalle sidebar e dalla barra del titolo, sfocati o, su «{ settings-glass-clear }», così come sono. Da metà di «{ settings-glass-frost }» in su il testo resta leggibile su qualsiasi sfondo. Richiede Windows 11 22H2 o versioni successive e si disattiva senza gli effetti di trasparenza o con un tema a contrasto.
   *[other] Il desktop traspare dalla finestra, sotto pannelli traslucidi, se l’ambiente grafico compone le finestre (KDE lo sfoca anche). Senza un compositor lascialo disattivato, altrimenti lo sfondo diventa nero.
}

## Keys and permissions

platform-api-keys-note = { -os.kind ->
    [mac] Conservate nel Portachiavi del Mac. Trek usa anche le chiavi della tua shell.
    [windows] Conservate in Gestione credenziali di Windows. Trek usa anche le chiavi della tua shell.
   *[other] Conservate nel portachiavi del desktop (GNOME Keyring o KWallet). Trek usa anche le chiavi della tua shell.
}

## Tools

platform-package-manager = { -os.kind ->
    [mac] Homebrew
    [windows] WinGet
   *[other] il gestore di pacchetti
}
-local-servers = { -os.kind ->
    [mac] Ollama, LM Studio e llama.cpp o MLX
    [windows] Ollama, LM Studio e llama.cpp
   *[other] Ollama, LM Studio e llama.cpp
}
platform-browser-unavailable = { -os.kind ->
    [mac] Il browser integrato non è disponibile su questo sistema.
    [windows] Il browser integrato richiede Microsoft Edge WebView2, che non si è avviato su questo PC.
   *[other] Il browser integrato richiede WebKitGTK e un display X11 (Xwayland in una sessione Wayland). Qui Trek non è riuscito ad avviarli.
}
platform-video-watcher-note = { -os.kind ->
    [mac] Gli agenti possono analizzare un video da un file o da un link: ricevono i fotogrammi e la trascrizione dell’audio, e tu vedi un player con gli stessi fotogrammi. Per i link di YouTube e X serve yt-dlp. Se mancano, Trek scarica ffmpeg e yt-dlp al primo utilizzo. La trascrizione usa whisper, se installato, altrimenti il riconoscimento vocale del Mac. Vale per le nuove sessioni.
    [windows] Gli agenti possono analizzare un video da un file o da un link: ricevono i fotogrammi e la trascrizione dell’audio, e tu vedi un player con gli stessi fotogrammi. Per i link di YouTube e X serve yt-dlp. Se mancano, Trek scarica ffmpeg e yt-dlp al primo utilizzo. La trascrizione usa whisper, se installato, altrimenti il modello vocale di Trek, scaricabile dal pulsante del microfono nel composer. Vale per le nuove sessioni.
   *[other] Gli agenti possono analizzare un video da un file o da un link: ricevono i fotogrammi e la trascrizione dell’audio, e tu vedi un player con gli stessi fotogrammi. Per i link di YouTube e X serve yt-dlp. Se mancano, Trek scarica ffmpeg e yt-dlp al primo utilizzo. La trascrizione usa whisper, se installato, altrimenti il modello vocale di Trek, scaricabile dal pulsante del microfono nel composer. Vale per le nuove sessioni.
}
platform-screen-recording = Registrazione schermo
platform-screen-recording-note = macOS lo chiede una volta. Serve per gli screenshot di altre app.
platform-computer-use-note = { -os.kind ->
    [windows] Windows non chiede permessi: se attivi l’uso del computer, gli agenti possono vedere lo schermo, leggere i controlli delle app, fare clic e scrivere. Non hanno accesso alle app avviate come amministratore.
   *[other] Linux non chiede permessi: se attivi l’uso del computer, gli agenti possono vedere lo schermo, leggere i controlli delle app, fare clic e scrivere. Funziona nelle sessioni X11.
}

## Snapshots

platform-window-shadow-note = Mantieni l’ombra di macOS intorno agli screenshot delle finestre.
platform-snipping-tool-note = In Strumento di cattura scegli se acquisire una finestra, un’area o lo schermo intero. Trek salva lo screenshot in PNG. Windows non richiede autorizzazioni per la cattura dello schermo.

platform-firewall-note = { -os.kind ->
    [windows] Alla prima attivazione Windows Firewall chiede se Trek può comunicare sulle reti private. Consentilo, altrimenti l’iPhone non può raggiungere questo PC.
   *[other] Se su questo computer è attivo un firewall (ufw, firewalld), apri la porta di Trek sulla rete privata, altrimenti l’iPhone non può raggiungere questo computer.
}
