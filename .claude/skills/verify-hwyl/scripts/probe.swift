// What verify.sh can't do from a shell: a scratch window to move, and frames read from the window
// server rather than from Hwyl. Frames are `x y w h` in points from the top left of the main
// display, y down, as in Hwyl's log. None of it needs a permission.
import AppKit

func fail(_ why: String) -> Never {
    FileHandle.standardError.write(Data("probe: \(why)\n".utf8))
    exit(2)
}

func say(_ line: String) {
    print(line)
    fflush(stdout)
}

func text(_ r: CGRect) -> String {
    [r.minX, r.minY, r.width, r.height].map { String(Int($0.rounded())) }.joined(separator: " ")
}

/// The display with the menu bar: the scratch window opens there.
func mainScreen() -> NSScreen {
    guard let screen = NSScreen.screens.first else { fail("no display") }
    return screen
}

struct Window {
    let id: Int
    let pid: Int
    let frame: CGRect
}

/// Normal windows on screen: no menus, panels or menu bar items.
func windows() -> [Window] {
    let options: CGWindowListOption = [.optionOnScreenOnly, .excludeDesktopElements]
    let list = CGWindowListCopyWindowInfo(options, kCGNullWindowID) as? [[String: Any]] ?? []
    return list.compactMap { info in
        guard info[kCGWindowLayer as String] as? Int == 0,
            let id = info[kCGWindowNumber as String] as? Int,
            let pid = info[kCGWindowOwnerPID as String] as? Int,
            let bounds = info[kCGWindowBounds as String] as? NSDictionary,
            let frame = CGRect(dictionaryRepresentation: bounds)
        else { return nil }
        return Window(id: id, pid: pid, frame: frame)
    }
}

/// Where README.md says an action puts a window. Worked out here, not by Hwyl's code.
func expected(_ name: String, start: CGRect, gap: CGFloat) -> CGRect {
    let screen = mainScreen()
    let v = screen.visibleFrame
    let top = screen.frame.height - v.maxY + gap
    let height = v.height - 2 * gap
    let shares: [String: CGFloat] = ["half": 1 / 2, "third": 1 / 3, "two-thirds": 2 / 3]
    let parts = name.split(separator: "-", maxSplits: 1).map(String.init)
    if parts.count == 2, let share = shares[parts[1]] {
        let split = v.width * share - gap / 2
        switch parts[0] {
        case "left": return CGRect(x: v.minX + gap, y: top, width: split - gap, height: height)
        case "right": return CGRect(x: v.maxX - split, y: top, width: split - gap, height: height)
        default: break
        }
    }
    switch name {
    case "full": return CGRect(x: v.minX + gap, y: top, width: v.width - 2 * gap, height: height)
    case "start": return start
    case "centre":
        return CGRect(
            x: v.midX - start.width / 2, y: top + (height - start.height) / 2,
            width: start.width, height: start.height)
    default: fail("don't know where `\(name)` is")
    }
}

/// Stays until killed, or for two minutes if whoever started it died.
func scratchWindow() {
    let app = NSApplication.shared
    app.setActivationPolicy(.regular)
    let window = NSWindow(
        contentRect: NSRect(x: 260, y: 180, width: 640, height: 420),
        styleMask: [.titled, .resizable, .closable], backing: .buffered, defer: false)
    window.title = "hwyl-verify scratch window"
    window.isReleasedWhenClosed = false
    window.makeKeyAndOrderFront(nil)
    app.activate(ignoringOtherApps: true)
    DispatchQueue.main.asyncAfter(deadline: .now() + 120) { exit(0) }
    app.run()
}

/// Prints the window's frame each time it comes to rest: between its moves, `--action` waits longer.
func watch(pid: Int) {
    var said: CGRect?
    var last: CGRect?
    var since = Date()
    while let frame = windows().first(where: { $0.pid == pid })?.frame {
        if frame != last {
            last = frame
            since = Date()
        } else if frame != said, Date().timeIntervalSince(since) > 0.15 {
            said = frame
            say(text(frame))
        }
        usleep(20_000)
    }
}

func number(_ s: String) -> Int {
    guard let n = Int(s) else { fail("`\(s)` isn't a number") }
    return n
}

let args = Array(CommandLine.arguments.dropFirst())
switch args.first {
case "scratch": scratchWindow()
case "frontmost": say(String(NSWorkspace.shared.frontmostApplication?.processIdentifier ?? 0))
case "windows":
    for w in windows() { say("\(w.id) \(w.pid) \(text(w.frame))") }
case "watch" where args.count == 2: watch(pid: number(args[1]))
case "expected" where args.count == 7:
    let n = args[2...].map { CGFloat(number($0)) }
    let start = CGRect(x: n[0], y: n[1], width: n[2], height: n[3])
    say(text(expected(args[1], start: start, gap: n[4])))
case "can-screenshot": exit(CGPreflightScreenCaptureAccess() ? 0 : 1)
default: fail("usage: scratch | frontmost | windows | watch PID | expected NAME X Y W H GAP | can-screenshot")
}
