import SwiftUI
import AppKit

@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate {
    let viewModel = AppViewModel()

    func applicationDidFinishLaunching(_ notification: Notification) {
        NSApp.setActivationPolicy(.regular)
        NSApp.activate(ignoringOtherApps: true)
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
        true
    }

    func application(_ sender: NSApplication, openFiles filenames: [String]) {
        let urls = filenames.map { URL(fileURLWithPath: $0) }
        Task { @MainActor in
            viewModel.addURLs(urls)
        }
        sender.reply(toOpenOrPrint: .success)
    }

    @objc func showCustomAboutPanel(_ sender: Any?) {
        let t = viewModel.l10n
        let credits = NSAttributedString(
            string: t.aboutCredits,
            attributes: [
                .font: NSFont.systemFont(ofSize: 11.5),
                .foregroundColor: NSColor.secondaryLabelColor
            ]
        )
        NSApp.orderFrontStandardAboutPanel(options: [
            .applicationName: "SD2 to WAV — CQLab",
            .applicationVersion: "1.3.0 (CQLab Studio Edition)",
            .credits: credits,
            NSApplication.AboutPanelOptionKey(rawValue: "Copyright"): t.aboutCopyright
        ])
    }

    @objc func openKofiAction(_ sender: Any?) {
        viewModel.openKofiDonationPage()
    }

    @objc func openFilesAction(_ sender: Any?) {
        viewModel.selectFilesFromPanel()
    }

    @objc func convertAllAction(_ sender: Any?) {
        viewModel.convertAll()
    }

    @objc func clearListAction(_ sender: Any?) {
        viewModel.clearAll()
    }

    @objc func selectItalian(_ sender: Any?) {
        viewModel.language = .it
    }

    @objc func selectEnglish(_ sender: Any?) {
        viewModel.language = .en
    }

    func rebuildMainMenu() {
        let t = viewModel.l10n
        let mainMenu = NSMenu()

        // 1. Menu Applicazione
        let appMenuItem = NSMenuItem()
        mainMenu.addItem(appMenuItem)
        let appMenu = NSMenu()
        let aboutItem = NSMenuItem(
            title: t.menuAbout,
            action: #selector(showCustomAboutPanel(_:)),
            keyEquivalent: ""
        )
        aboutItem.target = self
        appMenu.addItem(aboutItem)

        let kofiItem = NSMenuItem(
            title: t.menuSupportKofi,
            action: #selector(openKofiAction(_:)),
            keyEquivalent: ""
        )
        kofiItem.target = self
        appMenu.addItem(kofiItem)

        appMenu.addItem(NSMenuItem.separator())
        appMenu.addItem(
            withTitle: t.menuQuit,
            action: #selector(NSApplication.terminate(_:)),
            keyEquivalent: "q"
        )
        appMenuItem.submenu = appMenu

        // 2. Menu File
        let fileMenuItem = NSMenuItem()
        mainMenu.addItem(fileMenuItem)
        let fileMenu = NSMenu(title: t.menuFile)

        let openItem = NSMenuItem(
            title: t.menuOpenFiles,
            action: #selector(openFilesAction(_:)),
            keyEquivalent: "o"
        )
        openItem.target = self
        fileMenu.addItem(openItem)

        let convertItem = NSMenuItem(
            title: t.menuConvertAll,
            action: #selector(convertAllAction(_:)),
            keyEquivalent: "r"
        )
        convertItem.target = self
        fileMenu.addItem(convertItem)

        fileMenu.addItem(NSMenuItem.separator())

        let clearItem = NSMenuItem(
            title: t.menuClearList,
            action: #selector(clearListAction(_:)),
            keyEquivalent: "k"
        )
        clearItem.target = self
        fileMenu.addItem(clearItem)

        fileMenuItem.submenu = fileMenu

        // 3. Menu Lingua / Language
        let langMenuItem = NSMenuItem()
        mainMenu.addItem(langMenuItem)
        let langMenu = NSMenu(title: t.menuLanguage)

        let itItem = NSMenuItem(
            title: "🇮🇹 Italiano (IT)",
            action: #selector(selectItalian(_:)),
            keyEquivalent: "1"
        )
        itItem.target = self
        itItem.state = (viewModel.language == .it) ? .on : .off
        langMenu.addItem(itItem)

        let enItem = NSMenuItem(
            title: "🇬🇧 English (EN)",
            action: #selector(selectEnglish(_:)),
            keyEquivalent: "2"
        )
        enItem.target = self
        enItem.state = (viewModel.language == .en) ? .on : .off
        langMenu.addItem(enItem)

        langMenuItem.submenu = langMenu

        NSApp.mainMenu = mainMenu
    }
}

@main
struct SD2ToWAVApp {
    static func main() {
        let args = Array(CommandLine.arguments.dropFirst()).filter { !$0.hasPrefix("-NS") && !$0.hasPrefix("-psn_") }

        if args.contains("--help") || args.contains("-h") {
            printCLIUsage()
            return
        }

        if args.contains("--cli") || args.contains("--inspect") {
            let exitCode = runCLIMode(args: args.filter { $0 != "--cli" })
            Foundation.exit(exitCode)
        }

        // Avvio interfaccia grafica nativa macOS
        let app = NSApplication.shared
        let delegate = AppDelegate()
        app.delegate = delegate

        delegate.viewModel.onLanguageChanged = { _ in
            delegate.rebuildMainMenu()
        }
        delegate.rebuildMainMenu()

        if !args.isEmpty {
            let initialURLs = args.map { URL(fileURLWithPath: $0) }
            Task { @MainActor in
                delegate.viewModel.addURLs(initialURLs)
            }
        }

        let contentView = ContentView(viewModel: delegate.viewModel)
        let window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 1020, height: 640),
            styleMask: [.titled, .closable, .miniaturizable, .resizable],
            backing: .buffered,
            defer: false
        )
        window.center()
        window.title = "SD2 to WAV Converter — CQLab"
        window.contentView = NSHostingView(rootView: contentView)
        window.makeKeyAndOrderFront(nil)

        app.run()
    }

    // MARK: - Modalità CLI (opzionale da terminale con --cli o --inspect)

    private static func printCLIUsage() {
        print("""
        SD2 to WAV Converter — CQLab v1.3.0 (macOS GUI + CLI | IT / EN)
        Converte file Sound Designer II (.sd2) in WAV preservando le identiche caratteristiche dell'originale.
        Converts Sound Designer II (.sd2) files to WAV preserving the exact original characteristics.

        Uso / Usage:
          GUI (macOS App):
            open "SD2 to WAV Converter.app"

          Terminale / CLI:
            sd2wav --cli [options] <file_or_folder_1> [file_or_folder_2 ...]
            sd2wav --inspect <file_or_folder_1> [file_or_folder_2 ...]

        Opzioni / Options:
          -o, --output <dir>          Cartella di destinazione / Output folder for WAV files
          --metadata <auto|bwf|off>   Metadati DAW (BWF bext, cue/LIST, smpl) (default: auto)
          --inspect                   Mostra metadati/timecode/regioni/marker/loop senza convertire
          --sr <Hz>                   Default Sample Rate when Resource Fork is missing (default: 44100)
          --bits <8|16|24|32>         Default Bit Depth when Resource Fork is missing (default: 16)
          --channels <1|2>            Default Channels when Resource Fork is missing (default: 2)
          --no-split-merge            Do not auto-merge Split Stereo (.L / .R) pairs
          -h, --help                  Mostra questo aiuto / Show this help message
        """)
    }

    private static func runCLIMode(args: [String]) -> Int32 {
        var outputDir: URL? = nil
        var fallbackSR = 44100
        var fallbackBits: Int? = nil
        var fallbackChannels: Int? = nil
        var mergeSplit = true
        var metadataMode: WAVMetadataMode = .auto
        var inspectOnly = false
        var inputPaths: [String] = []

        var i = 0
        while i < args.count {
            let arg = args[i]
            switch arg {
            case "--inspect":
                inspectOnly = true
            case "--metadata":
                if i + 1 < args.count {
                    if let parsed = WAVMetadataMode.fromCLIString(args[i + 1]) {
                        metadataMode = parsed
                    } else {
                        fputs("Invalid --metadata value '\(args[i + 1])'. Expected: auto, bwf, off.\n", stderr)
                        return 1
                    }
                    i += 1
                }
            case "-o", "--output":
                if i + 1 < args.count {
                    outputDir = URL(fileURLWithPath: args[i + 1])
                    i += 1
                }
            case "--sr":
                if i + 1 < args.count, let v = Int(args[i + 1]) {
                    fallbackSR = v
                    i += 1
                }
            case "--bits":
                if i + 1 < args.count, let v = Int(args[i + 1]) {
                    fallbackBits = v
                    i += 1
                }
            case "--channels":
                if i + 1 < args.count, let v = Int(args[i + 1]) {
                    fallbackChannels = v
                    i += 1
                }
            case "--no-split-merge":
                mergeSplit = false
            default:
                inputPaths.append(arg)
            }
            i += 1
        }

        if inputPaths.isEmpty {
            printCLIUsage()
            return 1
        }

        var rawFiles: [SD2FileInfo] = []
        let fm = FileManager.default

        func applyFallbacks(_ info: inout SD2FileInfo) {
            if info.metadataSource == .heuristic {
                if let b = fallbackBits { info.format.bytesPerSample = max(1, min(4, b / 8)) }
                if let c = fallbackChannels { info.format.channels = max(1, c) }
            }
        }

        for path in inputPaths {
            let url = URL(fileURLWithPath: path)
            var isDir: ObjCBool = false
            guard fm.fileExists(atPath: url.path, isDirectory: &isDir) else {
                print("⚠️ Percorso non trovato / Path not found: \(path)")
                continue
            }
            if isDir.boolValue {
                if let enumerator = fm.enumerator(at: url, includingPropertiesForKeys: [.isRegularFileKey], options: [.skipsHiddenFiles]) {
                    for case let fURL as URL in enumerator where SD2Parser.isLikelySD2File(url: fURL) {
                        if var info = try? SD2Parser.analyze(url: fURL, fallbackSampleRate: fallbackSR) {
                            applyFallbacks(&info)
                            rawFiles.append(info)
                        }
                    }
                }
            } else {
                if var info = try? SD2Parser.analyze(url: url, fallbackSampleRate: fallbackSR) {
                    applyFallbacks(&info)
                    rawFiles.append(info)
                }
            }
        }

        guard !rawFiles.isEmpty else {
            print("Nessun file SD2 valido trovato / No valid SD2 files found.")
            return 1
        }

        var used = Set<URL>()
        var failures = 0

        if mergeSplit {
            var rightMap: [String: SD2FileInfo] = [:]
            for info in rawFiles {
                if let m = SplitStereoDetector.splitChannelRole(forFileName: info.url.lastPathComponent),
                   m.role == .right, info.format.channels == 1 {
                    let k = info.url.deletingLastPathComponent().path + "/" + m.baseTitle.lowercased()
                    rightMap[k] = info
                }
            }

            for info in rawFiles {
                if used.contains(info.url) { continue }
                if let m = SplitStereoDetector.splitChannelRole(forFileName: info.url.lastPathComponent),
                   m.role == .left, info.format.channels == 1 {
                    let k = info.url.deletingLastPathComponent().path + "/" + m.baseTitle.lowercased()
                    if var rightInfo = rightMap[k], !used.contains(rightInfo.url) {
                        var leftInfo = info
                        if leftInfo.metadataSource.hasOriginalMetadata && !rightInfo.metadataSource.hasOriginalMetadata {
                            rightInfo.format = leftInfo.format
                        } else if rightInfo.metadataSource.hasOriginalMetadata && !leftInfo.metadataSource.hasOriginalMetadata {
                            leftInfo.format = rightInfo.format
                        }
                        used.insert(leftInfo.url)
                        used.insert(rightInfo.url)

                        let mergedMeta = SD2RichMetadata.mergeSplitStereo(
                            left: leftInfo.richMetadata,
                            right: rightInfo.richMetadata
                        )

                        if inspectOnly {
                            printInspectReport(
                                title: "\(leftInfo.url.lastPathComponent) + \(rightInfo.url.lastPathComponent) (Split Stereo)",
                                sampleRate: leftInfo.format.sampleRate,
                                bits: leftInfo.format.bitsPerSample,
                                channels: 2,
                                frames: min(leftInfo.totalFrames, rightInfo.totalFrames),
                                duration: leftInfo.formattedDuration,
                                sourceLabel: leftInfo.metadataSource.rawValue,
                                meta: mergedMeta
                            )
                            continue
                        }

                        if let (lTS, rTS) = mergedMeta.splitTimestampMismatch {
                            fputs(
                                "Warning: BWF timestamp differs between L (\(formatSamplesAsTimecode(lTS, sampleRate: leftInfo.format.sampleRate))) and R (\(formatSamplesAsTimecode(rTS, sampleRate: leftInfo.format.sampleRate))) — using L\n",
                                stderr
                            )
                        }

                        let destDir = outputDir ?? leftInfo.url.deletingLastPathComponent()
                        let outURL = destDir.appendingPathComponent(m.baseTitle + ".wav")
                        do {
                            print("🔄 Split Stereo: \(leftInfo.url.lastPathComponent) + \(rightInfo.url.lastPathComponent) -> \(outURL.lastPathComponent) [\(leftInfo.format.sampleRate) Hz, \(leftInfo.format.bitsPerSample)-bit, Stereo | metadata=\(metadataMode.rawValue)]")
                            try SD2ToWAVConverter.convertSplitStereoPair(
                                leftInfo: leftInfo,
                                rightInfo: rightInfo,
                                outputURL: outURL,
                                preserveTimestamps: true,
                                metadataMode: metadataMode
                            )
                            print("✅ Created: \(outURL.path)")
                        } catch {
                            print("❌ Error: \(error.localizedDescription)")
                            failures += 1
                        }
                    }
                }
            }
        }

        for info in rawFiles where !used.contains(info.url) {
            if inspectOnly {
                printInspectReport(
                    title: info.url.lastPathComponent,
                    sampleRate: info.format.sampleRate,
                    bits: info.format.bitsPerSample,
                    channels: info.format.channels,
                    frames: info.totalFrames,
                    duration: info.formattedDuration,
                    sourceLabel: info.metadataSource.rawValue,
                    meta: info.richMetadata
                )
                continue
            }

            let destDir = outputDir ?? info.url.deletingLastPathComponent()
            let job = ConversionJobItem(primaryInfo: info)
            let outURL = destDir.appendingPathComponent(job.outputFileName)
            do {
                print("🔄 Convert: \(info.url.lastPathComponent) -> \(outURL.lastPathComponent) [\(info.format.sampleRate) Hz, \(info.format.bitsPerSample)-bit, \(info.format.channels) ch - \(info.metadataSource.rawValue) | metadata=\(metadataMode.rawValue)]")
                try SD2ToWAVConverter.convertSingleFile(
                    info: info,
                    outputURL: outURL,
                    preserveTimestamps: true,
                    metadataMode: metadataMode
                )
                print("✅ Created: \(outURL.path)")
            } catch {
                print("❌ Error on \(info.url.lastPathComponent): \(error.localizedDescription)")
                failures += 1
            }
        }

        return failures == 0 ? 0 : 2
    }

    private static func printInspectReport(
        title: String,
        sampleRate: Int,
        bits: Int,
        channels: Int,
        frames: UInt64,
        duration: String,
        sourceLabel: String,
        meta: SD2RichMetadata
    ) {
        print("============================================================")
        print("File: \(title)")
        print("  Audio:    \(sampleRate) Hz | \(bits)-bit | \(channels) ch | \(frames) frames (\(duration))")
        print("  Source:   \(sourceLabel)")
        if let tr = meta.effectiveTimeReference {
            print("  BWF TC:   \(formatSamplesAsTimecode(tr, sampleRate: sampleRate)) (\(tr) samples)")
        } else {
            print("  BWF TC:   (none)")
        }
        if let (lTS, rTS) = meta.splitTimestampMismatch {
            print("  WARNING:  L/R timestamp mismatch — L=\(formatSamplesAsTimecode(lTS, sampleRate: sampleRate)) vs R=\(formatSamplesAsTimecode(rTS, sampleRate: sampleRate)) (L will be used)")
        }
        if let comment = meta.comment {
            print("  Comment:  \(comment)")
        }
        if let midi = meta.midiNote {
            print("  MIDI Note: \(midi)")
        }
        print("  Regions:  \(meta.regions.count)")
        for r in meta.regions {
            let name = r.name.isEmpty ? "(unnamed)" : r.name
            let start = formatSamplesAsTimecode(UInt64(r.startFrame), sampleRate: sampleRate)
            let stop = formatSamplesAsTimecode(UInt64(r.stopFrame), sampleRate: sampleRate)
            print("    - [#\(r.id)] \(name) : \(start) -> \(stop) (len \(r.frameLength) frames)")
        }
        print("  Markers:  \(meta.markers.count)")
        for m in meta.markers {
            let pos = formatSamplesAsTimecode(UInt64(m.position), sampleRate: sampleRate)
            print("    - [#\(m.id)] \(m.name) @ \(pos) (\(m.position) frames)")
        }
        print("  Loops:    \(meta.loops.count)")
        for l in meta.loops {
            let kind = (l.loopType == .forward) ? "Forward" : "Ping-Pong"
            print("    - [#\(l.index)] \(kind): \(l.startFrame) -> \(l.endFrame) (ch \(l.channel))")
        }
    }
}
