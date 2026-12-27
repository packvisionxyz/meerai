import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/widgets/select.dart';
import '../../../ui/widgets/status_badge.dart';
import '../../../ui/widgets/tap_surface.dart';
import 'studio_preview_launcher.dart';

class Model3DViewport extends StatefulWidget {
  const Model3DViewport({
    super.key,
    required this.client,
    required this.projectId,
    this.spatialMode = false,
    this.assets = const [],
    this.projectRootPath,
    this.initialAssetId,
    this.onAskDirector,
  });

  final StudioApiClient? client;
  final String projectId;
  final bool spatialMode;
  final List<StudioAssetInfo> assets;
  final String? projectRootPath;
  final String? initialAssetId;
  final ValueChanged<String>? onAskDirector;

  @override
  State<Model3DViewport> createState() => _Model3DViewportState();
}

class _Model3DViewportState extends State<Model3DViewport> {
  String _colorway = 'cobalt';
  double _yawDeg = 35;
  int _capturedCount = 0;
  String? _selectedAssetId;
  String? _selectedRenderId;
  String? _error;

  @override
  void initState() {
    super.initState();
    _selectedAssetId = widget.initialAssetId;
  }

  @override
  void didUpdateWidget(covariant Model3DViewport oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (widget.initialAssetId != null &&
        widget.initialAssetId != oldWidget.initialAssetId) {
      _selectedAssetId = widget.initialAssetId;
    }
  }

  List<StudioAssetInfo> get _modelAssets => widget.assets
      .where((a) {
        final lower = a.relPath.toLowerCase();
        return lower.endsWith('.glb') ||
            lower.endsWith('.gltf') ||
            lower.endsWith('.obj') ||
            lower.endsWith('.spz') ||
            lower.endsWith('.ply');
      })
      .toList(growable: false);

  List<StudioAssetInfo> get _renderAssets => widget.assets
      .where((a) {
        final lower = a.relPath.toLowerCase();
        return lower.endsWith('.png') && lower.startsWith('studio/renders/');
      })
      .toList(growable: false);

  StudioAssetInfo? get _activeModel {
    final models = _modelAssets;
    if (models.isEmpty) return null;
    for (final m in models) {
      if (m.id == _selectedAssetId) return m;
    }
    return models.first;
  }

  StudioAssetInfo? get _activeRender {
    final renders = _renderAssets;
    if (renders.isEmpty) return null;
    for (final r in renders) {
      if (r.id == _selectedRenderId) return r;
    }
    return renders.first;
  }

  File? _resolveFile(String relPath) {
    final root = widget.projectRootPath;
    if (root == null || root.isEmpty) return null;
    final sep = root.endsWith(Platform.pathSeparator)
        ? ''
        : Platform.pathSeparator;
    return File('$root$sep$relPath');
  }

  List<String> _metadataSummary(StudioAssetInfo asset) {
    try {
      final decoded = jsonDecode(asset.metadataJson);
      if (decoded is! Map) return const [];
      final chips = <String>[];
      for (final entry in const [
        ('meshes', 'meshes'),
        ('mesh_count', 'meshes'),
        ('nodes', 'nodes'),
        ('node_count', 'nodes'),
        ('materials', 'materials'),
        ('material_count', 'materials'),
        ('animations', 'animations'),
        ('animation_count', 'animations'),
        ('vertices', 'vertices'),
        ('vertex_count', 'vertices'),
        ('faces', 'faces'),
        ('face_count', 'faces'),
        ('splats', 'splats'),
        ('splat_count', 'splats'),
        ('format', 'format'),
      ]) {
        final v = decoded[entry.$1];
        if (v == null) continue;
        final label = v is List ? '${v.length} ${entry.$2}' : '$v ${entry.$2}';
        if (!chips.contains(label)) chips.add(label);
      }
      return chips;
    } catch (_) {
      return const [];
    }
  }

  Future<void> _captureTurntable() async {
    final client = widget.client;
    if (client == null) return;
    try {
      final count = await client.captureTurntable(
        widget.projectId,
        assetId: _activeModel?.id,
        sceneId: widget.spatialMode ? 'spatial_stage' : 'model_preview',
        colorway: _colorway,
        width: 256,
        height: 256,
      );
      if (!mounted) return;
      setState(() {
        _capturedCount = count;
        _error = null;
      });
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final models = _modelAssets;
    final activeModel = _activeModel;
    final renders = _renderAssets;
    final activeRender = _activeRender;
    final summaryChips = activeModel == null
        ? const <String>[]
        : _metadataSummary(activeModel);
    final renderFile = activeRender == null
        ? null
        : _resolveFile(activeRender.relPath);

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Wrap(
          spacing: 8,
          runSpacing: 8,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            StatusBadge(
              label: widget.spatialMode
                  ? 'Spatial 3D Staging (PBR + 3DGS)'
                  : '3D Viewport (PBR + 3DGS .spz)',
            ),
            if (models.isNotEmpty)
              SizedBox(
                width: 220,
                child: Select<String>(
                  dropdownKey: const Key('model3d-asset-select'),
                  dense: true,
                  value: activeModel!.id,
                  options: [
                    for (final m in models)
                      SelectOption(value: m.id, label: m.relPath),
                  ],
                  onChanged: (v) {
                    if (v != null) setState(() => _selectedAssetId = v);
                  },
                ),
              ),
            SizedBox(
              width: 130,
              child: Select<String>(
                dense: true,
                value: _colorway,
                options: const [
                  SelectOption(value: 'cobalt', label: 'Cobalt'),
                  SelectOption(value: 'obsidian', label: 'Obsidian'),
                  SelectOption(value: 'amber', label: 'Amber'),
                  SelectOption(value: 'emerald', label: 'Emerald'),
                ],
                onChanged: (v) {
                  if (v != null) setState(() => _colorway = v);
                },
              ),
            ),
            SizedBox(
              width: 140,
              child: Slider(
                value: _yawDeg,
                min: 0,
                max: 360,
                label: 'Yaw ${_yawDeg.round()}°',
                onChanged: (v) => setState(() => _yawDeg = v),
              ),
            ),
            FilledButton(
              key: const Key('model3d-turntable-btn'),
              style: AppButtonStyles.compactFilled(context),
              onPressed: widget.client == null
                  ? null
                  : () => unawaited(_captureTurntable()),
              child: const Text('Capture 6-Angle Turntable'),
            ),
            if (widget.client != null)
              OutlinedButton.icon(
                key: const Key('model3d-open-preview-btn'),
                style: AppButtonStyles.compactOutlined(context),
                onPressed: () => unawaited(
                  launchStudioPreview(
                    widget.client!,
                    widget.projectId,
                    assetId: activeModel?.id,
                    kind: 'model3d',
                  ),
                ),
                icon: const Icon(Icons.open_in_new, size: 14),
                label: const Text('Open Preview'),
              ),
            if (widget.onAskDirector != null)
              OutlinedButton.icon(
                key: const Key('model3d-ask-director-btn'),
                style: AppButtonStyles.compactOutlined(context),
                onPressed: () => widget.onAskDirector!(
                  activeModel?.relPath ??
                      (widget.spatialMode
                          ? 'Spatial 3D Staging'
                          : '3D Viewport'),
                ),
                icon: const Icon(Icons.auto_awesome_outlined, size: 14),
                label: const Text('Ask Director'),
              ),
          ],
        ),
        if (summaryChips.isNotEmpty) ...[
          const SizedBox(height: 8),
          Wrap(
            key: const Key('model3d-metadata-chips'),
            spacing: 6,
            runSpacing: 6,
            children: [
              for (final chip in summaryChips) StatusBadge(label: chip),
            ],
          ),
        ],
        if (_error != null)
          Text(
            _error!,
            style: TextStyle(fontSize: 12.5, color: colors.destructive),
          ),
        const SizedBox(height: 12),
        Expanded(
          child: Container(
            alignment: Alignment.center,
            decoration: BoxDecoration(
              color: colors.card,
              border: Border.all(color: colors.hairline),
              borderRadius: BorderRadius.circular(6),
            ),
            child: renderFile != null
                ? InteractiveViewer(
                    minScale: 0.5,
                    maxScale: 4.0,
                    child: Image.file(
                      renderFile,
                      fit: BoxFit.contain,
                      errorBuilder: (_, _, _) =>
                          _placeholder(colors, activeModel),
                    ),
                  )
                : _placeholder(colors, activeModel),
          ),
        ),
        if (renders.isNotEmpty && widget.projectRootPath != null) ...[
          const SizedBox(height: 10),
          SizedBox(
            key: const Key('model3d-turntable-filmstrip'),
            height: 76,
            child: ListView.separated(
              scrollDirection: Axis.horizontal,
              itemCount: renders.length,
              separatorBuilder: (_, _) => const SizedBox(width: 8),
              itemBuilder: (context, index) {
                final item = renders[index];
                final file = _resolveFile(item.relPath);
                final selected = item.id == activeRender?.id;
                return TapSurface(
                  borderRadius: BorderRadius.circular(6),
                  selected: selected,
                  foregroundHover: true,
                  onTap: () => setState(() => _selectedRenderId = item.id),
                  child: Container(
                    width: 96,
                    decoration: BoxDecoration(
                      color: colors.card,
                      borderRadius: BorderRadius.circular(6),
                      border: Border.all(
                        color: selected ? colors.primary : colors.hairline,
                        width: selected ? 2 : 1,
                      ),
                    ),
                    clipBehavior: Clip.antiAlias,
                    child: file == null
                        ? const Icon(Icons.image_outlined, size: 20)
                        : Image.file(
                            file,
                            fit: BoxFit.cover,
                            errorBuilder: (_, _, _) => const Icon(
                              Icons.broken_image_outlined,
                              size: 20,
                            ),
                          ),
                  ),
                );
              },
            ),
          ),
        ],
      ],
    );
  }

  Widget _placeholder(AppColors colors, StudioAssetInfo? activeModel) {
    return Column(
      mainAxisSize: MainAxisSize.min,
      children: [
        Icon(Icons.view_in_ar_outlined, size: 48, color: colors.primary),
        const SizedBox(height: 8),
        Text(
          activeModel == null
              ? 'Colorway: $_colorway • Orbit yaw: ${_yawDeg.round()}°'
              : '${activeModel.relPath} • $_colorway • ${_yawDeg.round()}°',
          style: TextStyle(fontSize: 13.5, color: colors.foregroundStrong),
        ),
        if (_capturedCount > 0) ...[
          const SizedBox(height: 6),
          Text(
            'Saved $_capturedCount turntable PNG snapshots (<= 16 MiB).',
            style: TextStyle(fontSize: 12.5, color: colors.mutedForeground),
          ),
        ],
      ],
    );
  }
}
