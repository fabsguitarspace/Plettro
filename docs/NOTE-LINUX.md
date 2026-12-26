# Plettro 0.2.1 per Linux

Questa versione deriva da [Plettro 0.2.0 di Fabrizio](https://github.com/fabsguitarspace/Plettro). Nel fork [somotechsrl/Plettro](https://github.com/somotechsrl/Plettro) il ramo `main` conserva la versione originale. Il ramo [jack](https://github.com/somotechsrl/Plettro/tree/jack) contiene le modifiche Linux e i [pacchetti Debian](https://github.com/somotechsrl/Plettro/tree/jack/dist).

## Installazione

Scarica [plettro_0.2.1_amd64.deb](https://github.com/somotechsrl/Plettro/releases/download/v0.2.1-linux/plettro_0.2.1_amd64.deb) e il suo [checksum SHA-256](https://github.com/somotechsrl/Plettro/releases/download/v0.2.1-linux/plettro_0.2.1_amd64.deb.sha256) nella stessa cartella. Da quella cartella esegui

```sh
sha256sum -c plettro_0.2.1_amd64.deb.sha256
sudo apt install ./plettro_0.2.1_amd64.deb
plettro --routing
```

Pacchetto per PC x86-64 con glibc 2.39 o successiva, compilato e verificato su Ubuntu 24.04. L’app compare nel menu delle applicazioni con il nome **Plettro**. Il desktop richiede un driver Vulkan funzionante.

## Modifiche rispetto alla versione originale

- **Audio JACK**. Un solo client gestisce la prova d’ingresso, il rilevamento delle pennate, il clic e la guida. Le porte restano attive fra gli esercizi. Il motore usa il tempo e le latenze dichiarate da JACK.
- **Routing**. Puoi cambiare i collegamenti durante l’esercizio. Gli ingressi si scelgono per canale. Per le uscite, un clic su **Stereo** collega L e R alla coppia indicata. Una scheda a quattro uscite offre 1–2 e 3–4. Il segno ± indica una coppia collegata solo in parte.
- **Dispositivi**. Plettro mostra i nomi delle schede USB e dei monitor HDMI o DisplayPort. Numera i dispositivi omonimi, riutilizza le porte presenti e apre i ponti Zita su richiesta. Funziona anche con FX-Kit spento.
- **Preferenze**. I collegamenti vengono salvati per nome e ripristinati quando le porte tornano disponibili. Al primo avvio scegli la sorgente della chitarra e la destinazione del clic. La precedente selezione del dispositivo CPAL non viene convertita automaticamente.
- **Distribuzione**. Questo ramo contiene soltanto la versione desktop Linux. Il pacchetto include l’avvio dal menu, l’azione Routing e la guida agli esercizi.

## Primo avvio

Plettro usa il server JACK della sessione desktop e prova ad avviarlo tramite D-Bus se è fermo. Configura scheda principale, frequenza e buffer con QjackCtl o `jack_control`. Se il server si interrompe, apri **Routing** e premi **Aggiorna**. Chiudendo Plettro, il server condiviso resta attivo.

In **Routing → Ingresso** seleziona il canale della chitarra. In **Uscite** attiva la coppia delle cuffie. Premi **Chiudi** e **Prova ingresso** per controllare il livello. Plettro invia alle uscite solo clic e guida. Per ascoltare la chitarra usa il monitoraggio della scheda o un percorso JACK dedicato.
