import 'dart:async';

import 'package:material_ui/material_ui.dart';
import 'package:url_launcher/url_launcher.dart';

import '../../api/protocol_models.dart';
import '../../theme/app_theme.dart';
import '../../ui/shared/mcp_dialogs.dart';
import '../../ui/shared/oauth_completion_card.dart';
import '../../ui/widgets/app_banner.dart';
import '../../ui/widgets/command_palette_dialog.dart';
import '../../ui/widgets/confirm_dialog.dart';
import '../../ui/widgets/app_divider.dart';
import '../../ui/widgets/search_field.dart';
import '../../ui/widgets/segmented_control.dart';
import '../../ui/widgets/shells.dart';
import '../../ui/widgets/status_badge.dart';
import 'agent_controller.dart';

class CommandPaletteDialog extends StatelessWidget {
  const CommandPaletteDialog({
    super.key,
    required this.controller,
    required this.onRunCommand,
  });

  final AgentController controller;
  final ValueChanged<CommandItem> onRunCommand;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final seenSessionIds = <String>{};
    final entries = <PaletteEntry<Object>>[];
    for (final s in controller.sessions) {
      if (s.transient) continue;
      final title = (s.title?.trim().isNotEmpty ?? false)
          ? s.title!.trim()
          : s.id;
      seenSessionIds.add(s.id);
      entries.add(
        PaletteEntry<Object>(
          group: 'TASKS',
          label: title,
          subtitle: s.id,
          trailing: s.model,
          icon: Icons.chat_bubble_outline,
          value: s.id,
        ),
      );
    }
    for (final h in controller.history) {
      if (seenSessionIds.contains(h.id)) continue;
      final title = (h.title?.trim().isNotEmpty ?? false)
          ? h.title!.trim()
          : h.id;
      seenSessionIds.add(h.id);
      entries.add(
        PaletteEntry<Object>(
          group: 'TASKS',
          label: title,
          subtitle: h.id,
          trailing: 'History',
          icon: Icons.history,
          value: h.id,
        ),
      );
    }
    for (final c in controller.commands) {
      entries.add(
        PaletteEntry<Object>(
          group: 'COMMANDS',
          label: c.name,
          subtitle: c.description,
          trailing: c.group,
          icon: Icons.terminal,
          value: c,
        ),
      );
    }

    return GroupedSearchPaletteDialog<Object>(
      dialogKey: const Key('agent-command-palette-dialog'),
      searchKey: const Key('agent-command-palette-input'),
      title: 'Search & Commands',
      searchHint: 'Type a command or task name…',
      emptyTitle: 'No matching commands or tasks.',
      maxWidth: 580,
      maxHeight: 520,
      footer: Text(
        '↑↓ navigate · Enter run · Esc close',
        style: TextStyle(fontSize: 13.0, color: colors.mutedForeground),
      ),
      entries: entries,
      onSelected: (value) {
        if (value is String) {
          unawaited(controller.selectSession(value));
        } else if (value is CommandItem) {
          onRunCommand(value);
        }
      },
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
              child: AppBanner(tone: AppTone.destructive, message: _error!),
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
                      final loc = m.line != null
                          ? '${m.path}:${m.line}'
                          : m.path;
                      return ListTile(
                        dense: true,
                        shape: RoundedRectangleBorder(
                          borderRadius: AppRadii.radiusMd,
                        ),
                        title: Text(
                          loc,
                          style: AppTypography.monoStyle(
                            13.5,
                            color: colors.foreground,
                          ),
                        ),
                        subtitle: m.snippet.isNotEmpty
                            ? Text(
                                m.snippet,
                                maxLines: 2,
                                overflow: TextOverflow.ellipsis,
                                style: AppTypography.monoStyle(
                                  13.0,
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
    super.dispose();
  }

  void _ensureOAuthPollTimer() {
    if (_authorizeUrls.isEmpty || _oauthPollTimer != null) return;
    _oauthPollTimer = Timer.periodic(const Duration(seconds: 2), _pollMcpAuth);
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
    }
    _stopOAuthPollTimerIfIdle();
    if (mounted) setState(() {});
  }

  void _dismissAuthorize(String server) {
    _authorizeUrls.remove(server);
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
      message: 'This trusts project-scoped MCP server definitions in this workspace and allows them to run.',
      confirmLabel: 'Trust project',
      confirmKey: const Key('confirm-mcp-trust-button'),
    );
    if (!confirmed || !mounted) return;
    await widget.controller.runHostAction('/mcp trust');
  }

  Future<void> _clearAuth(String server) async {
    final confirmed = await showConfirmDialog(
      context,
      title: 'Clear MCP auth?',
      message:
          'Remove saved credentials for "$server". You will need to reauthorize if the server requires authentication.',
      confirmLabel: 'Clear auth',
      destructive: true,
    );
    if (!confirmed || !mounted) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      await widget.controller.clearMcpAuth(server);
      if (!mounted) return;
      _dismissAuthorize(server);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _completeOAuth(String server, String rawInput) async {
    final input = rawInput.trim();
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
                          final needsAuth = isMcpUnauthorizedStatus(srv.status);
                          final authUrl = _authorizeUrls[srv.name];
                          return Container(
                            padding: const EdgeInsets.all(AppSpacing.md),
                            decoration: BoxDecoration(
                              color: colors.card,
                              borderRadius: AppRadii.radiusLg,
                              border: Border.all(color: colors.border),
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
                                                ? 'Configured'
                                                : 'Disabled')
                                          : mcpStatusLabel(srv.status),
                                      tone: mcpStatusTone(
                                        srv.status.isEmpty
                                            ? (srv.enabled
                                                  ? 'configured'
                                                  : 'disabled')
                                            : srv.status,
                                      ),
                                    ),
                                  ],
                                ),
                                const SizedBox(height: 4),
                                Text(
                                  '${srv.kind} · ${srv.tools.length} tools'
                                  '${srv.detail != null ? " · ${srv.detail}" : ""}',
                                  style: Theme.of(context).textTheme.bodySmall,
                                ),
                                if (needsAuth ||
                                    srv.kind.toLowerCase() != 'stdio') ...[
                                  const SizedBox(height: 8),
                                  Wrap(
                                    spacing: 8,
                                    runSpacing: 6,
                                    children: [
                                      if (needsAuth)
                                        FilledButton(
                                          style: AppButtonStyles.compactFilled(
                                            context,
                                          ),
                                          onPressed: _busy
                                              ? null
                                              : () => _authorize(srv.name),
                                          child: Text(
                                            statusLower.contains('401') ||
                                                    (srv.detail
                                                            ?.toLowerCase()
                                                            .contains('401') ??
                                                        false)
                                                ? 'Reauthorize'
                                                : 'Authorize',
                                          ),
                                        ),
                                      if (srv.kind.toLowerCase() != 'stdio')
                                        OutlinedButton(
                                          style:
                                              AppButtonStyles.compactOutlined(
                                                context,
                                              ),
                                          onPressed: _busy
                                              ? null
                                              : () => _clearAuth(srv.name),
                                          child: const Text('Clear auth'),
                                        ),
                                    ],
                                  ),
                                ],
                                if (authUrl != null) ...[
                                  const SizedBox(height: 8),
                                  OAuthCompletionCard(
                                    authorizeUrl: authUrl,
                                    busy: _busy,
                                    hintText: 'Paste OAuth callback URL…',
                                    onComplete: (val) =>
                                        _completeOAuth(srv.name, val),
                                    onCancel: () => _dismissAuthorize(srv.name),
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
