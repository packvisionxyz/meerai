import 'package:material_ui/material_ui.dart';

import '../../api/protocol_models.dart';
import '../../theme/app_theme.dart';
import '../widgets/app_banner.dart';
import '../widgets/search_field.dart';
import '../widgets/select.dart';
import '../widgets/shells.dart';
import '../widgets/status_badge.dart';
import '../widgets/tap_surface.dart';

String formatContextWindowShort(int tokens) {
  if (tokens >= 1000000) {
    final m = tokens / 1000000;
    return '${m.toStringAsFixed(m >= 10 || m == m.roundToDouble() ? 0 : 1)}M';
  }
  if (tokens >= 1000) {
    return '${(tokens / 1000).round()}K';
  }
  return '$tokens';
}

String providerStatusLabel(ProviderSummary provider) {
  if (provider.configured) {
    return provider.statusBadge.isNotEmpty ? provider.statusBadge : 'Connected';
  }
  if (provider.authKind == 'none' ||
      provider.id == 'ollama' ||
      provider.id == 'llama-cpp' ||
      provider.id == 'mlx') {
    return 'Not running';
  }
  return 'Not configured';
}

class ProviderStatusDot extends StatelessWidget {
  const ProviderStatusDot({super.key, required this.configured, this.size = 6});

  final bool configured;
  final double size;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Container(
      width: size,
      height: size,
      decoration: BoxDecoration(
        color: configured
            ? colors.success
            : colors.mutedForeground.withValues(alpha: 0.3),
        shape: BoxShape.circle,
      ),
    );
  }
}

class ModelMetaBadges extends StatelessWidget {
  const ModelMetaBadges({super.key, required this.model});

  final ModelItem model;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        if (model.loadState != null && model.loadState!.isNotEmpty) ...[
          Text(
            model.loadState!,
            style: AppTypography.monoStyle(
              12.0,
              color: model.loadState == 'loaded'
                  ? colors.success
                  : colors.mutedForeground,
            ),
          ),
          const SizedBox(width: 6),
        ],
        if (model.supportsReasoning)
          Tooltip(
            message: 'Supports reasoning',
            child: Padding(
              padding: const EdgeInsets.only(left: 4),
              child: Icon(
                Icons.memory,
                size: 14,
                color: colors.mutedForeground,
              ),
            ),
          ),
        if (model.supportsVision)
          Tooltip(
            message: 'Supports vision',
            child: Padding(
              padding: const EdgeInsets.only(left: 6),
              child: Icon(
                Icons.visibility_outlined,
                size: 14,
                color: colors.mutedForeground,
              ),
            ),
          ),
        if (model.supportsTools)
          Tooltip(
            message: 'Supports tools',
            child: Padding(
              padding: const EdgeInsets.only(left: 6),
              child: Icon(
                Icons.build_outlined,
                size: 13,
                color: colors.mutedForeground,
              ),
            ),
          ),
        if (model.contextWindowTokens != null) ...[
          const SizedBox(width: 8),
          SizedBox(
            width: 44,
            child: Text(
              formatContextWindowShort(model.contextWindowTokens!),
              textAlign: TextAlign.right,
              style: AppTypography.monoStyle(
                12.5,
                color: colors.mutedForeground,
              ),
            ),
          ),
        ],
      ],
    );
  }
}

Future<String?> showProviderModelPairPickerDialog(
  BuildContext context, {
  required ProvidersCatalog catalog,
  String? currentValue,
  String title = 'Choose model',
}) {
  return showDialog<String>(
    context: context,
    builder: (_) => _ProviderModelPairDialog(
      catalog: catalog,
      currentValue: currentValue,
      title: title,
    ),
  );
}

class _ProviderModelPairDialog extends StatefulWidget {
  const _ProviderModelPairDialog({
    required this.catalog,
    required this.currentValue,
    required this.title,
  });

  final ProvidersCatalog catalog;
  final String? currentValue;
  final String title;

  @override
  State<_ProviderModelPairDialog> createState() =>
      _ProviderModelPairDialogState();
}

class _ProviderModelPairDialogState extends State<_ProviderModelPairDialog> {
  final TextEditingController _searchCtrl = TextEditingController();
  final TextEditingController _customCtrl = TextEditingController();
  String _providerFilter = '';
  String? _selected;

  @override
  void initState() {
    super.initState();
    final initial = widget.currentValue?.trim() ?? '';
    if (initial.isNotEmpty) {
      _selected = initial;
      _customCtrl.text = initial;
    }
  }

  @override
  void dispose() {
    _searchCtrl.dispose();
    _customCtrl.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final query = _searchCtrl.text.trim().toLowerCase();
    final configuredMap = {
      for (final p in widget.catalog.providers) p.id: p.configured,
    };
    final providers = List<ProviderSummary>.from(widget.catalog.providers)
      ..sort((a, b) {
        if (a.configured != b.configured) return a.configured ? -1 : 1;
        return a.displayName.compareTo(b.displayName);
      });
    final models =
        widget.catalog.models.where((m) {
          if (_providerFilter.isNotEmpty && m.provider != _providerFilter) {
            return false;
          }
          if (query.isEmpty) return true;
          return m.id.toLowerCase().contains(query) ||
              m.displayName.toLowerCase().contains(query) ||
              m.provider.toLowerCase().contains(query);
        }).toList()..sort((a, b) {
          final ac = configuredMap[a.provider] == true ? 0 : 1;
          final bc = configuredMap[b.provider] == true ? 0 : 1;
          if (ac != bc) return ac.compareTo(bc);
          if (a.provider != b.provider) return a.provider.compareTo(b.provider);
          return a.id.compareTo(b.id);
        });
    final customRaw = _customCtrl.text.trim();
    final customValue = customRaw.contains('/')
        ? customRaw
        : (customRaw.isNotEmpty && _providerFilter.isNotEmpty
              ? '$_providerFilter/$customRaw'
              : null);

    return DialogShell(
      title: widget.title,
      subtitle: 'Select a provider/model pair or type a custom one.',
      icon: Icons.tune_outlined,
      maxWidth: 680,
      maxHeight: 640,
      footer: Row(
        children: [
          Expanded(
            child: TextField(
              key: const Key('pair-picker-custom-input'),
              controller: _customCtrl,
              style: AppTypography.monoStyle(13.5, color: colors.foreground),
              decoration: const InputDecoration(
                hintText: 'Custom provider/model',
                isDense: true,
              ),
              onChanged: (v) => setState(
                () => _selected = v.trim().isEmpty ? null : v.trim(),
              ),
              onSubmitted: (v) {
                final trimmed = v.trim();
                if (trimmed.isNotEmpty) {
                  final resolved = trimmed.contains('/')
                      ? trimmed
                      : (_providerFilter.isNotEmpty
                            ? '$_providerFilter/$trimmed'
                            : trimmed);
                  Navigator.of(context).pop(resolved);
                }
              },
            ),
          ),
          const SizedBox(width: AppSpacing.sm),
          TextButton(
            onPressed: () => Navigator.of(context).pop(''),
            child: const Text('Clear'),
          ),
          const SizedBox(width: AppSpacing.sm),
          TextButton(
            onPressed: () => Navigator.of(context).pop(),
            child: const Text('Cancel'),
          ),
          const SizedBox(width: AppSpacing.sm),
          FilledButton(
            onPressed: _selected == null || _selected!.isEmpty
                ? null
                : () {
                    final resolved = _selected == customRaw
                        ? (customValue ?? _selected)
                        : _selected;
                    Navigator.of(context).pop(resolved);
                  },
            child: const Text('Use model'),
          ),
        ],
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Padding(
            padding: const EdgeInsets.fromLTRB(20, 12, 20, 10),
            child: Row(
              children: [
                Expanded(
                  child: SearchField(
                    controller: _searchCtrl,
                    autofocus: true,
                    hintText: 'Search models…',
                    onChanged: (_) => setState(() {}),
                  ),
                ),
                const SizedBox(width: AppSpacing.sm),
                SizedBox(
                  width: 180,
                  child: Select<String>(
                    value: _providerFilter,
                    options: [
                      const SelectOption(value: '', label: 'All providers'),
                      for (final p in providers)
                        SelectOption(value: p.id, label: p.displayName),
                    ],
                    onChanged: (v) => setState(() => _providerFilter = v ?? ''),
                  ),
                ),
              ],
            ),
          ),
          Expanded(
            child: models.isEmpty && customValue == null
                ? Center(
                    child: Padding(
                      padding: const EdgeInsets.all(24),
                      child: AppBanner(
                        tone: AppTone.info,
                        message: 'No matching models. Type provider/model below to use a custom model.',
                      ),
                    ),
                  )
                : ListView(
                    padding: const EdgeInsets.fromLTRB(12, 0, 12, 12),
                    children: [
                      if (customValue != null &&
                          !models.any(
                            (m) => '${m.provider}/${m.id}' == customValue,
                          )) ...[
                        _pairRow(
                          context,
                          value: customValue,
                          title: customValue,
                          subtitle: 'Custom model',
                          badge: null,
                        ),
                        const SizedBox(height: 4),
                      ],
                      for (final m in models)
                        _pairRow(
                          context,
                          value: '${m.provider}/${m.id}',
                          title: m.displayName,
                          subtitle: m.displayName != m.id
                              ? '${m.provider}/${m.id}'
                              : m.provider,
                          model: m,
                          badge: configuredMap[m.provider] == true
                              ? 'ready'
                              : null,
                        ),
                    ],
                  ),
          ),
        ],
      ),
    );
  }

  Widget _pairRow(
    BuildContext context, {
    required String value,
    required String title,
    required String subtitle,
    required String? badge,
    ModelItem? model,
  }) {
    final colors = AppColors.of(context);
    final selected = _selected == value;
    return Padding(
      padding: const EdgeInsets.only(bottom: 2),
      child: TapSurface(
        borderRadius: AppRadii.radiusMd,
        selected: selected,
        selectedColor: colors.sidebarAccent,
        onTap: () => setState(() {
          _selected = value;
          _customCtrl.text = value;
        }),
        onDoubleTap: () => Navigator.of(context).pop(value),
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 7),
          child: Row(
            children: [
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Text(
                      title,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                        fontSize: 13.5,
                        fontWeight: FontWeight.w500,
                        color: colors.foreground,
                      ),
                    ),
                    Text(
                      subtitle,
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
              if (model != null) ModelMetaBadges(model: model),
              if (badge != null) ...[
                const SizedBox(width: 6),
                StatusBadge(label: badge, tone: AppTone.success),
              ],
              SizedBox(
                width: 22,
                child: selected
                    ? Icon(Icons.check, size: 15, color: colors.activeAccent)
                    : null,
              ),
            ],
          ),
        ),
      ),
    );
  }
}
