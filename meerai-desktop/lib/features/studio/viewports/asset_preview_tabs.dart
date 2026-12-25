import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/widgets/status_badge.dart';

class StudioAssetTab {
  StudioAssetTab({
    required this.asset,
    this.pinned = false,
  });

  final StudioAssetInfo asset;
  bool pinned;
}

class AssetPreviewTabs extends StatefulWidget {
  const AssetPreviewTabs({
    super.key,
    required this.client,
    required this.projectId,
    required this.tabs,
    required this.activeAssetId,
    required this.onSelect,
    required this.onPin,
    required this.onClose,
    this.documentLoader,
  });

  final StudioApiClient? client;
  final String projectId;
  final List<StudioAssetTab> tabs;
  final String? activeAssetId;
  final ValueChanged<String> onSelect;
  final ValueChanged<String> onPin;
  final ValueChanged<String> onClose;
  final Future<StudioDocumentData> Function(String assetId)? documentLoader;

  @override
  State<AssetPreviewTabs> createState() => _AssetPreviewTabsState();
}

class _AssetPreviewTabsState extends State<AssetPreviewTabs> {
  bool _splitPreview = false;
  final Map<String, TextEditingController> _editors = {};
  final Map<String, String> _baseShas = {};
  final Set<String> _loadingIds = {};
  String? _error;
  String? _savingId;

  @override
  void didUpdateWidget(covariant AssetPreviewTabs oldWidget) {
    super.didUpdateWidget(oldWidget);
    final active = _activeTab;
    if (active != null && _isTextKind(active.asset)) {
      unawaited(_ensureDocumentLoaded(active.asset.id));
    }
  }

  @override
  void dispose() {
    for (final ctrl in _editors.values) {
      ctrl.dispose();
    }
    super.dispose();
  }

  StudioAssetTab? get _activeTab {
    final id = widget.activeAssetId;
    if (id == null) return widget.tabs.isEmpty ? null : widget.tabs.first;
    for (final tab in widget.tabs) {
      if (tab.asset.id == id) return tab;
    }
    return widget.tabs.isEmpty ? null : widget.tabs.first;
  }

  bool _isTextKind(StudioAssetInfo asset) {
    final lower = asset.relPath.toLowerCase();
    return lower.endsWith('.json') ||
        lower.endsWith('.jsonc') ||
        lower.endsWith('.md') ||
        lower.endsWith('.txt') ||
        lower.endsWith('.yaml') ||
        lower.endsWith('.yml') ||
        lower.endsWith('.atlas') ||
        lower.endsWith('.otio') ||
        lower.endsWith('.srt') ||
        lower.endsWith('.vtt') ||
        lower.endsWith('.wgsl') ||
        lower.endsWith('.glsl');
  }

  Future<void> _ensureDocumentLoaded(String assetId) async {
    if (_editors.containsKey(assetId) || _loadingIds.contains(assetId)) return;
    final loader = widget.documentLoader;
    final client = widget.client;
    if (loader == null && client == null) return;
    _loadingIds.add(assetId);
    try {
      final doc = loader != null
          ? await loader(assetId)
          : await client!.getDocument(widget.projectId, assetId);
      if (!mounted) return;
      final ctrl = TextEditingController(text: doc.content);
      ctrl.addListener(() {
        if (mounted) widget.onPin(assetId);
      });
      setState(() {
        _editors[assetId] = ctrl;
        _baseShas[assetId] = doc.sha256;
        _error = null;
      });
    } catch (err) {
      if (mounted) {
        setState(() => _error = err.toString());
      }
    } finally {
      _loadingIds.remove(assetId);
    }
  }

  Future<void> _saveActive(StudioAssetTab tab) async {
    final client = widget.client;
    final ctrl = _editors[tab.asset.id];
    if (client == null || ctrl == null) return;
    setState(() {
      _savingId = tab.asset.id;
      _error = null;
    });
    try {
      final saved = await client.updateDocument(
        widget.projectId,
        tab.asset.id,
        content: ctrl.text,
        baseSha256: _baseShas[tab.asset.id],
      );
      if (!mounted) return;
      widget.onPin(tab.asset.id);
      setState(() => _baseShas[tab.asset.id] = saved.sha256);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _savingId = null);
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final active = _activeTab;
    if (active == null) {
      return Center(
        child: Text(
          'Select an asset in the left rail to preview it.',
          style: TextStyle(fontSize: 12.5, color: colors.mutedForeground),
        ),
      );
    }

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Container(
          height: 36,
          decoration: BoxDecoration(
            border: Border(bottom: BorderSide(color: colors.hairline)),
          ),
          child: Row(
            children: [
              Expanded(
                child: ListView(
                  scrollDirection: Axis.horizontal,
                  children: [
                    for (final tab in widget.tabs)
                      _TabChip(
                        tab: tab,
                        selected: tab.asset.id == active.asset.id,
                        onTap: () => widget.onSelect(tab.asset.id),
                        onDoubleTap: () => widget.onPin(tab.asset.id),
                        onClose: () => widget.onClose(tab.asset.id),
                      ),
                  ],
                ),
              ),
              IconButton(
                key: const Key('studio-split-preview-toggle'),
                tooltip: 'Split Preview',
                iconSize: 16,
                isSelected: _splitPreview,
                onPressed: () => setState(() => _splitPreview = !_splitPreview),
                icon: Icon(
                  Icons.vertical_split_outlined,
                  color: _splitPreview
                      ? colors.primary
                      : colors.mutedForeground,
                ),
              ),
              if (widget.client != null && _isTextKind(active.asset))
                TextButton(
                  key: const Key('studio-asset-save-btn'),
                  onPressed: _savingId == active.asset.id
                      ? null
                      : () => unawaited(_saveActive(active)),
                  child: const Text('Save'),
                ),
            ],
          ),
        ),
        if (_error != null)
          Padding(
            padding: const EdgeInsets.only(top: 6),
            child: Text(
              _error!,
              style: TextStyle(fontSize: 11.5, color: colors.destructive),
            ),
          ),
        const SizedBox(height: 10),
        Expanded(
          child: _splitPreview
              ? Row(
                  children: [
                    Expanded(
                      key: const Key('studio-split-source-pane'),
                      child: _buildSourcePane(active, colors),
                    ),
                    VerticalDivider(width: 16, color: colors.hairline),
                    Expanded(
                      key: const Key('studio-split-preview-pane'),
                      child: _buildPreviewPane(active, colors),
                    ),
                  ],
                )
              : _buildPreviewPane(active, colors),
        ),
      ],
    );
  }

  Widget _buildSourcePane(StudioAssetTab tab, AppColors colors) {
    final ctrl = _editors[tab.asset.id];
    if (_isTextKind(tab.asset) && ctrl != null) {
      return TextField(
        key: Key('studio-asset-editor-${tab.asset.id}'),
        controller: ctrl,
        maxLines: null,
        expands: true,
        textAlignVertical: TextAlignVertical.top,
        style: const TextStyle(fontFamily: 'monospace', fontSize: 12),
        decoration: InputDecoration(
          border: OutlineInputBorder(
            borderSide: BorderSide(color: colors.hairline),
          ),
        ),
      );
    }
    return Container(
      padding: const EdgeInsets.all(12),
      decoration: BoxDecoration(
        color: colors.card,
        border: Border.all(color: colors.hairline),
        borderRadius: BorderRadius.circular(6),
      ),
      child: SelectableText(
        'Path: ${tab.asset.relPath}\nKind: ${tab.asset.kind}\nSHA-256: ${tab.asset.contentSha256}\nMetadata: ${tab.asset.metadataJson}\nDiagnostics: ${tab.asset.diagnosticsJson}',
        style: const TextStyle(fontFamily: 'monospace', fontSize: 11.5),
      ),
    );
  }

  Widget _buildPreviewPane(StudioAssetTab tab, AppColors colors) {
    return Container(
      padding: const EdgeInsets.all(14),
      decoration: BoxDecoration(
        color: colors.card,
        border: Border.all(color: colors.hairline),
        borderRadius: BorderRadius.circular(6),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              Expanded(
                child: Text(
                  tab.asset.relPath,
                  style: TextStyle(
                    fontSize: 13,
                    fontWeight: FontWeight.w600,
                    color: colors.foregroundStrong,
                  ),
                ),
              ),
              StatusBadge(label: tab.asset.kind),
              const SizedBox(width: 6),
              StatusBadge(label: tab.asset.parseState),
            ],
          ),
          const SizedBox(height: 8),
          Text(
            'Size: ${tab.asset.sizeBytes} bytes  •  SHA: ${tab.asset.contentSha256.substring(0, tab.asset.contentSha256.length.clamp(0, 12))}',
            style: TextStyle(fontSize: 11.5, color: colors.mutedForeground),
          ),
          const SizedBox(height: 12),
          Expanded(
            child: SingleChildScrollView(
              child: SelectableText(
                _isTextKind(tab.asset) && _editors.containsKey(tab.asset.id)
                    ? _editors[tab.asset.id]!.text
                    : 'Metadata:\n${tab.asset.metadataJson}\n\nDiagnostics:\n${tab.asset.diagnosticsJson}',
                style: const TextStyle(fontFamily: 'monospace', fontSize: 12),
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class _TabChip extends StatelessWidget {
  const _TabChip({
    required this.tab,
    required this.selected,
    required this.onTap,
    required this.onDoubleTap,
    required this.onClose,
  });

  final StudioAssetTab tab;
  final bool selected;
  final VoidCallback onTap;
  final VoidCallback onDoubleTap;
  final VoidCallback onClose;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return GestureDetector(
      key: Key('studio-asset-tab-${tab.asset.id}'),
      onTap: onTap,
      onDoubleTap: onDoubleTap,
      child: Container(
        margin: const EdgeInsets.only(right: 4, top: 4, bottom: 4),
        padding: const EdgeInsets.symmetric(horizontal: 8),
        decoration: BoxDecoration(
          color: selected ? colors.accent : Colors.transparent,
          borderRadius: BorderRadius.circular(5),
          border: Border.all(
            color: selected ? colors.primary.withValues(alpha: 0.45) : colors.hairline,
          ),
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            Text(
              tab.asset.fileName,
              style: TextStyle(
                fontSize: 11.5,
                fontStyle: tab.pinned ? FontStyle.normal : FontStyle.italic,
                fontWeight: selected ? FontWeight.w600 : FontWeight.w400,
                color: selected ? colors.foregroundStrong : colors.foreground,
              ),
            ),
            const SizedBox(width: 4),
            InkWell(
              onTap: onClose,
              child: Icon(
                Icons.close,
                size: 12,
                color: colors.mutedForeground,
              ),
            ),
          ],
        ),
      ),
    );
  }
}
