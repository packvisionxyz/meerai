import 'dart:async';
import 'dart:io';

abstract interface class DesktopNotificationService {
  Future<void> show({
    required String title,
    required String body,
    void Function()? onTap,
  });
}

class OsNotificationService implements DesktopNotificationService {
  const OsNotificationService();

  @override
  Future<void> show({
    required String title,
    required String body,
    void Function()? onTap,
  }) async {
    try {
      if (Platform.isMacOS) {
        await Process.run('osascript', [
          '-e',
          'on run argv\ndisplay notification (item 2 of argv) with title (item 1 of argv)\nend run',
          '--',
          title,
          body,
        ]);
      } else if (Platform.isLinux) {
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
    bool initiallyFocused = true,
  }) : _windowFocused = initiallyFocused;

  final DesktopNotificationService service;
  final void Function()? onOpenAttention;

  bool _windowFocused;
  int _lastPendingCount = 0;

  bool get isWindowFocused => _windowFocused;
  int get lastPendingCount => _lastPendingCount;

  void setWindowFocused(bool focused) {
    _windowFocused = focused;
  }

  void updatePendingCount(int count, {String? detail}) {
    final previous = _lastPendingCount;
    _lastPendingCount = count;
    if (count > previous && !_windowFocused) {
      final body = detail != null && detail.trim().isNotEmpty
          ? detail.trim()
          : count == 1
          ? '1 Hub item needs your attention.'
          : '$count Hub items need your attention.';
      unawaited(
        service.show(title: 'Meerai Hub', body: body, onTap: onOpenAttention),
      );
    }
  }
}
