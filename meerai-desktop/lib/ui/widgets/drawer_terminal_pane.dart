import 'package:material_ui/material_ui.dart';

import '../../bridge/rust_bridge.dart';
import '../../theme/app_theme.dart';
import 'app_terminal_view.dart';

class TerminalTabMountTracker {
  final Set<String> _mountedIds = {};
  final Map<String, GlobalKey> _internalKeys = {};

  GlobalKey keyFor(String tabId, {Map<String, GlobalKey>? externalKeys}) {
    final map = externalKeys ?? _internalKeys;
    return map.putIfAbsent(tabId, GlobalKey.new);
  }

  void sync({
    required Iterable<String> liveTerminalIds,
    required String? activeTerminalId,
    Map<String, GlobalKey>? externalKeys,
  }) {
    final liveSet = liveTerminalIds.toSet();
    _mountedIds.removeWhere((id) => !liveSet.contains(id));
    if (externalKeys == null) {
      _internalKeys.removeWhere((id, _) => !liveSet.contains(id));
    }
    if (activeTerminalId != null) {
      _mountedIds.add(activeTerminalId);
    }
  }

  bool isMounted(String tabId) => _mountedIds.contains(tabId);
}

class DrawerTerminalPane extends StatelessWidget {
  const DrawerTerminalPane({
    super.key,
    this.terminalKey,
    required this.workingDirectory,
    this.bridge,
    this.autofocus = false,
    this.showNonSandboxNotice = true,
  });

  final Key? terminalKey;
  final String workingDirectory;
  final MeeraiRustBridge? bridge;
  final bool autofocus;
  final bool showNonSandboxNotice;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Padding(
      padding: const EdgeInsets.fromLTRB(8, 4, 8, 8),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          if (showNonSandboxNotice) ...[
            Container(
              padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
              decoration: BoxDecoration(
                color: colors.tintFill(colors.warning),
                borderRadius: AppRadii.radiusMd,
                border: Border.all(color: colors.tintBorder(colors.warning)),
              ),
              child: Row(
                children: [
                  Icon(
                    Icons.warning_amber_rounded,
                    size: 14,
                    color: colors.warning,
                  ),
                  const SizedBox(width: 6),
                  Expanded(
                    child: Text(
                      'Local terminal runs under your OS user account. This is NOT a sandbox.',
                      style: TextStyle(
                        fontSize: 13.0,
                        color: colors.toneTextColor(AppTone.warning),
                      ),
                    ),
                  ),
                ],
              ),
            ),
            const SizedBox(height: 6),
          ],
          Expanded(
            child: Container(
              decoration: BoxDecoration(
                borderRadius: AppRadii.radiusLg,
                border: Border.all(color: colors.hairline),
              ),
              clipBehavior: Clip.antiAlias,
              child: AppTerminalView(
                key: terminalKey,
                workingDirectory: workingDirectory,
                bridge: bridge,
                autofocus: autofocus,
              ),
            ),
          ),
        ],
      ),
    );
  }
}
