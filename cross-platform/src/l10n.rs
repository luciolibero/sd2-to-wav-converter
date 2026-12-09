use crate::core::SD2MetadataSource;

pub const KOFI_URL: &str = "https://ko-fi.com/lucio54341";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppLanguage {
    It,
    En,
}

impl AppLanguage {
    pub fn detect_default() -> Self {
        if let Some(locale) = sys_locale::get_locale() {
            if locale.to_lowercase().starts_with("en") {
                return Self::En;
            }
        }
        Self::It
    }
}

#[derive(Debug, Clone, Copy)]
pub struct L10n {
    pub lang: AppLanguage,
}

impl L10n {
    pub fn new(lang: AppLanguage) -> Self {
        Self { lang }
    }

    fn is_it(&self) -> bool {
        self.lang == AppLanguage::It
    }

    pub fn window_title(&self) -> &'static str {
        "SD2 to WAV Converter — CQLab"
    }

    pub fn header_title(&self) -> &'static str {
        if self.is_it() {
            "Convertitore Sound Designer II (SD2) → WAV"
        } else {
            "Sound Designer II (SD2) → WAV Converter"
        }
    }

    pub fn header_subtitle(&self) -> &'static str {
        if self.is_it() {
            "Conversione bit-perfect 1:1 senza perdita di qualità • Resource Fork, AppleDouble (._) e Split Stereo (.L/.R)"
        } else {
            "Bit-perfect 1:1 lossless conversion • Resource Fork, AppleDouble (._) & Split Stereo (.L/.R)"
        }
    }

    pub fn add_files_button(&self) -> &'static str {
        if self.is_it() {
            "+ Aggiungi File…"
        } else {
            "+ Add Files…"
        }
    }

    pub fn add_folder_button(&self) -> &'static str {
        if self.is_it() {
            "+ Cartella…"
        } else {
            "+ Folder…"
        }
    }

    pub fn clear_button(&self) -> &'static str {
        if self.is_it() { "Svuota" } else { "Clear" }
    }

    pub fn merge_split_stereo_toggle(&self) -> &'static str {
        if self.is_it() {
            "Unisci coppie Split Stereo (.L / .R) in WAV Stereo"
        } else {
            "Merge Split Stereo pairs (.L / .R) into Stereo WAV"
        }
    }

    pub fn preserve_timestamps_toggle(&self) -> &'static str {
        if self.is_it() {
            "Mantieni data modifica originale"
        } else {
            "Preserve original modification date"
        }
    }

    pub fn daw_metadata_label(&self) -> &'static str {
        if self.is_it() {
            "Metadati DAW:"
        } else {
            "DAW Metadata:"
        }
    }

    pub fn metadata_mode_auto(&self) -> &'static str {
        if self.is_it() {
            "Auto (BWF + Marker)"
        } else {
            "Auto (BWF + Markers)"
        }
    }

    pub fn metadata_mode_force_bwf(&self) -> &'static str {
        if self.is_it() {
            "Sempre BWF (bext)"
        } else {
            "Always BWF (bext)"
        }
    }

    pub fn metadata_mode_off(&self) -> &'static str {
        if self.is_it() {
            "Disattivo (Solo PCM)"
        } else {
            "Off (PCM Only)"
        }
    }

    pub fn regions_badge(&self, count: usize) -> String {
        if self.is_it() {
            if count == 1 {
                "1 Regione".to_string()
            } else {
                format!("{} Regioni", count)
            }
        } else if count == 1 {
            "1 Region".to_string()
        } else {
            format!("{} Regions", count)
        }
    }

    pub fn markers_badge(&self, count: usize) -> String {
        if self.is_it() {
            format!("{} Marker", count)
        } else if count == 1 {
            "1 Marker".to_string()
        } else {
            format!("{} Markers", count)
        }
    }

    pub fn loops_badge(&self, count: usize) -> String {
        if self.is_it() {
            format!("{} Loop", count)
        } else if count == 1 {
            "1 Loop".to_string()
        } else {
            format!("{} Loops", count)
        }
    }

    pub fn split_tc_mismatch_warning(&self, left_tc: &str, right_tc: &str) -> String {
        if self.is_it() {
            format!(
                "Attenzione: timestamp BWF diverso tra L ({}) e R ({}) — usato L",
                left_tc, right_tc
            )
        } else {
            format!(
                "Warning: BWF timestamp differs between L ({}) and R ({}) — using L",
                left_tc, right_tc
            )
        }
    }

    pub fn wav_destination_label(&self) -> &'static str {
        if self.is_it() {
            "Destinazione WAV:"
        } else {
            "WAV Destination:"
        }
    }

    pub fn same_folder_option(&self) -> &'static str {
        if self.is_it() {
            "Stessa cartella del file SD2"
        } else {
            "Same folder as SD2 file"
        }
    }

    pub fn custom_folder_option(&self) -> &'static str {
        if self.is_it() {
            "Cartella personalizzata"
        } else {
            "Custom folder"
        }
    }

    pub fn choose_folder_button(&self) -> &'static str {
        if self.is_it() { "Scegli…" } else { "Choose…" }
    }

    pub fn fallback_defaults_label(&self) -> &'static str {
        if self.is_it() {
            "Valori predefiniti se il Resource Fork è assente:"
        } else {
            "Default fallback if Resource Fork is missing:"
        }
    }

    pub fn channels_label(&self) -> &'static str {
        if self.is_it() { "Canali:" } else { "Channels:" }
    }

    pub fn apply_fallback_button(&self) -> &'static str {
        if self.is_it() {
            "Applica ai file senza Resource Fork"
        } else {
            "Apply to files without Resource Fork"
        }
    }

    pub fn drop_zone_title(&self) -> &'static str {
        if self.is_it() {
            "Trascina qui i file Sound Designer II (.sd2) o una cartella"
        } else {
            "Drag & drop Sound Designer II (.sd2) files or a folder here"
        }
    }

    pub fn drop_zone_subtitle(&self) -> &'static str {
        if self.is_it() {
            "I parametri originali (Sample Rate, Bit Depth e Canali) vengono letti automaticamente\ndai file sidecar ._ (AppleDouble), da MacBinary, dagli stream NTFS o tramite stima PCM."
        } else {
            "Original parameters (Sample Rate, Bit Depth, and Channels) are automatically read\nfrom ._ (AppleDouble) sidecar files, MacBinary headers, NTFS streams, or PCM analysis."
        }
    }

    pub fn browse_files_button(&self) -> &'static str {
        if self.is_it() {
            "Sfoglia File SD2…"
        } else {
            "Browse SD2 Files…"
        }
    }

    pub fn browse_folder_button(&self) -> &'static str {
        if self.is_it() {
            "Sfoglia Cartella…"
        } else {
            "Browse Folder…"
        }
    }

    pub fn stop_preview_help(&self) -> &'static str {
        if self.is_it() {
            "Ferma anteprima audio"
        } else {
            "Stop audio preview"
        }
    }

    pub fn play_preview_help(&self) -> &'static str {
        if self.is_it() {
            "Ascolta anteprima del file SD2 (15s)"
        } else {
            "Listen to SD2 audio preview (15s)"
        }
    }

    pub fn split_stereo_badge(&self) -> &'static str {
        "Split Stereo L+R → Stereo WAV"
    }

    pub fn metadata_badge_text(&self, source: SD2MetadataSource) -> &'static str {
        match source {
            SD2MetadataSource::ResourceFork => "Resource Fork OK",
            SD2MetadataSource::AppleDouble => "AppleDouble ._ OK",
            SD2MetadataSource::MacBinary => "MacBinary OK",
            SD2MetadataSource::SplitPartner => {
                if self.is_it() {
                    "Metadati da coppia L/R"
                } else {
                    "Metadata from L/R pair"
                }
            }
            SD2MetadataSource::Heuristic => {
                if self.is_it() {
                    "Stima PCM (Verifica)"
                } else {
                    "PCM Estimate (Verify)"
                }
            }
            SD2MetadataSource::Manual => {
                if self.is_it() {
                    "Parametri Manuali"
                } else {
                    "Manual Parameters"
                }
            }
        }
    }

    pub fn duration_text(&self, formatted: &str) -> String {
        if self.is_it() {
            format!("Durata: {}", formatted)
        } else {
            format!("Duration: {}", formatted)
        }
    }

    pub fn pcm_frames_text(&self, count: u64) -> String {
        if self.is_it() {
            format!("{} frame PCM", count)
        } else {
            format!("{} PCM frames", count)
        }
    }

    pub fn status_ready(&self) -> &'static str {
        if self.is_it() { "Pronto" } else { "Ready" }
    }

    pub fn status_converting(&self) -> &'static str {
        if self.is_it() {
            "In corso…"
        } else {
            "Converting…"
        }
    }

    pub fn show_wav_button(&self) -> &'static str {
        if self.is_it() {
            "Apri Cartella"
        } else {
            "Open Folder"
        }
    }

    pub fn status_error(&self) -> &'static str {
        if self.is_it() { "Errore" } else { "Error" }
    }

    pub fn remove_item_help(&self) -> &'static str {
        if self.is_it() {
            "Rimuovi dalla lista"
        } else {
            "Remove from list"
        }
    }

    pub fn footer_signature(&self) -> &'static str {
        if self.is_it() {
            "Realizzato da CQLab • Motore Audio PCM Lossless 1:1"
        } else {
            "Built by CQLab • 1:1 Lossless PCM Audio Engine"
        }
    }

    pub fn kofi_button_title(&self) -> &'static str {
        if self.is_it() {
            "Supporta su Ko-fi"
        } else {
            "Support on Ko-fi"
        }
    }

    pub fn kofi_button_help(&self) -> &'static str {
        if self.is_it() {
            "Supporta CQLab su Ko-fi (ko-fi.com/lucio54341)"
        } else {
            "Support CQLab on Ko-fi (ko-fi.com/lucio54341)"
        }
    }

    pub fn convert_button_title(&self, count: usize) -> String {
        if self.is_it() {
            if count <= 1 {
                "Converti in WAV".to_string()
            } else {
                format!("Converti Tutti in WAV ({})", count)
            }
        } else if count <= 1 {
            "Convert to WAV".to_string()
        } else {
            format!("Convert All to WAV ({})", count)
        }
    }

    pub fn status_empty_initial(&self) -> &'static str {
        if self.is_it() {
            "Trascina qui i tuoi file .sd2 o intere cartelle per iniziare."
        } else {
            "Drag & drop your .sd2 files or folders here to begin."
        }
    }

    pub fn status_cleared(&self) -> &'static str {
        if self.is_it() {
            "Lista svuotata. Trascina qui i file .sd2 per iniziare."
        } else {
            "List cleared. Drag & drop .sd2 files here to begin."
        }
    }

    pub fn status_no_new_files(&self) -> &'static str {
        if self.is_it() {
            "Nessun nuovo file SD2 trovato nella selezione."
        } else {
            "No new SD2 files found in the selection."
        }
    }

    pub fn status_fallback_applied(&self) -> &'static str {
        if self.is_it() {
            "Parametri predefiniti applicati ai file privi di Resource Fork."
        } else {
            "Default parameters applied to files missing a Resource Fork."
        }
    }

    pub fn status_ready_summary(&self, total: usize, split_count: usize, rsrc_count: usize) -> String {
        if self.is_it() {
            if split_count > 0 {
                format!(
                    "{} conversioni pronte ({} coppie Split Stereo .L/.R unite, {} con metadati originali).",
                    total, split_count, rsrc_count
                )
            } else {
                format!(
                    "{} file pronti per la conversione ({} con metadati originali).",
                    total, rsrc_count
                )
            }
        } else if split_count > 0 {
            format!(
                "{} conversions ready ({} Split Stereo .L/.R pairs merged, {} with original metadata).",
                total, split_count, rsrc_count
            )
        } else {
            format!(
                "{} files ready for conversion ({} with original metadata).",
                total, rsrc_count
            )
        }
    }

    pub fn status_converting_item(&self, index: usize, total: usize, name: &str) -> String {
        if self.is_it() {
            format!("Conversione in corso ({}/{}): {}...", index, total, name)
        } else {
            format!("Converting ({}/{}): {}...", index, total, name)
        }
    }

    pub fn status_completed_summary(&self, success_count: usize, fail_count: usize) -> String {
        if self.is_it() {
            if fail_count == 0 {
                format!(
                    "Conversione completata con successo: {} file WAV creati (identici agli originali).",
                    success_count
                )
            } else {
                format!(
                    "Completati: {} riusciti, {} con errori.",
                    success_count, fail_count
                )
            }
        } else if fail_count == 0 {
            format!(
                "Conversion completed successfully: {} WAV files created (identical to originals).",
                success_count
            )
        } else {
            format!(
                "Finished: {} succeeded, {} failed.",
                success_count, fail_count
            )
        }
    }

    pub fn drop_overlay_hint(&self) -> &'static str {
        if self.is_it() {
            "Rilascia qui i file o le cartelle SD2"
        } else {
            "Release SD2 files or folders here"
        }
    }
}
