import 'dart:async';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:path/path.dart' as p;

import '../../../api/protocol_models.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/widgets/empty_state.dart';
import '../../../ui/widgets/form_dialog.dart';
import '../../../ui/widgets/popup_menu.dart';
import '../../../ui/widgets/rail_chrome.dart';
import '../../../ui/widgets/rail_session_summary.dart';
import '../hub_controller.dart';
import '../hub_dialogs.dart';
import '../hub_inline_cards.dart';

class HubInspectorSessionsTab extends StatelessWidget {
  const HubInspectorSessionsTab({
    super.key,
    required this.controller,
    required this.agent,
  });

  final HubController controller;
  final HubAgent agent;

  bool _hasPendingAttention(String sessionId) {
    return controller.allInboxItems.any((i) => i.sessionId == sessionId) ||
        controller.allPermissionRequests.any((r) => r.sessionId == sessionId) ||
        controller.allEnvRequests.any((r) => r.sessionId == sessionId);
  }

  Future<void> _compactSession(
    BuildContext context,
    String sessionId,
    String title,
  ) async {
    final focus = await showTextPromptDialog(
      context,
      title: 'Compact context',
      message: 'Summarize older messages in "$title" to free context space.',
      label: 'Focus (optional)',
      hintText: 'Preserve decisions, API names, or follow-ups…',
      confirmLabel: 'Compact',
      confirmKey: const Key('confirm-compact-thread-button'),
      icon: Icons.compress_outlined,
    );
    if (focus != null) {
      await controller.compactThread(
        sessionId,
        focus: focus.isEmpty ? null : focus,
      );
    }
  }

  Future<void> _removeSession(
    BuildContext context,
    HubThreadSummary thread,
    String title,
  ) async {
    final wt = agent.workerType?.trim() ?? '';
    final choice = await showHubRemoveSessionDialog(
      context,
      title: title,
      isWorker: !agent.isOrchestrator,
      workerRoleLabel: friendlyWorkerRole(wt),
      workerScope: (!agent.isOrchestrator && wt.isNotEmpty)
          ? 'worker_type:$wt'
          : null,
    );
    if (choice == null) return;
    if (choice.action == HubRemoveSessionAction.summarizeAndDelete) {
      await controller.summarizeAndDeleteThread(
        thread.sessionId,
        focus: choice.focus,
        scope: choice.scope,
      );
    } else {
      await controller.deleteThreadInWorkspace(
        agent.workspace,
        thread.sessionId,
      );
    }
  }

  @override
  Widget build(BuildContext context) {
    final sessions = controller.threadsForAgent(agent.id);
    final activeSid = controller.activeSessionId;

    final headerRow = Padding(
      padding: const EdgeInsets.fromLTRB(
        AppSpacing.md,
        AppSpacing.md,
        AppSpacing.md,
        0,
      ),
      child: Row(
        children: [
          Expanded(
            child: Text(
              'Sessions (${sessions.length})',
              style: const TextStyle(
                fontSize: 13.5,
                fontWeight: FontWeight.w600,
              ),
            ),
          ),
          if (!agent.isTerminated)
            FilledButton.icon(
              key: const Key('inspector-new-session-button'),
              style: AppButtonStyles.compactFilled(context),
              onPressed: () => unawaited(
                controller.createNewChat(
                  workspace: agent.workspace,
                  agentId: agent.id,
                ),
              ),
              icon: const Icon(Icons.add, size: 14),
              label: const Text('New session'),
            ),
        ],
      ),
    );

    if (sessions.isEmpty) {
      return Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          headerRow,
          Expanded(
            child: SidebarEmptyState(
              icon: Icons.chat_bubble_outline,
              title: 'No sessions yet',
              description: agent.isTerminated
                  ? 'No saved sessions for this helper.'
                  : 'Start a session to begin chatting.',
            ),
          ),
        ],
      );
    }

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        headerRow,
        const SizedBox(height: AppSpacing.sm),
        Expanded(
          child: ListView(
            padding: const EdgeInsets.fromLTRB(
              AppSpacing.md,
              0,
              AppSpacing.md,
              AppSpacing.md,
            ),
            children: [
              for (var i = 0; i < sessions.length; i++)
                Builder(
                  builder: (context) {
                    final thread = sessions[i];
                    final title = formatRailSessionTitle(
                      thread.title,
                      fallback: 'New chat',
                    );
                    final displayTitle = thread.isInternalOps
                        ? '$title · Ops'
                        : title;
                    final isSelected = thread.sessionId == activeSid;
                    final isWorking = controller.isSessionRunning(
                      thread.sessionId,
                    );
                    final hasAttention = _hasPendingAttention(thread.sessionId);
                    final summaryStatus = isWorking
                        ? RailSessionStatus.working
                        : (hasAttention
                              ? RailSessionStatus.attention
                              : RailSessionStatus.idle);
                    return RailSessionRow(
                      title: displayTitle,
                      selected: isSelected,
                      updatedAtMs: thread.updatedAtMs,
                      isWorking: isWorking,
                      workingIndicatorKey: Key(
                        'inspector-thread-loading-${thread.sessionId}',
                      ),
                      hasPendingAttention: hasAttention,
                      indent: 0,
                      bottomSpacing: 2,
                      summary: RailSessionSummary(
                        id: thread.sessionId,
                        title: displayTitle,
                        modeLabel: 'Hub',
                        status: summaryStatus,
                        workspaceLabel: agent.workspace.isEmpty
                            ? null
                            : p.basename(agent.workspace),
                        workspacePath: agent.workspace.isEmpty
                            ? null
                            : agent.workspace,
                        contextLabel: agent.name,
                        roleLabel: thread.isInternalOps ? 'Internal Ops' : null,
                        model: thread.model,
                        provider: thread.provider,
                        approvalMode: thread.approvalMode,
                        createdAtMs: thread.createdAtMs,
                        updatedAtMs: thread.updatedAtMs,
                      ),
                      onTap: () => unawaited(
                        controller.selectWorkspaceThread(
                          agent.workspace,
                          thread.sessionId,
                          agentId: agent.id,
                        ),
                      ),
                      menuKey: Key('inspector-thread-menu-${thread.sessionId}'),
                      menuTooltip: 'Chat actions',
                      onMenuSelected: (choice) {
                        switch (choice) {
                          case 'open':
                            unawaited(
                              controller.selectWorkspaceThread(
                                agent.workspace,
                                thread.sessionId,
                                agentId: agent.id,
                              ),
                            );
                          case 'compact':
                            unawaited(
                              _compactSession(context, thread.sessionId, title),
                            );
                          case 'copy_id':
                            unawaited(
                              Clipboard.setData(
                                ClipboardData(text: thread.sessionId),
                              ),
                            );
                          case 'remove':
                            unawaited(_removeSession(context, thread, title));
                        }
                      },
                      menuItems: const [
                        MenuItem(value: 'open', label: 'Open chat'),
                        MenuItem(value: 'compact', label: 'Compact context…'),
                        MenuItem(value: 'copy_id', label: 'Copy chat ID'),
                        MenuItem(
                          value: 'remove',
                          label: 'Delete or summarize…',
                          destructive: true,
                          dividerBefore: true,
                        ),
                      ],
                      deleteKey: Key(
                        'inspector-delete-thread-${thread.sessionId}',
                      ),
                      deleteTooltip: 'Delete conversation',
                      onDelete: () =>
                          unawaited(_removeSession(context, thread, title)),
                    );
                  },
                ),
            ],
          ),
        ),
      ],
    );
  }
}
