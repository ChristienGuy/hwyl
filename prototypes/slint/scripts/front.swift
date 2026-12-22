import AppKit
import CoreGraphics
// usage: front <seconds> <pid>  -- samples frontmost app + HUD window presence every 50ms
let secs = Double(CommandLine.arguments[1])!
let pid = Int32(CommandLine.arguments[2])!
let end = Date().addingTimeInterval(secs)
var last = ""
while Date() < end {
  let f = NSWorkspace.shared.frontmostApplication?.localizedName ?? "?"
  let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as! [[String: Any]]
  var hud = "none"
  for w in list where (w[kCGWindowOwnerPID as String] as? Int32) == pid {
    let b = w[kCGWindowBounds as String] as! [String: Any]
    if (b["Width"] as! Double) < 300 { hud = "HUD(layer \(w[kCGWindowLayer as String]!), \(b["X"]!),\(b["Y"]!) \(b["Width"]!)x\(b["Height"]!))" }
  }
  let line = "front=\(f) \(hud)"
  if line != last { print(String(format: "%.3f", Date().timeIntervalSince1970), line); fflush(stdout); last = line }
  usleep(50_000)
}
