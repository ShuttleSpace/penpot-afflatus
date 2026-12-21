import Foundation
import Vision
import AppKit

struct Word: Codable { let text: String; let confidence: Float; let x: Double; let y: Double; let w: Double; let h: Double }
struct Observation: Codable {
  let kind: String = "ExtractionObservation"
  let image: String
  let model: String
  let prompt_version: String
  let coordinate_system: String
  let confidence: Float
  let regions: [Word]
  let revision: Int
}

guard CommandLine.arguments.count > 1 else { fputs("usage: ocr <image>\n", stderr); exit(2) }
let path = CommandLine.arguments[1]
guard let image = NSImage(contentsOfFile: path), let cg = image.cgImage(forProposedRect: nil, context: nil, hints: nil) else {
  fputs("cannot load image \(path)\n", stderr); exit(1)
}
let request = VNRecognizeTextRequest()
request.recognitionLevel = .accurate
request.usesLanguageCorrection = false
let handler = VNImageRequestHandler(cgImage: cg, options: [:])
try handler.perform([request])
var words: [Word] = []
var confSum: Float = 0
for obs in (request.results ?? []) {
  guard let candidate = obs.topCandidates(1).first else { continue }
  let b = obs.boundingBox
  words.append(Word(text: candidate.string, confidence: candidate.confidence, x: Double(b.origin.x), y: Double(b.origin.y), w: Double(b.size.width), h: Double(b.size.height)))
  confSum += candidate.confidence
}
let os = ProcessInfo.processInfo.operatingSystemVersionString
let obs = Observation(
  image: URL(fileURLWithPath: path).lastPathComponent,
  model: "apple-vision-text-\(VNRecognizeTextRequest.currentRevision)-\(os)",
  prompt_version: "none:VNRecognizeTextRequest.accurate",
  coordinate_system: "vision-normalized-bottom-left",
  confidence: words.isEmpty ? 0 : confSum / Float(words.count),
  regions: words,
  revision: Int(VNRecognizeTextRequest.currentRevision)
)
let enc = JSONEncoder(); enc.outputFormatting = [.sortedKeys]
print(String(data: try enc.encode(obs), encoding: .utf8)!)
