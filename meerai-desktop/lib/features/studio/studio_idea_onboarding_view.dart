import 'dart:async';
import 'dart:io';

import 'package:material_ui/material_ui.dart';
import 'package:path/path.dart' as p;

import '../../api/studio_api_client.dart';
import '../../theme/app_theme.dart';
import '../../ui/pick_directory.dart';
import '../../ui/shared/git_author_fields.dart';
import '../../ui/widgets/brand_mark.dart';
import 'starter_requirements_panel.dart';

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
  final TextEditingController _starterFilterCtrl = TextEditingController();
  String _preset = 'game';
  String _starterTemplate = 'ts_webgpu';
  bool _kickoffInterview = true;
  bool _creating = false;
  bool _loadingToolchains = false;
  List<StudioTemplateInfo> _serverTemplates = const [];
  List<StudioToolchainStatusInfo> _hostToolchains = const [];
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

  static List<StudioStarterOptionInfo> _startersForPreset(String preset) {
    const none = StudioStarterOptionInfo(
      id: 'none',
      label: 'None (setup with Director)',
      summary:
          'Scaffold only the Studio shell for existing repos or custom stacks.',
      tags: ['empty', 'custom', 'existing'],
    );
    const tsWebgpu = StudioStarterOptionInfo(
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
    );
    const rustGpu = StudioStarterOptionInfo(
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
    );
    const cWebgl = StudioStarterOptionInfo(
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
    );
    const fullstack = StudioStarterOptionInfo(
      id: 'ts_fullstack',
      label: 'TypeScript Fullstack (Bun)',
      summary: 'Bun workspace with shared types, API, and web app.',
      tags: ['typescript', 'ts', 'bun', 'fullstack', 'api', 'web'],
    );
    const rustApi = StudioStarterOptionInfo(
      id: 'rust_api',
      label: 'Rust API',
      summary: 'Cargo HTTP API starter with /health.',
      tags: ['rust', 'cargo', 'http', 'api', 'backend'],
    );
    const goApi = StudioStarterOptionInfo(
      id: 'go_api',
      label: 'Go API',
      summary: 'Stdlib Go HTTP API starter with tests.',
      tags: ['go', 'golang', 'http', 'api', 'backend'],
    );
    const pythonAec = StudioStarterOptionInfo(
      id: 'python_aec',
      label: 'Python AEC (Open Standards)',
      summary:
          'Stdlib Python starter generating IFC, DXF, GeoJSON, calc, and BOQ.',
      tags: ['python', 'aec', 'ifc', 'dxf', 'geojson', 'boq'],
    );
    const pythonEda = StudioStarterOptionInfo(
      id: 'python_eda',
      label: 'Python EDA (KiCad / SPICE)',
      summary: 'Stdlib Python starter generating KiCad schematic, PCB, Gerber, SPICE, and BOM.',
      tags: ['python', 'eda', 'kicad', 'pcb', 'spice', 'gerber'],
    );
    const pythonHdl = StudioStarterOptionInfo(
      id: 'python_hdl',
      label: 'Python HDL (SV / VCD / DEF)',
      summary: 'Stdlib Python starter generating SystemVerilog, SDC, VCD, DEF, and timing checks.',
      tags: ['python', 'hdl', 'systemverilog', 'rtl', 'vcd', 'asic', 'fpga'],
    );
    const polyglot = StudioStarterOptionInfo(
      id: 'polyglot_monorepo',
      label: 'Polyglot Monorepo',
      summary: 'Neutral apps/services/packages/contracts skeleton with delegating root justfile.',
      tags: ['monorepo', 'polyglot', 'multi-service'],
    );
    return switch (preset) {
      'game' => const [tsWebgpu, rustGpu, cWebgl, none],
      'dev' => const [none, fullstack, rustApi, goApi, polyglot],
      'architecture' || 'civil' || 'home_design' || 'interior_design' => const [
        none,
        pythonAec,
      ],
      'pcb_electronics' => const [none, pythonEda],
      'ic_design' => const [none, pythonHdl],
      'custom' => const [
        none,
        fullstack,
        rustApi,
        goApi,
        polyglot,
        tsWebgpu,
        rustGpu,
        cWebgl,
        pythonAec,
        pythonEda,
        pythonHdl,
      ],
      _ => const [none],
    };
  }

  List<StudioStarterOptionInfo> _effectiveStartersForPreset(String preset) {
    for (final tpl in _serverTemplates) {
      if (tpl.id == preset && tpl.starterOptions.isNotEmpty) {
        return tpl.starterOptions;
      }
    }
    return _startersForPreset(preset);
  }

  StudioStarterOptionInfo? get _selectedStarterOption {
    final starters = _effectiveStartersForPreset(_preset);
    for (final opt in starters) {
      if (opt.id == _starterTemplate) return opt;
    }
    return starters.isEmpty ? null : starters.first;
  }

  @override
  void initState() {
    super.initState();
    final home = Platform.environment['HOME'] ?? Directory.current.path;
    _pathCtrl.text = p.join(home, 'MeeraiStudio', 'new-studio-project');
    unawaited(_loadGitDefaults());
    unawaited(_loadTemplatesAndToolchains());
  }

  Future<void> _loadTemplatesAndToolchains() async {
    final client = widget.client;
    if (client == null) return;
    if (mounted) {
      setState(() => _loadingToolchains = true);
    }
    try {
      final results = await Future.wait<Object>([
        client.fetchTemplates().catchError((_) => const <StudioTemplateInfo>[]),
        client.fetchHostToolchains().catchError(
          (_) => const <StudioToolchainStatusInfo>[],
        ),
      ]);
      if (!mounted) return;
      setState(() {
        final tpls = results[0] as List<StudioTemplateInfo>;
        if (tpls.isNotEmpty) {
          _serverTemplates = tpls;
        }
        _hostToolchains = results[1] as List<StudioToolchainStatusInfo>;
        _loadingToolchains = false;
      });
    } catch (_) {
      if (mounted) {
        setState(() => _loadingToolchains = false);
      }
    }
  }

  Future<void> _refreshToolchains() async {
    final client = widget.client;
    if (client == null) return;
    setState(() => _loadingToolchains = true);
    try {
      final toolchains = await client.fetchHostToolchains();
      if (!mounted) return;
      setState(() {
        _hostToolchains = toolchains;
        _loadingToolchains = false;
      });
    } catch (_) {
      if (mounted) {
        setState(() => _loadingToolchains = false);
      }
    }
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
    _starterFilterCtrl.dispose();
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
        await client.createInitiative(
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
        await client.createInitiative(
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
    if (starterTemplate == 'rust_gpu') {
      return 'Primary pipeline: Engine-free Rust wgpu 24 + winit 0.30 + glam + bytemuck with procedural GLB generator and WASM WebGL2 dist/ probe hook.';
    }
    if (starterTemplate == 'c_webgl') {
      return 'Primary pipeline: Engine-free C99 + GLSL ES 3.00 with Emscripten WebGL2 dist/ build, unit tests, and procedural GLB generator.';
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
    const envCheck =
        'First call `studio_inspect_environment` to verify required toolchains for the chosen template; request any missing curated binaries (`just`, `bun`, `uv`, etc.) via `studio_request_permission(kind: "binary")`, and give the operator exact install instructions for any missing system tools before building.';
    if (starterTemplate == 'none') {
      return 'New project pitch: "$pitch"\n\nNo starter template was scaffolded. $envCheck Inspect the workspace, confirm or propose the best stack (Rust, Go, TypeScript, Python, etc.) for this pitch, update CONSTITUTION.md once aligned, and outline bootstrap plus the first Change Requests.';
    }
    final planFocus = switch (starterTemplate) {
      'rust_gpu' => 'a concrete Rust wgpu 24 + WASM WebGL2 plan',
      'c_webgl' => 'a concrete C99 + GLSL ES 3.00 / Emscripten WebGL2 plan',
      _ => switch (preset) {
        'game' => 'a concrete Three.js-native (Blender-optional) plan',
        'dev' =>
          'a concrete architecture, frontend/backend stack, and contract plan',
        'video' => 'a concrete shot-list and timeline plan',
        'audio' => 'a concrete stem and mix plan',
        'design' => 'a concrete design system and token plan',
        _ => 'a concrete architecture plan aligned with the enabled modules',
      },
    };
    return 'New project pitch: "$pitch"\n\n$envCheck\n\nReview the constitution and initiatives, propose $planFocus, and outline the first Change Requests we should execute.';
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
                          'Describe what you want to craft. Studio sets up your team, constitution, and initiatives.',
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
                              _starterFilterCtrl.clear();
                              _starterTemplate = _effectiveStartersForPreset(id)
                                  .first
                                  .id;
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
                    if (_effectiveStartersForPreset(_preset).length > 2) ...[
                      TextField(
                        key: const Key('studio-idea-starter-search'),
                        controller: _starterFilterCtrl,
                        onChanged: (_) => setState(() {}),
                        decoration: InputDecoration(
                          isDense: true,
                          prefixIcon: const Icon(Icons.search, size: 16),
                          hintText: 'Filter starters by name or tag (threejs, wgpu, webgl2...)',
                          border: OutlineInputBorder(
                            borderRadius: BorderRadius.circular(8),
                          ),
                        ),
                      ),
                      const SizedBox(height: 6),
                    ],
                    Wrap(
                      spacing: 6,
                      runSpacing: 6,
                      children: [
                        for (final opt in _effectiveStartersForPreset(
                          _preset,
                        ).where((o) => o.matchesQuery(_starterFilterCtrl.text)))
                          Tooltip(
                            message: opt.tags.isEmpty
                                ? opt.summary
                                : '${opt.summary}\nTags: ${opt.tags.join(', ')}',
                            child: ChoiceChip(
                              key: Key('studio-idea-starter-${opt.id}'),
                              label: Text(opt.label),
                              selected: _starterTemplate == opt.id,
                              onSelected: (_) =>
                                  setState(() => _starterTemplate = opt.id),
                            ),
                          ),
                      ],
                    ),
                    if (_selectedStarterOption != null &&
                        _selectedStarterOption!.requirements.isNotEmpty) ...[
                      const SizedBox(height: 8),
                      StarterRequirementsPanel(
                        requirements: _selectedStarterOption!.requirements,
                        toolchains: _hostToolchains,
                        loading: _loadingToolchains,
                        onRefresh: widget.client == null
                            ? null
                            : () => unawaited(_refreshToolchains()),
                      ),
                    ],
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
                          'Draft initial Constitution & starter Initiatives (Kickoff)',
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
