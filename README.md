<p align="center">
  <img src="assets/Plettro.png" alt="Logo di Plettro" width="160">
</p>

<h1 align="center">Plettro</h1>
<p align="center">Allena la precisione ritmica delle tue pennate.</p>

## Scarica Plettro

| Sistema | Download diretto | Audio |
| --- | --- | --- |
| macOS · Apple Silicon (M1 o successivo) | [DMG](https://github.com/fabsguitarspace/Plettro/releases/latest/download/Plettro-macOS-arm64.dmg) · [ZIP](https://github.com/fabsguitarspace/Plettro/releases/latest/download/Plettro-macOS-arm64.zip) | Core Audio |
| Windows · x64 | [ZIP portatile](https://github.com/fabsguitarspace/Plettro/releases/latest/download/Plettro-Windows-x64.zip) | WASAPI e ASIO |
| Linux · x86-64 | [Debian/Ubuntu](https://github.com/fabsguitarspace/Plettro/releases/latest/download/Plettro-Linux-amd64.deb) · [TAR.GZ](https://github.com/fabsguitarspace/Plettro/releases/latest/download/Plettro-Linux-x64.tar.gz) | ALSA e JACK |

[Note dell’ultima versione](https://github.com/fabsguitarspace/Plettro/releases/latest) · [Impronte SHA-256](https://github.com/fabsguitarspace/Plettro/releases/latest/download/SHA256SUMS.txt)

**Plettro** è un’app desktop per macOS, Windows e Linux che misura la precisione di ogni pennata. Mentre suoni, il grafico mostra di quanti millisecondi anticipi o ritardi rispetto alla suddivisione scelta. Puoi fermarti dopo **16 battute in 4/4** oppure proseguire in modalità **∞ Continuo**.

L’analisi si concentra sull’istante in cui il plettro colpisce la corda. Puoi quindi esercitarti anche su una sola nota, lasciandola risuonare tra una pennata e l’altra.

## Esercizio continuo e accordatore

Dalla versione 0.3.0 scegli **16 battute** o **∞ Continuo** prima di partire. Dopo il conteggio iniziale la percentuale si aggiorna mentre suoni. All’inizio considera solo le posizioni ritmiche già trascorse. In modalità continua, dopo 16 battute, ogni nuova posizione valutata sostituisce la più vecchia. Anche le pennate extra e le esclusioni dovute agli Xrun escono dalla finestra. **Stop** conserva il risultato parziale fino alla prossima prova o alla modifica del tempo, della suddivisione o della modalità.

In alto trovi il display con punteggio, scarto e andamento, sotto gli otto comandi dell’esercizio e in fondo l’audio. Ogni comando ha **−** e **+**. La barra sotto il valore serve per andare subito a un punto preciso: è uno slider per i numeri e ha un segmento per ogni scelta, per esempio cinque per la suddivisione. Clic e guida si regolano anche mentre suoni.

Usa **Andamento**, **Esercizio** e **Audio** per chiudere o riaprire i pannelli. Chiudendo gli ultimi due la percentuale diventa ancora più grande. Plettro ricorda la modalità e i pannelli chiusi.

A esercizio fermo scegli la sorgente e il canale della chitarra, poi apri **Accordatore**. Suona una corda alla volta e smorza le altre. La nota più vicina e la frequenza sono calcolate con riferimento La4 a 440 Hz. A sinistra il suono è calante, a destra è crescente. L’indicatore diventa verde entro ±3 cent. In accordatura standard le corde dalla più grave alla più acuta sono E2, A2, D3, G3, B3 ed E4. Chiudi l’accordatore prima di avviare l’esercizio.

Puoi regolare gli slider anche da tastiera. Raggiungili con **Tab**, poi usa le **frecce** per variare di 1, **Pag su/Pag giù** per variare di 10 e **Inizio/Fine** per andare agli estremi. I lettori di schermo ne leggono nome e valore.

## Esercizi guidati

Dalla versione 0.4.0 premi **Esercizi guidati** e scegli una tablatura dal catalogo. Si apre una finestra dedicata con la tablatura che scorre e la tastiera, dove ogni nota si accende a tempo. Plettro valuta sia l’attacco sia la nota suonata. Puoi impostare il numero di loop, aggiungere una battuta di pausa ogni tot loop oppure proseguire senza fermarti. L’app suona anche la melodia insieme a te: puoi regolarne il volume o spegnerla con **Melodia**.

[![Finestra degli esercizi guidati con tablatura, tastiera e punteggi](docs/guidati.png)](docs/esercizi.md#esercizi-guidati)

*Esempio con pennate simulate. [Scopri come usare gli esercizi guidati](docs/esercizi.md#esercizi-guidati).*

## Aggiornamenti

Dalla versione 0.2.1, all’avvio Plettro consulta l’API pubblica di GitHub in background. Confronta la versione installata con il tag dell’ultima release stabile secondo SemVer. Se è disponibile una nuova versione, **Crediti** si illumina e mostra il numero della nuova release. Apri **Crediti → Scarica** per scegliere il pacchetto su GitHub.

Puoi ripetere il controllo da **Crediti → Verifica aggiornamenti**. La richiesta non include audio, impostazioni o rapporti diagnostici. Plettro funziona anche offline e non installa aggiornamenti automaticamente.

## Calibrare la latenza

Da Plettro 0.2.3 puoi misurare lo scarto residuo tra il clic in uscita e il segnale che torna in ingresso. La correzione cambia la posizione temporale delle pennate nel grafico e nel punteggio. Il ritardo che senti in cuffia resta invariato.

1. Scegli driver, ingresso, canale e uscita che userai per esercitarti. Premi **Calibra** in alto a destra.
2. **Loopback** è il metodo consigliato. Abbassa il volume, disattiva il monitoraggio diretto e quello software e collega un’uscita di linea a un ingresso di linea compatibile. Evita uscite amplificate e ingressi microfonici. Se usi un’interfaccia multicanale, scegli una delle prime due uscite.
3. In alternativa scegli **Acustica** con altoparlanti e microfono. Il risultato include distanza e riflessioni. È valido per quel percorso audio. Un profilo misurato con il microfono del computer non si trasferisce all’ingresso USB della chitarra.
4. Premi **Misura** e non suonare per circa 22 secondi. Plettro emette 20 brevi segnali e ne usa altri 6 per verificare la correzione. Puoi interrompere la misura con **Stop**. I campioni sono elaborati in memoria e non vengono salvati né inviati.
5. Se la verifica riesce, scegli **Applica e salva**. Scollega il cavo di prova a volume basso prima di ripristinare il monitoraggio. Se il ritorno manca, controlla il canale. Se il segnale satura, abbassa il livello.

**Profili automatici** richiama la correzione durante il conteggio iniziale in base a driver, dispositivi effettivi, canale, frequenze e dimensioni dei blocchi osservate all’avvio. Prima di iniziare vedi l’ultimo valore salvato. Se la configurazione non corrisponde a un profilo, Plettro usa 0 ms e lo segnala. Con **Manuale** puoi regolare o azzerare l’offset senza cancellare i profili. Le due correzioni non si sommano.

La misura usa la mediana di almeno 15 ritorni validi e scarta gli scarti superiori a 5 ms dalla mediana iniziale. Il jitter indica lo scarto quadratico medio rispetto alla mediana. Il salvataggio richiede jitter entro 1,5 ms, almeno 5 ritorni di verifica, errore residuo mediano entro ±1 ms e ogni verifica valida entro ±3 ms.

## Esercitarsi con Plettro

**[Apri la guida con cinque esercizi progressivi](docs/esercizi.md)** per allenare il levare, i cambi di corda e la pennata alternata. Trovi i BPM di partenza, le diteggiature e cosa osservare dopo ogni prova.

[![Plettro in ottavi a 80 BPM con grafico degli attacchi e punteggio finale](docs/risultati.png)](docs/esercizi.md#come-leggere-il-grafico)

*Risultato di esempio con pennate simulate. [Vedi la configurazione iniziale](docs/ingresso.png) oppure [scopri come leggere il grafico](docs/esercizi.md#come-leggere-il-grafico).*

Cerchi materiale da suonare? Scegli una diteggiatura dagli [Appunti di Pratica per Chitarra Jazz](https://appunti-pratica-per-chitarra-jazz.readthedocs.io/it/latest/) oppure esplora scale, arpeggi e ritmi negli [Strumenti per la pratica](https://fabsguitarspace.github.io/appunti-strumenti/). Prova lo stesso frammento prima con la guida e poi con il solo clic.

## Audio e installazione

### Controllare il segnale

Con **Prova ingresso** suona qualche pennata. Se il canale scelto è quasi muto ma Plettro rileva segnale su un altro canale, ne mostra il numero. Selezionalo con **Canale** e riprova.

Per verificare se il clic rientra nell’ingresso, azzera il volume della chitarra e avvia un esercizio con la guida. Se il conteggio degli attacchi cresce, prova a disattivare la guida e ad abbassare il clic. Con WASAPI, Core Audio e ALSA puoi anche cambiare **Uscita** senza cambiare l’ingresso. Plettro ricorda la scelta. Se scolleghi l’uscita selezionata, premi **Aggiorna** e seleziona un’altra uscita o **Predefinita di sistema**.

### Windows

Estrai lo ZIP e avvia **Plettro.exe**. Se Windows segnala che manca `VCRUNTIME140.dll`, installa il [runtime Microsoft Visual C++ per x64](https://aka.ms/vs/17/release/vc_redist.x64.exe).

Il pacchetto include **WASAPI** e **ASIO**. Con WASAPI puoi scegliere l’uscita o lasciare quella predefinita di Windows. Per usare ASIO installa il driver a 64 bit del produttore e collega le cuffie alla scheda. A esercizio fermo scegli **ASIO**, poi seleziona la scheda e il canale della chitarra. Il clic e la guida escono dai primi due canali della stessa scheda.

Se la scheda non compare, chiudi le altre applicazioni che la stanno usando e premi **Aggiorna**. Puoi tornare a WASAPI a esercizio fermo. Plettro ricorda la sorgente e il canale separatamente per ciascun driver.

### Linux

Dalla 0.3.0 puoi scegliere **ALSA** (predefinito) o **JACK**. Consulta la [guida al routing stereo, alle schede USB e al pacchetto Debian](docs/NOTE-LINUX.md). Il supporto JACK deriva dal [contributo di Somotech](https://github.com/fabsguitarspace/Plettro/pull/1).

Il pacchetto è compilato e testato su Ubuntu 24.04 x86-64. Apri un terminale nella cartella del download ed esegui questi comandi.

```sh
tar -xzf Plettro-Linux-x64.tar.gz
./plettro
```

In modalità ALSA, Plettro usa le sorgenti disponibili tramite ALSA e permette di scegliere l’uscita audio.

Plettro esiste anche come [plugin LV2, VST2 e VST3](docs/plugin.md), da usare in Carla e negli altri host.

### macOS

1. Apri il file **Plettro-macOS-arm64.dmg**.
2. Trascina **Plettro.app** sulla cartella **Applications** nella stessa finestra.
3. Espelli il volume **Plettro** e apri l’app dalla cartella **Applicazioni** del Mac.

Se preferisci lo ZIP, estrailo e sposta **Plettro.app** in **Applicazioni**. Non serve installare Rust.

### Se macOS blocca il primo avvio

Plettro non è ancora notarizzata da Apple. Se macOS avvisa che Apple non può verificare l’app, procedi solo se hai scaricato Plettro dalla [pagina ufficiale delle release](https://github.com/fabsguitarspace/Plettro/releases) e ti fidi della fonte.

1. Apri **Plettro** dalla cartella **Applicazioni**. Se compare l’avviso, chiudilo senza spostare l’app nel Cestino.
2. Dal menu **Apple** scegli **Impostazioni di Sistema → Privacy e sicurezza**.
3. Scorri fino alla sezione **Sicurezza**. Accanto al messaggio relativo a **Plettro**, fai clic su **Apri comunque**.
4. Conferma l’apertura e, se richiesto, inserisci la password di accesso al Mac.

Il pulsante **Apri comunque** resta disponibile per circa un’ora dopo il tentativo di apertura. Se non lo vedi, prova ad aprire di nuovo Plettro e torna in **Privacy e sicurezza**.

L’autorizzazione vale solo per Plettro. Le volte successive puoi aprirla con un doppio clic.

> **Attenzione** — Se macOS segnala che l’app è danneggiata o contiene malware, interrompi l’installazione.

[Guida Apple per aprire un’app di uno sviluppatore sconosciuto](https://support.apple.com/it-it/guide/mac-help/mh40616/mac)

## Segnalare un problema audio

Dalla versione 0.2.1 puoi condividere un rapporto senza registrare la chitarra.

1. Riproduci il problema. Se il conteggio si interrompe, lascia aperta l’app e non avviare un’altra prova.
2. Premi **Diagnostica** in alto e controlla l’anteprima. **Copia rapporto** mette il testo negli appunti.
3. Incollalo in un messaggio privato oppure apri [una segnalazione pubblica su GitHub](https://github.com/fabsguitarspace/Plettro/issues/new). Aggiungi modello della scheda, versione del sistema operativo e cosa hai sentito, ad esempio “il conteggio si ferma dopo due clic”.

Plettro conserva in memoria solo i dati tecnici dell’ultimo tentativo. Il conteggio nel rapporto indica i clic generati, che possono differire da quelli effettivamente ascoltati. La voce **delay** riporta i ritardi di ingresso e uscita dichiarati dal driver: se tutte le note risultano spostate della stessa quantità, copia il rapporto prima di chiudere Plettro. Il rapporto esclude audio, nomi dei dispositivi e percorsi locali. Nessun dato viene inviato automaticamente.

## Primo esercizio

1. Collega la chitarra all’interfaccia audio, seleziona **Ingresso** e **Canale** e premi **Prova ingresso**. Al primo avvio, consenti a Plettro di accedere al microfono.
2. Controlla il livello mentre suoni. Scegli **Pulito** o **Distorto** e regola la sensibilità in base al segnale. Scegli in base a ciò che arriva in ingresso: se il suono è pulito usa **Pulito**, anche se poi lo distorci altrove. Le corde che continuano a suonare e gli smorzamenti non vengono contati come pennate. Con molta distorsione parti da **Media**: **Bassa** può perdere qualche attacco.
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

La tolleranza è pari al 20% dell’intervallo tra due attacchi previsti, fino a un massimo di ±25 ms. La **precisione** è la percentuale di attacchi a tempo sul totale degli attacchi valutabili più quelli extra.

Se l’audio si interrompe brevemente (Xrun), l’esercizio continua. Plettro stima l’intervallo compromesso dai tempi dei blocchi audio. Le note la cui finestra di tolleranza si sovrappone a questo intervallo sono indicate in grigio ed escluse dal punteggio. Le pennate nell’intervallo non contano come extra. Se nessuna nota è valutabile, la precisione mostra «—». Se il flusso non riprende entro due secondi, l’esercizio si ferma con un errore audio.

## Compilazione su Windows e Linux

Usa Rust stabile e Cargo. La [configurazione di GitHub Actions](.github/workflows/desktop.yml) include i comandi e le dipendenze per entrambi i sistemi.

- **Windows con WASAPI** — Con i Build Tools MSVC esegui `cargo build --release --locked`.
- **Windows con WASAPI e ASIO** — Configura anche LLVM e l’SDK Steinberg come nel workflow, poi esegui `cargo build --release --locked --features asio`. Il driver della scheda serve sul PC dove suoni.
- **Linux** — Installa le librerie di sviluppo ALSA, JACK (libjack-jackd2-dev), Wayland, X11, xkbcommon e Vulkan, poi esegui `cargo build --release --locked`.

## Compilazione su macOS

Servono Git, Rust con Cargo e gli strumenti da riga di comando di Xcode. L’interfaccia usa [Rune](https://github.com/anomalyco/rune) e l’audio passa attraverso CPAL e Core Audio.

```sh
git clone https://github.com/fabsguitarspace/Plettro.git
cd Plettro
./package.sh
open Plettro.app
```

Per eseguire i test usa `cargo test --release --locked`.

## Lingue

Dal menu in alto a destra puoi scegliere italiano, inglese, spagnolo, francese, tedesco, cinese semplificato o giapponese. Plettro ricorda la lingua e le impostazioni tra una sessione e l’altra.

## Crediti

[Fabrizio's Guitar Space su YouTube](https://www.youtube.com/@fabsguitarspace)

## Licenza

Icone di [Arcticons](https://github.com/Arcticons-Team/Arcticons), adattate per dimensioni, spessore e colore. [Attribuzione e licenza CC BY-SA 4.0](assets/arcticons/NOTICE.txt).

Plettro è distribuito con [GNU GPL versione 3](LICENSE) (GPL-3.0-only), senza garanzia. Le dipendenze mantengono le rispettive licenze.

La [release stabile](https://github.com/fabsguitarspace/Plettro/releases/latest) include l’archivio dei sorgenti e delle dipendenze. La versione Windows utilizza l’SDK ASIO di Steinberg con licenza GPLv3. ASIO è un marchio di Steinberg Media Technologies GmbH.
