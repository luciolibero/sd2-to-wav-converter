# SD2 to WAV Converter — Lucio Ardito Edition 🎛️

**🇮🇹 Italiano** | **[🇬🇧 English below](#-english-documentation)**

[![ko-fi](https://ko-fi.com/img/githubbutton_sm.svg)](https://ko-fi.com/lucio54341)

Applicazione nativa per macOS (interfaccia grafica **SwiftUI** + strumento da riga di comando **CLI**) ideata per **Lucio Ardito** per convertire file audio **Sound Designer II (`.sd2`)** in formato **WAV (`.wav`)** mantenendo **esattamente le stesse caratteristiche dell'originale** (nessun ricampionamento, nessuna perdita di qualità, conversione bit-perfect 1:1).

Supporta l'interfaccia e i menu sia in **Italiano 🇮🇹** che in **Inglese 🇬🇧**, commutabili in qualsiasi momento con un clic o dal menu `Lingua / Language`.

---

## ✨ Caratteristiche Principali (IT)

1. **Lettura Automatica dei Metadati Originali SD2**:
   - **Resource Fork nativo macOS** (`com.apple.ResourceFork` / `..namedfork/rsrc`): legge le risorse classiche `'STR '` ID `1000` (`sample-size`), `1001` (`sample-rate`) e `1002` (`channels`).
   - **File Sidecar AppleDouble (`._nomefile`)**: se i file provengono da dischi ExFAT/FAT32/NTFS o archivi ZIP (`__MACOSX/._`), estrae automaticamente il Resource Fork e il Finder Info (`Sd2f`) dal file `._`.
   - **Header MacBinary**: supporta anche i file `.sd2` incapsulati in formato MacBinary I/II/III.
   - **Analisi Euristica + Controllo Manuale**: se il Resource Fork è andato perso, stima automaticamente profondità in bit (`16-bit` vs `24-bit` Big-Endian) e canali (`Mono` vs `Stereo`) e consente di modificare manualmente Sample Rate, Bit Depth e Canali per singolo file o in blocco.

2. **Gestione Coppie Split Stereo (`.L` / `.R`)**:
   - Riconosce automaticamente le coppie Pro Tools / Sound Designer II (`Traccia.L` + `Traccia.R`, `Traccia.L.sd2` + `Traccia.R.sd2`, `Traccia_L.sd2` + `Traccia_R.sd2`) e le unisce in un unico file **WAV Stereo** interleaved.

3. **Anteprima Audio Integrata**:
   - Pulsante **Play/Stop** accanto a ogni file per ascoltare immediatamente l'audio SD2 prima della conversione.

4. **Interfaccia Bilingue (Italiano / English)**:
   - Selettore rapido `🇮🇹 IT | 🇬🇧 EN` nella barra superiore e menu nativo macOS `Lingua (Language)` con scorciatoie `⌘1` (Italiano) e `⌘2` (English).

## 📥 Download & Installazione

1. Vai nella sezione **[Releases](../../releases)** di questo repository GitHub.
2. Scarica il file **`SD2-to-WAV-Converter-macOS.zip`**.
3. Estrai **`SD2 to WAV Converter.app`** e trascinala nella cartella **`/Applications`** (Applicazioni).
   > **Nota macOS Gatekeeper:** Poiché l'app è distribuita gratuitamente come open-source senza firma Apple Developer a pagamento, al primo avvio fai **Clic destro (o Ctrl+Clic) → Apri** sull'icona dell'app, oppure esegui da Terminale:
   > `xattr -cr "/Applications/SD2 to WAV Converter.app"`

## 🛠️ Compilazione da Codice Sorgente

Non richiede Xcode completo: basta avere i **Command Line Tools** di macOS (`swiftc`).

```zsh
git clone https://github.com/<tuo-username>/sd2-to-wav-converter.git
cd sd2-to-wav-converter
./build.sh
open "SD2 to WAV Converter.app"
```

## ☕ Supporta il Progetto

Se quest'app ti è utile, puoi offrirmi un caffè su Ko-fi:

[![Supporta su Ko-fi](https://ko-fi.com/img/githubbutton_sm.svg)](https://ko-fi.com/lucio54341)

---

# 🇬🇧 English Documentation

A native macOS application (**SwiftUI** Drag & Drop GUI + **CLI** tool) created for **Lucio Ardito** to convert legacy **Sound Designer II (`.sd2`)** audio files into standard **WAV (`.wav`)** files while preserving **100% of the original audio characteristics** (zero resampling, zero quality loss, 1:1 bit-perfect PCM conversion).

Includes instant **Italian 🇮🇹 / English 🇬🇧** language switching across both the window UI and the macOS menu bar.

## ✨ Key Features (EN)

1. **Automatic Original SD2 Metadata Extraction**:
   - **Native macOS Resource Fork** (`com.apple.ResourceFork` / `..namedfork/rsrc`): parses classic Mac OS `'STR '` resources ID `1000` (`sample-size`), `1001` (`sample-rate`), and `1002` (`channels`).
   - **AppleDouble Sidecar Files (`._filename`)**: automatically extracts the Resource Fork and Finder Info (`Sd2f`) from `._` or `__MACOSX/._` files when SD2 files come from ExFAT/FAT32/NTFS drives or ZIP archives.
   - **MacBinary Header Support**: detects and parses MacBinary I/II/III wrapped SD2 files.
   - **Heuristic PCM Analyzer + Manual Override**: when a file's Resource Fork has been stripped, automatically analyzes Big-Endian sample continuity to estimate Bit Depth (`16-bit` vs `24-bit`) and Channels (`Mono` vs `Stereo`), while allowing manual per-file or batch adjustments.

2. **Split Stereo (`.L` / `.R`) Pair Merging**:
   - Automatically detects Pro Tools / Sound Designer II split stereo pairs (`Track.L` + `Track.R`, `Track.L.sd2` + `Track.R.sd2`, `Track_L.sd2` + `Track_R.sd2`) and interleaves them losslessly into a single Stereo WAV file.

3. **Built-in Real-Time Audio Preview**:
   - Click **Play/Stop** next to any file in the list to audition the SD2 stream directly before converting.

4. **Bit-Perfect Lossless Conversion**:
   - Converts Big-Endian signed PCM (`I8`, `BEI16`, `BEI24`, `BEI32`) to standard RIFF WAVE (`UI8`, `LEI16`, `LEI24`, `LEI32`), automatically upgrading to **RF64** if an output file exceeds 4 GB.

## 🛠️ Building from Source

```zsh
./build.sh
open "SD2 to WAV Converter.app"
```

## ☕ Support the Project

If you find this app helpful, consider buying me a coffee on Ko-fi:

[![Support on Ko-fi](https://ko-fi.com/img/githubbutton_sm.svg)](https://ko-fi.com/lucio54341)

## 📄 License

MIT License — Copyright © 2026 **Lucio Ardito**.
