# Plettro 0.3.0 per Linux

ALSA è il driver iniziale. Se scegli JACK, Plettro ricorda la scelta e i collegamenti separatamente dal dispositivo ALSA. Il supporto JACK e il pacchetto Debian derivano dalla [PR di Somotech](https://github.com/fabsguitarspace/Plettro/pull/1).

## Pacchetto Debian x86-64

Su Ubuntu 24.04, dalla cartella del pacchetto esegui `sudo apt install ./Plettro-Linux-amd64.deb`. Per JACK occorrono una libreria compatibile con libjack e un server. Con JACK2 puoi installare `jackd2 qjackctl`. Per le schede aggiuntive installa anche `zita-ajbridge alsa-utils util-linux`.

Per generare il pacchetto dai sorgenti usa le dipendenze del workflow Desktop, incluse `libasound2-dev libjack-jackd2-dev desktop-file-utils dpkg-dev`, poi esegui `python3 packaging/build-deb.py`. Trovi il pacchetto e il checksum in `dist/`.

## JACK

Seleziona **JACK → Routing** oppure avvia `plettro --routing`. Per tornare ad ALSA chiudi il pannello e scegli **ALSA**.

- **Audio JACK**. Un solo client gestisce la prova d’ingresso, il rilevamento delle pennate, il clic e la guida. Le porte restano attive fra gli esercizi. Il motore usa il tempo e le latenze dichiarate da JACK.
- **Funzioni comuni**. Modalità continua, accordatore, recupero dopo un Xrun e calibrazione funzionano come con ALSA. **Calibra** misura solo il ritardo che resta oltre le latenze dichiarate da JACK. Il profilo salvato vale per gli stessi collegamenti, la stessa frequenza e lo stesso buffer: se ne cambi uno, ripeti la misura.
- **Routing**. Configura i collegamenti prima di iniziare. Gli ingressi si scelgono per canale. Per le uscite, un clic su **Stereo** collega L e R alla coppia indicata. Una scheda a quattro uscite offre 1–2 e 3–4. Il segno ± indica una coppia collegata solo in parte.
- **Dispositivi**. Plettro mostra i nomi delle schede USB e dei monitor HDMI o DisplayPort. Numera i dispositivi omonimi, riutilizza le porte presenti e apre i ponti Zita su richiesta. Funziona anche con FX-Kit spento.
- **Preferenze**. I collegamenti vengono salvati per nome e ripristinati quando le porte tornano disponibili. Al primo avvio scegli la sorgente della chitarra e la destinazione del clic. La precedente selezione del dispositivo CPAL non viene convertita automaticamente.
- **Distribuzione**. Il pacchetto include l’avvio dal menu, l’azione Routing e la guida agli esercizi.

## Primo avvio

Plettro usa il server JACK della sessione desktop e prova ad avviarlo tramite D-Bus se è fermo. Configura scheda principale, frequenza e buffer con QjackCtl o `jack_control`. Se il server si interrompe, apri **Routing** e premi **Aggiorna**. Chiudendo Plettro, il server condiviso resta attivo.

In **Routing → Ingresso** seleziona il canale della chitarra. In **Uscite** attiva la coppia delle cuffie. Premi **Chiudi** e **Prova ingresso** per controllare il livello. Plettro invia alle uscite solo clic e guida. Per ascoltare la chitarra usa il monitoraggio della scheda o un percorso JACK dedicato.
