import 'dart:convert';
import 'dart:io';

import 'package:path/path.dart' as p;
import 'package:yaml/yaml.dart';

const int defaultServerPort = 28860;
const String defaultBasicUsername = 'meerai';

enum ExposureMode {
  localOnly('local_only', 'Local only'),
  localTunnel('local_tunnel', 'Behind tunnel / reverse proxy'),
  remoteServer('remote_server', 'Remote server');

  const ExposureMode(this.wireName, this.label);
  final String wireName;
  final String label;

  static ExposureMode fromWire(String? raw) {
    switch (raw?.trim().toLowerCase()) {
      case 'local_tunnel':
      case 'tunnel':
        return ExposureMode.localTunnel;
      case 'remote_server':
      case 'remote':
        return ExposureMode.remoteServer;
      case 'local_only':
      case 'local':
      case null:
      case '':
        return ExposureMode.localOnly;
      default:
        throw FormatException('Invalid exposure mode: $raw');
    }
  }
}

enum ServerAuthMode {
  basic('basic', 'Password / Basic auth'),
  sessionCookie('session_cookie', 'Browser session cookie'),
  cloudflareAccess('cloudflare_access', 'Cloudflare Access JWT'),
  cloudflareAccessOrSecret(
    'cloudflare_access_or_secret',
    'Cloudflare Access JWT or password',
  );

  const ServerAuthMode(this.wireName, this.label);
  final String wireName;
  final String label;

  bool get requiresCloudflareAccess =>
      this == ServerAuthMode.cloudflareAccess ||
      this == ServerAuthMode.cloudflareAccessOrSecret;

  bool get allowsSecret =>
      this == ServerAuthMode.basic ||
      this == ServerAuthMode.sessionCookie ||
      this == ServerAuthMode.cloudflareAccessOrSecret;

  static ServerAuthMode fromWire(String? raw) {
    switch (raw?.trim().toLowerCase()) {
      case 'session_cookie':
        return ServerAuthMode.sessionCookie;
      case 'cloudflare_access':
        return ServerAuthMode.cloudflareAccess;
      case 'cloudflare_access_or_secret':
        return ServerAuthMode.cloudflareAccessOrSecret;
      case 'basic':
      case null:
      case '':
        return ServerAuthMode.basic;
      default:
        throw FormatException('Invalid auth.mode: $raw');
    }
  }
}

enum QuitBehavior {
  stopServer('stop_server', 'Stop server on quit'),
  detachServer('detach_server', 'Keep server running in background');

  const QuitBehavior(this.wireName, this.label);
  final String wireName;
  final String label;

  static QuitBehavior fromWire(String? raw) {
    switch (raw?.trim().toLowerCase()) {
      case 'detach_server':
        return QuitBehavior.detachServer;
      case 'stop_server':
      case null:
      case '':
        return QuitBehavior.stopServer;
      default:
        throw FormatException('Invalid quit_behavior: $raw');
    }
  }
}

class CloudflareAccessConfig {
  const CloudflareAccessConfig({
    required this.teamDomain,
    required this.audience,
    this.allowedEmails = const [],
  });

  final String teamDomain;
  final String audience;
  final List<String> allowedEmails;

  String? normalizedTeamDomain() {
    var value = teamDomain.trim();
    if (value.startsWith('https://')) {
      value = value.substring('https://'.length);
    } else if (value.startsWith('http://')) {
      value = value.substring('http://'.length);
    }
    while (value.endsWith('/')) {
      value = value.substring(0, value.length - 1);
    }
    if (value.isEmpty) return null;
    for (final rune in value.runes) {
      if (rune <= 32 ||
          rune == 0x2F ||
          rune == 0x40 ||
          rune == 0x3F ||
          rune == 0x23) {
        return null;
      }
    }
    return value.toLowerCase();
  }

  String? certsUrl() {
    final normalized = normalizedTeamDomain();
    if (normalized == null) return null;
    return 'https://$normalized/cdn-cgi/access/certs';
  }

  List<String> validate() {
    final errors = <String>[];
    if (normalizedTeamDomain() == null) {
      errors.add(
        'Cloudflare Access team domain must be a valid host such as myteam.cloudflareaccess.com.',
      );
    }
    if (audience.trim().isEmpty) {
      errors.add('Cloudflare Access audience tag must not be empty.');
    }
    for (final raw in allowedEmails) {
      final email = raw.trim().toLowerCase();
      final parts = email.split('@');
      if (parts.length != 2 || parts[0].isEmpty || parts[1].isEmpty) {
        errors.add('Invalid Cloudflare Access allowed email: $raw');
      }
    }
    return errors;
  }

  CloudflareAccessConfig normalized() {
    return CloudflareAccessConfig(
      teamDomain: normalizedTeamDomain() ?? teamDomain.trim(),
      audience: audience.trim(),
      allowedEmails: allowedEmails
          .map((e) => e.trim().toLowerCase())
          .where((e) => e.isNotEmpty)
          .toList(growable: false),
    );
  }

  factory CloudflareAccessConfig.fromYamlMap(YamlMap map) {
    final emailsNode = map['allowed_emails'];
    final emails = <String>[];
    if (emailsNode is YamlList) {
      for (final item in emailsNode) {
        final str = item?.toString().trim() ?? '';
        if (str.isNotEmpty) emails.add(str);
      }
    }
    return CloudflareAccessConfig(
      teamDomain: map['team_domain']?.toString() ?? '',
      audience: map['audience']?.toString() ?? '',
      allowedEmails: emails,
    );
  }

  @override
  bool operator ==(Object other) {
    if (identical(this, other)) return true;
    return other is CloudflareAccessConfig &&
        other.teamDomain == teamDomain &&
        other.audience == audience &&
        _listEquals(other.allowedEmails, allowedEmails);
  }

  @override
  int get hashCode =>
      Object.hash(teamDomain, audience, Object.hashAll(allowedEmails));
}

class ServerAuthConfig {
  const ServerAuthConfig({
    this.mode = ServerAuthMode.basic,
    this.username,
    this.cloudflareAccess,
  });

  final ServerAuthMode mode;
  final String? username;
  final CloudflareAccessConfig? cloudflareAccess;

  ServerAuthConfig copyWith({
    ServerAuthMode? mode,
    String? username,
    bool clearUsername = false,
    CloudflareAccessConfig? cloudflareAccess,
    bool clearCloudflareAccess = false,
  }) {
    return ServerAuthConfig(
      mode: mode ?? this.mode,
      username: clearUsername ? null : (username ?? this.username),
      cloudflareAccess: clearCloudflareAccess
          ? null
          : (cloudflareAccess ?? this.cloudflareAccess),
    );
  }

  factory ServerAuthConfig.fromYamlMap(YamlMap map) {
    final cfNode = map['cloudflare_access'];
    final usernameRaw = map['username']?.toString().trim();
    return ServerAuthConfig(
      mode: ServerAuthMode.fromWire(map['mode']?.toString()),
      username: usernameRaw == null || usernameRaw.isEmpty ? null : usernameRaw,
      cloudflareAccess: cfNode is YamlMap
          ? CloudflareAccessConfig.fromYamlMap(cfNode)
          : null,
    );
  }

  @override
  bool operator ==(Object other) {
    if (identical(this, other)) return true;
    return other is ServerAuthConfig &&
        other.mode == mode &&
        other.username == username &&
        other.cloudflareAccess == cloudflareAccess;
  }

  @override
  int get hashCode => Object.hash(mode, username, cloudflareAccess);
}

class ServerConfig {
  const ServerConfig({
    this.port = defaultServerPort,
    this.exposure = ExposureMode.localOnly,
    this.bindAddr,
    this.publicOrigins = const [],
    this.corsAllowedOrigins = const [],
    this.auth = const ServerAuthConfig(),
    this.defaultWorkspace,
    this.autostartServer = false,
    this.launchAtLogin = false,
    this.quitBehavior = QuitBehavior.stopServer,
  });

  final int port;
  final ExposureMode exposure;
  final String? bindAddr;
  final List<String> publicOrigins;
  final List<String> corsAllowedOrigins;
  final ServerAuthConfig auth;
  final String? defaultWorkspace;
  final bool autostartServer;
  final bool launchAtLogin;
  final QuitBehavior quitBehavior;

  String get effectiveBindHost {
    final raw = bindAddr?.trim();
    return (raw == null || raw.isEmpty) ? '127.0.0.1' : raw;
  }

  String get effectiveUsername {
    final raw = auth.username?.trim();
    return (raw == null || raw.isEmpty) ? defaultBasicUsername : raw;
  }

  ServerConfig copyWith({
    int? port,
    ExposureMode? exposure,
    String? bindAddr,
    bool clearBindAddr = false,
    List<String>? publicOrigins,
    List<String>? corsAllowedOrigins,
    ServerAuthConfig? auth,
    String? defaultWorkspace,
    bool clearDefaultWorkspace = false,
    bool? autostartServer,
    bool? launchAtLogin,
    QuitBehavior? quitBehavior,
  }) {
    return ServerConfig(
      port: port ?? this.port,
      exposure: exposure ?? this.exposure,
      bindAddr: clearBindAddr ? null : (bindAddr ?? this.bindAddr),
      publicOrigins: publicOrigins ?? this.publicOrigins,
      corsAllowedOrigins: corsAllowedOrigins ?? this.corsAllowedOrigins,
      auth: auth ?? this.auth,
      defaultWorkspace: clearDefaultWorkspace
          ? null
          : (defaultWorkspace ?? this.defaultWorkspace),
      autostartServer: autostartServer ?? this.autostartServer,
      launchAtLogin: launchAtLogin ?? this.launchAtLogin,
      quitBehavior: quitBehavior ?? this.quitBehavior,
    );
  }

  static String? normalizePublicOrigin(String raw) {
    final trimmed = raw.trim();
    if (trimmed.isEmpty) return null;
    final uri = Uri.tryParse(trimmed);
    if (uri == null || !uri.hasScheme) return null;
    final scheme = uri.scheme.toLowerCase();
    if (scheme != 'https' && scheme != 'http') return null;
    if (uri.userInfo.isNotEmpty) return null;
    if (uri.host.isEmpty) return null;
    if ((uri.path.isNotEmpty && uri.path != '/') ||
        uri.hasQuery ||
        uri.hasFragment) {
      return null;
    }
    final host = uri.host.toLowerCase();
    final portSuffix = uri.hasPort ? ':${uri.port}' : '';
    return '$scheme://$host$portSuffix';
  }

  List<String> validate() {
    final errors = <String>[];
    if (port < 1 || port > 65535) {
      errors.add('Listen port must be between 1 and 65535.');
    }

    InternetAddress? parsedBind;
    final trimmedBind = bindAddr?.trim();
    if (trimmedBind != null && trimmedBind.isNotEmpty) {
      parsedBind = InternetAddress.tryParse(trimmedBind);
      if (parsedBind == null) {
        errors.add('Bind address must be a valid IPv4 or IPv6 address.');
      }
    }

    final normalizedOrigins = <String>[];
    for (final origin in publicOrigins) {
      final norm = normalizePublicOrigin(origin);
      if (norm == null) {
        errors.add(
          'Invalid public origin "$origin". Expected scheme://host[:port] with no path.',
        );
      } else {
        normalizedOrigins.add(norm);
      }
    }

    final normalizedCorsOrigins = <String>[];
    for (final origin in corsAllowedOrigins) {
      if (origin.contains('*')) {
        errors.add(
          'CORS allowed origin "$origin" must not contain a wildcard.',
        );
        continue;
      }
      final norm = normalizePublicOrigin(origin);
      if (norm == null || !norm.startsWith('https://')) {
        errors.add(
          'Invalid CORS allowed origin "$origin". Expected an exact https:// origin with no path.',
        );
      } else {
        normalizedCorsOrigins.add(norm);
      }
    }

    switch (exposure) {
      case ExposureMode.localOnly:
        if (parsedBind != null && !parsedBind.isLoopback) {
          errors.add(
            'Local only exposure requires a loopback bind address (such as 127.0.0.1).',
          );
        }
        if (normalizedOrigins.isNotEmpty) {
          errors.add(
            'Public origins require "Behind tunnel / reverse proxy" or "Remote server" exposure.',
          );
        }
        if (normalizedCorsOrigins.isNotEmpty) {
          errors.add(
            'CORS allowed origins require "Behind tunnel / reverse proxy" or "Remote server" exposure.',
          );
        }
      case ExposureMode.localTunnel:
        if (parsedBind != null && !parsedBind.isLoopback) {
          errors.add(
            'Tunnel exposure must bind to a loopback address (127.0.0.1).',
          );
        }
        if (normalizedOrigins.isEmpty) {
          errors.add(
            'Tunnel exposure requires at least one https:// public origin.',
          );
        }
        for (final origin in normalizedOrigins) {
          if (!origin.startsWith('https://')) {
            errors.add('Tunnel public origin "$origin" must use https://.');
          }
        }
      case ExposureMode.remoteServer:
        if (normalizedOrigins.isEmpty) {
          errors.add(
            'Remote server exposure requires at least one https:// public origin.',
          );
        }
        for (final origin in normalizedOrigins) {
          if (!origin.startsWith('https://')) {
            errors.add(
              'Remote server public origin "$origin" must use https://.',
            );
          }
        }
    }

    if (auth.cloudflareAccess != null) {
      errors.addAll(auth.cloudflareAccess!.validate());
    }
    if (auth.mode.requiresCloudflareAccess && auth.cloudflareAccess == null) {
      errors.add(
        'Auth mode "${auth.mode.label}" requires Cloudflare Access settings.',
      );
    }

    return errors;
  }

  factory ServerConfig.fromYaml(String raw) {
    if (raw.trim().isEmpty) return const ServerConfig();
    final doc = loadYaml(raw);
    if (doc == null) return const ServerConfig();
    if (doc is! YamlMap) {
      throw const FormatException('server.yml root must be a YAML mapping');
    }

    final portRaw = doc['port'];
    final port = portRaw is int
        ? portRaw
        : int.tryParse(portRaw?.toString() ?? '') ?? defaultServerPort;

    final origins = <String>[];
    final originsNode = doc['public_origins'];
    if (originsNode is YamlList) {
      for (final item in originsNode) {
        final str = item?.toString().trim() ?? '';
        if (str.isNotEmpty) {
          final norm = normalizePublicOrigin(str);
          if (norm == null) {
            throw FormatException('Invalid public origin in server.yml: $str');
          }
          origins.add(norm);
        }
      }
    }

    final corsOrigins = <String>[];
    final corsOriginsNode = doc['cors_allowed_origins'];
    if (corsOriginsNode is YamlList) {
      for (final item in corsOriginsNode) {
        final str = item?.toString().trim() ?? '';
        if (str.isNotEmpty) {
          if (str.contains('*')) {
            throw FormatException(
              'Invalid CORS allowed origin in server.yml: $str',
            );
          }
          final norm = normalizePublicOrigin(str);
          if (norm == null || !norm.startsWith('https://')) {
            throw FormatException(
              'Invalid CORS allowed origin in server.yml: $str',
            );
          }
          corsOrigins.add(norm);
        }
      }
    }

    final bindRaw = doc['bind_addr']?.toString().trim();
    final workspaceRaw = doc['default_workspace']?.toString().trim();
    final authNode = doc['auth'];

    return ServerConfig(
      port: port,
      exposure: ExposureMode.fromWire(doc['exposure']?.toString()),
      bindAddr: bindRaw == null || bindRaw.isEmpty ? null : bindRaw,
      publicOrigins: origins,
      corsAllowedOrigins: corsOrigins,
      auth: authNode is YamlMap
          ? ServerAuthConfig.fromYamlMap(authNode)
          : const ServerAuthConfig(),
      defaultWorkspace: workspaceRaw == null || workspaceRaw.isEmpty
          ? null
          : workspaceRaw,
      autostartServer: doc['autostart_server'] == true,
      launchAtLogin: doc['launch_at_login'] == true,
      quitBehavior: QuitBehavior.fromWire(doc['quit_behavior']?.toString()),
    );
  }

  String toYaml() {
    final buf = StringBuffer();
    buf.writeln('port: $port');
    buf.writeln('exposure: ${exposure.wireName}');
    if (bindAddr != null && bindAddr!.trim().isNotEmpty) {
      buf.writeln('bind_addr: ${_yamlScalar(bindAddr!.trim())}');
    }
    if (publicOrigins.isNotEmpty) {
      buf.writeln('public_origins:');
      for (final origin in publicOrigins) {
        final norm = normalizePublicOrigin(origin) ?? origin.trim();
        buf.writeln('  - ${_yamlScalar(norm)}');
      }
    }
    if (corsAllowedOrigins.isNotEmpty) {
      buf.writeln('cors_allowed_origins:');
      for (final origin in corsAllowedOrigins) {
        final norm = normalizePublicOrigin(origin) ?? origin.trim();
        buf.writeln('  - ${_yamlScalar(norm)}');
      }
    }
    buf.writeln('auth:');
    buf.writeln('  mode: ${auth.mode.wireName}');
    if (auth.username != null && auth.username!.trim().isNotEmpty) {
      buf.writeln('  username: ${_yamlScalar(auth.username!.trim())}');
    }
    if (auth.cloudflareAccess != null) {
      final cf = auth.cloudflareAccess!.normalized();
      buf.writeln('  cloudflare_access:');
      buf.writeln('    team_domain: ${_yamlScalar(cf.teamDomain)}');
      buf.writeln('    audience: ${_yamlScalar(cf.audience)}');
      if (cf.allowedEmails.isNotEmpty) {
        buf.writeln('    allowed_emails:');
        for (final email in cf.allowedEmails) {
          buf.writeln('      - ${_yamlScalar(email)}');
        }
      }
    }
    if (defaultWorkspace != null && defaultWorkspace!.trim().isNotEmpty) {
      buf.writeln(
        'default_workspace: ${_yamlScalar(defaultWorkspace!.trim())}',
      );
    }
    buf.writeln('autostart_server: $autostartServer');
    buf.writeln('launch_at_login: $launchAtLogin');
    buf.writeln('quit_behavior: ${quitBehavior.wireName}');
    return buf.toString();
  }

  static String _yamlScalar(String value) {
    return jsonEncode(value);
  }

  @override
  bool operator ==(Object other) {
    if (identical(this, other)) return true;
    return other is ServerConfig &&
        other.port == port &&
        other.exposure == exposure &&
        other.bindAddr == bindAddr &&
        _listEquals(other.publicOrigins, publicOrigins) &&
        _listEquals(other.corsAllowedOrigins, corsAllowedOrigins) &&
        other.auth == auth &&
        other.defaultWorkspace == defaultWorkspace &&
        other.autostartServer == autostartServer &&
        other.launchAtLogin == launchAtLogin &&
        other.quitBehavior == quitBehavior;
  }

  @override
  int get hashCode => Object.hash(
    port,
    exposure,
    bindAddr,
    Object.hashAll(publicOrigins),
    Object.hashAll(corsAllowedOrigins),
    auth,
    defaultWorkspace,
    autostartServer,
    launchAtLogin,
    quitBehavior,
  );
}

class ServerConfigRepository {
  ServerConfigRepository(this.path);

  final String path;
  String? _lastLoadError;

  static int _tempCounter = 0;
  static final Map<String, Future<void>> _saveQueues = <String, Future<void>>{};

  String? get lastLoadError => _lastLoadError;

  Future<ServerConfig?> load() async {
    _lastLoadError = null;
    final file = File(path);
    if (!await file.exists()) return null;
    try {
      final raw = await file.readAsString();
      return ServerConfig.fromYaml(raw);
    } catch (err) {
      _lastLoadError = 'Failed to parse server.yml: $err';
      rethrow;
    }
  }

  Future<void> save(ServerConfig config) {
    final errors = config.validate();
    if (errors.isNotEmpty) {
      return Future<void>.error(FormatException(errors.first));
    }
    return _enqueue(() => _writeAtomic(config));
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

  Future<void> _writeAtomic(ServerConfig config) async {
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

bool _listEquals(List<String> a, List<String> b) {
  if (a.length != b.length) return false;
  for (var i = 0; i < a.length; i++) {
    if (a[i] != b[i]) return false;
  }
  return true;
}
