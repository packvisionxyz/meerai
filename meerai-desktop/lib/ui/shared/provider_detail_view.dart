import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:url_launcher/url_launcher.dart';

import '../../api/protocol_models.dart';
import '../../theme/app_theme.dart';
import '../widgets/app_divider.dart';
import '../widgets/field.dart';
import '../widgets/settings_group.dart';
import '../widgets/status_badge.dart';
import 'provider_extension_editor.dart';
import 'provider_vault_panel.dart' show ProviderVaultAdapter;
import 'provider_model_controls.dart';

Widget buildProviderDetailView(
  BuildContext context, {
  required ProviderVaultAdapter adapter,
  required ProviderSummary selected,
  required bool busy,
  required bool revealApiKey,
  required TextEditingController apiKeyCtrl,
  required TextEditingController baseUrlCtrl,
  required ProviderExtension? extensionDraft,
  required ValueChanged<ProviderExtension?> onExtensionChanged,
  required VoidCallback onSaveExtension,
  required VoidCallback onResetExtension,
  required TextEditingController oauthPasteCtrl,
  required ChatGptLoginAttempt? oauthAttempt,
  required LlamaServerStatus? llamaStatus,
  required MlxServerStatus? mlxStatus,
  required HfLibrarySnapshot hfLibrary,
  required VoidCallback onToggleReveal,
  required VoidCallback onSaveApiKey,
  required VoidCallback onSaveBaseUrl,
  required VoidCallback onRemoveKey,
  required VoidCallback onEditCustom,
  required VoidCallback onDeleteCustom,
  required void Function(String id) onProbe,
  required VoidCallback onRefreshLlama,
  required VoidCallback onStartLlama,
  required VoidCallback onStopLlama,
  required VoidCallback onOpenLlamaConfig,
  required VoidCallback onRefreshMlx,
  required Future<void> Function(String?) onStartMlx,
  required VoidCallback onStopMlx,
  required VoidCallback? onOpenHfModels,
  VoidCallback? onOpenLocalServers,
  required VoidCallback onRefreshHfModels,
  required VoidCallback onStartOAuth,
  required VoidCallback onCompleteOAuth,
  required VoidCallback onCancelOAuth,
  required ValueChanged<String> onCopyNotice,
}) {
  final colors = AppColors.of(context);
  final supportsOAuth =
      selected.authKind == 'oAuth' || selected.authKind == 'either';
  final needsKey =
      selected.authKind != 'none' &&
      selected.authKind != 'oAuth' &&
      selected.id != 'ollama' &&
      selected.id != 'llama-cpp' &&
      selected.id != 'mlx';
  final isLocal =
      selected.id == 'llama-cpp' ||
      selected.id == 'mlx' ||
      selected.id == 'ollama' ||
      selected.adapter == 'ollama';

  return ListView(
    padding: const EdgeInsets.fromLTRB(4, 4, 8, 24),
    children: [
      Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Wrap(
                  spacing: 8,
                  runSpacing: 6,
                  crossAxisAlignment: WrapCrossAlignment.center,
                  children: [
                    Text(
                      selected.displayName,
                      style: AppTypography.pageTitle(colors.foreground),
                    ),
                    StatusBadge(
                      label: providerStatusLabel(selected),
                      tone: selected.configured
                          ? AppTone.success
                          : AppTone.neutral,
                    ),
                    if (selected.isCustom)
                      const StatusBadge(label: 'Custom', tone: AppTone.neutral),
                  ],
                ),
                const SizedBox(height: 4),
                Text(
                  selected.adapter.isEmpty
                      ? selected.id
                      : '${selected.id} · ${selected.adapter}',
                  style: AppTypography.monoStyle(
                    12.5,
                    color: colors.mutedForeground,
                  ),
                ),
              ],
            ),
          ),
          Wrap(
            spacing: 6,
            runSpacing: 6,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              if (selected.isCustom) ...[
                if (adapter.probeProviderModels != null &&
                    providerSupportsProbe(selected))
                  OutlinedButton.icon(
                    key: const Key('provider-probe-models-button'),
                    style: AppButtonStyles.compactOutlined(context),
                    onPressed: busy ? null : () => onProbe(selected.id),
                    icon: const Icon(Icons.radar, size: 14),
                    label: const Text('Probe'),
                  ),
                OutlinedButton(
                  style: AppButtonStyles.compactOutlined(context),
                  onPressed: busy ? null : onEditCustom,
                  child: const Text('Edit'),
                ),
                OutlinedButton(
                  style: AppButtonStyles.compactDestructive(context),
                  onPressed: busy ? null : onDeleteCustom,
                  child: const Text('Delete'),
                ),
              ],
              if (selected.configured && (needsKey || supportsOAuth))
                OutlinedButton.icon(
                  key: const Key('provider-remove-key-button'),
                  style: AppButtonStyles.compactDestructive(context),
                  onPressed: busy ? null : onRemoveKey,
                  icon: const Icon(Icons.delete_outline, size: 14),
                  label: const Text('Remove credential'),
                ),
            ],
          ),
        ],
      ),
      const SizedBox(height: AppSpacing.xl),
      if (selected.id == 'mlx' && adapter.loadMlxServerStatus != null) ...[
        _LocalServerStatusStrip(
          title: 'mlx_lm.server',
          running: mlxStatus?.isRunning == true,
          statusLabel: switch (mlxStatus?.state) {
            'running_managed' =>
              mlxStatus?.pid != null
                  ? 'Running · pid ${mlxStatus!.pid}'
                  : 'Running',
            'running_external' => 'Running (external)',
            'starting' => 'Starting…',
            'failed' => 'Failed',
            _ => 'Stopped',
          },
          detail: mlxStatus?.model ?? mlxStatus?.baseUrl,
          onRefresh: onRefreshMlx,
          onManage: onOpenLocalServers,
        ),
        const SizedBox(height: AppSpacing.lg),
      ],
      if (selected.id == 'llama-cpp' &&
          adapter.loadLlamaServerStatus != null) ...[
        _LocalServerStatusStrip(
          title: 'llama-server',
          running: llamaStatus?.isRunning == true,
          statusLabel: switch (llamaStatus?.state) {
            'running_managed' =>
              llamaStatus?.pid != null
                  ? 'Running · pid ${llamaStatus!.pid}'
                  : 'Running',
            'running_external' => 'Running (external)',
            'starting' => 'Starting…',
            'failed' => 'Failed',
            _ => 'Stopped',
          },
          detail: llamaStatus?.baseUrl,
          onRefresh: onRefreshLlama,
          onManage: onOpenLocalServers,
        ),
        const SizedBox(height: AppSpacing.lg),
      ],
      SettingsGroup(
        title: 'Connection',
        subtitle: needsKey
            ? 'API keys are encrypted in the ${adapter.profileLabel} vault.'
            : 'Endpoint URL for this local provider.',
        children: [
          if (needsKey)
            Padding(
              padding: AppInsets.card,
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  Field(
                    label: 'API Key',
                    helperText: selected.envVars.isNotEmpty
                        ? 'Env fallback: ${selected.envVars.join(", ")}'
                        : null,
                    trailing: FilledButton(
                      key: const Key('provider-save-key-button'),
                      style: AppButtonStyles.fieldFilled(context),
                      onPressed: busy ? null : onSaveApiKey,
                      child: const Text('Save'),
                    ),
                    child: TextField(
                      key: const Key('provider-api-key-input'),
                      controller: apiKeyCtrl,
                      obscureText: !revealApiKey,
                      decoration: InputDecoration(
                        hintText: selected.configured
                            ? 'Enter a new API key to replace…'
                            : 'Paste API key…',
                        suffixIcon: IconButton(
                          tooltip: revealApiKey
                              ? 'Hide API key'
                              : 'Reveal API key',
                          onPressed: onToggleReveal,
                          icon: Icon(
                            revealApiKey
                                ? Icons.visibility_off_outlined
                                : Icons.visibility_outlined,
                            size: 15,
                          ),
                        ),
                      ),
                      onSubmitted: (_) => onSaveApiKey(),
                    ),
                  ),
                ],
              ),
            ),
          Padding(
            padding: AppInsets.card,
            child: Field(
              label: 'Base URL override',
              helperText: 'Leave blank to use the provider default endpoint.',
              trailing: OutlinedButton(
                key: const Key('provider-save-url-button'),
                style: AppButtonStyles.fieldOutlined(context),
                onPressed: busy ? null : onSaveBaseUrl,
                child: const Text('Save URL'),
              ),
              child: TextField(
                key: const Key('provider-base-url-input'),
                controller: baseUrlCtrl,
                style: AppTypography.monoStyle(
                  13.5,
                  color: colors.foreground,
                ),
                decoration: const InputDecoration(
                  hintText: 'https://api.example.com/v1',
                ),
              ),
            ),
          ),
        ],
      ),
      if (providerSupportsExtension(selected)) ...[
        const SizedBox(height: AppSpacing.xl),
        ProviderExtensionSection(
          provider: selected,
          keyPrefix: 'provider',
          value: extensionDraft,
          onChanged: onExtensionChanged,
          enabled: !busy,
          onSave: onSaveExtension,
          onReset: onResetExtension,
          hasSavedValue: selected.extension != null,
        ),
      ],
      if (supportsOAuth) ...[
        const SizedBox(height: AppSpacing.xl),
        SettingsGroup(
          title: 'Browser sign-in (ChatGPT OAuth)',
          subtitle:
              'Sign in with a ChatGPT subscription instead of an API key.',
          trailing: FilledButton.icon(
            style: AppButtonStyles.compactFilled(context),
            onPressed: busy ? null : onStartOAuth,
            icon: const Icon(Icons.login, size: 14),
            label: Text(selected.configured ? 'Sign in again' : 'Sign in'),
          ),
          children: [
            if (oauthAttempt != null && oauthAttempt.providerId == selected.id)
              Padding(
                padding: AppInsets.card,
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    TextButton.icon(
                      style: AppButtonStyles.compactText(context),
                      onPressed: () {
                        final uri = Uri.tryParse(oauthAttempt.url);
                        if (uri != null) {
                          launchUrl(uri, mode: LaunchMode.externalApplication);
                        }
                      },
                      icon: const Icon(Icons.open_in_new, size: 14),
                      label: const Text('Open authorization link in browser'),
                    ),
                    const SizedBox(height: AppSpacing.sm),
                    Row(
                      children: [
                        Expanded(
                          child: TextField(
                            controller: oauthPasteCtrl,
                            decoration: const InputDecoration(
                              hintText: 'Paste redirect URL or code…',
                            ),
                          ),
                        ),
                        const SizedBox(width: 8),
                        FilledButton(
                          style: AppButtonStyles.fieldFilled(context),
                          onPressed: busy ? null : onCompleteOAuth,
                          child: const Text('Complete'),
                        ),
                        const SizedBox(width: 6),
                        TextButton(
                          style: AppButtonStyles.fieldText(context),
                          onPressed: onCancelOAuth,
                          child: const Text('Cancel'),
                        ),
                      ],
                    ),
                  ],
                ),
              )
            else
              Padding(
                padding: AppInsets.settingsRow,
                child: Row(
                  children: [
                    Icon(
                      selected.configured
                          ? Icons.verified_user_outlined
                          : Icons.info_outline,
                      size: 15,
                      color: selected.configured
                          ? colors.success
                          : colors.mutedForeground,
                    ),
                    const SizedBox(width: 8),
                    Expanded(
                      child: Text(
                        selected.configured
                            ? 'A stored OAuth token or credential is active.'
                            : 'No OAuth session stored yet.',
                        style: AppTypography.caption(colors.mutedForeground),
                      ),
                    ),
                  ],
                ),
              ),
          ],
        ),
      ],
      if (isLocal && adapter.probeProviderModels != null ||
          (selected.adapter == 'ollama' && onOpenHfModels != null)) ...[
        const SizedBox(height: AppSpacing.xl),
        SettingsGroup(
          title: isLocal ? 'Live models & discovery' : 'Discovery',
          children: [
            Padding(
              padding: AppInsets.settingsRow,
              child: Wrap(
                spacing: 8,
                runSpacing: 8,
                children: [
                  if (adapter.probeProviderModels != null)
                    OutlinedButton.icon(
                      key: const Key('ollama-probe-models-button'),
                      style: AppButtonStyles.compactOutlined(context),
                      onPressed: busy ? null : () => onProbe(selected.id),
                      icon: const Icon(Icons.radar, size: 14),
                      label: const Text('Probe live models'),
                    ),
                  if (onOpenHfModels != null &&
                      (selected.id == 'ollama' || selected.adapter == 'ollama'))
                    OutlinedButton.icon(
                      key: const Key('ollama-open-hf-button'),
                      style: AppButtonStyles.compactOutlined(context),
                      onPressed: onOpenHfModels,
                      icon: const Icon(Icons.downloading_outlined, size: 14),
                      label: const Text('Open Hugging Face'),
                    ),
                ],
              ),
            ),
            if ((selected.id == 'ollama' || selected.adapter == 'ollama') &&
                adapter.loadHfModels != null) ...[
              Padding(
                padding: AppInsets.card,
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    Row(
                      children: [
                        Expanded(
                          child: Text(
                            'Local Hugging Face GGUF (${hfLibrary.models.length})',
                            style: AppTypography.controlLabel(
                              colors.foreground,
                            ),
                          ),
                        ),
                        IconButton(
                          tooltip: 'Refresh Hugging Face models',
                          constraints: const BoxConstraints.tightFor(
                            width: 28,
                            height: 28,
                          ),
                          padding: EdgeInsets.zero,
                          onPressed: onRefreshHfModels,
                          icon: const Icon(Icons.refresh, size: 14),
                        ),
                      ],
                    ),
                    const SizedBox(height: 6),
                    if (hfLibrary.models.isEmpty)
                      Text(
                        'No local Hugging Face GGUF models discovered yet.',
                        style: AppTypography.caption(colors.mutedForeground),
                      )
                    else
                      for (final model in hfLibrary.models.take(10))
                        Padding(
                          padding: const EdgeInsets.only(top: 8),
                          child: Row(
                            children: [
                              Expanded(
                                child: Column(
                                  crossAxisAlignment: CrossAxisAlignment.start,
                                  children: [
                                    Text(
                                      model.id,
                                      maxLines: 1,
                                      overflow: TextOverflow.ellipsis,
                                      style: TextStyle(
                                        fontSize: 13,
                                        fontWeight: FontWeight.w500,
                                        color: colors.foreground,
                                      ),
                                    ),
                                    Text(
                                      model.ollamaRef,
                                      maxLines: 1,
                                      overflow: TextOverflow.ellipsis,
                                      style: AppTypography.monoStyle(
                                        12.0,
                                        color: colors.mutedForeground,
                                      ),
                                    ),
                                  ],
                                ),
                              ),
                              const SizedBox(width: 6),
                              OutlinedButton(
                                style: AppButtonStyles.compactOutlined(context),
                                onPressed: () {
                                  Clipboard.setData(
                                    ClipboardData(text: model.ollamaRef),
                                  );
                                  onCopyNotice(
                                    'Copied ${model.ollamaRef} (ollama run ${model.ollamaRef})',
                                  );
                                },
                                child: const Text('Copy Ollama ref'),
                              ),
                            ],
                          ),
                        ),
                  ],
                ),
              ),
            ],
          ],
        ),
      ],
      const SizedBox(height: AppSpacing.lg),
      const AppDivider(),
      const SizedBox(height: AppSpacing.sm),
      Text(
        'Credentials are scoped to ${adapter.profileLabel}. Other profiles keep separate vaults.',
        style: AppTypography.caption(colors.mutedForeground),
      ),
    ],
  );
}

class _LocalServerStatusStrip extends StatelessWidget {
  const _LocalServerStatusStrip({
    required this.title,
    required this.running,
    required this.statusLabel,
    this.detail,
    this.onRefresh,
    this.onManage,
  });

  final String title;
  final bool running;
  final String statusLabel;
  final String? detail;
  final VoidCallback? onRefresh;
  final VoidCallback? onManage;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
      decoration: BoxDecoration(
        color: colors.card,
        borderRadius: AppRadii.radiusMd,
        border: Border.all(color: colors.border),
      ),
      child: Wrap(
        spacing: 8,
        runSpacing: 6,
        crossAxisAlignment: WrapCrossAlignment.center,
        alignment: WrapAlignment.spaceBetween,
        children: [
          Wrap(
            spacing: 8,
            runSpacing: 4,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              Icon(
                Icons.dns_outlined,
                size: 15,
                color: running ? colors.success : colors.mutedForeground,
              ),
              Text(title, style: AppTypography.controlLabel(colors.foreground)),
              StatusBadge(
                label: statusLabel,
                tone: running ? AppTone.success : AppTone.neutral,
              ),
              if (detail != null && detail!.isNotEmpty)
                Text(
                  detail!,
                  style: AppTypography.monoStyle(
                    12.0,
                    color: colors.mutedForeground,
                  ),
                ),
            ],
          ),
          Wrap(
            spacing: 6,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              if (onRefresh != null)
                IconButton(
                  tooltip: 'Refresh status',
                  constraints: const BoxConstraints.tightFor(
                    width: AppControlSize.compact,
                    height: AppControlSize.compact,
                  ),
                  padding: EdgeInsets.zero,
                  onPressed: onRefresh,
                  icon: const Icon(Icons.refresh, size: 15),
                ),
              if (onManage != null)
                OutlinedButton.icon(
                  key: const Key('provider-open-local-servers'),
                  style: AppButtonStyles.compactOutlined(context),
                  onPressed: onManage,
                  icon: const Icon(Icons.tune_outlined, size: 14),
                  label: const Text('Local Servers'),
                ),
            ],
          ),
        ],
      ),
    );
  }
}
