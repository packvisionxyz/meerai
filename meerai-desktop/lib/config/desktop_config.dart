import 'dart:convert';
import 'dart:io';

import 'package:path/path.dart' as p;
import 'package:yaml/yaml.dart';

enum DesktopAppMode {
  agent('agent', 'Agent'),
  hub('hub', 'Hub'),
  studio('studio', 'Studio');

  const DesktopAppMode(this.wireName, this.label);
  final String wireName;
  final String label;

  static DesktopAppMode fromWire(String? raw) {
    switch (raw?.trim().toLowerCase()) {
      case 'hub':
        return DesktopAppMode.hub;
      case 'studio':
        return DesktopAppMode.studio;
      default:
        return DesktopAppMode.agent;
    }
  }
}

enum DesktopThemeMode {
  host('host', 'Host theme'),
  system('system', 'System'),
  light('light', 'Light'),
  dark('dark', 'Dark');

  const DesktopThemeMode(this.wireName, this.label);
  final String wireName;
  final String label;

  static DesktopThemeMode fromWire(String? raw) {
    switch (raw?.trim().toLowerCase()) {
      case 'host':
        return DesktopThemeMode.host;
      case 'light':
        return DesktopThemeMode.light;
      case 'dark':
        return DesktopThemeMode.dark;
      default:
        return DesktopThemeMode.system;
    }
  }
}

enum DesktopPluginId {
  cloudflared('cloudflared');

  const DesktopPluginId(this.wireName);
  final String wireName;

  static DesktopPluginId fromWire(String? raw) {
    switch (raw?.trim().toLowerCase()) {
      case 'cloudflared':
        return DesktopPluginId.cloudflared;
      default:
        throw FormatException('Unknown desktop plugin id: $raw');
    }
  }
}

enum CloudflaredRunMode {
  managedToken('managed_token', 'Managed tunnel (token)'),
  configFile('config_file', 'Named tunnel (config.yml)');

  const CloudflaredRunMode(this.wireName, this.label);
  final String wireName;
  final String label;

  static CloudflaredRunMode fromWire(String? raw) {
    switch (raw?.trim().toLowerCase()) {
      case 'config_file':
        return CloudflaredRunMode.configFile;
      case 'managed_token':
      case null:
      case '':
        return CloudflaredRunMode.managedToken;
      default:
        throw FormatException('Invalid cloudflared run_mode: $raw');
    }
  }
}

class CloudflaredPluginConfig {
  const CloudflaredPluginConfig({
    this.enabled = false,
    this.runMode = CloudflaredRunMode.managedToken,
    this.binaryPath,
    this.configFilePath,
    this.tunnelName,
    this.autoStartWithDaemon = false,
  });

  final bool enabled;
  final CloudflaredRunMode runMode;
  final String? binaryPath;
  final String? configFilePath;
  final String? tunnelName;
  final bool autoStartWithDaemon;

  CloudflaredPluginConfig copyWith({
    bool? enabled,
    CloudflaredRunMode? runMode,
    String? binaryPath,
    bool clearBinaryPath = false,
    String? configFilePath,
    bool clearConfigFilePath = false,
    String? tunnelName,
    bool clearTunnelName = false,
    bool? autoStartWithDaemon,
  }) {
    return CloudflaredPluginConfig(
      enabled: enabled ?? this.enabled,
      runMode: runMode ?? this.runMode,
      binaryPath: clearBinaryPath ? null : (binaryPath ?? this.binaryPath),
      configFilePath: clearConfigFilePath
          ? null
          : (configFilePath ?? this.configFilePath),
      tunnelName: clearTunnelName ? null : (tunnelName ?? this.tunnelName),
      autoStartWithDaemon: autoStartWithDaemon ?? this.autoStartWithDaemon,
    );
  }

  factory CloudflaredPluginConfig.fromYamlMap(YamlMap map) {
    return CloudflaredPluginConfig(
      enabled: map['enabled'] == true,
      runMode: CloudflaredRunMode.fromWire(map['run_mode']?.toString()),
      binaryPath: _trimOrNull(map['binary_path']?.toString()),
      configFilePath: _trimOrNull(map['config_file_path']?.toString()),
      tunnelName: _trimOrNull(map['tunnel_name']?.toString()),
      autoStartWithDaemon: map['auto_start_with_daemon'] == true,
    );
  }

  List<String> toYamlLines() {
    final lines = <String>[
      '    enabled: $enabled',
      '    run_mode: ${runMode.wireName}',
      if (_trimOrNull(binaryPath) != null)
        '    binary_path: ${jsonEncode(_trimOrNull(binaryPath))}',
      if (_trimOrNull(configFilePath) != null)
        '    config_file_path: ${jsonEncode(_trimOrNull(configFilePath))}',
      if (_trimOrNull(tunnelName) != null)
        '    tunnel_name: ${jsonEncode(_trimOrNull(tunnelName))}',
      '    auto_start_with_daemon: $autoStartWithDaemon',
    ];
    return lines;
  }

  @override
  bool operator ==(Object other) {
    if (identical(this, other)) return true;
    return other is CloudflaredPluginConfig &&
        other.enabled == enabled &&
        other.runMode == runMode &&
        other.binaryPath == binaryPath &&
        other.configFilePath == configFilePath &&
        other.tunnelName == tunnelName &&
        other.autoStartWithDaemon == autoStartWithDaemon;
  }

  @override
  int get hashCode => Object.hash(
    enabled,
    runMode,
    binaryPath,
    configFilePath,
    tunnelName,
    autoStartWithDaemon,
  );
}

class DesktopConfig {
  const DesktopConfig({
    this.themeMode = DesktopThemeMode.system,
    this.activeMode = DesktopAppMode.agent,
    this.windowWidth,
    this.windowHeight,
    this.windowX,
    this.windowY,
    this.remoteServerUrl,
    this.cloudflared = const CloudflaredPluginConfig(),
    this.sessionOrder = const <String, List<String>>{},
    this.hiddenWorkspaces = const <String>[],
    this.paneWidths = const <String, double>{},
  });

  final DesktopThemeMode themeMode;
  final DesktopAppMode activeMode;
  final double? windowWidth;
  final double? windowHeight;
  final double? windowX;
  final double? windowY;
  final String? remoteServerUrl;
  final CloudflaredPluginConfig cloudflared;
  final Map<String, List<String>> sessionOrder;
  final List<String> hiddenWorkspaces;
  final Map<String, double> paneWidths;

  bool isPluginEnabled(DesktopPluginId id) {
    switch (id) {
      case DesktopPluginId.cloudflared:
        return cloudflared.enabled;
    }
  }

  DesktopConfig setPluginEnabled(DesktopPluginId id, bool enabled) {
    switch (id) {
      case DesktopPluginId.cloudflared:
        return copyWith(cloudflared: cloudflared.copyWith(enabled: enabled));
    }
  }

  DesktopConfig copyWith({
    DesktopThemeMode? themeMode,
    DesktopAppMode? activeMode,
    double? windowWidth,
    double? windowHeight,
    double? windowX,
    double? windowY,
    bool clearWindowBounds = false,
    String? remoteServerUrl,
    bool clearRemoteServerUrl = false,
    CloudflaredPluginConfig? cloudflared,
    Map<String, List<String>>? sessionOrder,
    List<String>? hiddenWorkspaces,
    Map<String, double>? paneWidths,
  }) {
    return DesktopConfig(
      themeMode: themeMode ?? this.themeMode,
      activeMode: activeMode ?? this.activeMode,
      windowWidth: clearWindowBounds ? null : (windowWidth ?? this.windowWidth),
      windowHeight: clearWindowBounds
          ? null
          : (windowHeight ?? this.windowHeight),
      windowX: clearWindowBounds ? null : (windowX ?? this.windowX),
      windowY: clearWindowBounds ? null : (windowY ?? this.windowY),
      remoteServerUrl: clearRemoteServerUrl
          ? null
          : (remoteServerUrl ?? this.remoteServerUrl),
      cloudflared: cloudflared ?? this.cloudflared,
      sessionOrder: sessionOrder ?? this.sessionOrder,
      hiddenWorkspaces: hiddenWorkspaces ?? this.hiddenWorkspaces,
      paneWidths: paneWidths ?? this.paneWidths,
    );
  }

  factory DesktopConfig.fromYaml(String raw) {
    if (raw.trim().isEmpty) return const DesktopConfig();
    final doc = loadYaml(raw);
    if (doc == null) return const DesktopConfig();
    if (doc is! YamlMap) {
      throw const FormatException('desktop.yml root must be a YAML mapping');
    }
    final themeMode = DesktopThemeMode.fromWire(doc['theme']?.toString());
    final activeMode = DesktopAppMode.fromWire(doc['active_mode']?.toString());
    final windowNode = doc['window'];
    double? windowWidth;
    double? windowHeight;
    double? windowX;
    double? windowY;
    if (windowNode is YamlMap) {
      windowWidth = _asDouble(windowNode['width']);
      windowHeight = _asDouble(windowNode['height']);
      windowX = _asDouble(windowNode['x']);
      windowY = _asDouble(windowNode['y']);
    }
    final remoteServerUrl = _trimOrNull(doc['remote_server_url']?.toString());
    final pluginsNode = doc['plugins'];
    var cloudflared = const CloudflaredPluginConfig();
    if (pluginsNode is YamlMap) {
      final cfNode = pluginsNode['cloudflared'];
      if (cfNode is YamlMap) {
        cloudflared = CloudflaredPluginConfig.fromYamlMap(cfNode);
      }
    }
    final orderNode = doc['session_order'];
    final sessionOrder = _parseSessionOrder(orderNode);
    final hiddenWorkspaces = _parseStringList(doc['hidden_workspaces']);
    final paneWidths = _parsePaneWidths(doc['pane_widths']);
    return DesktopConfig(
      themeMode: themeMode,
      activeMode: activeMode,
      windowWidth: windowWidth,
      windowHeight: windowHeight,
      windowX: windowX,
      windowY: windowY,
      remoteServerUrl: remoteServerUrl,
      cloudflared: cloudflared,
      sessionOrder: sessionOrder,
      hiddenWorkspaces: hiddenWorkspaces,
      paneWidths: paneWidths,
    );
  }

  String toYaml() {
    final buf = StringBuffer();
    buf.writeln('theme: ${themeMode.wireName}');
    buf.writeln('active_mode: ${activeMode.wireName}');
    if (windowWidth != null ||
        windowHeight != null ||
        windowX != null ||
        windowY != null) {
      buf.writeln('window:');
      if (windowWidth != null) buf.writeln('  width: $windowWidth');
      if (windowHeight != null) buf.writeln('  height: $windowHeight');
      if (windowX != null) buf.writeln('  x: $windowX');
      if (windowY != null) buf.writeln('  y: $windowY');
    }
    final remote = _trimOrNull(remoteServerUrl);
    if (remote != null) {
      buf.writeln('remote_server_url: ${jsonEncode(remote)}');
    }
    buf.writeln('plugins:');
    buf.writeln('  cloudflared:');
    for (final line in cloudflared.toYamlLines()) {
      buf.writeln(line);
    }
    final nonEmptyOrderKeys =
        sessionOrder.keys.where((key) => sessionOrder[key]!.isNotEmpty).toList()
          ..sort();
    if (nonEmptyOrderKeys.isNotEmpty) {
      buf.writeln('session_order:');
      for (final key in nonEmptyOrderKeys) {
        buf.writeln('  ${jsonEncode(key)}:');
        for (final id in sessionOrder[key]!) {
          buf.writeln('    - ${jsonEncode(id)}');
        }
      }
    }
    if (hiddenWorkspaces.isNotEmpty) {
      buf.writeln('hidden_workspaces:');
      for (final path in hiddenWorkspaces) {
        buf.writeln('  - ${jsonEncode(path)}');
      }
    }
    final paneKeys = paneWidths.keys.toList()..sort();
    final validPaneKeys = paneKeys
        .where((k) => paneWidths[k]!.isFinite && paneWidths[k]! > 0)
        .toList();
    if (validPaneKeys.isNotEmpty) {
      buf.writeln('pane_widths:');
      for (final key in validPaneKeys) {
        final v = paneWidths[key]!;
        final rounded = (v * 10).roundToDouble() / 10.0;
        final formatted = rounded == rounded.roundToDouble()
            ? rounded.round().toString()
            : rounded.toStringAsFixed(1);
        buf.writeln('  ${jsonEncode(key)}: $formatted');
      }
    }
    return buf.toString();
  }

  @override
  bool operator ==(Object other) {
    if (identical(this, other)) return true;
    return other is DesktopConfig &&
        other.themeMode == themeMode &&
        other.activeMode == activeMode &&
        other.windowWidth == windowWidth &&
        other.windowHeight == windowHeight &&
        other.windowX == windowX &&
        other.windowY == windowY &&
        other.remoteServerUrl == remoteServerUrl &&
        other.cloudflared == cloudflared &&
        _sessionOrderEquals(other.sessionOrder, sessionOrder) &&
        _stringListEquals(other.hiddenWorkspaces, hiddenWorkspaces) &&
        _paneWidthsEquals(other.paneWidths, paneWidths);
  }

  @override
  int get hashCode => Object.hash(
    themeMode,
    activeMode,
    windowWidth,
    windowHeight,
    windowX,
    windowY,
    remoteServerUrl,
    cloudflared,
    _sessionOrderHash(sessionOrder),
    Object.hashAll(hiddenWorkspaces),
    _paneWidthsHash(paneWidths),
  );
}

class DesktopConfigRepository {
  DesktopConfigRepository(this.path);

  final String path;
  String? _lastLoadError;

  static int _tempCounter = 0;
  static final Map<String, Future<void>> _saveQueues = <String, Future<void>>{};

  String? get lastLoadError => _lastLoadError;

  Future<DesktopConfig?> load() async {
    _lastLoadError = null;
    final file = File(path);
    if (!await file.exists()) return null;
    try {
      final raw = await file.readAsString();
      return DesktopConfig.fromYaml(raw);
    } catch (err) {
      _lastLoadError = 'Failed to parse desktop.yml: $err';
      return const DesktopConfig();
    }
  }

  Future<void> save(DesktopConfig config) {
    return _enqueue(() => _writeAtomic(config));
  }

  Future<DesktopConfig> update(
    DesktopConfig Function(DesktopConfig current) mutate,
  ) {
    return _enqueue(() async {
      final file = File(path);
      DesktopConfig current = const DesktopConfig();
      if (await file.exists()) {
        final raw = await file.readAsString();
        current = DesktopConfig.fromYaml(raw);
      }
      final next = mutate(current);
      await _writeAtomic(next);
      return next;
    });
  }

  Future<T> _enqueue<T>(Future<T> Function() action) {
    final key = p.normalize(p.absolute(path));
    final previous = _saveQueues[key] ?? Future<void>.value();
    final next = previous.catchError((Object _) {}).then((_) => action());
    final done = next.then((_) {}, onError: (Object _) {});
    _saveQueues[key] = done;
    done.whenComplete(() {
      if (identical(_saveQueues[key], done)) {
        _saveQueues.remove(key);
      }
    });
    return next;
  }

  Future<void> _writeAtomic(DesktopConfig config) async {
    final dir = Directory(p.dirname(path));
    await dir.create(recursive: true);

    final tempPath =
        '$path.$pid.${DateTime.now().microsecondsSinceEpoch}.${_tempCounter++}.tmp';
    final tempFile = File(tempPath);
    try {
      await tempFile.writeAsString(config.toYaml(), flush: true);
      await _ensurePrivateMode(tempFile);
      await tempFile.rename(path);
      await _ensurePrivateMode(File(path));
    } catch (_) {
      if (await tempFile.exists()) {
        try {
          await tempFile.delete();
        } catch (_) {}
      }
      rethrow;
    }
  }

  static Future<void> _ensurePrivateMode(File file) async {
    if (Platform.isWindows) return;
    final stat = await file.stat();
    if ((stat.mode & 0x1FF) != 0x180) {
      await Process.run('chmod', ['600', file.path]);
    }
  }
}

String? _trimOrNull(String? raw) {
  if (raw == null) return null;
  final trimmed = raw.trim();
  return trimmed.isEmpty ? null : trimmed;
}

double? _asDouble(Object? raw) {
  if (raw is num) return raw.toDouble();
  if (raw is String) return double.tryParse(raw.trim());
  return null;
}

Map<String, List<String>> _parseSessionOrder(Object? raw) {
  if (raw is! YamlMap) return const <String, List<String>>{};
  final result = <String, List<String>>{};
  for (final entry in raw.entries) {
    final key = entry.key?.toString().trim() ?? '';
    final value = entry.value;
    if (key.isEmpty || value is! YamlList) continue;
    final seen = <String>{};
    final ids = <String>[];
    for (final item in value) {
      final id = item?.toString().trim() ?? '';
      if (id.isEmpty || !seen.add(id)) continue;
      ids.add(id);
    }
    if (ids.isNotEmpty) {
      result[key] = List<String>.unmodifiable(ids);
    }
  }
  return Map<String, List<String>>.unmodifiable(result);
}

bool _sessionOrderEquals(
  Map<String, List<String>> a,
  Map<String, List<String>> b,
) {
  if (a.length != b.length) return false;
  for (final entry in a.entries) {
    final other = b[entry.key];
    if (other == null || other.length != entry.value.length) return false;
    for (var i = 0; i < other.length; i++) {
      if (other[i] != entry.value[i]) return false;
    }
  }
  return true;
}

int _sessionOrderHash(Map<String, List<String>> order) {
  final keys = order.keys.toList()..sort();
  return Object.hashAll([
    for (final key in keys) Object.hash(key, Object.hashAll(order[key]!)),
  ]);
}

List<String> _parseStringList(Object? raw) {
  if (raw is! YamlList) return const <String>[];
  final seen = <String>{};
  final result = <String>[];
  for (final item in raw) {
    final value = item?.toString().trim() ?? '';
    if (value.isEmpty || !seen.add(value)) continue;
    result.add(value);
  }
  return List<String>.unmodifiable(result);
}

bool _stringListEquals(List<String> a, List<String> b) {
  if (a.length != b.length) return false;
  for (var i = 0; i < a.length; i++) {
    if (a[i] != b[i]) return false;
  }
  return true;
}

Map<String, double> _parsePaneWidths(Object? raw) {
  if (raw is! YamlMap) return const <String, double>{};
  final result = <String, double>{};
  for (final entry in raw.entries) {
    final key = entry.key?.toString().trim() ?? '';
    final value = _asDouble(entry.value);
    if (key.isEmpty || value == null || !value.isFinite || value <= 0) {
      continue;
    }
    result[key] = value;
  }
  return Map<String, double>.unmodifiable(result);
}

bool _paneWidthsEquals(Map<String, double> a, Map<String, double> b) {
  if (a.length != b.length) return false;
  for (final entry in a.entries) {
    if (b[entry.key] != entry.value) return false;
  }
  return true;
}

int _paneWidthsHash(Map<String, double> widths) {
  final keys = widths.keys.toList()..sort();
  return Object.hashAll([
    for (final key in keys) Object.hash(key, widths[key]),
  ]);
}
