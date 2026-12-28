import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../api/protocol_models.dart';
import '../../theme/app_theme.dart';
import '../widgets/app_banner.dart';
import '../widgets/app_divider.dart';
import '../widgets/app_icons.dart';
import '../widgets/confirm_dialog.dart';
import '../widgets/resizable_pane.dart';
import '../widgets/search_field.dart';
import '../widgets/segmented_control.dart';
import '../widgets/status_badge.dart';
import '../widgets/tap_surface.dart';
import 'context_window_field.dart';
import 'hf_models_panel.dart' show formatHfBytes;
import 'llama_server_controls.dart';
import 'mlx_server_controls.dart';
import 'provider_model_controls.dart';

class ModelPickerServerCallbacks {
  const ModelPickerServerCallbacks({
    required this.serverBusy,
    required this.onStartLlama,
    required this.onStopLlama,
    required this.onRestartLlama,
    required this.onRefreshLlama,
    required this.onOpenLlamaConfig,
    required this.onStartMlx,
    required this.onStopMlx,
    required this.onRestartMlx,
    required this.onRefreshMlx,
    required this.showLocalServerDetails,
    required this.onToggleLocalServerDetails,
    required this.llamaStatus,
    required this.mlxStatus,
  });

  final bool serverBusy;
  final VoidCallback onStartLlama;
  final VoidCallback onStopLlama;
  final VoidCallback onRestartLlama;
  final VoidCallback onRefreshLlama;
  final VoidCallback? onOpenLlamaConfig;
  final Future<void> Function(String? model)? onStartMlx;
  final VoidCallback? onStopMlx;
  final VoidCallback onRestartMlx;
  final VoidCallback onRefreshMlx;
  final bool showLocalServerDetails;
  final VoidCallback onToggleLocalServerDetails;
  final LlamaServerStatus? llamaStatus;
  final MlxServerStatus? mlxStatus;
}

class ModelPickerSamplingProps {
  const ModelPickerSamplingProps({
    required this.showSampling,
    required this.onToggleSampling,
    required this.efforts,
    required this.activeEffort,
    required this.onEffortChanged,
    required this.tempController,
    required this.onApplyTemp,
    required this.showContextField,
    required this.contextController,
    required this.contextHint,
    required this.onApplyContext,
  });

  final bool showSampling;
  final VoidCallback onToggleSampling;
  final List<String> efforts;
  final String activeEffort;
  final ValueChanged<String> onEffortChanged;
  final TextEditingController tempController;
  final VoidCallback onApplyTemp;
  final bool showContextField;
  final TextEditingController contextController;
  final String contextHint;
  final VoidCallback onApplyContext;
}

Widget buildModelPickerContent(
  BuildContext context, {
  required bool loading,
  required bool busy,
  required String? error,
  required String? localNotice,
  required VoidCallback onDismissNotice,
  required ProvidersCatalog catalog,
  required List<ProviderSummary> sortedProviders,
  required Map<String, String> providerLabels,
  required String selectedProvider,
  required ValueChanged<String> onSelectProvider,
  required bool hfLibraryView,
  required ValueChanged<bool> onHfLibraryViewChanged,
  required String? activeProvider,
  required String? activeModel,
  required TextEditingController searchController,
  required ValueChanged<String> onSearchChanged,
  required KeyEventResult Function(KeyEvent) onSearchKeyEvent,
  required List<ModelItem> filtered,
  required ScrollController listScrollController,
  required int? highlightedIndex,
  required void Function(int?) onHighlightChanged,
  required List<(String, String)> recentPairs,
  required (String, String)? customChoice,
  required Future<void> Function(String provider, String model) onSelectModel,
  required Future<void> Function(String provider, String model)? onForgetModel,
  required bool canProbeTarget,
  required bool probing,
  required String? probeMessage,
  required VoidCallback onProbe,
  required bool showLlamaControls,
  required bool showMlxControls,
  required ModelPickerServerCallbacks server,
  required List<HfLocalModel> hfModels,
  required bool hfActionBusy,
  required Set<String> llamaPresetIds,
  required String? ollamaProviderId,
  required Future<void> Function(HfLocalModel, String target) onUseHfModel,
  required VoidCallback? onOpenHfModels,
  required VoidCallback onAddProvider,
  required ModelPickerSamplingProps sampling,
}) {
  final colors = AppColors.of(context);
  final query = searchController.text.trim().toLowerCase();
  final hasServerCard =
      (showLlamaControls || showMlxControls) && !hfLibraryView;
  final detailTopExtra = <Widget>[];

  if (error != null) {
    detailTopExtra.add(
      Padding(
        padding: const EdgeInsets.fromLTRB(16, 0, 16, 8),
        child: AppBanner(
          tone: AppTone.destructive,
          message: error,
          selectable: true,
          trailing: IconButton(
            tooltip: 'Dismiss error',
            onPressed: onDismissNotice,
            icon: const Icon(Icons.close, size: 14),
          ),
        ),
      ),
    );
  }
  if (localNotice != null) {
    detailTopExtra.add(
      Padding(
        padding: const EdgeInsets.fromLTRB(16, 0, 16, 8),
        child: AppBanner(
          tone: AppTone.success,
          message: localNotice,
          trailing: IconButton(
            tooltip: 'Dismiss notice',
            onPressed: onDismissNotice,
            icon: const Icon(Icons.close, size: 14),
          ),
        ),
      ),
    );
  }

  Widget buildRail() => _ProviderRail(
    sortedProviders: sortedProviders,
    catalogModels: catalog.models,
    selectedProvider: selectedProvider,
    hfLibraryView: hfLibraryView,
    onSelectProvider: onSelectProvider,
    onHfLibraryViewChanged: onHfLibraryViewChanged,
    hfCount: hfModels.length,
    showHfLibrary: hfModels.isNotEmpty || onOpenHfModels != null,
    onAddProvider: onAddProvider,
  );

  Widget buildDetail() {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Padding(
          padding: const EdgeInsets.fromLTRB(16, 12, 16, 10),
          child: hfLibraryView
              ? Row(
                  children: [
                    IconButton(
                      tooltip: 'Back to models',
                      onPressed: () => onHfLibraryViewChanged(false),
                      icon: const Icon(Icons.arrow_back, size: 18),
                    ),
                    const SizedBox(width: 4),
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Text(
                            'Hugging Face local models',
                            style: AppTypography.dialogTitle(colors.foreground),
                          ),
                          Text(
                            'Load into llama-server or MLX without closing this dialog.',
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: AppTypography.caption(
                              colors.mutedForeground,
                            ),
                          ),
                        ],
                      ),
                    ),
                    if (onOpenHfModels != null)
                      OutlinedButton.icon(
                        onPressed: onOpenHfModels,
                        icon: const Icon(Icons.download_outlined, size: 14),
                        label: const Text('Download models'),
                      ),
                  ],
                )
              : Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    Row(
                      children: [
                        Expanded(
                          child: Focus(
                            onKeyEvent: (node, event) =>
                                onSearchKeyEvent(event),
                            child: SearchField(
                              fieldKey: const Key('model-picker-search'),
                              controller: searchController,
                              autofocus: true,
                              hintText: 'Search models or providers…',
                              onChanged: onSearchChanged,
                            ),
                          ),
                        ),
                        if (canProbeTarget) ...[
                          const SizedBox(width: AppSpacing.sm),
                          OutlinedButton.icon(
                            key: const Key('model-picker-probe-button'),
                            style: AppButtonStyles.fieldOutlined(context),
                            onPressed: probing ? null : onProbe,
                            icon: probing
                                ? const SizedBox(
                                    width: 12,
                                    height: 12,
                                    child: CircularProgressIndicator(
                                      strokeWidth: 1.5,
                                    ),
                                  )
                                : const Icon(Icons.radar, size: 14),
                            label: const Text('Probe'),
                          ),
                        ],
                      ],
                    ),
                    if (probeMessage != null) ...[
                      const SizedBox(height: 4),
                      Text(
                        probeMessage,
                        style: AppTypography.caption(colors.mutedForeground),
                      ),
                    ],
                  ],
                ),
        ),
        ...detailTopExtra,
        if (hfLibraryView)
          Expanded(
            child: _HfLibraryList(
              models: hfModels,
              busy: hfActionBusy || server.serverBusy,
              llamaPresetIds: llamaPresetIds,
              showLlama: widgetLlamaAvailable(server, catalog),
              showMlx: server.onStartMlx != null,
              ollamaProviderId: ollamaProviderId,
              onUseHfModel: onUseHfModel,
              onOpenHfModels: onOpenHfModels,
            ),
          )
        else ...[
          if (hasServerCard)
            Padding(
              padding: const EdgeInsets.fromLTRB(16, 0, 16, 8),
              child: _LocalServerBar(
                showLlama: showLlamaControls,
                showMlx: showMlxControls,
                server: server,
              ),
            ),
          if (hasServerCard && server.showLocalServerDetails)
            Expanded(
              child: Padding(
                padding: const EdgeInsets.fromLTRB(16, 0, 16, 12),
                child: showLlamaControls
                    ? LlamaServerControlsCard(
                        status: server.llamaStatus,
                        busy: server.serverBusy,
                        expanded: true,
                        initialShowLogs: true,
                        onRefresh: server.onRefreshLlama,
                        onStart: server.onStartLlama,
                        onStop: server.onStopLlama,
                        onOpenConfig: server.onOpenLlamaConfig,
                        onOpenHfModels: onOpenHfModels,
                      )
                    : MlxServerControlsCard(
                        status: server.mlxStatus,
                        busy: server.serverBusy,
                        expanded: true,
                        initialShowLogs: true,
                        onRefresh: server.onRefreshMlx,
                        onStart: server.onStartMlx,
                        onStop: server.onStopMlx,
                        onOpenHfModels: onOpenHfModels,
                      ),
              ),
            )
          else ...[
            if (customChoice != null)
              Padding(
                padding: const EdgeInsets.fromLTRB(16, 0, 16, 6),
                child: _CustomModelRow(
                  provider: customChoice.$1,
                  model: customChoice.$2,
                  busy: busy,
                  onTap: () => onSelectModel(customChoice.$1, customChoice.$2),
                ),
              ),
            if (recentPairs.isNotEmpty && query.isEmpty)
              _RecentStrip(
                recentPairs: recentPairs,
                providerLabels: providerLabels,
                onSelect: (p, m) => onSelectModel(p, m),
                onForget: onForgetModel,
              ),
            Expanded(
              child: loading
                  ? const Center(child: CircularProgressIndicator())
                  : filtered.isEmpty
                  ? _EmptyModelsState(
                      isLlama:
                          selectedProvider == 'llama-cpp' ||
                          (selectedProvider.isEmpty &&
                              activeProvider == 'llama-cpp'),
                      query: query,
                      onOpenLlamaConfig: server.onOpenLlamaConfig,
                      onOpenHfLibrary:
                          hfModels.isNotEmpty || onOpenHfModels != null
                          ? () => onHfLibraryViewChanged(true)
                          : null,
                      onAddProvider: onAddProvider,
                    )
                  : ListView.builder(
                      controller: listScrollController,
                      padding: const EdgeInsets.fromLTRB(6, 0, 6, 10),
                      itemCount: filtered.length,
                      itemBuilder: (context, modelIndex) {
                        return Padding(
                          padding: const EdgeInsets.only(bottom: 2),
                          child: _ModelRow(
                            model: filtered[modelIndex],
                            providerLabel:
                                providerLabels[filtered[modelIndex].provider] ??
                                filtered[modelIndex].provider,
                            showProvider: selectedProvider.isEmpty,
                            highlighted:
                                highlightedIndex != null &&
                                modelIndex == highlightedIndex,
                            active:
                                activeProvider ==
                                    filtered[modelIndex].provider &&
                                activeModel == filtered[modelIndex].id,
                            onHoverChanged: (hovering) {
                              if (hovering && highlightedIndex != null) {
                                onHighlightChanged(null);
                              }
                            },
                            onTap: () => onSelectModel(
                              filtered[modelIndex].provider,
                              filtered[modelIndex].id,
                            ),
                          ),
                        );
                      },
                    ),
            ),
          ],
        ],
        _SamplingBar(props: sampling),
      ],
    );
  }

  return LayoutBuilder(
    builder: (context, constraints) {
      final narrow = constraints.maxWidth < 700;
      if (narrow) {
        return Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            SizedBox(
              height: 48,
              child: ListView(
                scrollDirection: Axis.horizontal,
                padding: const EdgeInsets.symmetric(
                  horizontal: 12,
                  vertical: 7,
                ),
                children: [
                  _compactChip(
                    label: 'All models',
                    selected: selectedProvider.isEmpty && !hfLibraryView,
                    onTap: () {
                      onHfLibraryViewChanged(false);
                      onSelectProvider('');
                    },
                  ),
                  for (final p in sortedProviders)
                    _compactChip(
                      label: p.displayName,
                      selected: !hfLibraryView && selectedProvider == p.id,
                      onTap: () {
                        onHfLibraryViewChanged(false);
                        onSelectProvider(p.id);
                      },
                    ),
                  if (hfModels.isNotEmpty || onOpenHfModels != null)
                    _compactChip(
                      label: 'Hugging Face',
                      selected: hfLibraryView,
                      onTap: () => onHfLibraryViewChanged(true),
                    ),
                ],
              ),
            ),
            const AppDivider(),
            Expanded(child: buildDetail()),
          ],
        );
      }
      return Row(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          ResizablePane(
            persistenceKey: 'model_picker.rail',
            handleKey: const Key('model-picker-rail-resize-handle'),
            minWidth: 170,
            maxWidth: (constraints.maxWidth - 360).clamp(170.0, 340.0),
            defaultWidth: 224,
            edge: PaneEdge.left,
            showDivider: true,
            child: buildRail(),
          ),
          Expanded(child: buildDetail()),
        ],
      );
    },
  );
}

bool widgetLlamaAvailable(
  ModelPickerServerCallbacks server,
  ProvidersCatalog catalog,
) =>
    server.onOpenLlamaConfig != null ||
    server.llamaStatus != null ||
    catalog.providers.any((p) => p.id == 'llama-cpp');

Widget _compactChip({
  required String label,
  required bool selected,
  required VoidCallback onTap,
}) {
  return Builder(
    builder: (context) {
      final colors = AppColors.of(context);
      return Padding(
        padding: const EdgeInsets.only(right: 6),
        child: TapSurface(
          borderRadius: AppRadii.radiusFull,
          selected: selected,
          selectedColor: colors.sidebarAccent,
          onTap: onTap,
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
            child: Text(
              label,
              style: TextStyle(
                fontSize: 12.5,
                color: selected ? colors.foreground : colors.mutedForeground,
              ),
            ),
          ),
        ),
      );
    },
  );
}

class _ProviderRail extends StatelessWidget {
  const _ProviderRail({
    required this.sortedProviders,
    required this.catalogModels,
    required this.selectedProvider,
    required this.hfLibraryView,
    required this.onSelectProvider,
    required this.onHfLibraryViewChanged,
    required this.hfCount,
    required this.showHfLibrary,
    required this.onAddProvider,
  });

  final List<ProviderSummary> sortedProviders;
  final List<ModelItem> catalogModels;
  final String selectedProvider;
  final bool hfLibraryView;
  final ValueChanged<String> onSelectProvider;
  final ValueChanged<bool> onHfLibraryViewChanged;
  final int hfCount;
  final bool showHfLibrary;
  final VoidCallback onAddProvider;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final counts = <String, int>{};
    for (final m in catalogModels) {
      counts[m.provider] = (counts[m.provider] ?? 0) + 1;
    }

    Widget row({
      required String? keyId,
      required bool selected,
      required Widget leading,
      required String label,
      required String trailingText,
      required VoidCallback onTap,
    }) {
      return Padding(
        padding: const EdgeInsets.only(bottom: 1),
        child: TapSurface(
          key: keyId != null ? Key('model-picker-provider-$keyId') : null,
          borderRadius: AppRadii.radiusSm,
          selected: selected,
          selectedColor: colors.sidebarAccent,
          onTap: onTap,
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 7),
            child: Row(
              children: [
                leading,
                const SizedBox(width: 8),
                Expanded(
                  child: Text(
                    label,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(
                      fontSize: 13.5,
                      fontWeight: selected ? FontWeight.w600 : FontWeight.w400,
                      color: selected
                          ? colors.sidebarAccentForeground
                          : colors.foreground,
                    ),
                  ),
                ),
                if (trailingText.isNotEmpty) ...[
                  const SizedBox(width: 4),
                  Text(
                    trailingText,
                    style: AppTypography.monoStyle(
                      12.0,
                      color: colors.mutedForeground,
                    ),
                  ),
                ],
              ],
            ),
          ),
        ),
      );
    }

    final connected = [
      for (final p in sortedProviders)
        if (p.configured) p,
    ];
    final others = [
      for (final p in sortedProviders)
        if (!p.configured) p,
    ];

    Widget groupLabel(String text, {bool first = false}) => Padding(
      padding: EdgeInsets.fromLTRB(8, first ? 6 : 12, 8, 4),
      child: Text(
        text,
        style: AppTypography.sectionLabelStyle(colors.mutedForeground),
      ),
    );

    final list = Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        groupLabel('PROVIDERS', first: true),
        row(
          keyId: 'all',
          selected: selectedProvider.isEmpty && !hfLibraryView,
          leading: Icon(
            Icons.apps_outlined,
            size: 14,
            color: colors.mutedForeground,
          ),
          label: 'All models',
          trailingText: '${catalogModels.length}',
          onTap: () {
            onHfLibraryViewChanged(false);
            onSelectProvider('');
          },
        ),
        if (connected.isNotEmpty) groupLabel('CONNECTED'),
        for (final p in connected)
          row(
            keyId: p.id,
            selected: !hfLibraryView && selectedProvider == p.id,
            leading: ProviderStatusDot(configured: true),
            label: p.displayName,
            trailingText: '${counts[p.id] ?? 0}',
            onTap: () {
              onHfLibraryViewChanged(false);
              onSelectProvider(p.id);
            },
          ),
        if (others.isNotEmpty) groupLabel('AVAILABLE'),
        for (final p in others)
          row(
            keyId: p.id,
            selected: !hfLibraryView && selectedProvider == p.id,
            leading: ProviderStatusDot(configured: false),
            label: p.displayName,
            trailingText: '${counts[p.id] ?? 0}',
            onTap: () {
              onHfLibraryViewChanged(false);
              onSelectProvider(p.id);
            },
          ),
        if (showHfLibrary) ...[
          groupLabel('LOCAL LIBRARY'),
          row(
            keyId: 'hf-library',
            selected: hfLibraryView,
            leading: Icon(
              Icons.downloading_outlined,
              size: 14,
              color: colors.mutedForeground,
            ),
            label: 'Hugging Face',
            trailingText: hfCount > 0 ? '$hfCount' : '',
            onTap: () => onHfLibraryViewChanged(true),
          ),
        ],
      ],
    );

    return Container(
      color: colors.sidebar.withValues(alpha: 0.45),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Expanded(
            child: ListView(
              padding: const EdgeInsets.fromLTRB(8, 4, 8, 8),
              children: [list],
            ),
          ),
          const AppDivider(),
          Padding(
            padding: const EdgeInsets.all(8),
            child: OutlinedButton.icon(
              style: AppButtonStyles.compactOutlined(context),
              onPressed: onAddProvider,
              icon: const Icon(Icons.add, size: 14),
              label: const Text('Add provider'),
            ),
          ),
        ],
      ),
    );
  }
}

class _ModelRow extends StatelessWidget {
  const _ModelRow({
    required this.model,
    required this.providerLabel,
    required this.showProvider,
    required this.highlighted,
    required this.active,
    required this.onHoverChanged,
    required this.onTap,
  });

  final ModelItem model;
  final String providerLabel;
  final bool showProvider;
  final bool highlighted;
  final bool active;
  final ValueChanged<bool> onHoverChanged;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return TapSurface(
      key: Key('model-row-${model.provider}/${model.id}'),
      borderRadius: AppRadii.radiusMd,
      selected: highlighted,
      selectedColor: colors.hoverSurface,
      onHoverChanged: onHoverChanged,
      onTap: onTap,
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
        child: Row(
          children: [
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                mainAxisSize: MainAxisSize.min,
                children: [
                  Row(
                    children: [
                      Flexible(
                        child: Text(
                          model.displayName,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: TextStyle(
                            fontSize: 14,
                            fontWeight: active
                                ? FontWeight.w600
                                : FontWeight.w500,
                            color: colors.foreground,
                          ),
                        ),
                      ),
                      if (showProvider) ...[
                        const SizedBox(width: 8),
                        Flexible(
                          child: Text(
                            providerLabel,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: AppTypography.caption(
                              colors.mutedForeground,
                            ),
                          ),
                        ),
                      ],
                    ],
                  ),
                  if (model.displayName != model.id)
                    Padding(
                      padding: const EdgeInsets.only(top: 2),
                      child: Text(
                        model.id,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: AppTypography.monoStyle(
                          12.0,
                          color: colors.mutedForeground,
                        ),
                      ),
                    ),
                ],
              ),
            ),
            const SizedBox(width: 8),
            ModelMetaBadges(model: model),
            const SizedBox(width: 6),
            SizedBox(
              width: 18,
              child: active
                  ? Icon(Icons.check, size: 15, color: colors.activeAccent)
                  : null,
            ),
          ],
        ),
      ),
    );
  }
}

class _CustomModelRow extends StatelessWidget {
  const _CustomModelRow({
    required this.provider,
    required this.model,
    required this.busy,
    required this.onTap,
  });

  final String provider;
  final String model;
  final bool busy;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return TapSurface(
      borderRadius: AppRadii.radiusMd,
      onTap: busy ? null : onTap,
      color: colors.card,
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 7),
        child: Row(
          children: [
            Icon(
              Icons.add_circle_outline,
              size: 15,
              color: colors.activeAccent,
            ),
            const SizedBox(width: 8),
            Expanded(
              child: Text(
                'Use custom model $provider/$model',
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: AppTypography.monoStyle(13.0, color: colors.foreground),
              ),
            ),
            Text(
              'Select',
              style: AppTypography.caption(colors.activeAccent),
            ),
          ],
        ),
      ),
    );
  }
}

class _RecentStrip extends StatelessWidget {
  const _RecentStrip({
    required this.recentPairs,
    required this.providerLabels,
    required this.onSelect,
    required this.onForget,
  });

  final List<(String, String)> recentPairs;
  final Map<String, String> providerLabels;
  final void Function(String provider, String model) onSelect;
  final Future<void> Function(String provider, String model)? onForget;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Padding(
      padding: const EdgeInsets.fromLTRB(16, 0, 16, 8),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Text(
            'RECENT',
            style: AppTypography.sectionLabelStyle(colors.mutedForeground),
          ),
          const SizedBox(height: 4),
          ConstrainedBox(
            constraints: const BoxConstraints(maxHeight: 36),
            child: SingleChildScrollView(
              scrollDirection: Axis.horizontal,
              child: Row(
                children: [
                  for (final pair in recentPairs)
                    Padding(
                      padding: const EdgeInsets.only(right: 6),
                      child: Row(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          TapSurface(
                            borderRadius: AppRadii.radiusFull,
                            color: colors.card,
                            onTap: () => onSelect(pair.$1, pair.$2),
                            child: Padding(
                              padding: EdgeInsets.fromLTRB(
                                10,
                                6,
                                onForget == null ? 10 : 4,
                                6,
                              ),
                              child: Text(
                                '${providerLabels[pair.$1] ?? pair.$1} · ${pair.$2}',
                                style: AppTypography.monoStyle(
                                  12.0,
                                  color: colors.foreground,
                                ),
                              ),
                            ),
                          ),
                          if (onForget != null)
                            Padding(
                              padding: const EdgeInsets.only(right: 4),
                              child: IconButton(
                                tooltip: 'Forget ${pair.$2}',
                                constraints: const BoxConstraints.tightFor(
                                  width: 22,
                                  height: 22,
                                ),
                                padding: EdgeInsets.zero,
                                onPressed: () => onForget!(pair.$1, pair.$2),
                                icon: Icon(
                                  Icons.close,
                                  size: 11,
                                  color: colors.mutedForeground,
                                ),
                              ),
                            ),
                        ],
                      ),
                    ),
                ],
              ),
            ),
          ),
          const SizedBox(height: 6),
          const AppDivider(),
        ],
      ),
    );
  }
}

class _LocalServerBar extends StatelessWidget {
  const _LocalServerBar({
    required this.showLlama,
    required this.showMlx,
    required this.server,
  });

  final bool showLlama;
  final bool showMlx;
  final ModelPickerServerCallbacks server;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final llamaStatus = server.llamaStatus;
    final mlxStatus = server.mlxStatus;
    final state = showLlama
        ? llamaStatus?.state ?? 'unknown'
        : mlxStatus?.state ?? 'unknown';
    final running = showLlama
        ? llamaStatus?.isRunning == true
        : mlxStatus?.isRunning == true;
    final isManaged = showLlama
        ? llamaStatus?.isManaged == true
        : mlxStatus?.isManaged == true;
    final isExternal = showLlama
        ? llamaStatus?.state == 'running_external'
        : mlxStatus?.isExternal == true;
    final binaryFound = showLlama
        ? llamaStatus?.binaryFound ?? true
        : mlxStatus?.binaryFound ?? true;
    final title = showLlama ? 'llama-server' : 'MLX server';
    final runningModel = showLlama ? null : mlxStatus?.model;
    final startAction = showLlama
        ? (binaryFound ? server.onStartLlama : null)
        : (binaryFound && server.onStartMlx != null
              ? () => unawaited(server.onStartMlx!(null))
              : null);
    final pid = showLlama ? llamaStatus?.pid : mlxStatus?.pid;

    Future<void> confirmStop() async {
      final pidPart = pid != null ? ' (pid $pid)' : '';
      final serverLabel = showLlama ? 'llama-server' : 'mlx_lm.server';
      final confirmed = await showConfirmDialog(
        context,
        title: 'Stop managed $serverLabel?',
        message:
            'Stop the managed $serverLabel process$pidPart? Active requests will fail.',
        confirmLabel: 'Stop',
      );
      if (!confirmed) return;
      if (showLlama) {
        server.onStopLlama();
      } else {
        server.onStopMlx?.call();
      }
    }

    return Container(
      decoration: BoxDecoration(
        color: colors.card,
        borderRadius: AppRadii.radiusLg,
      ),
      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 10),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        mainAxisSize: MainAxisSize.min,
        children: [
          Row(
            children: [
              Icon(
                Icons.dns_outlined,
                size: 16,
                color: running ? colors.success : colors.mutedForeground,
              ),
              const SizedBox(width: 8),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Text(
                      title,
                      style: TextStyle(
                        fontSize: 13.5,
                        fontWeight: FontWeight.w600,
                        color: colors.foreground,
                      ),
                    ),
                    if (runningModel != null && runningModel.isNotEmpty)
                      Text(
                        runningModel,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: AppTypography.caption(colors.mutedForeground),
                      )
                    else if (!binaryFound)
                      Text(
                        'Binary not found',
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: AppTypography.caption(colors.mutedForeground),
                      ),
                  ],
                ),
              ),
              StatusBadge(
                label: running ? 'Running' : state.replaceAll('_', ' '),
                tone: running ? AppTone.success : AppTone.neutral,
              ),
            ],
          ),
          const SizedBox(height: 8),
          Wrap(
            spacing: 6,
            runSpacing: 6,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              if (!running && !isExternal)
                FilledButton.icon(
                  style: AppButtonStyles.compactFilled(context),
                  onPressed: server.serverBusy ? null : startAction,
                  icon: const Icon(Icons.play_arrow_outlined, size: 14),
                  label: const Text('Start server'),
                )
              else if (running && isManaged) ...[
                OutlinedButton.icon(
                  style: AppButtonStyles.compactOutlined(context),
                  onPressed: server.serverBusy
                      ? null
                      : (showLlama
                            ? server.onRestartLlama
                            : server.onRestartMlx),
                  icon: const Icon(Icons.restart_alt_outlined, size: 14),
                  label: const Text('Restart'),
                ),
                OutlinedButton.icon(
                  style: AppButtonStyles.compactDestructive(context),
                  onPressed: server.serverBusy
                      ? null
                      : () => unawaited(confirmStop()),
                  icon: const Icon(Icons.stop_outlined, size: 14),
                  label: const Text('Stop'),
                ),
              ],
              if (showLlama && server.onOpenLlamaConfig != null)
                OutlinedButton(
                  style: AppButtonStyles.compactOutlined(context),
                  onPressed: server.onOpenLlamaConfig,
                  child: const Text('models.ini'),
                ),
              TextButton(
                style: AppButtonStyles.compactText(context),
                onPressed: server.onToggleLocalServerDetails,
                child: Text(
                  server.showLocalServerDetails
                      ? 'Hide details'
                      : 'Details & logs',
                ),
              ),
            ],
          ),
        ],
      ),
    );
  }
}

class _SamplingBar extends StatelessWidget {
  const _SamplingBar({required this.props});

  final ModelPickerSamplingProps props;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final tempLabel = props.tempController.text.trim().isEmpty
        ? 'auto'
        : props.tempController.text.trim();
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        const AppDivider(),
        Container(
          color: colors.surfaceElevated,
          padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 6),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            mainAxisSize: MainAxisSize.min,
            children: [
              TapSurface(
                borderRadius: AppRadii.radiusMd,
                onTap: props.onToggleSampling,
                child: Padding(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 4,
                    vertical: 4,
                  ),
                  child: Row(
                    children: [
                      ChevronIcon.disclosure(
                        expanded: props.showSampling,
                        size: 14,
                        color: colors.mutedForeground,
                      ),
                      const SizedBox(width: 6),
                      Text(
                        'Sampling & limits',
                        style: AppTypography.controlLabel(colors.foreground),
                      ),
                      const SizedBox(width: 10),
                      Expanded(
                        child: Text(
                          'Effort: ${props.activeEffort}  ·  Temp: $tempLabel',
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: AppTypography.caption(colors.mutedForeground),
                        ),
                      ),
                    ],
                  ),
                ),
              ),
              if (props.showSampling)
                ConstrainedBox(
                  constraints: const BoxConstraints(maxHeight: 240),
                  child: SingleChildScrollView(
                    padding: const EdgeInsets.fromLTRB(4, 8, 4, 6),
                    child: LayoutBuilder(
                      builder: (context, constraints) {
                        final tempField = _SamplingTempField(props: props);
                        final contextField = props.showContextField
                            ? ContextWindowField(
                                fieldKey: const Key(
                                  'model-picker-context-field',
                                ),
                                controller: props.contextController,
                                label: 'Max context window (active model)',
                                hintText: props.contextHint,
                                onChanged: (_) {},
                                onSubmitted: (_) => props.onApplyContext(),
                                trailing: OutlinedButton(
                                  style: AppButtonStyles.fieldOutlined(context),
                                  onPressed: props.onApplyContext,
                                  child: const Text('Apply'),
                                ),
                              )
                            : null;
                        final sideBySide =
                            contextField != null && constraints.maxWidth >= 640;
                        return Column(
                          crossAxisAlignment: CrossAxisAlignment.stretch,
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            Text(
                              'Effort',
                              style: AppTypography.controlLabel(
                                colors.mutedForeground,
                              ),
                            ),
                            const SizedBox(height: 6),
                            Align(
                              alignment: Alignment.centerLeft,
                              child: ConstrainedBox(
                                constraints: BoxConstraints(
                                  maxWidth: constraints.maxWidth,
                                ),
                                child: SegmentedControl<String>(
                                  value: props.activeEffort,
                                  onChanged: props.onEffortChanged,
                                  options: [
                                    for (final eff in props.efforts)
                                      SegmentOption<String>(
                                        value: eff,
                                        label: eff,
                                      ),
                                  ],
                                ),
                              ),
                            ),
                            const SizedBox(height: AppSpacing.md),
                            if (sideBySide)
                              Row(
                                crossAxisAlignment: CrossAxisAlignment.start,
                                children: [
                                  Expanded(child: tempField),
                                  const SizedBox(width: AppSpacing.md),
                                  Expanded(child: contextField),
                                ],
                              )
                            else ...[
                              tempField,
                              if (contextField != null) ...[
                                const SizedBox(height: AppSpacing.md),
                                contextField,
                              ],
                            ],
                          ],
                        );
                      },
                    ),
                  ),
                ),
            ],
          ),
        ),
      ],
    );
  }
}

class _SamplingTempField extends StatelessWidget {
  const _SamplingTempField({required this.props});

  final ModelPickerSamplingProps props;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      mainAxisSize: MainAxisSize.min,
      children: [
        Text(
          'Temperature',
          style: AppTypography.controlLabel(colors.mutedForeground),
        ),
        const SizedBox(height: 6),
        Row(
          crossAxisAlignment: CrossAxisAlignment.center,
          children: [
            Expanded(
              child: TextField(
                key: const Key('model-picker-temp-field'),
                controller: props.tempController,
                style: AppTypography.monoStyle(13.5, color: colors.foreground),
                onSubmitted: (_) => props.onApplyTemp(),
                decoration: const InputDecoration(hintText: 'auto (0–2)'),
              ),
            ),
            const SizedBox(width: AppSpacing.sm),
            OutlinedButton(
              style: AppButtonStyles.fieldOutlined(context),
              onPressed: props.onApplyTemp,
              child: const Text('Apply temp'),
            ),
          ],
        ),
      ],
    );
  }
}

class _EmptyModelsState extends StatelessWidget {
  const _EmptyModelsState({
    required this.isLlama,
    required this.query,
    required this.onOpenLlamaConfig,
    required this.onOpenHfLibrary,
    required this.onAddProvider,
  });

  final bool isLlama;
  final String query;
  final VoidCallback? onOpenLlamaConfig;
  final VoidCallback? onOpenHfLibrary;
  final VoidCallback onAddProvider;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Center(
      child: Padding(
        padding: const EdgeInsets.all(24),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            Icon(
              Icons.search_off_outlined,
              size: 28,
              color: colors.mutedForeground,
            ),
            const SizedBox(height: 10),
            Text(
              query.isNotEmpty
                  ? 'No models match "$query".'
                  : isLlama
                  ? 'No models loaded on llama-server yet.'
                  : 'No models available for this filter.',
              textAlign: TextAlign.center,
              style: TextStyle(fontSize: 13.5, color: colors.mutedForeground),
            ),
            const SizedBox(height: AppSpacing.md),
            Wrap(
              spacing: 8,
              runSpacing: 8,
              alignment: WrapAlignment.center,
              children: [
                if (isLlama && onOpenLlamaConfig != null)
                  OutlinedButton.icon(
                    key: const Key('model-picker-open-llama-config'),
                    onPressed: onOpenLlamaConfig,
                    icon: const Icon(Icons.tune, size: 14),
                    label: const Text('Configure models.ini'),
                  ),
                if (onOpenHfLibrary != null)
                  OutlinedButton.icon(
                    onPressed: onOpenHfLibrary,
                    icon: const Icon(Icons.downloading_outlined, size: 14),
                    label: const Text('Load from Hugging Face'),
                  ),
                OutlinedButton.icon(
                  onPressed: onAddProvider,
                  icon: const Icon(Icons.key_outlined, size: 14),
                  label: const Text('Configure providers'),
                ),
              ],
            ),
          ],
        ),
      ),
    );
  }
}

class _HfLibraryList extends StatelessWidget {
  const _HfLibraryList({
    required this.models,
    required this.busy,
    required this.llamaPresetIds,
    required this.showLlama,
    required this.showMlx,
    required this.ollamaProviderId,
    required this.onUseHfModel,
    required this.onOpenHfModels,
  });

  final List<HfLocalModel> models;
  final bool busy;
  final Set<String> llamaPresetIds;
  final bool showLlama;
  final bool showMlx;
  final String? ollamaProviderId;
  final Future<void> Function(HfLocalModel, String target) onUseHfModel;
  final VoidCallback? onOpenHfModels;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    if (models.isEmpty) {
      return Center(
        child: Padding(
          padding: const EdgeInsets.all(24),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              Text(
                'No local Hugging Face models found.',
                style: TextStyle(fontSize: 13.5, color: colors.mutedForeground),
              ),
              if (onOpenHfModels != null) ...[
                const SizedBox(height: AppSpacing.md),
                FilledButton.icon(
                  onPressed: onOpenHfModels,
                  icon: const Icon(Icons.download_outlined, size: 15),
                  label: const Text('Open Hugging Face downloader'),
                ),
              ],
            ],
          ),
        ),
      );
    }

    return ListView.builder(
      padding: const EdgeInsets.fromLTRB(16, 4, 16, 12),
      itemCount: models.length,
      itemBuilder: (context, index) {
        final model = models[index];
        final inLlama = llamaPresetIds.contains(model.id);
        return Padding(
          padding: const EdgeInsets.only(bottom: AppSpacing.sm),
          child: Container(
            decoration: BoxDecoration(
              color: colors.card,
              borderRadius: AppRadii.radiusLg,
            ),
            padding: const EdgeInsets.all(12),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Row(
                  children: [
                    Expanded(
                      child: Text(
                        model.id,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: AppTypography.monoStyle(
                          13.5,
                          color: colors.foreground,
                          fontWeight: FontWeight.w600,
                        ),
                      ),
                    ),
                    Text(
                      formatHfBytes(model.sizeBytes),
                      style: AppTypography.monoStyle(
                        12.0,
                        color: colors.mutedForeground,
                      ),
                    ),
                    const SizedBox(width: 6),
                    if (inLlama)
                      const StatusBadge(
                        label: 'in models.ini',
                        tone: AppTone.success,
                      )
                    else if (model.isMlx)
                      const StatusBadge(label: 'MLX', tone: AppTone.info)
                    else
                      StatusBadge(
                        label: model.quant ?? model.format,
                        tone: AppTone.neutral,
                      ),
                  ],
                ),
                const SizedBox(height: 4),
                Text(
                  model.modelPath,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: AppTypography.monoStyle(
                    12.0,
                    color: colors.mutedForeground,
                  ),
                ),
                const SizedBox(height: 10),
                Wrap(
                  spacing: 6,
                  runSpacing: 6,
                  children: [
                    if (!model.isMlx && showLlama)
                      FilledButton.icon(
                        key: Key('hf-picker-load-llama-${model.id}'),
                        style: AppButtonStyles.compactFilled(context),
                        onPressed: busy
                            ? null
                            : () => onUseHfModel(model, 'llama-cpp'),
                        icon: Icon(
                          inLlama
                              ? Icons.restart_alt_outlined
                              : Icons.bolt_outlined,
                          size: 14,
                        ),
                        label: Text(
                          inLlama
                              ? 'Restart llama-server & use'
                              : 'Add, start llama-server & use',
                        ),
                      ),
                    if (showMlx)
                      OutlinedButton.icon(
                        key: Key('hf-picker-run-mlx-${model.id}'),
                        style: AppButtonStyles.compactOutlined(context),
                        onPressed: busy
                            ? null
                            : () => onUseHfModel(model, 'mlx'),
                        icon: const Icon(Icons.play_arrow_outlined, size: 14),
                        label: Text(
                          model.isMlx
                              ? 'Run on MLX & use'
                              : 'Serve on MLX & use',
                        ),
                      ),
                    if (!model.isMlx && ollamaProviderId != null)
                      OutlinedButton(
                        style: AppButtonStyles.compactOutlined(context),
                        onPressed: busy
                            ? null
                            : () => onUseHfModel(model, ollamaProviderId!),
                        child: const Text('Use with Ollama'),
                      ),
                  ],
                ),
              ],
            ),
          ),
        );
      },
    );
  }
}
