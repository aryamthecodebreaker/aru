// Where some words are on the screen, in points from its top left: "x y" of
// their middle. Reads a picture of the screen, so it finds what a person sees.
//
//   mac-find <picture of the whole screen> <words>
import AppKit
import Vision

let words = CommandLine.arguments[2]
guard let image = NSImage(contentsOfFile: CommandLine.arguments[1])?.cgImage(forProposedRect: nil, context: nil, hints: nil) else { exit(2) }
let screen = NSScreen.screens[0].frame
var seen: [(CGRect, VNRecognizedText)] = []
func found(_ place: CGRect, _ text: VNRecognizedText, _ part: CGRect) -> Never {
    let own = text.string.range(of: words).flatMap { (try? text.boundingBox(for: $0))??.boundingBox } ?? place
    print(Int((part.minX + own.midX * part.width) * screen.width), Int((1 - part.minY - own.midY * part.height) * screen.height))
    exit(0)
}
// In two parts that overlap: a whole screen at once has words left out, also
// ones as plain as a button's. The top first, where the notch is.
for part in [CGRect(x: 0, y: 0.45, width: 1, height: 0.55), CGRect(x: 0, y: 0, width: 1, height: 0.55)] {
    // Three times as large: on an ordinary screen small words are missed otherwise.
    let w = image.width * 3, all = CGFloat(image.height * 3), h = Int(all * part.height)
    let canvas = CGContext(data: nil, width: w, height: h, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)!
    canvas.interpolationQuality = .high
    canvas.draw(image, in: CGRect(x: 0, y: -part.minY * all, width: CGFloat(w), height: all))
    for turned in [false, true] {
        if turned {
            // And once more with its colours turned round: dark words on a
            // white button in a dark window are missed otherwise.
            canvas.setBlendMode(.difference)
            canvas.setFillColor(CGColor(red: 1, green: 1, blue: 1, alpha: 1))
            canvas.fill(CGRect(x: 0, y: 0, width: w, height: h))
        }
        let look = VNRecognizeTextRequest()
        look.recognitionLevel = .accurate
        look.usesLanguageCorrection = false
        try VNImageRequestHandler(cgImage: canvas.makeImage()!).perform([look])
        for r in look.results ?? [] {
            guard let text = r.topCandidates(1).first else { continue }
            // A button's own words first: "Next" is also a word in a sentence.
            if text.string == words { found(r.boundingBox, text, part) }
            let b = r.boundingBox
            seen.append((CGRect(x: b.minX, y: part.minY + b.minY * part.height, width: b.width, height: b.height * part.height), text))
        }
    }
}
if let (place, text) = seen.first(where: { $0.1.string.contains(words) }), let range = text.string.range(of: words) {
    // Where in the line the words are; how high the line is, is known.
    let own = (try? text.boundingBox(for: range))??.boundingBox
    print(Int((own?.midX ?? place.midX) * screen.width), Int((1 - place.midY) * screen.height))
    exit(0)
}
let all = seen.map { $0.1.string }
FileHandle.standardError.write("no \"\(words)\" among: \(all.joined(separator: " | "))\n".data(using: .utf8)!)
exit(1)
