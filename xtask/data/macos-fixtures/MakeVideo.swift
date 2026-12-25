// MakeVideo.swift: writes the H.264 test videos every later step of macOS plays, so that no video file is committed
// (plan 06-30). The probe and, from 06-34 on, the Rust workflow compile it (swiftc) and give it the folder
// target/macos-video, which the tests read too.
//
//     make-video <folder>
//
//     tone.mp4         1280x720, 6 s, the left half red, the right half blue, a white bar in the bottom tenth
//                      that moves with the frame number, 30 frames a second, a 440 Hz AAC tone
//     silent.mp4       the same without a sound track
//     odd.mp4          854x480 cropped by a clean aperture to 853x479, else the nearest size the encoder takes
//     rotated.mp4      the same picture as tone.mp4 with a preferred transform of 90 degrees
//     short.mp4        0.5 s
//     vfr.mp4          6 s of frame times that alternate between 1/30 and 1/10 s
//     steps.mp4        64 s: eight flat colours of 1 s each, over and over, without a sound track, for the cover, pause and
//                      sync tests (the colours, their order and both lengths are STEPS, STEP_MS and STEPS_SECONDS of
//                      apps/sucrose/tests/common/readings.rs; apps/sucrose/tests/readings.rs compares them)
//     steps-3fps.mp4   steps.mp4 with 3 frames a second instead of 30, for mpv, which a hosted Mac draws in software
//                      (FEW_FRAMES_FPS of readings.rs says why)
//     steps-once.mp4   the same steps once, 8 s, for the test that lets a video play to its end
//     steps-long.mp4   the same steps over and over for 96 s, longer than a follower takes to log its second drift
//                      summary
//     header.webm      64 bytes: an EBML header with the DocType webm, then zeros
//     webm-named.mp4   the same bytes under the other name
//
// Output: one JSON object per file on stdout, with its size, duration and codec. The exit status is 1 when a file could
// not be written.

import AVFoundation
import CoreGraphics
import CoreMedia
import CoreVideo
import Foundation

typealias JSON = [String: Any]

struct Movie {
    let file: String
    let seconds: Double
    // The frame durations in thirtieths of a second, repeated.
    let pattern: [Int]
    let tone: Bool
    let rotated: Bool
    // Flat colours in steps instead of the two halves and the bar.
    var steps = false
    // The sizes to try, the first one the encoder takes is written.
    let sizes: [Size]
}

struct Size {
    let width: Int
    let height: Int
    // The clean aperture, when the picture is cropped by one.
    var cleanWidth = 0
    var cleanHeight = 0
}

struct Failure: Error {
    let reason: String
}

enum Fixtures {
    static let sampleRate = 44_100
    static let large = [Size(width: 1280, height: 720)]
    static let movies = [
        Movie(file: "tone.mp4", seconds: 6, pattern: [1], tone: true, rotated: false, sizes: large),
        Movie(file: "silent.mp4", seconds: 6, pattern: [1], tone: false, rotated: false, sizes: large),
        Movie(
            file: "odd.mp4", seconds: 6, pattern: [1], tone: true, rotated: false,
            sizes: [
                Size(width: 854, height: 480, cleanWidth: 853, cleanHeight: 479),
                Size(width: 853, height: 479),
                Size(width: 852, height: 478),
            ]),
        Movie(file: "rotated.mp4", seconds: 6, pattern: [1], tone: true, rotated: true, sizes: large),
        Movie(file: "short.mp4", seconds: 0.5, pattern: [1], tone: true, rotated: false, sizes: large),
        Movie(file: "vfr.mp4", seconds: 6, pattern: [1, 3], tone: true, rotated: false, sizes: large),
        Movie(
            file: "steps.mp4", seconds: stepsSeconds, pattern: [1], tone: false, rotated: false, steps: true,
            sizes: large),
        Movie(
            file: "steps-3fps.mp4", seconds: stepsSeconds, pattern: [fewFramesLast], tone: false, rotated: false,
            steps: true, sizes: large),
        Movie(
            file: "steps-once.mp4", seconds: stepsOnceSeconds, pattern: [1], tone: false, rotated: false, steps: true,
            sizes: large),
        Movie(
            file: "steps-long.mp4", seconds: stepsLongSeconds, pattern: [1], tone: false, rotated: false, steps: true,
            sizes: large),
    ]
    // Red, green and blue of each step, of 255: the corners of the cube from 60 to 190.
    static let stepColours: [(CGFloat, CGFloat, CGFloat)] = [
        (60, 60, 60), (190, 60, 60), (60, 190, 60), (60, 60, 190), (190, 190, 60), (190, 60, 190), (60, 190, 190),
        (190, 190, 190),
    ]
    // Frames of one step, at 30 frames a second: STEP_MS (1000) of the tests.
    static let stepFrames = 30
    // How long a frame of steps-3fps.mp4 lasts, in thirtieths of a second: 30 / FEW_FRAMES_FPS of the tests.
    static let fewFramesLast = 10
    // The length of steps.mp4 and steps-3fps.mp4: STEPS_SECONDS of the tests.
    static let stepsSeconds = 64.0
    // The lengths of steps-once.mp4 and steps-long.mp4: STEPS_ONCE_SECONDS and STEPS_LONG_SECONDS of the tests.
    static let stepsOnceSeconds = 8.0
    static let stepsLongSeconds = 96.0
}

func printLine(_ facts: JSON) {
    var line = Data("{\"error\":\"unserialisable\"}".utf8)
    if JSONSerialization.isValidJSONObject(facts),
        let data = try? JSONSerialization.data(withJSONObject: facts, options: [.sortedKeys])
    {
        line = data
    }
    line.append(contentsOf: [10])
    FileHandle.standardOutput.write(line)
}

// Frame "frame": red left, blue right, a white bar in the bottom tenth; with "steps", the flat colour of the step
// its time (in thirtieths of a second) lies in.
func picture(_ frame: Int, width: Int, height: Int, steps: Bool) throws -> CVPixelBuffer {
    var buffer: CVPixelBuffer?
    let status = CVPixelBufferCreate(kCFAllocatorDefault, width, height, kCVPixelFormatType_32BGRA, nil, &buffer)
    guard status == kCVReturnSuccess, let made = buffer else {
        throw Failure(reason: "no pixel buffer: \(status)")
    }
    CVPixelBufferLockBaseAddress(made, [])
    defer { CVPixelBufferUnlockBaseAddress(made, []) }
    let layout = CGImageAlphaInfo.premultipliedFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue
    guard let space = CGColorSpace(name: CGColorSpace.sRGB),
        let context = CGContext(
            data: CVPixelBufferGetBaseAddress(made), width: width, height: height, bitsPerComponent: 8,
            bytesPerRow: CVPixelBufferGetBytesPerRow(made), space: space, bitmapInfo: layout)
    else {
        throw Failure(reason: "no drawing context")
    }
    if steps {
        let (red, green, blue) = Fixtures.stepColours[(frame / Fixtures.stepFrames) % Fixtures.stepColours.count]
        context.setFillColor(CGColor(srgbRed: red / 255, green: green / 255, blue: blue / 255, alpha: 1))
        context.fill(CGRect(x: 0, y: 0, width: width, height: height))
        return made
    }
    let half = width / 2
    context.setFillColor(CGColor(srgbRed: 1, green: 0, blue: 0, alpha: 1))
    context.fill(CGRect(x: 0, y: 0, width: half, height: height))
    context.setFillColor(CGColor(srgbRed: 0, green: 0, blue: 1, alpha: 1))
    context.fill(CGRect(x: half, y: 0, width: width - half, height: height))
    let bar = width / 40
    // The context counts from the bottom, so this is the bottom of the picture.
    context.setFillColor(CGColor(srgbRed: 1, green: 1, blue: 1, alpha: 1))
    context.fill(CGRect(x: (frame * 8) % (width - bar), y: 0, width: bar, height: height / 10))
    return made
}

func toneFormat() throws -> CMAudioFormatDescription {
    var description = AudioStreamBasicDescription(
        mSampleRate: Float64(Fixtures.sampleRate), mFormatID: kAudioFormatLinearPCM,
        mFormatFlags: kAudioFormatFlagIsSignedInteger | kAudioFormatFlagIsPacked, mBytesPerPacket: 2,
        mFramesPerPacket: 1, mBytesPerFrame: 2, mChannelsPerFrame: 1, mBitsPerChannel: 16, mReserved: 0)
    var format: CMAudioFormatDescription?
    let status = CMAudioFormatDescriptionCreate(
        allocator: kCFAllocatorDefault, asbd: &description, layoutSize: 0, layout: nil, magicCookieSize: 0,
        magicCookie: nil, extensions: nil, formatDescriptionOut: &format)
    guard status == noErr, let made = format else {
        throw Failure(reason: "no audio format: \(status)")
    }
    return made
}

// "count" samples of a quiet 440 Hz tone from sample "start".
func toneSamples(_ format: CMAudioFormatDescription, from start: Int, count: Int) throws -> CMSampleBuffer {
    let step = 440.0 * 2.0 * Double.pi / Double(Fixtures.sampleRate)
    var samples = [Int16](repeating: 0, count: count)
    for offset in 0..<count {
        samples[offset] = Int16(sin(Double(start + offset) * step) * 3000)
    }
    let length = count * 2
    var block: CMBlockBuffer?
    let made = CMBlockBufferCreateWithMemoryBlock(
        allocator: kCFAllocatorDefault, memoryBlock: nil, blockLength: length, blockAllocator: kCFAllocatorDefault,
        customBlockSource: nil, offsetToData: 0, dataLength: length, flags: kCMBlockBufferAssureMemoryNowFlag,
        blockBufferOut: &block)
    guard made == noErr, let data = block else {
        throw Failure(reason: "no block buffer: \(made)")
    }
    let copied = samples.withUnsafeBytes { bytes -> OSStatus in
        guard let source = bytes.baseAddress else {
            return -1
        }
        return CMBlockBufferReplaceDataBytes(
            with: source, blockBuffer: data, offsetIntoDestination: 0, dataLength: length)
    }
    var sample: CMSampleBuffer?
    let status = CMAudioSampleBufferCreateReadyWithPacketDescriptions(
        allocator: kCFAllocatorDefault, dataBuffer: data, formatDescription: format, sampleCount: count,
        presentationTimeStamp: CMTime(value: CMTimeValue(start), timescale: CMTimeScale(Fixtures.sampleRate)),
        packetDescriptions: nil, sampleBufferOut: &sample)
    guard copied == noErr, status == noErr, let ready = sample else {
        throw Failure(reason: "no sample buffer: \(copied), \(status)")
    }
    return ready
}

func writeMovie(_ movie: Movie, size: Size, to url: URL) throws {
    try? FileManager.default.removeItem(at: url)
    let writer = try AVAssetWriter(outputURL: url, fileType: .mp4)
    var settings: [String: Any] = [
        AVVideoCodecKey: AVVideoCodecType.h264, AVVideoWidthKey: size.width, AVVideoHeightKey: size.height,
    ]
    if size.cleanWidth > 0 {
        let aperture: [String: Any] = [
            AVVideoCleanApertureWidthKey: size.cleanWidth, AVVideoCleanApertureHeightKey: size.cleanHeight,
            AVVideoCleanApertureHorizontalOffsetKey: 0, AVVideoCleanApertureVerticalOffsetKey: 0,
        ]
        settings[AVVideoCleanApertureKey] = aperture
    }
    // An input with settings the writer does not take raises an exception that ends the program.
    if !writer.canApply(outputSettings: settings, forMediaType: .video) {
        throw Failure(reason: "the writer does not take these settings")
    }
    let video = AVAssetWriterInput(mediaType: .video, outputSettings: settings)
    video.expectsMediaDataInRealTime = false
    if movie.rotated {
        video.transform = CGAffineTransform(a: 0, b: 1, c: -1, d: 0, tx: CGFloat(size.height), ty: 0)
    }
    let adaptor = AVAssetWriterInputPixelBufferAdaptor(assetWriterInput: video, sourcePixelBufferAttributes: nil)
    if !writer.canAdd(video) {
        throw Failure(reason: "the writer does not take the video input")
    }
    writer.add(video)

    var audio: AVAssetWriterInput?
    var format: CMAudioFormatDescription?
    if movie.tone {
        let audioSettings: [String: Any] = [
            AVFormatIDKey: kAudioFormatMPEG4AAC, AVSampleRateKey: Fixtures.sampleRate, AVNumberOfChannelsKey: 1,
            AVEncoderBitRateKey: 64_000,
        ]
        let input = AVAssetWriterInput(mediaType: .audio, outputSettings: audioSettings)
        input.expectsMediaDataInRealTime = false
        if !writer.canAdd(input) {
            throw Failure(reason: "the writer does not take the audio input")
        }
        writer.add(input)
        audio = input
        format = try toneFormat()
    }
    if !writer.startWriting() {
        throw Failure(reason: "writing did not start: \(String(describing: writer.error))")
    }
    writer.startSession(atSourceTime: .zero)

    var times: [Int] = []
    let end = Int((movie.seconds * 30).rounded())
    var at = 0
    while at < end {
        times.append(at)
        at += movie.pattern[(times.count - 1) % movie.pattern.count]
    }
    let total = movie.tone ? Int((movie.seconds * Double(Fixtures.sampleRate)).rounded()) : 0

    // Both tracks are fed as the writer asks for them, and each is closed as soon as it has all its data, so that
    // neither waits for the other.
    var frame = 0
    var sample = 0
    var videoDone = false
    var audioDone = audio == nil
    let deadline = Date(timeIntervalSinceNow: 90)
    while !videoDone || !audioDone {
        var moved = false
        if !videoDone && video.isReadyForMoreMediaData {
            if frame < times.count {
                try autoreleasepool {
                    // For the steps the frame's time counts, not its number.
                    let buffer = try picture(
                        movie.steps ? times[frame] : frame, width: size.width, height: size.height, steps: movie.steps)
                    let time = CMTime(value: CMTimeValue(times[frame]), timescale: 30)
                    if !adaptor.append(buffer, withPresentationTime: time) {
                        throw Failure(reason: "a frame was not taken: \(String(describing: writer.error))")
                    }
                }
                frame += 1
            } else {
                video.markAsFinished()
                videoDone = true
            }
            moved = true
        }
        if !audioDone, let input = audio, let description = format, input.isReadyForMoreMediaData {
            if sample < total {
                let count = min(1024, total - sample)
                let buffer = try toneSamples(description, from: sample, count: count)
                if !input.append(buffer) {
                    throw Failure(reason: "a sound buffer was not taken: \(String(describing: writer.error))")
                }
                sample += count
            } else {
                input.markAsFinished()
                audioDone = true
            }
            moved = true
        }
        if !moved {
            if writer.status == .failed || Date() > deadline {
                throw Failure(reason: "the writer stopped taking data: \(String(describing: writer.error))")
            }
            Thread.sleep(forTimeInterval: 0.005)
        }
    }
    writer.endSession(atSourceTime: CMTime(value: CMTimeValue(end), timescale: 30))
    let finished = DispatchSemaphore(value: 0)
    writer.finishWriting { finished.signal() }
    if finished.wait(timeout: .now() + 60) == .timedOut {
        throw Failure(reason: "finishing took more than 60 s")
    }
    if writer.status != .completed {
        throw Failure(reason: "not completed: \(String(describing: writer.error))")
    }
}

// What a task found in a file.
final class Found: @unchecked Sendable {
    var facts: JSON = [:]
}

func fourCharacters(_ code: FourCharCode) -> String {
    let bytes = [24, 16, 8, 0].map { UInt8((code >> UInt32($0)) & 255) }
    return String(bytes: bytes, encoding: .ascii) ?? "\(code)"
}

// The size, duration and codec of a written file, read back from it.
func readBack(_ url: URL) -> JSON {
    let found = Found()
    let done = DispatchSemaphore(value: 0)
    Task.detached {
        let asset = AVURLAsset(url: url)
        do {
            let duration = try await asset.load(.duration)
            found.facts["duration"] = (CMTimeGetSeconds(duration) * 1000).rounded() / 1000
            let audio = try await asset.loadTracks(withMediaType: .audio)
            found.facts["audio_tracks"] = audio.count
            let video = try await asset.loadTracks(withMediaType: .video)
            if let track = video.first {
                let natural = try await track.load(.naturalSize)
                let transform = try await track.load(.preferredTransform)
                let formats = try await track.load(.formatDescriptions)
                found.facts["natural_size"] = "\(Int(natural.width))x\(Int(natural.height))"
                found.facts["rotated"] = transform.b != 0
                if let format = formats.first {
                    let encoded = CMVideoFormatDescriptionGetDimensions(format)
                    let shown = CMVideoFormatDescriptionGetPresentationDimensions(
                        format, usePixelAspectRatio: true, useCleanAperture: true)
                    found.facts["encoded_size"] = "\(encoded.width)x\(encoded.height)"
                    found.facts["size"] = "\(Int(shown.width))x\(Int(shown.height))"
                    found.facts["codec"] = fourCharacters(CMFormatDescriptionGetMediaSubType(format))
                }
            }
        } catch {
            found.facts["error"] = "\(error)"
        }
        done.signal()
    }
    if done.wait(timeout: .now() + 30) == .timedOut {
        return ["error": "reading took more than 30 s"]
    }
    return found.facts
}

// An EBML header with the DocType webm and nothing behind it, filled with zeros to 64 bytes.
func webmHeader() -> Data {
    var bytes: [UInt8] = [
        0x1A, 0x45, 0xDF, 0xA3, 0x9F,
        0x42, 0x86, 0x81, 0x01,
        0x42, 0xF7, 0x81, 0x01,
        0x42, 0xF2, 0x81, 0x04,
        0x42, 0xF3, 0x81, 0x08,
        0x42, 0x82, 0x84, 0x77, 0x65, 0x62, 0x6D,
        0x42, 0x87, 0x81, 0x04,
        0x42, 0x85, 0x81, 0x02,
    ]
    while bytes.count < 64 {
        bytes.append(0)
    }
    return Data(bytes)
}

func makeAll(_ folder: String) -> Bool {
    let root = URL(fileURLWithPath: folder, isDirectory: true)
    do {
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
    } catch {
        printLine(["error": "no folder: \(error)"])
        return false
    }
    var complete = true
    for movie in Fixtures.movies {
        let url = root.appendingPathComponent(movie.file)
        var refused: [String] = []
        var written = false
        for size in movie.sizes where !written {
            do {
                try writeMovie(movie, size: size, to: url)
                written = true
            } catch {
                let why = (error as? Failure)?.reason ?? "\(error)"
                refused.append("\(size.width)x\(size.height): \(why)")
            }
        }
        var facts: JSON = written ? readBack(url) : ["error": "not written"]
        facts["file"] = movie.file
        if !refused.isEmpty {
            facts["refused"] = refused
        }
        facts["bytes"] = (try? Data(contentsOf: url).count) ?? 0
        printLine(facts)
        complete = complete && written
    }
    for name in ["header.webm", "webm-named.mp4"] {
        let data = webmHeader()
        do {
            try data.write(to: root.appendingPathComponent(name))
            printLine([
                "file": name, "bytes": data.count, "size": "0x0", "duration": 0, "codec": "none (a bare WebM header)",
            ])
        } catch {
            printLine(["file": name, "error": "\(error)"])
            complete = false
        }
    }
    return complete
}

if CommandLine.arguments.count < 2 {
    FileHandle.standardError.write(Data("usage: make-video <folder>\n".utf8))
    exit(2)
}
exit(makeAll(CommandLine.arguments[1]) ? 0 : 1)
