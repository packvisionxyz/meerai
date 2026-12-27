import 'dart:async';

import 'package:material_ui/material_ui.dart';
import 'package:path/path.dart' as p;

import '../../api/protocol_models.dart';
import '../../bridge/rust_bridge.dart';
import '../../theme/app_theme.dart';
import '../../ui/widgets/app_icons.dart';
import '../../ui/widgets/approval_mode_menu.dart';
import '../../ui/widgets/brand_mark.dart';
import '../../ui/widgets/chat_commands.dart';
import '../../ui/widgets/chat_composer_binding.dart';
import '../../ui/widgets/chat_section.dart';
import '../../ui/widgets/composer.dart';
import '../../ui/widgets/composer_model_indicator.dart';
import '../../ui/widgets/empty_state.dart';
import '../../ui/widgets/markdown_view.dart';
import '../../ui/widgets/starter_prompts.dart';
import '../../ui/widgets/status_badge.dart';
import '../../ui/widgets/tap_surface.dart';
import '../../ui/widgets/workbench_header.dart';
import 'agent_controller.dart';
import 'agent_drawer_panel.dart';
import 'agent_transcript_cards.dart';

const List<StarterPrompt> agentStarterPrompts = [
  StarterPrompt(
    icon: Icons.account_tree_outlined,
    title: 'Explore this repository',
    prompt:
        'Summarize the architecture, key crates/packages, and test commands in this repository.',
  ),
  StarterPrompt(
    icon: Icons.rate_review_outlined,
    title: 'Review recent changes',
    prompt:
        'Inspect git status and diff, then flag any bugs, regressions, or missing tests.',
  ),
  StarterPrompt(
    icon: Icons.bug_report_outlined,
    title: 'Fix a failing test',
    prompt:
        'Run the relevant tests, diagnose any failure, and propose the smallest fix.',
  ),
];

class AgentCanvasActions {
  const AgentCanvasActions({
    required this.onKeyEvent,
    required this.onSend,
    required this.onApplyStarter,
    required this.onTranscriptFileTap,
    required this.onConfirmRewindTurn,
    required this.onOpenTab,
    required this.onOpenModelPicker,
    required this.onShowFolderPicker,
    required this.onOpenDiagnose,
    required this.onAttachImages,
    required this.onAttachFile,
    required this.onAttachFolder,
    required this.onSearchFiles,
    required this.onEditQueuedPrompt,
    this.onRemoveAttachment,
  });

  final KeyEventResult Function(FocusNode, KeyEvent) onKeyEvent;
  final VoidCallback onSend;
  final ValueChanged<StarterPrompt> onApplyStarter;
  final FileLinkCallback onTranscriptFileTap;
  final ValueChanged<String> onConfirmRewindTurn;
  final ValueChanged<AgentDrawerTab> onOpenTab;
  final VoidCallback onOpenModelPicker;
  final VoidCallback onShowFolderPicker;
  final VoidCallback onOpenDiagnose;
  final VoidCallback onAttachImages;
  final VoidCallback onAttachFile;
  final VoidCallback onAttachFolder;
  final VoidCallback onSearchFiles;
  final ValueChanged<int> onEditQueuedPrompt;
  final ValueChanged<String>? onRemoveAttachment;
}

class AgentChatCanvas extends StatelessWidget {
  const AgentChatCanvas({
    super.key,
    required this.agent,
    required this.ready,
    this.bridge,
    required this.composer,
    required this.actions,
  });

  final AgentController agent;
  final bool ready;
  final MeeraiRustBridge? bridge;
  final ChatComposerBinding composer;
  final AgentCanvasActions actions;

  Widget _buildTimeline(BuildContext context) {
    final colors = AppColors.of(context);
    final session = agent.activeSession;
    final entries = agent.isClearedView
        ? const <AgentTranscriptEntry>[]
        : (session?.entries ?? const <AgentTranscriptEntry>[]);
    final approvals = session?.pendingApprovals ?? const [];
    final questions = session?.pendingQuestions ?? const [];
    final streaming = session?.streamingText ?? '';
    final streamingReasoning = session?.streamingReasoning ?? '';
    final isStreaming =
        streaming.isNotEmpty ||
        streamingReasoning.isNotEmpty ||
        agent.isRunning;
    final activeSid = agent.activeSessionId;

    return ChatTranscriptView(
      restoreKey: 'agent:${activeSid ?? "session"}',
      scrollController: composer.scrollController,
      foldCache: composer.foldCache,
      source: ChatTimelineSource.fromAgent(
        scopeKey: '$activeSid',
        entries: entries,
      ),
      isEmpty: entries.isEmpty &&
          approvals.isEmpty &&
          questions.isEmpty &&
          !isStreaming,
      emptyState: EmptyState(
        customIcon: const BrandMark(size: 46, subtle: true),
        title: 'What should we build today?',
        maxWidth: 740,
        footer: StarterPromptList(
          prompts: agentStarterPrompts,
          onSelected: actions.onApplyStarter,
        ),
      ),
      streaming: ChatStreamingState(
        active: isStreaming,
        text: streaming,
        reasoning: streamingReasoning,
        activeTool: session?.summary.activeTool,
      ),
      workspaceRoot: agent.workspaceRoot,
      bridge: bridge,
      onOpenFile: actions.onTranscriptFileTap,
      assistantCopyKeyBuilder: (entry) => Key('copy-assistant-${entry.id}'),
      promptActionsBuilder: (entry) {
        final turnId = entry.turnId;
        if (turnId == null || turnId.isEmpty) return const [];
        return [
          IconButton(
            key: Key('rewind-turn-$turnId'),
            tooltip: 'Rewind to this turn',
            onPressed: () => actions.onConfirmRewindTurn(turnId),
            icon: Icon(Icons.undo, size: 14, color: colors.mutedForeground),
            constraints: const BoxConstraints.tightFor(width: 24, height: 24),
            padding: EdgeInsets.zero,
          ),
        ];
      },
      assistantActionsBuilder: (entry, turnId) {
        if (activeSid == null || entry.text.trim().isEmpty) return const [];
        return [
          IconButton(
            key: Key('fork-assistant-${entry.id}'),
            tooltip: 'Fork from this message',
            onPressed: () =>
                unawaited(agent.forkSession(activeSid, turnId: turnId)),
            icon: Icon(
              Icons.call_split,
              size: 13.5,
              color: colors.mutedForeground,
            ),
            constraints: const BoxConstraints.tightFor(width: 24, height: 24),
            padding: EdgeInsets.zero,
          ),
        ];
      },
      trailingItems: [
        for (final req in approvals)
          Padding(
            key: ValueKey('approval-${req.requestId}'),
            padding: const EdgeInsets.only(bottom: AppSpacing.sm),
            child: AgentApprovalCard(request: req, controller: agent),
          ),
        for (final req in questions)
          Padding(
            key: ValueKey('question-${req.requestId}'),
            padding: const EdgeInsets.only(bottom: AppSpacing.sm),
            child: AgentQuestionCard(request: req, controller: agent),
          ),
        if (agent.fileChanges.isNotEmpty)
          Padding(
            key: const ValueKey('chat-changed-files-summary'),
            padding: const EdgeInsets.only(bottom: AppSpacing.lg),
            child: ChangedFilesSummaryBar(
              controller: agent,
              onReview: () => actions.onOpenTab(AgentDrawerTab.diff),
            ),
          ),
      ],
    );
  }

  Widget _buildComposer(BuildContext context) {
    final summary = agent.activeSession?.summary;
    final root = agent.activeSession != null ? agent.workspaceRoot : '';
    final repoLabel = root.isEmpty ? 'Select folder' : p.basename(root);
    final branch = agent.hostInfo?.gitBranch?.trim();

    return ValueListenableBuilder<ChatAutocompleteState>(
      valueListenable: composer.autocomplete,
      builder: (context, _, _) => Composer(
        controller: composer.textController,
        focusNode: composer.focusNode,
        inputKey: const Key('agent-composer-input'),
        sendButtonKey: const Key('agent-send-button'),
        stopButtonKey: const Key('agent-stop-button'),
        hintText: 'Ask anything, @ to mention, / for commands, ! for shell',
        enabled: true,
        sendEnabled: ready,
        isRunning: agent.isRunning,
        isSending: agent.sending,
        allowQueueWhileRunning: true,
        onSend: actions.onSend,
        onStop: () => unawaited(agent.cancelActive()),
        queue: ComposerQueueConfig(
          prompts: agent.queuedPrompts,
          onSteer: (i) => unawaited(agent.steerQueued(i)),
          onEdit: actions.onEditQueuedPrompt,
          onRemove: agent.removeQueuedPrompt,
        ),
        attachments: ComposerAttachmentsConfig(
          items: composer.attachments,
          onAttachImage: ready ? actions.onAttachImages : null,
          onAttachFile: ready ? actions.onAttachFile : null,
          onAttachFolder: ready ? actions.onAttachFolder : null,
          onSearchFiles: ready ? actions.onSearchFiles : null,
          onRemove: actions.onRemoveAttachment ?? agent.removeAttachment,
        ),
        autocomplete: composer.autocomplete.configFor(composer.textController),
        diagnostics: ComposerDiagnosticsConfig(
          contextBreakdown: agent.contextBreakdown,
          metrics: agent.activeSession?.metrics,
          onOpenDiagnose: ready ? actions.onOpenDiagnose : null,
        ),
        maxWidth: 760,
        headerBar: SingleChildScrollView(
          scrollDirection: Axis.horizontal,
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              ComposerHeaderAction(
                icon: Icons.folder_outlined,
                label: repoLabel,
                tooltip: root.isNotEmpty ? root : 'Select workspace folder',
                onTap: ready ? actions.onShowFolderPicker : null,
              ),
              if (branch != null && branch.isNotEmpty) ...[
                const SizedBox(width: 8),
                Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    BranchIcon(
                      size: 12.5,
                      color: AppColors.of(context).mutedForeground,
                    ),
                    const SizedBox(width: 4),
                    Text(
                      branch,
                      style: AppTypography.monoStyle(
                        12.5,
                        color: AppColors.of(context).mutedForeground,
                        height: 1.2,
                      ),
                    ),
                  ],
                ),
              ],
            ],
          ),
        ),
        leadingControls: [
          ComposerModelChip(
            key: const Key('agent-composer-model-button'),
            catalog: agent.providersCatalog,
            providerId: summary?.provider,
            modelId: summary?.model,
            backendType: summary?.backendType,
            acpPreset: summary?.acpPreset,
            label: summary?.model?.isNotEmpty == true
                ? summary!.model!
                : (agent.providersCatalog?.defaultModel?.isNotEmpty == true
                      ? agent.providersCatalog!.defaultModel!
                      : 'Select model'),
            fallbackTooltip: summary?.backendType == 'acp'
                ? 'External ACP agent manages its own model'
                : null,
            onTap: ready && summary?.backendType != 'acp'
                ? actions.onOpenModelPicker
                : null,
          ),
        ],
        trailingControls: [
          ApprovalModeMenu(
            menuKey: const Key('agent-approval-mode-menu'),
            currentMode: summary?.approvalMode ?? 'ask',
            enabled: ready,
            onSelected: (next) => unawaited(agent.setMode(next)),
          ),
        ],
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final root = agent.workspaceRoot;
    final hasWorkspace = root.isNotEmpty || agent.activeSession != null;
    final branch = agent.hostInfo?.gitBranch?.trim();

    return ChatSection(
      onKeyEvent: actions.onKeyEvent,
      header: hasWorkspace
          ? WorkbenchHeader(
              height: 40,
              showBottomBorder: true,
              leading: const SizedBox.shrink(),
              center: Tooltip(
                message: root,
                child: Row(
                  children: [
                    Flexible(
                      child: Text(
                        root.isNotEmpty ? p.basename(root) : 'Agent',
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(
                          fontSize: 13.5,
                          fontWeight: FontWeight.w600,
                          color: colors.foregroundStrong,
                        ),
                      ),
                    ),
                    if (branch != null && branch.isNotEmpty) ...[
                      const SizedBox(width: 8),
                      StatusBadge(label: branch),
                    ],
                  ],
                ),
              ),
              trailing: [
                HeaderIconButton(
                  key: const Key('agent-header-files-btn'),
                  tooltip: 'Files',
                  icon: Icons.folder_outlined,
                  onPressed: ready
                      ? () => actions.onOpenTab(AgentDrawerTab.files)
                      : null,
                ),
                HeaderIconButton(
                  key: const Key('agent-header-changes-btn'),
                  tooltip: 'Changes',
                  icon: Icons.difference_outlined,
                  onPressed: ready
                      ? () => actions.onOpenTab(AgentDrawerTab.diff)
                      : null,
                ),
                HeaderIconButton(
                  key: const Key('agent-header-terminal-btn'),
                  tooltip: 'Terminal',
                  icon: Icons.terminal,
                  onPressed: ready
                      ? () => actions.onOpenTab(AgentDrawerTab.terminal)
                      : null,
                ),
              ],
            )
          : null,
      banners: [
        if (agent.error != null)
          NoticeBanner(
            message: agent.error!,
            tone: AppTone.destructive,
            onDismiss: agent.dismissError,
          ),
        if (agent.notice != null)
          NoticeBanner(
            message: agent.notice!,
            tone: AppTone.success,
            scrollable: true,
            onDismiss: agent.dismissNotice,
          ),
      ],
      transcript: _buildTimeline(context),
      composer: _buildComposer(context),
    );
  }
}

class ChangedFilesSummaryBar extends StatelessWidget {
  const ChangedFilesSummaryBar({
    super.key,
    required this.controller,
    required this.onReview,
  });

  final AgentController controller;
  final VoidCallback onReview;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final count = controller.fileChanges.length;
    final totals = controller.diffTotals;
    final label = count == 1 ? '1 file changed' : '$count files changed';

    return TapSurface(
      key: const Key('chat-changed-files-bar'),
      borderRadius: AppRadii.radiusLg,
      color: colors.surfaceElevated,
      onTap: onReview,
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
        decoration: BoxDecoration(
          borderRadius: AppRadii.radiusLg,
          border: Border.all(color: colors.border),
        ),
        child: Row(
            children: [
              Expanded(
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Flexible(
                      child: Text(
                        label,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(
                          fontSize: 13.5,
                          fontWeight: FontWeight.w500,
                          color: colors.foreground,
                        ),
                      ),
                    ),
                    if (totals.hasTotals) ...[
                      const SizedBox(width: 8),
                      Text(
                        '+${totals.additions}',
                        style: AppTypography.monoStyle(
                          12.5,
                          color: colors.successText,
                          fontWeight: FontWeight.w600,
                          height: 1.15,
                        ),
                      ),
                      const SizedBox(width: 5),
                      Text(
                        '-${totals.deletions}',
                        style: AppTypography.monoStyle(
                          12.5,
                          color: colors.destructiveText,
                          fontWeight: FontWeight.w600,
                          height: 1.15,
                        ),
                      ),
                    ],
                    const SizedBox(width: 4),
                    ChevronIcon(
                      direction: ChevronDirection.right,
                      size: 15,
                      color: colors.mutedForeground,
                    ),
                  ],
                ),
              ),
              const SizedBox(width: 10),
              OutlinedButton.icon(
                key: const Key('chat-changed-files-review-button'),
                style: AppButtonStyles.compactOutlined(context),
                onPressed: onReview,
                icon: const Icon(Icons.difference_outlined, size: 13.5),
                label: const Text('Review'),
              ),
            ],
          ),
      ),
    );
  }
}
