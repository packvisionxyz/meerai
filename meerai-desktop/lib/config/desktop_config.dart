import 'dart:convert';
import 'dart:io';

import 'package:path/path.dart' as p;
import 'package:yaml/yaml.dart';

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
      configFilePath:
          clearConfigFilePath ? null : (configFilePath ?? this.configFilePath),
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
    this.cloudflared = const CloudflaredPluginConfig(),
  });

  final CloudflaredPluginConfig cloudflared;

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
    CloudflaredPluginConfig? cloudflared,
  }) {
    return DesktopConfig(
      cloudflared: cloudflared ?? this.cloudflared,
    );
  }

  factory DesktopConfig.fromYaml(String raw) {
    if (raw.trim().isEmpty) return const DesktopConfig();
    final doc = loadYaml(raw);
    if (doc == null) return const DesktopConfig();
    if (doc is! YamlMap) {
      throw const FormatException('desktop.yml root must be a YAML mapping');
    }
    final pluginsNode = doc['plugins'];
    var cloudflared = const CloudflaredPluginConfig();
    if (pluginsNode is YamlMap) {
      final cfNode = pluginsNode['cloudflared'];
      if (cfNode is YamlMap) {
        cloudflared = CloudflaredPluginConfig.fromYamlMap(cfNode);
      }
    }
    return DesktopConfig(cloudflared: cloudflared);
  }

  String toYaml() {
    final buf = StringBuffer();
    buf.writeln('plugins:');
    buf.writeln('  cloudflared:');
    for (final line in cloudflared.toYamlLines()) {
      buf.writeln(line);
    }
    return buf.toString();
  }

  @override
  bool operator ==(Object other) {
    if (identical(this, other)) return true;
    return other is DesktopConfig && other.cloudflared == cloudflared;
  }

  @override
  int get hashCode => cloudflared.hashCode;
}

class DesktopConfigRepository {
  const DesktopConfigRepository(this.path);

  final String path;

  Future<DesktopConfig?> load() async {
    final file = File(path);
    if (!await file.exists()) return null;
    final raw = await file.readAsString();
    return DesktopConfig.fromYaml(raw);
  }

  Future<void> save(DesktopConfig config) async {
    final dir = Directory(p.dirname(path));
    await dir.create(recursive: true);

    final tempPath = '$path.tmp';
    final tempFile = File(tempPath);
    await tempFile.writeAsString(config.toYaml(), flush: true);
    if (!Platform.isWindows) {
      await Process.run('chmod', ['600', tempPath]);
    }
    await tempFile.rename(path);
    if (!Platform.isWindows) {
      await Process.run('chmod', ['600', path]);
    }
  }
}

String? _trimOrNull(String? raw) {
  if (raw == null) return null;
  final trimmed = raw.trim();
  return trimmed.isEmpty ? null : trimmed;
}
