import Cocoa
import FlutterMacOS

private final class FileDropOverlayView: NSView {
  weak var channel: FlutterMethodChannel?

  override func hitTest(_ point: NSPoint) -> NSView? {
    return nil
  }

  override func wantsPeriodicDraggingUpdates() -> Bool {
    return false
  }

  private func extractPaths(from info: NSDraggingInfo) -> [String] {
    var result: [String] = []
    var seen = Set<String>()
    let options: [NSPasteboard.ReadingOptionKey: Any] = [.urlReadingFileURLsOnly: true]
    if let urls = info.draggingPasteboard.readObjects(
      forClasses: [NSURL.self],
      options: options
    ) as? [NSURL] {
      for url in urls {
        let resolved = (url.filePathURL ?? (url as URL)).standardizedFileURL
        let path = resolved.path
        if !path.isEmpty && seen.insert(path).inserted {
          result.append(path)
        }
      }
    }
    if result.isEmpty,
       let filenames = info.draggingPasteboard.propertyList(
         forType: NSPasteboard.PasteboardType("NSFilenamesPboardType")
       ) as? [String] {
      for raw in filenames {
        let path = URL(fileURLWithPath: raw).standardizedFileURL.path
        if !path.isEmpty && seen.insert(path).inserted {
          result.append(path)
        }
      }
    }
    return result
  }

  private func hasReadableFiles(_ info: NSDraggingInfo) -> Bool {
    let options: [NSPasteboard.ReadingOptionKey: Any] = [.urlReadingFileURLsOnly: true]
    if info.draggingPasteboard.canReadObject(forClasses: [NSURL.self], options: options) {
      return true
    }
    return info.draggingPasteboard.availableType(
      from: [.fileURL, NSPasteboard.PasteboardType("NSFilenamesPboardType")]
    ) != nil
  }

  private func dragPosition(from info: NSDraggingInfo) -> NSPoint {
    let content = self.window?.contentView ?? self
    var point = content.convert(info.draggingLocation, from: nil)
    if !content.isFlipped {
      point.y = content.bounds.height - point.y
    }
    return point
  }

  private func hoverPayload(from info: NSDraggingInfo) -> [String: Any] {
    let point = dragPosition(from: info)
    let paths = extractPaths(from: info)
    var hasDirectory = false
    for path in paths {
      var isDir: ObjCBool = false
      if FileManager.default.fileExists(atPath: path, isDirectory: &isDir), isDir.boolValue {
        hasDirectory = true
        break
      }
    }
    return [
      "x": Double(point.x),
      "y": Double(point.y),
      "count": paths.count,
      "hasDirectory": hasDirectory,
    ]
  }

  override func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation {
    guard hasReadableFiles(sender) else { return [] }
    let payload = hoverPayload(from: sender)
    DispatchQueue.main.async { [weak self] in
      self?.channel?.invokeMethod("dragEntered", arguments: payload)
    }
    return .copy
  }

  override func draggingUpdated(_ sender: NSDraggingInfo) -> NSDragOperation {
    guard hasReadableFiles(sender) else { return [] }
    let payload = hoverPayload(from: sender)
    DispatchQueue.main.async { [weak self] in
      self?.channel?.invokeMethod("dragUpdated", arguments: payload)
    }
    return .copy
  }

  override func draggingExited(_ sender: NSDraggingInfo?) {
    DispatchQueue.main.async { [weak self] in
      self?.channel?.invokeMethod("dragExited", arguments: nil)
    }
  }

  override func draggingEnded(_ sender: NSDraggingInfo) {
    DispatchQueue.main.async { [weak self] in
      self?.channel?.invokeMethod("dragExited", arguments: nil)
    }
  }

  override func prepareForDragOperation(_ sender: NSDraggingInfo) -> Bool {
    return hasReadableFiles(sender)
  }

  override func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
    let paths = extractPaths(from: sender)
    guard !paths.isEmpty else {
      DispatchQueue.main.async { [weak self] in
        self?.channel?.invokeMethod("dragExited", arguments: nil)
      }
      return false
    }
    let point = dragPosition(from: sender)
    let payload: [String: Any] = [
      "paths": paths,
      "x": Double(point.x),
      "y": Double(point.y),
    ]
    DispatchQueue.main.async { [weak self] in
      self?.channel?.invokeMethod("filesDropped", arguments: payload)
    }
    return true
  }
}

class MainFlutterWindow: NSWindow {
  private weak var titlebarMouseTarget: NSView?
  private var fileDropChannel: FlutterMethodChannel?
  private var fileDropOverlay: FileDropOverlayView?

  override func awakeFromNib() {
    let flutterViewController = FlutterViewController()
    let windowFrame = self.frame
    self.contentViewController = flutterViewController
    self.setFrame(windowFrame, display: true)
    self.styleMask.insert(.fullSizeContentView)
    self.titleVisibility = .hidden
    self.titlebarAppearsTransparent = true
    self.isMovableByWindowBackground = false
    let toolbar = NSToolbar(identifier: "MeeraiMainToolbar")
    toolbar.showsBaselineSeparator = false
    self.toolbar = toolbar
    if #available(macOS 11.0, *) {
      self.toolbarStyle = .unifiedCompact
    }

    RegisterGeneratedPlugins(registry: flutterViewController)

    let channel = FlutterMethodChannel(
      name: "meerai/file_drop",
      binaryMessenger: flutterViewController.engine.binaryMessenger
    )
    self.fileDropChannel = channel
    let overlay = FileDropOverlayView(frame: flutterViewController.view.bounds)
    overlay.autoresizingMask = [.width, .height]
    overlay.channel = channel
    overlay.registerForDraggedTypes([
      .fileURL,
      NSPasteboard.PasteboardType("NSFilenamesPboardType"),
    ])
    flutterViewController.view.addSubview(overlay)
    self.fileDropOverlay = overlay

    super.awakeFromNib()
  }

  private func isOverStandardWindowButton(_ point: NSPoint) -> Bool {
    let types: [NSWindow.ButtonType] = [.closeButton, .miniaturizeButton, .zoomButton]
    for type in types {
      guard let button = standardWindowButton(type) else { continue }
      let rect = button.convert(button.bounds, to: nil).insetBy(dx: -4, dy: -4)
      if rect.contains(point) {
        return true
      }
    }
    return false
  }

  private func isInTitlebarContentArea(_ point: NSPoint) -> Bool {
    guard !styleMask.contains(.fullScreen) else { return false }
    guard point.y >= contentLayoutRect.maxY,
          point.y <= frame.height - 5,
          point.x >= 5,
          point.x <= frame.width - 5 else {
      return false
    }
    return !isOverStandardWindowButton(point)
  }

  override func sendEvent(_ event: NSEvent) {
    switch event.type {
    case .leftMouseDown:
      titlebarMouseTarget = nil
      let pt = event.locationInWindow
      if isInTitlebarContentArea(pt), let target = contentView?.hitTest(pt) {
        titlebarMouseTarget = target
        if !isKeyWindow {
          makeKey()
        }
        target.mouseDown(with: event)
        return
      }
    case .leftMouseDragged:
      if let target = titlebarMouseTarget {
        if NSEvent.pressedMouseButtons & 1 == 0 {
          titlebarMouseTarget = nil
        } else {
          target.mouseDragged(with: event)
          return
        }
      }
    case .leftMouseUp:
      if let target = titlebarMouseTarget {
        titlebarMouseTarget = nil
        target.mouseUp(with: event)
        return
      }
    case .rightMouseDown:
      let pt = event.locationInWindow
      if isInTitlebarContentArea(pt), let target = contentView?.hitTest(pt) {
        target.rightMouseDown(with: event)
        return
      }
    case .rightMouseUp:
      let pt = event.locationInWindow
      if isInTitlebarContentArea(pt), let target = contentView?.hitTest(pt) {
        target.rightMouseUp(with: event)
        return
      }
    default:
      break
    }
    super.sendEvent(event)
  }
}
