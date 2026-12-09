import SwiftUI
import UniformTypeIdentifiers

public struct ContentView: View {
    @ObservedObject var viewModel: AppViewModel
    @ObservedObject var previewPlayer: AudioPreviewPlayer
    @State private var isDropTargeted: Bool = false
    @State private var isHoveringKofi: Bool = false

    private let availableSampleRates = [22050, 32000, 44100, 48000, 88200, 96000, 176400, 192000]
    private let availableBytesPerSample = [
        (bytes: 1, label: "8-bit"),
        (bytes: 2, label: "16-bit"),
        (bytes: 3, label: "24-bit"),
        (bytes: 4, label: "32-bit")
    ]
    private let availableChannels = [
        (ch: 1, label: "1 ch (Mono)"),
        (ch: 2, label: "2 ch (Stereo)")
    ]

    public init(viewModel: AppViewModel) {
        self.viewModel = viewModel
        self.previewPlayer = viewModel.previewPlayer
    }

    private var t: L10n {
        viewModel.l10n
    }

    public var body: some View {
        VStack(spacing: 0) {
            headerBar

            Divider()

            optionsToolbar

            Divider()

            // Area centrale: Drag & Drop + Lista File
            ZStack {
                if viewModel.jobs.isEmpty {
                    emptyDropZoneView
                } else {
                    jobListView
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(
                RoundedRectangle(cornerRadius: 10)
                    .strokeBorder(
                        isDropTargeted ? Color.accentColor : Color.clear,
                        style: StrokeStyle(lineWidth: 2.5, dash: [8, 4])
                    )
                    .padding(6)
            )
            .onDrop(of: [.fileURL], isTargeted: $isDropTargeted) { providers in
                handleFileDrop(providers: providers)
            }

            Divider()

            footerBar
        }
        .frame(minWidth: 920, minHeight: 560)
    }

    // MARK: - Header Superiore con Selettore Lingua IT / EN

    private var headerBar: some View {
        HStack(spacing: 14) {
            ZStack {
                RoundedRectangle(cornerRadius: 12, style: .continuous)
                    .fill(
                        LinearGradient(
                            colors: [Color.blue, Color.indigo],
                            startPoint: .topLeading,
                            endPoint: .bottomTrailing
                        )
                    )
                    .frame(width: 44, height: 44)
                Image(systemName: "waveform.badge.plus")
                    .font(.system(size: 22, weight: .semibold))
                    .foregroundColor(.white)
            }

            VStack(alignment: .leading, spacing: 3) {
                HStack(spacing: 8) {
                    Text(t.headerTitle)
                        .font(.system(size: 16.5, weight: .bold))

                    Text("CQLab Edition")
                        .font(.system(size: 11, weight: .semibold))
                        .foregroundColor(.white)
                        .padding(.horizontal, 8)
                        .padding(.vertical, 2)
                        .background(
                            Capsule()
                                .fill(
                                    LinearGradient(
                                        colors: [Color.blue, Color.indigo],
                                        startPoint: .leading,
                                        endPoint: .trailing
                                    )
                                )
                        )
                }
                Text(t.headerSubtitle)
                    .font(.system(size: 11.5))
                    .foregroundColor(.secondary)
            }

            Spacer()

            // Selettore rapido Lingua: Italiano / English
            Picker("", selection: $viewModel.language) {
                ForEach(AppLanguage.allCases) { lang in
                    Text(lang.shortLabel).tag(lang)
                }
            }
            .pickerStyle(.segmented)
            .frame(width: 112)
            .help("Cambia lingua / Switch language (Italiano / English)")

            Button(action: { viewModel.selectFilesFromPanel() }) {
                Label(t.addFilesButton, systemImage: "plus.rectangle.on.folder")
            }
            .controlSize(.large)

            if !viewModel.jobs.isEmpty {
                Button(role: .destructive, action: { viewModel.clearAll() }) {
                    Label(t.clearButton, systemImage: "trash")
                }
                .controlSize(.large)
                .disabled(viewModel.isConvertingBatch)
            }
        }
        .padding(.horizontal, 18)
        .padding(.vertical, 12)
        .background(Color(NSColor.windowBackgroundColor))
    }

    // MARK: - Barra Opzioni & Destinazione

    private var optionsToolbar: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 16) {
                Toggle(t.mergeSplitStereoToggle, isOn: $viewModel.mergeSplitStereo)
                    .toggleStyle(.checkbox)
                    .font(.system(size: 12.5, weight: .medium))

                Toggle(t.preserveTimestampsToggle, isOn: $viewModel.preserveTimestamps)
                    .toggleStyle(.checkbox)
                    .font(.system(size: 12.5))

                HStack(spacing: 6) {
                    Text(t.dawMetadataLabel)
                        .font(.system(size: 12, weight: .medium))
                        .foregroundColor(.secondary)

                    Picker("", selection: $viewModel.metadataMode) {
                        Text(t.metadataModeAuto).tag(WAVMetadataMode.auto)
                        Text(t.metadataModeForceBwf).tag(WAVMetadataMode.forceBwf)
                        Text(t.metadataModeOff).tag(WAVMetadataMode.off)
                    }
                    .labelsHidden()
                    .frame(width: 165)
                }

                Spacer()

                // Selettore Cartella di Destinazione
                HStack(spacing: 8) {
                    Text(t.wavDestinationLabel)
                        .font(.system(size: 12, weight: .medium))
                        .foregroundColor(.secondary)

                    Picker("", selection: $viewModel.useCustomOutputDirectory) {
                        Text(t.sameFolderOption).tag(false)
                        Text(t.customFolderOption).tag(true)
                    }
                    .labelsHidden()
                    .frame(width: 195)

                    if viewModel.useCustomOutputDirectory {
                        Button(action: { viewModel.selectCustomOutputDirectory() }) {
                            HStack(spacing: 4) {
                                Image(systemName: "folder")
                                Text(viewModel.customOutputDirectory?.lastPathComponent ?? t.chooseFolderButton)
                                    .lineLimit(1)
                            }
                        }
                        .controlSize(.small)
                    }
                }
            }

            // Riga parametri predefiniti per eventuali file senza Resource Fork
            HStack(spacing: 12) {
                Image(systemName: "slider.horizontal.3")
                    .font(.system(size: 11))
                    .foregroundColor(.secondary)
                Text(t.fallbackDefaultsLabel)
                    .font(.system(size: 11.5))
                    .foregroundColor(.secondary)

                Picker("Sample Rate:", selection: $viewModel.defaultFallbackSampleRate) {
                    ForEach(availableSampleRates, id: \.self) { sr in
                        Text("\(sr) Hz").tag(sr)
                    }
                }
                .font(.system(size: 11.5))
                .frame(width: 175)

                Picker("Bit:", selection: $viewModel.defaultFallbackBitDepth) {
                    Text("16-bit").tag(16)
                    Text("24-bit").tag(24)
                    Text("8-bit").tag(8)
                    Text("32-bit").tag(32)
                }
                .font(.system(size: 11.5))
                .frame(width: 115)

                Picker(t.channelsLabel, selection: $viewModel.defaultFallbackChannels) {
                    Text("Stereo (2 ch)").tag(2)
                    Text("Mono (1 ch)").tag(1)
                }
                .font(.system(size: 11.5))
                .frame(width: 165)

                Button(t.applyFallbackButton) {
                    viewModel.applyFallbackToHeuristicFiles()
                }
                .controlSize(.small)
                .disabled(viewModel.jobs.allSatisfy { $0.primaryInfo.metadataSource.hasOriginalMetadata })

                Spacer()
            }
        }
        .padding(.horizontal, 18)
        .padding(.vertical, 9)
        .background(Color(NSColor.controlBackgroundColor).opacity(0.65))
    }

    // MARK: - Zona Vuota Drag & Drop

    private var emptyDropZoneView: some View {
        VStack(spacing: 14) {
            ZStack {
                Circle()
                    .fill(Color.accentColor.opacity(0.1))
                    .frame(width: 82, height: 82)
                Image(systemName: "arrow.down.doc.fill")
                    .font(.system(size: 36))
                    .foregroundColor(.accentColor)
            }

            Text(t.dropZoneTitle)
                .font(.system(size: 16, weight: .semibold))

            Text(t.dropZoneSubtitle)
                .font(.system(size: 12.5))
                .foregroundColor(.secondary)
                .multilineTextAlignment(.center)
                .lineSpacing(2)

            Button(action: { viewModel.selectFilesFromPanel() }) {
                Label(t.browseFilesButton, systemImage: "folder.badge.plus")
                    .padding(.horizontal, 8)
            }
            .controlSize(.large)
            .buttonStyle(.borderedProminent)
            .padding(.top, 4)
        }
        .padding(32)
    }

    // MARK: - Lista dei File Caricati

    private var jobListView: some View {
        ScrollView {
            LazyVStack(spacing: 8) {
                ForEach(viewModel.jobs) { job in
                    jobRowView(job)
                }
            }
            .padding(14)
        }
    }

    private func jobRowView(_ job: ConversionJobItem) -> some View {
        let isCurrentlyPlaying = (previewPlayer.playingItemID == job.id && previewPlayer.isPlaying)

        return HStack(spacing: 12) {
            // Pulsante Anteprima Audio (Play / Stop)
            Button(action: {
                previewPlayer.togglePreview(
                    itemID: job.id,
                    info: job.primaryInfo,
                    partnerInfo: job.rightPartnerInfo
                )
            }) {
                Image(systemName: isCurrentlyPlaying ? "stop.circle.fill" : "play.circle.fill")
                    .font(.system(size: 24))
                    .foregroundColor(isCurrentlyPlaying ? .orange : .accentColor)
            }
            .buttonStyle(.plain)
            .help(isCurrentlyPlaying ? t.stopPreviewHelp : t.playPreviewHelp)

            // Nome file sorgente, destinazione e badge metadati
            VStack(alignment: .leading, spacing: 4) {
                let rich = job.effectiveRichMetadata
                let sr = job.primaryInfo.format.sampleRate
                let tooltip = buildDAWMetadataTooltip(meta: rich, sampleRate: sr)

                HStack(spacing: 6) {
                    Text(job.displayName)
                        .font(.system(size: 13.5, weight: .semibold))
                        .lineLimit(1)

                    if job.isSplitStereoPair {
                        badgeView(text: t.splitStereoBadge, color: .purple)
                    }

                    metadataBadge(for: job.primaryInfo.metadataSource)

                    if let tr = rich.effectiveTimeReference {
                        badgeView(text: "BWF \(formatSamplesAsTimecode(tr, sampleRate: sr))", color: .blue)
                            .help(tooltip)
                    }
                    if let (lTS, rTS) = rich.splitTimestampMismatch {
                        let warn = t.splitTCMismatchWarning(
                            leftTC: formatSamplesAsTimecode(lTS, sampleRate: sr),
                            rightTC: formatSamplesAsTimecode(rTS, sampleRate: sr)
                        )
                        badgeView(text: "⚠ L/R TC", color: .orange)
                            .help(warn)
                    }
                    if !rich.regions.isEmpty {
                        badgeView(text: t.regionsBadge(rich.regions.count), color: .indigo)
                            .help(tooltip)
                    }
                    if !rich.markers.isEmpty {
                        badgeView(text: t.markersBadge(rich.markers.count), color: .teal)
                            .help(tooltip)
                    }
                    if !rich.loops.isEmpty {
                        badgeView(text: t.loopsBadge(rich.loops.count), color: .orange)
                            .help(tooltip)
                    }
                }

                HStack(spacing: 8) {
                    Text("→ \(job.outputFileName)")
                        .font(.system(size: 11.5, design: .monospaced))
                        .foregroundColor(.secondary)
                        .lineLimit(1)

                    Text("•")
                        .foregroundColor(.secondary)

                    Text(t.durationText(job.primaryInfo.formattedDuration))
                        .font(.system(size: 11.5))
                        .foregroundColor(.secondary)

                    Text("•")
                        .foregroundColor(.secondary)

                    Text(t.pcmFramesText(job.primaryInfo.totalFrames))
                        .font(.system(size: 11.5))
                        .foregroundColor(.secondary)
                }
            }

            Spacer()

            // Controlli / Indicatori Caratteristiche Audio (Sample Rate, Bit Depth, Canali)
            HStack(spacing: 8) {
                // Sample Rate
                Picker("", selection: Binding(
                    get: { job.primaryInfo.format.sampleRate },
                    set: { newSR in viewModel.updateFormat(forJobID: job.id, sampleRate: newSR) }
                )) {
                    ForEach(availableSampleRates, id: \.self) { sr in
                        Text("\(sr) Hz").tag(sr)
                    }
                    if !availableSampleRates.contains(job.primaryInfo.format.sampleRate) {
                        Text("\(job.primaryInfo.format.sampleRate) Hz").tag(job.primaryInfo.format.sampleRate)
                    }
                }
                .labelsHidden()
                .frame(width: 98)
                .help(t.sampleRateHelp)

                // Bit Depth
                Picker("", selection: Binding(
                    get: { job.primaryInfo.format.bytesPerSample },
                    set: { newBPS in viewModel.updateFormat(forJobID: job.id, bytesPerSample: newBPS) }
                )) {
                    ForEach(availableBytesPerSample, id: \.bytes) { item in
                        Text(item.label).tag(item.bytes)
                    }
                }
                .labelsHidden()
                .frame(width: 76)
                .help(t.bitDepthHelp)

                // Canali
                if job.isSplitStereoPair {
                    Text("2 ch (L+R)")
                        .font(.system(size: 11.5, weight: .medium))
                        .frame(width: 96)
                        .padding(.vertical, 3)
                        .background(Color.secondary.opacity(0.12))
                        .cornerRadius(5)
                } else {
                    Picker("", selection: Binding(
                        get: { job.primaryInfo.format.channels },
                        set: { newCh in viewModel.updateFormat(forJobID: job.id, channels: newCh) }
                    )) {
                        ForEach(availableChannels, id: \.ch) { item in
                            Text(item.label).tag(item.ch)
                        }
                        if job.primaryInfo.format.channels > 2 {
                            Text("\(job.primaryInfo.format.channels) ch").tag(job.primaryInfo.format.channels)
                        }
                    }
                    .labelsHidden()
                    .frame(width: 102)
                    .help(t.channelsHelp)
                }
            }

            // Stato Conversione & Azioni
            statusIndicator(for: job)
                .frame(minWidth: 115, alignment: .trailing)

            Button(action: { viewModel.removeJob(id: job.id) }) {
                Image(systemName: "xmark.circle.fill")
                    .foregroundColor(.secondary.opacity(0.7))
            }
            .buttonStyle(.plain)
            .help(t.removeItemHelp)
            .disabled(viewModel.isConvertingBatch)
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 9)
        .background(
            RoundedRectangle(cornerRadius: 8)
                .fill(Color(NSColor.controlBackgroundColor))
        )
        .overlay(
            RoundedRectangle(cornerRadius: 8)
                .stroke(Color.primary.opacity(0.08), lineWidth: 1)
        )
    }

    private func metadataBadge(for source: SD2MetadataSource) -> some View {
        let label = t.metadataBadgeText(for: source)
        switch source {
        case .resourceFork:
            return badgeView(text: label, color: .green)
        case .appleDouble:
            return badgeView(text: label, color: .teal)
        case .macBinary:
            return badgeView(text: label, color: .blue)
        case .splitPartner:
            return badgeView(text: label, color: .green)
        case .heuristic:
            return badgeView(text: label, color: .orange)
        case .manual:
            return badgeView(text: label, color: .blue)
        }
    }

    private func badgeView(text: String, color: Color) -> some View {
        Text(text)
            .font(.system(size: 10.5, weight: .semibold))
            .foregroundColor(color)
            .padding(.horizontal, 7)
            .padding(.vertical, 2)
            .background(color.opacity(0.14))
            .cornerRadius(4)
    }

    private func buildDAWMetadataTooltip(meta: SD2RichMetadata, sampleRate: Int) -> String {
        var lines: [String] = []
        if let tr = meta.effectiveTimeReference {
            lines.append("BWF TimeReference: \(formatSamplesAsTimecode(tr, sampleRate: sampleRate)) (\(tr) samples)")
        }
        if let (lTS, rTS) = meta.splitTimestampMismatch {
            lines.append(
                t.splitTCMismatchWarning(
                    leftTC: formatSamplesAsTimecode(lTS, sampleRate: sampleRate),
                    rightTC: formatSamplesAsTimecode(rTS, sampleRate: sampleRate)
                )
            )
        }
        if let comment = meta.comment {
            lines.append("Comment: \(comment)")
        }
        if !meta.regions.isEmpty {
            lines.append("\(t.regionsBadge(meta.regions.count)):")
            for r in meta.regions.prefix(12) {
                let name = r.name.isEmpty ? "(unnamed)" : r.name
                let start = formatSamplesAsTimecode(UInt64(r.startFrame), sampleRate: sampleRate)
                let stop = formatSamplesAsTimecode(UInt64(r.stopFrame), sampleRate: sampleRate)
                lines.append("  • \(name) (\(start) → \(stop))")
            }
            if meta.regions.count > 12 {
                lines.append("  … +\(meta.regions.count - 12)")
            }
        }
        if !meta.markers.isEmpty {
            lines.append("\(t.markersBadge(meta.markers.count)):")
            for m in meta.markers.prefix(12) {
                let pos = formatSamplesAsTimecode(UInt64(m.position), sampleRate: sampleRate)
                lines.append("  • \(m.name) @ \(pos)")
            }
            if meta.markers.count > 12 {
                lines.append("  … +\(meta.markers.count - 12)")
            }
        }
        if !meta.loops.isEmpty {
            lines.append("\(t.loopsBadge(meta.loops.count)):")
            for l in meta.loops.prefix(8) {
                let kind = (l.loopType == .forward) ? "Forward" : "Ping-Pong"
                lines.append("  • #\(l.index) \(kind): \(l.startFrame) → \(l.endFrame)")
            }
        }
        return lines.joined(separator: "\n")
    }

    @ViewBuilder
    private func statusIndicator(for job: ConversionJobItem) -> some View {
        switch job.status {
        case .ready:
            Text(t.statusReady)
                .font(.system(size: 12))
                .foregroundColor(.secondary)
        case .converting:
            HStack(spacing: 6) {
                ProgressView()
                    .controlSize(.small)
                Text(t.statusConverting)
                    .font(.system(size: 11.5))
            }
        case .completed(let outURL):
            HStack(spacing: 6) {
                Image(systemName: "checkmark.circle.fill")
                    .foregroundColor(.green)
                Button(t.showWAVButton) {
                    viewModel.revealInFinder(url: outURL)
                }
                .controlSize(.small)
                .buttonStyle(.link)
            }
        case .failed(let errorMsg):
            HStack(spacing: 4) {
                Image(systemName: "exclamationmark.triangle.fill")
                    .foregroundColor(.red)
                Text(t.statusError)
                    .font(.system(size: 11.5, weight: .semibold))
                    .foregroundColor(.red)
            }
            .help(errorMsg)
        }
    }

    // MARK: - Footer con Stato e Pulsante di Conversione

    private var footerBar: some View {
        HStack(spacing: 16) {
            VStack(alignment: .leading, spacing: 3) {
                Text(viewModel.statusSummary)
                    .font(.system(size: 12.5, weight: .medium))
                    .lineLimit(1)

                if viewModel.isConvertingBatch {
                    ProgressView(value: viewModel.batchProgress)
                        .frame(maxWidth: 320)
                } else {
                    Text(t.footerSignature)
                        .font(.system(size: 10.5))
                        .foregroundColor(.secondary)
                }
            }

            Spacer()

            Button(action: { viewModel.openKofiDonationPage() }) {
                HStack(spacing: 6) {
                    Image(systemName: "cup.and.saucer.fill")
                        .font(.system(size: 12.5, weight: .semibold))
                    Text(t.kofiButtonTitle)
                        .font(.system(size: 12.5, weight: .semibold))
                }
                .foregroundColor(.white)
                .padding(.horizontal, 12)
                .padding(.vertical, 7)
                .background(
                    RoundedRectangle(cornerRadius: 7, style: .continuous)
                        .fill(
                            LinearGradient(
                                colors: [
                                    Color(red: 1.0, green: 0.369, blue: 0.357),
                                    Color(red: 0.94, green: 0.28, blue: 0.31)
                                ],
                                startPoint: .topLeading,
                                endPoint: .bottomTrailing
                            )
                        )
                )
                .opacity(isHoveringKofi ? 0.9 : 1.0)
                .shadow(
                    color: Color(red: 1.0, green: 0.369, blue: 0.357).opacity(isHoveringKofi ? 0.35 : 0.18),
                    radius: 3,
                    y: 1
                )
            }
            .buttonStyle(.plain)
            .onHover { hovering in
                isHoveringKofi = hovering
            }
            .help(t.kofiButtonHelp)

            Button(action: { viewModel.convertAll() }) {
                HStack(spacing: 8) {
                    Image(systemName: "bolt.horizontal.circle.fill")
                    Text(t.convertButtonTitle(count: viewModel.jobs.count))
                        .fontWeight(.semibold)
                }
                .padding(.horizontal, 10)
                .padding(.vertical, 4)
            }
            .controlSize(.large)
            .buttonStyle(.borderedProminent)
            .disabled(viewModel.jobs.isEmpty || viewModel.isConvertingBatch)
        }
        .padding(.horizontal, 18)
        .padding(.vertical, 12)
        .background(Color(NSColor.windowBackgroundColor))
    }

    // MARK: - Gestione Drag & Drop

    private func handleFileDrop(providers: [NSItemProvider]) -> Bool {
        var collectedURLs: [URL] = []
        let group = DispatchGroup()

        for provider in providers {
            if provider.hasItemConformingToTypeIdentifier(UTType.fileURL.identifier) {
                group.enter()
                provider.loadItem(forTypeIdentifier: UTType.fileURL.identifier, options: nil) { item, _ in
                    defer { group.leave() }
                    if let data = item as? Data,
                       let url = URL(dataRepresentation: data, relativeTo: nil) {
                        DispatchQueue.main.async {
                            collectedURLs.append(url)
                        }
                    } else if let url = item as? URL {
                        DispatchQueue.main.async {
                            collectedURLs.append(url)
                        }
                    }
                }
            }
        }

        group.notify(queue: .main) {
            if !collectedURLs.isEmpty {
                viewModel.addURLs(collectedURLs)
            }
        }
        return true
    }
}
