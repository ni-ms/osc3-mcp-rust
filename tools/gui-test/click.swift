import CoreGraphics
import Foundation
// Usage: click <owner-substring> <x> <y>   (points, relative to the window's top-left)
let a = CommandLine.arguments
let needle = a[1].lowercased(); let rx = Double(a[2])!; let ry = Double(a[3])!
let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
var origin: (Double, Double)? = nil; var best = 0.0
for w in list {
  let owner = (w[kCGWindowOwnerName as String] as? String ?? "").lowercased()
  guard owner.contains(needle) else { continue }
  // TARGET_PID picks one instance when several copies of the app are open.
  if let want = ProcessInfo.processInfo.environment["TARGET_PID"], let pid = w[kCGWindowOwnerPID as String] as? Int, String(pid) != want { continue }
  let b = w[kCGWindowBounds as String] as? [String: Double] ?? [:]
  let area = (b["Width"] ?? 0) * (b["Height"] ?? 0)
  if area > best { best = area; origin = (b["X"] ?? 0, b["Y"] ?? 0) }
}
guard let o = origin else { print("no window"); exit(1) }
let hold = a.count > 4 ? UInt32(a[4])! : 60000
let p = CGPoint(x: o.0 + rx, y: o.1 + ry)
CGEvent(mouseEventSource: nil, mouseType: .mouseMoved, mouseCursorPosition: p, mouseButton: .left)?.post(tap: .cghidEventTap)
usleep(80000)
for t in [CGEventType.leftMouseDown, .leftMouseUp] {
  CGEvent(mouseEventSource: nil, mouseType: t, mouseCursorPosition: p, mouseButton: .left)?.post(tap: .cghidEventTap)
  usleep(hold)
}
print("clicked \(p)")
