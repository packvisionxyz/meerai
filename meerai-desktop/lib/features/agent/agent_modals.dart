import 'dart:async';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:url_launcher/url_launcher.dart';

import '../../api/protocol_models.dart';
import '../../theme/app_theme.dart';
import '../../ui/widgets/app_banner.dart';
import '../../ui/widgets/confirm_dialog.dart';
import '../../ui/widgets/app_divider.dart';
import '../../ui/widgets/search_field.dart';
import '../../ui/widgets/segmented_control.dart';
import '../../ui/widgets/shells.dart';
import '../../ui/widgets/status_badge.dart';
import 'agent_controller.dart';

class CommandPaletteDialog extends StatefulWidget {
  const CommandPaletteDialog({
    super.key,
    required this.controller,
    required this.onRunCommand,
  });

  final AgentController controller;
  final ValueChanged<CommandItem> onRunCommand;

  @override
  State<CommandPaletteDialog> createState() => _CommandPaletteDialogState();
}

class _PaletteEntry {
  const _PaletteEntry.session(this.sessionId, this.title, this.subtitle)
    : command = null;
  const _PaletteEntry.command(this.command)
    : sessionId = null,
      title = '',
      subtitle = '';

  final String? sessionId;
  final String title;
  final String subtitle;
  final CommandItem? command;
}

class _CommandPaletteDialogState extends State<CommandPaletteDialog> {
  final TextEditingController _queryCtrl = TextEditingController();
  int _selectedIndex = 0;

  @override
  void dispose() {
    _queryCtrl.dispose();
    super.dispose();
  }

  void _activate(_PaletteEntry entry) {
    Navigator.of(context).pop();
    if (entry.sessionId != null) {
      unawaited(widget.controller.selectSession(entry.sessionId!));
    } else if (entry.command != null) {
      widget.onRunCommand(entry.command!);
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final q = _queryCtrl.text.trim().toLowerCase();
    final seenSessionIds = <String>{};
    final sessionEntries = <_PaletteEntry>[];
    for (final s in widget.controller.sessions) {
      if (s.transient) continue;
      final title = (s.title?.trim().isNotEmpty ?? false)
          ? s.title!.trim()
          : s.id;
      final subtitle = s.model ?? '';
      if (q.isEmpty ||
          title.toLowerCase().contains(q) ||
          subtitle.toLowerCase().contains(q) ||
          s.id.toLowerCase().contains(q)) {
        seenSessionIds.add(s.id);
        sessionEntries.add(_PaletteEntry.session(s.id, title, subtitle));
      }
    }
    for (final h in widget.controller.history) {
      if (seenSessionIds.contains(h.id)) continue;
      final title = (h.title?.trim().isNotEmpty ?? false)
          ? h.title!.trim()
          : h.id;
      if (q.isEmpty ||
          title.toLowerCase().contains(q) ||
          h.id.toLowerCase().contains(q)) {
        seenSessionIds.add(h.id);
        sessionEntries.add(_PaletteEntry.session(h.id, title, 'History'));
      }
    }
    final commands = widget.controller.commands.where((c) {
      if (q.isEmpty) return true;
      return c.name.toLowerCase().contains(q) ||
          c.label.toLowerCase().contains(q) ||
          c.description.toLowerCase().contains(q) ||
          c.group.toLowerCase().contains(q);
    }).toList(growable: false);

    final entries = <_PaletteEntry>[
      ...sessionEntries,
      for (final c in commands) _PaletteEntry.command(c),
    ];
    final activeIndex = entries.isEmpty
        ? 0
        : _selectedIndex.clamp(0, entries.length - 1);

    return DialogShell(
      key: const Key('agent-command-palette-dialog'),
      title: 'Search & Commands',
      icon: Icons.search,
      maxWidth: 580,
      maxHeight: 520,
      footer: Text(
        '↑↓ navigate · Enter run · Esc close',
        style: TextStyle(fontSize: 12, color: colors.mutedForeground),
      ),
      child: Focus(
        onKeyEvent: (node, event) {
          if (event is! KeyDownEvent && event is! KeyRepeatEvent) {
            return KeyEventResult.ignored;
          }
          if (entries.isNotEmpty) {
            if (event.logicalKey == LogicalKeyboardKey.arrowDown) {
              setState(() => _selectedIndex = (activeIndex + 1) % entries.length);
              return KeyEventResult.handled;
            }
            if (event.logicalKey == LogicalKeyboardKey.arrowUp) {
              setState(
                () => _selectedIndex =
                    (activeIndex - 1 + entries.length) % entries.length,
              );
              return KeyEventResult.handled;
            }
            if (event.logicalKey == LogicalKeyboardKey.enter ||
                event.logicalKey == LogicalKeyboardKey.numpadEnter) {
              _activate(entries[activeIndex]);
              return KeyEventResult.handled;
            }
          }
          return KeyEventResult.ignored;
        },
        child: Column(
          children: [
            Padding(
              padding: const EdgeInsets.fromLTRB(
                AppSpacing.lg,
                AppSpacing.md,
                AppSpacing.lg,
                AppSpacing.md,
              ),
              child: SearchField(
                fieldKey: const Key('agent-command-palette-input'),
                controller: _queryCtrl,
                autofocus: true,
                hintText: 'Type a command or task name…',
                onChanged: (_) => setState(() => _selectedIndex = 0),
              ),
            ),
            const AppDivider(),
            Expanded(
              child: entries.isEmpty
                  ? Center(
                      child: Text(
                        'No matching commands or tasks.',
                        style: Theme.of(context).textTheme.bodySmall,
                      ),
                    )
                  : ListView(
                      padding: const EdgeInsets.all(AppSpacing.sm),
                      children: [
                        if (sessionEntries.isNotEmpty) ...[
                          const ModalNavGroupLabel(
                            label: 'TASKS',
                            first: true,
                          ),
                          for (var i = 0; i < sessionEntries.length; i++)
                            ListTile(
                              dense: true,
                              selected: i == activeIndex,
                              selectedTileColor: colors.sidebarAccent,
                              shape: RoundedRectangleBorder(
                                borderRadius: AppRadii.radiusMd,
                              ),
                              title: Text(
                                sessionEntries[i].title,
                                overflow: TextOverflow.ellipsis,
                                style: const TextStyle(fontSize: 13.5),
                              ),
                              trailing: Text(
                                sessionEntries[i].subtitle,
                                style: AppTypography.monoStyle(
                                  12,
                                  color: colors.mutedForeground,
                                ),
                              ),
                              onTap: () => _activate(entries[i]),
                            ),
                        ],
                        if (commands.isNotEmpty) ...[
                          const ModalNavGroupLabel(label: 'COMMANDS'),
                          for (var i = 0; i < commands.length; i++)
                            ListTile(
                              dense: true,
                              selected:
                                  (sessionEntries.length + i) == activeIndex,
                              selectedTileColor: colors.sidebarAccent,
                              shape: RoundedRectangleBorder(
                                borderRadius: AppRadii.radiusMd,
                              ),
                              title: Row(
                                children: [
                                  Text(
                                    commands[i].name,
                                    style: AppTypography.monoStyle(
                                      13,
                                      color: colors.foreground,
                                      fontWeight: FontWeight.w600,
                                    ),
                                  ),
                                  const SizedBox(width: 10),
                                  Expanded(
                                    child: Text(
                                      commands[i].description,
                                      overflow: TextOverflow.ellipsis,
                                      style: Theme.of(
                                        context,
                                      ).textTheme.bodySmall,
                                    ),
                                  ),
                                ],
                              ),
                              trailing: Text(
                                commands[i].group,
                                style: TextStyle(
                                  fontSize: 11.5,
                                  color: colors.mutedForeground,
                                ),
                              ),
                              onTap: () =>
                                  _activate(entries[sessionEntries.length + i]),
                            ),
                        ],
                      ],
                    ),
            ),
          ],
        ),
      ),
    );
  }
}

class WorkspaceSearchDialog extends StatefulWidget {
  const WorkspaceSearchDialog({
    super.key,
    required this.controller,
    required this.onInsertMention,
  });

  final AgentController controller;
  final ValueChanged<String> onInsertMention;

  @override
  State<WorkspaceSearchDialog> createState() => _WorkspaceSearchDialogState();
}

class _WorkspaceSearchDialogState extends State<WorkspaceSearchDialog> {
  final TextEditingController _queryCtrl = TextEditingController();
  String _mode = 'files';
  List<WorkspaceSearchMatch> _matches = const [];
  bool _searching = false;
  String? _error;

  @override
  void dispose() {
    _queryCtrl.dispose();
    super.dispose();
  }

  Future<void> _search() async {
    final q = _queryCtrl.text.trim();
    if (q.isEmpty) return;
    setState(() {
      _searching = true;
      _error = null;
    });
    try {
      final results = await widget.controller.searchWorkspace(_mode, q);
      if (!mounted) return;
      setState(() {
        _matches = results;
        _searching = false;
      });
    } catch (err) {
      if (!mounted) return;
      setState(() {
        _error = err.toString();
        _searching = false;
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return DialogShell(
      title: 'Search Workspace',
      icon: Icons.search,
      maxWidth: 660,
      maxHeight: 540,
      child: Column(
        children: [
          Padding(
            padding: const EdgeInsets.all(AppSpacing.md),
            child: LayoutBuilder(
              builder: (context, constraints) {
                final stacked = constraints.maxWidth < 460;
                final toggle = SegmentedControl<String>(
                  value: _mode,
                  onChanged: (next) {
                    setState(() => _mode = next);
                    unawaited(_search());
                  },
                  options: const [
                    SegmentOption(value: 'files', label: 'Files'),
                    SegmentOption(value: 'content', label: 'Content'),
                  ],
                );
                final field = SearchField(
                  controller: _queryCtrl,
                  autofocus: true,
                  hintText: 'Search workspace…',
                  onSubmitted: (_) => unawaited(_search()),
                );
                final button = FilledButton(
                  onPressed: _searching ? null : _search,
                  child: const Text('Search'),
                );
                if (stacked) {
                  return Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      toggle,
                      const SizedBox(height: AppSpacing.sm),
                      Row(
                        children: [
                          Expanded(child: field),
                          const SizedBox(width: AppSpacing.sm),
                          button,
                        ],
                      ),
                    ],
                  );
                }
                return Row(
                  children: [
                    toggle,
                    const SizedBox(width: AppSpacing.sm),
                    Expanded(child: field),
                    const SizedBox(width: AppSpacing.sm),
                    button,
                  ],
                );
              },
            ),
          ),
          const AppDivider(),
          if (_error != null)
            Padding(
              padding: const EdgeInsets.all(AppSpacing.md),
              child: AppBanner(
                tone: AppTone.destructive,
                message: _error!,
              ),
            ),
          Expanded(
            child: _searching
                ? const Center(child: CircularProgressIndicator())
                : _matches.isEmpty
                ? Center(
                    child: Text(
                      'No matches yet.',
                      style: Theme.of(context).textTheme.bodySmall,
                    ),
                  )
                : ListView.separated(
                    padding: const EdgeInsets.all(AppSpacing.sm),
                    itemCount: _matches.length,
                    separatorBuilder: (_, _) => const AppDivider(),
                    itemBuilder: (context, index) {
                      final m = _matches[index];
                      final loc = m.line != null ? '${m.path}:${m.line}' : m.path;
                      return ListTile(
                        dense: true,
                        shape: RoundedRectangleBorder(
                          borderRadius: AppRadii.radiusMd,
                        ),
                        title: Text(
                          loc,
                          style: AppTypography.monoStyle(
                            13,
                            color: colors.foreground,
                          ),
                        ),
                        subtitle: m.snippet.isNotEmpty
                            ? Text(
                                m.snippet,
                                maxLines: 2,
                                overflow: TextOverflow.ellipsis,
                                style: AppTypography.monoStyle(
                                  12,
                                  color: colors.mutedForeground,
                                ),
                              )
                            : null,
                        onTap: () {
                          Navigator.of(context).pop();
                          widget.onInsertMention('@${m.path} ');
                        },
                      );
                    },
                  ),
          ),
        ],
      ),
    );
  }
}

class McpServersDialog extends StatefulWidget {
  const McpServersDialog({super.key, required this.controller});

  final AgentController controller;

  @override
  State<McpServersDialog> createState() => _McpServersDialogState();
}

class _McpServersDialogState extends State<McpServersDialog> {
  final Map<String, String> _authorizeUrls = {};
  final Map<String, TextEditingController> _pasteCtrls = {};
  Timer? _oauthPollTimer;
  bool _pollingMcp = false;
  bool _busy = false;
  String? _error;

  @override
  void initState() {
    super.initState();
    widget.controller.addListener(_syncAuthorizedServers);
    unawaited(widget.controller.refreshMcpAuth());
  }

  @override
  void didUpdateWidget(covariant McpServersDialog oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.controller != widget.controller) {
      oldWidget.controller.removeListener(_syncAuthorizedServers);
      widget.controller.addListener(_syncAuthorizedServers);
      _syncAuthorizedServers();
    }
  }

  @override
  void dispose() {
    widget.controller.removeListener(_syncAuthorizedServers);
    _oauthPollTimer?.cancel();
    for (final c in _pasteCtrls.values) {
      c.dispose();
    }
    super.dispose();
  }

  void _ensureOAuthPollTimer() {
    if (_authorizeUrls.isEmpty || _oauthPollTimer != null) return;
    _oauthPollTimer = Timer.periodic(
      const Duration(seconds: 2),
      _pollMcpAuth,
    );
  }

  void _stopOAuthPollTimerIfIdle() {
    if (_authorizeUrls.isEmpty) {
      _oauthPollTimer?.cancel();
      _oauthPollTimer = null;
    }
  }

  Future<void> _pollMcpAuth(Timer timer) async {
    if (!mounted || _authorizeUrls.isEmpty) {
      timer.cancel();
      _oauthPollTimer = null;
      return;
    }
    if (_pollingMcp || _busy) return;
    _pollingMcp = true;
    try {
      await widget.controller.refreshMcpAuth();
    } finally {
      _pollingMcp = false;
    }
  }

  void _syncAuthorizedServers() {
    if (_authorizeUrls.isEmpty) {
      _stopOAuthPollTimerIfIdle();
      return;
    }
    final servers = widget.controller.hostInfo?.mcpServers ?? const [];
    final connected = {
      for (final srv in servers)
        if (srv.status.toLowerCase() == 'connected') srv.name,
    };
    final done = _authorizeUrls.keys.where(connected.contains).toList();
    if (done.isEmpty) return;
    for (final name in done) {
      _authorizeUrls.remove(name);
      _pasteCtrls[name]?.clear();
    }
    _stopOAuthPollTimerIfIdle();
    if (mounted) setState(() {});
  }

  void _dismissAuthorize(String server) {
    _authorizeUrls.remove(server);
    _pasteCtrls[server]?.clear();
    _stopOAuthPollTimerIfIdle();
    if (mounted) setState(() {});
  }

  Future<void> _authorize(String server) async {
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      final url = await widget.controller.startMcpOAuth(server);
      if (!mounted) return;
      setState(() => _authorizeUrls[server] = url);
      _ensureOAuthPollTimer();
      final uri = Uri.tryParse(url);
      if (uri != null) {
        unawaited(launchUrl(uri, mode: LaunchMode.externalApplication));
      }
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _confirmTrustProject() async {
    final confirmed = await showConfirmDialog(
      context,
      title: 'Trust project MCP servers?',
      message:
          'This trusts project-scoped MCP server definitions in this workspace and allows them to run.',
      confirmLabel: 'Trust project',
      confirmKey: const Key('confirm-mcp-trust-button'),
    );
    if (!confirmed || !mounted) return;
    await widget.controller.runHostAction('/mcp trust');
  }

  Future<void> _completeOAuth(String server, TextEditingController ctrl) async {
    final input = ctrl.text.trim();
    if (input.isEmpty) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      await widget.controller.completeMcpOAuth(server, input);
      if (!mounted) return;
      _dismissAuthorize(server);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _copyAuthUrl(String url) async {
    await Clipboard.setData(ClipboardData(text: url));
    if (!mounted) return;
    ScaffoldMessenger.of(context).showSnackBar(
      const SnackBar(content: Text('Copied authorize URL.')),
    );
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return ListenableBuilder(
      listenable: widget.controller,
      builder: (context, _) {
        final servers = widget.controller.hostInfo?.mcpServers ?? const [];
        return DialogShell(
          title: 'MCP Servers',
          icon: Icons.electrical_services_outlined,
          maxWidth: 660,
          maxHeight: 540,
          trailing: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              OutlinedButton(
                style: AppButtonStyles.compactOutlined(context),
                onPressed: _busy ? null : _confirmTrustProject,
                child: const Text('Trust project'),
              ),
              const SizedBox(width: 6),
              OutlinedButton(
                style: AppButtonStyles.compactOutlined(context),
                onPressed: _busy
                    ? null
                    : () => widget.controller.runHostAction('/mcp reload'),
                child: const Text('Reload'),
              ),
            ],
          ),
          child: Column(
            children: [
              if (_error != null)
                Padding(
                  padding: const EdgeInsets.fromLTRB(
                    AppSpacing.md,
                    AppSpacing.md,
                    AppSpacing.md,
                    0,
                  ),
                  child: AppBanner(
                    tone: AppTone.destructive,
                    message: _error!,
                    selectable: true,
                  ),
                ),
              Expanded(
                child: servers.isEmpty
                    ? Center(
                        child: Text(
                          'No MCP servers configured.',
                          style: Theme.of(context).textTheme.bodySmall,
                        ),
                      )
                    : ListView.separated(
                        padding: const EdgeInsets.all(AppSpacing.md),
                        itemCount: servers.length,
                        separatorBuilder: (_, _) => const SizedBox(height: 8),
                        itemBuilder: (context, index) {
                          final srv = servers[index];
                          final statusLower = srv.status.toLowerCase();
                          final needsAuth =
                              statusLower == 'needsauth' ||
                              statusLower == 'needs auth' ||
                              statusLower == 'expired';
                          final authUrl = _authorizeUrls[srv.name];
                          final pasteCtrl = _pasteCtrls.putIfAbsent(
                            srv.name,
                            () => TextEditingController(),
                          );
                          return Container(
                            padding: const EdgeInsets.all(AppSpacing.md),
                            decoration: BoxDecoration(
                              color: colors.card,
                              borderRadius: AppRadii.radiusMd,
                            ),
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: [
                                Row(
                                  children: [
                                    Expanded(
                                      child: Text(
                                        srv.name,
                                        maxLines: 1,
                                        overflow: TextOverflow.ellipsis,
                                        style: const TextStyle(
                                          fontSize: 14,
                                          fontWeight: FontWeight.w600,
                                        ),
                                      ),
                                    ),
                                    const SizedBox(width: 8),
                                    StatusBadge(
                                      label: srv.status.isEmpty
                                          ? (srv.enabled
                                                ? 'configured'
                                                : 'disabled')
                                          : srv.status,
                                      tone: statusLower == 'connected'
                                          ? AppTone.success
                                          : (statusLower.contains('fail') ||
                                                statusLower.contains('err'))
                                          ? AppTone.destructive
                                          : needsAuth ||
                                                statusLower.contains('trust')
                                          ? AppTone.warning
                                          : AppTone.neutral,
                                    ),
                                  ],
                                ),
                                const SizedBox(height: 4),
                                Text(
                                  '${srv.kind} · ${srv.tools.length} tools'
                                  '${srv.detail != null ? " · ${srv.detail}" : ""}',
                                  style: Theme.of(context).textTheme.bodySmall,
                                ),
                                if (needsAuth) ...[
                                  const SizedBox(height: 8),
                                  FilledButton(
                                    style: AppButtonStyles.compactFilled(
                                      context,
                                    ),
                                    onPressed: _busy
                                        ? null
                                        : () => _authorize(srv.name),
                                    child: const Text('Authorize'),
                                  ),
                                ],
                                if (authUrl != null) ...[
                                  const SizedBox(height: 8),
                                  Container(
                                    padding: const EdgeInsets.all(8),
                                    decoration: BoxDecoration(
                                      color: colors.background,
                                      borderRadius: AppRadii.radiusSm,
                                      border: Border.all(
                                        color: colors.hairline,
                                      ),
                                    ),
                                    child: Row(
                                      children: [
                                        Expanded(
                                          child: SelectableText(
                                            authUrl,
                                            style: AppTypography.monoStyle(
                                              11.5,
                                              color: colors.mutedForeground,
                                            ),
                                          ),
                                        ),
                                        IconButton(
                                          tooltip: 'Copy URL',
                                          onPressed: () =>
                                              unawaited(_copyAuthUrl(authUrl)),
                                          icon: const Icon(
                                            Icons.copy,
                                            size: 14,
                                          ),
                                          constraints:
                                              const BoxConstraints.tightFor(
                                            width: 26,
                                            height: 26,
                                          ),
                                          padding: EdgeInsets.zero,
                                        ),
                                        IconButton(
                                          tooltip: 'Open in browser',
                                          onPressed: () {
                                            final uri = Uri.tryParse(authUrl);
                                            if (uri != null) {
                                              unawaited(
                                                launchUrl(
                                                  uri,
                                                  mode: LaunchMode
                                                      .externalApplication,
                                                ),
                                              );
                                            }
                                          },
                                          icon: const Icon(
                                            Icons.open_in_new,
                                            size: 14,
                                          ),
                                          constraints:
                                              const BoxConstraints.tightFor(
                                            width: 26,
                                            height: 26,
                                          ),
                                          padding: EdgeInsets.zero,
                                        ),
                                        IconButton(
                                          tooltip: 'Dismiss',
                                          onPressed: () =>
                                              _dismissAuthorize(srv.name),
                                          icon: const Icon(
                                            Icons.close,
                                            size: 14,
                                          ),
                                          constraints:
                                              const BoxConstraints.tightFor(
                                            width: 26,
                                            height: 26,
                                          ),
                                          padding: EdgeInsets.zero,
                                        ),
                                      ],
                                    ),
                                  ),
                                  const SizedBox(height: 8),
                                  Row(
                                    children: [
                                      Expanded(
                                        child: TextField(
                                          controller: pasteCtrl,
                                          enabled: !_busy,
                                          decoration: const InputDecoration(
                                            hintText:
                                                'Paste OAuth callback URL…',
                                          ),
                                        ),
                                      ),
                                      const SizedBox(width: 8),
                                      FilledButton(
                                        style: AppButtonStyles.compactFilled(
                                          context,
                                        ),
                                        onPressed: _busy
                                            ? null
                                            : () => unawaited(
                                                _completeOAuth(
                                                  srv.name,
                                                  pasteCtrl,
                                                ),
                                              ),
                                        child: const Text('Complete'),
                                      ),
                                    ],
                                  ),
                                ],
                              ],
                            ),
                          );
                        },
                      ),
              ),
            ],
          ),
        );
      },
    );
  }
}
