# Plettro per Carla e FX-Kit

Plettro di Fabrizio's Guitar Space, versione 0.3.0. Porting 0.3.5 LV2, VST2 e VST3 di Guido Rizzi.

Su Linux amd64 installa il pacchetto plettro-plugins. Su Windows x64 e macOS (Intel e Apple Silicon) copia dall’archivio ZIP il formato che ti serve nella cartella indicata nel file LEGGIMI. Poi aggiorna la scansione dei plugin. In FX-Kit seleziona Carla in **Elaborazione ingresso**, aggiungi una sola versione di Plettro e scegli **Apri GUI**. Consigliamo LV2 per avere i parametri nelle unità originali. I VST sono autonomi e usano lo stesso motore. Il selettore IT/EN cambia la lingua della finestra corrente. Le etichette nel pannello generico dell’host restano quelle del formato.

- **Avvia** dà quattro battiti di attacco. Suona per 16 battute in 4/4 oppure scegli Continua per il punteggio mobile sulle ultime 16 battute. Dopo la conclusione premi Fine e poi Avvia per ripetere.
- Il segnale stereo passa invariato. Il rilevatore ascolta la media dei canali prima di sommare il clic e la guida. Lascia margine per la somma. A esercizio fermo la chitarra continua a suonare.
- Il vumeter mostra il livello della chitarra in dBFS prima del clic e della guida, anche a esercizio fermo. Segue il canale più forte. La linea bianca e il numero indicano il picco recente, CLIP segnala che il segnale ricevuto ha già raggiunto il massimo.
- La manopola **Sensibilità**, a sinistra del vumeter, regola da −30 a +30 dB quanto forte Plettro sente la chitarra. Agisce solo su rilevatore e vumeter, anche durante la prova, senza riavviarla. Il suono in uscita non cambia. Trascina in verticale o usa la rotella, Maiusc varia di 10 dB, doppio clic torna a 0.
- Non serve indicare il tipo di segnale: Plettro ascolta il segnale così come arriva e può stare in qualsiasi punto della catena, prima o dopo gli altri plugin. Se conta pennate che non hai suonato, abbassa la manopola.
- Regola Clic e Guida anche durante la prova. Gli altri parametri di esercizio riavviano il conteggio. Usa + e − oppure la rotella. Maiusc varia di 10 i valori numerici. Un offset positivo sottrae la latenza misurata dallo scarto.
- I due oscillatori seguono il tempo audio anche con i volumi del clic e della guida a zero. Il grafico mostra gli attacchi ricevuti a finestra aperta. Alla riapertura restano disponibili i risultati calcolati dal motore, ma non i punti precedenti.
- Lo scarto negativo indica anticipo, quello positivo ritardo. Il punteggio considera le posizioni già valutabili, incluse le mancate e le extra. Ferma conserva i dati.
- Carla gestisce bypass, attivazione e OSC. Per LV2 il parametro Esercizio ha simbolo `run` e indice Carla 0. Valore 1 per avviare, 0 per fermare. Dopo una prova finita invia 0 prima di 1. Il plugin non apre porte di rete. Il bypass può lasciare la prova in corso.
- Su Linux la finestra nativa richiede X11 o XWayland. In assenza della finestra usa i parametri del rack. Non sono inclusi accordatore, calibrazione automatica o gestione delle schede.

## Compilazione

Servono Rust e Cargo, compilatori C e C++, Make, Git, pkg-config, lv2-dev, libcairo2-dev, libx11-dev, libxext-dev, libxrandr-dev, Python 3 con rdflib e dpkg-dev. Esegui `./lv2/build.sh` per il solo LV2 e i test audio. `./vst/build.sh` preleva la revisione fissata di DISTRHO Plugin Framework e genera entrambi i VST. `python3 packaging/plugins.py` costruisce tutto e produce pacchetto, archivio e checksum in dist.

`packaging/plugins-desktop.sh windows` compila da Linux gli stessi formati per Windows, con MinGW-w64, Meson e Ninja. `packaging/plugins-desktop.sh macos` li compila su un Mac, in versione universale. Il flusso GitHub `plugins.yml` esegue entrambe le build e le prova sui sistemi reali.
