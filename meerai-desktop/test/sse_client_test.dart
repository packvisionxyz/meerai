import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:meerai_desktop/api/server_target.dart';
import 'package:meerai_desktop/api/sse_client.dart';

void main() {
  test('SseParser joins multi-line data fields and preserves id/event', () {
    final parser = SseParser();
    final events = parser.addChunk(
      'id: 42\nevent: update\ndata: line one\ndata: line two\n\n',
    );
    expect(events, hasLength(1));
    expect(events.first.id, '42');
    expect(events.first.event, 'update');
    expect(events.first.data, 'line one\nline two');
  });

  test('SseClient reconnects with Last-Event-ID after disconnect', () async {
    final seenLastEventIds = <String?>[];
    final server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
    addTearDown(() async => server.close(force: true));

    var attempt = 0;
    server.listen((req) async {
      attempt++;
      seenLastEventIds.add(req.headers.value('last-event-id'));
      req.response.statusCode = 200;
      req.response.headers.set(
        HttpHeaders.contentTypeHeader,
        'text/event-stream',
      );
      req.response.bufferOutput = false;
      if (attempt == 1) {
        req.response.write('id: 1\ndata: first line\ndata: second line\n\n');
        await req.response.flush();
        await req.response.close();
      } else {
        req.response.write('id: 2\ndata: resumed\n\n');
        await req.response.flush();
        await req.response.close();
      }
    });

    final client = SseClient(
      initialBackoff: const Duration(milliseconds: 20),
      maxBackoff: const Duration(milliseconds: 60),
    );
    addTearDown(client.close);

    final target = ServerTarget.local(port: server.port);
    final events = await client
        .connect(target, '/api/hub/events')
        .take(2)
        .toList()
        .timeout(const Duration(seconds: 5));

    expect(events, hasLength(2));
    expect(events[0].id, '1');
    expect(events[0].data, 'first line\nsecond line');
    expect(events[1].id, '2');
    expect(events[1].data, 'resumed');
    expect(seenLastEventIds.length, greaterThanOrEqualTo(2));
    expect(seenLastEventIds[0], isNull);
    expect(seenLastEventIds[1], '1');
  });

  test('SseClient reports onOpen reconnect flag and cancels cleanly during backoff', () async {
    final openFlags = <bool>[];
    final server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
    addTearDown(() async => server.close(force: true));

    var attempt = 0;
    server.listen((req) async {
      attempt++;
      req.response.statusCode = attempt == 2 ? 500 : 200;
      if (attempt != 2) {
        req.response.headers.set(
          HttpHeaders.contentTypeHeader,
          'text/event-stream',
        );
        req.response.bufferOutput = false;
        req.response.write('id: $attempt\ndata: ok\n\n');
        await req.response.flush();
      }
      await req.response.close();
    });

    final client = SseClient(
      initialBackoff: const Duration(milliseconds: 25),
      maxBackoff: const Duration(milliseconds: 50),
    );
    addTearDown(client.close);

    final target = ServerTarget.local(port: server.port);
    final events = await client
        .connect(target, '/api/hub/events', onOpen: openFlags.add)
        .take(2)
        .toList()
        .timeout(const Duration(seconds: 5));

    expect(events, hasLength(2));
    expect(openFlags, [false, true]);
  });
}
