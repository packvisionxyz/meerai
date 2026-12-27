import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/widgets/status_badge.dart';
import 'studio_ai_edit_dialog.dart';

class ScreenDesignerView extends StatefulWidget {
  const ScreenDesignerView({
    super.key,
    required this.client,
    required this.projectId,
    this.initialLayout,
    this.onRequestAiEdit,
  });

  final StudioApiClient? client;
  final String projectId;
  final ScreenLayoutInfo? initialLayout;
  final void Function(String prompt, {String? roleId, String? contextLabel})?
  onRequestAiEdit;

  @override
  State<ScreenDesignerView> createState() => _ScreenDesignerViewState();
}

class _ScreenDesignerViewState extends State<ScreenDesignerView> {
  final TextEditingController _screenCtrl = TextEditingController(
    text: '{"id":"hud_main","safe_area":{"top":24,"right":24,"bottom":24,"left":24},"widgets":[{"id":"hp","kind":"label","text":"HP: {hp}","x":16,"y":16,"width":220,"height":44,"focus_order":1},{"id":"gold","kind":"label","text":"Gold: {gold}","x":1000,"y":16,"width":220,"height":44,"focus_order":2}]}',
  );
  double _vpW = 1920;
  double _vpH = 1080;
  double _hp = 85;
  double _gold = 420;
  ScreenLayoutInfo? _layout;
  String? _error;

  @override
  void initState() {
    super.initState();
    _layout = widget.initialLayout;
  }

  @override
  void dispose() {
    _screenCtrl.dispose();
    super.dispose();
  }

  Future<void> _recompute() async {
    final client = widget.client;
    if (client == null) return;
    try {
      final res = await client.layoutScreen(
        widget.projectId,
        rawScreen: _screenCtrl.text,
        viewportWidth: _vpW,
        viewportHeight: _vpH,
        mockVars: {
          'hp': _hp.round().toString(),
          'gold': _gold.round().toString(),
        },
      );
      if (!mounted) return;
      setState(() {
        _layout = res;
        _error = null;
      });
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final layout = _layout;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Wrap(
          spacing: 8,
          runSpacing: 8,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            const StatusBadge(label: 'Zero HTML/CSS (MSDF Canvas UI)'),
            ChoiceChip(
              label: const Text('1920x1080'),
              selected: _vpW == 1920,
              onSelected: (_) {
                setState(() {
                  _vpW = 1920;
                  _vpH = 1080;
                });
              },
            ),
            ChoiceChip(
              label: const Text('1280x800'),
              selected: _vpW == 1280,
              onSelected: (_) {
                setState(() {
                  _vpW = 1280;
                  _vpH = 800;
                });
              },
            ),
            SizedBox(
              width: 140,
              child: Slider(
                value: _hp,
                min: 0,
                max: 100,
                label: 'HP ${_hp.round()}',
                onChanged: (v) => setState(() => _hp = v),
              ),
            ),
            SizedBox(
              width: 140,
              child: Slider(
                value: _gold,
                min: 0,
                max: 999,
                label: 'Gold ${_gold.round()}',
                onChanged: (v) => setState(() => _gold = v),
              ),
            ),
            FilledButton(
              key: const Key('screen-layout-btn'),
              onPressed: widget.client == null
                  ? null
                  : () => unawaited(_recompute()),
              child: const Text('Compute Layout'),
            ),
            if (widget.onRequestAiEdit != null)
              OutlinedButton.icon(
                key: const Key('screen-designer-ai-edit-btn'),
                onPressed: () async {
                  final instruction = await showStudioAiEditDialog(
                    context,
                    title: 'Edit HUD / Screen with AI',
                    hintText: 'Describe HUD widgets, safe areas, or responsive layout…',
                    roleId: 'ui-designer',
                    targetPath: 'assets/screens/',
                  );
                  if (instruction != null && mounted) {
                    widget.onRequestAiEdit!(
                      instruction,
                      roleId: 'ui-designer',
                      contextLabel: 'Screen Designer',
                    );
                  }
                },
                icon: const Icon(Icons.auto_awesome_outlined, size: 14),
                label: const Text('Edit with AI'),
              ),
          ],
        ),
        if (_error != null)
          Text(
            _error!,
            style: TextStyle(fontSize: 12.5, color: colors.destructive),
          ),
        const SizedBox(height: 10),
        Expanded(
          child: Row(
            children: [
              Expanded(
                flex: 3,
                child: TextField(
                  controller: _screenCtrl,
                  maxLines: null,
                  expands: true,
                  textAlignVertical: TextAlignVertical.top,
                  style: const TextStyle(
                    fontFamily: 'monospace',
                    fontSize: 12.5,
                  ),
                  decoration: const InputDecoration(
                    labelText: '.screen.json',
                    border: OutlineInputBorder(),
                  ),
                ),
              ),
              const SizedBox(width: 12),
              Expanded(
                flex: 2,
                child: Container(
                  padding: const EdgeInsets.all(10),
                  decoration: BoxDecoration(
                    color: colors.card,
                    border: Border.all(color: colors.hairline),
                    borderRadius: BorderRadius.circular(6),
                  ),
                  child: layout == null
                      ? Text(
                          'Compute layout to check safe areas, overflow warnings, and threejs_canvas_ui output.',
                          style: TextStyle(
                            fontSize: 13.0,
                            color: colors.mutedForeground,
                          ),
                        )
                      : ListView(
                          children: [
                            Text(
                              'Safe area: ${layout.safeWidth.round()}x${layout.safeHeight.round()} (${layout.warnings.length} warnings)',
                              style: TextStyle(
                                fontSize: 12.5,
                                fontWeight: FontWeight.w600,
                                color: colors.foregroundStrong,
                              ),
                            ),
                            for (final w in layout.warnings)
                              Text(
                                'Warning: $w',
                                style: TextStyle(
                                  fontSize: 12.0,
                                  color: colors.destructive,
                                ),
                              ),
                            const SizedBox(height: 8),
                            for (final widgetRect in layout.widgets)
                              Text(
                                '${widgetRect.id}: "${widgetRect.label}" @ (${widgetRect.x.round()}, ${widgetRect.y.round()}) ${widgetRect.overflows ? "[OVERFLOW]" : ""}',
                                style: const TextStyle(fontSize: 12.0),
                              ),
                            const SizedBox(height: 8),
                            SelectableText(
                              layout.threejsCanvasUiCode,
                              style: const TextStyle(
                                fontFamily: 'monospace',
                                fontSize: 12.5,
                              ),
                            ),
                          ],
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
