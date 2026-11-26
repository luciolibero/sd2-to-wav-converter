import Foundation
import AVFoundation

/// Riproduttore di anteprima audio in tempo reale per file SD2 (anche privi di Resource Fork o Split Stereo)
@MainActor
public final class AudioPreviewPlayer: NSObject, ObservableObject, AVAudioPlayerDelegate {
    @Published public var playingItemID: UUID? = nil
    @Published public var isPlaying: Bool = false

    private var player: AVAudioPlayer?

    public override init() {
        super.init()
    }

    public func togglePreview(itemID: UUID, info: SD2FileInfo, partnerInfo: SD2FileInfo? = nil) {
        if playingItemID == itemID && isPlaying {
            stop()
            return
        }
        playPreview(itemID: itemID, info: info, partnerInfo: partnerInfo)
    }

    public func playPreview(itemID: UUID, info: SD2FileInfo, partnerInfo: SD2FileInfo? = nil) {
        stop()

        do {
            // Generiamo un buffer WAV in memoria dei primi 15 secondi per un'anteprima istantanea
            let maxPreviewSeconds = 15
            let wavData = try buildPreviewWAVData(info: info, partnerInfo: partnerInfo, maxSeconds: maxPreviewSeconds)
            let audioPlayer = try AVAudioPlayer(data: wavData, fileTypeHint: AVFileType.wav.rawValue)
            audioPlayer.delegate = self
            audioPlayer.prepareToPlay()
            if audioPlayer.play() {
                self.player = audioPlayer
                self.playingItemID = itemID
                self.isPlaying = true
            }
        } catch {
            self.stop()
        }
    }

    public func stop() {
        player?.stop()
        player = nil
        playingItemID = nil
        isPlaying = false
    }

    nonisolated public func audioPlayerDidFinishPlaying(_ player: AVAudioPlayer, successfully flag: Bool) {
        Task { @MainActor in
            self.stop()
        }
    }

    private func buildPreviewWAVData(info: SD2FileInfo, partnerInfo: SD2FileInfo?, maxSeconds: Int) throws -> Data {
        let format = info.format
        let bytesPerSample = format.bytesPerSample

        if let rightInfo = partnerInfo {
            let maxFrames = min(
                Int(info.dataByteCount) / max(1, bytesPerSample),
                Int(rightInfo.dataByteCount) / max(1, bytesPerSample),
                format.sampleRate * maxSeconds
            )
            let bytesToRead = maxFrames * bytesPerSample
            let leftHandle = try FileHandle(forReadingFrom: info.url)
            let rightHandle = try FileHandle(forReadingFrom: rightInfo.url)
            defer {
                try? leftHandle.close()
                try? rightHandle.close()
            }
            try leftHandle.seek(toOffset: info.dataOffset)
            try rightHandle.seek(toOffset: rightInfo.dataOffset)

            let lData = (try leftHandle.read(upToCount: bytesToRead)) ?? Data()
            let rData = (try rightHandle.read(upToCount: bytesToRead)) ?? Data()
            let actualFrames = min(lData.count, rData.count) / bytesPerSample

            let lConv = SD2ToWAVConverter.convertBigEndianPCMToWAVLittleEndian(
                lData, count: actualFrames * bytesPerSample, bytesPerSample: bytesPerSample
            )
            let rConv = SD2ToWAVConverter.convertBigEndianPCMToWAVLittleEndian(
                rData, count: actualFrames * bytesPerSample, bytesPerSample: bytesPerSample
            )

            var interleaved = Data(count: actualFrames * bytesPerSample * 2)
            lConv.withUnsafeBytes { lRaw in
                rConv.withUnsafeBytes { rRaw in
                    interleaved.withUnsafeMutableBytes { outRaw in
                        guard let lPtr = lRaw.bindMemory(to: UInt8.self).baseAddress,
                              let rPtr = rRaw.bindMemory(to: UInt8.self).baseAddress,
                              let dst = outRaw.bindMemory(to: UInt8.self).baseAddress else { return }
                        for f in 0..<actualFrames {
                            let srcOff = f * bytesPerSample
                            let dstOff = f * bytesPerSample * 2
                            for b in 0..<bytesPerSample {
                                dst[dstOff + b] = lPtr[srcOff + b]
                                dst[dstOff + bytesPerSample + b] = rPtr[srcOff + b]
                            }
                        }
                    }
                }
            }

            var header = SD2ToWAVConverter.buildWAVHeader(
                pcmDataLength: UInt64(interleaved.count),
                sampleRate: UInt32(format.sampleRate),
                channels: 2,
                bytesPerSample: UInt16(bytesPerSample)
            )
            header.append(interleaved)
            return header
        } else {
            let bytesPerFrame = max(1, bytesPerSample * format.channels)
            let maxFrames = min(Int(info.totalFrames), format.sampleRate * maxSeconds)
            let bytesToRead = maxFrames * bytesPerFrame

            let handle = try FileHandle(forReadingFrom: info.url)
            defer { try? handle.close() }
            try handle.seek(toOffset: info.dataOffset)

            let raw = (try handle.read(upToCount: bytesToRead)) ?? Data()
            let aligned = (raw.count / bytesPerFrame) * bytesPerFrame
            let converted = SD2ToWAVConverter.convertBigEndianPCMToWAVLittleEndian(
                raw,
                count: aligned,
                bytesPerSample: bytesPerSample
            )

            var header = SD2ToWAVConverter.buildWAVHeader(
                pcmDataLength: UInt64(converted.count),
                sampleRate: UInt32(format.sampleRate),
                channels: UInt16(format.channels),
                bytesPerSample: UInt16(bytesPerSample)
            )
            header.append(converted)
            return header
        }
    }
}
