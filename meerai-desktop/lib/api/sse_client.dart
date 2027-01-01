import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'server_target.dart';

class SseEvent {
  const SseEvent({required this.data, this.id, this.event});

  final String? id;
  final String? event;
  final String data;

  Map<String, dynamic>? tryDecodeJson() {
    if (data.isEmpty) return null;
    try {
      final decoded = jsonDecode(data);
      if (decoded is Map<String, dynamic>) return decoded;
      if (decoded is Map) return Map<String, dynamic>.from(decoded);
      return null;
    } catch (_) {
      return null;
    }
  }
}

class SseParser {
  final List<String> _dataLines = <String>[];
  String? _eventName;
  String? _eventId;
  String _carry = '';

  List<SseEvent> addChunk(String chunk) {
    final normalized = (_carry + chunk)
        .replaceAll('\r\n', '\n')
        .replaceAll('\r', '\n');
    final lines = normalized.split('\n');
    _carry = lines.removeLast();

    final events = <SseEvent>[];
    for (final line in lines) {
      if (line.isEmpty) {
        final flushed = _flush();
        if (flushed != null) events.add(flushed);
        continue;
      }
      if (line.startsWith(':')) continue;

      final colon = line.indexOf(':');
      final String field;
      final String rawValue;
      if (colon == -1) {
        field = line;
        rawValue = '';
      } else {
        field = line.substring(0, colon);
        final after = line.substring(colon + 1);
        rawValue = after.startsWith(' ') ? after.substring(1) : after;
      }

      switch (field) {
        case 'data':
          _dataLines.add(rawValue);
        case 'event':
          _eventName = rawValue;
        case 'id':
          if (!rawValue.contains('\u0000')) {
            _eventId = rawValue;
          }
        case 'retry':
          break;
      }
    }
    return events;
  }

  SseEvent? _flush() {
    if (_dataLines.isEmpty && _eventName == null && _eventId == null) {
      return null;
    }
    final data = _dataLines.join('\n');
    final event = SseEvent(id: _eventId, event: _eventName, data: data);
    _dataLines.clear();
    _eventName = null;
    return event;
  }
}

class SseClient {
  SseClient({
    HttpClient? httpClient,
    this.initialBackoff = const Duration(milliseconds: 250),
    this.maxBackoff = const Duration(seconds: 5),
    this.livenessTimeout = const Duration(seconds: 45),
    this.onLastEventId,
    this.onUnauthorized,
  }) : _client = httpClient ?? _buildClient();

  static HttpClient _buildClient() {
    final client = HttpClient();
    client.connectionTimeout = const Duration(seconds: 5);
    return client;
  }

  final HttpClient _client;
  final Duration initialBackoff;
  final Duration maxBackoff;
  final Duration livenessTimeout;
  final void Function(String lastEventId)? onLastEventId;
  final void Function(int statusCode)? onUnauthorized;

  Stream<SseEvent> connect(
    ServerTarget target,
    String path, {
    String? initialLastEventId,
    String? afterEventId,
    Map<String, String>? query,
    Duration? livenessTimeout,
    void Function(int statusCode)? onUnauthorized,
    void Function(bool isReconnect)? onOpen,
  }) {
    final controller = StreamController<SseEvent>();
    var cancelled = false;
    var hasOpened = false;
    String? lastEventId = afterEventId ?? initialLastEventId;
    StreamSubscription<String>? activeSub;
    HttpClientRequest? activeReq;
    Timer? retryTimer;
    Completer<void>? retryWait;
    Timer? watchdogTimer;
    final effectiveWatchdog = livenessTimeout ?? this.livenessTimeout;
    final unauthorizedHandler = onUnauthorized ?? this.onUnauthorized;

    void cancelWatchdog() {
      watchdogTimer?.cancel();
      watchdogTimer = null;
    }

    Future<void> openLoop() async {
      var attempt = 0;
      while (!cancelled && !controller.isClosed) {
        var unauthorized = false;
        try {
          final effectiveQuery = <String, String>{
            ...?query,
            if (lastEventId != null && lastEventId!.isNotEmpty)
              'after': lastEventId!,
          };
          final uri = target.resolve(
            path,
            effectiveQuery.isEmpty ? null : effectiveQuery,
          );
          final req = await _client.getUrl(uri);
          if (cancelled || controller.isClosed) {
            req.abort();
            return;
          }
          activeReq = req;
          target.applyHeaders(req.headers, lastEventId: lastEventId);
          req.headers.set(HttpHeaders.acceptHeader, 'text/event-stream');
          req.headers.set(HttpHeaders.cacheControlHeader, 'no-cache');

          final resp = await req.close().timeout(const Duration(seconds: 15));
          if (cancelled || controller.isClosed) {
            unawaited(resp.drain<void>().catchError((_) {}));
            req.abort();
            return;
          }
          if (resp.statusCode == HttpStatus.unauthorized) {
            await resp.drain<void>();
            unauthorized = true;
            cancelled = true;
            unauthorizedHandler?.call(resp.statusCode);
            if (!controller.isClosed) {
              controller.addError(
                HttpException(
                  'SSE unauthorized (${resp.statusCode})',
                  uri: uri,
                ),
              );
              await controller.close();
            }
            break;
          }
          if (resp.statusCode != HttpStatus.ok) {
            await resp.drain<void>();
            throw HttpException('SSE status ${resp.statusCode}', uri: uri);
          }

          attempt = 0;
          final isReconnect = hasOpened;
          hasOpened = true;
          onOpen?.call(isReconnect);

          final parser = SseParser();
          final done = Completer<void>();

          void resetWatchdog() {
            cancelWatchdog();
            if (effectiveWatchdog <= Duration.zero ||
                cancelled ||
                controller.isClosed) {
              return;
            }
            watchdogTimer = Timer(effectiveWatchdog, () {
              activeReq?.abort();
              unawaited(activeSub?.cancel());
              if (!done.isCompleted) done.complete();
            });
          }

          resetWatchdog();
          activeSub = resp
              .transform(utf8.decoder)
              .listen(
                (chunk) {
                  resetWatchdog();
                  for (final event in parser.addChunk(chunk)) {
                    attempt = 0;
                    final id = event.id;
                    if (id != null && id.isNotEmpty) {
                      lastEventId = id;
                      onLastEventId?.call(id);
                    }
                    if (!cancelled && !controller.isClosed) {
                      controller.add(event);
                    }
                  }
                },
                onError: (Object _) {
                  if (!done.isCompleted) done.complete();
                },
                onDone: () {
                  if (!done.isCompleted) done.complete();
                },
                cancelOnError: true,
              );
          await done.future;
        } catch (_) {
        } finally {
          cancelWatchdog();
          await activeSub?.cancel();
          activeSub = null;
          if (cancelled) {
            activeReq?.abort();
          }
          activeReq = null;
        }

        if (unauthorized || cancelled || controller.isClosed) break;
        final factor = 1 << attempt.clamp(0, 8);
        final delayMs = (initialBackoff.inMilliseconds * factor).clamp(
          initialBackoff.inMilliseconds,
          maxBackoff.inMilliseconds,
        );
        attempt++;
        final wait = Completer<void>();
        retryWait = wait;
        retryTimer = Timer(Duration(milliseconds: delayMs), () {
          if (!wait.isCompleted) wait.complete();
        });
        await wait.future;
        retryWait = null;
      }
    }

    controller.onListen = () {
      unawaited(openLoop());
    };
    controller.onCancel = () async {
      cancelled = true;
      cancelWatchdog();
      retryTimer?.cancel();
      retryTimer = null;
      final wait = retryWait;
      if (wait != null && !wait.isCompleted) wait.complete();
      activeReq?.abort();
      await activeSub?.cancel();
    };
    return controller.stream;
  }

  void close() {
    _client.close(force: true);
  }
}
