import 'package:material_ui/material_ui.dart';
import 'package:path/path.dart' as p;

import '../../api/studio_api_client.dart';
import '../../theme/app_theme.dart';
import '../../ui/pick_directory.dart';
import '../../ui/shared/git_author_fields.dart';
import '../../ui/widgets/shells.dart';
import '../../ui/widgets/tap_surface.dart';
import 'studio_controller.dart';

class TemplateGalleryResult {
  const TemplateGalleryResult({
    required this.name,
    required this.rootPath,
    required this.templateId,
    required this.studioKind,
    required this.modules,
    this.targetRuntime,
    this.gitUserName,
    this.gitUserEmail,
  });

  final String name;
  final String rootPath;
  final String templateId;
  final String studioKind;
  final List<String> modules;
  final String? targetRuntime;
  final String? gitUserName;
  final String? gitUserEmail;
}

class TemplateGalleryDialog extends StatefulWidget {
  const TemplateGalleryDialog({
    super.key,
    required this.templates,
    this.pickDirectory,
    this.initialRootPath,
    this.initialName,
    this.initialGitUserName,
    this.initialGitUserEmail,
    this.bannerMessage,
  });

  final List<StudioTemplateInfo> templates;
  final PickDirectoryCallback? pickDirectory;
  final String? initialRootPath;
  final String? initialName;
  final String? initialGitUserName;
  final String? initialGitUserEmail;
  final String? bannerMessage;

  @override
  State<TemplateGalleryDialog> createState() => _TemplateGalleryDialogState();
}

class _TemplateGalleryDialogState extends State<TemplateGalleryDialog> {
  final TextEditingController _nameController = TextEditingController();
  final TextEditingController _pathController = TextEditingController();
  final TextEditingController _gitNameController = TextEditingController();
  final TextEditingController _gitEmailController = TextEditingController();
  final TextEditingController _starterFilterController =
      TextEditingController();
  StudioTemplateInfo? _selected;
  Set<String> _modules = <String>{};
  String _targetRuntime = 'none';
  String? _validationError;

  static const _starterOptions = <StudioStarterOptionInfo>[
    StudioStarterOptionInfo(
      id: 'none',
      label: 'None (Director / existing code)',
      summary:
          'Scaffold only the Studio shell for existing repos or custom stacks.',
      tags: ['empty', 'custom', 'existing'],
    ),
    StudioStarterOptionInfo(
      id: 'ts_webgpu',
      label: 'TypeScript WebGPU',
      summary:
          'Vite + TypeScript + Three.js WebGPU starter with WebGL2 fallback.',
      tags: [
        'typescript',
        'ts',
        'threejs',
        'webgpu',
        'webgl2',
        'vite',
        'browser',
      ],
    ),
    StudioStarterOptionInfo(
      id: 'rust_gpu',
      label: 'Rust GPU (Native + Web)',
      summary:
          'Engine-free wgpu 24 + winit 0.30 starter with procedural GLB tool.',
      tags: [
        'rust',
        'wgpu',
        'winit',
        'glam',
        'webgpu',
        'webgl2',
        'wasm',
        'native',
        'glb',
      ],
    ),
    StudioStarterOptionInfo(
      id: 'c_webgl',
      label: 'C99 WebGL2 (Native + Web)',
      summary: 'Engine-free C99 + GLSL ES 3.00 starter with Emscripten WebGL2 build.',
      tags: [
        'c',
        'c99',
        'emscripten',
        'webgl2',
        'gles3',
        'wasm',
        'native',
        'glb',
      ],
    ),
    StudioStarterOptionInfo(
      id: 'ts_fullstack',
      label: 'TypeScript Fullstack (Bun)',
      summary: 'Bun workspace with shared types, API, and web app.',
      tags: ['typescript', 'ts', 'bun', 'fullstack', 'api', 'web'],
    ),
    StudioStarterOptionInfo(
      id: 'rust_api',
      label: 'Rust API',
      summary: 'Cargo HTTP API starter with /health.',
      tags: ['rust', 'cargo', 'http', 'api', 'backend'],
    ),
    StudioStarterOptionInfo(
      id: 'go_api',
      label: 'Go API',
      summary: 'Stdlib Go HTTP API starter with tests.',
      tags: ['go', 'golang', 'http', 'api', 'backend'],
    ),
    StudioStarterOptionInfo(
      id: 'polyglot_monorepo',
      label: 'Polyglot Monorepo',
      summary: 'Neutral apps/services/packages/contracts skeleton with delegating root justfile.',
      tags: ['monorepo', 'polyglot', 'multi-service'],
    ),
    StudioStarterOptionInfo(
      id: 'python_aec',
      label: 'Python AEC (Open Standards)',
      summary:
          'Stdlib Python starter generating IFC, DXF, GeoJSON, calc, and BOQ.',
      tags: ['python', 'aec', 'ifc', 'dxf', 'geojson', 'boq'],
    ),
    StudioStarterOptionInfo(
      id: 'python_eda',
      label: 'Python EDA (KiCad / SPICE)',
      summary: 'Stdlib Python starter generating KiCad schematic, PCB, Gerber, SPICE, and BOM.',
      tags: ['python', 'eda', 'kicad', 'pcb', 'spice', 'gerber'],
    ),
    StudioStarterOptionInfo(
      id: 'python_hdl',
      label: 'Python HDL (SV / VCD / DEF)',
      summary: 'Stdlib Python starter generating SystemVerilog, SDC, VCD, DEF, and timing checks.',
      tags: ['python', 'hdl', 'systemverilog', 'rtl', 'vcd', 'asic', 'fpga'],
    ),
  ];

  List<StudioStarterOptionInfo> get _effectiveStarterOptions {
    final opts = _selected?.starterOptions;
    if (opts != null && opts.isNotEmpty) {
      return opts;
    }
    return _starterOptions;
  }

  bool get _isSetupMode =>
      widget.bannerMessage != null && widget.bannerMessage!.isNotEmpty;

  @override
  void initState() {
    super.initState();
    if (widget.templates.isNotEmpty) {
      _selectTemplate(widget.templates.first);
    }
    final initialRoot = widget.initialRootPath?.trim() ?? '';
    if (initialRoot.isNotEmpty) {
      _pathController.text = initialRoot;
    }
    final initialName = widget.initialName?.trim() ?? '';
    if (initialName.isNotEmpty) {
      _nameController.text = initialName;
    } else if (initialRoot.isNotEmpty) {
      final base = p.basename(initialRoot);
      if (base.isNotEmpty && base != '.' && base != '/') {
        _nameController.text = base;
      }
    }
    final initialGitName = widget.initialGitUserName?.trim() ?? '';
    if (initialGitName.isNotEmpty) {
      _gitNameController.text = initialGitName;
    }
    final initialGitEmail = widget.initialGitUserEmail?.trim() ?? '';
    if (initialGitEmail.isNotEmpty) {
      _gitEmailController.text = initialGitEmail;
    }
  }

  Future<void> _browseDirectory() async {
    final current = _pathController.text.trim();
    final initialDir = current.isEmpty ? null : current;
    final picked = await resolvePickDirectory(widget.pickDirectory)(
      initialDirectory: initialDir,
    );
    if (picked == null || picked.isEmpty || !mounted) return;
    setState(() {
      _pathController.text = picked;
      if (_nameController.text.trim().isEmpty) {
        final base = p.basename(picked);
        if (base.isNotEmpty && base != '.' && base != '/') {
          _nameController.text = base;
        }
      }
      _validationError = null;
    });
  }

  @override
  void dispose() {
    _nameController.dispose();
    _pathController.dispose();
    _gitNameController.dispose();
    _gitEmailController.dispose();
    _starterFilterController.dispose();
    super.dispose();
  }

  void _selectTemplate(StudioTemplateInfo template) {
    setState(() {
      _selected = template;
      _starterFilterController.clear();
      _modules = template.modules.toSet();
      _targetRuntime = _isSetupMode
          ? 'none'
          : (template.targetRuntime != null &&
                    _effectiveStarterOptions.any(
                      (o) => o.id == template.targetRuntime,
                    )
                ? template.targetRuntime!
                : 'none');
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
    if (RegExp(r'[A-Za-z]').allMatches(name).length < 3) {
      setState(
        () => _validationError =
            'Project name must contain at least 3 letters for ticket keys.',
      );
      return;
    }
    if (rootPath.isEmpty) {
      setState(() => _validationError = 'Project directory is required.');
      return;
    }
    final gitName = _gitNameController.text.trim();
    final gitEmail = _gitEmailController.text.trim();
    Navigator.of(context).pop(
      TemplateGalleryResult(
        name: name,
        rootPath: rootPath,
        templateId: template.id,
        studioKind: template.studioKind,
        modules: _modules.toList(growable: false),
        targetRuntime: _targetRuntime,
        gitUserName: gitName.isEmpty ? null : gitName,
        gitUserEmail: gitEmail.isEmpty ? null : gitEmail,
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final groups = <(String, String)>[
      ('flagship', 'Flagship Studios'),
      ('extended', 'Extended Blueprints'),
    ];
    final isSetupMode =
        widget.bannerMessage != null && widget.bannerMessage!.isNotEmpty;
    return DialogShell(
      title: isSetupMode ? 'Setup Studio Project' : 'New Studio Project',
      icon: Icons.auto_awesome_mosaic_outlined,
      maxWidth: 820,
      maxHeight: 660,
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Expanded(
              child: SingleChildScrollView(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    if (isSetupMode) ...[
                      Container(
                        key: const Key('studio-template-banner'),
                        margin: const EdgeInsets.only(bottom: 10),
                        padding: const EdgeInsets.symmetric(
                          horizontal: 12,
                          vertical: 8,
                        ),
                        decoration: BoxDecoration(
                          color: colors.tintFill(colors.warning),
                          borderRadius: BorderRadius.circular(8),
                          border: Border.all(
                            color: colors.warning.withValues(alpha: 0.4),
                          ),
                        ),
                        child: Row(
                          children: [
                            Icon(
                              Icons.info_outline,
                              size: 15,
                              color: colors.warning,
                            ),
                            const SizedBox(width: 8),
                            Expanded(
                              child: Text(
                                widget.bannerMessage!,
                                style: TextStyle(
                                  fontSize: 13.0,
                                  color: colors.foreground,
                                ),
                              ),
                            ),
                          ],
                        ),
                      ),
                    ],
                    for (final (cat, label) in groups) ...[
                      if (widget.templates.any((t) => t.category == cat)) ...[
                        Padding(
                          padding: const EdgeInsets.only(top: 6, bottom: 8),
                          child: Text(
                            label.toUpperCase(),
                            style: TextStyle(
                              fontSize: 12.5,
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
                        const SizedBox(width: 8),
                        OutlinedButton.icon(
                          key: const Key('studio-template-browse'),
                          onPressed: _browseDirectory,
                          icon: const Icon(
                            Icons.folder_open_outlined,
                            size: 14,
                          ),
                          label: const Text('Browse…'),
                        ),
                      ],
                    ),
                    const SizedBox(height: 8),
                    GitAuthorFields(
                      nameController: _gitNameController,
                      emailController: _gitEmailController,
                      nameKey: const Key('studio-template-git-name'),
                      emailKey: const Key('studio-template-git-email'),
                    ),
                    if (_selected != null &&
                        _selected!.description.isNotEmpty) ...[
                      const SizedBox(height: 8),
                      Text(
                        _selected!.description,
                        style: TextStyle(
                          fontSize: 12.5,
                          color: colors.mutedForeground,
                        ),
                      ),
                    ],
                    const SizedBox(height: 4),
                    Text(
                      'Creates studio.jsonc, CONSTITUTION.md, studio/, and docs/ without overwriting existing code. Choose None to set up your stack with Director.',
                      style: TextStyle(
                        fontSize: 12.0,
                        color: colors.mutedForeground,
                      ),
                    ),
                    const SizedBox(height: 8),
                    Wrap(
                      spacing: 6,
                      runSpacing: 6,
                      crossAxisAlignment: WrapCrossAlignment.center,
                      children: [
                        Text(
                          'Starter:',
                          style: TextStyle(
                            fontSize: 12.5,
                            fontWeight: FontWeight.w600,
                            color: colors.mutedForeground,
                          ),
                        ),
                        if (_effectiveStarterOptions.length > 2)
                          SizedBox(
                            width: 220,
                            child: TextField(
                              key: const Key('studio-template-starter-search'),
                              controller: _starterFilterController,
                              onChanged: (_) => setState(() {}),
                              decoration: InputDecoration(
                                isDense: true,
                                contentPadding: const EdgeInsets.symmetric(
                                  horizontal: 8,
                                  vertical: 6,
                                ),
                                prefixIcon: const Icon(Icons.search, size: 15),
                                hintText: 'Filter by name or tag',
                                border: OutlineInputBorder(
                                  borderRadius: BorderRadius.circular(8),
                                ),
                              ),
                            ),
                          ),
                        for (final opt in _effectiveStarterOptions.where(
                          (o) => o.matchesQuery(_starterFilterController.text),
                        ))
                          Tooltip(
                            message: opt.tags.isEmpty
                                ? opt.summary
                                : '${opt.summary}\nTags: ${opt.tags.join(', ')}',
                            child: ChoiceChip(
                              key: Key('studio-template-starter-${opt.id}'),
                              label: Text(opt.label),
                              selected: _targetRuntime == opt.id,
                              onSelected: (_) =>
                                  setState(() => _targetRuntime = opt.id),
                            ),
                          ),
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
                            fontSize: 12.5,
                            fontWeight: FontWeight.w600,
                            color: colors.mutedForeground,
                          ),
                        ),
                        for (final moduleId in allStudioModules)
                          Tooltip(
                            message: studioModuleDescription(moduleId),
                            child: FilterChip(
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
                          ),
                      ],
                    ),
                    if (_validationError != null) ...[
                      const SizedBox(height: 8),
                      Text(
                        _validationError!,
                        style: TextStyle(
                          fontSize: 13.0,
                          color: colors.destructive,
                        ),
                      ),
                    ],
                  ],
                ),
              ),
            ),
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
    return TapSurface(
      key: Key('studio-template-card-${template.id}'),
      borderRadius: AppRadii.radiusMd,
      selected: selected,
      selectedColor: colors.tintFill(colors.primary),
      color: colors.card,
      onTap: onTap,
      child: Container(
        width: 244,
        padding: const EdgeInsets.all(10),
        decoration: BoxDecoration(
          borderRadius: AppRadii.radiusMd,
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
                fontSize: 13.5,
                fontWeight: FontWeight.w600,
                color: colors.foregroundStrong,
              ),
            ),
            const SizedBox(height: 3),
            Text(
              template.tagline,
              maxLines: 2,
              overflow: TextOverflow.ellipsis,
              style: TextStyle(fontSize: 12.0, color: colors.mutedForeground),
            ),
            const SizedBox(height: 6),
            Wrap(
              key: Key('studio-template-card-modules-${template.id}'),
              spacing: 4,
              runSpacing: 4,
              children: [
                if (template.modules.isEmpty)
                  _ModulePill(
                    label: 'Pick modules',
                    colors: colors,
                    muted: true,
                  )
                else
                  for (final moduleId in template.modules)
                    _ModulePill(
                      label: studioModuleLabel(moduleId),
                      colors: colors,
                    ),
              ],
            ),
          ],
        ),
      ),
    );
  }
}

class _ModulePill extends StatelessWidget {
  const _ModulePill({
    required this.label,
    required this.colors,
    this.muted = false,
  });

  final String label;
  final AppColors colors;
  final bool muted;

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 5, vertical: 2),
      decoration: BoxDecoration(
        color: muted ? colors.muted : colors.background,
        borderRadius: BorderRadius.circular(4),
        border: Border.all(color: colors.hairline),
      ),
      child: Text(
        label,
        style: TextStyle(
          fontSize: 12.0,
          fontWeight: FontWeight.w500,
          color: muted ? colors.mutedForeground : colors.foreground,
        ),
      ),
    );
  }
}
