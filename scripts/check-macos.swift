// What check-macos.sh cannot do from a shell: read what is on a window through the accessibility
// API, and press keys and buttons the way a person does. It asks macOS for nothing it was not
// already allowed, and `allowed` says what that is.
import AppKit
import ApplicationServices

let arguments = Array(CommandLine.arguments.dropFirst())
func fail(_ why: String) -> Never {
  FileHandle.standardError.write((why + "\n").data(using: .utf8)!)
  exit(1)
}
func wanting<T>(_ why: String) -> T { fail(why) }
func word(_ index: Int) -> String {
  index < arguments.count ? arguments[index] : wanting("argument \(index) is missing")
}
func number(_ index: Int) -> Double { Double(word(index)) ?? wanting("\(word(index)) is no number") }

struct Seen {
  let element: AXUIElement
  let role: String
  let name: String
  let frame: CGRect
  let depth: Int
  let marks: String
}

func read(_ element: AXUIElement, _ attribute: String) -> CFTypeRef? {
  var value: CFTypeRef?
  AXUIElementCopyAttributeValue(element, attribute as CFString, &value)
  return value
}

func frame(_ element: AXUIElement) -> CGRect {
  var place = CGPoint.zero, size = CGSize.zero
  if let value = read(element, kAXPositionAttribute) { AXValueGetValue(value as! AXValue, .cgPoint, &place) }
  if let value = read(element, kAXSizeAttribute) { AXValueGetValue(value as! AXValue, .cgSize, &size) }
  return CGRect(origin: place, size: size)
}

func text(_ value: CFTypeRef?) -> String {
  switch value {
  case let words as String: return words
  case let count as NSNumber: return count.stringValue
  default: return ""
  }
}

func walk(_ element: AXUIElement, _ depth: Int, _ seen: inout [Seen]) {
  guard depth < 80, seen.count < 6000 else { return }
  let role = text(read(element, kAXRoleAttribute))
  let title = text(read(element, kAXTitleAttribute))
  let told = text(read(element, kAXDescriptionAttribute))
  let value = text(read(element, kAXValueAttribute))
  var marks = value == title || value == told ? "" : value
  if text(read(element, kAXSelectedAttribute)) == "1" { marks += " selected" }
  if text(read(element, kAXFocusedAttribute)) == "1" { marks += " focused" }
  if role == "AXMenuItem" {
    marks += " key=" + text(read(element, kAXMenuItemCmdCharAttribute))
      + "/" + text(read(element, kAXMenuItemCmdModifiersAttribute))
  }
  let name = !title.isEmpty ? title : !told.isEmpty ? told : role == "AXStaticText" ? value : ""
  seen.append(Seen(element: element, role: role, name: name, frame: frame(element), depth: depth, marks: marks))
  for child in read(element, kAXChildrenAttribute) as? [AXUIElement] ?? [] { walk(child, depth + 1, &seen) }
}

func pid() -> pid_t { pid_t(word(1)) ?? wanting("\(word(1)) is no process") }

/// Everything in the app's windows, or in its menu bar.
func tree(menus: Bool = false) -> [Seen] {
  let app = AXUIElementCreateApplication(pid())
  var seen: [Seen] = []
  if menus {
    if let bar = read(app, kAXMenuBarAttribute) { walk(bar as! AXUIElement, 0, &seen) }
    if let bar = read(app, "AXExtrasMenuBar") { walk(bar as! AXUIElement, 0, &seen) }
  } else {
    for window in read(app, kAXWindowsAttribute) as? [AXUIElement] ?? [] { walk(window, 0, &seen) }
    // the Dock has no window
    if seen.isEmpty { walk(app, 0, &seen) }
  }
  return seen
}

/// What bears `name` and can be pressed. `name` may end in `@Role`, for one of several of the name.
func find(_ asked: String) -> Seen? {
  let parts = asked.components(separatedBy: "@")
  let named = tree().filter {
    $0.name == parts[0] && $0.frame.width > 1 && $0.frame.height > 1
      && (parts.count < 2 || $0.role == parts[1])
  }
  return named.first { !["AXStaticText", "AXHeading", "AXGroup", "Heading"].contains($0.role) } ?? named.first
}

func post(_ event: CGEvent?) {
  event?.post(tap: .cghidEventTap)
  usleep(40_000)
}
func mouse(_ kind: CGEventType, _ at: CGPoint) {
  post(CGEvent(mouseEventSource: nil, mouseType: kind, mouseCursorPosition: at, mouseButton: kind == .rightMouseDown || kind == .rightMouseUp ? .right : .left))
}
func click(_ at: CGPoint, right: Bool = false) {
  // the pointer has to be seen moving for the window to know what it is over
  mouse(.mouseMoved, CGPoint(x: at.x - 3, y: at.y))
  mouse(.mouseMoved, at)
  usleep(80_000)
  mouse(right ? .rightMouseDown : .leftMouseDown, at)
  mouse(right ? .rightMouseUp : .leftMouseUp, at)
}

let codes: [String: CGKeyCode] = [
  "a": 0, "s": 1, "d": 2, "f": 3, "h": 4, "g": 5, "z": 6, "x": 7, "c": 8, "v": 9, "b": 11, "q": 12,
  "w": 13, "e": 14, "r": 15, "y": 16, "t": 17, "o": 31, "u": 32, "i": 34, "p": 35, "l": 37, "j": 38,
  "k": 40, "n": 45, "m": 46, ",": 43, ".": 47, "/": 44, "return": 36, "tab": 48, "space": 49,
  "delete": 51, "escape": 53, "left": 123, "right": 124, "down": 125, "up": 126, "f11": 103,
]
func press(_ chord: String) {
  var flags: CGEventFlags = []
  var key = ""
  for part in chord.split(separator: "-").map(String.init) {
    switch part {
    case "cmd": flags.insert(.maskCommand)
    case "shift": flags.insert(.maskShift)
    case "alt": flags.insert(.maskAlternate)
    case "ctrl": flags.insert(.maskControl)
    default: key = part
    }
  }
  guard let code = codes[key] else { fail("no key \(key)") }
  for down in [true, false] {
    let event = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: down)
    event?.flags = flags
    post(event)
  }
}
func type(_ words: String) {
  for letter in words {
    for down in [true, false] {
      let event = CGEvent(keyboardEventSource: nil, virtualKey: 0, keyDown: down)
      let units = Array(String(letter).utf16)
      event?.keyboardSetUnicodeString(stringLength: units.count, unicodeString: units)
      event?.flags = []
      post(event)
    }
  }
}

func show(_ seen: Seen) {
  let box = seen.frame
  print(String(repeating: "  ", count: seen.depth) + seen.role, "'\(seen.name)'",
    "\(Int(box.minX)),\(Int(box.minY)) \(Int(box.width))x\(Int(box.height))", seen.marks)
}

switch word(0) {
case "allowed":
  print("accessibility \(AXIsProcessTrusted())")
  print("screen recording \(CGPreflightScreenCaptureAccess())")
  print("posting events \(CGPreflightPostEventAccess())")
  for screen in NSScreen.screens { print("screen \(screen.frame) scale \(screen.backingScaleFactor) free \(screen.visibleFrame)") }
case "screen":
  // the smallest mode with room for this much, a sharp one before a plain one, until the next login
  let display = CGMainDisplayID()
  let every = CGDisplayCopyAllDisplayModes(display, [kCGDisplayShowDuplicateLowResolutionModes as String: true] as CFDictionary) as? [CGDisplayMode] ?? []
  for mode in every { print("mode \(mode.width)x\(mode.height) in \(mode.pixelWidth)x\(mode.pixelHeight)") }
  let roomy = every.filter { Double($0.width) >= number(1) && Double($0.height) >= number(2) }
  let best = roomy.min {
    let sharp = ($0.pixelWidth > $0.width, $1.pixelWidth > $1.width)
    return sharp.0 != sharp.1 ? sharp.0 : $0.width * $0.height < $1.width * $1.height
  }
  guard let best else { fail("no mode of the screen has that much room") }
  var change: CGDisplayConfigRef?
  CGBeginDisplayConfiguration(&change)
  CGConfigureDisplayWithDisplayMode(change, display, best, nil)
  let done = CGCompleteDisplayConfiguration(change, .forSession)
  print("took \(best.width)x\(best.height) in \(best.pixelWidth)x\(best.pixelHeight): \(done.rawValue)")
case "windows":
  // number, layer, place and name of every window of the process
  for window in CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
  where (window[kCGWindowOwnerPID as String] as? pid_t) == pid() {
    let box = window[kCGWindowBounds as String] as? [String: Double] ?? [:]
    print(window[kCGWindowNumber as String] ?? 0, window[kCGWindowLayer as String] ?? 0,
      Int(box["X"] ?? 0), Int(box["Y"] ?? 0), Int(box["Width"] ?? 0), Int(box["Height"] ?? 0),
      window[kCGWindowName as String] ?? "")
  }
case "tree": tree().forEach(show)
case "menus": tree(menus: true).forEach(show)
case "has": exit(find(word(2)) == nil ? 1 : 0)
case "where":
  guard let found = find(word(2)) else { fail("'\(word(2))' is not on the screen") }
  show(found)
case "press", "context":
  guard let found = find(word(2)) else { fail("'\(word(2))' is not on the screen") }
  show(found)
  click(CGPoint(x: found.frame.midX, y: found.frame.midY), right: word(0) == "context")
case "place":
  let app = AXUIElementCreateApplication(pid())
  guard let window = (read(app, kAXWindowsAttribute) as? [AXUIElement])?.first else { fail("no window") }
  var place = CGPoint(x: number(2), y: number(3)), size = CGSize(width: number(4), height: number(5))
  // macOS holds a window to the screen, so it is moved both before and after it grows
  AXUIElementSetAttributeValue(window, kAXPositionAttribute as CFString, AXValueCreate(.cgPoint, &place)!)
  AXUIElementSetAttributeValue(window, kAXSizeAttribute as CFString, AXValueCreate(.cgSize, &size)!)
  AXUIElementSetAttributeValue(window, kAXPositionAttribute as CFString, AXValueCreate(.cgPoint, &place)!)
  print("window at \(frame(window))")
case "click": click(CGPoint(x: number(1), y: number(2)))
case "drag":
  let from = CGPoint(x: number(1), y: number(2)), to = CGPoint(x: number(3), y: number(4))
  mouse(.mouseMoved, from)
  usleep(200_000)
  mouse(.leftMouseDown, from)
  for step in 1...20 {
    let part = CGFloat(step) / 20
    mouse(.leftMouseDragged, CGPoint(x: from.x + (to.x - from.x) * part, y: from.y + (to.y - from.y) * part))
    usleep(20_000)
  }
  mouse(.leftMouseUp, to)
case "hover":
  mouse(.mouseMoved, CGPoint(x: number(1) - 3, y: number(2)))
  mouse(.mouseMoved, CGPoint(x: number(1), y: number(2)))
case "scroll":
  mouse(.mouseMoved, CGPoint(x: number(1), y: number(2)))
  for _ in 0..<max(1, Int(abs(number(3)) / 40)) {
    post(CGEvent(scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 1, wheel1: number(3) > 0 ? -40 : 40, wheel2: 0, wheel3: 0))
  }
case "key": arguments.dropFirst().forEach(press)
case "type": type(word(1))
default: fail("no verb \(word(0))")
}
