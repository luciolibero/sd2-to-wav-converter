import Foundation

/// Lingue supportate dall'applicazione (Italiano e Inglese)
public enum AppLanguage: String, CaseIterable, Identifiable, Codable, Sendable {
    case it = "it"
    case en = "en"

    public var id: String { rawValue }

    public var displayName: String {
        switch self {
        case .it: return "Italiano (IT)"
        case .en: return "English (EN)"
        }
    }

    public var shortLabel: String {
        switch self {
        case .it: return "🇮🇹 IT"
        case .en: return "🇬🇧 EN"
        }
    }

    public static func detectDefault() -> AppLanguage {
        if let saved = UserDefaults.standard.string(forKey: "SD2AppLanguage"),
           let lang = AppLanguage(rawValue: saved) {
            return lang
        }
        let preferred = Locale.preferredLanguages.first?.lowercased() ?? "it"
        return preferred.hasPrefix("en") ? .en : .it
    }
}

/// Dizionario centralizzato di tutte le stringhe dell'interfaccia e dei menu macOS (IT / EN)
public struct L10n {
    public let lang: AppLanguage

    public init(_ lang: AppLanguage) {
        self.lang = lang
    }

    // MARK: - Barra dei Menu macOS & Finestra

    public var windowTitle: String {
        lang == .it
            ? "SD2 to WAV Converter — CQLab"
            : "SD2 to WAV Converter — CQLab"
    }

    public var menuAbout: String {
        lang == .it
            ? "Informazioni su SD2 to WAV — CQLab"
            : "About SD2 to WAV — CQLab"
    }

    public var menuSupportKofi: String {
        lang == .it
            ? "Supporta su Ko-fi…"
            : "Support on Ko-fi…"
    }

    public var menuQuit: String {
        lang == .it
            ? "Esci da SD2 to WAV — CQLab"
            : "Quit SD2 to WAV — CQLab"
    }

    public var menuFile: String {
        lang == .it ? "File" : "File"
    }

    public var menuOpenFiles: String {
        lang == .it ? "Aggiungi File o Cartelle…" : "Add Files or Folders…"
    }

    public var menuConvertAll: String {
        lang == .it ? "Converti Tutti in WAV" : "Convert All to WAV"
    }

    public var menuClearList: String {
        lang == .it ? "Svuota Lista" : "Clear List"
    }

    public var menuLanguage: String {
        lang == .it ? "Lingua (Language)" : "Language (Lingua)"
    }

    public var aboutCredits: String {
        lang == .it
            ? "Ideato e realizzato da CQLab\nConversione Bit-Perfect Sound Designer II (.sd2) → WAV (.wav)\nSupporta il progetto su Ko-fi: https://ko-fi.com/lucio54341"
            : "Created & built by CQLab\nBit-Perfect Sound Designer II (.sd2) → WAV (.wav) Converter\nSupport the project on Ko-fi: https://ko-fi.com/lucio54341"
    }

    public var aboutCopyright: String {
        lang == .it
            ? "© 2026 CQLab. Tutti i diritti riservati."
            : "© 2026 CQLab. All rights reserved."
    }

    // MARK: - Header Principale

    public var headerTitle: String {
        lang == .it
            ? "Convertitore Sound Designer II (SD2) → WAV"
            : "Sound Designer II (SD2) → WAV Converter"
    }

    public var headerSubtitle: String {
        lang == .it
            ? "Conversione bit-perfect 1:1 senza perdita di qualità • Resource Fork, AppleDouble (._) e Split Stereo (.L/.R)"
            : "Bit-perfect 1:1 lossless conversion • Resource Fork, AppleDouble (._) & Split Stereo (.L/.R)"
    }

    public var addFilesButton: String {
        lang == .it ? "Aggiungi File o Cartelle…" : "Add Files or Folders…"
    }

    public var clearButton: String {
        lang == .it ? "Svuota" : "Clear"
    }

    // MARK: - Barra Opzioni

    public var mergeSplitStereoToggle: String {
        lang == .it
            ? "Unisci coppie Split Stereo (.L / .R) in WAV Stereo"
            : "Merge Split Stereo pairs (.L / .R) into Stereo WAV"
    }

    public var preserveTimestampsToggle: String {
        lang == .it
            ? "Mantieni data creazione/modifica originale"
            : "Preserve original creation/modification dates"
    }

    public var dawMetadataLabel: String {
        lang == .it ? "Metadati DAW:" : "DAW Metadata:"
    }

    public var metadataModeAuto: String {
        lang == .it ? "Auto (BWF + Marker)" : "Auto (BWF + Markers)"
    }

    public var metadataModeForceBwf: String {
        lang == .it ? "Sempre BWF (bext)" : "Always BWF (bext)"
    }

    public var metadataModeOff: String {
        lang == .it ? "Disattivo (Solo PCM)" : "Off (PCM Only)"
    }

    public func regionsBadge(_ count: Int) -> String {
        if lang == .it {
            return count == 1 ? "1 Regione" : "\(count) Regioni"
        } else {
            return count == 1 ? "1 Region" : "\(count) Regions"
        }
    }

    public func markersBadge(_ count: Int) -> String {
        if lang == .it {
            return "\(count) Marker"
        } else {
            return count == 1 ? "1 Marker" : "\(count) Markers"
        }
    }

    public func loopsBadge(_ count: Int) -> String {
        if lang == .it {
            return "\(count) Loop"
        } else {
            return count == 1 ? "1 Loop" : "\(count) Loops"
        }
    }

    public func splitTCMismatchWarning(leftTC: String, rightTC: String) -> String {
        if lang == .it {
            return "Attenzione: timestamp BWF diverso tra L (\(leftTC)) e R (\(rightTC)) — usato L"
        } else {
            return "Warning: BWF timestamp differs between L (\(leftTC)) and R (\(rightTC)) — using L"
        }
    }

    public var wavDestinationLabel: String {
        lang == .it ? "Destinazione WAV:" : "WAV Destination:"
    }

    public var sameFolderOption: String {
        lang == .it ? "Stessa cartella del file SD2" : "Same folder as SD2 file"
    }

    public var customFolderOption: String {
        lang == .it ? "Cartella personalizzata" : "Custom folder"
    }

    public var chooseFolderButton: String {
        lang == .it ? "Scegli…" : "Choose…"
    }

    public var fallbackDefaultsLabel: String {
        lang == .it
            ? "Valori predefiniti se il Resource Fork è assente:"
            : "Default fallback if Resource Fork is missing:"
    }

    public var channelsLabel: String {
        lang == .it ? "Canali:" : "Channels:"
    }

    public var applyFallbackButton: String {
        lang == .it
            ? "Applica ai file senza Resource Fork"
            : "Apply to files without Resource Fork"
    }

    // MARK: - Zona Drag & Drop Vuota

    public var dropZoneTitle: String {
        lang == .it
            ? "Trascina qui i file Sound Designer II (.sd2) o una cartella"
            : "Drag & drop Sound Designer II (.sd2) files or a folder here"
    }

    public var dropZoneSubtitle: String {
        lang == .it
            ? "I parametri originali (Sample Rate, Bit Depth e Canali) vengono letti automaticamente\ndal Resource Fork Mac, dai file sidecar ._ (AppleDouble) o dall'header MacBinary."
            : "Original parameters (Sample Rate, Bit Depth, and Channels) are automatically read\nfrom the Mac Resource Fork, ._ (AppleDouble) sidecar files, or MacBinary header."
    }

    public var browseFilesButton: String {
        lang == .it ? "Sfoglia File o Cartelle…" : "Browse Files or Folders…"
    }

    // MARK: - Righe Lista File e Badge

    public var stopPreviewHelp: String {
        lang == .it ? "Ferma anteprima audio" : "Stop audio preview"
    }

    public var playPreviewHelp: String {
        lang == .it ? "Ascolta anteprima del file SD2" : "Listen to SD2 audio preview"
    }

    public var splitStereoBadge: String {
        lang == .it ? "Split Stereo L+R → Stereo WAV" : "Split Stereo L+R → Stereo WAV"
    }

    public func metadataBadgeText(for source: SD2MetadataSource) -> String {
        switch source {
        case .resourceFork:
            return "Resource Fork OK"
        case .appleDouble:
            return "AppleDouble ._ OK"
        case .macBinary:
            return "MacBinary OK"
        case .splitPartner:
            return lang == .it ? "Metadati da coppia L/R" : "Metadata from L/R pair"
        case .heuristic:
            return lang == .it ? "Stima PCM (Verifica parametri)" : "PCM Estimate (Verify params)"
        case .manual:
            return lang == .it ? "Parametri Manuali" : "Manual Parameters"
        }
    }

    public func durationText(_ formatted: String) -> String {
        lang == .it ? "Durata: \(formatted)" : "Duration: \(formatted)"
    }

    public func pcmFramesText(_ count: UInt64) -> String {
        lang == .it ? "\(count) frame PCM" : "\(count) PCM frames"
    }

    public var sampleRateHelp: String {
        lang == .it ? "Frequenza di campionamento (Sample Rate)" : "Sample Rate (Hz)"
    }

    public var bitDepthHelp: String {
        lang == .it ? "Profondità in bit (Bit Depth)" : "Bit Depth"
    }

    public var channelsHelp: String {
        lang == .it ? "Numero di canali" : "Number of channels"
    }

    public var statusReady: String {
        lang == .it ? "Pronto" : "Ready"
    }

    public var statusConverting: String {
        lang == .it ? "In corso…" : "Converting…"
    }

    public var showWAVButton: String {
        lang == .it ? "Mostra WAV" : "Reveal WAV"
    }

    public var statusError: String {
        lang == .it ? "Errore" : "Error"
    }

    public var removeItemHelp: String {
        lang == .it ? "Rimuovi dalla lista" : "Remove from list"
    }

    // MARK: - Footer e Messaggi di Stato

    public var footerSignature: String {
        lang == .it
            ? "Realizzato da CQLab • Motore Audio PCM Lossless 1:1"
            : "Built by CQLab • 1:1 Lossless PCM Audio Engine"
    }

    public var kofiButtonTitle: String {
        lang == .it ? "Supporta su Ko-fi" : "Support on Ko-fi"
    }

    public var kofiButtonHelp: String {
        lang == .it
            ? "Supporta CQLab su Ko-fi (ko-fi.com/lucio54341)"
            : "Support CQLab on Ko-fi (ko-fi.com/lucio54341)"
    }

    public func convertButtonTitle(count: Int) -> String {
        if lang == .it {
            return count <= 1 ? "Converti in WAV" : "Converti Tutti in WAV (\(count))"
        } else {
            return count <= 1 ? "Convert to WAV" : "Convert All to WAV (\(count))"
        }
    }

    public var statusEmptyInitial: String {
        lang == .it
            ? "Trascina qui i tuoi file .sd2 o intere cartelle per iniziare."
            : "Drag & drop your .sd2 files or folders here to begin."
    }

    public var statusCleared: String {
        lang == .it
            ? "Lista svuotata. Trascina qui i file .sd2 per iniziare."
            : "List cleared. Drag & drop .sd2 files here to begin."
    }

    public var statusNoNewFiles: String {
        lang == .it
            ? "Nessun nuovo file SD2 trovato nella selezione."
            : "No new SD2 files found in the selection."
    }

    public var statusFallbackApplied: String {
        lang == .it
            ? "Parametri predefiniti applicati ai file privi di Resource Fork."
            : "Default parameters applied to files missing a Resource Fork."
    }

    public func statusReadySummary(total: Int, splitCount: Int, rsrcCount: Int) -> String {
        if lang == .it {
            if splitCount > 0 {
                return "\(total) conversioni pronte (\(splitCount) coppie Split Stereo .L/.R unite, \(rsrcCount) con metadati originali)."
            } else {
                return "\(total) file pronti per la conversione (\(rsrcCount) con metadati originali)."
            }
        } else {
            if splitCount > 0 {
                return "\(total) conversions ready (\(splitCount) Split Stereo .L/.R pairs merged, \(rsrcCount) with original metadata)."
            } else {
                return "\(total) files ready for conversion (\(rsrcCount) with original metadata)."
            }
        }
    }

    public func statusConvertingItem(index: Int, total: Int, name: String) -> String {
        lang == .it
            ? "Conversione in corso (\(index)/\(total)): \(name)..."
            : "Converting (\(index)/\(total)): \(name)..."
    }

    public func statusCompletedSummary(successCount: Int, failCount: Int) -> String {
        if lang == .it {
            if failCount == 0 {
                return "Conversione completata con successo: \(successCount) file WAV creati (identici agli originali)."
            } else {
                return "Completati: \(successCount) riusciti, \(failCount) con errori."
            }
        } else {
            if failCount == 0 {
                return "Conversion completed successfully: \(successCount) WAV files created (identical to originals)."
            } else {
                return "Finished: \(successCount) succeeded, \(failCount) failed."
            }
        }
    }

    // MARK: - Pannelli di Sistema NSOpenPanel

    public var openPanelSelectFilesTitle: String {
        lang == .it
            ? "Seleziona file Sound Designer II (.sd2) o cartelle"
            : "Select Sound Designer II (.sd2) files or folders"
    }

    public var openPanelSelectOutputTitle: String {
        lang == .it
            ? "Scegli la cartella di destinazione per i file WAV"
            : "Choose the destination folder for WAV files"
    }
}
