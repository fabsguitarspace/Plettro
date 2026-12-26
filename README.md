<p align="center">
  <img src="assets/Plettro.png" alt="Logo di Plettro" width="160">
</p>

<h1 align="center">Plettro</h1>
<p align="center">Allena la precisione ritmica delle tue pennate.</p>

**Plettro** è un’app desktop per Linux che misura la precisione di ogni pennata. Mentre suoni, il grafico mostra di quanti millisecondi anticipi o ritardi rispetto alla suddivisione scelta. Dopo **16 battute in 4/4** ottieni un punteggio e un riepilogo degli attacchi a tempo, mancanti ed extra.

L’analisi si concentra sull’istante in cui il plettro colpisce la corda. Puoi quindi esercitarti anche su una sola nota, lasciandola risuonare tra una pennata e l’altra.

## Versione Linux con JACK

Il ramo [main](https://github.com/somotechsrl/Plettro/tree/main) conserva il progetto originale di [Fabrizio](https://github.com/fabsguitarspace/Plettro). Questo ramo `jack` raccoglie i sorgenti Linux, le [note di modifica](docs/NOTE-LINUX.md) e i [pacchetti .deb](dist/).

**[Scarica Plettro 0.2.1 per Linux amd64](https://github.com/somotechsrl/Plettro/releases/download/v0.2.1-linux/plettro_0.2.1_amd64.deb)** · [Checksum SHA-256](dist/plettro_0.2.1_amd64.deb.sha256)

Su Ubuntu 24.04, nella cartella in cui hai scaricato il pacchetto, esegui

```sh
sudo apt install ./plettro_0.2.1_amd64.deb
plettro --routing
```

## Esercitarsi con Plettro

**[Apri la guida con cinque esercizi progressivi](docs/esercizi.md)** per allenare il levare, i cambi di corda e la pennata alternata. Trovi i BPM di partenza, le diteggiature e cosa osservare dopo ogni prova.

[![Plettro in ottavi a 80 BPM con grafico degli attacchi e punteggio finale](docs/risultati.png)](docs/esercizi.md#come-leggere-il-grafico)

*Risultato di esempio con pennate simulate. [Vedi la configurazione iniziale](docs/ingresso.png) oppure [scopri come leggere il grafico](docs/esercizi.md#come-leggere-il-grafico).*

Cerchi materiale da suonare? Scegli una diteggiatura dagli [Appunti di Pratica per Chitarra Jazz](https://appunti-pratica-per-chitarra-jazz.readthedocs.io/it/latest/) oppure esplora scale, arpeggi e ritmi negli [Strumenti per la pratica](https://fabsguitarspace.github.io/appunti-strumenti/). Prova lo stesso frammento prima con la guida e poi con il solo clic.

## Compilazione su Linux

Servono Git, Rust con Cargo, JACK2, X11 e Vulkan. Su Ubuntu installa le dipendenze indicate nel [workflow Linux](.github/workflows/desktop.yml), poi esegui:

```sh
cargo test --locked
cargo build --release --locked
./target/release/plettro
```

Per generare il pacchetto e il checksum in `dist/`, installa anche `python3`, `binutils`, `dpkg-dev` e `desktop-file-utils`, poi esegui `./packaging/build-deb.py` su Linux amd64.

## Routing JACK

Come FX-Kit su Linux, Plettro integra il client JACK nel motore Rust. Usa il server condiviso della sessione desktop. Se è fermo, ne chiede l’avvio a jackdbus tramite `gdbus` (su Ubuntu, pacchetti `jackd2` e `libglib2.0-bin`). La chiusura di Plettro lascia il server attivo. Regola frequenza, buffer e driver in QjackCtl o con `jack_control`.

Premi **Routing**. La scheda **Ingresso** mostra le sorgenti JACK, **Uscite** le destinazioni. Plettro funziona anche con FX-Kit chiuso. Rileva le schede USB e i monitor HDMI/DisplayPort e mostra il nome fisico e il canale. Riutilizza i ponti JACK presenti oppure avvia il proprio ponte Zita quando selezioni una porta libera. Alla disconnessione dell’ultimo canale chiude solo il ponte che ha avviato. Per i ponti e i nomi HDMI servono i pacchetti Ubuntu `zita-ajbridge`, `util-linux` e `alsa-utils` (il comando `amixer` legge soltanto i metadati dei monitor). Puoi aprire subito il pannello con `./target/release/plettro --routing`.

Nella matrice collega una sorgente audio all’ingresso mono e le uscite L e R del metronomo e della guida alle destinazioni desiderate. Il pulsante **Stereo** collega L al primo canale e R al secondo della coppia (1–2, 3–4 e così via). Il segno ± indica un collegamento parziale, che puoi completare premendo **Stereo**. Le porte senza coppia mantengono i comandi separati. Premi di nuovo un pulsante attivo per scollegarlo. Più sorgenti collegate vengono sommate da JACK. Plettro non rimanda la chitarra in uscita.

Le porte restano disponibili tra una prova e l’altra. Puoi cambiare i collegamenti durante l’esercizio. Il primo avvio lascia libere le porte `Plettro:in`, `Plettro:out_L` e `Plettro:out_R`. Le scelte fatte in Routing vengono salvate in `$XDG_CONFIG_HOME/plettro/preferences.json` (di norma `~/.config/plettro/preferences.json`). All’avvio Plettro ricollega le porte disponibili per nome. Se il server si ferma, premi **Aggiorna** in Routing per riconnetterti.

## Primo esercizio

1. Collega la chitarra all’interfaccia audio, configura ingresso e uscite in **Routing** e premi **Prova ingresso**.
2. Controlla il livello mentre suoni. Scegli **Pulito** o **Distorto** e regola la sensibilità in base al segnale.
3. Imposta **80 BPM** e scegli **Ottavi**. Attiva **Guida attacchi** per ascoltare due pennate di riferimento per ogni clic. Usa le cuffie per evitare che il microfono capti la guida.
4. Premi **Inizia esercizio**. Ascolta i quattro clic di conteggio, poi suona otto pennate per battuta. In 16 battute avrai eseguito 128 pennate.

Puoi passare a quarti, terzine, sedicesimi o sestine. Il clic e la guida hanno volumi indipendenti. Anche i due oscillatori visivi si possono attivare separatamente. Il punto si illumina al centro quando è il momento di suonare.

## Come leggere i risultati

| Indicatore | Significato |
| --- | --- |
| Blu, valori negativi | La pennata è in anticipo. |
| Verde, intorno allo zero | La pennata rientra nella tolleranza. |
| Arancione, valori positivi | La pennata è in ritardo. |
| Scarto medio | Media degli scarti in millisecondi. Il segno negativo indica una tendenza ad anticipare, quello positivo a ritardare. |

La tolleranza è pari al 20% dell’intervallo tra due attacchi previsti, fino a un massimo di ±25 ms. La **precisione** è la percentuale di attacchi a tempo sul totale degli attacchi previsti più quelli extra.

## Lingue

Dal menu in alto a destra puoi scegliere italiano, inglese, spagnolo, francese, tedesco, cinese semplificato o giapponese. Plettro ricorda la lingua e le impostazioni tra una sessione e l’altra.

## Crediti

[Fabrizio's Guitar Space su YouTube](https://www.youtube.com/@fabsguitarspace)

## Licenza

Plettro è distribuito con [GNU GPL versione 3](LICENSE) (GPL-3.0-only), senza garanzia. Le dipendenze mantengono le rispettive licenze.
