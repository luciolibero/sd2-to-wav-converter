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
                return SD2FileInfo(
                    url: url,
                    format: parsed.format,
                    metadataSource: .resourceFork,
                    dataOffset: 0,
                    dataByteCount: fileSize,
                    macFileType: macType ?? "Sd2f",
                    macCreator: macCreator,
                    extraInfo: parsed.extraInfo
                )
            }
        }

        // 2. Tentativo lettura file AppleDouble sidecar (._filename o __MACOSX/._filename)
        if let appleDouble = readAppleDoubleSidecar(for: url) {
            if let parsed = parseResourceMapForSD2(appleDouble.resourceFork) {
                return SD2FileInfo(
                    url: url,
                    format: parsed.format,
                    metadataSource: .appleDouble,
                    dataOffset: 0,
                    dataByteCount: fileSize,
                    macFileType: appleDouble.fileType ?? macType ?? "Sd2f",
                    macCreator: appleDouble.creator ?? macCreator,
                    extraInfo: parsed.extraInfo
                )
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
            extraInfo: "Resource Fork non trovato: formato stimato dai dati PCM"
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
    public static func parseResourceMapForSD2(_ rsrc: Data) -> (format: SD2AudioFormat, extraInfo: String?)? {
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

        var typeCursor = typeListOffset + 2
        for _ in 0..<numTypes {
            guard typeCursor + 8 <= rsrc.count else { break }
            let typeData = rsrc.subdata(in: typeCursor..<(typeCursor + 4))
            let typeCode = String(data: typeData, encoding: .macOSRoman) ?? ""
            let numResMinus1 = Int(readUInt16BE(rsrc, at: typeCursor + 4))
            let refListRelOffset = Int(readUInt16BE(rsrc, at: typeCursor + 6))
            typeCursor += 8

            if typeCode == "sdDD" || typeCode == "sdRL" || typeCode == "ddRL" || typeCode == "sdML" {
                hasSD2SpecificResources = true
            }

            guard typeCode == "STR " else { continue }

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

                // Una risorsa 'STR ' è una Pascal String: 1° byte = lunghezza, seguito dai caratteri
                let strLen = Int(rsrc[payloadStart])
                let actualLen = min(strLen, resLength - 1)
                guard actualLen > 0 else { continue }
                let strData = rsrc.subdata(in: (payloadStart + 1)..<(payloadStart + 1 + actualLen))
                guard let value = String(data: strData, encoding: .macOSRoman)?
                    .trimmingCharacters(in: .whitespacesAndNewlines) else {
                    continue
                }

                strResourcesByID[resID] = value

                // Lettura eventuale nome della risorsa (es. "sample-size", "sample-rate", "channels")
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
        // Il sample rate in SD2 è spesso salvato come "44100.0000" o "48000.0000"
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
        let extra = hasSD2SpecificResources ? "Risorse SD2 complete (STR + sdDD/sdRL)" : "Risorse STR 1000/1001/1002"
        return (format, extra)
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

        return SD2FileInfo(
            url: url,
            format: parsed.format,
            metadataSource: .macBinary,
            dataOffset: 128,
            dataByteCount: dataLen,
            macFileType: fileType,
            macCreator: fileCreator,
            extraInfo: "Estratto da contenitore MacBinary"
        )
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

        // Scrittura header RIFF WAVE (o RF64 se > 4 GB)
        let headerData = buildWAVHeader(
            pcmDataLength: pcmByteSize,
            sampleRate: UInt32(format.sampleRate),
            channels: UInt16(channels),
            bytesPerSample: UInt16(bytesPerSample)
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

        let headerData = buildWAVHeader(
            pcmDataLength: totalOutputPCMBytes,
            sampleRate: UInt32(sampleRate),
            channels: UInt16(outputChannels),
            bytesPerSample: UInt16(bytesPerSample)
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
        let blockAlign = channels * bytesPerSample
        let byteRate = sampleRate * UInt32(blockAlign)
        let bitsPerSample = bytesPerSample * 8

        var header = Data()

        // Se il file supera il limite di 4 GB del formato RIFF standard, genera un header RF64 (EBU Tech 3306)
        if pcmDataLength + 36 > UInt64(UInt32.max) {
            let totalRiffSize = pcmDataLength + 72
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

            // Chunk 'fmt ' (16 byte)
            header.append(contentsOf: "fmt ".utf8)
            appendUInt32LE(&header, 16)
            appendUInt16LE(&header, 1) // 1 =WAVE_FORMAT_PCM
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

        // Standard RIFF WAVE Header (44 byte)
        let riffChunkSize = UInt32(pcmDataLength + 36)
        header.append(contentsOf: "RIFF".utf8)
        appendUInt32LE(&header, riffChunkSize)
        header.append(contentsOf: "WAVE".utf8)

        // Subchunk1: "fmt "
        header.append(contentsOf: "fmt ".utf8)
        appendUInt32LE(&header, 16)        // Subchunk1Size (16 per PCM lineare)
        appendUInt16LE(&header, 1)         // AudioFormat (1 = PCM non compresso)
        appendUInt16LE(&header, channels)  // NumChannels
        appendUInt32LE(&header, sampleRate)// SampleRate
        appendUInt32LE(&header, byteRate)  // ByteRate
        appendUInt16LE(&header, blockAlign)// BlockAlign
        appendUInt16LE(&header, bitsPerSample) // BitsPerSample

        // Subchunk2: "data"
        header.append(contentsOf: "data".utf8)
        appendUInt32LE(&header, UInt32(pcmDataLength))

        return header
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
