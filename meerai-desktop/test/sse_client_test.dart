import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:meerai_desktop/api/server_target.dart';
import 'package:meerai_desktop/api/sse_client.dart';

void main() {
  test(
    'SseParser parses multi-line events and SseClient reconnects with Last-Event-ID and onOpen',
    () async {
      final parser = SseParser();
      final parsed = parser.addChunk(
        'id: 42\nevent: update\ndata: line one\ndata: line two\n\n',
      );
      expect(parsed, hasLength(1));
      expect(parsed.first.id, '42');
      expect(parsed.first.event, 'update');
      expect(parsed.first.data, 'line one\nline two');

      final seenLastEventIds = <String?>[];
      final server1 = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
      addTearDown(() async => server1.close(force: true));
      var attempt1 = 0;
      server1.listen((req) async {
        attempt1++;
        seenLastEventIds.add(req.headers.value('last-event-id'));
        req.response.statusCode = 200;
        req.response.headers.set(
          HttpHeaders.contentTypeHeader,
          'text/event-stream',
        );
        req.response.bufferOutput = false;
        if (attempt1 == 1) {
          req.response.write('id: 1\ndata: first line\ndata: second line\n\n');
        } else {
          req.response.write('id: 2\ndata: resumed\n\n');
        }
        await req.response.flush();
        await req.response.close();
      });

      final client1 = SseClient(
        initialBackoff: const Duration(milliseconds: 20),
        maxBackoff: const Duration(milliseconds: 60),
      );
      addTearDown(client1.close);
      final events1 = await client1
          .connect(ServerTarget.local(port: server1.port), '/api/hub/events')
          .take(2)
          .toList()
          .timeout(const Duration(seconds: 5));
      expect(events1, hasLength(2));
      expect(events1[0].id, '1');
      expect(events1[0].data, 'first line\nsecond line');
      expect(events1[1].id, '2');
      expect(events1[1].data, 'resumed');
      expect(seenLastEventIds.length, greaterThanOrEqualTo(2));
      expect(seenLastEventIds[0], isNull);
      expect(seenLastEventIds[1], '1');

      final openFlags = <bool>[];
      final server2 = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
      addTearDown(() async => server2.close(force: true));
      var attempt2 = 0;
      server2.listen((req) async {
        attempt2++;
        req.response.statusCode = attempt2 == 2 ? 500 : 200;
        if (attempt2 != 2) {
          req.response.headers.set(
            HttpHeaders.contentTypeHeader,
            'text/event-stream',
          );
          req.response.bufferOutput = false;
          req.response.write('id: $attempt2\ndata: ok\n\n');
          await req.response.flush();
        }
        await req.response.close();
      });

      final client2 = SseClient(
        initialBackoff: const Duration(milliseconds: 25),
        maxBackoff: const Duration(milliseconds: 50),
      );
      addTearDown(client2.close);
      final events2 = await client2
          .connect(
            ServerTarget.local(port: server2.port),
            '/api/hub/events',
            onOpen: openFlags.add,
          )
          .take(2)
          .toList()
          .timeout(const Duration(seconds: 5));
      expect(events2, hasLength(2));
      expect(openFlags, [false, true]);
    },
  );
}
