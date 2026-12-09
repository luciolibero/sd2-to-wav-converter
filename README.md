# SD2 to WAV Converter — CQLab 🎛️

**🇮🇹 Italiano** | **[🇬🇧 English below](#-english-documentation)**

[![ko-fi](https://ko-fi.com/img/githubbutton_sm.svg)](https://ko-fi.com/lucio54341)

Applicazione nativa per **macOS**, **Windows** e **Linux** (interfaccia grafica Drag & Drop + strumento da riga di comando **CLI**) ideata da **CQLab** per convertire file audio **Sound Designer II (`.sd2`)** in formato **WAV (`.wav`)** mantenendo **esattamente le stesse caratteristiche dell'originale** (nessun ricampionamento, nessuna perdita di qualità, conversione bit-perfect 1:1).

Supporta l'interfaccia sia in **Italiano 🇮🇹** che in **Inglese 🇬🇧**, commutabili in qualsiasi momento con un clic.

---

## ✨ Caratteristiche Principali (IT)

1. **Lettura Automatica dei Metadati Originali SD2**:
   - **Resource Fork nativo macOS** (`com.apple.ResourceFork` / `..namedfork/rsrc`) e **NTFS Alternate Data Streams su Windows** (`:AFP_Resource` / `:com.apple.ResourceFork`): legge le risorse classiche `'STR '` ID `1000` (`sample-size`), `1001` (`sample-rate`) e `1002` (`channels`).
   - **File Sidecar AppleDouble (`._nomefile`)**: se i file provengono da dischi ExFAT/FAT32/NTFS o archivi ZIP (`__MACOSX/._`), estrae automaticamente il Resource Fork e il Finder Info (`Sd2f`) dal file `._`.
   - **Header MacBinary**: supporta anche i file `.sd2` incapsulati in formato MacBinary I/II/III.
   - **Analisi Euristica + Controllo Manuale**: se il Resource Fork è andato perso, stima automaticamente profondità in bit (`16-bit` vs `24-bit` Big-Endian) e canali (`Mono` vs `Stereo`) e consente di modificare manualmente Sample Rate, Bit Depth e Canali per singolo file o in blocco.

2. **Metadati Pro Tools & Broadcast WAV (`bext`, `cue `/`LIST-adtl`, `smpl`)** *(Novità v1.3.0)*:
   - **Broadcast WAV (`bext`, EBU Tech 3285 v1)**: preserva il timestamp di sessione Pro Tools (`ddRL` Original TimeStamp con fallback a User TimeStamp), data/ora di creazione e commento `sdDD` per lo **Spot to Original Time Stamp** in Pro Tools, Logic Pro, Cubase, Reaper, Nuendo, ecc.
   - **Regioni (`ddRL`) e Marker (`sdML`)**: incorporati nei chunk standard WAV `cue ` + `LIST/adtl` (`labl` + `ltxt`), escludendo automaticamente la regione whole-file di Pro Tools.
   - **Loop Audio (`sdLL`) e Nota MIDI (`STR 2356`)**: esportati nel chunk `smpl` (Forward e Ping-Pong/Alternating).
   - **Modalità Smart Auto / Sempre BWF / Disattivo**: selezionabile da interfaccia (`Metadati DAW`) o da CLI (`--metadata auto|bwf|off`), più ispezione rapida con `--inspect`.

3. **Gestione Coppie Split Stereo (`.L` / `.R`)**:
   - Riconosce automaticamente le coppie Pro Tools / Sound Designer II (`Traccia.L` + `Traccia.R`, `Traccia.L.sd2` + `Traccia.R.sd2`, `Traccia_L.sd2` + `Traccia_R.sd2`) e le unisce in un unico file **WAV Stereo** interleaved, preservando i metadati DAW (con priorità a `.L`, fallback automatico a `.R` e avviso non bloccante in caso di discrepanza tra i timestamp L/R).

4. **Anteprima Audio Integrata**:
   - Pulsante **Play/Stop** accanto a ogni file per ascoltare immediatamente l'audio SD2 prima della conversione (su macOS, Windows e Linux).

5. **Interfaccia Bilingue (Italiano / English)**:
   - Selettore rapido `IT | EN` nella barra superiore (e su macOS anche menu nativo `Lingua (Language)` con scorciatoie `⌘1` / `⌘2`).

## 📥 Download & Installazione

Vai nella sezione **[Releases](../../releases)** di questo repository GitHub e scarica il pacchetto per il tuo sistema operativo:

- **macOS (`SD2-to-WAV-Converter-macOS.zip`)**:
  Estrai **`SD2 to WAV Converter.app`** e trascinala in **`/Applications`**.
  > **Nota macOS Gatekeeper:** Al primo avvio fai **Clic destro (o Ctrl+Clic) → Apri**, oppure esegui da Terminale:
  > `xattr -cr "/Applications/SD2 to WAV Converter.app"`
- **Windows x64 (`SD2-to-WAV-Converter-Windows-x64.zip`)**:
  Estrai lo ZIP e avvia **`SD2-to-WAV-Converter.exe`** (interfaccia grafica) oppure usa **`sd2wav.exe`** da PowerShell/CMD. Nessuna installazione o dipendenza richiesta.
- **Linux x64 (`SD2-to-WAV-Converter-Linux-x64.tar.gz`)**:
  Estrai l'archivio ed esegui `./sd2-to-wav-converter` (GUI) oppure `./sd2wav` (CLI). Include anche il file launcher `sd2-to-wav-converter.desktop`.

### Esempi CLI (`sd2wav`)
```bash
# Ispeziona formato, Timecode BWF, regioni, marker e loop senza convertire
sd2wav --inspect Sessione_PT/

# Conversione batch con metadati DAW automatici (default: auto)
sd2wav -o ./wav_out Sessione_PT/

# Forza intestazione Broadcast WAV (bext) anche su file SD2 senza ddRL
sd2wav --metadata bwf -o ./wav_out Traccia.sd2

# Solo PCM puro senza metadati extra
sd2wav --metadata off Traccia.sd2
```

## 🛠️ Compilazione da Codice Sorgente

### macOS (App nativa SwiftUI)
Non richiede Xcode completo: basta avere i **Command Line Tools** di macOS (`swiftc`).

```zsh
git clone https://github.com/luciolibero/sd2-to-wav-converter.git
cd sd2-to-wav-converter
./build.sh
open "SD2 to WAV Converter.app"
```

### Windows & Linux (App nativa Rust GUI + CLI)
Richiede la toolchain [Rust](https://rustup.rs) (`cargo`). Su Linux (Ubuntu/Debian) installa prima `libasound2-dev libgtk-3-dev libxkbcommon-dev`.

```bash
git clone https://github.com/luciolibero/sd2-to-wav-converter.git
cd sd2-to-wav-converter
cargo build --release --manifest-path cross-platform/Cargo.toml
```

Gli eseguibili compilati saranno in `cross-platform/target/release/` (`sd2-to-wav-converter` e `sd2wav`).

## ☕ Supporta il Progetto

Se quest'app ti è utile, puoi offrirmi un caffè su Ko-fi:

[![Supporta su Ko-fi](https://ko-fi.com/img/githubbutton_sm.svg)](https://ko-fi.com/lucio54341)

---

# 🇬🇧 English Documentation

A native cross-platform application for **macOS** (SwiftUI), **Windows**, and **Linux** (Rust native Drag & Drop GUI + **CLI** tool) created by **CQLab** to convert legacy **Sound Designer II (`.sd2`)** audio files into standard **WAV (`.wav`)** files while preserving **100% of the original audio characteristics** (zero resampling, zero quality loss, 1:1 bit-perfect PCM conversion).

Includes instant **Italian 🇮🇹 / English 🇬🇧** language switching.

## ✨ Key Features (EN)

1. **Automatic Original SD2 Metadata Extraction**:
   - **Native macOS Resource Fork** (`com.apple.ResourceFork` / `..namedfork/rsrc`) & **Windows NTFS Alternate Data Streams** (`:AFP_Resource` / `:com.apple.ResourceFork`): parses classic Mac OS `'STR '` resources ID `1000` (`sample-size`), `1001` (`sample-rate`), and `1002` (`channels`).
   - **AppleDouble Sidecar Files (`._filename`)**: automatically extracts the Resource Fork and Finder Info (`Sd2f`) from `._` or `__MACOSX/._` files when SD2 files come from ExFAT/FAT32/NTFS drives or ZIP archives.
   - **MacBinary Header Support**: detects and parses MacBinary I/II/III wrapped SD2 files.
   - **Heuristic PCM Analyzer + Manual Override**: when a file's Resource Fork has been stripped, automatically analyzes Big-Endian sample continuity to estimate Bit Depth (`16-bit` vs `24-bit`) and Channels (`Mono` vs `Stereo`), while allowing manual per-file or batch adjustments.

2. **Pro Tools & Broadcast WAV DAW Metadata (`bext`, `cue `/`LIST-adtl`, `smpl`)** *(New in v1.3.0)*:
   - **Broadcast WAV (`bext`, EBU Tech 3285 v1)**: preserves Pro Tools session timestamps (`ddRL` Original TimeStamp with fallback to User TimeStamp), origination date/time, and `sdDD` comment for **Spot to Original Time Stamp** in Pro Tools, Logic Pro, Cubase, Reaper, Nuendo, etc.
   - **Sub-Regions (`ddRL`) & Markers (`sdML`)**: embedded as standard WAV `cue ` + `LIST/adtl` (`labl` + `ltxt`) chunks while automatically filtering out the Pro Tools whole-file region.
   - **Audio Loops (`sdLL`) & MIDI Root Note (`STR 2356`)**: exported to standard WAV `smpl` chunks (Forward and Alternating/Ping-Pong loops).
   - **Smart Auto / Always BWF / Off Modes**: configurable from the GUI toolbar (`DAW Metadata`) or CLI (`--metadata auto|bwf|off`), plus non-destructive inspection via `--inspect`.

3. **Split Stereo (`.L` / `.R`) Pair Merging**:
   - Automatically detects Pro Tools / Sound Designer II split stereo pairs (`Track.L` + `Track.R`, `Track.L.sd2` + `Track.R.sd2`, `Track_L.sd2` + `Track_R.sd2`) and interleaves them losslessly into a single Stereo WAV file while merging DAW metadata (`.L` priority with automatic `.R` fallback and non-blocking warning on L/R timestamp mismatch).

4. **Built-in Real-Time Audio Preview**:
   - Click **Play/Stop** next to any file in the list to audition the SD2 stream directly before converting.

5. **Bit-Perfect Lossless Conversion**:
   - Converts Big-Endian signed PCM (`I8`, `BEI16`, `BEI24`, `BEI32`) to standard RIFF WAVE (`UI8`, `LEI16`, `LEI24`, `LEI32`), automatically upgrading to **RF64** if an output file exceeds 4 GB.

## 📥 Download

Grab the pre-built package for your platform from **[Releases](../../releases)**:
- **macOS**: `SD2-to-WAV-Converter-macOS.zip`
- **Windows (x64)**: `SD2-to-WAV-Converter-Windows-x64.zip` (`SD2-to-WAV-Converter.exe` + `sd2wav.exe`)
- **Linux (x64)**: `SD2-to-WAV-Converter-Linux-x64.tar.gz` (`sd2-to-wav-converter` + `sd2wav` + `.desktop`)

## 🛠️ Building from Source

**macOS (SwiftUI):**
```zsh
./build.sh
open "SD2 to WAV Converter.app"
```

**Windows & Linux (Rust):**
```bash
cargo build --release --manifest-path cross-platform/Cargo.toml
```

## ☕ Support the Project

If you find this app helpful, consider supporting **CQLab** on Ko-fi:

[![Support on Ko-fi](https://ko-fi.com/img/githubbutton_sm.svg)](https://ko-fi.com/lucio54341)

## 📄 License

MIT License — Copyright © 2026 **CQLab**.
