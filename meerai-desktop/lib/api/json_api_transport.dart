import 'dart:convert';
import 'dart:io';

import 'api_errors.dart';
import 'server_target.dart';
import 'sse_client.dart';

class JsonApiTransport {
  JsonApiTransport({
    required this._target,
    required this.apiName,
    this.allowedPrefix,
    this.forbiddenPrefix,
    HttpClient? httpClient,
    SseClient? sseClient,
    this.requestTimeout = const Duration(seconds: 30),
    this.onSseUnauthorized,
  }) : _http =
           httpClient ??
           (HttpClient()
             ..connectionTimeout = const Duration(seconds: 5)
             ..idleTimeout = const Duration(seconds: 5)),
       _sse = sseClient ?? SseClient();

  ServerTarget _target;
  final String apiName;
  final String? allowedPrefix;
  final String? forbiddenPrefix;
  final HttpClient _http;
  final SseClient _sse;
  final Duration requestTimeout;
  void Function(int statusCode)? onSseUnauthorized;

  ServerTarget get target => _target;

  void updateTarget(ServerTarget next) {
    _target = next;
  }

  Future<dynamic> _sendOnce(
    String method,
    Uri uri,
    Object? body, {
    Duration? timeout,
  }) async {
    final limit = timeout ?? requestTimeout;
    final req = await _http.openUrl(method, uri).timeout(limit);
    if (isLoopbackHost(uri.host)) {
      req.persistentConnection = false;
    }
    final encodedBody = body != null ? utf8.encode(jsonEncode(body)) : null;
    final expectsJsonContentType =
        encodedBody != null ||
        method == 'POST' ||
        method == 'PUT' ||
        method == 'PATCH';
    _target.applyHeaders(
      req.headers,
      isStateChanging: method != 'GET',
      hasJsonBody: expectsJsonContentType,
    );
    if (encodedBody != null) {
      req.contentLength = encodedBody.length;
      req.add(encodedBody);
    } else if (expectsJsonContentType) {
      req.contentLength = 0;
    }
    final resp = await req.close().timeout(limit);
    final text = await utf8.decodeStream(resp).timeout(limit);
    if (resp.statusCode < 200 || resp.statusCode >= 300) {
      throw HttpException(
        '$apiName $method ${uri.path} failed (${resp.statusCode}): $text',
        uri: uri,
      );
    }
    if (text.trim().isEmpty) return null;
    try {
      return jsonDecode(text);
    } on FormatException catch (err) {
      throw HttpException(
        '$apiName $method ${uri.path} returned invalid JSON: ${err.message}',
        uri: uri,
      );
    }
  }

  Future<dynamic> request(
    String method,
    String path, {
    Map<String, String>? query,
    Object? body,
    Duration? timeout,
  }) async {
    final required = allowedPrefix;
    if (required != null) {
      assert(
        path.startsWith(required),
        '$apiName must stay within $required namespace: $path',
      );
    }
    final forbidden = forbiddenPrefix;
    if (forbidden != null) {
      assert(
        !path.startsWith(forbidden),
        '$apiName must never call $forbidden namespace: $path',
      );
    }
    final uri = _target.resolve(path, query);
    try {
      return await _sendOnce(method, uri, body, timeout: timeout);
    } catch (err) {
      final isIdempotent = method == 'GET' || method == 'HEAD';
      if (!isIdempotent || !isRetryableTransportError(err)) rethrow;
      await Future<void>.delayed(const Duration(milliseconds: 150));
      return _sendOnce(method, uri, body, timeout: timeout);
    }
  }

  Map<String, dynamic> expectMap(Object? json, String context) {
    if (json is Map<String, dynamic>) return json;
    if (json is Map) return Map<String, dynamic>.from(json);
    throw FormatException('$apiName $context expected a JSON object');
  }

  Future<T> requestObject<T>(
    String method,
    String path,
    String context,
    T Function(Map<String, dynamic> json) fromJson, {
    Map<String, String>? query,
    Object? body,
    Duration? timeout,
  }) async {
    final raw = await request(
      method,
      path,
      query: query,
      body: body,
      timeout: timeout,
    );
    return fromJson(expectMap(raw, context));
  }

  Future<List<T>> requestList<T>(
    String method,
    String path,
    String context,
    String listKey,
    T Function(Map<String, dynamic> json) fromJson, {
    Map<String, String>? query,
    Object? body,
    Duration? timeout,
  }) async {
    final map = expectMap(
      await request(method, path, query: query, body: body, timeout: timeout),
      context,
    );
    final raw = map[listKey];
    if (raw is! List) return const [];
    return raw
        .whereType<Map>()
        .map((item) => fromJson(Map<String, dynamic>.from(item)))
        .toList(growable: false);
  }

  Future<T> requestOptionalObject<T>(
    String method,
    String path,
    T Function(Map<String, dynamic> json) fromJson,
    T fallback, {
    Map<String, String>? query,
    Object? body,
    Duration? timeout,
  }) async {
    final raw = await request(
      method,
      path,
      query: query,
      body: body,
      timeout: timeout,
    );
    return raw is Map ? fromJson(Map<String, dynamic>.from(raw)) : fallback;
  }

  Stream<SseEvent> subscribeEvents(
    String path, {
    String? lastEventId,
    void Function(bool isReconnect)? onOpen,
    void Function(int statusCode)? onUnauthorized,
  }) {
    return _sse.connect(
      _target,
      path,
      initialLastEventId: lastEventId,
      onOpen: onOpen,
      onUnauthorized: onUnauthorized ?? (code) => onSseUnauthorized?.call(code),
    );
  }

  void close() {
    _sse.close();
    _http.close(force: true);
  }
}
