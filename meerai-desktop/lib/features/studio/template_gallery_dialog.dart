import 'package:material_ui/material_ui.dart';

import '../../api/studio_api_client.dart';
import '../../theme/app_theme.dart';
import '../../ui/pick_directory.dart';
import '../../ui/widgets/shells.dart';
import 'studio_controller.dart';

class TemplateGalleryResult {
  const TemplateGalleryResult({
    required this.name,
    required this.rootPath,
    required this.templateId,
    required this.studioKind,
    required this.modules,
    this.targetRuntime,
  });

  final String name;
  final String rootPath;
  final String templateId;
  final String studioKind;
  final List<String> modules;
  final String? targetRuntime;
}

class TemplateGalleryDialog extends StatefulWidget {
  const TemplateGalleryDialog({
    super.key,
    required this.templates,
    this.pickDirectory,
  });

  final List<StudioTemplateInfo> templates;
  final PickDirectoryCallback? pickDirectory;

  @override
  State<TemplateGalleryDialog> createState() => _TemplateGalleryDialogState();
}

class _TemplateGalleryDialogState extends State<TemplateGalleryDialog> {
  final TextEditingController _nameController = TextEditingController();
  final TextEditingController _pathController = TextEditingController();
  StudioTemplateInfo? _selected;
  Set<String> _modules = <String>{};
  String? _validationError;

  @override
  void initState() {
    super.initState();
    if (widget.templates.isNotEmpty) {
      _selectTemplate(widget.templates.first);
    }
  }

  @override
  void dispose() {
    _nameController.dispose();
    _pathController.dispose();
    super.dispose();
  }

  void _selectTemplate(StudioTemplateInfo template) {
    setState(() {
      _selected = template;
      _modules = template.modules.toSet();
      _validationError = null;
    });
  }

  void _submit() {
    final template = _selected;
    final name = _nameController.text.trim();
    final rootPath = _pathController.text.trim();
    if (template == null) {
      setState(() => _validationError = 'Select a studio template.');
      return;
    }
    if (name.isEmpty) {
      setState(() => _validationError = 'Project name is required.');
      return;
    }
    if (rootPath.isEmpty) {
      setState(() => _validationError = 'Project directory is required.');
      return;
    }
    Navigator.of(context).pop(
      TemplateGalleryResult(
        name: name,
        rootPath: rootPath,
        templateId: template.id,
        studioKind: template.studioKind,
        modules: _modules.toList(growable: false),
        targetRuntime: template.targetRuntime,
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final groups = <(String, String)>[
      ('flagship', 'Flagship Studios'),
      ('hybrid', 'Hybrid Launch Workspaces'),
      ('extended', 'Extended Blueprints'),
    ];
    return DialogShell(
      title: 'New Studio Project',
      icon: Icons.auto_awesome_mosaic_outlined,
      maxWidth: 820,
      maxHeight: 620,
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Expanded(
              child: ListView(
                children: [
                  for (final (cat, label) in groups) ...[
                    if (widget.templates.any((t) => t.category == cat)) ...[
                      Padding(
                        padding: const EdgeInsets.only(top: 6, bottom: 8),
                        child: Text(
                          label.toUpperCase(),
                          style: TextStyle(
                            fontSize: 10.5,
                            fontWeight: FontWeight.w600,
                            letterSpacing: 0.7,
                            color: colors.mutedForeground,
                          ),
                        ),
                      ),
                      Wrap(
                        spacing: 8,
                        runSpacing: 8,
                        children: [
                          for (final tpl in widget.templates.where(
                            (t) => t.category == cat,
                          ))
                            _TemplateCard(
                              template: tpl,
                              selected: _selected?.id == tpl.id,
                              onTap: () => _selectTemplate(tpl),
                            ),
                        ],
                      ),
                      const SizedBox(height: 12),
                    ],
                  ],
                ],
              ),
            ),
            Divider(height: 1, color: colors.hairline),
            const SizedBox(height: 12),
            Row(
              children: [
                Expanded(
                  child: TextField(
                    key: const Key('studio-template-name'),
                    controller: _nameController,
                    decoration: const InputDecoration(
                      labelText: 'Project name',
                      hintText: 'Starlight Launch',
                    ),
                  ),
                ),
                const SizedBox(width: 12),
                Expanded(
                  flex: 2,
                  child: TextField(
                    key: const Key('studio-template-path'),
                    controller: _pathController,
                    decoration: const InputDecoration(
                      labelText: 'Project directory',
                      hintText: '/path/to/project',
                    ),
                  ),
                ),
                if (widget.pickDirectory != null) ...[
                  const SizedBox(width: 8),
                  OutlinedButton(
                    onPressed: () async {
                      final picked = await widget.pickDirectory!();
                      if (picked != null && picked.isNotEmpty) {
                        _pathController.text = picked;
                      }
                    },
                    child: const Text('Browse'),
                  ),
                ],
              ],
            ),
            const SizedBox(height: 10),
            Wrap(
              spacing: 6,
              runSpacing: 6,
              crossAxisAlignment: WrapCrossAlignment.center,
              children: [
                Text(
                  'Modules:',
                  style: TextStyle(
                    fontSize: 11.5,
                    fontWeight: FontWeight.w600,
                    color: colors.mutedForeground,
                  ),
                ),
                for (final moduleId in allStudioModules)
                  FilterChip(
                    key: Key('studio-template-module-$moduleId'),
                    label: Text(studioModuleLabel(moduleId)),
                    selected: _modules.contains(moduleId),
                    onSelected: (selected) {
                      setState(() {
                        if (selected) {
                          _modules.add(moduleId);
                        } else {
                          _modules.remove(moduleId);
                        }
                      });
                    },
                  ),
              ],
            ),
            if (_validationError != null) ...[
              const SizedBox(height: 8),
              Text(
                _validationError!,
                style: TextStyle(fontSize: 12, color: colors.destructive),
              ),
            ],
            const SizedBox(height: 12),
            Row(
              mainAxisAlignment: MainAxisAlignment.end,
              children: [
                OutlinedButton(
                  onPressed: () => Navigator.of(context).pop(),
                  child: const Text('Cancel'),
                ),
                const SizedBox(width: 8),
                FilledButton(
                  key: const Key('studio-template-create'),
                  onPressed: _submit,
                  child: const Text('Create Project'),
                ),
              ],
            ),
          ],
        ),
      ),
    );
  }
}

class _TemplateCard extends StatelessWidget {
  const _TemplateCard({
    required this.template,
    required this.selected,
    required this.onTap,
  });

  final StudioTemplateInfo template;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return InkWell(
      key: Key('studio-template-card-${template.id}'),
      onTap: onTap,
      borderRadius: BorderRadius.circular(8),
      child: Container(
        width: 244,
        padding: const EdgeInsets.all(10),
        decoration: BoxDecoration(
          color: selected ? colors.tintFill(colors.primary) : colors.card,
          borderRadius: BorderRadius.circular(8),
          border: Border.all(
            color: selected ? colors.primary : colors.hairline,
          ),
        ),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(
              template.name,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: TextStyle(
                fontSize: 12.5,
                fontWeight: FontWeight.w600,
                color: colors.foregroundStrong,
              ),
            ),
            const SizedBox(height: 3),
            Text(
              template.tagline,
              maxLines: 2,
              overflow: TextOverflow.ellipsis,
              style: TextStyle(fontSize: 11, color: colors.mutedForeground),
            ),
          ],
        ),
      ),
    );
  }
}
