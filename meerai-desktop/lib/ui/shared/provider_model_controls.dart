import 'dart:async';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../../api/protocol_models.dart';
import '../../theme/app_theme.dart';
import '../widgets/app_banner.dart';
import '../widgets/app_icons.dart';
import '../widgets/app_spinner.dart';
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

bool providerSupportsProbe(ProviderSummary? provider) {
  if (provider == null) return false;
  if (provider.id == 'llama-cpp' ||
      provider.id == 'mlx' ||
      provider.id == 'ollama') {
    return true;
  }
  return provider.isCustom &&
      (provider.adapter == 'openai' ||
          provider.adapter == 'openai_resp' ||
          provider.adapter == 'ollama') &&
      (provider.baseUrl?.trim().isNotEmpty == true);
}

class ProbeModelsButton extends StatelessWidget {
  const ProbeModelsButton({
    super.key,
    required this.probing,
    required this.onPressed,
    this.label = 'Probe',
    this.probingLabel = 'Probing…',
  });

  final bool probing;
  final VoidCallback? onPressed;
  final String label;
  final String probingLabel;

  @override
  Widget build(BuildContext context) {
    return OutlinedButton.icon(
      style: AppButtonStyles.fieldOutlined(context),
      onPressed: probing ? null : onPressed,
      icon: probing
          ? const AppSpinner.button()
          : const Icon(Icons.radar, size: 14),
      label: Text(probing ? probingLabel : label),
    );
  }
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

List<ModelItem> filterAndRankModels(
  List<ModelItem> models,
  String query, {
  Map<String, bool>? configuredMap,
}) {
  final trimmed = query.trim().toLowerCase();
  final tokens = trimmed.isEmpty
      ? const <String>[]
      : trimmed.split(RegExp(r'\s+')).where((t) => t.isNotEmpty).toList();

  int matchRank(ModelItem model) {
    if (tokens.isEmpty) return 0;
    final id = model.id.toLowerCase();
    final name = model.displayName.toLowerCase();
    final prov = model.provider.toLowerCase();
    final haystack = '$prov/$id $name';
    for (final token in tokens) {
      if (!haystack.contains(token)) return -1;
    }
    if (id == trimmed || name == trimmed || '$prov/$id' == trimmed) return 0;
    final slash = id.lastIndexOf('/');
    final slug = slash >= 0 && slash < id.length - 1
        ? id.substring(slash + 1)
        : id;
    if (id.startsWith(trimmed) ||
        slug.startsWith(trimmed) ||
        name.startsWith(trimmed)) {
      return 1;
    }
    final words = haystack.split(RegExp(r'[/_\-.\s:]+'));
    if (tokens.every((token) => words.any((w) => w.startsWith(token)))) {
      return 2;
    }
    return 3;
  }

  final scored = <(int, ModelItem)>[];
  for (final model in models) {
    final rank = matchRank(model);
    if (rank >= 0) {
      scored.add((rank, model));
    }
  }
  scored.sort((a, b) {
    if (a.$1 != b.$1) return a.$1.compareTo(b.$1);
    if (configuredMap != null) {
      final ac = configuredMap[a.$2.provider] == true ? 0 : 1;
      final bc = configuredMap[b.$2.provider] == true ? 0 : 1;
      if (ac != bc) return ac.compareTo(bc);
    }
    final byProv = a.$2.provider.compareTo(b.$2.provider);
    if (byProv != 0) return byProv;
    return a.$2.id.compareTo(b.$2.id);
  });
  return [for (final item in scored) item.$2];
}

String formatEffortDisplay(String? effort) {
  return switch (effort?.trim().toLowerCase()) {
    'low' => 'Low',
    'medium' => 'Medium',
    'high' => 'High',
    'extrahigh' || 'xhigh' => 'Extra High',
    'max' => 'Max',
    _ => 'Auto (Medium)',
  };
}

String? providerDisplayName(ProvidersCatalog? catalog, String? providerId) {
  final id = providerId?.trim() ?? '';
  if (id.isEmpty) return null;
  for (final p in catalog?.providers ?? const <ProviderSummary>[]) {
    if (p.id == id && p.displayName.trim().isNotEmpty) {
      return p.displayName;
    }
  }
  return id;
}

String formatInheritedOptionLabel(String scopeLabel, String? resolvedValue) {
  final value = resolvedValue?.trim() ?? '';
  return value.isNotEmpty ? '$scopeLabel · $value' : '$scopeLabel (not set)';
}

class EffectiveModelSummaryBar extends StatelessWidget {
  const EffectiveModelSummaryBar({
    super.key,
    required this.catalog,
    required this.effectiveProviderId,
    required this.effectiveModelId,
    this.effectiveEffort,
    required this.isOverride,
    required this.inheritedSourceLabel,
    this.onReset,
    this.compact = false,
  });

  final ProvidersCatalog? catalog;
  final String? effectiveProviderId;
  final String? effectiveModelId;
  final String? effectiveEffort;
  final bool isOverride;
  final String inheritedSourceLabel;
  final VoidCallback? onReset;
  final bool compact;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final providerId = effectiveProviderId?.trim() ?? '';
    final modelId = effectiveModelId?.trim() ?? '';
    final hasModel = modelId.isNotEmpty;
    ProviderSummary? providerSummary;
    if (providerId.isNotEmpty) {
      for (final p in catalog?.providers ?? const <ProviderSummary>[]) {
        if (p.id == providerId) {
          providerSummary = p;
          break;
        }
      }
    }
    ModelItem? modelItem;
    if (providerId.isNotEmpty && modelId.isNotEmpty) {
      for (final m in catalog?.models ?? const <ModelItem>[]) {
        if (m.provider == providerId && m.id == modelId) {
          modelItem = m;
          break;
        }
      }
    }
    final provLabel = providerSummary?.displayName ?? providerId;
    final badgeLabel = !hasModel
        ? 'Not set'
        : (isOverride
              ? 'Custom override'
              : 'Inherited · $inheritedSourceLabel');
    final badgeTone = !hasModel
        ? AppTone.warning
        : (isOverride ? AppTone.info : AppTone.neutral);
    final effortText = 'Effort: ${formatEffortDisplay(effectiveEffort)}';

    return Container(
      padding: EdgeInsets.symmetric(
        horizontal: compact ? 10 : 12,
        vertical: compact ? 8 : 10,
      ),
      decoration: BoxDecoration(
        color: colors.secondary.withValues(alpha: 0.65),
        borderRadius: AppRadii.radiusMd,
        border: Border.all(color: colors.border),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              StatusBadge(label: badgeLabel, tone: badgeTone),
              const Spacer(),
              if (isOverride && onReset != null)
                TextButton(
                  style: AppButtonStyles.compactText(context),
                  onPressed: onReset,
                  child: const Text('Reset'),
                ),
            ],
          ),
          SizedBox(height: compact ? 6 : 8),
          Wrap(
            spacing: 8,
            runSpacing: 6,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              if (hasModel) ...[
                Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    if (providerId.isNotEmpty) ...[
                      ProviderStatusDot(
                        configured: providerSummary?.configured ?? false,
                        size: 7,
                      ),
                      const SizedBox(width: 6),
                      Text(
                        provLabel,
                        style: TextStyle(
                          fontSize: compact ? 12.5 : 13.0,
                          fontWeight: FontWeight.w600,
                          color: colors.foreground,
                        ),
                      ),
                      Padding(
                        padding: const EdgeInsets.symmetric(horizontal: 4),
                        child: Text(
                          '/',
                          style: AppTypography.monoStyle(
                            compact ? 12.0 : 12.5,
                            color: colors.mutedForeground,
                          ),
                        ),
                      ),
                    ],
                    Flexible(
                      child: Text(
                        modelId,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: AppTypography.monoStyle(
                          compact ? 12.0 : 12.5,
                          color: colors.foreground,
                        ),
                      ),
                    ),
                  ],
                ),
                Container(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 7,
                    vertical: 2,
                  ),
                  decoration: BoxDecoration(
                    color: colors.card,
                    borderRadius: AppRadii.radiusFull,
                    border: Border.all(color: colors.border),
                  ),
                  child: Text(
                    effortText,
                    style: AppTypography.monoStyle(
                      12.0,
                      color: colors.mutedForeground,
                    ),
                  ),
                ),
                if (modelItem != null && !compact)
                  ModelMetaBadges(model: modelItem),
              ] else
                Text(
                  'No default model configured',
                  style: AppTypography.caption(colors.mutedForeground),
                ),
            ],
          ),
        ],
      ),
    );
  }
}

class ModelAutocompleteField extends StatefulWidget {
  const ModelAutocompleteField({
    super.key,
    this.fieldKey,
    required this.models,
    required this.value,
    required this.onChanged,
    this.emptyOptionLabel,
    this.hint,
    this.allowCustomValue = false,
    this.dense = false,
    this.enabled = true,
  });

  final Key? fieldKey;
  final List<ModelItem> models;
  final String value;
  final ValueChanged<String> onChanged;
  final String? emptyOptionLabel;
  final String? hint;
  final bool allowCustomValue;
  final bool dense;
  final bool enabled;

  @override
  State<ModelAutocompleteField> createState() => _ModelAutocompleteFieldState();
}

class _ModelAutocompleteFieldState extends State<ModelAutocompleteField> {
  final OverlayPortalController _overlayController = OverlayPortalController();
  final Object _tapRegionGroup = Object();
  final TextEditingController _controller = TextEditingController();
  final FocusNode _focusNode = FocusNode();
  final ScrollController _listScrollCtrl = ScrollController();

  bool _isOpen = false;
  bool _isSearching = false;
  bool _hovered = false;
  String _query = '';
  int _highlightedIndex = 0;

  @override
  void initState() {
    super.initState();
    _syncTextFromValue();
    _focusNode.addListener(_onFocusChanged);
  }

  @override
  void didUpdateWidget(covariant ModelAutocompleteField oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (!_isSearching &&
        (oldWidget.value != widget.value ||
            oldWidget.models != widget.models ||
            oldWidget.emptyOptionLabel != widget.emptyOptionLabel)) {
      _syncTextFromValue();
    }
    if (!widget.enabled && _isOpen) {
      _closeOverlay(restoreText: true);
    }
  }

  @override
  void dispose() {
    _focusNode.removeListener(_onFocusChanged);
    _focusNode.dispose();
    _controller.dispose();
    _listScrollCtrl.dispose();
    super.dispose();
  }

  ModelItem? _findModel(String id) {
    if (id.isEmpty) return null;
    for (final m in widget.models) {
      if (m.id == id) return m;
    }
    return null;
  }

  String _formatModelLabel(ModelItem m) {
    return m.contextWindowTokens != null
        ? '${m.displayName} · ${formatContextWindowShort(m.contextWindowTokens!)}'
        : m.displayName;
  }

  String _displayTextForCurrent() {
    if (widget.value.isEmpty) {
      return widget.emptyOptionLabel ?? '';
    }
    final match = _findModel(widget.value);
    return match != null ? _formatModelLabel(match) : widget.value;
  }

  void _syncTextFromValue() {
    final display = _displayTextForCurrent();
    if (_controller.text != display) {
      _controller.value = TextEditingValue(
        text: display,
        selection: TextSelection.collapsed(offset: display.length),
      );
    }
  }

  void _onFocusChanged() {
    if (!mounted) return;
    if (_focusNode.hasFocus) {
      if (widget.enabled && !_isOpen) {
        _openOverlay();
      }
    } else {
      if (_isOpen) {
        _closeOverlay(restoreText: true);
      } else if (_isSearching) {
        setState(() {
          _isSearching = false;
          _query = '';
          _syncTextFromValue();
        });
      }
    }
  }

  List<ModelItem> get _filteredModels =>
      filterAndRankModels(widget.models, _query);

  bool get _hasEmptyOption =>
      widget.emptyOptionLabel != null &&
      widget.emptyOptionLabel!.isNotEmpty &&
      (_query.trim().isEmpty ||
          widget.emptyOptionLabel!.toLowerCase().contains(
            _query.trim().toLowerCase(),
          ));

  String? get _customCandidate {
    if (!widget.allowCustomValue) return null;
    final trimmed = _query.trim();
    if (trimmed.isEmpty) return null;
    final exists = widget.models.any(
      (m) => m.id.toLowerCase() == trimmed.toLowerCase(),
    );
    return exists ? null : trimmed;
  }

  int _totalOptionCount(
    List<ModelItem> filtered,
    bool hasEmpty,
    String? custom,
  ) {
    return (hasEmpty ? 1 : 0) + filtered.length + (custom != null ? 1 : 0);
  }

  void _openOverlay() {
    if (!widget.enabled || _isOpen) return;
    final filtered = widget.models;
    var initialIndex = 0;
    if (widget.value.isNotEmpty) {
      final found = filtered.indexWhere((m) => m.id == widget.value);
      if (found >= 0) {
        initialIndex =
            (widget.emptyOptionLabel?.isNotEmpty == true ? 1 : 0) + found;
      }
    }
    setState(() {
      _isOpen = true;
      _isSearching = true;
      _query = '';
      _highlightedIndex = initialIndex;
      _controller.clear();
    });
    _overlayController.show();
    WidgetsBinding.instance.addPostFrameCallback((_) {
      _scrollHighlightedIntoView();
    });
  }

  void _hideOverlay() {
    if (_overlayController.isShowing) {
      _overlayController.hide();
    }
  }

  void _closeOverlay({bool restoreText = true}) {
    _hideOverlay();
    if (!mounted) return;
    setState(() {
      _isOpen = false;
      _isSearching = false;
      _query = '';
      if (restoreText) {
        _syncTextFromValue();
      }
    });
  }

  void _commitValue(String nextValue) {
    _hideOverlay();
    if (mounted) {
      setState(() {
        _isOpen = false;
        _isSearching = false;
        _query = '';
      });
    }
    widget.onChanged(nextValue);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) return;
      _syncTextFromValue();
      _focusNode.unfocus();
    });
  }

  void _scrollHighlightedIntoView() {
    if (!_listScrollCtrl.hasClients) return;
    final rowHeight = widget.dense ? 32.0 : 38.0;
    final target = (_highlightedIndex * rowHeight).clamp(
      0.0,
      _listScrollCtrl.position.maxScrollExtent,
    );
    final viewport = _listScrollCtrl.position.viewportDimension;
    final current = _listScrollCtrl.offset;
    if (target < current) {
      _listScrollCtrl.jumpTo(target);
    } else if (target + rowHeight > current + viewport) {
      _listScrollCtrl.jumpTo(target + rowHeight - viewport);
    }
  }

  KeyEventResult _handleKeyEvent(FocusNode _, KeyEvent event) {
    if (event is! KeyDownEvent && event is! KeyRepeatEvent) {
      return KeyEventResult.ignored;
    }
    final key = event.logicalKey;
    if (!_isOpen) {
      if (event is KeyDownEvent &&
          (key == LogicalKeyboardKey.arrowDown ||
              key == LogicalKeyboardKey.enter)) {
        _openOverlay();
        return KeyEventResult.handled;
      }
      return KeyEventResult.ignored;
    }

    final filtered = _filteredModels;
    final hasEmpty = _hasEmptyOption;
    final custom = _customCandidate;
    final total = _totalOptionCount(filtered, hasEmpty, custom);

    if (key == LogicalKeyboardKey.escape) {
      _closeOverlay(restoreText: true);
      _focusNode.unfocus();
      return KeyEventResult.handled;
    }
    if (key == LogicalKeyboardKey.arrowDown && total > 0) {
      setState(() {
        _highlightedIndex = (_highlightedIndex + 1) % total;
      });
      _scrollHighlightedIntoView();
      return KeyEventResult.handled;
    }
    if (key == LogicalKeyboardKey.arrowUp && total > 0) {
      setState(() {
        _highlightedIndex = (_highlightedIndex - 1 + total) % total;
      });
      _scrollHighlightedIntoView();
      return KeyEventResult.handled;
    }
    if (event is KeyDownEvent && key == LogicalKeyboardKey.tab && total > 0) {
      final idx = _highlightedIndex.clamp(0, total - 1);
      final emptyCount = hasEmpty ? 1 : 0;
      if (idx >= emptyCount && idx < emptyCount + filtered.length) {
        final targetId = filtered[idx - emptyCount].id;
        _controller.value = TextEditingValue(
          text: targetId,
          selection: TextSelection.collapsed(offset: targetId.length),
        );
        setState(() {
          _query = targetId;
          _highlightedIndex = 0;
        });
        return KeyEventResult.handled;
      }
    }
    if (event is KeyDownEvent &&
        (key == LogicalKeyboardKey.enter ||
            key == LogicalKeyboardKey.numpadEnter)) {
      if (total > 0) {
        final idx = _highlightedIndex.clamp(0, total - 1);
        final emptyCount = hasEmpty ? 1 : 0;
        if (hasEmpty && idx == 0) {
          _commitValue('');
        } else if (idx < emptyCount + filtered.length) {
          _commitValue(filtered[idx - emptyCount].id);
        } else if (custom != null) {
          _commitValue(custom);
        }
        return KeyEventResult.handled;
      }
      if (custom != null) {
        _commitValue(custom);
        return KeyEventResult.handled;
      }
    }
    return KeyEventResult.ignored;
  }

  Widget _buildHighlightedText(
    String text,
    AppColors colors,
    double fontSize,
  ) {
    final trimmed = _query.trim().toLowerCase();
    final baseStyle = AppTypography.monoStyle(
      fontSize,
      color: colors.foreground,
    );
    if (trimmed.isEmpty) {
      return Text(
        text,
        maxLines: 1,
        overflow: TextOverflow.ellipsis,
        style: baseStyle,
      );
    }
    final tokens = trimmed.split(RegExp(r'\s+')).where((t) => t.isNotEmpty);
    final lower = text.toLowerCase();
    final spans = <TextSpan>[];
    final matched = List<bool>.filled(text.length, false);
    for (final token in tokens) {
      var start = 0;
      while (true) {
        final idx = lower.indexOf(token, start);
        if (idx < 0) break;
        for (var i = idx; i < idx + token.length; i++) {
          matched[i] = true;
        }
        start = idx + token.length;
      }
    }
    var i = 0;
    while (i < text.length) {
      final isHit = matched[i];
      var j = i + 1;
      while (j < text.length && matched[j] == isHit) {
        j++;
      }
      spans.add(
        TextSpan(
          text: text.substring(i, j),
          style: isHit
              ? baseStyle.copyWith(
                  fontWeight: FontWeight.w700,
                  color: colors.activeAccent,
                )
              : baseStyle,
        ),
      );
      i = j;
    }
    return RichText(
      maxLines: 1,
      overflow: TextOverflow.ellipsis,
      text: TextSpan(children: spans),
    );
  }

  double _measureTextWidth(String text, TextStyle style) {
    final painter = TextPainter(
      text: TextSpan(text: text, style: style),
      maxLines: 1,
      textDirection: Directionality.of(context),
    )..layout();
    return painter.width;
  }

  double _measureMetaWidth(ModelItem model) {
    var width = 22.0 + 6.0;
    if (model.loadState != null && model.loadState!.isNotEmpty) {
      width +=
          _measureTextWidth(
            model.loadState!,
            AppTypography.monoStyle(12.0),
          ) +
          6.0;
    }
    if (model.supportsReasoning) width += 18.0;
    if (model.supportsVision) width += 20.0;
    if (model.supportsTools) width += 19.0;
    if (model.contextWindowTokens != null) width += 52.0;
    if (model.id == widget.value) width += 20.0;
    return width;
  }

  double _measureDropdownWidth(
    List<ModelItem> filtered,
    bool hasEmpty,
    String? custom,
    double fontSize,
    double minWidth,
  ) {
    final labelStyle = AppTypography.monoStyle(
      fontSize,
    ).copyWith(fontWeight: FontWeight.w700);
    var widest = minWidth;
    if (hasEmpty && widget.emptyOptionLabel != null) {
      final w =
          _measureTextWidth(
            widget.emptyOptionLabel!,
            TextStyle(fontSize: fontSize),
          ) +
          48.0;
      if (w > widest) widest = w;
    }
    for (final model in filtered) {
      final w =
          _measureTextWidth(model.displayName, labelStyle) +
          _measureMetaWidth(model) +
          8.0;
      if (w > widest) widest = w;
    }
    if (custom != null) {
      final w =
          _measureTextWidth('Use custom model "$custom"', labelStyle) + 48.0;
      if (w > widest) widest = w;
    }
    return widest;
  }

  Widget _buildOverlay(
    BuildContext overlayContext,
    OverlayChildLayoutInfo info,
  ) {
    final colors = AppColors.of(context);
    final size = info.childSize;
    final topLeft = MatrixUtils.transformPoint(
      info.childPaintTransform,
      Offset.zero,
    );
    final overlayWidth = info.overlaySize.width;
    final overlayHeight = info.overlaySize.height;
    const maxDropdownHeight = 300.0;
    const maxDropdownWidth = 720.0;
    final spaceBelow = overlayHeight - (topLeft.dy + size.height) - 12;
    final spaceAbove = topLeft.dy - 12;
    final openAbove = spaceBelow < 180 && spaceAbove > spaceBelow;
    final dropdownMaxHeight = (openAbove ? spaceAbove : spaceBelow)
        .clamp(120.0, maxDropdownHeight)
        .toDouble();

    final filtered = _filteredModels;
    final hasEmpty = _hasEmptyOption;
    final custom = _customCandidate;
    final total = _totalOptionCount(filtered, hasEmpty, custom);
    final rowHeight = widget.dense ? 32.0 : 38.0;
    final fontSize = widget.dense ? 12.5 : 13.0;
    final emptyCount = hasEmpty ? 1 : 0;
    final availableWidth = (overlayWidth - 24).clamp(160.0, maxDropdownWidth);
    final preferredWidth = _measureDropdownWidth(
      filtered,
      hasEmpty,
      custom,
      fontSize,
      size.width,
    );
    final dropdownWidth = preferredWidth.clamp(
      size.width.clamp(0.0, availableWidth),
      availableWidth,
    );
    final maxLeft = (overlayWidth - 12 - dropdownWidth).clamp(
      12.0,
      double.infinity,
    );
    final left = topLeft.dx.clamp(12.0, maxLeft);

    return Positioned(
      left: left,
      top: openAbove ? null : topLeft.dy + size.height + 4,
      bottom: openAbove ? overlayHeight - topLeft.dy + 4 : null,
      child: TapRegion(
        groupId: _tapRegionGroup,
        onTapOutside: (_) {
          if (_isOpen) {
            _closeOverlay(restoreText: true);
            _focusNode.unfocus();
          }
        },
        child: ExcludeFocus(
          child: Material(
            color: Colors.transparent,
            child: Container(
              width: dropdownWidth,
              constraints: BoxConstraints(maxHeight: dropdownMaxHeight),
              decoration: BoxDecoration(
                color: colors.popover,
                borderRadius: AppRadii.radiusLg,
                border: Border.all(color: colors.modalEdge),
                boxShadow: [
                  BoxShadow(
                    blurRadius: 18,
                    offset: const Offset(0, 6),
                    color: colors.ambientShadow,
                  ),
                ],
              ),
              clipBehavior: Clip.antiAlias,
              child: total == 0
                  ? Padding(
                      padding: const EdgeInsets.symmetric(
                        horizontal: 12,
                        vertical: 14,
                      ),
                      child: Text(
                        widget.models.isEmpty
                            ? 'No models available.'
                            : 'No matching models.',
                        style: AppTypography.caption(colors.mutedForeground),
                      ),
                    )
                  : ListView.builder(
                      controller: _listScrollCtrl,
                      padding: const EdgeInsets.symmetric(vertical: 4),
                      shrinkWrap: true,
                      itemCount: total,
                      itemExtent: rowHeight,
                      itemBuilder: (ctx, index) {
                        final highlighted = index == _highlightedIndex;
                        if (hasEmpty && index == 0) {
                          final selected = widget.value.isEmpty;
                          return TapSurface(
                            borderRadius: BorderRadius.zero,
                            selected: highlighted || selected,
                            selectedColor: highlighted
                                ? colors.sidebarAccent
                                : colors.hoverSurface,
                            onTap: () => _commitValue(''),
                            child: Padding(
                              padding: const EdgeInsets.symmetric(
                                horizontal: 11,
                              ),
                              child: Row(
                                children: [
                                  Expanded(
                                    child: Text(
                                      widget.emptyOptionLabel!,
                                      maxLines: 1,
                                      overflow: TextOverflow.ellipsis,
                                      style: TextStyle(
                                        fontSize: fontSize,
                                        color: colors.mutedForeground,
                                      ),
                                    ),
                                  ),
                                  if (selected)
                                    Icon(
                                      Icons.check,
                                      size: 14,
                                      color: colors.foreground,
                                    ),
                                ],
                              ),
                            ),
                          );
                        }
                        if (index < emptyCount + filtered.length) {
                          final model = filtered[index - emptyCount];
                          final selected = model.id == widget.value;
                          return Tooltip(
                            message: model.id,
                            waitDuration: const Duration(milliseconds: 350),
                            child: TapSurface(
                              borderRadius: BorderRadius.zero,
                              selected: highlighted || selected,
                              selectedColor: highlighted
                                  ? colors.sidebarAccent
                                  : colors.hoverSurface,
                              onTap: () => _commitValue(model.id),
                              child: Padding(
                                padding: const EdgeInsets.symmetric(
                                  horizontal: 11,
                                ),
                                child: Row(
                                  children: [
                                    Expanded(
                                      child: _buildHighlightedText(
                                        model.displayName,
                                        colors,
                                        fontSize,
                                      ),
                                    ),
                                    const SizedBox(width: 6),
                                    ModelMetaBadges(model: model),
                                    if (selected) ...[
                                      const SizedBox(width: 6),
                                      Icon(
                                        Icons.check,
                                        size: 14,
                                        color: colors.foreground,
                                      ),
                                    ],
                                  ],
                                ),
                              ),
                            ),
                          );
                        }
                        final customId = custom!;
                        return TapSurface(
                          borderRadius: BorderRadius.zero,
                          selected: highlighted,
                          selectedColor: colors.sidebarAccent,
                          onTap: () => _commitValue(customId),
                          child: Padding(
                            padding: const EdgeInsets.symmetric(
                              horizontal: 11,
                            ),
                            child: Row(
                              children: [
                                Icon(
                                  Icons.add_circle_outline,
                                  size: 14,
                                  color: colors.activeAccent,
                                ),
                                const SizedBox(width: 6),
                                Expanded(
                                  child: Text(
                                    'Use custom model "$customId"',
                                    maxLines: 1,
                                    overflow: TextOverflow.ellipsis,
                                    style: AppTypography.monoStyle(
                                      fontSize,
                                      color: colors.foreground,
                                    ),
                                  ),
                                ),
                              ],
                            ),
                          ),
                        );
                      },
                    ),
            ),
          ),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final height = widget.dense ? AppControlSize.compact : AppControlSize.field;
    final fontSize = widget.dense ? 12.5 : 13.5;
    final borderColor = (_focusNode.hasFocus || _isOpen)
        ? colors.focusRing
        : (_hovered && widget.enabled
              ? colors.foreground.withValues(alpha: 0.20)
              : colors.border);
    final currentHint = _isSearching
        ? (_displayTextForCurrent().isNotEmpty
              ? 'Search… (${_displayTextForCurrent()})'
              : (widget.hint ?? 'Search models…'))
        : (widget.emptyOptionLabel ?? widget.hint ?? 'Search models…');

    return OverlayPortal.overlayChildLayoutBuilder(
      controller: _overlayController,
      overlayLocation: OverlayChildLocation.rootOverlay,
      overlayChildBuilder: _buildOverlay,
      child: TapRegion(
        groupId: _tapRegionGroup,
        child: MouseRegion(
          cursor: widget.enabled
              ? SystemMouseCursors.text
              : SystemMouseCursors.basic,
          onEnter: (_) => setState(() => _hovered = true),
          onExit: (_) => setState(() => _hovered = false),
          child: Focus(
            onKeyEvent: _handleKeyEvent,
            child: AnimatedContainer(
              duration: const Duration(milliseconds: 120),
              curve: Curves.easeOut,
              height: height,
              alignment: Alignment.center,
              decoration: BoxDecoration(
                color: widget.enabled
                    ? colors.surfaceInput
                    : colors.surfaceInput.withValues(alpha: 0.5),
                borderRadius: AppRadii.radiusMd,
                border: Border.all(
                  color: borderColor,
                  width: (_focusNode.hasFocus || _isOpen)
                      ? AppBorderWidth.focus
                      : AppBorderWidth.hairline,
                ),
              ),
              child: Row(
                crossAxisAlignment: CrossAxisAlignment.center,
                children: [
                  if (_isSearching)
                    Padding(
                      padding: EdgeInsets.only(left: widget.dense ? 8 : 10),
                      child: Icon(
                        Icons.search,
                        size: widget.dense ? 14 : 15,
                        color: colors.mutedForeground,
                      ),
                    ),
                  Expanded(
                    child: GestureDetector(
                      behavior: HitTestBehavior.opaque,
                      onTap: !widget.enabled
                          ? null
                          : () {
                              if (!_focusNode.hasFocus) {
                                _focusNode.requestFocus();
                              }
                              if (!_isOpen) {
                                _openOverlay();
                              }
                            },
                      child: SizedBox(
                        height: height,
                        child: Align(
                          alignment: Alignment.centerLeft,
                          child: TextField(
                            key: widget.fieldKey,
                            controller: _controller,
                            focusNode: _focusNode,
                            groupId: _tapRegionGroup,
                            onTapOutside: (_) {},
                            enabled: widget.enabled,
                            maxLines: 1,
                            textAlignVertical: TextAlignVertical.center,
                            style: AppTypography.monoStyle(
                              fontSize,
                              height: 1.2,
                              color:
                                  widget.value.isEmpty &&
                                      !_isSearching &&
                                      (widget.emptyOptionLabel == null ||
                                          widget.emptyOptionLabel!.isEmpty)
                                  ? colors.mutedForeground
                                  : colors.foreground,
                            ),
                            decoration: InputDecoration(
                              hintText: currentHint,
                              hintStyle: TextStyle(
                                fontSize: fontSize,
                                height: 1.2,
                                color: colors.mutedForeground.withValues(
                                  alpha: 0.72,
                                ),
                              ),
                              border: InputBorder.none,
                              enabledBorder: InputBorder.none,
                              focusedBorder: InputBorder.none,
                              disabledBorder: InputBorder.none,
                              errorBorder: InputBorder.none,
                              focusedErrorBorder: InputBorder.none,
                              constraints: const BoxConstraints(),
                              isCollapsed: true,
                              filled: false,
                              contentPadding: EdgeInsets.symmetric(
                                horizontal: _isSearching
                                    ? 6
                                    : (widget.dense ? 9 : 11),
                              ),
                            ),
                            onTap: () {
                              if (widget.enabled && !_isOpen) {
                                _openOverlay();
                              }
                            },
                            onChanged: (text) {
                              if (!_isOpen) {
                                _openOverlay();
                              }
                              setState(() {
                                _query = text;
                                _highlightedIndex = 0;
                              });
                            },
                          ),
                        ),
                      ),
                    ),
                  ),
                  if (_isSearching && _query.isNotEmpty)
                    IconButton(
                      tooltip: 'Clear search',
                      padding: EdgeInsets.zero,
                      constraints: BoxConstraints.tightFor(
                        width: widget.dense ? 22 : 26,
                        height: widget.dense ? 22 : 26,
                      ),
                      onPressed: () {
                        _controller.clear();
                        setState(() {
                          _query = '';
                          _highlightedIndex = 0;
                        });
                      },
                      icon: Icon(
                        Icons.close,
                        size: widget.dense ? 13 : 14,
                        color: colors.mutedForeground,
                      ),
                    ),
                  GestureDetector(
                    behavior: HitTestBehavior.opaque,
                    onTap: !widget.enabled
                        ? null
                        : () {
                            if (_isOpen) {
                              _closeOverlay(restoreText: true);
                              _focusNode.unfocus();
                            } else {
                              _focusNode.requestFocus();
                              _openOverlay();
                            }
                          },
                    child: Padding(
                      padding: EdgeInsets.only(
                        left: 2,
                        right: widget.dense ? 6 : 8,
                        top: 4,
                        bottom: 4,
                      ),
                      child: ChevronIcon(
                        direction: _isOpen
                            ? ChevronDirection.up
                            : ChevronDirection.down,
                        size: widget.dense ? 15 : 16,
                        color: widget.enabled
                            ? colors.mutedForeground
                            : colors.mutedForeground.withValues(alpha: 0.45),
                      ),
                    ),
                  ),
                ],
              ),
            ),
          ),
        ),
      ),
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
    final candidates = _providerFilter.isNotEmpty
        ? widget.catalog.models
              .where((m) => m.provider == _providerFilter)
              .toList(growable: false)
        : widget.catalog.models;
    final models = filterAndRankModels(
      candidates,
      query,
      configuredMap: configuredMap,
    );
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
