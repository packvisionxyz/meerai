import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:meerai_desktop/api/agent_api_client.dart';
import 'package:meerai_desktop/api/json_api_transport.dart';
import 'package:meerai_desktop/api/server_target.dart';

void main() {
  test(
    'JsonApiTransport enforces namespace guards, wraps bad JSON, and serializes ACP createSession',
    () async {
      final hubGuard = JsonApiTransport(
        target: ServerTarget.local(port: 1),
        apiName: 'Hub API',
        allowedPrefix: '/api/hub',
      );
      addTearDown(hubGuard.close);
      expect(
        () => hubGuard.request('GET', '/api/studio/projects'),
        throwsA(isA<AssertionError>()),
      );

      final agentGuard = JsonApiTransport(
        target: ServerTarget.local(port: 1),
        apiName: 'Agent API',
        forbiddenPrefix: '/api/hub',
      );
      addTearDown(agentGuard.close);
      expect(
        () => agentGuard.request('GET', '/api/hub/workspaces'),
        throwsA(isA<AssertionError>()),
      );

      final server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
      addTearDown(() => server.close(force: true));

      String? capturedQuery;
      var postCount = 0;
      Map<String, dynamic>? capturedBody;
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
        if (req.method == 'POST' && req.uri.path == '/api/sessions') {
          final raw = await utf8.decoder.bind(req).join();
          capturedBody = jsonDecode(raw) as Map<String, dynamic>;
          req.response.statusCode = 201;
          req.response.headers.contentType = ContentType.json;
          req.response.write(
            jsonEncode({
              'session': {
                'id': 'ses-acp-1',
                'provider': 'acp:claude',
                'model': 'Claude Sonnet 4.6',
                'backend': {
                  'type': 'acp',
                  'data': {'preset': 'claude'},
                },
                'approvalMode': 'ask',
                'status': 'idle',
              },
            }),
          );
          await req.response.close();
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
      expect(
        await transport.request('GET', '/api/ok', query: {'foo': 'bar'}),
        {'ok': true},
      );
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

      final client = AgentApiClient(
        target: ServerTarget.local(port: server.port),
      );
      addTearDown(client.close);
      final created = await client.createSession(
        cwd: '/tmp/ws',
        acpPreset: 'claude',
      );
      expect(capturedBody, {
        'cwd': '/tmp/ws',
        'backend': {
          'type': 'acp',
          'data': {'preset': 'claude'},
        },
      });
      expect(created.backendType, 'acp');
      expect(created.acpPreset, 'claude');
      expect(created.model, 'Claude Sonnet 4.6');
    },
  );
}
