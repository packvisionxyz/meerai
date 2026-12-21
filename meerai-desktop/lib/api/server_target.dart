import 'dart:convert';
import 'dart:io';

enum ServerAuthKind {
  none,
  basic,
  bearer,
}

class ServerTarget {
  const ServerTarget({
    required this.baseUri,
    this.authKind = ServerAuthKind.none,
    this.username = 'meerai',
    this.secret,
    this.originHeader,
  });

  factory ServerTarget.local({
    required int port,
    String username = 'meerai',
    String? secret,
  }) {
    final uri = Uri.parse('http://127.0.0.1:$port');
    return ServerTarget(
      baseUri: uri,
      authKind: (secret != null && secret.isNotEmpty)
          ? ServerAuthKind.basic
          : ServerAuthKind.none,
      username: username,
      secret: secret,
    );
  }

  factory ServerTarget.remote({
    required String url,
    String? bearerToken,
    String username = 'meerai',
    String? password,
    String? origin,
  }) {
    final trimmed = url.trim().replaceAll(RegExp(r'/+$'), '');
    final uri = Uri.parse(trimmed);
    if (uri.scheme != 'https' && uri.scheme != 'http') {
      throw FormatException('Invalid server URL scheme: ${uri.scheme}');
    }
    if (!uri.hasAuthority || uri.host.isEmpty) {
      throw FormatException('Invalid server URL host: $url');
    }
    if (bearerToken != null && bearerToken.isNotEmpty) {
      return ServerTarget(
        baseUri: uri,
        authKind: ServerAuthKind.bearer,
        secret: bearerToken,
        originHeader: origin,
      );
    }
    if (password != null && password.isNotEmpty) {
      return ServerTarget(
        baseUri: uri,
        authKind: ServerAuthKind.basic,
        username: username,
        secret: password,
        originHeader: origin,
      );
    }
    return ServerTarget(
      baseUri: uri,
      originHeader: origin,
    );
  }

  final Uri baseUri;
  final ServerAuthKind authKind;
  final String username;
  final String? secret;
  final String? originHeader;

  bool get isLocal =>
      baseUri.host == '127.0.0.1' ||
      baseUri.host == 'localhost' ||
      baseUri.host == '::1';

  bool get usesInsecureRemoteAuth =>
      !isLocal && baseUri.scheme == 'http' && authorizationHeader != null;

  String? get securityWarning {
    if (!usesInsecureRemoteAuth) return null;
    return 'Sending credentials over unencrypted http:// to non-loopback host ${baseUri.host}. Use https:// for remote servers.';
  }

  String get hostHeader {
    final hasExplicitPort =
        (baseUri.scheme == 'http' && baseUri.port != 80) ||
            (baseUri.scheme == 'https' && baseUri.port != 443);
    return hasExplicitPort ? '${baseUri.host}:${baseUri.port}' : baseUri.host;
  }

  String get effectiveOrigin =>
      originHeader ?? '${baseUri.scheme}://$hostHeader';

  String? get authorizationHeader {
    final token = secret;
    if (token == null || token.isEmpty) return null;
    return switch (authKind) {
      ServerAuthKind.none => null,
      ServerAuthKind.bearer => 'Bearer $token',
      ServerAuthKind.basic =>
        'Basic ${base64Encode(utf8.encode('$username:$token'))}',
    };
  }

  Uri resolve(String path, [Map<String, String>? query]) {
    final normalizedPath = path.startsWith('/') ? path : '/$path';
    final combined = baseUri.resolve(normalizedPath);
    if (query == null || query.isEmpty) return combined;
    return combined.replace(queryParameters: query);
  }

  void applyHeaders(
    HttpHeaders headers, {
    bool isStateChanging = false,
    bool hasJsonBody = false,
    String? lastEventId,
  }) {
    headers.set(HttpHeaders.hostHeader, hostHeader);
    final auth = authorizationHeader;
    if (auth != null) {
      headers.set(HttpHeaders.authorizationHeader, auth);
    }
    if (isStateChanging || originHeader != null) {
      headers.set('Origin', effectiveOrigin);
    }
    if (hasJsonBody) {
      headers.contentType = ContentType.json;
    }
    if (lastEventId != null && lastEventId.isNotEmpty) {
      headers.set('Last-Event-ID', lastEventId);
    }
  }

  @override
  bool operator ==(Object other) {
    return identical(this, other) ||
        other is ServerTarget &&
            baseUri == other.baseUri &&
            authKind == other.authKind &&
            username == other.username &&
            secret == other.secret &&
            originHeader == other.originHeader;
  }

  @override
  int get hashCode =>
      Object.hash(baseUri, authKind, username, secret, originHeader);
}
