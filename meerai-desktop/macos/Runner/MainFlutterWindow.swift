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
  private var fileOpsChannel: FlutterMethodChannel?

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

    let opsChannel = FlutterMethodChannel(
      name: "meerai/file_ops",
      binaryMessenger: flutterViewController.engine.binaryMessenger
    )
    opsChannel.setMethodCallHandler { [weak self] call, result in
      self?.handleFileOpsCall(call, result: result)
    }
    self.fileOpsChannel = opsChannel

    super.awakeFromNib()
  }

  private static let fileListPasteboardType = NSPasteboard.PasteboardType("code/file-list")
  private static let filenamesPasteboardType = NSPasteboard.PasteboardType("NSFilenamesPboardType")
  private static let fileOpPasteboardType = NSPasteboard.PasteboardType("xyz.packvision.meerai.file-op")

  private func handleFileOpsCall(_ call: FlutterMethodCall, result: @escaping FlutterResult) {
    let args = call.arguments as? [String: Any]
    switch call.method {
    case "writeFileClipboard":
      let rawPaths = args?["paths"] as? [String] ?? []
      let operation = (args?["operation"] as? String) == "cut" ? "cut" : "copy"
      var urls: [URL] = []
      var standardizedPaths: [String] = []
      var seen = Set<String>()
      for raw in rawPaths {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmed.isEmpty { continue }
        let url = URL(fileURLWithPath: trimmed).standardizedFileURL
        if seen.insert(url.path).inserted {
          urls.append(url)
          standardizedPaths.append(url.path)
        }
      }
      if urls.isEmpty {
        result(["ok": false, "changeCount": NSPasteboard.general.changeCount])
        return
      }
      var items: [NSPasteboardItem] = []
      for (index, url) in urls.enumerated() {
        let item = NSPasteboardItem()
        item.setString(url.absoluteString, forType: .fileURL)
        if index == 0 {
          if let plistData = try? PropertyListSerialization.data(
            fromPropertyList: standardizedPaths,
            format: .xml,
            options: 0
          ) {
            item.setData(plistData, forType: Self.filenamesPasteboardType)
          }
          let fileList = urls.map { $0.absoluteString }.joined(separator: "\n")
          if let fileListData = fileList.data(using: .utf8) {
            item.setData(fileListData, forType: Self.fileListPasteboardType)
          }
          item.setString(operation, forType: Self.fileOpPasteboardType)
        }
        items.append(item)
      }
      let pb = NSPasteboard.general
      pb.clearContents()
      let ok = pb.writeObjects(items)
      result(["ok": ok, "changeCount": pb.changeCount])

    case "readFileClipboard":
      let pb = NSPasteboard.general
      var paths: [String] = []
      var seen = Set<String>()
      let options: [NSPasteboard.ReadingOptionKey: Any] = [.urlReadingFileURLsOnly: true]
      if let urls = pb.readObjects(forClasses: [NSURL.self], options: options) as? [NSURL] {
        for url in urls {
          let resolved = (url.filePathURL ?? (url as URL)).standardizedFileURL.path
          if !resolved.isEmpty && seen.insert(resolved).inserted {
            paths.append(resolved)
          }
        }
      }
      if paths.isEmpty,
         let filenames = pb.propertyList(forType: Self.filenamesPasteboardType) as? [String] {
        for raw in filenames {
          let resolved = URL(fileURLWithPath: raw).standardizedFileURL.path
          if !resolved.isEmpty && seen.insert(resolved).inserted {
            paths.append(resolved)
          }
        }
      }
      if paths.isEmpty {
        let rawList: String?
        if let data = pb.data(forType: Self.fileListPasteboardType) {
          rawList = String(data: data, encoding: .utf8)
        } else {
          rawList = pb.string(forType: Self.fileListPasteboardType)
        }
        if let rawList = rawList {
          for line in rawList.split(whereSeparator: \.isNewline) {
            let trimmed = line.trimmingCharacters(in: .whitespacesAndNewlines)
            if trimmed.isEmpty { continue }
            if let url = URL(string: trimmed), url.isFileURL {
              let resolved = ((url as NSURL).filePathURL ?? url).standardizedFileURL.path
              if !resolved.isEmpty && seen.insert(resolved).inserted {
                paths.append(resolved)
              }
            }
          }
        }
      }
      let opRaw = pb.string(forType: Self.fileOpPasteboardType)
      let operation = opRaw == "cut" ? "cut" : "copy"
      result([
        "paths": paths,
        "operation": operation,
        "changeCount": pb.changeCount,
      ])

    case "clearFileClipboardIfUnchanged":
      guard let expected = args?["changeCount"] as? Int else {
        result(false)
        return
      }
      let pb = NSPasteboard.general
      if pb.changeCount == expected {
        pb.clearContents()
        result(true)
      } else {
        result(false)
      }

    case "revealInFileManager":
      guard let path = args?["path"] as? String, !path.isEmpty else {
        result(false)
        return
      }
      NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath: path)])
      result(true)

    case "moveToTrash":
      guard let path = args?["path"] as? String, !path.isEmpty else {
        result(false)
        return
      }
      do {
        try FileManager.default.trashItem(at: URL(fileURLWithPath: path), resultingItemURL: nil)
        result(true)
      } catch {
        result(false)
      }

    default:
      result(FlutterMethodNotImplemented)
    }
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
    case .otherMouseDown:
      let pt = event.locationInWindow
      if isInTitlebarContentArea(pt), let target = contentView?.hitTest(pt) {
        target.otherMouseDown(with: event)
        return
      }
    case .otherMouseUp:
      let pt = event.locationInWindow
      if isInTitlebarContentArea(pt), let target = contentView?.hitTest(pt) {
        target.otherMouseUp(with: event)
        return
      }
    default:
      break
    }
    super.sendEvent(event)
  }
}
