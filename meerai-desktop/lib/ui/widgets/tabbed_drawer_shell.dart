import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../bridge/rust_bridge.dart';
import 'app_divider.dart';
import 'app_terminal_view.dart';
import 'confirm_dialog.dart';
import 'drawer_tab_bar.dart';
import 'drawer_tab_controller.dart';
import 'drawer_terminal_pane.dart';

typedef TerminalForegroundInspector = PtyForegroundProcess Function(
  String tabId,
);

class TabbedDrawerShell<K extends Enum> extends StatefulWidget {
  const TabbedDrawerShell({
    super.key,
    required this.tabs,
    required this.activeTabId,
    required this.onSelectTab,
    required this.onCloseTab,
    required this.onNewLauncherTab,
    required this.onClosePane,
    required this.iconForKind,
    required this.terminalKind,
    required this.workingDirectory,
    required this.launcherBuilder,
    required this.tabContentBuilder,
    this.tabBarKey,
    this.newTabButtonKey,
    this.closePaneButtonKey,
    this.chipKeyBuilder,
    this.addKeyBuilder,
    this.addTooltipBuilder,
    this.addActionBuilder,
    this.closeKeyBuilder,
    this.moreMenu,
    this.bridge,
    this.terminalKeys,
    this.terminalFallbackBuilder,
    this.extraTerminalCheck,
    this.inspectTerminalForeground,
  });

  final List<DrawerTabInstance<K>> tabs;
  final String? activeTabId;
  final ValueChanged<String> onSelectTab;
  final ValueChanged<String> onCloseTab;
  final VoidCallback onNewLauncherTab;
  final VoidCallback onClosePane;
  final IconData Function(K kind) iconForKind;
  final K terminalKind;
  final String workingDirectory;
  final WidgetBuilder launcherBuilder;
  final Widget Function(
    BuildContext context,
    DrawerTabInstance<K> tab,
    bool isActive,
  )
  tabContentBuilder;
  final Key? tabBarKey;
  final Key? newTabButtonKey;
  final Key? closePaneButtonKey;
  final Key? Function(DrawerTabInstance<K> tab)? chipKeyBuilder;
  final Key? Function(DrawerTabInstance<K> tab)? addKeyBuilder;
  final String? Function(DrawerTabInstance<K> tab)? addTooltipBuilder;
  final VoidCallback? Function(DrawerTabInstance<K> tab)? addActionBuilder;
  final Key? Function(DrawerTabInstance<K> tab)? closeKeyBuilder;
  final Widget? moreMenu;
  final MeeraiRustBridge? bridge;
  final Map<String, GlobalKey>? terminalKeys;
  final WidgetBuilder? terminalFallbackBuilder;
  final bool Function()? extraTerminalCheck;
  final TerminalForegroundInspector? inspectTerminalForeground;

  @override
  State<TabbedDrawerShell<K>> createState() => _TabbedDrawerShellState<K>();
}

class _TabbedDrawerShellState<K extends Enum>
    extends State<TabbedDrawerShell<K>> {
  final TerminalTabMountTracker _terminalTracker = TerminalTabMountTracker();
  final Set<String> _confirmingCloseIds = <String>{};

  PtyForegroundProcess _inspectTerminalForeground(String tabId) {
    final override = widget.inspectTerminalForeground;
    if (override != null) {
      return override(tabId);
    }
    if (!_terminalTracker.isMounted(tabId)) {
      return PtyForegroundProcess.idle;
    }
    final state = _terminalTracker
        .keyFor(tabId, externalKeys: widget.terminalKeys)
        .currentState;
    if (state is AppTerminalViewState) {
      return state.checkForegroundProcess();
    }
    return PtyForegroundProcess.idle;
  }

  Future<void> _handleCloseTab(String tabId) async {
    if (!_confirmingCloseIds.add(tabId)) return;
    try {
      DrawerTabInstance<K>? tab;
      for (final item in widget.tabs) {
        if (item.id == tabId) {
          tab = item;
          break;
        }
      }
      if (tab != null && tab.kind == widget.terminalKind) {
        final fg = _inspectTerminalForeground(tabId);
        if (fg.running && mounted) {
          final cmd = fg.command?.trim();
          final message = (cmd != null && cmd.isNotEmpty)
              ? '"$cmd" is still running in "${tab.title}". Terminate it and close this terminal?'
              : 'A foreground process is still running in "${tab.title}". Terminate it and close this terminal?';
          final confirmed = await showConfirmDialog(
            context,
            title: 'Close terminal?',
            message: message,
            confirmLabel: 'Terminate & Close',
            confirmKey: const Key('confirm-close-terminal-button'),
            destructive: true,
          );
          if (!confirmed || !mounted) return;
        }
      }
      if (widget.tabs.any((item) => item.id == tabId)) {
        widget.onCloseTab(tabId);
      }
    } finally {
      _confirmingCloseIds.remove(tabId);
    }
  }

  DrawerTabInstance<K>? get _activeTab {
    final activeId = widget.activeTabId;
    if (activeId == null || widget.tabs.isEmpty) return null;
    for (final tab in widget.tabs) {
      if (tab.id == activeId) return tab;
    }
    return null;
  }

  Widget _buildSlot(
    BuildContext context,
    DrawerTabInstance<K> tab,
    DrawerTabInstance<K>? active,
  ) {
    final isActive = active != null && tab.id == active.id;
    if (tab.kind == widget.terminalKind) {
      if (!_terminalTracker.isMounted(tab.id)) {
        return const SizedBox.shrink();
      }
      if (widget.terminalFallbackBuilder != null &&
          (widget.extraTerminalCheck?.call() ?? false)) {
        return widget.terminalFallbackBuilder!(context);
      }
      return DrawerTerminalPane(
        terminalKey: _terminalTracker.keyFor(
          tab.id,
          externalKeys: widget.terminalKeys,
        ),
        workingDirectory: widget.workingDirectory,
        bridge: widget.bridge,
        autofocus: isActive,
      );
    }
    if (!isActive || !TickerMode.valuesOf(context).enabled) {
      return const SizedBox.shrink();
    }
    return widget.tabContentBuilder(context, tab, isActive);
  }

  @override
  Widget build(BuildContext context) {
    final active = _activeTab;
    _terminalTracker.sync(
      liveTerminalIds: widget.tabs
          .where((t) => t.kind == widget.terminalKind)
          .map((t) => t.id),
      activeTerminalId: active?.kind == widget.terminalKind ? active!.id : null,
      externalKeys: widget.terminalKeys,
    );

    final activeIndex = active == null
        ? -1
        : widget.tabs.indexWhere((t) => t.id == active.id);
    final stackIndex = activeIndex >= 0 ? activeIndex : widget.tabs.length;

    return ColoredBox(
      color: Colors.transparent,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          DrawerTabBar(
            barKey: widget.tabBarKey,
            tabs: [
              for (final tab in widget.tabs)
                DrawerTabSpec(
                  id: tab.id,
                  title: tab.title,
                  icon: widget.iconForKind(tab.kind),
                  chipKey: widget.chipKeyBuilder?.call(tab),
                  addKey: widget.addKeyBuilder?.call(tab),
                  addTooltip: widget.addTooltipBuilder?.call(tab),
                  onAdd: widget.addActionBuilder?.call(tab),
                  closeKey: widget.closeKeyBuilder?.call(tab),
                ),
            ],
            activeTabId: active?.id,
            onSelectTab: widget.onSelectTab,
            onCloseTab: (id) => unawaited(_handleCloseTab(id)),
            onNewTab: widget.onNewLauncherTab,
            newTabButtonKey: widget.newTabButtonKey,
            moreMenu: widget.moreMenu,
            onClosePane: widget.onClosePane,
            closePaneButtonKey: widget.closePaneButtonKey,
          ),
          const AppDivider(),
          Expanded(
            child: IndexedStack(
              index: stackIndex,
              children: [
                for (final tab in widget.tabs)
                  KeyedSubtree(
                    key: ValueKey('drawer-slot-${tab.id}'),
                    child: _buildSlot(context, tab, active),
                  ),
                if (active == null)
                  widget.launcherBuilder(context)
                else
                  const SizedBox.shrink(),
              ],
            ),
          ),
        ],
      ),
    );
  }
}
