import 'dart:async';
import 'dart:convert';
import 'dart:io';

class OperatorCredentials {
  const OperatorCredentials({
    required this.username,
    required this.secret,
  });

  final String username;
  final String secret;

  String get basicAuthHeader {
    final encoded = base64Encode(utf8.encode('$username:$secret'));
    return 'Basic $encoded';
  }
}

class HealthInfo {
  const HealthInfo({
    required this.status,
    required this.exposure,
    required this.port,
    required this.hubEnabled,
  });

  final String status;
  final String exposure;
  final int port;
  final bool hubEnabled;

  bool get isHealthy => status == 'ok';

  factory HealthInfo.fromJson(Map<String, dynamic> json) {
    return HealthInfo(
      status: json['status']?.toString() ?? '',
      exposure: json['exposure']?.toString() ?? 'local_only',
      port: (json['port'] as num?)?.toInt() ?? 0,
      hubEnabled: json['hubEnabled'] == true,
    );
  }
}

class DaemonStatusInfo {
  const DaemonStatusInfo({
    required this.pid,
    required this.version,
    required this.exposure,
    required this.bindAddr,
    required this.port,
    required this.publicOrigins,
    required this.authMode,
    required this.cloudflareAccessEnabled,
    required this.hubEnabled,
    required this.startedAtMs,
    this.workspaceRoot,
    this.configDir,
    this.agentDataDir,
    this.hubDataDir,
    this.agentVaultMode,
    this.hubVaultMode,
  });

  final int pid;
  final String version;
  final String exposure;
  final String bindAddr;
  final int port;
  final List<String> publicOrigins;
  final String authMode;
  final bool cloudflareAccessEnabled;
  final bool hubEnabled;
  final String? workspaceRoot;
  final int startedAtMs;
  final String? configDir;
  final String? agentDataDir;
  final String? hubDataDir;
  final String? agentVaultMode;
  final String? hubVaultMode;

  factory DaemonStatusInfo.fromJson(Map<String, dynamic> json) {
    return DaemonStatusInfo(
      pid: (json['pid'] as num).toInt(),
      version: json['version']?.toString() ?? '',
      exposure: json['exposure']?.toString() ?? '',
      bindAddr: json['bindAddr']?.toString() ?? '',
      port: (json['port'] as num).toInt(),
      publicOrigins: (json['publicOrigins'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
      authMode: json['authMode']?.toString() ?? '',
      cloudflareAccessEnabled: json['cloudflareAccessEnabled'] == true,
      hubEnabled: json['hubEnabled'] == true,
      workspaceRoot: json['workspaceRoot']?.toString(),
      startedAtMs: (json['startedAtMs'] as num?)?.toInt() ?? 0,
      configDir: json['configDir']?.toString(),
      agentDataDir: json['agentDataDir']?.toString(),
      hubDataDir: json['hubDataDir']?.toString(),
      agentVaultMode: json['agentVaultMode']?.toString(),
      hubVaultMode: json['hubVaultMode']?.toString(),
    );
  }
}

enum DaemonStatusFetchKind { ok, unauthorized, unreachable }

class DaemonStatusFetchResult {
  const DaemonStatusFetchResult._({required this.kind, this.status});

  const DaemonStatusFetchResult.ok(DaemonStatusInfo status)
      : this._(kind: DaemonStatusFetchKind.ok, status: status);

  const DaemonStatusFetchResult.unauthorized()
      : this._(kind: DaemonStatusFetchKind.unauthorized);

  const DaemonStatusFetchResult.unreachable()
      : this._(kind: DaemonStatusFetchKind.unreachable);

  final DaemonStatusFetchKind kind;
  final DaemonStatusInfo? status;
}

class JwksTestResult {
  const JwksTestResult({
    required this.ok,
    required this.message,
    this.keyCount = 0,
    this.elapsedMs = 0,
  });

  final bool ok;
  final String message;
  final int keyCount;
  final int elapsedMs;
}

abstract class DaemonApiClient {
  Future<HealthInfo?> fetchHealth(int port);

  Future<DaemonStatusFetchResult> fetchStatus(
    int port, {
    OperatorCredentials? credentials,
  });

  Future<int?> fetchHubPendingCount(
    int port, {
    OperatorCredentials? credentials,
  });

  Future<String?> issueBootstrapToken(
    int port, {
    required OperatorCredentials credentials,
  });

  Stream<String> subscribeHubEvents(
    int port, {
    OperatorCredentials? credentials,
  });

  Future<JwksTestResult> testCloudflareJwks(String teamDomain);

  void close();
}

class HttpDaemonApiClient implements DaemonApiClient {
  HttpDaemonApiClient({HttpClient? httpClient})
      : _client = httpClient ?? _buildClient();

  final HttpClient _client;

  static HttpClient _buildClient() {
    final client = HttpClient();
    client.connectionTimeout = const Duration(seconds: 3);
    return client;
  }

  @override
  Future<HealthInfo?> fetchHealth(int port) async {
    try {
      final req = await _client
          .getUrl(Uri.parse('http://127.0.0.1:$port/api/health'))
          .timeout(const Duration(seconds: 2));
      req.headers.set(HttpHeaders.hostHeader, '127.0.0.1:$port');
      final resp = await req.close().timeout(const Duration(seconds: 2));
      final body = await utf8.decodeStream(resp);
      if (resp.statusCode != 200) return null;
      final json = jsonDecode(body);
      if (json is! Map<String, dynamic>) return null;
      return HealthInfo.fromJson(json);
    } catch (_) {
      return null;
    }
  }

  @override
  Future<DaemonStatusFetchResult> fetchStatus(
    int port, {
    OperatorCredentials? credentials,
  }) async {
    try {
      final req = await _client
          .getUrl(Uri.parse('http://127.0.0.1:$port/api/daemon/status'))
          .timeout(const Duration(seconds: 3));
      req.headers.set(HttpHeaders.hostHeader, '127.0.0.1:$port');
      if (credentials != null) {
        req.headers.set(
          HttpHeaders.authorizationHeader,
          credentials.basicAuthHeader,
        );
      }
      final resp = await req.close().timeout(const Duration(seconds: 3));
      final body = await utf8.decodeStream(resp);
      if (resp.statusCode == 401 || resp.statusCode == 403) {
        return const DaemonStatusFetchResult.unauthorized();
      }
      if (resp.statusCode != 200) {
        return const DaemonStatusFetchResult.unreachable();
      }
      final json = jsonDecode(body);
      if (json is! Map<String, dynamic>) {
        return const DaemonStatusFetchResult.unreachable();
      }
      return DaemonStatusFetchResult.ok(DaemonStatusInfo.fromJson(json));
    } catch (_) {
      return const DaemonStatusFetchResult.unreachable();
    }
  }

  @override
  Future<int?> fetchHubPendingCount(
    int port, {
    OperatorCredentials? credentials,
  }) async {
    try {
      final results = await Future.wait([
        _getJsonList(port, '/api/hub/inbox', credentials),
        _getJsonList(port, '/api/hub/permission-requests', credentials),
        _getJsonList(port, '/api/hub/env-requests', credentials),
      ]);
      final inbox = results[0];
      final permReqs = results[1];
      final envReqs = results[2];
      if (inbox == null || permReqs == null || envReqs == null) return null;

      var count = inbox.length;
      for (final item in permReqs) {
        if (item is Map<String, dynamic>) {
          final status = item['status']?.toString();
          if (status == 'pending_orchestrator' || status == 'escalated') {
            count++;
          }
        }
      }
      for (final item in envReqs) {
        if (item is Map<String, dynamic>) {
          final status = item['status']?.toString();
          if (status == 'pending_orchestrator' ||
              status == 'pending_user' ||
              status == 'escalated') {
            count++;
          }
        }
      }
      return count;
    } catch (_) {
      return null;
    }
  }

  Future<List<dynamic>?> _getJsonList(
    int port,
    String path,
    OperatorCredentials? credentials,
  ) async {
    try {
      final req = await _client
          .getUrl(Uri.parse('http://127.0.0.1:$port$path'))
          .timeout(const Duration(seconds: 3));
      req.headers.set(HttpHeaders.hostHeader, '127.0.0.1:$port');
      if (credentials != null) {
        req.headers.set(
          HttpHeaders.authorizationHeader,
          credentials.basicAuthHeader,
        );
      }
      final resp = await req.close().timeout(const Duration(seconds: 3));
      final body = await utf8.decodeStream(resp);
      if (resp.statusCode != 200) return null;
      final decoded = jsonDecode(body);
      return decoded is List<dynamic> ? decoded : null;
    } catch (_) {
      return null;
    }
  }

  @override
  Future<String?> issueBootstrapToken(
    int port, {
    required OperatorCredentials credentials,
  }) async {
    try {
      final req = await _client
          .postUrl(Uri.parse('http://127.0.0.1:$port/api/auth/bootstrap'))
          .timeout(const Duration(seconds: 3));
      req.headers.set(HttpHeaders.hostHeader, '127.0.0.1:$port');
      req.headers.set('Origin', 'http://127.0.0.1:$port');
      req.headers.set(
        HttpHeaders.contentTypeHeader,
        'application/json',
      );
      req.headers.set(
        HttpHeaders.authorizationHeader,
        credentials.basicAuthHeader,
      );
      req.write('{}');
      final resp = await req.close().timeout(const Duration(seconds: 3));
      final body = await utf8.decodeStream(resp);
      if (resp.statusCode != 200) return null;
      final decoded = jsonDecode(body);
      if (decoded is Map<String, dynamic>) {
        final token = decoded['token']?.toString();
        return (token != null && token.isNotEmpty) ? token : null;
      }
      return null;
    } catch (_) {
      return null;
    }
  }

  @override
  Stream<String> subscribeHubEvents(
    int port, {
    OperatorCredentials? credentials,
  }) {
    late StreamController<String> controller;
    HttpClientRequest? activeRequest;
    StreamSubscription<String>? lineSub;
    var cancelled = false;

    Future<void> connect() async {
      try {
        final req = await _client
            .getUrl(Uri.parse('http://127.0.0.1:$port/api/hub/events'))
            .timeout(const Duration(seconds: 5));
        activeRequest = req;
        req.headers.set(HttpHeaders.hostHeader, '127.0.0.1:$port');
        req.headers.set(HttpHeaders.acceptHeader, 'text/event-stream');
        if (credentials != null) {
          req.headers.set(
            HttpHeaders.authorizationHeader,
            credentials.basicAuthHeader,
          );
        }
        final resp = await req.close().timeout(const Duration(seconds: 5));
        if (resp.statusCode != 200 || cancelled) {
          await resp.drain<void>();
          if (!controller.isClosed) {
            await controller.close();
          }
          return;
        }
        lineSub = resp
            .transform(utf8.decoder)
            .transform(const LineSplitter())
            .listen(
          (line) {
            if (line.startsWith('data:')) {
              final data = line.substring(5).trim();
              if (data.isNotEmpty && !controller.isClosed) {
                controller.add(data);
              }
            }
          },
          onError: (_) {
            if (!controller.isClosed) controller.close();
          },
          onDone: () {
            if (!controller.isClosed) controller.close();
          },
          cancelOnError: true,
        );
      } catch (_) {
        if (!controller.isClosed) {
          await controller.close();
        }
      }
    }

    controller = StreamController<String>(
      onListen: connect,
      onCancel: () async {
        cancelled = true;
        activeRequest?.abort();
        await lineSub?.cancel();
      },
    );
    return controller.stream;
  }

  @override
  Future<JwksTestResult> testCloudflareJwks(String teamDomain) async {
    final normalized = _normalizeTeamDomain(teamDomain);
    if (normalized == null) {
      return const JwksTestResult(
        ok: false,
        message: 'Invalid Cloudflare Access team domain.',
      );
    }
    final sw = Stopwatch()..start();
    try {
      final url = Uri.parse('https://$normalized/cdn-cgi/access/certs');
      final req = await _client.getUrl(url).timeout(const Duration(seconds: 8));
      final resp = await req.close().timeout(const Duration(seconds: 8));
      final body = await utf8.decodeStream(resp);
      sw.stop();
      if (resp.statusCode != 200) {
        return JwksTestResult(
          ok: false,
          message: 'HTTP ${resp.statusCode} from $normalized',
          elapsedMs: sw.elapsedMilliseconds,
        );
      }
      final parsed = jsonDecode(body);
      if (parsed is Map<String, dynamic> && parsed['keys'] is List<dynamic>) {
        final keys = parsed['keys'] as List<dynamic>;
        if (keys.isEmpty) {
          return JwksTestResult(
            ok: false,
            message: 'JWKS endpoint returned zero signing keys.',
            elapsedMs: sw.elapsedMilliseconds,
          );
        }
        return JwksTestResult(
          ok: true,
          message:
              'Fetched ${keys.length} JWKS keys in ${sw.elapsedMilliseconds} ms.',
          keyCount: keys.length,
          elapsedMs: sw.elapsedMilliseconds,
        );
      }
      return JwksTestResult(
        ok: false,
        message: 'Unexpected response format from JWKS endpoint.',
        elapsedMs: sw.elapsedMilliseconds,
      );
    } catch (err) {
      sw.stop();
      return JwksTestResult(
        ok: false,
        message: 'Failed to reach JWKS endpoint: $err',
        elapsedMs: sw.elapsedMilliseconds,
      );
    }
  }

  static String? _normalizeTeamDomain(String raw) {
    var value = raw.trim();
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

  @override
  void close() {
    _client.close(force: true);
  }
}
