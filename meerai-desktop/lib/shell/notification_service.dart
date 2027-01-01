import 'dart:async';
import 'dart:collection';
import 'dart:io';

import 'package:flutter/services.dart';

import '../config/desktop_config.dart';

abstract interface class DesktopNotificationService {
  Future<void> show({
    required String title,
    required String body,
    void Function()? onTap,
  });
}

class OsNotificationService implements DesktopNotificationService {
  OsNotificationService({MethodChannel? channel, this._fallbackShow})
    : _channel = channel ?? defaultChannel;

  static const MethodChannel defaultChannel = MethodChannel(
    'meerai/notifications',
  );
  static const int _maxPendingTaps = 32;

  final MethodChannel _channel;
  final Future<void> Function(
    String title,
    String body,
    void Function()? onTap,
  )?
  _fallbackShow;

  final LinkedHashMap<String, void Function()> _pendingTaps =
      LinkedHashMap<String, void Function()>();
  void Function()? _lastTap;
  int _nextId = 0;
  bool _handlerBound = false;

  void _ensureHandlerBound() {
    if (_handlerBound) return;
    _handlerBound = true;
    _channel.setMethodCallHandler(_handleNativeCall);
  }

  Future<void> _handleNativeCall(MethodCall call) async {
    if (call.method != 'notificationClicked') return;
    String? id;
    final args = call.arguments;
    if (args is String && args.isNotEmpty) {
      id = args;
    } else if (args is Map) {
      final raw = args['id']?.toString();
      if (raw != null && raw.isNotEmpty) {
        id = raw;
      }
    }
    final callback = (id != null ? _pendingTaps.remove(id) : null) ?? _lastTap;
    callback?.call();
  }

  void _recordTap(String id, void Function() onTap) {
    _pendingTaps[id] = onTap;
    while (_pendingTaps.length > _maxPendingTaps) {
      _pendingTaps.remove(_pendingTaps.keys.first);
    }
    _lastTap = onTap;
  }

  @override
  Future<void> show({
    required String title,
    required String body,
    void Function()? onTap,
  }) async {
    _ensureHandlerBound();
    final id = 'meerai-notif-${++_nextId}';
    if (onTap != null) {
      _recordTap(id, onTap);
    }
    try {
      final handled = await _channel.invokeMethod<bool>('show', {
        'id': id,
        'title': title,
        'body': body,
      });
      if (handled == true) return;
    } catch (_) {}

    _pendingTaps.remove(id);
    if (Platform.isMacOS) return;

    final fallback = _fallbackShow;
    if (fallback != null) {
      await fallback(title, body, onTap);
      return;
    }
    await _runCliFallback(title: title, body: body, onTap: onTap);
  }

  Future<void> _runCliFallback({
    required String title,
    required String body,
    void Function()? onTap,
  }) async {
    try {
      if (Platform.isLinux) {
        if (onTap != null) {
          final result = await Process.run('notify-send', [
            '--wait',
            '--action=default=Open',
            title,
            body,
          ]);
          if (result.exitCode != 0) {
            await Process.run('notify-send', [title, body]);
          } else if (result.stdout.toString().trim() == 'default') {
            onTap();
          }
        } else {
          await Process.run('notify-send', [title, body]);
        }
      } else if (Platform.isWindows) {
        final script = windowsToastScript(title, body);
        await Process.run('powershell', [
          '-NoProfile',
          '-NonInteractive',
          '-Command',
          script,
        ]);
      }
    } catch (_) {}
  }
}

String windowsToastScript(String title, String body) {
  String esc(String value) =>
      value.replaceAll("'", "''").replaceAll('\r', ' ').replaceAll('\n', ' ');
  final t = esc(title);
  final b = esc(body);
  return '''
[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] | Out-Null
\$xml = [Windows.UI.Notifications.ToastNotificationManager]::GetTemplateContent([Windows.UI.Notifications.ToastTemplateType]::ToastText02)
\$texts = \$xml.GetElementsByTagName('text')
\$texts.Item(0).AppendChild(\$xml.CreateTextNode('$t')) | Out-Null
\$texts.Item(1).AppendChild(\$xml.CreateTextNode('$b')) | Out-Null
\$toast = [Windows.UI.Notifications.ToastNotification]::new(\$xml)
[Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('Meerai').Show(\$toast)
''';
}

class AttentionNotifier {
  AttentionNotifier({
    required this.service,
    this.onOpenAttention,
    this.onOpenMode,
    bool initiallyFocused = true,
  }) : _windowFocused = initiallyFocused;

  final DesktopNotificationService service;
  final void Function()? onOpenAttention;
  final void Function(DesktopAppMode mode)? onOpenMode;

  bool _windowFocused;
  final Map<DesktopAppMode, int> _lastPendingCounts = {};

  bool get isWindowFocused => _windowFocused;
  int get lastPendingCount => pendingCountFor(DesktopAppMode.hub);
  int pendingCountFor(DesktopAppMode mode) => _lastPendingCounts[mode] ?? 0;

  void setWindowFocused(bool focused) {
    _windowFocused = focused;
  }

  void updatePendingCount(int count, {String? detail}) {
    updateModePending(DesktopAppMode.hub, count, detail: detail);
  }

  void updateModePending(
    DesktopAppMode mode,
    int count, {
    String? detail,
    void Function()? onTap,
  }) {
    final previous = pendingCountFor(mode);
    _lastPendingCounts[mode] = count;
    if (count > previous && !_windowFocused) {
      final trimmedDetail = detail?.trim();
      final body = (trimmedDetail != null && trimmedDetail.isNotEmpty)
          ? trimmedDetail
          : count == 1
          ? '1 ${mode.label} item needs your attention.'
          : '$count ${mode.label} items need your attention.';
      final tap =
          onTap ??
          (onOpenMode != null
              ? () => onOpenMode!(mode)
              : (mode == DesktopAppMode.hub ? onOpenAttention : null));
      unawaited(
        service.show(title: 'Meerai ${mode.label}', body: body, onTap: tap),
      );
    }
  }
}
