import 'package:material_ui/material_ui.dart';

import '../../api/protocol_models.dart';
import '../../theme/app_theme.dart';

enum ComposerModelOrigin {
  bundled,
  customProvider,
  customModel,
  localServer,
  acp,
}

enum ComposerModelHealth {
  loaded,
  ready,
  loading,
  stopped,
  unconfigured,
  unknown,
}

class ComposerModelVisual {
  const ComposerModelVisual({
    required this.origin,
    this.monogram,
    required this.health,
    this.statusLabel,
    this.tooltip,
  });

  final ComposerModelOrigin origin;
  final String? monogram;
  final ComposerModelHealth health;
  final String? statusLabel;
  final String? tooltip;

  bool get showLeading =>
      origin != ComposerModelOrigin.bundled ||
      health == ComposerModelHealth.unconfigured;

  bool get showStatusPill =>
      statusLabel != null &&
      statusLabel!.isNotEmpty &&
      (origin != ComposerModelOrigin.bundled ||
          health == ComposerModelHealth.unconfigured ||
          health == ComposerModelHealth.loaded ||
          health == ComposerModelHealth.loading);
}

ComposerModelVisual resolveComposerModelVisual({
  required ProvidersCatalog? catalog,
  String? providerId,
  String? modelId,
  String? backendType,
  String? acpPreset,
}) {
  final effectiveProvider = (providerId != null && providerId.isNotEmpty)
      ? providerId
      : (catalog?.defaultProvider?.isNotEmpty == true
          ? catalog!.defaultProvider
          : null);
  final effectiveModel = (modelId != null && modelId.isNotEmpty)
      ? modelId
      : (catalog?.defaultModel?.isNotEmpty == true
          ? catalog!.defaultModel
          : null);

  ProviderSummary? provider;
  if (effectiveProvider != null && catalog != null) {
    for (final p in catalog.providers) {
      if (p.id == effectiveProvider) {
        provider = p;
        break;
      }
    }
  }

  ModelItem? model;
  if (effectiveModel != null && catalog != null) {
    for (final m in catalog.models) {
      if (m.id == effectiveModel &&
          (effectiveProvider == null || m.provider == effectiveProvider)) {
        model = m;
        break;
      }
    }
  }

  final ComposerModelOrigin origin;
  if (backendType == 'acp' || (acpPreset != null && acpPreset.isNotEmpty)) {
    origin = ComposerModelOrigin.acp;
  } else if (provider?.isCustom == true) {
    origin = ComposerModelOrigin.customProvider;
  } else if (effectiveProvider == 'llama-cpp' ||
      effectiveProvider == 'ollama' ||
      provider?.adapter == 'ollama') {
    origin = ComposerModelOrigin.localServer;
  } else if (model?.isCustom == true) {
    origin = ComposerModelOrigin.customModel;
  } else if (effectiveProvider != null &&
      catalog != null &&
      catalog.providers.isNotEmpty &&
      provider == null) {
    origin = ComposerModelOrigin.customProvider;
  } else if (effectiveModel != null &&
      catalog != null &&
      catalog.models.isNotEmpty &&
      model == null) {
    origin = ComposerModelOrigin.customModel;
  } else {
    origin = ComposerModelOrigin.bundled;
  }

  final loadState = model?.loadState?.trim().toLowerCase();
  final ComposerModelHealth health;
  final String? statusLabel;
  if (loadState == 'loaded') {
    health = ComposerModelHealth.loaded;
    statusLabel = 'loaded';
  } else if (loadState == 'loading') {
    health = ComposerModelHealth.loading;
    statusLabel = 'loading';
  } else if (loadState == 'unloaded' || loadState == 'stopped') {
    health = ComposerModelHealth.stopped;
    statusLabel = loadState;
  } else if (provider != null && !provider.configured) {
    health = ComposerModelHealth.unconfigured;
    statusLabel = 'unset';
  } else if (provider != null && provider.configured) {
    health = ComposerModelHealth.ready;
    statusLabel = switch (origin) {
      ComposerModelOrigin.customProvider ||
      ComposerModelOrigin.customModel =>
        'custom',
      ComposerModelOrigin.localServer =>
        provider.statusBadge.isNotEmpty ? provider.statusBadge : 'local',
      ComposerModelOrigin.acp => 'ACP',
      ComposerModelOrigin.bundled => null,
    };
  } else {
    health = ComposerModelHealth.unknown;
    statusLabel = switch (origin) {
      ComposerModelOrigin.customProvider ||
      ComposerModelOrigin.customModel =>
        'custom',
      ComposerModelOrigin.acp => 'ACP',
      ComposerModelOrigin.localServer => 'local',
      ComposerModelOrigin.bundled => null,
    };
  }

  final providerLabel = provider?.displayName.isNotEmpty == true
      ? provider!.displayName
      : (acpPreset?.isNotEmpty == true
          ? acpPreset!
          : (effectiveProvider ?? ''));

  final adapter = provider?.adapter.isNotEmpty == true ? provider!.adapter : null;
  final baseUrl = provider?.baseUrl?.isNotEmpty == true ? provider!.baseUrl : null;

  final tooltipParts = <String>[];
  final originText = switch (origin) {
    ComposerModelOrigin.customProvider =>
      providerLabel.isNotEmpty
          ? 'Custom provider: $providerLabel'
          : 'Custom provider',
    ComposerModelOrigin.customModel =>
      providerLabel.isNotEmpty ? 'Custom model ($providerLabel)' : 'Custom model',
    ComposerModelOrigin.localServer =>
      providerLabel.isNotEmpty ? 'Local: $providerLabel' : 'Local server',
    ComposerModelOrigin.acp =>
      providerLabel.isNotEmpty ? 'ACP: $providerLabel' : 'ACP',
    ComposerModelOrigin.bundled => providerLabel,
  };
  if (originText.isNotEmpty) {
    tooltipParts.add(originText);
  }
  if (adapter != null && adapter != effectiveProvider) {
    tooltipParts.add(adapter);
  }
  if (baseUrl != null) {
    tooltipParts.add(baseUrl);
  }
  final healthText = switch (health) {
    ComposerModelHealth.loaded => 'loaded',
    ComposerModelHealth.loading => 'loading',
    ComposerModelHealth.stopped => statusLabel ?? 'stopped',
    ComposerModelHealth.unconfigured => 'not configured',
    ComposerModelHealth.ready => 'ready',
    ComposerModelHealth.unknown => null,
  };
  if (healthText != null) {
    tooltipParts.add(healthText);
  }

  return ComposerModelVisual(
    origin: origin,
    monogram: origin == ComposerModelOrigin.customProvider
        ? _providerMonogram(providerLabel)
        : null,
    health: health,
    statusLabel: statusLabel,
    tooltip: tooltipParts.isEmpty ? null : tooltipParts.join(' · '),
  );
}

String? _providerMonogram(String label) {
  final tokens = label
      .trim()
      .split(RegExp(r'[^A-Za-z0-9]+'))
      .where((t) => t.isNotEmpty)
      .toList(growable: false);
  if (tokens.isEmpty) {
    return null;
  }
  if (tokens.length >= 2) {
    return '${tokens[0][0]}${tokens[1][0]}'.toUpperCase();
  }
  final single = tokens[0];
  return (single.length >= 2 ? single.substring(0, 2) : single).toUpperCase();
}

Color _statusDotColor(AppColors colors, ComposerModelHealth health) {
  return switch (health) {
    ComposerModelHealth.loaded || ComposerModelHealth.ready => colors.success,
    ComposerModelHealth.loading ||
    ComposerModelHealth.unconfigured =>
      colors.warning,
    ComposerModelHealth.stopped => colors.destructive,
    ComposerModelHealth.unknown => colors.mutedForeground,
  };
}

class ComposerModelLeading extends StatelessWidget {
  const ComposerModelLeading({
    super.key,
    required this.visual,
  });

  final ComposerModelVisual visual;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    if (visual.origin == ComposerModelOrigin.bundled) {
      if (visual.health == ComposerModelHealth.unconfigured) {
        return Container(
          key: const Key('composer-model-status-dot'),
          width: 7,
          height: 7,
          decoration: BoxDecoration(
            color: colors.warning,
            shape: BoxShape.circle,
          ),
        );
      }
      return const SizedBox.shrink();
    }

    final dotColor = _statusDotColor(colors, visual.health);
    final Widget badge;
    switch (visual.origin) {
      case ComposerModelOrigin.customProvider:
        final monogram = visual.monogram;
        badge = Container(
          key: const Key('composer-model-custom-badge'),
          width: 18,
          height: 18,
          alignment: Alignment.center,
          decoration: BoxDecoration(
            color: colors.activeAccent.withValues(alpha: 0.14),
            borderRadius: BorderRadius.circular(5),
            border: Border.all(
              color: colors.activeAccent.withValues(alpha: 0.35),
            ),
          ),
          child: monogram != null
              ? Text(
                  monogram,
                  style: TextStyle(
                    fontSize: 9.5,
                    fontWeight: FontWeight.w700,
                    height: 1,
                    color: colors.activeAccent,
                  ),
                )
              : Icon(
                  Icons.hub_outlined,
                  size: 11.5,
                  color: colors.activeAccent,
                ),
        );
      case ComposerModelOrigin.customModel:
        badge = Container(
          key: const Key('composer-model-custom-badge'),
          width: 18,
          height: 18,
          alignment: Alignment.center,
          decoration: BoxDecoration(
            color: colors.activeAccent.withValues(alpha: 0.14),
            borderRadius: BorderRadius.circular(5),
            border: Border.all(
              color: colors.activeAccent.withValues(alpha: 0.35),
            ),
          ),
          child: Icon(
            Icons.tune,
            size: 11.5,
            color: colors.activeAccent,
          ),
        );
      case ComposerModelOrigin.localServer:
        badge = Container(
          key: const Key('composer-model-local-badge'),
          width: 18,
          height: 18,
          alignment: Alignment.center,
          decoration: BoxDecoration(
            color: colors.secondary,
            borderRadius: BorderRadius.circular(5),
            border: Border.all(color: colors.border),
          ),
          child: Icon(
            Icons.memory_outlined,
            size: 11.5,
            color: colors.foreground,
          ),
        );
      case ComposerModelOrigin.acp:
        badge = Container(
          key: const Key('composer-model-acp-badge'),
          width: 18,
          height: 18,
          alignment: Alignment.center,
          decoration: BoxDecoration(
            color: colors.secondary,
            borderRadius: BorderRadius.circular(5),
            border: Border.all(color: colors.border),
          ),
          child: Icon(
            Icons.terminal_outlined,
            size: 11.5,
            color: colors.foreground,
          ),
        );
      case ComposerModelOrigin.bundled:
        return const SizedBox.shrink();
    }

    return SizedBox(
      width: 18,
      height: 18,
      child: Stack(
        clipBehavior: Clip.none,
        children: [
          badge,
          Positioned(
            right: -1,
            bottom: -1,
            child: Container(
              key: const Key('composer-model-status-dot'),
              width: 6,
              height: 6,
              decoration: BoxDecoration(
                color: dotColor,
                shape: BoxShape.circle,
                border: Border.all(color: colors.surfaceInput, width: 1),
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class ComposerModelStatusPill extends StatelessWidget {
  const ComposerModelStatusPill({
    super.key,
    required this.visual,
  });

  final ComposerModelVisual visual;

  @override
  Widget build(BuildContext context) {
    if (!visual.showStatusPill) {
      return const SizedBox.shrink();
    }
    final colors = AppColors.of(context);
    final label = visual.statusLabel!;
    final (Color bg, Color fg) = switch (visual.health) {
      ComposerModelHealth.loaded => (
          colors.success.withValues(alpha: 0.14),
          colors.success,
        ),
      ComposerModelHealth.loading ||
      ComposerModelHealth.unconfigured => (
          colors.warning.withValues(alpha: 0.14),
          colors.warning,
        ),
      ComposerModelHealth.stopped => (
          colors.secondary,
          colors.mutedForeground,
        ),
      _ when (visual.origin == ComposerModelOrigin.customProvider ||
                  visual.origin == ComposerModelOrigin.customModel) &&
              label == 'custom' => (
          colors.activeAccent.withValues(alpha: 0.12),
          colors.activeAccent,
        ),
      _ => (colors.secondary, colors.mutedForeground),
    };

    return Container(
      key: const Key('composer-model-status-pill'),
      padding: const EdgeInsets.symmetric(horizontal: 5, vertical: 1),
      decoration: BoxDecoration(
        color: bg,
        borderRadius: AppRadii.radiusSm,
      ),
      child: Text(
        label,
        style: AppTypography.monoStyle(
          10,
          color: fg,
          fontWeight: FontWeight.w500,
          height: 1.2,
        ),
      ),
    );
  }
}
