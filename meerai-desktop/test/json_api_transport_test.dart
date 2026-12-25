import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:meerai_desktop/api/json_api_transport.dart';
import 'package:meerai_desktop/api/server_target.dart';

void main() {
  test('JsonApiTransport enforces namespace prefix guards', () async {
    final transport = JsonApiTransport(
      target: ServerTarget.local(port: 1),
      apiName: 'Hub API',
      allowedPrefix: '/api/hub',
    );
    addTearDown(transport.close);

    expect(
      () => transport.request('GET', '/api/studio/projects'),
      throwsA(isA<AssertionError>()),
    );

    final agentTransport = JsonApiTransport(
      target: ServerTarget.local(port: 1),
      apiName: 'Agent API',
      forbiddenPrefix: '/api/hub',
    );
    addTearDown(agentTransport.close);

    expect(
      () => agentTransport.request('GET', '/api/hub/workspaces'),
      throwsA(isA<AssertionError>()),
    );
  });

  test('JsonApiTransport wraps invalid JSON in HttpException and encodes query', () async {
    final server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
    addTearDown(() => server.close(force: true));

    String? capturedQuery;
    var postCount = 0;
    server.listen((req) async {
      capturedQuery = req.uri.queryParameters['foo'];
      if (req.uri.path == '/api/bad-json') {
        req.response.statusCode = 200;
        req.response.write('{not-json');
        await req.response.close();
        return;
      }
      if (req.method == 'POST' && req.uri.path == '/api/drop') {
        postCount++;
        final socket = await req.response.detachSocket();
        socket.destroy();
        return;
      }
      req.response.statusCode = 200;
      req.response.headers.contentType = ContentType.json;
      req.response.write(jsonEncode({'ok': true}));
      await req.response.close();
    });

    final transport = JsonApiTransport(
      target: ServerTarget.local(port: server.port),
      apiName: 'Test API',
    );
    addTearDown(transport.close);

    final ok = await transport.request('GET', '/api/ok', query: {'foo': 'bar'});
    expect(ok, {'ok': true});
    expect(capturedQuery, 'bar');

    expect(
      () => transport.request('GET', '/api/bad-json'),
      throwsA(
        isA<HttpException>().having(
          (e) => e.message,
          'message',
          contains('invalid JSON'),
        ),
      ),
    );

    await expectLater(
      transport.request('POST', '/api/drop', body: const {'x': 1}),
      throwsA(anything),
    );
    expect(postCount, 1);
  });
}
