import 'dart:async';
import 'dart:convert';

import 'package:flutter_svg/flutter_svg.dart';
import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/widgets/status_badge.dart';

class DomainInspectWorkbenchView extends StatefulWidget {
  const DomainInspectWorkbenchView({
    super.key,
    required this.client,
    required this.projectId,
    required this.assets,
    required this.title,
    required this.inspectEndpoint,
    required this.assetKinds,
    this.initialRelPath,
    this.disclaimer,
  });

  final StudioApiClient? client;
  final String projectId;
  final List<StudioAssetInfo> assets;
  final String title;
  final String inspectEndpoint;
  final Set<String> assetKinds;
  final String? initialRelPath;
  final String? disclaimer;

  @override
  State<DomainInspectWorkbenchView> createState() =>
      _DomainInspectWorkbenchViewState();
}

class _DomainInspectWorkbenchViewState
    extends State<DomainInspectWorkbenchView> {
  String? _selectedRelPath;
  Map<String, dynamic>? _result;
  bool _loading = false;
  String? _error;

  List<StudioAssetInfo> get _matchingAssets => widget.assets
      .where((a) => widget.assetKinds.contains(a.kind))
      .toList(growable: false);

  @override
  void initState() {
    super.initState();
    final initial = widget.initialRelPath;
    if (initial != null && initial.isNotEmpty) {
      _selectedRelPath = initial;
      unawaited(_inspect(initial));
      return;
    }
    final items = _matchingAssets;
    if (items.isNotEmpty) {
      _selectedRelPath = items.first.relPath;
      unawaited(_inspect(items.first.relPath));
    }
  }

  @override
  void didUpdateWidget(covariant DomainInspectWorkbenchView oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.projectId != widget.projectId ||
        oldWidget.inspectEndpoint != widget.inspectEndpoint ||
        oldWidget.initialRelPath != widget.initialRelPath) {
      _selectedRelPath = null;
      _result = null;
      _error = null;
      final initial = widget.initialRelPath;
      if (initial != null && initial.isNotEmpty) {
        _selectedRelPath = initial;
        unawaited(_inspect(initial));
        return;
      }
      final items = _matchingAssets;
      if (items.isNotEmpty) {
        _selectedRelPath = items.first.relPath;
        unawaited(_inspect(items.first.relPath));
      }
    }
  }

  Future<void> _inspect(String relPath) async {
    final client = widget.client;
    if (client == null) return;
    setState(() {
      _selectedRelPath = relPath;
      _loading = true;
      _error = null;
    });
    try {
      final data = await client.inspectDomainAsset(
        widget.projectId,
        endpoint: widget.inspectEndpoint,
        relPath: relPath,
        includeSvg: true,
      );
      if (!mounted) return;
      setState(() {
        _result = data;
        _loading = false;
      });
    } catch (e) {
      if (!mounted) return;
      setState(() {
        _error = e.toString();
        _loading = false;
      });
    }
  }

  IconData _iconForKind(String kind) {
    return switch (kind) {
      'ifc_model' => Icons.domain_outlined,
      'cad_drawing' => Icons.architecture_outlined,
      'geo_json' => Icons.public_outlined,
      'calc_sheet' => Icons.calculate_outlined,
      'bim_schedule' || 'bom_schedule' => Icons.receipt_long_outlined,
      'schematic' => Icons.schema_outlined,
      'pcb_layout' => Icons.memory_outlined,
      'gerber' => Icons.layers_outlined,
      'spice_netlist' => Icons.show_chart_outlined,
      'rtl_source' => Icons.code_outlined,
      'timing_constraint' => Icons.timer_outlined,
      'waveform_vcd' => Icons.timeline_outlined,
      'ic_layout' => Icons.developer_board_outlined,
      _ => Icons.insert_drive_file_outlined,
    };
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final items = _matchingAssets;
    final svg = _result?['svg']?.toString();
    final inspection = _result?['inspection'];
    final prettyInspection = inspection == null
        ? ''
        : const JsonEncoder.withIndent('  ').convert(inspection);

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (widget.disclaimer != null && widget.disclaimer!.isNotEmpty)
          Container(
            margin: const EdgeInsets.only(bottom: 12),
            padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
            decoration: BoxDecoration(
              color: colors.tintFill(colors.warning),
              borderRadius: BorderRadius.circular(8),
              border: Border.all(color: colors.warning.withValues(alpha: 0.4)),
            ),
            child: Row(
              children: [
                Icon(
                  Icons.warning_amber_rounded,
                  size: 16,
                  color: colors.warning,
                ),
                const SizedBox(width: 8),
                Expanded(
                  child: Text(
                    widget.disclaimer!,
                    style: TextStyle(fontSize: 13.0, color: colors.foreground),
                  ),
                ),
              ],
            ),
          ),
        Row(
          children: [
            Expanded(
              child: Text(
                widget.title,
                style: TextStyle(
                  fontSize: 15,
                  fontWeight: FontWeight.w600,
                  color: colors.foregroundStrong,
                ),
              ),
            ),
            StatusBadge(label: '${items.length} assets'),
          ],
        ),
        const SizedBox(height: 12),
        if (items.isEmpty)
          Expanded(
            child: Center(
              child: Text(
                'No matching indexed assets yet.\nGenerate files with a starter template or ask the Director.',
                textAlign: TextAlign.center,
                style: TextStyle(fontSize: 13.5, color: colors.mutedForeground),
              ),
            ),
          )
        else
          Expanded(
            child: Row(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                SizedBox(
                  width: 260,
                  child: ListView.separated(
                    itemCount: items.length,
                    separatorBuilder: (_, _) => const SizedBox(height: 4),
                    itemBuilder: (context, idx) {
                      final asset = items[idx];
                      final selected = asset.relPath == _selectedRelPath;
                      return ListTile(
                        dense: true,
                        selected: selected,
                        shape: RoundedRectangleBorder(
                          borderRadius: BorderRadius.circular(6),
                        ),
                        leading: Icon(_iconForKind(asset.kind), size: 16),
                        title: Text(
                          asset.relPath,
                          overflow: TextOverflow.ellipsis,
                          style: const TextStyle(fontSize: 13.0),
                        ),
                        subtitle: Text(
                          '${asset.kind} · ${asset.parseState}',
                          style: const TextStyle(fontSize: 11.5),
                        ),
                        onTap: () => unawaited(_inspect(asset.relPath)),
                      );
                    },
                  ),
                ),
                const SizedBox(width: 12),
                Expanded(
                  child: _loading
                      ? const Center(child: CircularProgressIndicator())
                      : _error != null
                      ? Center(
                          child: Text(
                            _error!,
                            style: TextStyle(color: colors.destructive),
                          ),
                        )
                      : ListView(
                          children: [
                            if (svg != null && svg.isNotEmpty) ...[
                              Container(
                                height: 320,
                                decoration: BoxDecoration(
                                  borderRadius: BorderRadius.circular(8),
                                  border: Border.all(color: colors.border),
                                ),
                                clipBehavior: Clip.antiAlias,
                                child: SvgPicture.string(
                                  svg,
                                  fit: BoxFit.contain,
                                ),
                              ),
                              const SizedBox(height: 12),
                            ],
                            Container(
                              padding: const EdgeInsets.all(12),
                              decoration: BoxDecoration(
                                color: colors.card,
                                borderRadius: BorderRadius.circular(8),
                                border: Border.all(color: colors.border),
                              ),
                              child: SelectableText(
                                prettyInspection,
                                style: const TextStyle(
                                  fontFamily: 'monospace',
                                  fontSize: 12.5,
                                ),
                              ),
                            ),
                          ],
                        ),
                ),
              ],
            ),
          ),
      ],
    );
  }
}
