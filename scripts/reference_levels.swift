// Prints reference levels from the Swift app's noise generator, for the
// constants in crates/rumber-dsp/tests/spectrum.rs. With a folder argument it
// also writes one 10-second mono WAV per noise type there, for listening.
//
// Build and run from the rumber repo root:
//   swiftc -O -parse-as-library -o target/reference_levels \
//     scripts/reference_levels.swift ~/code/umber/Umber/NoiseGenerator.swift
//   target/reference_levels [folder]

import AVFoundation

@main
struct ReferenceLevels {
    static let sampleRate: Float = 48000
    static let bandCenters: [Float] = [63, 125, 250, 500, 1000, 2000, 4000, 8000]

    static func main() throws {
        let count = Int(sampleRate) * 120
        for type in [NoiseType.white, .pink, .brown] {
            let generator = NoiseGenerator()
            generator.sampleRate = sampleRate
            let bands = bandCenters.map { BandPassFilter(center: $0, q: 1.414, sampleRate: sampleRate) }
            var total = 0.0
            var bandTotals = [Double](repeating: 0, count: bands.count)
            for _ in 0..<count {
                let x = generator.generateSample(type: type)
                total += Double(x * x)
                for (i, band) in bands.enumerated() {
                    let y = Double(band.process(x))
                    bandTotals[i] += y * y
                }
            }
            let rms = { (sum: Double) in String(format: "%.5f", (sum / Double(count)).squareRoot()) }
            print("\(type.rawValue): rms \(rms(total)), bands [\(bandTotals.map(rms).joined(separator: ", "))]")

            if CommandLine.arguments.count > 1 {
                try writeWAV(type, to: URL(fileURLWithPath: CommandLine.arguments[1]))
            }
        }
    }

    static func writeWAV(_ type: NoiseType, to folder: URL) throws {
        let generator = NoiseGenerator()
        generator.sampleRate = sampleRate
        let format = AVAudioFormat(standardFormatWithSampleRate: Double(sampleRate), channels: 1)!
        let frames = AVAudioFrameCount(sampleRate) * 10
        let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: frames)!
        buffer.frameLength = frames
        for i in 0..<Int(frames) {
            buffer.floatChannelData![0][i] = generator.generateSample(type: type)
        }
        let file = try AVAudioFile(
            forWriting: folder.appendingPathComponent("\(type.rawValue).wav"), settings: format.settings)
        try file.write(from: buffer)
    }
}
