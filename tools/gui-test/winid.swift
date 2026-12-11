import CoreGraphics
import Foundation
// Usage: winid <owner-substring>  -> prints window id of the largest on-screen window owned by that process
let needle = CommandLine.arguments.count > 1 ? CommandLine.arguments[1].lowercased() : ""
let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
var best: (Int, Double) = (0, 0)
for w in list {
    let owner = (w[kCGWindowOwnerName as String] as? String ?? "").lowercased()
    guard owner.contains(needle) else { continue }
  // TARGET_PID picks one instance when several copies of the app are open.
  if let want = ProcessInfo.processInfo.environment["TARGET_PID"], let pid = w[kCGWindowOwnerPID as String] as? Int, String(pid) != want { continue }
    let b = w[kCGWindowBounds as String] as? [String: Double] ?? [:]
    let area = (b["Width"] ?? 0) * (b["Height"] ?? 0)
    if area > best.1 { best = (w[kCGWindowNumber as String] as? Int ?? 0, area) }
}
print(best.0)
