import 'dart:io';

import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../config/desktop_config.dart';
import 'shell_chrome_state.dart';

class ShortcutEntry {
  const ShortcutEntry({required this.keys, required this.action});

  final String keys;
  final String action;
}

class ShortcutGroup {
  const ShortcutGroup({required this.title, required this.entries});

  final String title;
  final List<ShortcutEntry> entries;
}

List<ShortcutGroup> shellShortcutGroups() {
  final isMac = Platform.isMacOS;
  return [
    ShortcutGroup(
      title: 'Navigation',
      entries: [
        ShortcutEntry(
          keys: isMac ? 'Cmd+1' : 'Alt+1',
          action: 'Switch to Agent mode',
        ),
        ShortcutEntry(
          keys: isMac ? 'Cmd+2' : 'Alt+2',
          action: 'Switch to Hub mode',
        ),
        ShortcutEntry(
          keys: isMac ? 'Cmd+3' : 'Alt+3',
          action: 'Switch to Studio mode',
        ),
        ShortcutEntry(
          keys: isMac ? 'Cmd+[ / Mouse Back' : 'Alt+← / Mouse Back',
          action: 'Go Back',
        ),
        ShortcutEntry(
          keys: isMac ? 'Cmd+] / Mouse Forward' : 'Alt+→ / Mouse Forward',
          action: 'Go Forward',
        ),
        ShortcutEntry(
          keys: isMac ? 'Cmd+B' : 'Ctrl+B',
          action: 'Toggle left sidebar',
        ),
        ShortcutEntry(
          keys: isMac ? 'Cmd+Option+G' : 'Alt+G',
          action: 'Toggle right inspector / Needs Review',
        ),
        ShortcutEntry(
          keys: isMac ? 'Cmd+,' : 'Ctrl+, / Alt+X',
          action: 'Open Settings',
        ),
      ],
    ),
    ShortcutGroup(
      title: 'Agent & Hub',
      entries: [
        ShortcutEntry(
          keys: isMac ? 'Cmd+K' : 'Ctrl+K',
          action: 'Switch task / Command Palette / Search',
        ),
        ShortcutEntry(
          keys: isMac ? 'Cmd+Option+M' : 'Alt+M',
          action: 'Open Model & Sampling picker',
        ),
        ShortcutEntry(
          keys: isMac ? 'Cmd+Option+S' : 'Alt+S',
          action: 'Cycle approval mode',
        ),
        ShortcutEntry(
          keys: isMac ? 'Cmd+Option+D' : 'Alt+D',
          action: 'Open Diff & Terminal pane (Agent)',
        ),
        ShortcutEntry(
          keys: isMac ? 'Cmd+Option+F' : 'Alt+F',
          action: 'Search workspace (Agent)',
        ),
      ],
    ),
    ShortcutGroup(
      title: 'Studio',
      entries: [
        ShortcutEntry(
          keys: isMac ? 'Cmd+3' : 'Alt+3',
          action: 'Switch to Studio mode',
        ),
        ShortcutEntry(
          keys: isMac ? 'Cmd+Option+F' : 'Alt+F',
          action: 'Search Studio assets',
        ),
        ShortcutEntry(
          keys: isMac ? 'Cmd+B' : 'Ctrl+B',
          action: 'Toggle Studio left rail',
        ),
        ShortcutEntry(
          keys: isMac ? 'Cmd+Option+G' : 'Alt+G',
          action: 'Toggle Needs Review & Terminal drawer',
        ),
      ],
    ),
    ShortcutGroup(
      title: 'Composer',
      entries: [
        ShortcutEntry(
          keys: isMac ? 'Enter / Cmd+Enter' : 'Enter / Ctrl+Enter',
          action: 'Send message',
        ),
        const ShortcutEntry(keys: 'Shift+Enter', action: 'Insert new line'),
        const ShortcutEntry(
          keys: '↑ / ↓ / Tab',
          action: 'Navigate & accept autocomplete',
        ),
        const ShortcutEntry(
          keys: 'Esc',
          action: 'Close popup or stop active run',
        ),
      ],
    ),
  ];
}

class ShellShortcutsHost extends StatelessWidget {
  const ShellShortcutsHost({
    super.key,
    required this.mode,
    required this.ready,
    required this.chrome,
    required this.onSetMode,
    required this.onToggleLeftSidebar,
    required this.onToggleRightPane,
    required this.onGoBack,
    required this.onGoForward,
    required this.onOpenGlobalSearch,
    required this.onOpenSettings,
    required this.onOpenAgentVault,
    required this.onOpenHubProviders,
    required this.onOpenHubEnvVault,
    required this.onOpenHubAttention,
    required this.onOpenStudioProviders,
    required this.onOpenStudioMcpVault,
    required this.onOpenHelp,
    required this.child,
  });

  final DesktopAppMode mode;
  final bool ready;
  final ShellChromeState chrome;
  final ValueChanged<DesktopAppMode> onSetMode;
  final ValueChanged<DesktopAppMode> onToggleLeftSidebar;
  final ValueChanged<DesktopAppMode> onToggleRightPane;
  final VoidCallback onGoBack;
  final VoidCallback onGoForward;
  final ValueChanged<DesktopAppMode> onOpenGlobalSearch;
  final VoidCallback onOpenSettings;
  final VoidCallback onOpenAgentVault;
  final VoidCallback onOpenHubProviders;
  final VoidCallback onOpenHubEnvVault;
  final VoidCallback onOpenHubAttention;
  final VoidCallback onOpenStudioProviders;
  final VoidCallback onOpenStudioMcpVault;
  final VoidCallback onOpenHelp;
  final Widget child;

  void _handleSearchInMode() {
    if (!ready) return;
    if (mode == DesktopAppMode.agent) {
      chrome.onAgentOpenSearch?.call();
    } else if (mode == DesktopAppMode.studio) {
      chrome.onStudioOpenSearch?.call();
    }
  }

  void _handlePointerDown(PointerDownEvent event) {
    if (event.kind != PointerDeviceKind.mouse) return;
    if (event.buttons == kBackMouseButton) {
      onGoBack();
    } else if (event.buttons == kForwardMouseButton) {
      onGoForward();
    }
  }

  @override
  Widget build(BuildContext context) {
    final isMac = Platform.isMacOS;
    void openModelPicker() {
      if (!ready) return;
      switch (mode) {
        case DesktopAppMode.agent:
          chrome.onAgentOpenModelPicker?.call();
        case DesktopAppMode.hub:
          chrome.onHubOpenModelPicker?.call();
        case DesktopAppMode.studio:
          chrome.onStudioOpenModelPicker?.call();
      }
    }

    void cycleMode() {
      if (!ready) return;
      switch (mode) {
        case DesktopAppMode.agent:
          chrome.onAgentCycleMode?.call();
        case DesktopAppMode.hub:
          chrome.onHubCycleMode?.call();
        case DesktopAppMode.studio:
          break;
      }
    }

    void openDiff() {
      if (ready && mode == DesktopAppMode.agent) {
        chrome.onAgentOpenDiff?.call();
      }
    }

    SingleActivator mod(LogicalKeyboardKey key, {bool alt = false}) =>
        SingleActivator(key, meta: isMac, alt: alt || !isMac);

    final bindings = <ShortcutActivator, VoidCallback>{
      const SingleActivator(
        LogicalKeyboardKey.browserBack,
        includeRepeats: false,
      ): onGoBack,
      const SingleActivator(
        LogicalKeyboardKey.browserForward,
        includeRepeats: false,
      ): onGoForward,
      mod(LogicalKeyboardKey.digit1): () => onSetMode(DesktopAppMode.agent),
      mod(LogicalKeyboardKey.digit2): () => onSetMode(DesktopAppMode.hub),
      mod(LogicalKeyboardKey.digit3): () => onSetMode(DesktopAppMode.studio),
      SingleActivator(
        LogicalKeyboardKey.keyB,
        meta: isMac,
        control: !isMac,
      ): () => onToggleLeftSidebar(mode),
      mod(LogicalKeyboardKey.keyG, alt: true): () => onToggleRightPane(mode),
      mod(LogicalKeyboardKey.keyM, alt: true): openModelPicker,
      mod(LogicalKeyboardKey.keyD, alt: true): openDiff,
      mod(LogicalKeyboardKey.keyF, alt: true): _handleSearchInMode,
      mod(LogicalKeyboardKey.keyS, alt: true): cycleMode,
      SingleActivator(
        LogicalKeyboardKey.comma,
        meta: isMac,
        control: !isMac,
      ): onOpenSettings,
      if (isMac) ...{
        const SingleActivator(LogicalKeyboardKey.bracketLeft, meta: true):
            onGoBack,
        const SingleActivator(LogicalKeyboardKey.bracketRight, meta: true):
            onGoForward,
        const SingleActivator(LogicalKeyboardKey.keyK, meta: true): () =>
            onOpenGlobalSearch(mode),
      } else ...{
        const SingleActivator(LogicalKeyboardKey.arrowLeft, alt: true):
            onGoBack,
        const SingleActivator(LogicalKeyboardKey.arrowRight, alt: true):
            onGoForward,
        const SingleActivator(LogicalKeyboardKey.keyK, alt: true): () =>
            onOpenGlobalSearch(mode),
        const SingleActivator(LogicalKeyboardKey.keyK, control: true): () =>
            onOpenGlobalSearch(mode),
        const SingleActivator(LogicalKeyboardKey.keyX, alt: true):
            onOpenSettings,
      },
    };

    final shortcutWrapped = Listener(
      behavior: HitTestBehavior.translucent,
      onPointerDown: _handlePointerDown,
      child: CallbackShortcuts(
        bindings: bindings,
        child: Focus(autofocus: false, child: child),
      ),
    );

    if (!isMac) return shortcutWrapped;

    return PlatformMenuBar(
      menus: [
        PlatformMenu(
          label: 'Meerai',
          menus: [
            if (PlatformProvidedMenuItem.hasMenu(
              PlatformProvidedMenuItemType.about,
            ))
              const PlatformProvidedMenuItem(
                type: PlatformProvidedMenuItemType.about,
              ),
            PlatformMenuItemGroup(
              members: [
                PlatformMenuItem(
                  label: 'Settings…',
                  shortcut: const SingleActivator(
                    LogicalKeyboardKey.comma,
                    meta: true,
                  ),
                  onSelected: onOpenSettings,
                ),
                PlatformMenuItem(
                  label: 'Agent AI Providers…',
                  onSelected: ready ? onOpenAgentVault : null,
                ),
                PlatformMenuItem(
                  label: 'Hub AI Providers…',
                  onSelected: ready ? onOpenHubProviders : null,
                ),
                PlatformMenuItem(
                  label: 'Hub Secrets Vault…',
                  onSelected: ready ? onOpenHubEnvVault : null,
                ),
                PlatformMenuItem(
                  label: 'Studio AI Providers…',
                  onSelected: ready ? onOpenStudioProviders : null,
                ),
                PlatformMenuItem(
                  label: 'Studio MCP Vault…',
                  onSelected: ready ? onOpenStudioMcpVault : null,
                ),
                PlatformMenuItem(
                  label: 'Studio Project Settings…',
                  onSelected: chrome.onStudioOpenProjectSettings,
                ),
                PlatformMenuItem(
                  label: 'New Studio Project…',
                  onSelected: chrome.onStudioNewProject,
                ),
              ],
            ),
            if (PlatformProvidedMenuItem.hasMenu(
                  PlatformProvidedMenuItemType.hide,
                ) ||
                PlatformProvidedMenuItem.hasMenu(
                  PlatformProvidedMenuItemType.hideOtherApplications,
                ) ||
                PlatformProvidedMenuItem.hasMenu(
                  PlatformProvidedMenuItemType.showAllApplications,
                ))
              PlatformMenuItemGroup(
                members: [
                  if (PlatformProvidedMenuItem.hasMenu(
                    PlatformProvidedMenuItemType.hide,
                  ))
                    const PlatformProvidedMenuItem(
                      type: PlatformProvidedMenuItemType.hide,
                    ),
                  if (PlatformProvidedMenuItem.hasMenu(
                    PlatformProvidedMenuItemType.hideOtherApplications,
                  ))
                    const PlatformProvidedMenuItem(
                      type: PlatformProvidedMenuItemType.hideOtherApplications,
                    ),
                  if (PlatformProvidedMenuItem.hasMenu(
                    PlatformProvidedMenuItemType.showAllApplications,
                  ))
                    const PlatformProvidedMenuItem(
                      type: PlatformProvidedMenuItemType.showAllApplications,
                    ),
                ],
              ),
            if (PlatformProvidedMenuItem.hasMenu(
              PlatformProvidedMenuItemType.quit,
            ))
              const PlatformProvidedMenuItem(
                type: PlatformProvidedMenuItemType.quit,
              ),
          ],
        ),
        PlatformMenu(
          label: 'View',
          menus: [
            PlatformMenuItem(
              label: 'Agent Mode',
              shortcut: const SingleActivator(
                LogicalKeyboardKey.digit1,
                meta: true,
              ),
              onSelected: () => onSetMode(DesktopAppMode.agent),
            ),
            PlatformMenuItem(
              label: 'Hub Mode',
              shortcut: const SingleActivator(
                LogicalKeyboardKey.digit2,
                meta: true,
              ),
              onSelected: () => onSetMode(DesktopAppMode.hub),
            ),
            PlatformMenuItem(
              label: 'Studio Mode',
              shortcut: const SingleActivator(
                LogicalKeyboardKey.digit3,
                meta: true,
              ),
              onSelected: () => onSetMode(DesktopAppMode.studio),
            ),
            PlatformMenuItem(
              label: 'Toggle Sidebar',
              shortcut: const SingleActivator(
                LogicalKeyboardKey.keyB,
                meta: true,
              ),
              onSelected: () => onToggleLeftSidebar(mode),
            ),
            PlatformMenuItem(
              label: 'Toggle Right Pane',
              shortcut: const SingleActivator(
                LogicalKeyboardKey.keyG,
                meta: true,
                alt: true,
              ),
              onSelected: () => onToggleRightPane(mode),
            ),
          ],
        ),
        PlatformMenu(
          label: 'Agent',
          menus: [
            PlatformMenuItem(
              label: 'New Task',
              onSelected: ready
                  ? () {
                      onSetMode(DesktopAppMode.agent);
                      chrome.onAgentNewSession?.call();
                    }
                  : null,
            ),
            PlatformMenuItem(
              label: 'Switch Task / Commands…',
              shortcut: const SingleActivator(
                LogicalKeyboardKey.keyK,
                meta: true,
              ),
              onSelected: ready
                  ? () {
                      onSetMode(DesktopAppMode.agent);
                      chrome.onAgentOpenCommandPalette?.call();
                    }
                  : null,
            ),
            PlatformMenuItem(
              label: 'Model & Sampling…',
              shortcut: const SingleActivator(
                LogicalKeyboardKey.keyM,
                meta: true,
                alt: true,
              ),
              onSelected: ready
                  ? () {
                      onSetMode(DesktopAppMode.agent);
                      chrome.onAgentOpenModelPicker?.call();
                    }
                  : null,
            ),
            PlatformMenuItem(
              label: 'Git Diff',
              shortcut: const SingleActivator(
                LogicalKeyboardKey.keyD,
                meta: true,
                alt: true,
              ),
              onSelected: ready
                  ? () {
                      onSetMode(DesktopAppMode.agent);
                      chrome.onAgentOpenDiff?.call();
                    }
                  : null,
            ),
          ],
        ),
        PlatformMenu(
          label: 'Hub',
          menus: [
            PlatformMenuItem(
              label: 'New Chat',
              onSelected: ready
                  ? () {
                      onSetMode(DesktopAppMode.hub);
                      chrome.onHubNewChat?.call();
                    }
                  : null,
            ),
            PlatformMenuItem(
              label: 'Needs Review',
              onSelected: ready ? onOpenHubAttention : null,
            ),
            PlatformMenuItem(
              label: 'Workspace & Team…',
              onSelected: ready
                  ? () {
                      onSetMode(DesktopAppMode.hub);
                      chrome.onHubOpenWorkspaceSettings?.call();
                    }
                  : null,
            ),
          ],
        ),
        if (PlatformProvidedMenuItem.hasMenu(
              PlatformProvidedMenuItemType.minimizeWindow,
            ) ||
            PlatformProvidedMenuItem.hasMenu(
              PlatformProvidedMenuItemType.zoomWindow,
            ))
          PlatformMenu(
            label: 'Window',
            menus: [
              if (PlatformProvidedMenuItem.hasMenu(
                PlatformProvidedMenuItemType.minimizeWindow,
              ))
                const PlatformProvidedMenuItem(
                  type: PlatformProvidedMenuItemType.minimizeWindow,
                ),
              if (PlatformProvidedMenuItem.hasMenu(
                PlatformProvidedMenuItemType.zoomWindow,
              ))
                const PlatformProvidedMenuItem(
                  type: PlatformProvidedMenuItemType.zoomWindow,
                ),
            ],
          ),
        PlatformMenu(
          label: 'Help',
          menus: [
            PlatformMenuItem(
              label: 'Keyboard Shortcuts',
              onSelected: onOpenHelp,
            ),
          ],
        ),
      ],
      child: shortcutWrapped,
    );
  }
}
