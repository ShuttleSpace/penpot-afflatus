import AppKit
import Foundation

struct TextItem { let text: String; let x: CGFloat; let y: CGFloat; let size: CGFloat; let bold: Bool }
struct Sample { let id: String; let bg: NSColor; let panel: NSColor; let items: [TextItem]; let accent: NSColor }

let samples: [Sample] = [
  Sample(id: "ui-sample-01", bg: NSColor(calibratedRed: 0.94, green: 0.95, blue: 0.97, alpha: 1), panel: .white, items: [
    TextItem(text: "Design Intelligence", x: 40, y: 28, size: 26, bold: true),
    TextItem(text: "Library", x: 40, y: 100, size: 18, bold: true),
    TextItem(text: "Research Board", x: 40, y: 140, size: 20, bold: false),
    TextItem(text: "Checkout Flow", x: 220, y: 100, size: 18, bold: true),
    TextItem(text: "Review Changes", x: 510, y: 100, size: 18, bold: true),
    TextItem(text: "Approve", x: 520, y: 470, size: 20, bold: true),
    TextItem(text: "Cancel", x: 650, y: 470, size: 20, bold: false)
  ], accent: NSColor(calibratedRed: 0.13, green: 0.45, blue: 0.9, alpha: 1)),
  Sample(id: "ui-sample-02", bg: NSColor(calibratedRed: 0.08, green: 0.09, blue: 0.12, alpha: 1), panel: NSColor(calibratedRed: 0.16, green: 0.17, blue: 0.21, alpha: 1), items: [
    TextItem(text: "Penpot Import", x: 40, y: 28, size: 24, bold: true),
    TextItem(text: "Connected", x: 580, y: 30, size: 18, bold: true),
    TextItem(text: "Pages", x: 40, y: 110, size: 18, bold: true),
    TextItem(text: "Home Screen", x: 40, y: 150, size: 20, bold: false),
    TextItem(text: "Product Detail", x: 40, y: 190, size: 20, bold: false),
    TextItem(text: "Checkout", x: 40, y: 230, size: 20, bold: false),
    TextItem(text: "Export Assets", x: 520, y: 520, size: 20, bold: true)
  ], accent: NSColor(calibratedRed: 0.2, green: 0.7, blue: 0.55, alpha: 1)),
  Sample(id: "ui-sample-03", bg: NSColor(calibratedRed: 0.96, green: 0.94, blue: 0.9, alpha: 1), panel: .white, items: [
    TextItem(text: "Review Queue", x: 40, y: 28, size: 25, bold: true),
    TextItem(text: "3 observations pending", x: 40, y: 72, size: 18, bold: false),
    TextItem(text: "Region: Checkout Card", x: 40, y: 140, size: 19, bold: true),
    TextItem(text: "Confidence 0.91", x: 40, y: 180, size: 17, bold: false),
    TextItem(text: "Verify", x: 620, y: 140, size: 19, bold: true),
    TextItem(text: "Reject", x: 620, y: 180, size: 19, bold: false),
    TextItem(text: "Next Item", x: 40, y: 500, size: 20, bold: true)
  ], accent: NSColor(calibratedRed: 0.85, green: 0.42, blue: 0.18, alpha: 1))
]

func render(_ s: Sample, to dir: URL) throws {
  let w = 800, h = 600
  guard let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: w, pixelsHigh: h, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0) else { fatalError("rep") }
  NSGraphicsContext.saveGraphicsState()
  NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
  let rect = NSRect(x: 0, y: 0, width: w, height: h)
  s.bg.setFill(); rect.fill()
  let panelRect = NSRect(x: 20, y: 20, width: 760, height: 560)
  s.panel.setFill(); NSBezierPath(roundedRect: panelRect, xRadius: 12, yRadius: 12).fill()
  s.accent.setFill(); NSRect(x: 20, y: 560, width: 760, height: 6).fill()
  for item in s.items {
    let para = NSMutableParagraphStyle(); para.alignment = .left
    let font = NSFont.systemFont(ofSize: item.size, weight: item.bold ? .bold : .regular)
    let attrs: [NSAttributedString.Key: Any] = [.font: font, .foregroundColor: NSColor.black, .paragraphStyle: para]
    let drawRect = NSRect(x: item.x, y: CGFloat(h) - item.y - item.size * 1.25, width: 700, height: item.size * 1.5)
    (item.text as NSString).draw(in: drawRect, withAttributes: attrs)
  }
  NSGraphicsContext.restoreGraphicsState()
  let png = rep.representation(using: .png, properties: [:])!
  try png.write(to: dir.appendingPathComponent("\(s.id).png"))
}

let out = CommandLine.arguments.count > 1 ? URL(fileURLWithPath: CommandLine.arguments[1]) : URL(fileURLWithPath: "tests/fixtures/vision/images")
try FileManager.default.createDirectory(at: out, withIntermediateDirectories: true)
for s in samples { try render(s, to: out) }
print("generated \(samples.count) images in \(out.path)")
