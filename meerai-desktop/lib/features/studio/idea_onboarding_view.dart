import 'dart:async';
import 'dart:io';

import 'package:material_ui/material_ui.dart';
import 'package:path/path.dart' as p;

import '../../api/studio_api_client.dart';
import '../../theme/app_theme.dart';
import '../../ui/pick_directory.dart';
import '../../ui/shared/git_author_fields.dart';
import '../../ui/widgets/brand_mark.dart';

class IdeaOnboardingView extends StatefulWidget {
  const IdeaOnboardingView({
    super.key,
    required this.client,
    required this.onProjectCreated,
    required this.onOpenExistingFolder,
    required this.onBrowseTemplates,
  });

  final StudioApiClient? client;
  final Future<void> Function(StudioProjectInfo project) onProjectCreated;
  final VoidCallback onOpenExistingFolder;
  final VoidCallback onBrowseTemplates;

  @override
  State<IdeaOnboardingView> createState() => _IdeaOnboardingViewState();
}

class _IdeaOnboardingViewState extends State<IdeaOnboardingView> {
  final TextEditingController _pitchCtrl = TextEditingController();
  final TextEditingController _nameCtrl = TextEditingController();
  final TextEditingController _pathCtrl = TextEditingController();
  final TextEditingController _gitNameCtrl = TextEditingController();
  final TextEditingController _gitEmailCtrl = TextEditingController();
  String _preset = 'game';
  String _starterTemplate = 'ts_threejs';
  bool _kickoffInterview = true;
  bool _creating = false;
  String? _error;

  static const _presets = [
    ('game', 'Game'),
    ('video', 'Video'),
    ('audio', 'Audio'),
    ('design', 'Design'),
    ('dev', 'Dev'),
    ('architecture', 'Architecture'),
    ('civil', 'Civil'),
    ('home_design', 'Home'),
    ('interior_design', 'Interior'),
    ('pcb_electronics', 'PCB / EDA'),
    ('ic_design', 'IC / HDL'),
    ('custom', 'Custom'),
  ];

  static List<(String, String)> _startersForPreset(String preset) {
    return switch (preset) {
      'game' => const [
        ('ts_threejs', 'TypeScript Three.js'),
        ('none', 'None (setup with Director)'),
      ],
      'dev' => const [
        ('none', 'None (setup with Director)'),
        ('ts_fullstack', 'TypeScript Fullstack (Bun)'),
        ('rust_api', 'Rust API'),
        ('go_api', 'Go API'),
        ('polyglot_monorepo', 'Polyglot Monorepo'),
      ],
      'architecture' || 'civil' || 'home_design' || 'interior_design' => const [
        ('none', 'None (setup with Director)'),
        ('python_aec', 'Python AEC (Open Standards)'),
      ],
      'pcb_electronics' => const [
        ('none', 'None (setup with Director)'),
        ('python_eda', 'Python EDA (KiCad / SPICE)'),
      ],
      'ic_design' => const [
        ('none', 'None (setup with Director)'),
        ('python_hdl', 'Python HDL (SV / VCD / DEF)'),
      ],
      'custom' => const [
        ('none', 'None (setup with Director)'),
        ('ts_fullstack', 'TypeScript Fullstack (Bun)'),
        ('rust_api', 'Rust API'),
        ('go_api', 'Go API'),
        ('polyglot_monorepo', 'Polyglot Monorepo'),
        ('ts_threejs', 'TypeScript Three.js'),
        ('python_aec', 'Python AEC (Open Standards)'),
        ('python_eda', 'Python EDA (KiCad / SPICE)'),
        ('python_hdl', 'Python HDL (SV / VCD / DEF)'),
      ],
      _ => const [('none', 'None (setup with Director)')],
    };
  }

  @override
  void initState() {
    super.initState();
    final home = Platform.environment['HOME'] ?? Directory.current.path;
    _pathCtrl.text = p.join(home, 'MeeraiStudio', 'new-studio-project');
    unawaited(_loadGitDefaults());
  }

  Future<void> _loadGitDefaults() async {
    final client = widget.client;
    if (client == null) return;
    try {
      final defaults = await client.getGitDefaults();
      if (!mounted) return;
      if (_gitNameCtrl.text.trim().isEmpty &&
          defaults.userName != null &&
          defaults.userName!.isNotEmpty) {
        _gitNameCtrl.text = defaults.userName!;
      }
      if (_gitEmailCtrl.text.trim().isEmpty &&
          defaults.userEmail != null &&
          defaults.userEmail!.isNotEmpty) {
        _gitEmailCtrl.text = defaults.userEmail!;
      }
    } catch (_) {}
  }

  @override
  void dispose() {
    _pitchCtrl.dispose();
    _nameCtrl.dispose();
    _pathCtrl.dispose();
    _gitNameCtrl.dispose();
    _gitEmailCtrl.dispose();
    super.dispose();
  }

  String _slugify(String raw) {
    final cleaned = raw
        .toLowerCase()
        .replaceAll(RegExp(r'[^a-z0-9]+'), '-')
        .replaceAll(RegExp(r'^-+|-+$'), '');
    return cleaned.isEmpty ? 'new-studio-project' : cleaned;
  }

  Future<void> _pickFolder() async {
    final selected = await defaultPickDirectory(
      initialDirectory: _pathCtrl.text.trim().isEmpty
          ? null
          : _pathCtrl.text.trim(),
    );
    if (selected != null && selected.isNotEmpty && mounted) {
      setState(() => _pathCtrl.text = selected);
    }
  }

  Future<void> _createFromIdea() async {
    final client = widget.client;
    if (client == null) return;
    final pitch = _pitchCtrl.text.trim();
    final name = _nameCtrl.text.trim();
    if (name.isEmpty) {
      setState(() => _error = 'Project name is required.');
      return;
    }
    if (RegExp(r'[A-Za-z]').allMatches(name).length < 3) {
      setState(
        () => _error =
            'Project name must contain at least 3 letters for ticket keys.',
      );
      return;
    }
    final rootPath = _pathCtrl.text.trim();
    if (rootPath.isEmpty) {
      setState(() => _error = 'Choose a project folder path.');
      return;
    }

    setState(() {
      _creating = true;
      _error = null;
    });
    try {
      final gitName = _gitNameCtrl.text.trim();
      final gitEmail = _gitEmailCtrl.text.trim();
      final project = await client.createProject(
        name: name,
        rootPath: rootPath,
        templateId: _preset,
        studioKind: _preset == 'custom' ? 'custom' : _preset,
        modules: _preset == 'custom' ? const ['dev'] : null,
        targetRuntime: _starterTemplate,
        scaffold: true,
        gitUserName: gitName.isEmpty ? null : gitName,
        gitUserEmail: gitEmail.isEmpty ? null : gitEmail,
      );
      if (_kickoffInterview) {
        final goal = pitch.isEmpty ? 'Craft $name from idea to ship.' : pitch;
        final stackGuidance = _stackGuidanceForPreset(
          _preset,
          _starterTemplate,
        );
        final constitution =
            '# $name Constitution\n\n## Vision\n\n$goal\n\n## Stack & Workflow\n\n- Studio preset: $_preset\n- Starter template: $_starterTemplate\n- $stackGuidance\n';
        try {
          final current = await client.getConstitution(project.id);
          await client.updateConstitution(
            project.id,
            content: constitution,
            baseSha256: current.sha256,
          );
        } catch (_) {
          await client.updateConstitution(project.id, content: constitution);
        }
        await client.createMilestone(
          project.id,
          title: 'Foundation',
          description: 'Align constitution, architecture, and core assets.',
          sortOrder: 1,
        );
        final sliceTitle = switch (_preset) {
          'game' => 'Playable Slice',
          'dev' => 'Working Slice',
          _ => 'First Deliverable',
        };
        await client.createMilestone(
          project.id,
          title: sliceTitle,
          description: 'Build and verify the first end-to-end slice.',
          sortOrder: 2,
        );
        if (pitch.isNotEmpty) {
          try {
            final thread = await client.createThread(
              project.id,
              kind: 'director',
              roleId: 'director',
              title: 'Kickoff plan',
            );
            unawaited(_sendKickoffPrompt(client, project.id, thread.id, pitch));
          } catch (_) {}
        }
      }
      if (!mounted) return;
      await widget.onProjectCreated(project);
    } catch (err) {
      if (mounted) {
        setState(() {
          _error = err.toString();
          _creating = false;
        });
      }
    }
  }

  String _stackGuidanceForPreset(String preset, String starterTemplate) {
    if (starterTemplate == 'none') {
      return 'No starter template scaffolded; configure stack and setup with Director (or keep existing repo stack).';
    }
    if (starterTemplate == 'ts_fullstack') {
      return 'Primary pipeline: Bun workspace (packages/shared, apps/web, apps/api), design tokens, automated tests, and optional AI tooling.';
    }
    if (starterTemplate == 'rust_api') {
      return 'Primary pipeline: Rust HTTP API starter (Cargo), /health contract, unit/integration tests, and justfile commands.';
    }
    if (starterTemplate == 'go_api') {
      return 'Primary pipeline: Go HTTP API starter (go.mod), /health contract, httptest suite, and justfile commands.';
    }
    if (starterTemplate == 'polyglot_monorepo') {
      return 'Primary pipeline: Neutral apps/, services/, packages/, and contracts/ monorepo whose root justfile delegates build/check/test to child services.';
    }
    if (starterTemplate == 'python_aec') {
      return 'Primary pipeline: Stdlib Python 3 AEC generator (.ifc, .dxf, .geojson, .calc.json, .boq.json) with justfile build/check/test.';
    }
    if (starterTemplate == 'python_eda') {
      return 'Primary pipeline: Stdlib Python 3 EDA generator (.kicad_sch, .kicad_pcb, .gbr, .cir, .bom.json) with justfile build/check/test.';
    }
    if (starterTemplate == 'python_hdl') {
      return 'Primary pipeline: Stdlib Python 3 HDL generator (.sv, .sdc, .vcd, .def, .calc.json) with justfile build/check/test.';
    }
    return switch (preset) {
      'game' => 'Primary 3D/2D pipeline: Three.js WebGPU, procedural geometry/shaders, SVG/Canvas 2D, and optional AI media providers (Blender/Aseprite optional).',
      'dev' => 'Primary pipeline: Frontend, backend, shared API/data contracts, automated tests, design tokens, and optional AI tooling (Prompt Arena, evals, MCP).',
      'video' => 'Primary pipeline: Storyboards, .timeline.json/.otio, Motion Canvas, captions, and optional AI media/FFmpeg.',
      'audio' => 'Primary pipeline: Multitrack .daw.json stems, Foley/SFX, TTS, and -14 LUFS mastering.',
      'design' => 'Primary pipeline: W3C DTCG 2025.10 tokens, artboards, WCAG AA/AAA audits, and multi-target UI codegen.',
      'architecture' => 'Primary pipeline: Open-standard .ifc, .dxf, .glb, and .boq.json schedules (licensed architect/PE review required before construction).',
      'civil' => 'Primary pipeline: Open-standard .geojson, .dxf, .calc.json, and .boq.json schedules (licensed PE sign-off required before construction).',
      'home_design' => 'Primary pipeline: Residential floor plans (.dxf/.ifc), Neufert/NKBA metric clearances, 3D staging, and renovation BOQ.',
      'interior_design' => 'Primary pipeline: Room zoning, DTCG palettes, 3-layer lighting (CCT/CRI), 3D staging, and FF&E schedules (.boq.json).',
      'pcb_electronics' => 'Primary pipeline: KiCad schematics/PCBs, RS-274X Gerbers, SPICE netlists, and BOM checks (ERC/DRC/DFM & EE review required).',
      'ic_design' => 'Primary pipeline: Synthesizable SystemVerilog RTL, SDC timing, VCD waveforms, and LEF/DEF floorplans (STA/DRC/LVS signoff required).',
      _ => 'Primary pipeline: Composable Studio workspace aligned with enabled modules.',
    };
  }

  String _kickoffPlanPromptForPreset(
    String preset,
    String starterTemplate,
    String pitch,
  ) {
    if (starterTemplate == 'none') {
      return 'New project pitch: "$pitch"\n\nNo starter template was scaffolded. Inspect the workspace first, confirm or propose the best stack (Rust, Go, TypeScript, Python, etc.) for this pitch, update CONSTITUTION.md once aligned, and outline bootstrap plus the first Change Requests.';
    }
    final planFocus = switch (preset) {
      'game' => 'a concrete Three.js-native (Blender-optional) plan',
      'dev' =>
        'a concrete architecture, frontend/backend stack, and contract plan',
      'video' => 'a concrete shot-list and timeline plan',
      'audio' => 'a concrete stem and mix plan',
      'design' => 'a concrete design system and token plan',
      _ => 'a concrete architecture plan aligned with the enabled modules',
    };
    return 'New project pitch: "$pitch"\n\nReview the constitution and milestones, propose $planFocus, and outline the first Change Requests we should execute.';
  }

  Future<void> _sendKickoffPrompt(
    StudioApiClient client,
    String projectId,
    String threadId,
    String pitch,
  ) async {
    try {
      await client.sendThreadPrompt(
        projectId,
        threadId,
        prompt: _kickoffPlanPromptForPreset(_preset, _starterTemplate, pitch),
        roleId: 'director',
      );
    } catch (_) {}
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Center(
      key: const Key('studio-idea-onboarding'),
      child: SingleChildScrollView(
        padding: const EdgeInsets.symmetric(horizontal: 24, vertical: 14),
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 680),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              const Row(
                children: [
                  BrandMark(size: 36, subtle: true),
                  SizedBox(width: 12),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(
                          'Start from an Idea',
                          style: TextStyle(
                            fontSize: 20,
                            fontWeight: FontWeight.w700,
                          ),
                        ),
                        Text(
                          'Describe what you want to craft. Studio sets up your team, constitution, and milestones.',
                          style: TextStyle(fontSize: 13.5),
                        ),
                      ],
                    ),
                  ),
                ],
              ),
              const SizedBox(height: 12),
              Container(
                padding: const EdgeInsets.all(14),
                decoration: BoxDecoration(
                  color: colors.card,
                  borderRadius: BorderRadius.circular(12),
                  border: Border.all(color: colors.hairline),
                ),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    TextField(
                      key: const Key('studio-idea-pitch-input'),
                      controller: _pitchCtrl,
                      minLines: 2,
                      maxLines: 4,
                      onChanged: (val) {
                        if (_nameCtrl.text.trim().isEmpty && val.isNotEmpty) {
                          final home =
                              Platform.environment['HOME'] ??
                              Directory.current.path;
                          final slug = _slugify(
                            val.split(RegExp(r'\s+')).take(3).join(' '),
                          );
                          _pathCtrl.text = p.join(home, 'MeeraiStudio', slug);
                        }
                      },
                      decoration: const InputDecoration(
                        labelText: 'What are you building? (1–3 sentences)',
                        hintText: 'e.g. A stylized 3D tower defense game where players reshape enemy paths in real time.',
                        border: OutlineInputBorder(),
                      ),
                    ),
                    const SizedBox(height: 8),
                    Text(
                      'Studio Preset',
                      style: TextStyle(
                        fontSize: 13.0,
                        fontWeight: FontWeight.w600,
                        color: colors.mutedForeground,
                      ),
                    ),
                    const SizedBox(height: 6),
                    Wrap(
                      spacing: 6,
                      runSpacing: 6,
                      children: [
                        for (final (id, label) in _presets)
                          ChoiceChip(
                            label: Text(label),
                            selected: _preset == id,
                            onSelected: (_) => setState(() {
                              _preset = id;
                              _starterTemplate = _startersForPreset(id)
                                  .first
                                  .$1;
                            }),
                          ),
                      ],
                    ),
                    const SizedBox(height: 8),
                    Text(
                      'Starter Template',
                      style: TextStyle(
                        fontSize: 13.0,
                        fontWeight: FontWeight.w600,
                        color: colors.mutedForeground,
                      ),
                    ),
                    const SizedBox(height: 6),
                    Wrap(
                      spacing: 6,
                      runSpacing: 6,
                      children: [
                        for (final (id, label) in _startersForPreset(_preset))
                          ChoiceChip(
                            key: Key('studio-idea-starter-$id'),
                            label: Text(label),
                            selected: _starterTemplate == id,
                            onSelected: (_) =>
                                setState(() => _starterTemplate = id),
                          ),
                      ],
                    ),
                    const SizedBox(height: 4),
                    Text(
                      'Choose a starter template, or select None to configure your stack with Director.',
                      style: TextStyle(
                        fontSize: 12.0,
                        color: colors.mutedForeground,
                      ),
                    ),
                    const SizedBox(height: 8),
                    TextField(
                      key: const Key('studio-idea-name-input'),
                      controller: _nameCtrl,
                      onChanged: (val) {
                        final trimmed = val.trim();
                        if (trimmed.isNotEmpty) {
                          final home =
                              Platform.environment['HOME'] ??
                              Directory.current.path;
                          final defaultPrefix = p.join(home, 'MeeraiStudio');
                          if (_pathCtrl.text.trim().isEmpty ||
                              _pathCtrl.text.trim().startsWith(defaultPrefix)) {
                            _pathCtrl.text = p.join(
                              defaultPrefix,
                              _slugify(trimmed),
                            );
                          }
                        }
                      },
                      decoration: const InputDecoration(
                        labelText: 'Project Name',
                        hintText:
                            'At least 3 letters (e.g. DefenceInDepth -> DEF-1)',
                        isDense: true,
                        border: OutlineInputBorder(),
                      ),
                    ),
                    const SizedBox(height: 8),
                    Row(
                      children: [
                        Expanded(
                          child: TextField(
                            key: const Key('studio-idea-path-input'),
                            controller: _pathCtrl,
                            decoration: const InputDecoration(
                              labelText: 'Project Folder',
                              isDense: true,
                              border: OutlineInputBorder(),
                            ),
                          ),
                        ),
                        const SizedBox(width: 8),
                        OutlinedButton.icon(
                          onPressed: () => unawaited(_pickFolder()),
                          icon: const Icon(
                            Icons.folder_open_outlined,
                            size: 15,
                          ),
                          label: const Text('Browse'),
                        ),
                      ],
                    ),
                    const SizedBox(height: 8),
                    GitAuthorFields(
                      nameController: _gitNameCtrl,
                      emailController: _gitEmailCtrl,
                      nameKey: const Key('studio-idea-git-name-input'),
                      emailKey: const Key('studio-idea-git-email-input'),
                      nameLabel: 'Git Name (optional)',
                      emailLabel: 'Git Email (optional)',
                      outlined: true,
                      spacing: 8,
                    ),
                    const SizedBox(height: 4),
                    Material(
                      color: Colors.transparent,
                      child: CheckboxListTile(
                        key: const Key('studio-kickoff-checkbox'),
                        contentPadding: EdgeInsets.zero,
                        dense: true,
                        visualDensity: VisualDensity.compact,
                        value: _kickoffInterview,
                        onChanged: (v) =>
                            setState(() => _kickoffInterview = v ?? true),
                        title: const Text(
                          'Draft initial Constitution & starter Milestones (Kickoff)',
                          style: TextStyle(fontSize: 13.5),
                        ),
                      ),
                    ),
                    if (_error != null) ...[
                      const SizedBox(height: 8),
                      Text(
                        _error!,
                        style: TextStyle(
                          fontSize: 13.0,
                          color: colors.destructive,
                        ),
                      ),
                    ],
                    const SizedBox(height: 6),
                    Wrap(
                      spacing: 10,
                      runSpacing: 8,
                      children: [
                        FilledButton.icon(
                          key: const Key('studio-idea-create-btn'),
                          onPressed: _creating || widget.client == null
                              ? null
                              : () => unawaited(_createFromIdea()),
                          icon: const Icon(Icons.auto_awesome, size: 16),
                          label: Text(
                            _creating ? 'Creating…' : 'Create Studio Project',
                          ),
                        ),
                        OutlinedButton.icon(
                          key: const Key('studio-onboarding-open-folder-btn'),
                          onPressed: widget.onOpenExistingFolder,
                          icon: const Icon(
                            Icons.folder_open_outlined,
                            size: 16,
                          ),
                          label: const Text('Open Existing Folder'),
                        ),
                        TextButton.icon(
                          key: const Key('studio-onboarding-templates-btn'),
                          onPressed: widget.onBrowseTemplates,
                          icon: const Icon(Icons.grid_view_outlined, size: 16),
                          label: const Text('Browse Templates'),
                        ),
                      ],
                    ),
                  ],
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
