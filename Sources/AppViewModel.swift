import Foundation
import AppKit

public enum ConversionJobStatus: Equatable, Sendable {
    case ready
    case converting(Double)
    case completed(URL)
    case failed(String)
}

public struct ConversionJobItem: Identifiable, Sendable {
    public let id: UUID
    public var primaryInfo: SD2FileInfo
    /// Se presente, rappresenta il canale destro (.R) abbinato al canale sinistro (.L) in modalità Split Stereo
    public var rightPartnerInfo: SD2FileInfo?
    public var customOutputName: String?
    public var status: ConversionJobStatus

    public init(
        id: UUID = UUID(),
        primaryInfo: SD2FileInfo,
        rightPartnerInfo: SD2FileInfo? = nil,
        customOutputName: String? = nil,
        status: ConversionJobStatus = .ready
    ) {
        self.id = id
        self.primaryInfo = primaryInfo
        self.rightPartnerInfo = rightPartnerInfo
        self.customOutputName = customOutputName
        self.status = status
    }

    public var isSplitStereoPair: Bool {
        rightPartnerInfo != nil
    }

    public var displayName: String {
        if let right = rightPartnerInfo {
            return "\(primaryInfo.url.lastPathComponent) + \(right.url.lastPathComponent)"
        }
        return primaryInfo.url.lastPathComponent
    }

    public var outputFileName: String {
        if let custom = customOutputName, !custom.isEmpty {
            return custom.lowercased().hasSuffix(".wav") ? custom : (custom + ".wav")
        }
        if isSplitStereoPair,
           let match = SplitStereoDetector.splitChannelRole(forFileName: primaryInfo.url.lastPathComponent) {
            return match.baseTitle + ".wav"
        }
        let rawName = primaryInfo.url.lastPathComponent
        if rawName.lowercased().hasSuffix(".sd2") {
            return String(rawName.dropLast(4)) + ".wav"
        } else if rawName.lowercased().hasSuffix(".sdii") {
            return String(rawName.dropLast(5)) + ".wav"
        } else {
            return rawName + ".wav"
        }
    }

    public var effectiveOutputChannels: Int {
        isSplitStereoPair ? 2 : primaryInfo.format.channels
    }

    public var effectiveRichMetadata: SD2RichMetadata {
        if let right = rightPartnerInfo {
            return SD2RichMetadata.mergeSplitStereo(
                left: primaryInfo.richMetadata,
                right: right.richMetadata
            )
        }
        return primaryInfo.richMetadata
    }
}

@MainActor
public final class AppViewModel: ObservableObject {
    @Published public var language: AppLanguage {
        didSet {
            UserDefaults.standard.set(language.rawValue, forKey: "SD2AppLanguage")
            updateStatusSummary()
            onLanguageChanged?(language)
        }
    }

    public var l10n: L10n {
        L10n(language)
    }

    /// Callback usata da AppDelegate per aggiornare in tempo reale i menu nativi della barra macOS
    public var onLanguageChanged: ((AppLanguage) -> Void)?

    @Published public var jobs: [ConversionJobItem] = []
    @Published public var mergeSplitStereo: Bool = true {
        didSet {
            if oldValue != mergeSplitStereo {
                rebuildJobsFromRawFiles()
            }
        }
    }
    @Published public var preserveTimestamps: Bool = true
    @Published public var metadataMode: WAVMetadataMode = .auto
    @Published public var useCustomOutputDirectory: Bool = false
    @Published public var customOutputDirectory: URL? = nil
    @Published public var defaultFallbackSampleRate: Int = 44100
    @Published public var defaultFallbackBitDepth: Int = 16
    @Published public var defaultFallbackChannels: Int = 2

    @Published public var isConvertingBatch: Bool = false
    @Published public var batchProgress: Double = 0.0
    @Published public var statusSummary: String = ""

    public let previewPlayer = AudioPreviewPlayer()

    /// Lista ordinata dei file SD2 singoli caricati prima del raggruppamento L/R
    private var loadedRawFiles: [SD2FileInfo] = []

    public init() {
        let detected = AppLanguage.detectDefault()
        self.language = detected
        self.statusSummary = L10n(detected).statusEmptyInitial
    }

    // MARK: - Aggiunta file e cartelle

    public func addURLs(_ urls: [URL]) {
        var discoveredURLs: [URL] = []
        let fm = FileManager.default

        for url in urls {
            var isDir: ObjCBool = false
            if fm.fileExists(atPath: url.path, isDirectory: &isDir) {
                if isDir.boolValue {
                    if let enumerator = fm.enumerator(
                        at: url,
                        includingPropertiesForKeys: [.isRegularFileKey],
                        options: [.skipsHiddenFiles]
                    ) {
                        for case let fileURL as URL in enumerator {
                            if SD2Parser.isLikelySD2File(url: fileURL) {
                                discoveredURLs.append(fileURL)
                            }
                        }
                    }
                } else {
                    let name = url.lastPathComponent
                    if !name.hasPrefix("._") && name != ".DS_Store" {
                        discoveredURLs.append(url)
                    }
                }
            }
        }

        var addedCount = 0
        for fileURL in discoveredURLs {
            if loadedRawFiles.contains(where: { $0.url.standardizedFileURL == fileURL.standardizedFileURL }) {
                continue
            }
            if var info = try? SD2Parser.analyze(url: fileURL, fallbackSampleRate: defaultFallbackSampleRate) {
                if info.metadataSource == .heuristic {
                    info.format.sampleRate = defaultFallbackSampleRate
                }
                loadedRawFiles.append(info)
                addedCount += 1
            }
        }

        if addedCount > 0 {
            rebuildJobsFromRawFiles()
        } else if !urls.isEmpty {
            statusSummary = l10n.statusNoNewFiles
        }
    }

    public func removeJob(id: UUID) {
        if previewPlayer.playingItemID == id {
            previewPlayer.stop()
        }
        guard let job = jobs.first(where: { $0.id == id }) else { return }
        loadedRawFiles.removeAll { raw in
            raw.url == job.primaryInfo.url || raw.url == job.rightPartnerInfo?.url
        }
        jobs.removeAll { $0.id == id }
        updateStatusSummary()
    }

    public func clearAll() {
        previewPlayer.stop()
        loadedRawFiles.removeAll()
        jobs.removeAll()
        batchProgress = 0
        statusSummary = l10n.statusCleared
    }

    // MARK: - Raggruppamento Split Stereo (.L / .R)

    public func rebuildJobsFromRawFiles() {
        previewPlayer.stop()

        guard mergeSplitStereo else {
            jobs = loadedRawFiles.map { ConversionJobItem(primaryInfo: $0) }
            updateStatusSummary()
            return
        }

        var usedURLs = Set<URL>()
        var newJobs: [ConversionJobItem] = []

        var rightCandidates: [String: SD2FileInfo] = [:]
        for info in loadedRawFiles {
            if let match = SplitStereoDetector.splitChannelRole(forFileName: info.url.lastPathComponent),
               match.role == .right,
               info.format.channels == 1 {
                let key = info.url.deletingLastPathComponent().path + "/" + match.baseTitle.lowercased()
                rightCandidates[key] = info
            }
        }

        for info in loadedRawFiles {
            if usedURLs.contains(info.url) { continue }

            if let match = SplitStereoDetector.splitChannelRole(forFileName: info.url.lastPathComponent),
               match.role == .left,
               info.format.channels == 1 {
                let key = info.url.deletingLastPathComponent().path + "/" + match.baseTitle.lowercased()
                if var rightInfo = rightCandidates[key], !usedURLs.contains(rightInfo.url) {
                    var leftInfo = info
                    if leftInfo.metadataSource.hasOriginalMetadata && !rightInfo.metadataSource.hasOriginalMetadata {
                        rightInfo.format = leftInfo.format
                        rightInfo.metadataSource = .splitPartner
                    } else if rightInfo.metadataSource.hasOriginalMetadata && !leftInfo.metadataSource.hasOriginalMetadata {
                        leftInfo.format = rightInfo.format
                        leftInfo.metadataSource = .splitPartner
                    }

                    usedURLs.insert(leftInfo.url)
                    usedURLs.insert(rightInfo.url)
                    newJobs.append(
                        ConversionJobItem(
                            primaryInfo: leftInfo,
                            rightPartnerInfo: rightInfo,
                            customOutputName: match.baseTitle + ".wav"
                        )
                    )
                    continue
                }
            }
        }

        for info in loadedRawFiles where !usedURLs.contains(info.url) {
            newJobs.append(ConversionJobItem(primaryInfo: info))
        }

        jobs = newJobs
        updateStatusSummary()
    }

    // MARK: - Modifica manuale parametri su singolo file o tutti i file senza Resource Fork

    public func updateFormat(forJobID id: UUID, sampleRate: Int? = nil, bytesPerSample: Int? = nil, channels: Int? = nil) {
        guard let idx = jobs.firstIndex(where: { $0.id == id }) else { return }
        if let sr = sampleRate {
            jobs[idx].primaryInfo.format.sampleRate = sr
            jobs[idx].rightPartnerInfo?.format.sampleRate = sr
        }
        if let bps = bytesPerSample {
            jobs[idx].primaryInfo.format.bytesPerSample = bps
            jobs[idx].rightPartnerInfo?.format.bytesPerSample = bps
        }
        if let ch = channels, !jobs[idx].isSplitStereoPair {
            jobs[idx].primaryInfo.format.channels = ch
        }
        if !jobs[idx].primaryInfo.metadataSource.hasOriginalMetadata {
            jobs[idx].primaryInfo.metadataSource = .manual
        }
        jobs[idx].status = .ready

        let primaryURL = jobs[idx].primaryInfo.url
        if let rawIdx = loadedRawFiles.firstIndex(where: { $0.url == primaryURL }) {
            loadedRawFiles[rawIdx] = jobs[idx].primaryInfo
        }
        if let rightInfo = jobs[idx].rightPartnerInfo,
           let rightRawIdx = loadedRawFiles.firstIndex(where: { $0.url == rightInfo.url }) {
            loadedRawFiles[rightRawIdx] = rightInfo
        }
    }

    public func applyFallbackToHeuristicFiles() {
        let bps = max(1, min(4, defaultFallbackBitDepth / 8))
        for i in jobs.indices {
            if !jobs[i].primaryInfo.metadataSource.hasOriginalMetadata {
                jobs[i].primaryInfo.format.sampleRate = defaultFallbackSampleRate
                jobs[i].primaryInfo.format.bytesPerSample = bps
                if !jobs[i].isSplitStereoPair {
                    jobs[i].primaryInfo.format.channels = defaultFallbackChannels
                }
                jobs[i].rightPartnerInfo?.format.sampleRate = defaultFallbackSampleRate
                jobs[i].rightPartnerInfo?.format.bytesPerSample = bps
                jobs[i].primaryInfo.metadataSource = .manual
                jobs[i].status = .ready
            }
        }
        statusSummary = l10n.statusFallbackApplied
    }

    // MARK: - Selezione file e cartelle tramite pannello nativo macOS

    public func selectFilesFromPanel() {
        let panel = NSOpenPanel()
        panel.title = l10n.openPanelSelectFilesTitle
        panel.canChooseFiles = true
        panel.canChooseDirectories = true
        panel.allowsMultipleSelection = true
        if panel.runModal() == .OK {
            addURLs(panel.urls)
        }
    }

    public func selectCustomOutputDirectory() {
        let panel = NSOpenPanel()
        panel.title = l10n.openPanelSelectOutputTitle
        panel.canChooseFiles = false
        panel.canChooseDirectories = true
        panel.canCreateDirectories = true
        panel.allowsMultipleSelection = false
        if panel.runModal() == .OK, let url = panel.url {
            customOutputDirectory = url
            useCustomOutputDirectory = true
        }
    }

    public static let kofiURL = URL(string: "https://ko-fi.com/lucio54341")!

    public func revealInFinder(url: URL) {
        NSWorkspace.shared.activateFileViewerSelecting([url])
    }

    public func openKofiDonationPage() {
        NSWorkspace.shared.open(Self.kofiURL)
    }

    // MARK: - Esecuzione Conversione in Blocco

    public func convertAll() {
        guard !jobs.isEmpty, !isConvertingBatch else { return }
        previewPlayer.stop()
        isConvertingBatch = true
        batchProgress = 0.0

        let snapshotJobs = jobs
        let useCustomDir = useCustomOutputDirectory
        let customDir = customOutputDirectory
        let keepDates = preserveTimestamps
        let mode = metadataMode

        Task {
            var successCount = 0
            var failCount = 0
            let total = snapshotJobs.count

            for (index, job) in snapshotJobs.enumerated() {
                await MainActor.run {
                    if let idx = self.jobs.firstIndex(where: { $0.id == job.id }) {
                        self.jobs[idx].status = .converting(0.0)
                    }
                    self.statusSummary = self.l10n.statusConvertingItem(
                        index: index + 1,
                        total: total,
                        name: job.displayName
                    )
                }

                let destFolder: URL
                if useCustomDir, let customDir = customDir {
                    destFolder = customDir
                } else {
                    destFolder = job.primaryInfo.url.deletingLastPathComponent()
                }
                let outURL = destFolder.appendingPathComponent(job.outputFileName)

                do {
                    try await Task.detached(priority: .userInitiated) {
                        if let rightPartner = job.rightPartnerInfo {
                            try SD2ToWAVConverter.convertSplitStereoPair(
                                leftInfo: job.primaryInfo,
                                rightInfo: rightPartner,
                                outputURL: outURL,
                                preserveTimestamps: keepDates,
                                metadataMode: mode
                            )
                        } else {
                            try SD2ToWAVConverter.convertSingleFile(
                                info: job.primaryInfo,
                                outputURL: outURL,
                                preserveTimestamps: keepDates,
                                metadataMode: mode
                            )
                        }
                    }.value

                    successCount += 1
                    await MainActor.run {
                        if let idx = self.jobs.firstIndex(where: { $0.id == job.id }) {
                            self.jobs[idx].status = .completed(outURL)
                        }
                        self.batchProgress = Double(index + 1) / Double(total)
                    }
                } catch {
                    failCount += 1
                    let errMsg = error.localizedDescription
                    await MainActor.run {
                        if let idx = self.jobs.firstIndex(where: { $0.id == job.id }) {
                            self.jobs[idx].status = .failed(errMsg)
                        }
                        self.batchProgress = Double(index + 1) / Double(total)
                    }
                }
            }

            await MainActor.run {
                self.isConvertingBatch = false
                self.statusSummary = self.l10n.statusCompletedSummary(
                    successCount: successCount,
                    failCount: failCount
                )
            }
        }
    }

    public func updateStatusSummary() {
        if jobs.isEmpty {
            statusSummary = l10n.statusEmptyInitial
            return
        }
        let splitCount = jobs.filter { $0.isSplitStereoPair }.count
        let rsrcCount = jobs.filter { $0.primaryInfo.metadataSource.hasOriginalMetadata }.count
        statusSummary = l10n.statusReadySummary(
            total: jobs.count,
            splitCount: splitCount,
            rsrcCount: rsrcCount
        )
    }
}
