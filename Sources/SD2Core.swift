import Foundation
import Darwin

// MARK: - Modelli Dati SD2

/// Fonte da cui sono stati letti i metadati del file Sound Designer II
public enum SD2MetadataSource: String, Codable, Sendable {
    case resourceFork = "Resource Fork (Nativo)"
    case appleDouble = "AppleDouble (._ file)"
    case macBinary = "MacBinary Header"
    case splitPartner = "Ereditato da coppia L/R"
    case heuristic = "Stima Automatica (No Rsrc)"
    case manual = "Impostato Manualmente"

    public var hasOriginalMetadata: Bool {
        switch self {
        case .resourceFork, .appleDouble, .macBinary, .splitPartner:
            return true
        case .heuristic, .manual:
            return false
        }
    }
}

/// Parametri audio estratti o impostati per un file SD2
public struct SD2AudioFormat: Equatable, Codable, Sendable {
    /// Dimensione del campione in byte (1 = 8-bit, 2 = 16-bit, 3 = 24-bit, 4 = 32-bit)
    public var bytesPerSample: Int
    /// Frequenza di campionamento in Hz (es. 44100, 48000, 88200, 96000)
    public var sampleRate: Int
    /// Numero di canali (1 = Mono, 2 = Stereo, ecc.)
    public var channels: Int

    public var bitsPerSample: Int {
        bytesPerSample * 8
    }

    public var channelDescription: String {
        switch channels {
        case 1: return "Mono (1 ch)"
        case 2: return "Stereo (2 ch)"
        default: return "\(channels) ch"
        }
    }

    public init(bytesPerSample: Int = 2, sampleRate: Int = 44100, channels: Int = 2) {
        self.bytesPerSample = max(1, min(4, bytesPerSample))
        self.sampleRate = max(1000, sampleRate)
        self.channels = max(1, channels)
    }
}

/// Modalità di esportazione metadati DAW nei file WAV generati
public enum WAVMetadataMode: String, CaseIterable, Identifiable, Codable, Sendable {
    case auto = "auto"
    case forceBwf = "bwf"
    case off = "off"

    public var id: String { rawValue }

    public static func fromCLIString(_ str: String) -> WAVMetadataMode? {
        switch str.lowercased() {
        case "auto": return .auto
        case "bwf", "force", "force-bwf", "always": return .forceBwf
        case "off", "none", "pcm": return .off
        default: return nil
        }
    }
}

/// Tipo di loop audio estratto dalla risorsa SD2 `'sdLL'`
public enum SD2LoopType: String, Codable, Sendable {
    case forward
    case alternating

    public var wavSmplType: UInt32 {
        switch self {
        case .forward: return 0
        case .alternating: return 1
        }
    }
}

/// Regione estratta dalla risorsa Digidesign `'ddRL'`
public struct SD2Region: Equatable, Codable, Sendable {
    public let id: UInt32
    public let startFrame: UInt32
    public let stopFrame: UInt32
    public let syncFrame: UInt32
    public let name: String

    public var frameLength: UInt32 {
        stopFrame > startFrame ? (stopFrame - startFrame) : 0
    }
}

/// Marker estratto dalla risorsa Sound Designer II `'sdML'`
public struct SD2Marker: Equatable, Codable, Sendable {
    public let id: UInt16
    public let position: UInt32
    public let isText: Bool
    public let name: String
}

/// Loop audio estratto dalla risorsa Sound Designer II `'sdLL'`
public struct SD2Loop: Equatable, Codable, Sendable {
    public let index: UInt16
    public let startFrame: UInt32
    public let endFrame: UInt32
    public let loopType: SD2LoopType
    public let channel: UInt16
}

/// Metadati DAW completi estratti dal Resource Fork SD2 (`ddRL`, `sdML`, `sdLL`, `sdDD`, `STR 2356`)
public struct SD2RichMetadata: Equatable, Sendable {
    public var originalTimeStamp: UInt64?
    public var userTimeStamp: UInt64?
    public var regions: [SD2Region]
    public var markers: [SD2Marker]
    public var loops: [SD2Loop]
    public var comment: String?
    public var midiNote: UInt8?
    public var splitTimestampMismatch: (UInt64, UInt64)?

    public init(
        originalTimeStamp: UInt64? = nil,
        userTimeStamp: UInt64? = nil,
        regions: [SD2Region] = [],
        markers: [SD2Marker] = [],
        loops: [SD2Loop] = [],
        comment: String? = nil,
        midiNote: UInt8? = nil,
        splitTimestampMismatch: (UInt64, UInt64)? = nil
    ) {
        self.originalTimeStamp = originalTimeStamp
        self.userTimeStamp = userTimeStamp
        self.regions = regions
        self.markers = markers
        self.loops = loops
        self.comment = comment
        self.midiNote = midiNote
        self.splitTimestampMismatch = splitTimestampMismatch
    }

    public static func == (lhs: SD2RichMetadata, rhs: SD2RichMetadata) -> Bool {
        let sameMismatch: Bool
        switch (lhs.splitTimestampMismatch, rhs.splitTimestampMismatch) {
        case (nil, nil): sameMismatch = true
        case let (.some(a), .some(b)): sameMismatch = (a.0 == b.0 && a.1 == b.1)
        default: sameMismatch = false
        }
        return lhs.originalTimeStamp == rhs.originalTimeStamp
            && lhs.userTimeStamp == rhs.userTimeStamp
            && lhs.regions == rhs.regions
            && lhs.markers == rhs.markers
            && lhs.loops == rhs.loops
            && lhs.comment == rhs.comment
            && lhs.midiNote == rhs.midiNote
            && sameMismatch
    }

    /// Precedenza: Original TimeStamp, fallback a User TimeStamp se 0/assente
    public var effectiveTimeReference: UInt64? {
        if let orig = originalTimeStamp, orig > 0 { return orig }
        if let user = userTimeStamp, user > 0 { return user }
        return nil
    }

    public var hasBextSourceData: Bool {
        if effectiveTimeReference != nil { return true }
        if let c = comment, !c.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { return true }
        return false
    }

    public var hasAnyDAWMetadata: Bool {
        hasBextSourceData || !regions.isEmpty || !markers.isEmpty || !loops.isEmpty
    }

    public mutating func filterWholeFileRegions(totalFrames: UInt64) {
        regions = regions.filter { r in
            if r.id == 0 || r.stopFrame <= r.startFrame { return false }
            if totalFrames > 0 && r.startFrame == 0 && UInt64(r.stopFrame) >= totalFrames {
                return false
            }
            return true
        }
    }

    public static func mergeSplitStereo(left: SD2RichMetadata, right: SD2RichMetadata) -> SD2RichMetadata {
        let lTS = left.effectiveTimeReference
        let rTS = right.effectiveTimeReference
        let mismatch: (UInt64, UInt64)?
        if let l = lTS, let r = rTS, l != r {
            mismatch = (l, r)
        } else {
            mismatch = nil
        }

        let origTS = lTS != nil ? left.originalTimeStamp : right.originalTimeStamp
        let userTS = lTS != nil ? left.userTimeStamp : right.userTimeStamp
        let mergedRegions = !left.regions.isEmpty ? left.regions : right.regions
        let mergedMarkers = !left.markers.isEmpty ? left.markers : right.markers
        let mergedLoops = !left.loops.isEmpty ? left.loops : right.loops

        let leftComment = left.comment?.trimmingCharacters(in: .whitespacesAndNewlines)
        let rightComment = right.comment?.trimmingCharacters(in: .whitespacesAndNewlines)
        let mergedComment = (leftComment?.isEmpty == false) ? leftComment : ((rightComment?.isEmpty == false) ? rightComment : nil)

        return SD2RichMetadata(
            originalTimeStamp: origTS,
            userTimeStamp: userTS,
            regions: mergedRegions,
            markers: mergedMarkers,
            loops: mergedLoops,
            comment: mergedComment,
            midiNote: left.midiNote ?? right.midiNote,
            splitTimestampMismatch: mismatch
        )
    }
}

public func formatSamplesAsTimecode(_ samples: UInt64, sampleRate: Int) -> String {
    guard sampleRate > 0 else { return "00:00:00.000" }
    let totalMs = UInt64((Double(samples) / Double(sampleRate) * 1000.0).rounded())
    let hours = totalMs / 3_600_000
    let mins = (totalMs / 60_000) % 60
    let secs = (totalMs / 1_000) % 60
    let ms = totalMs % 1_000
    return String(format: "%02llu:%02llu:%02llu.%03llu", hours, mins, secs, ms)
}

/// Informazioni complete su un file SD2 analizzato
public struct SD2FileInfo: Sendable {
    public let url: URL
    public var format: SD2AudioFormat
    public var metadataSource: SD2MetadataSource
    /// Offset di inizio dei dati PCM nel file (0 per SD2 standard, 128 per MacBinary)
    public let dataOffset: UInt64
    /// Lunghezza in byte dei dati audio PCM
    public let dataByteCount: UInt64
    /// Tipo e Creatore Mac classico se rilevati (es. "Sd2f" / "sd2a")
    public let macFileType: String?
    public let macCreator: String?
    /// Eventuale commento o info extra dal Resource Fork
    public let extraInfo: String?
    /// Metadati DAW estratti da ddRL, sdML, sdLL, sdDD
    public var richMetadata: SD2RichMetadata

    public init(
        url: URL,
        format: SD2AudioFormat,
        metadataSource: SD2MetadataSource,
        dataOffset: UInt64,
        dataByteCount: UInt64,
        macFileType: String?,
        macCreator: String?,
        extraInfo: String?,
        richMetadata: SD2RichMetadata = SD2RichMetadata()
    ) {
        self.url = url
        self.format = format
        self.metadataSource = metadataSource
        self.dataOffset = dataOffset
        self.dataByteCount = dataByteCount
        self.macFileType = macFileType
        self.macCreator = macCreator
        self.extraInfo = extraInfo
        self.richMetadata = richMetadata
    }

    /// Numero totale di frame campionati (1 frame = 1 campione per ciascun canale)
    public var totalFrames: UInt64 {
        let bytesPerFrame = UInt64(max(1, format.bytesPerSample * format.channels))
        return dataByteCount / bytesPerFrame
    }

    /// Durata calcolata in secondi
    public var durationSeconds: Double {
        guard format.sampleRate > 0 else { return 0 }
        return Double(totalFrames) / Double(format.sampleRate)
    }

    /// Durata formattata (MM:SS.ms)
    public var formattedDuration: String {
        let total = durationSeconds
        if total <= 0 { return "00:00.0" }
        let mins = Int(total) / 60
        let secs = Int(total) % 60
        let tenths = Int((total - floor(total)) * 10)
        return String(format: "%02d:%02d.%d", mins, secs, tenths)
    }
}

// MARK: - Parser Resource Fork, AppleDouble & Metadati SD2

public enum SD2Parser {

    /// Analizza un file SD2 cercando i metadati in:
    /// 1. Extended Attribute `com.apple.ResourceFork` (macOS nativo)
    /// 2. Path `..namedfork/rsrc`
    /// 3. File sidecar AppleDouble `._<filename>` o `__MACOSX/._<filename>`
    /// 4. Header MacBinary
    /// 5. Analisi euristica del segnale PCM Big-Endian se il Resource Fork è assente
    public static func analyze(
        url: URL,
        fallbackSampleRate: Int = 44100
    ) throws -> SD2FileInfo {
        let fileAttributes = try FileManager.default.attributesOfItem(atPath: url.path)
        let fileSize = (fileAttributes[.size] as? NSNumber)?.uint64Value ?? 0

        // Controllo FinderInfo da xattr se presente
        var macType: String? = nil
        var macCreator: String? = nil
        if let finderInfoData = readExtendedAttribute(path: url.path, name: "com.apple.FinderInfo"),
           finderInfoData.count >= 8 {
            let t = String(data: finderInfoData.subdata(in: 0..<4), encoding: .macOSRoman)
            let c = String(data: finderInfoData.subdata(in: 4..<8), encoding: .macOSRoman)
            if let t = t, t.trimmingCharacters(in: .controlCharacters).count == 4 { macType = t }
            if let c = c, c.trimmingCharacters(in: .controlCharacters).count == 4 { macCreator = c }
        }

        // 1. Tentativo lettura Resource Fork nativo (xattr com.apple.ResourceFork)
        if let rsrcData = readResourceForkData(for: url), !rsrcData.isEmpty {
            if let parsed = parseResourceMapForSD2(rsrcData) {
                var info = SD2FileInfo(
                    url: url,
                    format: parsed.format,
                    metadataSource: .resourceFork,
                    dataOffset: 0,
                    dataByteCount: fileSize,
                    macFileType: macType ?? "Sd2f",
                    macCreator: macCreator,
                    extraInfo: parsed.extraInfo,
                    richMetadata: parsed.richMetadata
                )
                info.richMetadata.filterWholeFileRegions(totalFrames: info.totalFrames)
                return info
            }
        }

        // 2. Tentativo lettura file AppleDouble sidecar (._filename o __MACOSX/._filename)
        if let appleDouble = readAppleDoubleSidecar(for: url) {
            if let parsed = parseResourceMapForSD2(appleDouble.resourceFork) {
                var info = SD2FileInfo(
                    url: url,
                    format: parsed.format,
                    metadataSource: .appleDouble,
                    dataOffset: 0,
                    dataByteCount: fileSize,
                    macFileType: appleDouble.fileType ?? macType ?? "Sd2f",
                    macCreator: appleDouble.creator ?? macCreator,
                    extraInfo: parsed.extraInfo,
                    richMetadata: parsed.richMetadata
                )
                info.richMetadata.filterWholeFileRegions(totalFrames: info.totalFrames)
                return info
            }
        }

        // 3. Tentativo lettura MacBinary (header 128 byte con data fork + resource fork in un unico file)
        if let macBin = try? checkMacBinary(url: url, fileSize: fileSize) {
            return macBin
        }

        // 4. Fallback: Analisi euristica dei campioni PCM Big-Endian
        let guessedFormat = guessPCMFormat(url: url, fileSize: fileSize, defaultSampleRate: fallbackSampleRate)
        return SD2FileInfo(
            url: url,
            format: guessedFormat,
            metadataSource: .heuristic,
            dataOffset: 0,
            dataByteCount: fileSize,
            macFileType: macType,
            macCreator: macCreator,
            extraInfo: "Resource Fork non trovato: formato stimato dai dati PCM",
            richMetadata: SD2RichMetadata()
        )
    }

    /// Verifica se un file (anche senza estensione .sd2) è un file Sound Designer II valido
    public static func isLikelySD2File(url: URL) -> Bool {
        let ext = url.pathExtension.lowercased()
        let name = url.lastPathComponent
        if name.hasPrefix("._") || name == ".DS_Store" { return false }

        if ext == "sd2" || ext == "sdii" { return true }

        // Controllo suffissi split stereo classici (es. Nome.L, Nome.R) o assenza estensione con tipo Mac "Sd2f"
        if let finderInfo = readExtendedAttribute(path: url.path, name: "com.apple.FinderInfo"),
           finderInfo.count >= 4 {
            let typeStr = String(data: finderInfo.subdata(in: 0..<4), encoding: .macOSRoman)
            if typeStr == "Sd2f" { return true }
        }

        if let rsrc = readResourceForkData(for: url),
           parseResourceMapForSD2(rsrc) != nil {
            return true
        }

        if let ad = readAppleDoubleSidecar(for: url) {
            if ad.fileType == "Sd2f" || parseResourceMapForSD2(ad.resourceFork) != nil {
                return true
            }
        }

        return false
    }

    // MARK: - Lettura Extended Attribute e AppleDouble

    private static func readExtendedAttribute(path: String, name: String) -> Data? {
        let size = getxattr(path, name, nil, 0, 0, 0)
        guard size > 0 else { return nil }
        var data = Data(count: size)
        let result = data.withUnsafeMutableBytes { ptr -> ssize_t in
            guard let base = ptr.baseAddress else { return -1 }
            return getxattr(path, name, base, size, 0, 0)
        }
        return result > 0 ? data : nil
    }

    private static func readResourceForkData(for url: URL) -> Data? {
        if let data = readExtendedAttribute(path: url.path, name: "com.apple.ResourceFork"), !data.isEmpty {
            return data
        }
        let namedForkPath = url.path + "/..namedfork/rsrc"
        if let data = try? Data(contentsOf: URL(fileURLWithPath: namedForkPath)), !data.isEmpty {
            return data
        }
        return nil
    }

    private struct AppleDoubleContent {
        let resourceFork: Data
        let fileType: String?
        let creator: String?
    }

    private static func readAppleDoubleSidecar(for url: URL) -> AppleDoubleContent? {
        let parent = url.deletingLastPathComponent()
        let fileName = url.lastPathComponent
        let candidates = [
            parent.appendingPathComponent("._" + fileName),
            parent.appendingPathComponent("__MACOSX").appendingPathComponent("._" + fileName)
        ]

        for candidate in candidates {
            guard FileManager.default.fileExists(atPath: candidate.path),
                  let data = try? Data(contentsOf: candidate),
                  data.count >= 26 else {
                continue
            }
            // Magic AppleDouble = 0x00051607
            let magic = readUInt32BE(data, at: 0)
            guard magic == 0x00051607 else { continue }

            let numEntries = Int(readUInt16BE(data, at: 24))
            var cursor = 26
            var rsrcData: Data? = nil
            var fType: String? = nil
            var fCreator: String? = nil

            for _ in 0..<numEntries {
                guard cursor + 12 <= data.count else { break }
                let entryID = readUInt32BE(data, at: cursor)
                let offset = Int(readUInt32BE(data, at: cursor + 4))
                let length = Int(readUInt32BE(data, at: cursor + 8))
                cursor += 12

                guard offset >= 0, length > 0, offset + length <= data.count else { continue }
                if entryID == 2 {
                    // ID 2 = Resource Fork
                    rsrcData = data.subdata(in: offset..<(offset + length))
                } else if entryID == 9 && length >= 8 {
                    // ID 9 = Finder Info
                    fType = String(data: data.subdata(in: offset..<(offset + 4)), encoding: .macOSRoman)
                    fCreator = String(data: data.subdata(in: (offset + 4)..<(offset + 8)), encoding: .macOSRoman)
                }
            }

            if let rsrc = rsrcData, !rsrc.isEmpty {
                return AppleDoubleContent(resourceFork: rsrc, fileType: fType, creator: fCreator)
            }
        }
        return nil
    }

    // MARK: - Parser Mappa Resource Fork Classica Mac OS

    private struct ParsedSD2Resources {
        let format: SD2AudioFormat
        let extraInfo: String?
    }

    /// Analizza la struttura binaria del Resource Fork classico Mac OS per estrarre le risorse `'STR '`
    /// - ID 1000 ("sample-size"): byte per campione (es. "2" = 16-bit, "3" = 24-bit)
    /// - ID 1001 ("sample-rate"): frequenza in Hz (es. "44100.0000")
    /// - ID 1002 ("channels"): numero di canali (es. "1" o "2")
    public static func parseResourceMapForSD2(_ rsrc: Data) -> (format: SD2AudioFormat, extraInfo: String?, richMetadata: SD2RichMetadata)? {
        guard rsrc.count >= 16 else { return nil }

        let dataOffset = Int(readUInt32BE(rsrc, at: 0))
        let mapOffset = Int(readUInt32BE(rsrc, at: 4))
        let dataLength = Int(readUInt32BE(rsrc, at: 8))
        let mapLength = Int(readUInt32BE(rsrc, at: 12))

        guard dataOffset >= 0, mapOffset >= 0,
              dataOffset + dataLength <= rsrc.count,
              mapOffset + mapLength <= rsrc.count,
              mapOffset + 28 <= rsrc.count else {
            return nil
        }

        let typeListOffset = mapOffset + Int(readUInt16BE(rsrc, at: mapOffset + 24))
        let nameListOffset = mapOffset + Int(readUInt16BE(rsrc, at: mapOffset + 26))

        guard typeListOffset + 2 <= rsrc.count else { return nil }
        // numTypesMinus1 == 0xFFFF indica mappa vuota
        let numTypesMinus1 = readUInt16BE(rsrc, at: typeListOffset)
        if numTypesMinus1 == 0xFFFF { return nil }
        let numTypes = Int(numTypesMinus1) + 1

        var strResourcesByID: [Int16: String] = [:]
        var strResourcesByName: [String: String] = [:]
        var hasSD2SpecificResources = false
        var ddrlPayload: Data? = nil
        var sdmlPayload: Data? = nil
        var sdllPayload: Data? = nil
        var sdddPayload: Data? = nil

        var typeCursor = typeListOffset + 2
        for _ in 0..<numTypes {
            guard typeCursor + 8 <= rsrc.count else { break }
            let typeData = rsrc.subdata(in: typeCursor..<(typeCursor + 4))
            let typeCode = String(data: typeData, encoding: .macOSRoman) ?? ""
            let numResMinus1 = Int(readUInt16BE(rsrc, at: typeCursor + 4))
            let refListRelOffset = Int(readUInt16BE(rsrc, at: typeCursor + 6))
            typeCursor += 8

            if typeCode == "sdDD" || typeCode == "sdRL" || typeCode == "ddRL" || typeCode == "sdML" || typeCode == "sdLL" {
                hasSD2SpecificResources = true
            }

            guard typeCode == "STR " || typeCode == "ddRL" || typeCode == "sdML" || typeCode == "sdLL" || typeCode == "sdDD" else {
                continue
            }

            var refCursor = typeListOffset + refListRelOffset
            for _ in 0...(numResMinus1) {
                guard refCursor + 12 <= rsrc.count else { break }
                let resID = Int16(bitPattern: readUInt16BE(rsrc, at: refCursor))
                let nameRelOffset = Int16(bitPattern: readUInt16BE(rsrc, at: refCursor + 2))
                let attrAndOffset = readUInt32BE(rsrc, at: refCursor + 4)
                let resDataRelOffset = Int(attrAndOffset & 0x00FFFFFF)
                refCursor += 12

                let absDataPos = dataOffset + resDataRelOffset
                guard absDataPos + 4 <= rsrc.count else { continue }
                let resLength = Int(readUInt32BE(rsrc, at: absDataPos))
                let payloadStart = absDataPos + 4
                guard resLength > 0, payloadStart + resLength <= rsrc.count else { continue }
                let payload = rsrc.subdata(in: payloadStart..<(payloadStart + resLength))

                switch typeCode {
                case "STR ":
                    let strLen = Int(payload[0])
                    let actualLen = min(strLen, resLength - 1)
                    guard actualLen > 0 else { continue }
                    let strData = payload.subdata(in: 1..<(1 + actualLen))
                    guard let value = String(data: strData, encoding: .macOSRoman)?
                        .trimmingCharacters(in: .whitespacesAndNewlines) else {
                        continue
                    }

                    strResourcesByID[resID] = value

                    if nameRelOffset >= 0 {
                        let absNamePos = nameListOffset + Int(nameRelOffset)
                        if absNamePos + 1 <= rsrc.count {
                            let nameLen = Int(rsrc[absNamePos])
                            if absNamePos + 1 + nameLen <= rsrc.count {
                                let nData = rsrc.subdata(in: (absNamePos + 1)..<(absNamePos + 1 + nameLen))
                                if let resName = String(data: nData, encoding: .macOSRoman)?.lowercased() {
                                    strResourcesByName[resName] = value
                                }
                            }
                        }
                    }
                case "ddRL":
                    if ddrlPayload == nil || resID == 1000 { ddrlPayload = payload }
                case "sdML":
                    if sdmlPayload == nil || resID == 1000 { sdmlPayload = payload }
                case "sdLL":
                    if sdllPayload == nil || resID == 1000 { sdllPayload = payload }
                case "sdDD":
                    if sdddPayload == nil || resID == 1000 { sdddPayload = payload }
                default:
                    break
                }
            }
        }

        let sampleSizeStr = strResourcesByName["sample-size"] ?? strResourcesByID[1000]
        let sampleRateStr = strResourcesByName["sample-rate"] ?? strResourcesByID[1001]
        let channelsStr = strResourcesByName["channels"] ?? strResourcesByID[1002]

        guard let sSizeStr = sampleSizeStr,
              let sRateStr = sampleRateStr,
              let chStr = channelsStr else {
            return nil
        }

        let parsedSampleSize = Int(sSizeStr) ?? 2
        let normalizedRateStr = sRateStr.replacingOccurrences(of: ",", with: ".")
        let parsedSampleRateDouble = Double(normalizedRateStr) ?? 44100.0
        let parsedSampleRate = Int(parsedSampleRateDouble.rounded())
        let parsedChannels = Int(chStr) ?? 1

        guard (1...4).contains(parsedSampleSize),
              parsedSampleRate >= 1000 && parsedSampleRate <= 384000,
              parsedChannels >= 1 && parsedChannels <= 64 else {
            return nil
        }

        let format = SD2AudioFormat(
            bytesPerSample: parsedSampleSize,
            sampleRate: parsedSampleRate,
            channels: parsedChannels
        )

        var rich = SD2RichMetadata()
        if let midiStr = strResourcesByName["midi-note"] ?? strResourcesByID[2356],
           let note = UInt8(midiStr), note <= 127 {
            rich.midiNote = note
        }
        if let payload = ddrlPayload {
            parseDDRLResource(payload, sampleRate: parsedSampleRate, into: &rich)
        }
        if let payload = sdmlPayload {
            parseSDMLResource(payload, into: &rich)
        }
        if let payload = sdllPayload {
            parseSDLLResource(payload, into: &rich)
        }
        if let payload = sdddPayload {
            parseSDDDResource(payload, into: &rich)
        }

        let extra = hasSD2SpecificResources ? "Risorse SD2 complete (STR + ddRL/sdML/sdLL/sdDD)" : "Risorse STR 1000/1001/1002"
        return (format, extra, rich)
    }

    private static func parseDDRLResource(_ payload: Data, sampleRate: Int, into out: inout SD2RichMetadata) {
        guard payload.count >= 10 else { return }
        let headerSize = Int(readUInt32BE(payload, at: 2))
        let regionSize = Int(readUInt32BE(payload, at: 6))
        guard regionSize >= 24 else { return }
        var pos = 6 + headerSize
        guard pos >= 6, pos <= payload.count else { return }

        while pos + regionSize <= payload.count {
            let rec = payload.subdata(in: pos..<(pos + regionSize))
            let regionID = readUInt32BE(rec, at: 0)
            let startFrame = readUInt32BE(rec, at: 4)
            let stopFrame = readUInt32BE(rec, at: 8)
            let syncFrame = readUInt32BE(rec, at: 12)
            let tsA = readUInt32BE(rec, at: 16)
            let tsB = readUInt32BE(rec, at: 20)

            var name = ""
            if regionSize >= 26 {
                let maxChars = min(regionSize - 25, 31)
                let nameLen = min(Int(rec[24]), maxChars)
                if nameLen > 0 {
                    let nameData = rec.subdata(in: 25..<(25 + nameLen))
                    name = (String(data: nameData, encoding: .macOSRoman) ?? "")
                        .trimmingCharacters(in: .whitespacesAndNewlines)
                }
            }

            let (origTS, userTS) = decodeDDRLTimestamps(tsA: tsA, tsB: tsB, sampleRate: sampleRate)
            if regionID == 0 {
                if let o = origTS { out.originalTimeStamp = o }
                if let u = userTS { out.userTimeStamp = u }
            } else {
                if out.originalTimeStamp == nil, let o = origTS { out.originalTimeStamp = o }
                if out.userTimeStamp == nil, let u = userTS { out.userTimeStamp = u }
                if stopFrame > startFrame {
                    out.regions.append(SD2Region(
                        id: regionID,
                        startFrame: startFrame,
                        stopFrame: stopFrame,
                        syncFrame: syncFrame,
                        name: name
                    ))
                }
            }
            pos += regionSize
        }
    }

    private static func decodeDDRLTimestamps(tsA: UInt32, tsB: UInt32, sampleRate: Int) -> (UInt64?, UInt64?) {
        switch (tsA, tsB) {
        case (0, 0):
            return (nil, nil)
        case (0, let b):
            return (nil, UInt64(b))
        case (let a, 0):
            return (UInt64(a), nil)
        case (let a, let b):
            if sampleRate > 48000 && a <= 16 && b > 1_000_000 {
                let combined = (UInt64(a) << 32) | UInt64(b)
                return (combined, nil)
            }
            return (UInt64(a), UInt64(b))
        }
    }

    private static func parseSDMLResource(_ payload: Data, into out: inout SD2RichMetadata) {
        guard payload.count >= 8 else { return }
        let numMarkers = Int(readUInt16BE(payload, at: 6))
        var pos = 8
        for _ in 0..<numMarkers {
            guard pos + 20 <= payload.count else { break }
            let markerType = Int16(bitPattern: readUInt16BE(payload, at: pos))
            let position = readUInt32BE(payload, at: pos + 4)
            let markerID = readUInt16BE(payload, at: pos + 14)
            let textLen = Int(readUInt32BE(payload, at: pos + 16))
            pos += 20
            guard textLen >= 0, pos + textLen <= payload.count else { break }
            let textData = payload.subdata(in: pos..<(pos + textLen))
            pos += textLen
            var name = (String(data: textData, encoding: .macOSRoman) ?? "")
                .trimmingCharacters(in: CharacterSet.whitespacesAndNewlines.union(CharacterSet(charactersIn: "\0")))
            if name.isEmpty {
                name = "Marker \(markerID)"
            }
            out.markers.append(SD2Marker(
                id: markerID,
                position: position,
                isText: markerType == 2,
                name: name
            ))
        }
    }

    private static func parseSDLLResource(_ payload: Data, into out: inout SD2RichMetadata) {
        guard payload.count >= 8 else { return }
        let numLoops = Int(readUInt16BE(payload, at: 6))
        var pos = 8
        for _ in 0..<numLoops {
            guard pos + 14 <= payload.count else { break }
            let startFrame = readUInt32BE(payload, at: pos)
            let endFrame = readUInt32BE(payload, at: pos + 4)
            let index = readUInt16BE(payload, at: pos + 8)
            let sense = readUInt16BE(payload, at: pos + 10)
            let channel = readUInt16BE(payload, at: pos + 12)
            pos += 14
            if endFrame > startFrame {
                let loopType: SD2LoopType = (sense == 118) ? .alternating : .forward
                out.loops.append(SD2Loop(
                    index: index,
                    startFrame: startFrame,
                    endFrame: endFrame,
                    loopType: loopType,
                    channel: channel
                ))
            }
        }
    }

    private static func parseSDDDResource(_ payload: Data, into out: inout SD2RichMetadata) {
        guard payload.count >= 12 else { return }
        let len = min(Int(payload[10]), min(payload.count - 11, 255))
        guard len > 0 else { return }
        let data = payload.subdata(in: 11..<(11 + len))
        let comment = (String(data: data, encoding: .macOSRoman) ?? "")
            .trimmingCharacters(in: CharacterSet.whitespacesAndNewlines.union(CharacterSet(charactersIn: "\0")))
        if !comment.isEmpty {
            out.comment = comment
        }
    }

    // MARK: - Controllo MacBinary

    private static func checkMacBinary(url: URL, fileSize: UInt64) throws -> SD2FileInfo? {
        guard fileSize > 128 else { return nil }
        let handle = try FileHandle(forReadingFrom: url)
        defer { try? handle.close() }
        guard let header = try handle.read(upToCount: 128), header.count == 128 else { return nil }

        // In MacBinary: byte 0 == 0, byte 1 = lunghezza nome (1..63), byte 74 == 0
        let version0 = header[0]
        let nameLen = Int(header[1])
        guard version0 == 0, (1...63).contains(nameLen), header[74] == 0 else { return nil }

        let fileType = String(data: header.subdata(in: 65..<69), encoding: .macOSRoman)
        let fileCreator = String(data: header.subdata(in: 69..<73), encoding: .macOSRoman)
        let dataLen = UInt64(readUInt32BE(header, at: 83))
        let rsrcLen = UInt64(readUInt32BE(header, at: 87))

        // I blocchi in MacBinary sono allineati a 128 byte
        let paddedDataLen = ((dataLen + 127) / 128) * 128
        let rsrcOffset = 128 + paddedDataLen

        guard dataLen > 0, rsrcLen > 0, rsrcOffset + rsrcLen <= fileSize else { return nil }

        try handle.seek(toOffset: rsrcOffset)
        guard let rsrcData = try handle.read(upToCount: Int(rsrcLen)) else { return nil }

        guard let parsed = parseResourceMapForSD2(rsrcData) else { return nil }

        var info = SD2FileInfo(
            url: url,
            format: parsed.format,
            metadataSource: .macBinary,
            dataOffset: 128,
            dataByteCount: dataLen,
            macFileType: fileType,
            macCreator: fileCreator,
            extraInfo: "Estratto da contenitore MacBinary",
            richMetadata: parsed.richMetadata
        )
        info.richMetadata.filterWholeFileRegions(totalFrames: info.totalFrames)
        return info
    }

    // MARK: - Analisi Euristica Segnale PCM Big-Endian (quando il Resource Fork è assente)

    private static func guessPCMFormat(url: URL, fileSize: UInt64, defaultSampleRate: Int) -> SD2AudioFormat {
        guard fileSize >= 64,
              let handle = try? FileHandle(forReadingFrom: url) else {
            return SD2AudioFormat(bytesPerSample: 2, sampleRate: defaultSampleRate, channels: 2)
        }
        defer { try? handle.close() }

        // Leggiamo un campione centrale del file (fino a 48 KB, multiplo di 12 per allineamento 1/2/3/4 byte e 1/2 canali)
        let sampleWindowSize = 48000
        let readOffset: UInt64
        if fileSize > UInt64(sampleWindowSize * 2) {
            let rawMid = fileSize / 3
            readOffset = (rawMid / 12) * 12
        } else {
            readOffset = 0
        }

        try? handle.seek(toOffset: readOffset)
        guard let buf = try? handle.read(upToCount: sampleWindowSize), buf.count >= 240 else {
            return SD2AudioFormat(bytesPerSample: 2, sampleRate: defaultSampleRate, channels: 2)
        }

        let bytes = [UInt8](buf)

        // Determiniamo se è più probabile 16-bit BE (2 byte) o 24-bit BE (3 byte)
        // Calcoliamo la differenza media normalizzata tra campioni adiacenti per:
        // - 16-bit Mono / Stereo
        // - 24-bit Mono / Stereo
        let score16Mono = smoothnessScore16BE(bytes, channels: 1)
        let score16Stereo = smoothnessScore16BE(bytes, channels: 2)
        let score24Mono = smoothnessScore24BE(bytes, channels: 1)
        let score24Stereo = smoothnessScore24BE(bytes, channels: 2)

        let best16 = min(score16Mono, score16Stereo)
        let best24 = min(score24Mono, score24Stereo)

        let divisibleBy2 = (fileSize % 2 == 0)
        let divisibleBy3 = (fileSize % 3 == 0)
        let divisibleBy4 = (fileSize % 4 == 0)
        let divisibleBy6 = (fileSize % 6 == 0)

        var chosenBytesPerSample = 2
        if divisibleBy3 && !divisibleBy2 {
            chosenBytesPerSample = 3
        } else if divisibleBy3 && best24 < best16 * 0.75 {
            chosenBytesPerSample = 3
        } else {
            chosenBytesPerSample = 2
        }

        // Controllo se il nome del file indica esplicitamente Mono / Split (.L / .R / .M / Mono)
        let baseName = url.deletingPathExtension().lastPathComponent
        let fullName = url.lastPathComponent
        if SplitStereoDetector.splitChannelRole(forFileName: fullName) != nil ||
            baseName.lowercased().hasSuffix("_m") ||
            baseName.lowercased().contains("mono") {
            return SD2AudioFormat(bytesPerSample: chosenBytesPerSample, sampleRate: defaultSampleRate, channels: 1)
        }

        var chosenChannels = 2
        if chosenBytesPerSample == 2 {
            if !divisibleBy4 {
                chosenChannels = 1
            } else {
                chosenChannels = (score16Stereo <= score16Mono * 1.05) ? 2 : 1
            }
        } else {
            if !divisibleBy6 {
                chosenChannels = 1
            } else {
                chosenChannels = (score24Stereo <= score24Mono * 1.05) ? 2 : 1
            }
        }

        return SD2AudioFormat(
            bytesPerSample: chosenBytesPerSample,
            sampleRate: defaultSampleRate,
            channels: chosenChannels
        )
    }

    private static func smoothnessScore16BE(_ bytes: [UInt8], channels: Int) -> Double {
        let step = 2 * channels
        let count = bytes.count / step
        guard count > 10 else { return Double.greatestFiniteMagnitude }
        var totalDiff: Double = 0
        var totalAbs: Double = 0
        for i in 1..<count {
            let prevIdx = (i - 1) * step
            let currIdx = i * step
            let prev = Int16(bitPattern: (UInt16(bytes[prevIdx]) << 8) | UInt16(bytes[prevIdx + 1]))
            let curr = Int16(bitPattern: (UInt16(bytes[currIdx]) << 8) | UInt16(bytes[currIdx + 1]))
            let d = abs(Double(curr) - Double(prev)) / 32768.0
            totalDiff += d
            totalAbs += abs(Double(curr)) / 32768.0
        }
        guard totalAbs > 0.0001 else { return 1.0 }
        return totalDiff / totalAbs
    }

    private static func smoothnessScore24BE(_ bytes: [UInt8], channels: Int) -> Double {
        let step = 3 * channels
        let count = bytes.count / step
        guard count > 10 else { return Double.greatestFiniteMagnitude }
        var totalDiff: Double = 0
        var totalAbs: Double = 0
        for i in 1..<count {
            let prevIdx = (i - 1) * step
            let currIdx = i * step
            let prevRaw = (Int32(Int8(bitPattern: bytes[prevIdx])) << 16)
                | (Int32(bytes[prevIdx + 1]) << 8)
                | Int32(bytes[prevIdx + 2])
            let currRaw = (Int32(Int8(bitPattern: bytes[currIdx])) << 16)
                | (Int32(bytes[currIdx + 1]) << 8)
                | Int32(bytes[currIdx + 2])
            let d = abs(Double(currRaw) - Double(prevRaw)) / 8388608.0
            totalDiff += d
            totalAbs += abs(Double(currRaw)) / 8388608.0
        }
        guard totalAbs > 0.0001 else { return 1.0 }
        return totalDiff / totalAbs
    }

    // MARK: - Helpers Big-Endian

    @inline(__always)
    private static func readUInt16BE(_ data: Data, at offset: Int) -> UInt16 {
        (UInt16(data[offset]) << 8) | UInt16(data[offset + 1])
    }

    @inline(__always)
    private static func readUInt32BE(_ data: Data, at offset: Int) -> UInt32 {
        (UInt32(data[offset]) << 24)
            | (UInt32(data[offset + 1]) << 16)
            | (UInt32(data[offset + 2]) << 8)
            | UInt32(data[offset + 3])
    }
}

// MARK: - Rilevatore Coppie Split Stereo (.L / .R)

public enum SplitChannelRole: String, Sendable {
    case left = "L"
    case right = "R"
}

public struct SplitStereoMatch: Sendable {
    public let baseTitle: String
    public let role: SplitChannelRole
}

public enum SplitStereoDetector {
    /// Riconosce pattern tipici di Pro Tools / Sound Designer II:
    /// - `Traccia.L.sd2` / `Traccia.R.sd2`
    /// - `Traccia.L` / `Traccia.R`
    /// - `Traccia_L.sd2` / `Traccia_R.sd2`
    /// - `Traccia-L.sd2` / `Traccia-R.sd2`
    public static func splitChannelRole(forFileName fileName: String) -> SplitStereoMatch? {
        var working = fileName
        let lower = working.lowercased()
        if lower.hasSuffix(".sd2") {
            working = String(working.dropLast(4))
        } else if lower.hasSuffix(".sdii") {
            working = String(working.dropLast(5))
        }

        let patterns: [(suffix: String, role: SplitChannelRole)] = [
            (".L", .left), (".R", .right),
            (".l", .left), (".r", .right),
            ("_L", .left), ("_R", .right),
            ("-L", .left), ("-R", .right)
        ]

        for p in patterns {
            if working.hasSuffix(p.suffix) {
                let stem = String(working.dropLast(p.suffix.count))
                if !stem.isEmpty {
                    return SplitStereoMatch(baseTitle: stem, role: p.role)
                }
            }
        }
        return nil
    }
}

// MARK: - Motore di Conversione Bit-Perfect SD2 -> WAV

public enum SD2ConversionError: LocalizedError {
    case cannotOpenInput(String)
    case cannotCreateOutput(String)
    case incompatibleSplitPair(String)
    case emptyAudioData

    public var errorDescription: String? {
        switch self {
        case .cannotOpenInput(let msg): return "Impossibile leggere il file SD2: \(msg)"
        case .cannotCreateOutput(let msg): return "Impossibile creare il file WAV: \(msg)"
        case .incompatibleSplitPair(let msg): return "Coppia Split Stereo incompatibile: \(msg)"
        case .emptyAudioData: return "Il file non contiene dati audio validi."
        }
    }
}

public enum SD2ToWAVConverter {

    /// Converte un singolo file SD2 (Mono, Stereo o Multicanale) in un file WAV con le identiche caratteristiche
    /// (stesso sample rate, stesso bit depth, stessi canali, conversione lossless Big-Endian -> Little-Endian).
    public static func convertSingleFile(
        info: SD2FileInfo,
        outputURL: URL,
        preserveTimestamps: Bool = true,
        metadataMode: WAVMetadataMode = .auto,
        progressHandler: ((Double) -> Void)? = nil
    ) throws {
        let format = info.format
        let bytesPerSample = format.bytesPerSample
        let channels = format.channels
        let bytesPerFrame = bytesPerSample * channels
        let totalFrames = info.totalFrames
        let pcmByteSize = totalFrames * UInt64(bytesPerFrame)

        guard pcmByteSize > 0 else {
            throw SD2ConversionError.emptyAudioData
        }

        guard let inHandle = try? FileHandle(forReadingFrom: info.url) else {
            throw SD2ConversionError.cannotOpenInput(info.url.lastPathComponent)
        }
        defer { try? inHandle.close() }

        let parentDir = outputURL.deletingLastPathComponent()
        try FileManager.default.createDirectory(at: parentDir, withIntermediateDirectories: true)

        if FileManager.default.fileExists(atPath: outputURL.path) {
            try FileManager.default.removeItem(at: outputURL)
        }
        guard FileManager.default.createFile(atPath: outputURL.path, contents: nil),
              let outHandle = try? FileHandle(forWritingTo: outputURL) else {
            throw SD2ConversionError.cannotCreateOutput(outputURL.lastPathComponent)
        }
        defer { try? outHandle.close() }

        let (preChunks, postChunks) = buildMetadataChunks(
            meta: info.richMetadata,
            mode: metadataMode,
            sampleRate: UInt32(format.sampleRate),
            totalFrames: totalFrames,
            sourceName: info.url.lastPathComponent,
            sourceURL: info.url
        )

        // Scrittura header RIFF WAVE (o RF64 se > 4 GB) + eventuale chunk BWF bext
        let headerData = buildWAVHeaderWithChunks(
            pcmDataLength: pcmByteSize,
            sampleRate: UInt32(format.sampleRate),
            channels: UInt16(channels),
            bytesPerSample: UInt16(bytesPerSample),
            preDataChunks: preChunks,
            postDataByteLength: UInt64(postChunks.count)
        )
        try outHandle.write(contentsOf: headerData)

        // Posizionamento all'inizio dei dati PCM nel file SD2
        try inHandle.seek(toOffset: info.dataOffset)

        // Dimensione chunk multipla di bytesPerFrame (es. ~1 MB)
        let framesPerChunk = max(1, (1024 * 1024) / bytesPerFrame)
        let chunkByteSize = framesPerChunk * bytesPerFrame

        var remainingBytes = pcmByteSize
        var processedBytes: UInt64 = 0

        while remainingBytes > 0 {
            let toRead = Int(min(UInt64(chunkByteSize), remainingBytes))
            guard let rawChunk = try inHandle.read(upToCount: toRead), !rawChunk.isEmpty else {
                break
            }

            let alignedCount = (rawChunk.count / bytesPerSample) * bytesPerSample
            guard alignedCount > 0 else { break }

            let convertedChunk = convertBigEndianPCMToWAVLittleEndian(
                rawChunk,
                count: alignedCount,
                bytesPerSample: bytesPerSample
            )
            try outHandle.write(contentsOf: convertedChunk)

            remainingBytes -= UInt64(alignedCount)
            processedBytes += UInt64(alignedCount)
            progressHandler?(Double(processedBytes) / Double(pcmByteSize))
        }

        if !postChunks.isEmpty {
            if pcmByteSize % 2 == 1 {
                try outHandle.write(contentsOf: Data([0]))
            }
            try outHandle.write(contentsOf: postChunks)
        }

        if preserveTimestamps {
            copyFileTimestamps(from: info.url, to: outputURL)
        }
    }

    /// Unisce una coppia Split Stereo (.L + .R) di file SD2 Mono in un unico file WAV Stereo interleaved
    /// mantenendo esattamente sample rate e bit depth originali.
    public static func convertSplitStereoPair(
        leftInfo: SD2FileInfo,
        rightInfo: SD2FileInfo,
        outputURL: URL,
        preserveTimestamps: Bool = true,
        metadataMode: WAVMetadataMode = .auto,
        progressHandler: ((Double) -> Void)? = nil
    ) throws {
        let bytesPerSample = leftInfo.format.bytesPerSample
        let sampleRate = leftInfo.format.sampleRate

        guard rightInfo.format.bytesPerSample == bytesPerSample else {
            throw SD2ConversionError.incompatibleSplitPair(
                "Bit depth differente tra canale L (\(bytesPerSample * 8)-bit) e R (\(rightInfo.format.bytesPerSample * 8)-bit)"
            )
        }

        let leftFrames = leftInfo.dataByteCount / UInt64(bytesPerSample)
        let rightFrames = rightInfo.dataByteCount / UInt64(bytesPerSample)
        let totalFrames = min(leftFrames, rightFrames)
        let outputChannels = 2
        let outputBytesPerFrame = bytesPerSample * outputChannels
        let totalOutputPCMBytes = totalFrames * UInt64(outputBytesPerFrame)

        guard totalOutputPCMBytes > 0 else {
            throw SD2ConversionError.emptyAudioData
        }

        guard let leftHandle = try? FileHandle(forReadingFrom: leftInfo.url),
              let rightHandle = try? FileHandle(forReadingFrom: rightInfo.url) else {
            throw SD2ConversionError.cannotOpenInput("\(leftInfo.url.lastPathComponent) / \(rightInfo.url.lastPathComponent)")
        }
        defer {
            try? leftHandle.close()
            try? rightHandle.close()
        }

        let parentDir = outputURL.deletingLastPathComponent()
        try FileManager.default.createDirectory(at: parentDir, withIntermediateDirectories: true)

        if FileManager.default.fileExists(atPath: outputURL.path) {
            try FileManager.default.removeItem(at: outputURL)
        }
        guard FileManager.default.createFile(atPath: outputURL.path, contents: nil),
              let outHandle = try? FileHandle(forWritingTo: outputURL) else {
            throw SD2ConversionError.cannotCreateOutput(outputURL.lastPathComponent)
        }
        defer { try? outHandle.close() }

        let mergedMeta = SD2RichMetadata.mergeSplitStereo(left: leftInfo.richMetadata, right: rightInfo.richMetadata)
        let (preChunks, postChunks) = buildMetadataChunks(
            meta: mergedMeta,
            mode: metadataMode,
            sampleRate: UInt32(sampleRate),
            totalFrames: totalFrames,
            sourceName: outputURL.lastPathComponent,
            sourceURL: leftInfo.url
        )

        let headerData = buildWAVHeaderWithChunks(
            pcmDataLength: totalOutputPCMBytes,
            sampleRate: UInt32(sampleRate),
            channels: UInt16(outputChannels),
            bytesPerSample: UInt16(bytesPerSample),
            preDataChunks: preChunks,
            postDataByteLength: UInt64(postChunks.count)
        )
        try outHandle.write(contentsOf: headerData)

        try leftHandle.seek(toOffset: leftInfo.dataOffset)
        try rightHandle.seek(toOffset: rightInfo.dataOffset)

        let framesPerChunk = max(1, (512 * 1024) / bytesPerSample)
        let inputChunkBytes = framesPerChunk * bytesPerSample

        var remainingFrames = totalFrames
        var processedFrames: UInt64 = 0

        while remainingFrames > 0 {
            let framesToRead = Int(min(UInt64(framesPerChunk), remainingFrames))
            let bytesToRead = framesToRead * bytesPerSample

            guard let leftData = try leftHandle.read(upToCount: bytesToRead),
                  let rightData = try rightHandle.read(upToCount: bytesToRead),
                  !leftData.isEmpty, !rightData.isEmpty else {
                break
            }

            let actualFrames = min(leftData.count, rightData.count) / bytesPerSample
            guard actualFrames > 0 else { break }

            let interleavedWAVChunk = interleaveAndConvertSplitStereo(
                left: leftData,
                right: rightData,
                frames: actualFrames,
                bytesPerSample: bytesPerSample
            )
            try outHandle.write(contentsOf: interleavedWAVChunk)

            remainingFrames -= UInt64(actualFrames)
            processedFrames += UInt64(actualFrames)
            let _ = inputChunkBytes
            progressHandler?(Double(processedFrames) / Double(totalFrames))
        }

        if !postChunks.isEmpty {
            if totalOutputPCMBytes % 2 == 1 {
                try outHandle.write(contentsOf: Data([0]))
            }
            try outHandle.write(contentsOf: postChunks)
        }

        if preserveTimestamps {
            copyFileTimestamps(from: leftInfo.url, to: outputURL)
        }
    }

    // MARK: - Conversione Byte Order Big-Endian (SD2) -> Little-Endian (WAV)

    /// Converte campioni PCM da formato Sound Designer II (Signed Big-Endian)
    /// a formato standard RIFF WAVE (Unsigned 8-bit oppure Signed Little-Endian 16/24/32-bit).
    public static func convertBigEndianPCMToWAVLittleEndian(
        _ input: Data,
        count: Int,
        bytesPerSample: Int
    ) -> Data {
        var output = Data(count: count)
        input.withUnsafeBytes { inRaw in
            output.withUnsafeMutableBytes { outRaw in
                guard let src = inRaw.bindMemory(to: UInt8.self).baseAddress,
                      let dst = outRaw.bindMemory(to: UInt8.self).baseAddress else { return }

                switch bytesPerSample {
                case 1:
                    // In SD2 l'8-bit è Signed (-128..+127); nello standard WAV 8-bit è Unsigned (0..255)
                    for i in 0..<count {
                        dst[i] = src[i] ^ 0x80
                    }
                case 2:
                    // 16-bit Big-Endian -> 16-bit Little-Endian
                    var i = 0
                    while i + 1 < count {
                        dst[i] = src[i + 1]
                        dst[i + 1] = src[i]
                        i += 2
                    }
                case 3:
                    // 24-bit Big-Endian -> 24-bit Little-Endian
                    var i = 0
                    while i + 2 < count {
                        dst[i] = src[i + 2]
                        dst[i + 1] = src[i + 1]
                        dst[i + 2] = src[i]
                        i += 3
                    }
                case 4:
                    // 32-bit Big-Endian -> 32-bit Little-Endian
                    var i = 0
                    while i + 3 < count {
                        dst[i] = src[i + 3]
                        dst[i + 1] = src[i + 2]
                        dst[i + 2] = src[i + 1]
                        dst[i + 3] = src[i]
                        i += 4
                    }
                default:
                    memcpy(dst, src, count)
                }
            }
        }
        return output
    }

    /// Interleave di due flussi Mono Big-Endian (Left e Right) in un flusso Stereo Little-Endian per WAV
    private static func interleaveAndConvertSplitStereo(
        left: Data,
        right: Data,
        frames: Int,
        bytesPerSample: Int
    ) -> Data {
        let outByteCount = frames * bytesPerSample * 2
        var output = Data(count: outByteCount)

        left.withUnsafeBytes { leftRaw in
            right.withUnsafeBytes { rightRaw in
                output.withUnsafeMutableBytes { outRaw in
                    guard let lPtr = leftRaw.bindMemory(to: UInt8.self).baseAddress,
                          let rPtr = rightRaw.bindMemory(to: UInt8.self).baseAddress,
                          let dst = outRaw.bindMemory(to: UInt8.self).baseAddress else { return }

                    switch bytesPerSample {
                    case 1:
                        for f in 0..<frames {
                            let o = f * 2
                            dst[o] = lPtr[f] ^ 0x80
                            dst[o + 1] = rPtr[f] ^ 0x80
                        }
                    case 2:
                        for f in 0..<frames {
                            let i = f * 2
                            let o = f * 4
                            dst[o] = lPtr[i + 1]
                            dst[o + 1] = lPtr[i]
                            dst[o + 2] = rPtr[i + 1]
                            dst[o + 3] = rPtr[i]
                        }
                    case 3:
                        for f in 0..<frames {
                            let i = f * 3
                            let o = f * 6
                            dst[o] = lPtr[i + 2]
                            dst[o + 1] = lPtr[i + 1]
                            dst[o + 2] = lPtr[i]
                            dst[o + 3] = rPtr[i + 2]
                            dst[o + 4] = rPtr[i + 1]
                            dst[o + 5] = rPtr[i]
                        }
                    case 4:
                        for f in 0..<frames {
                            let i = f * 4
                            let o = f * 8
                            dst[o] = lPtr[i + 3]
                            dst[o + 1] = lPtr[i + 2]
                            dst[o + 2] = lPtr[i + 1]
                            dst[o + 3] = lPtr[i]
                            dst[o + 4] = rPtr[i + 3]
                            dst[o + 5] = rPtr[i + 2]
                            dst[o + 6] = rPtr[i + 1]
                            dst[o + 7] = rPtr[i]
                        }
                    default:
                        break
                    }
                }
            }
        }
        return output
    }

    // MARK: - Generatore Header RIFF WAVE / RF64

    public static func buildWAVHeader(
        pcmDataLength: UInt64,
        sampleRate: UInt32,
        channels: UInt16,
        bytesPerSample: UInt16
    ) -> Data {
        buildWAVHeaderWithChunks(
            pcmDataLength: pcmDataLength,
            sampleRate: sampleRate,
            channels: channels,
            bytesPerSample: bytesPerSample,
            preDataChunks: Data(),
            postDataByteLength: 0
        )
    }

    public static func buildWAVHeaderWithChunks(
        pcmDataLength: UInt64,
        sampleRate: UInt32,
        channels: UInt16,
        bytesPerSample: UInt16,
        preDataChunks: Data,
        postDataByteLength: UInt64
    ) -> Data {
        let blockAlign = channels * bytesPerSample
        let byteRate = sampleRate * UInt32(blockAlign)
        let bitsPerSample = bytesPerSample * 8

        let dataPad: UInt64 = (postDataByteLength > 0 && pcmDataLength % 2 == 1) ? 1 : 0
        let preLen = UInt64(preDataChunks.count)
        let standardRiffSize = 36 + preLen + pcmDataLength + dataPad + postDataByteLength

        var header = Data()

        // Se il file supera il limite di 4 GB del formato RIFF standard, genera un header RF64 (EBU Tech 3306)
        if standardRiffSize > UInt64(UInt32.max) || pcmDataLength > UInt64(UInt32.max) {
            let totalRiffSize = 72 + preLen + pcmDataLength + dataPad + postDataByteLength
            header.append(contentsOf: "RF64".utf8)
            appendUInt32LE(&header, UInt32.max)
            header.append(contentsOf: "WAVE".utf8)

            // Chunk 'ds64' (Data Size 64-bit, 28 byte)
            header.append(contentsOf: "ds64".utf8)
            appendUInt32LE(&header, 28)
            appendUInt64LE(&header, totalRiffSize)
            appendUInt64LE(&header, pcmDataLength)
            let sampleFrames = pcmDataLength / UInt64(max(1, blockAlign))
            appendUInt64LE(&header, sampleFrames)
            appendUInt32LE(&header, 0) // table length = 0

            header.append(preDataChunks)

            // Chunk 'fmt ' (16 byte)
            header.append(contentsOf: "fmt ".utf8)
            appendUInt32LE(&header, 16)
            appendUInt16LE(&header, 1) // 1 = WAVE_FORMAT_PCM
            appendUInt16LE(&header, channels)
            appendUInt32LE(&header, sampleRate)
            appendUInt32LE(&header, byteRate)
            appendUInt16LE(&header, blockAlign)
            appendUInt16LE(&header, bitsPerSample)

            // Chunk 'data'
            header.append(contentsOf: "data".utf8)
            appendUInt32LE(&header, UInt32.max)
            return header
        }

        // Standard RIFF WAVE Header
        let riffChunkSize = UInt32(standardRiffSize)
        header.append(contentsOf: "RIFF".utf8)
        appendUInt32LE(&header, riffChunkSize)
        header.append(contentsOf: "WAVE".utf8)

        header.append(preDataChunks)

        // Subchunk1: "fmt "
        header.append(contentsOf: "fmt ".utf8)
        appendUInt32LE(&header, 16)            // Subchunk1Size (16 per PCM lineare)
        appendUInt16LE(&header, 1)             // AudioFormat (1 = PCM non compresso)
        appendUInt16LE(&header, channels)      // NumChannels
        appendUInt32LE(&header, sampleRate)    // SampleRate
        appendUInt32LE(&header, byteRate)      // ByteRate
        appendUInt16LE(&header, blockAlign)    // BlockAlign
        appendUInt16LE(&header, bitsPerSample) // BitsPerSample

        // Subchunk2: "data"
        header.append(contentsOf: "data".utf8)
        appendUInt32LE(&header, UInt32(pcmDataLength))

        return header
    }

    public static func buildMetadataChunks(
        meta: SD2RichMetadata,
        mode: WAVMetadataMode,
        sampleRate: UInt32,
        totalFrames: UInt64,
        sourceName: String,
        sourceURL: URL
    ) -> (pre: Data, post: Data) {
        if mode == .off {
            return (Data(), Data())
        }

        var pre = Data()
        let writeBext: Bool
        switch mode {
        case .auto: writeBext = meta.hasBextSourceData
        case .forceBwf: writeBext = true
        case .off: writeBext = false
        }
        if writeBext {
            let (dateStr, timeStr) = fileOriginationDateTime(url: sourceURL)
            let timeRef = meta.effectiveTimeReference ?? 0
            let trimmedComment = meta.comment?.trimmingCharacters(in: .whitespacesAndNewlines)
            let description = (trimmedComment?.isEmpty == false) ? trimmedComment! : sourceName
            pre.append(buildBextChunk(
                description: description,
                originationDate: dateStr,
                originationTime: timeStr,
                timeReference: timeRef
            ))
        }

        var post = Data()
        let subRegions = meta.regions.filter { r in
            r.id != 0
                && r.stopFrame > r.startFrame
                && !(totalFrames > 0 && r.startFrame == 0 && UInt64(r.stopFrame) >= totalFrames)
        }

        if !subRegions.isEmpty || !meta.markers.isEmpty {
            let (cueChunk, listChunk) = buildCueAndListChunks(regions: subRegions, markers: meta.markers)
            post.append(cueChunk)
            post.append(listChunk)
        }

        if !meta.loops.isEmpty {
            post.append(buildSmplChunk(
                loops: meta.loops,
                sampleRate: sampleRate,
                midiUnityNote: meta.midiNote ?? 60
            ))
        }

        return (pre, post)
    }

    public static func buildBextChunk(
        description: String,
        originationDate: String,
        originationTime: String,
        timeReference: UInt64
    ) -> Data {
        var chunk = Data()
        chunk.reserveCapacity(610)
        chunk.append(contentsOf: "bext".utf8)
        appendUInt32LE(&chunk, 602)

        appendFixedASCII(&chunk, description, width: 256)
        appendFixedASCII(&chunk, "CQLab SD2 to WAV", width: 32)
        let refCompact = "CQLAB" + originationDate.replacingOccurrences(of: "-", with: "") + originationTime.replacingOccurrences(of: ":", with: "")
        appendFixedASCII(&chunk, refCompact, width: 32)
        appendFixedASCII(&chunk, originationDate, width: 10)
        appendFixedASCII(&chunk, originationTime, width: 8)

        let trLow = UInt32(timeReference & 0xFFFF_FFFF)
        let trHigh = UInt32(timeReference >> 32)
        appendUInt32LE(&chunk, trLow)
        appendUInt32LE(&chunk, trHigh)
        appendUInt16LE(&chunk, 1) // Version 1 (EBU Tech 3285)
        chunk.append(Data(count: 254)) // UMID (64) + Reserved (190)
        return chunk
    }

    public static func buildCueAndListChunks(
        regions: [SD2Region],
        markers: [SD2Marker]
    ) -> (cue: Data, list: Data) {
        let totalPoints = UInt32(regions.count + markers.count)
        var cuePayload = Data()
        appendUInt32LE(&cuePayload, totalPoints)

        var adtlBody = Data()
        adtlBody.append(contentsOf: "adtl".utf8)

        var nextCueID: UInt32 = 1

        for region in regions {
            let cueID = nextCueID
            nextCueID += 1
            appendCuePoint(&cuePayload, cueID: cueID, sampleFrame: region.startFrame)

            adtlBody.append(contentsOf: "ltxt".utf8)
            appendUInt32LE(&adtlBody, 20)
            appendUInt32LE(&adtlBody, cueID)
            appendUInt32LE(&adtlBody, region.frameLength)
            adtlBody.append(contentsOf: "rgn ".utf8)
            appendUInt16LE(&adtlBody, 0)
            appendUInt16LE(&adtlBody, 0)
            appendUInt16LE(&adtlBody, 0)
            appendUInt16LE(&adtlBody, 0)

            if !region.name.isEmpty {
                appendAdtlLabl(&adtlBody, cueID: cueID, text: region.name)
            }
        }

        for marker in markers {
            let cueID = nextCueID
            nextCueID += 1
            appendCuePoint(&cuePayload, cueID: cueID, sampleFrame: marker.position)

            if !marker.name.isEmpty {
                appendAdtlLabl(&adtlBody, cueID: cueID, text: marker.name)
            }
        }

        var cueChunk = Data()
        cueChunk.append(contentsOf: "cue ".utf8)
        appendUInt32LE(&cueChunk, UInt32(cuePayload.count))
        cueChunk.append(cuePayload)

        var listChunk = Data()
        listChunk.append(contentsOf: "LIST".utf8)
        appendUInt32LE(&listChunk, UInt32(adtlBody.count))
        listChunk.append(adtlBody)
        if adtlBody.count % 2 == 1 {
            listChunk.append(0)
        }

        return (cueChunk, listChunk)
    }

    public static func buildSmplChunk(
        loops: [SD2Loop],
        sampleRate: UInt32,
        midiUnityNote: UInt8
    ) -> Data {
        let payloadLen = UInt32(36 + loops.count * 24)
        var chunk = Data()
        chunk.append(contentsOf: "smpl".utf8)
        appendUInt32LE(&chunk, payloadLen)

        let samplePeriod: UInt32 = sampleRate > 0 ? UInt32((1_000_000_000.0 / Double(sampleRate)).rounded()) : 22676
        appendUInt32LE(&chunk, 0) // manufacturer
        appendUInt32LE(&chunk, 0) // product
        appendUInt32LE(&chunk, samplePeriod)
        appendUInt32LE(&chunk, UInt32(min(midiUnityNote, 127)))
        appendUInt32LE(&chunk, 0) // midi pitch fraction
        appendUInt32LE(&chunk, 0) // smpte format
        appendUInt32LE(&chunk, 0) // smpte offset
        appendUInt32LE(&chunk, UInt32(loops.count))
        appendUInt32LE(&chunk, 0) // sampler data

        for (idx, lp) in loops.enumerated() {
            let cueID = lp.index > 0 ? UInt32(lp.index) : UInt32(idx + 1)
            let wavEnd = lp.endFrame > lp.startFrame ? (lp.endFrame - 1) : lp.startFrame
            appendUInt32LE(&chunk, cueID)
            appendUInt32LE(&chunk, lp.loopType.wavSmplType)
            appendUInt32LE(&chunk, lp.startFrame)
            appendUInt32LE(&chunk, wavEnd)
            appendUInt32LE(&chunk, 0) // fraction
            appendUInt32LE(&chunk, 0) // play count (0 = infinite)
        }
        return chunk
    }

    private static func appendCuePoint(_ data: inout Data, cueID: UInt32, sampleFrame: UInt32) {
        appendUInt32LE(&data, cueID)
        appendUInt32LE(&data, sampleFrame)
        data.append(contentsOf: "data".utf8)
        appendUInt32LE(&data, 0)
        appendUInt32LE(&data, 0)
        appendUInt32LE(&data, sampleFrame)
    }

    private static func appendAdtlLabl(_ data: inout Data, cueID: UInt32, text: String) {
        let bytes = Array(text.utf8)
        let payloadLen = UInt32(4 + bytes.count + 1)
        data.append(contentsOf: "labl".utf8)
        appendUInt32LE(&data, payloadLen)
        appendUInt32LE(&data, cueID)
        data.append(contentsOf: bytes)
        data.append(0)
        if payloadLen % 2 == 1 {
            data.append(0)
        }
    }

    private static func appendFixedASCII(_ data: inout Data, _ text: String, width: Int) {
        var written = 0
        for scalar in text.unicodeScalars {
            if written >= width { break }
            let v = scalar.value
            let b: UInt8 = (v >= 0x20 && v <= 0x7E) ? UInt8(v) : UInt8(ascii: "?")
            data.append(b)
            written += 1
        }
        if written < width {
            data.append(Data(count: width - written))
        }
    }

    private static func fileOriginationDateTime(url: URL) -> (String, String) {
        let attrs = try? FileManager.default.attributesOfItem(atPath: url.path)
        let date = (attrs?[.creationDate] as? Date) ?? (attrs?[.modificationDate] as? Date) ?? Date()
        let dfDate = DateFormatter()
        dfDate.locale = Locale(identifier: "en_US_POSIX")
        dfDate.timeZone = TimeZone(secondsFromGMT: 0)
        dfDate.dateFormat = "yyyy-MM-dd"

        let dfTime = DateFormatter()
        dfTime.locale = Locale(identifier: "en_US_POSIX")
        dfTime.timeZone = TimeZone(secondsFromGMT: 0)
        dfTime.dateFormat = "HH:mm:ss"

        return (dfDate.string(from: date), dfTime.string(from: date))
    }

    private static func copyFileTimestamps(from sourceURL: URL, to destURL: URL) {
        guard let attrs = try? FileManager.default.attributesOfItem(atPath: sourceURL.path) else { return }
        var newAttrs: [FileAttributeKey: Any] = [:]
        if let creation = attrs[.creationDate] {
            newAttrs[.creationDate] = creation
        }
        if let modification = attrs[.modificationDate] {
            newAttrs[.modificationDate] = modification
        }
        if !newAttrs.isEmpty {
            try? FileManager.default.setAttributes(newAttrs, ofItemAtPath: destURL.path)
        }
    }

    @inline(__always)
    private static func appendUInt16LE(_ data: inout Data, _ value: UInt16) {
        var le = value.littleEndian
        withUnsafeBytes(of: &le) { data.append(contentsOf: $0) }
    }

    @inline(__always)
    private static func appendUInt32LE(_ data: inout Data, _ value: UInt32) {
        var le = value.littleEndian
        withUnsafeBytes(of: &le) { data.append(contentsOf: $0) }
    }

    @inline(__always)
    private static func appendUInt64LE(_ data: inout Data, _ value: UInt64) {
        var le = value.littleEndian
        withUnsafeBytes(of: &le) { data.append(contentsOf: $0) }
    }
}
