// Where some words are on the screen, in points from its top left: "x y" of
// their middle. Reads a picture of the screen, so it finds what a person sees.
//
//   mac-find <picture of the whole screen> <words>
import AppKit
import Vision

let words = CommandLine.arguments[2]
guard let image = NSImage(contentsOfFile: CommandLine.arguments[1])?.cgImage(forProposedRect: nil, context: nil, hints: nil) else { exit(2) }
// Three times as large: on an ordinary screen small words are missed otherwise.
let w = image.width * 3, h = image.height * 3
let canvas = CGContext(data: nil, width: w, height: h, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)!
canvas.interpolationQuality = .high
canvas.draw(image, in: CGRect(x: 0, y: 0, width: w, height: h))
func read() throws -> [(VNRecognizedTextObservation, VNRecognizedText)] {
    let look = VNRecognizeTextRequest()
    look.recognitionLevel = .accurate
    look.usesLanguageCorrection = false
    try VNImageRequestHandler(cgImage: canvas.makeImage()!).perform([look])
    return (look.results ?? []).compactMap { r in r.topCandidates(1).first.map { (r, $0) } }
}
// And once more with its colours turned round: dark words on a white button
// in a dark window are missed otherwise.
var seen = try read()
canvas.setBlendMode(.difference)
canvas.setFillColor(CGColor(red: 1, green: 1, blue: 1, alpha: 1))
canvas.fill(CGRect(x: 0, y: 0, width: w, height: h))
seen += try read()
let screen = NSScreen.screens[0].frame
// A button's own words first: "Next" is also a word in a sentence.
if let (place, text) = seen.first(where: { $0.1.string == words }) ?? seen.first(where: { $0.1.string.contains(words) }), let range = text.string.range(of: words) {
    let box = (try? text.boundingBox(for: range))??.boundingBox ?? place.boundingBox
    print(Int(box.midX * screen.width), Int((1 - box.midY) * screen.height))
    exit(0)
}
let all = seen.map { $0.1.string }
FileHandle.standardError.write("no \"\(words)\" among: \(all.joined(separator: " | "))\n".data(using: .utf8)!)
exit(1)
