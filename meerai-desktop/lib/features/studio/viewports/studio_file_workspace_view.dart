import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter_svg/flutter_svg.dart';
import 'package:material_ui/material_ui.dart';
import 'package:path/path.dart' as p;

import '../../../api/protocol_models.dart';
import '../../../api/studio_api_client.dart';
import '../../../bridge/rust_bridge.dart';
import '../../../shell/ide_launcher.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/shared/workspace_bundles.dart';
import '../../../ui/shared/workspace_file_operations.dart';
import '../../../ui/shared/workspace_files_panel.dart';
import '../../../ui/widgets/confirm_dialog.dart';
import '../../../ui/widgets/empty_state.dart';
import '../../../ui/widgets/file_language_icon.dart';
import '../../../ui/widgets/markdown_view.dart';
import '../../../ui/widgets/popup_menu.dart';
import '../../../ui/widgets/resizable_pane.dart';
import '../../../ui/widgets/segmented_control.dart';
import '../../../ui/widgets/status_badge.dart';
import '../../../ui/widgets/tap_surface.dart';
import '../studio_controller.dart';
import 'aec_workbench_view.dart';
import 'agent_flow_view.dart';
import 'agent_trace_view.dart';
import 'atlas_preview_view.dart';
import 'design_canvas_view.dart';
import 'design_tokens_view.dart';
import 'domain_inspect_workbench_view.dart';
import 'eval_matrix_view.dart';
import 'model_3d_viewport.dart';
import 'prompt_arena_view.dart';
import 'spine_editor_view.dart';
import 'sprite_sheet_preview_view.dart';
import 'studio_preview_launcher.dart';
import 'video_nle_view.dart';
import 'audio_daw_view.dart';

const int _maxEditableBytes = 512 * 1024;
const int _binaryProbeBytes = 8 * 1024;

enum StudioFileKind {
  markdown,
  svg,
  rasterImage,
  model3d,
  audio,
  video,
  designCanvas,
  designTokens,
  atlas,
  spriteSheet,
  spine,
  tilemap,
  dawProject,
  timeline,
  promptSpec,
  evalSuite,
  a2aCard,
  otelTrace,
  aecDomain,
  edaDomain,
  hdlDomain,
  shader,
  codeText,
  binary,
}

enum StudioFileViewMode { preview, source, edit, split }

StudioFileKind classifyStudioFile(String relPath) {
  final lower = relPath.toLowerCase();
  if (lower.endsWith('.md') || lower.endsWith('.mdx')) {
    return StudioFileKind.markdown;
  }
  if (lower.endsWith('.svg')) return StudioFileKind.svg;
  if (lower.endsWith('.png') ||
      lower.endsWith('.jpg') ||
      lower.endsWith('.jpeg') ||
      lower.endsWith('.webp') ||
      lower.endsWith('.gif') ||
      lower.endsWith('.bmp')) {
    return StudioFileKind.rasterImage;
  }
  if (lower.endsWith('.glb') ||
      lower.endsWith('.gltf') ||
      lower.endsWith('.obj') ||
      lower.endsWith('.spz') ||
      lower.endsWith('.ply')) {
    return StudioFileKind.model3d;
  }
  if (lower.endsWith('.wav') ||
      lower.endsWith('.ogg') ||
      lower.endsWith('.mp3') ||
      lower.endsWith('.flac')) {
    return StudioFileKind.audio;
  }
  if (lower.endsWith('.mp4') ||
      lower.endsWith('.webm') ||
      lower.endsWith('.mov')) {
    return StudioFileKind.video;
  }
  if (lower.endsWith('.design.json')) return StudioFileKind.designCanvas;
  if (lower.endsWith('.tokens.json')) return StudioFileKind.designTokens;
  if (lower.endsWith('.atlas')) return StudioFileKind.atlas;
  if (lower.endsWith('.aseprite.json') ||
      lower.endsWith('.sprite.json') ||
      lower.endsWith('.atlas.json')) {
    return StudioFileKind.spriteSheet;
  }
  if (lower.endsWith('.spine.json')) return StudioFileKind.spine;
  if (lower.endsWith('.tmj') ||
      lower.endsWith('.tmx') ||
      lower.endsWith('.ldtk') ||
      lower.endsWith('.map2d.json')) {
    return StudioFileKind.tilemap;
  }
  if (lower.endsWith('.daw.json')) return StudioFileKind.dawProject;
  if (lower.endsWith('.timeline.json') || lower.endsWith('.otio')) {
    return StudioFileKind.timeline;
  }
  if (lower.endsWith('.prompt.yaml') || lower.endsWith('.prompt.yml')) {
    return StudioFileKind.promptSpec;
  }
  if (lower.endsWith('.eval.json')) return StudioFileKind.evalSuite;
  if (lower.endsWith('.agent-card.json')) return StudioFileKind.a2aCard;
  if (lower.endsWith('.otel.json')) return StudioFileKind.otelTrace;
  if (lower.endsWith('.ifc') ||
      lower.endsWith('.dxf') ||
      lower.endsWith('.geojson') ||
      lower.endsWith('.calc.json') ||
      lower.endsWith('.boq.json')) {
    return StudioFileKind.aecDomain;
  }
  if (lower.endsWith('.kicad_sch') ||
      lower.endsWith('.kicad_pcb') ||
      lower.endsWith('.gbr') ||
      lower.endsWith('.gtl') ||
      lower.endsWith('.gbl') ||
      lower.endsWith('.gto') ||
      lower.endsWith('.gbo') ||
      lower.endsWith('.gts') ||
      lower.endsWith('.gbs') ||
      lower.endsWith('.gm1') ||
      lower.endsWith('.cir') ||
      lower.endsWith('.sp') ||
      lower.endsWith('.spice') ||
      lower.endsWith('.bom.json')) {
    return StudioFileKind.edaDomain;
  }
  if (lower.endsWith('.sv') ||
      lower.endsWith('.svh') ||
      lower.endsWith('.v') ||
      lower.endsWith('.sdc') ||
      lower.endsWith('.vcd') ||
      lower.endsWith('.lef') ||
      lower.endsWith('.def')) {
    return StudioFileKind.hdlDomain;
  }
  if (lower.endsWith('.wgsl') ||
      lower.endsWith('.glsl') ||
      lower.endsWith('.tsl.ts')) {
    return StudioFileKind.shader;
  }
  if (lower.endsWith('.bin') ||
      lower.endsWith('.exe') ||
      lower.endsWith('.zip') ||
      lower.endsWith('.tar') ||
      lower.endsWith('.gz') ||
      lower.endsWith('.pdf') ||
      lower.endsWith('.riv') ||
      lower.endsWith('.lottie')) {
    return StudioFileKind.binary;
  }
  return StudioFileKind.codeText;
}

bool _isStudioDomainKind(StudioFileKind kind) => switch (kind) {
  StudioFileKind.designCanvas ||
  StudioFileKind.designTokens ||
  StudioFileKind.atlas ||
  StudioFileKind.spriteSheet ||
  StudioFileKind.spine ||
  StudioFileKind.tilemap ||
  StudioFileKind.dawProject ||
  StudioFileKind.timeline ||
  StudioFileKind.promptSpec ||
  StudioFileKind.evalSuite ||
  StudioFileKind.a2aCard ||
  StudioFileKind.otelTrace ||
  StudioFileKind.aecDomain ||
  StudioFileKind.edaDomain ||
  StudioFileKind.hdlDomain => true,
  _ => false,
};

bool _isTextEditableKind(StudioFileKind kind) => switch (kind) {
  StudioFileKind.rasterImage ||
  StudioFileKind.model3d ||
  StudioFileKind.audio ||
  StudioFileKind.video ||
  StudioFileKind.binary => false,
  _ => true,
};

bool _supportsSplitMode(StudioFileKind kind) =>
    kind == StudioFileKind.markdown ||
    kind == StudioFileKind.svg ||
    kind == StudioFileKind.designCanvas ||
    kind == StudioFileKind.designTokens ||
    kind == StudioFileKind.atlas ||
    kind == StudioFileKind.spriteSheet ||
    kind == StudioFileKind.spine ||
    kind == StudioFileKind.tilemap ||
    kind == StudioFileKind.dawProject ||
    kind == StudioFileKind.timeline ||
    kind == StudioFileKind.promptSpec ||
    kind == StudioFileKind.evalSuite ||
    kind == StudioFileKind.a2aCard;

String _previewModeLabel(StudioFileKind kind) {
  if (_isStudioDomainKind(kind)) return 'Studio';
  if (kind == StudioFileKind.markdown || kind == StudioFileKind.svg) {
    return 'Preview';
  }
  return 'View';
}

bool _hasWebPreview(StudioFileKind kind) => switch (kind) {
  StudioFileKind.model3d ||
  StudioFileKind.audio ||
  StudioFileKind.video ||
  StudioFileKind.shader ||
  StudioFileKind.svg ||
  StudioFileKind.rasterImage => true,
  _ => false,
};

class _FileBuffer {
  _FileBuffer({
    required this.relPath,
    required this.kind,
    required this.controller,
    required this.originalContent,
  });

  final String relPath;
  StudioFileKind kind;
  final TextEditingController controller;
  String originalContent;
  String? baseSha256;
  bool truncated = false;
  int sizeBytes = 0;
  DateTime? modifiedAt;
  String? localAbsolutePath;
  bool isBinary = false;
  String? loadError;
  bool loading = false;
  bool saving = false;
  bool externalChangeDetected = false;
  bool suppressDirtyNotify = false;
  final Map<int, List<({String kind, String text})>> highlightCache = {};

  bool get isDirty => controller.text != originalContent;
}

class StudioFileWorkspaceView extends StatefulWidget {
  const StudioFileWorkspaceView({
    super.key,
    required this.controller,
    required this.project,
    this.bridge,
    this.ideLauncher,
    this.gitChanges = const <AgentFileChange>[],
    this.onOpenFolder,
    this.onCreateStudioFile,
    this.onAskAiWithContext,
    this.onOpenChanges,
    this.onToggleWorkspaceLock,
  });

  final StudioController controller;
  final StudioProjectInfo project;
  final MeeraiRustBridge? bridge;
  final IdeLauncher? ideLauncher;
  final List<AgentFileChange> gitChanges;
  final ValueChanged<String>? onOpenFolder;
  final VoidCallback? onCreateStudioFile;
  final void Function(String contextLabel, {String? prompt, String? roleId})?
  onAskAiWithContext;
  final VoidCallback? onOpenChanges;
  final VoidCallback? onToggleWorkspaceLock;

  @override
  State<StudioFileWorkspaceView> createState() =>
      _StudioFileWorkspaceViewState();
}

class _StudioFileWorkspaceViewState extends State<StudioFileWorkspaceView> {
  final Map<String, _FileBuffer> _buffers = {};
  final Map<String, StudioFileViewMode> _modes = {};
  final Map<String, WorkspaceAssetBundle?> _bundleCache = {};
  final Set<String> _loadingPaths = {};
  String? _statusMessage;
  bool _statusIsError = false;
  String? _shaderResult;
  bool _wasLocked = true;

  @override
  void initState() {
    super.initState();
    _wasLocked = widget.controller.isWorkspaceLocked;
    _ensureActiveLoaded();
  }

  @override
  void didUpdateWidget(covariant StudioFileWorkspaceView oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.project.id != widget.project.id) {
      for (final b in _buffers.values) {
        b.controller.dispose();
      }
      _buffers.clear();
      _modes.clear();
      _bundleCache.clear();
      _loadingPaths.clear();
      _statusMessage = null;
      _shaderResult = null;
      _wasLocked = widget.controller.isWorkspaceLocked;
    } else {
      final isLocked = widget.controller.isWorkspaceLocked;
      if (!_wasLocked && isLocked) {
        for (final buf in _buffers.values) {
          if (buf.isDirty) {
            buf.suppressDirtyNotify = true;
            buf.controller.text = buf.originalContent;
            buf.suppressDirtyNotify = false;
            buf.highlightCache.clear();
            buf.externalChangeDetected = false;
          }
          widget.controller.setFileDirty(buf.relPath, false);
        }
        _modes.removeWhere(
          (_, m) =>
              m == StudioFileViewMode.edit || m == StudioFileViewMode.split,
        );
      }
      _wasLocked = isLocked;
    }
    _ensureActiveLoaded();
    _syncFallbackControllerFile();
  }

  @override
  void dispose() {
    for (final b in _buffers.values) {
      b.controller.dispose();
    }
    super.dispose();
  }

  String? get _activePath => widget.controller.activeFilePath;

  void _syncFallbackControllerFile() {
    final active = _activePath;
    final loaded = widget.controller.selectedFile;
    if (active == null || loaded == null) return;
    if (normalizeStudioRelPath(loaded.relPath) != active) return;
    final existing = _buffers[active];
    if (existing == null ||
        existing.isDirty ||
        existing.localAbsolutePath != null) {
      return;
    }
    if (existing.originalContent != loaded.content ||
        existing.loadError != null) {
      existing.suppressDirtyNotify = true;
      existing.controller.text = loaded.content;
      existing.originalContent = loaded.content;
      existing.baseSha256 = loaded.sha256;
      existing.truncated = loaded.truncated;
      existing.sizeBytes = loaded.sizeBytes;
      existing.loadError = null;
      existing.suppressDirtyNotify = false;
    }
  }

  _FileBuffer _ensureBuffer(String relPath) {
    return _buffers.putIfAbsent(relPath, () {
      final kind = classifyStudioFile(relPath);
      final ctrl = TextEditingController();
      final buf = _FileBuffer(
        relPath: relPath,
        kind: kind,
        controller: ctrl,
        originalContent: '',
      );
      ctrl.addListener(() {
        buf.highlightCache.clear();
        if (buf.suppressDirtyNotify || !mounted) return;
        final dirty = buf.isDirty;
        widget.controller.setFileDirty(relPath, dirty);
        if (dirty) {
          widget.controller.pinFileTab(relPath);
        }
        setState(() {});
      });
      return buf;
    });
  }

  void _ensureActiveLoaded() {
    final relPath = _activePath;
    if (relPath == null || relPath.isEmpty) return;
    final buf = _ensureBuffer(relPath);
    if (_loadingPaths.contains(relPath)) return;
    if (buf.localAbsolutePath != null ||
        buf.originalContent.isNotEmpty ||
        buf.isBinary ||
        buf.loadError != null) {
      return;
    }
    final localRootExists =
        widget.project.rootPath.trim().isNotEmpty &&
        Directory(widget.project.rootPath).existsSync();
    if (!localRootExists &&
        widget.controller.selectedFile != null &&
        normalizeStudioRelPath(widget.controller.selectedFile!.relPath) ==
            relPath) {
      final f = widget.controller.selectedFile!;
      buf.suppressDirtyNotify = true;
      buf.controller.text = f.content;
      buf.originalContent = f.content;
      buf.baseSha256 = f.sha256;
      buf.truncated = f.truncated;
      buf.sizeBytes = f.sizeBytes;
      buf.suppressDirtyNotify = false;
      return;
    }
    unawaited(_loadFile(relPath, notifyStart: false));
  }

  Future<void> _loadFile(
    String relPath, {
    bool force = false,
    bool notifyStart = true,
  }) async {
    if (_loadingPaths.contains(relPath)) return;
    final buf = _ensureBuffer(relPath);
    if (force) {
      buf.externalChangeDetected = false;
      buf.loadError = null;
      buf.isBinary = false;
      _bundleCache.clear();
    }
    _loadingPaths.add(relPath);
    buf.loading = true;
    if (notifyStart && mounted) setState(() {});

    try {
      final root = widget.project.rootPath.trim();
      final hasLocalDir = root.isNotEmpty && Directory(root).existsSync();

      if (hasLocalDir) {
        final canonicalRoot = await Directory(root).resolveSymbolicLinks();
        final resolved = await resolveSafeMutationPath(canonicalRoot, relPath);
        if (resolved == null) {
          throw StateError('Path is outside project root or blocked.');
        }
        final file = File(resolved);
        final stat = await file.stat();
        if (stat.type == FileSystemEntityType.notFound) {
          throw StateError('File not found: $relPath');
        }
        if (!mounted) return;
        buf.localAbsolutePath = resolved;
        buf.sizeBytes = stat.size;
        buf.modifiedAt = stat.modified;
        buf.kind = classifyStudioFile(relPath);

        if (!_isTextEditableKind(buf.kind)) {
          buf.originalContent = '';
          buf.suppressDirtyNotify = true;
          buf.controller.text = '';
          buf.suppressDirtyNotify = false;
          buf.loadError = null;
          return;
        }

        final raf = await file.open();
        final toRead = stat.size > _maxEditableBytes
            ? _maxEditableBytes
            : stat.size;
        final bytes = await raf.read(toRead);
        await raf.close();
        final truncated = stat.size > _maxEditableBytes;
        final probeLen = bytes.length < _binaryProbeBytes
            ? bytes.length
            : _binaryProbeBytes;
        var hasNull = false;
        for (var i = 0; i < probeLen; i++) {
          if (bytes[i] == 0) {
            hasNull = true;
            break;
          }
        }
        if (hasNull) {
          buf.isBinary = true;
          buf.kind = StudioFileKind.binary;
          buf.loadError = null;
          return;
        }
        final decoded = utf8.decode(bytes, allowMalformed: true);
        buf.suppressDirtyNotify = true;
        buf.controller.text = decoded;
        buf.originalContent = decoded;
        buf.truncated = truncated;
        buf.loadError = null;
        buf.suppressDirtyNotify = false;

        final client = widget.controller.client;
        if (client != null && !truncated) {
          try {
            final meta = await client.readProjectFile(
              widget.project.id,
              relPath,
            );
            if (mounted && meta.sha256 != null) {
              buf.baseSha256 = meta.sha256;
            }
          } catch (_) {}
        }
      } else {
        final client = widget.controller.client;
        if (client == null) {
          throw StateError('Daemon is not connected.');
        }
        if (!_isTextEditableKind(buf.kind)) {
          buf.loadError = null;
          return;
        }
        final remote = await client.readProjectFile(widget.project.id, relPath);
        if (!mounted) return;
        buf.suppressDirtyNotify = true;
        buf.controller.text = remote.content;
        buf.originalContent = remote.content;
        buf.baseSha256 = remote.sha256;
        buf.truncated = remote.truncated;
        buf.sizeBytes = remote.sizeBytes;
        buf.loadError = null;
        buf.suppressDirtyNotify = false;
      }
    } catch (err) {
      if (!mounted) return;
      buf.loadError = err.toString();
    } finally {
      _loadingPaths.remove(relPath);
      buf.loading = false;
      if (mounted) setState(() {});
    }
  }

  Future<void> _saveBuffer(_FileBuffer buf) async {
    if (buf.saving || buf.truncated || !_isTextEditableKind(buf.kind)) return;
    final nextContent = buf.controller.text;
    setState(() {
      buf.saving = true;
      _statusMessage = null;
      _statusIsError = false;
    });

    try {
      final client = widget.controller.client;
      StudioTextFile? saved;
      if (client != null) {
        try {
          saved = await client.writeProjectFile(
            widget.project.id,
            path: buf.relPath,
            content: nextContent,
            baseSha256: buf.baseSha256,
            createIfMissing: false,
          );
        } on HttpException catch (err) {
          if (err.message.contains('(409)')) {
            if (!mounted) return;
            setState(() {
              buf.externalChangeDetected = true;
              _statusMessage = 'File changed on disk. Reload before saving to avoid overwriting.';
              _statusIsError = true;
            });
            return;
          }
          if (buf.localAbsolutePath == null) rethrow;
        } catch (_) {
          if (buf.localAbsolutePath == null) rethrow;
        }
      }

      if (saved == null) {
        final localPath = buf.localAbsolutePath;
        if (localPath == null) {
          throw StateError('No writable path available.');
        }
        final file = File(localPath);
        await file.writeAsString(nextContent);
        final stat = await file.stat();
        buf.modifiedAt = stat.modified;
        buf.sizeBytes = stat.size;
      } else {
        buf.baseSha256 = saved.sha256;
        buf.sizeBytes = saved.sizeBytes;
      }

      buf.originalContent = nextContent;
      buf.highlightCache.clear();
      buf.externalChangeDetected = false;
      _bundleCache.clear();
      widget.controller.setFileDirty(buf.relPath, false);
      if (!mounted) return;
      setState(() {
        _statusMessage = 'Saved ${p.posix.basename(buf.relPath)}.';
        _statusIsError = false;
      });
    } catch (err) {
      if (!mounted) return;
      setState(() {
        _statusMessage = 'Save failed: $err';
        _statusIsError = true;
      });
    } finally {
      if (mounted) {
        setState(() => buf.saving = false);
      }
    }
  }

  void _revertBuffer(_FileBuffer buf) {
    buf.suppressDirtyNotify = true;
    buf.controller.text = buf.originalContent;
    buf.suppressDirtyNotify = false;
    buf.highlightCache.clear();
    widget.controller.setFileDirty(buf.relPath, false);
    setState(() {
      buf.externalChangeDetected = false;
      _statusMessage = 'Reverted unsaved changes.';
      _statusIsError = false;
    });
  }

  Future<void> _closeTab(String relPath) async {
    final buf = _buffers[relPath];
    if (buf != null && buf.isDirty) {
      final discard = await showConfirmDialog(
        context,
        title: 'Discard unsaved changes?',
        message: 'Discard unsaved edits to "${p.posix.basename(relPath)}"?',
        confirmLabel: 'Discard',
        destructive: true,
      );
      if (!discard || !mounted) return;
    }
    _buffers.remove(relPath)?.controller.dispose();
    _modes.remove(relPath);
    widget.controller.closeFileTab(relPath);
  }

  Future<void> _validateShader(_FileBuffer buf) async {
    final client = widget.controller.client;
    final asset = widget.controller.assetForPath(buf.relPath);
    if (client == null || asset == null) return;
    try {
      final res = await client.validateShader(widget.project.id, asset.id);
      if (!mounted) return;
      setState(() {
        _shaderResult = res.valid
            ? 'Shader valid (${res.language})'
            : 'Shader errors: ${res.errors.join('; ')}';
        _statusIsError = !res.valid;
      });
    } catch (err) {
      if (!mounted) return;
      setState(() {
        _shaderResult = 'Shader check failed: $err';
        _statusIsError = true;
      });
    }
  }

  bool _isCodeKind(StudioFileKind kind) =>
      kind == StudioFileKind.codeText || kind == StudioFileKind.shader;

  StudioFileViewMode _modeFor(_FileBuffer buf, {required bool locked}) {
    if (!_isTextEditableKind(buf.kind)) return StudioFileViewMode.preview;
    if (locked) {
      if (_isCodeKind(buf.kind)) return StudioFileViewMode.preview;
      final saved = _modes[buf.relPath];
      return saved == StudioFileViewMode.source
          ? StudioFileViewMode.source
          : StudioFileViewMode.preview;
    }
    final saved = _modes[buf.relPath];
    if (_isCodeKind(buf.kind)) {
      if (saved == StudioFileViewMode.preview) {
        return StudioFileViewMode.preview;
      }
      return StudioFileViewMode.edit;
    }
    if (saved == StudioFileViewMode.source || saved == null) {
      return StudioFileViewMode.preview;
    }
    return saved;
  }

  void _setMode(_FileBuffer buf, StudioFileViewMode mode) {
    setState(() {
      _modes[buf.relPath] = mode;
      if (mode == StudioFileViewMode.edit || mode == StudioFileViewMode.split) {
        widget.controller.pinFileTab(buf.relPath);
      }
    });
  }

  void _triggerUnlock() {
    if (widget.onToggleWorkspaceLock != null) {
      widget.onToggleWorkspaceLock!();
      return;
    }
    widget.controller.setWorkspaceEditMode(StudioWorkspaceEditMode.editing);
  }

  List<TextSpan> _highlightLine(
    _FileBuffer buf,
    int lineIndex,
    String line,
    String lang,
    Color baseColor,
    bool isDark,
  ) {
    final activeBridge = widget.bridge ?? MeeraiRustBridge.instance;
    if (!activeBridge.isNativeLoaded || line.isEmpty || lang.isEmpty) {
      return [
        TextSpan(
          text: line,
          style: TextStyle(color: baseColor),
        ),
      ];
    }
    var cached = buf.highlightCache[lineIndex];
    if (cached == null) {
      try {
        final raw = activeBridge.highlightCode(lang, line);
        final tokens = raw is List && raw.isNotEmpty
            ? (raw.first is List ? raw.first as List : raw)
            : const [];
        final parsed = <({String kind, String text})>[];
        for (final token in tokens) {
          if (token is! Map) continue;
          parsed.add((
            kind: token['kind']?.toString() ?? 'plain',
            text: token['text']?.toString() ?? '',
          ));
        }
        cached = parsed;
      } catch (_) {
        cached = const [];
      }
      buf.highlightCache[lineIndex] = cached;
    }
    if (cached.isEmpty) {
      return [
        TextSpan(
          text: line,
          style: TextStyle(color: baseColor),
        ),
      ];
    }
    return [
      for (final token in cached)
        TextSpan(
          text: token.text,
          style: TextStyle(
            color: token.kind == 'plain'
                ? baseColor
                : AppSyntaxColors.forKind(token.kind, dark: isDark),
          ),
        ),
    ];
  }

  Widget _buildEditor(_FileBuffer buf, AppColors colors) {
    if (buf.loading) {
      return const Center(
        child: SizedBox(
          width: 20,
          height: 20,
          child: CircularProgressIndicator(strokeWidth: 2),
        ),
      );
    }
    if (buf.loadError != null) {
      return SidebarEmptyState(
        icon: Icons.error_outline,
        title: 'Unable to open file',
        description: buf.loadError!,
      );
    }
    if (buf.truncated) {
      return SidebarEmptyState(
        icon: Icons.warning_amber_outlined,
        title: 'File too large to edit inline',
        description: 'Files over 512 KB open in read-only preview. Use Open in IDE to edit.',
      );
    }
    return Container(
      key: Key('studio-file-editor-${buf.relPath}'),
      color: colors.background,
      padding: const EdgeInsets.all(12),
      child: TextField(
        controller: buf.controller,
        maxLines: null,
        expands: true,
        textAlignVertical: TextAlignVertical.top,
        style: AppTypography.monoStyle(13.5, color: colors.foreground),
        decoration: const InputDecoration(
          border: InputBorder.none,
          enabledBorder: InputBorder.none,
          focusedBorder: InputBorder.none,
          filled: false,
          isCollapsed: true,
          contentPadding: EdgeInsets.zero,
        ),
      ),
    );
  }

  Widget _buildCodePreview(_FileBuffer buf, AppColors colors) {
    final content = buf.controller.text;
    final lines = content.split('\n');
    final lineNoWidth = '${lines.length}'.length * 8.5 + 16;
    final ext = p.posix.extension(buf.relPath).replaceFirst('.', '');
    final isDark = colors.brightness == Brightness.dark;
    return Container(
      key: Key('studio-file-code-preview-${buf.relPath}'),
      color: colors.background,
      child: SingleChildScrollView(
        scrollDirection: Axis.horizontal,
        child: SizedBox(
          width: 1100,
          child: ListView.builder(
            padding: const EdgeInsets.symmetric(vertical: 10),
            itemCount: lines.length,
            itemBuilder: (context, index) {
              return Padding(
                padding: const EdgeInsets.symmetric(
                  horizontal: 10,
                  vertical: 1,
                ),
                child: Row(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    SizedBox(
                      width: lineNoWidth,
                      child: Text(
                        '${index + 1}',
                        textAlign: TextAlign.right,
                        style: AppTypography.monoStyle(
                          12.5,
                          color: colors.mutedForeground.withValues(alpha: 0.6),
                        ),
                      ),
                    ),
                    const SizedBox(width: 12),
                    Expanded(
                      child: SelectableText.rich(
                        TextSpan(
                          style: AppTypography.monoStyle(
                            13.5,
                            color: colors.foreground,
                          ),
                          children: _highlightLine(
                            buf,
                            index,
                            lines[index],
                            ext,
                            colors.foreground,
                            isDark,
                          ),
                        ),
                      ),
                    ),
                  ],
                ),
              );
            },
          ),
        ),
      ),
    );
  }

  Widget _buildPreviewPane(
    _FileBuffer buf,
    AppColors colors, {
    required bool locked,
  }) {
    final client = widget.controller.client;
    final projectId = widget.project.id;
    final asset = widget.controller.assetForPath(buf.relPath);
    final liveText = buf.controller.text;
    void onChanged(String next) {
      if (locked || buf.controller.text == next) return;
      buf.suppressDirtyNotify = true;
      buf.controller.text = next;
      buf.suppressDirtyNotify = false;
      buf.highlightCache.clear();
      widget.controller.setFileDirty(buf.relPath, buf.isDirty);
      widget.controller.pinFileTab(buf.relPath);
      if (mounted) setState(() {});
    }

    if (buf.loading) {
      return const Center(
        child: SizedBox(
          width: 20,
          height: 20,
          child: CircularProgressIndicator(strokeWidth: 2),
        ),
      );
    }
    if (buf.loadError != null) {
      return SidebarEmptyState(
        icon: Icons.error_outline,
        title: 'Unable to open file',
        description: buf.loadError!,
      );
    }
    if (buf.isBinary || buf.kind == StudioFileKind.binary) {
      return SidebarEmptyState(
        icon: Icons.insert_drive_file_outlined,
        title: 'Binary file',
        description:
            '${formatWorkspaceFileSize(buf.sizeBytes)} · Preview is unavailable for this binary format.',
      );
    }

    return switch (buf.kind) {
      StudioFileKind.markdown => SingleChildScrollView(
        key: Key('studio-file-markdown-preview-${buf.relPath}'),
        padding: const EdgeInsets.fromLTRB(24, 18, 24, 28),
        child: MarkdownView(
          source: liveText,
          bridge: widget.bridge,
          textStyle: AppTypography.proseStyle(colors.foreground),
          onFileLinkTap: (linkPath, _) =>
              unawaited(widget.controller.openFilePreview(linkPath)),
        ),
      ),
      StudioFileKind.svg => InteractiveViewer(
        key: Key('studio-file-svg-preview-${buf.relPath}'),
        minScale: 0.25,
        maxScale: 4.0,
        child: Center(
          child: Padding(
            padding: const EdgeInsets.all(20),
            child: liveText.trim().isNotEmpty
                ? SvgPicture.string(liveText, fit: BoxFit.contain)
                : Text(
                    'Empty SVG file.',
                    style: TextStyle(
                      fontSize: 13.0,
                      color: colors.mutedForeground,
                    ),
                  ),
          ),
        ),
      ),
      StudioFileKind.rasterImage => () {
        final localPath = buf.localAbsolutePath;
        if (localPath == null) {
          return SidebarEmptyState(
            icon: Icons.image_outlined,
            title: p.posix.basename(buf.relPath),
            description: 'Local preview unavailable. Use Open Preview.',
          );
        }
        return InteractiveViewer(
          key: Key('studio-file-image-preview-${buf.relPath}'),
          minScale: 0.25,
          maxScale: 4.0,
          child: Center(
            child: Padding(
              padding: const EdgeInsets.all(20),
              child: Image.file(
                File(localPath),
                fit: BoxFit.contain,
                errorBuilder: (_, _, _) => SidebarEmptyState(
                  expand: false,
                  icon: Icons.broken_image_outlined,
                  title: 'Image preview unavailable',
                  description: 'The image could not be decoded.',
                ),
              ),
            ),
          ),
        );
      }(),
      StudioFileKind.model3d => Padding(
        padding: const EdgeInsets.all(16),
        child: Model3DViewport(
          client: client,
          projectId: projectId,
          assets: widget.controller.assets,
          projectRootPath: widget.project.rootPath,
          initialAssetId: asset?.id,
          onAskDirector: widget.onAskAiWithContext == null
              ? null
              : (target) => widget.onAskAiWithContext!('3D · $target'),
        ),
      ),
      StudioFileKind.audio => _buildMediaMetaView(
        buf,
        colors,
        Icons.audiotrack_outlined,
        'sound',
      ),
      StudioFileKind.video => _buildMediaMetaView(
        buf,
        colors,
        Icons.movie_outlined,
        null,
      ),
      StudioFileKind.designTokens => Padding(
        padding: const EdgeInsets.all(16),
        child: DesignTokensView(
          client: client,
          projectId: projectId,
          initialContent: liveText,
          filePath: buf.relPath,
          onContentChanged: locked ? null : onChanged,
          showRawEditor: false,
          onRequestAiEdit: widget.onAskAiWithContext == null
              ? null
              : (prompt, {roleId, contextLabel}) => widget.onAskAiWithContext!(
                  contextLabel ?? 'File · ${buf.relPath}',
                  prompt: prompt,
                  roleId: roleId,
                ),
        ),
      ),
      StudioFileKind.atlas => AtlasPreviewView(
        projectRootPath: widget.project.rootPath,
        filePath: buf.relPath,
        rawAtlas: liveText,
        onOpenMemberFile: (memberPath) => unawaited(
          widget.controller.openFilePreview(memberPath, pin: false),
        ),
      ),
      StudioFileKind.spriteSheet => SpriteSheetPreviewView(
        projectRootPath: widget.project.rootPath,
        filePath: buf.relPath,
        rawJson: liveText,
        onOpenMemberFile: (memberPath) => unawaited(
          widget.controller.openFilePreview(memberPath, pin: false),
        ),
      ),
      StudioFileKind.spine => Padding(
        padding: const EdgeInsets.all(16),
        child: SpineEditorView(
          client: client,
          projectId: projectId,
          initialContent: liveText,
          filePath: buf.relPath,
          onContentChanged: locked ? null : onChanged,
          showRawEditor: false,
        ),
      ),
      StudioFileKind.tilemap => _buildMediaMetaView(
        buf,
        colors,
        Icons.grid_view_outlined,
        'tilemap',
      ),
      StudioFileKind.designCanvas => Padding(
        padding: const EdgeInsets.all(16),
        child: DesignCanvasView(
          client: client,
          projectId: projectId,
          initialContent: liveText,
          filePath: buf.relPath,
          onContentChanged: locked ? null : onChanged,
          showRawEditor: false,
          onRequestAiEdit: widget.onAskAiWithContext == null
              ? null
              : (prompt, {roleId, contextLabel}) => widget.onAskAiWithContext!(
                  contextLabel ?? 'File · ${buf.relPath}',
                  prompt: prompt,
                  roleId: roleId,
                ),
        ),
      ),
      StudioFileKind.dawProject => Padding(
        padding: const EdgeInsets.all(16),
        child: AudioDawView(
          client: client,
          projectId: projectId,
          initialContent: liveText,
          filePath: buf.relPath,
          onContentChanged: locked ? null : onChanged,
          showRawEditor: false,
        ),
      ),
      StudioFileKind.timeline => Padding(
        padding: const EdgeInsets.all(16),
        child: VideoNleView(
          client: client,
          projectId: projectId,
          initialContent: liveText,
          filePath: buf.relPath,
          onContentChanged: locked ? null : onChanged,
          showRawEditor: false,
        ),
      ),
      StudioFileKind.promptSpec => Padding(
        padding: const EdgeInsets.all(16),
        child: PromptArenaView(
          client: client,
          projectId: projectId,
          initialContent: liveText,
          filePath: buf.relPath,
          onContentChanged: locked ? null : onChanged,
          showRawEditor: false,
        ),
      ),
      StudioFileKind.evalSuite => Padding(
        padding: const EdgeInsets.all(16),
        child: EvalMatrixView(
          client: client,
          projectId: projectId,
          initialContent: liveText,
          filePath: buf.relPath,
          onContentChanged: locked ? null : onChanged,
          showRawEditor: false,
        ),
      ),
      StudioFileKind.a2aCard => Padding(
        padding: const EdgeInsets.all(16),
        child: AgentFlowView(
          client: client,
          projectId: projectId,
          initialContent: liveText,
          filePath: buf.relPath,
          onContentChanged: locked ? null : onChanged,
          showRawEditor: false,
        ),
      ),
      StudioFileKind.otelTrace => Padding(
        padding: const EdgeInsets.all(16),
        child: AgentTraceView(
          client: client,
          projectId: projectId,
          assets: widget.controller.assets,
          initialAssetId: asset?.id,
        ),
      ),
      StudioFileKind.aecDomain => Padding(
        padding: const EdgeInsets.all(16),
        child: AecWorkbenchView(
          client: client,
          projectId: projectId,
          assets: widget.controller.assets,
          title: p.posix.basename(buf.relPath),
          initialRelPath: buf.relPath,
        ),
      ),
      StudioFileKind.edaDomain => Padding(
        padding: const EdgeInsets.all(16),
        child: DomainInspectWorkbenchView(
          client: client,
          projectId: projectId,
          assets: widget.controller.assets,
          title: p.posix.basename(buf.relPath),
          inspectEndpoint: 'eda/inspect',
          assetKinds: const {
            'schematic',
            'pcb_layout',
            'gerber',
            'spice_netlist',
            'bom_schedule',
          },
          initialRelPath: buf.relPath,
        ),
      ),
      StudioFileKind.hdlDomain => Padding(
        padding: const EdgeInsets.all(16),
        child: DomainInspectWorkbenchView(
          client: client,
          projectId: projectId,
          assets: widget.controller.assets,
          title: p.posix.basename(buf.relPath),
          inspectEndpoint: 'hdl/inspect',
          assetKinds: const {
            'rtl_source',
            'timing_constraint',
            'waveform_vcd',
            'ic_layout',
            'calc_sheet',
          },
          initialRelPath: buf.relPath,
        ),
      ),
      StudioFileKind.shader ||
      StudioFileKind.codeText => _buildCodePreview(buf, colors),
      StudioFileKind.binary => const SizedBox.shrink(),
    };
  }

  WorkspaceAssetBundle? _bundleFor(String relPath) {
    final norm = normalizeStudioRelPath(relPath);
    if (_bundleCache.containsKey(norm)) return _bundleCache[norm];
    final root = widget.project.rootPath.trim();
    if (root.isEmpty) {
      _bundleCache[norm] = null;
      return null;
    }
    final found = findBundleForFile(rootPath: root, relPath: norm);
    _bundleCache[norm] = found;
    return found;
  }

  Widget _buildBundleSwitcherStrip(
    WorkspaceAssetBundle bundle,
    String activeRelPath,
    AppColors colors,
  ) {
    return Container(
      key: const Key('studio-file-bundle-strip'),
      height: 32,
      padding: const EdgeInsets.symmetric(horizontal: 10),
      decoration: BoxDecoration(
        color: colors.sidebar,
        border: Border(bottom: BorderSide(color: colors.hairline)),
      ),
      child: Row(
        children: [
          Icon(Icons.inventory_2_outlined, size: 13, color: colors.primary),
          const SizedBox(width: 6),
          Text(
            '${workspaceBundleKindLabel(bundle.kind)} · ${bundle.fileCount}',
            style: AppTypography.monoStyle(
              11.5,
              color: colors.mutedForeground,
              fontWeight: FontWeight.w600,
            ),
          ),
          const SizedBox(width: 8),
          Expanded(
            child: ListView(
              scrollDirection: Axis.horizontal,
              children: [
                for (final member in bundle.memberRelPaths)
                  Padding(
                    padding: const EdgeInsets.only(right: 4, top: 4, bottom: 4),
                    child: TapSurface(
                      key: Key('studio-bundle-member-$member'),
                      borderRadius: BorderRadius.circular(4),
                      selected: member == activeRelPath,
                      selectedColor: colors.sidebarAccent,
                      onTap: () => unawaited(
                        widget.controller.openFilePreview(member, pin: false),
                      ),
                      child: Padding(
                        padding: const EdgeInsets.symmetric(horizontal: 7),
                        child: Row(
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            FileLanguageIcon(path: member, size: 11.5),
                            const SizedBox(width: 4),
                            Text(
                              p.posix.basename(member),
                              style: TextStyle(
                                fontSize: 12.0,
                                fontWeight: member == activeRelPath
                                    ? FontWeight.w600
                                    : FontWeight.w400,
                                color: member == activeRelPath
                                    ? colors.foregroundStrong
                                    : colors.foreground,
                              ),
                            ),
                          ],
                        ),
                      ),
                    ),
                  ),
              ],
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildMediaMetaView(
    _FileBuffer buf,
    AppColors colors,
    IconData icon,
    String? previewKind,
  ) {
    final client = widget.controller.client;
    final asset = widget.controller.assetForPath(buf.relPath);
    return Center(
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 420),
        child: Container(
          padding: const EdgeInsets.all(20),
          decoration: BoxDecoration(
            color: colors.card,
            borderRadius: BorderRadius.circular(10),
            border: Border.all(color: colors.hairline),
          ),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              Icon(icon, size: 36, color: colors.mutedForeground),
              const SizedBox(height: 10),
              Text(
                p.posix.basename(buf.relPath),
                textAlign: TextAlign.center,
                style: TextStyle(
                  fontSize: 13.5,
                  fontWeight: FontWeight.w600,
                  color: colors.foregroundStrong,
                ),
              ),
              const SizedBox(height: 4),
              Text(
                '${formatWorkspaceFileSize(buf.sizeBytes)} · ${buf.relPath}',
                textAlign: TextAlign.center,
                style: TextStyle(fontSize: 12.5, color: colors.mutedForeground),
              ),
              if (client != null && asset != null) ...[
                const SizedBox(height: 14),
                FilledButton.icon(
                  onPressed: () => unawaited(
                    launchStudioPreview(
                      client,
                      widget.project.id,
                      assetId: asset.id,
                      kind: previewKind,
                    ),
                  ),
                  icon: const Icon(Icons.open_in_new, size: 14),
                  label: const Text('Open Preview'),
                ),
              ],
            ],
          ),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final tabs = widget.controller.openFileTabs;
    final activePath = _activePath;

    if (tabs.isEmpty || activePath == null) {
      return Center(
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 420),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              const SidebarEmptyState(
                expand: false,
                icon: Icons.description_outlined,
                title: 'Preview or edit any file',
                description: 'Click a file or asset in the left sidebar to open it here. Create a new Studio file to start designing.',
              ),
              const SizedBox(height: 14),
              Wrap(
                spacing: 8,
                runSpacing: 8,
                alignment: WrapAlignment.center,
                children: [
                  if (widget.onCreateStudioFile != null)
                    FilledButton.icon(
                      key: const Key('studio-files-empty-new-btn'),
                      onPressed: widget.onCreateStudioFile,
                      icon: const Icon(Icons.add, size: 15),
                      label: const Text('New Studio File'),
                    ),
                  OutlinedButton.icon(
                    onPressed: () => widget.controller.selectTab('chat'),
                    icon: const Icon(Icons.chat_bubble_outline, size: 14),
                    label: const Text('Open Chat'),
                  ),
                  OutlinedButton.icon(
                    onPressed: () => widget.controller.selectTab('board'),
                    icon: const Icon(Icons.view_kanban_outlined, size: 14),
                    label: const Text('Open Board'),
                  ),
                ],
              ),
            ],
          ),
        ),
      );
    }

    final buf = _ensureBuffer(activePath);
    final locked = widget.controller.isWorkspaceLocked;
    final mode = _modeFor(buf, locked: locked);
    final isTextEditable =
        _isTextEditableKind(buf.kind) && !buf.truncated && !buf.isBinary;
    final editable = isTextEditable && !locked;
    final isCode = _isCodeKind(buf.kind);
    final supportsSplit = _supportsSplitMode(buf.kind);
    final gitMap = buildWorkspaceGitStatusMap(widget.gitChanges);
    final fileGit = gitMap.files[buf.relPath];
    final asset = widget.controller.assetForPath(buf.relPath);
    final activeBundle = _bundleFor(buf.relPath);
    final parentDir = p.posix.dirname(buf.relPath);
    final fileName = p.posix.basename(buf.relPath);
    final linesCount = buf.controller.text.isEmpty
        ? 0
        : buf.controller.text.split('\n').length;

    final body = CallbackShortcuts(
      bindings: {
        const SingleActivator(LogicalKeyboardKey.keyS, meta: true): () {
          if (editable && buf.isDirty) unawaited(_saveBuffer(buf));
        },
        const SingleActivator(LogicalKeyboardKey.keyS, control: true): () {
          if (editable && buf.isDirty) unawaited(_saveBuffer(buf));
        },
      },
      child: switch (mode) {
        StudioFileViewMode.preview => _buildPreviewPane(
          buf,
          colors,
          locked: locked,
        ),
        StudioFileViewMode.source => _buildCodePreview(buf, colors),
        StudioFileViewMode.edit => _buildEditor(buf, colors),
        StudioFileViewMode.split => LayoutBuilder(
          builder: (context, constraints) {
            final defaultWidth = constraints.maxWidth * 0.5;
            return Row(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                ResizablePane(
                  persistenceKey: 'studio.file_workspace.split',
                  handleKey: const Key('studio-file-split-resize-handle'),
                  minWidth: 200,
                  maxWidth: (constraints.maxWidth - 200).clamp(
                    200.0,
                    constraints.maxWidth,
                  ),
                  defaultWidth: defaultWidth,
                  edge: PaneEdge.left,
                  showDivider: true,
                  child: _buildEditor(buf, colors),
                ),
                Expanded(child: _buildPreviewPane(buf, colors, locked: locked)),
              ],
            );
          },
        ),
      },
    );

    return Column(
      key: const Key('studio-file-workspace-view'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Container(
          height: 36,
          padding: const EdgeInsets.symmetric(horizontal: 8),
          decoration: BoxDecoration(
            color: colors.sidebar,
            border: Border(bottom: BorderSide(color: colors.hairline)),
          ),
          child: ListView(
            scrollDirection: Axis.horizontal,
            children: [
              for (final tab in tabs)
                _StudioFileTabChip(
                  tab: tab,
                  selected: tab.relPath == activePath,
                  dirty: _buffers[tab.relPath]?.isDirty == true,
                  onTap: () => unawaited(
                    widget.controller.openFilePreview(tab.relPath, pin: false),
                  ),
                  onDoubleTap: () => widget.controller.pinFileTab(tab.relPath),
                  onClose: () => unawaited(_closeTab(tab.relPath)),
                ),
            ],
          ),
        ),
        Container(
          height: 40,
          padding: const EdgeInsets.symmetric(horizontal: 12),
          decoration: BoxDecoration(
            border: Border(bottom: BorderSide(color: colors.hairline)),
          ),
          child: Row(
            children: [
              FileLanguageIcon(path: buf.relPath, size: 14),
              const SizedBox(width: 6),
              Expanded(
                child: Row(
                  children: [
                    if (parentDir != '.' && parentDir.isNotEmpty)
                      Flexible(
                        child: Text(
                          '$parentDir/',
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: AppTypography.monoStyle(
                            12.5,
                            color: colors.mutedForeground,
                          ),
                        ),
                      ),
                    Flexible(
                      child: Text(
                        fileName,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: AppTypography.monoStyle(
                          13.0,
                          color: colors.foregroundStrong,
                          fontWeight: FontWeight.w600,
                        ),
                      ),
                    ),
                    const SizedBox(width: 8),
                    Flexible(
                      child: Text(
                        buf.sizeBytes > 0
                            ? '${formatWorkspaceFileSize(buf.sizeBytes)} · $linesCount lines'
                            : '$linesCount lines',
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: AppTypography.monoStyle(
                          12.0,
                          color: colors.mutedForeground,
                        ),
                      ),
                    ),
                    if (fileGit != null) ...[
                      const SizedBox(width: 8),
                      StatusBadge(label: fileGit.badge),
                    ],
                    if (asset != null && asset.parseState != 'ok') ...[
                      const SizedBox(width: 6),
                      StatusBadge(label: asset.parseState),
                    ],
                  ],
                ),
              ),
              const SizedBox(width: 8),
              if (isTextEditable && locked && !isCode) ...[
                SegmentedControl<StudioFileViewMode>(
                  key: const Key('studio-file-mode-toggle'),
                  value: mode,
                  onChanged: (next) => _setMode(buf, next),
                  options: [
                    SegmentOption(
                      value: StudioFileViewMode.preview,
                      label: _previewModeLabel(buf.kind),
                      optionKey: const Key('studio-file-mode-preview'),
                    ),
                    const SegmentOption(
                      value: StudioFileViewMode.source,
                      label: 'Source',
                      optionKey: Key('studio-file-mode-source'),
                    ),
                  ],
                ),
                const SizedBox(width: 8),
              ] else if (editable) ...[
                SegmentedControl<StudioFileViewMode>(
                  key: const Key('studio-file-mode-toggle'),
                  value: mode,
                  onChanged: (next) => _setMode(buf, next),
                  options: [
                    SegmentOption(
                      value: StudioFileViewMode.preview,
                      label: _previewModeLabel(buf.kind),
                      optionKey: const Key('studio-file-mode-preview'),
                    ),
                    const SegmentOption(
                      value: StudioFileViewMode.edit,
                      label: 'Edit',
                      optionKey: Key('studio-file-mode-edit'),
                    ),
                    if (supportsSplit)
                      const SegmentOption(
                        value: StudioFileViewMode.split,
                        label: 'Split',
                        optionKey: Key('studio-file-mode-split'),
                      ),
                  ],
                ),
                const SizedBox(width: 8),
              ],
              if (isTextEditable && locked) ...[
                OutlinedButton.icon(
                  key: const Key('studio-file-unlock-btn'),
                  style: AppButtonStyles.compactOutlined(context),
                  onPressed: _triggerUnlock,
                  icon: const Icon(Icons.lock_outline, size: 13),
                  label: const Text('Unlock to edit'),
                ),
                const SizedBox(width: 6),
              ],
              if (editable && buf.isDirty) ...[
                OutlinedButton(
                  key: const Key('studio-file-revert-btn'),
                  style: AppButtonStyles.compactOutlined(context),
                  onPressed: buf.saving ? null : () => _revertBuffer(buf),
                  child: const Text('Revert'),
                ),
                const SizedBox(width: 6),
              ],
              if (editable &&
                  (buf.isDirty ||
                      mode == StudioFileViewMode.edit ||
                      mode == StudioFileViewMode.split)) ...[
                FilledButton(
                  key: const Key('studio-file-save-btn'),
                  style: AppButtonStyles.compactFilled(context),
                  onPressed: !buf.isDirty || buf.saving
                      ? null
                      : () => unawaited(_saveBuffer(buf)),
                  child: Text(buf.saving ? 'Saving…' : 'Save'),
                ),
                const SizedBox(width: 6),
              ],
              if (buf.kind == StudioFileKind.shader &&
                  widget.controller.client != null &&
                  asset != null) ...[
                OutlinedButton(
                  key: const Key('studio-file-validate-shader-btn'),
                  style: AppButtonStyles.compactOutlined(context),
                  onPressed: () => unawaited(_validateShader(buf)),
                  child: const Text('Validate'),
                ),
                const SizedBox(width: 6),
              ],
              if (widget.onAskAiWithContext != null)
                OutlinedButton.icon(
                  key: const Key('studio-file-ask-ai-btn'),
                  style: AppButtonStyles.compactOutlined(context),
                  onPressed: () =>
                      widget.onAskAiWithContext!('File · ${buf.relPath}'),
                  icon: const Icon(Icons.auto_awesome_outlined, size: 13),
                  label: const Text('Ask AI'),
                ),
              if (fileGit != null && widget.onOpenChanges != null)
                IconButton(
                  key: const Key('studio-file-open-diff-btn'),
                  tooltip: 'View diff in Git Changes',
                  iconSize: 15,
                  visualDensity: VisualDensity.compact,
                  onPressed: widget.onOpenChanges,
                  icon: const Icon(Icons.difference_outlined),
                ),
              if (_hasWebPreview(buf.kind) &&
                  widget.controller.client != null &&
                  asset != null)
                IconButton(
                  key: const Key('studio-file-open-preview-btn'),
                  tooltip: 'Open Preview in browser',
                  iconSize: 15,
                  visualDensity: VisualDensity.compact,
                  onPressed: () => unawaited(
                    launchStudioPreview(
                      widget.controller.client!,
                      widget.project.id,
                      assetId: asset.id,
                    ),
                  ),
                  icon: const Icon(Icons.open_in_new),
                ),
              PopupMenu<String>(
                key: const Key('studio-file-more-menu'),
                tooltip: 'File actions',
                onSelected: (choice) {
                  switch (choice) {
                    case 'ide':
                      final target = buf.localAbsolutePath;
                      if (target != null && widget.ideLauncher != null) {
                        unawaited(widget.ideLauncher!.openPath(target));
                      }
                    case 'reveal':
                      final target = buf.localAbsolutePath;
                      if (target != null && widget.onOpenFolder != null) {
                        widget.onOpenFolder!(p.dirname(target));
                      }
                    case 'copy_path':
                      unawaited(
                        Clipboard.setData(ClipboardData(text: buf.relPath)),
                      );
                    case 'copy_content':
                      unawaited(
                        Clipboard.setData(
                          ClipboardData(text: buf.controller.text),
                        ),
                      );
                    case 'reload':
                      unawaited(_loadFile(buf.relPath, force: true));
                  }
                },
                items: [
                  if (buf.localAbsolutePath != null &&
                      widget.ideLauncher != null)
                    const MenuItem(
                      value: 'ide',
                      label: 'Open in IDE',
                      icon: Icons.code_outlined,
                    ),
                  if (buf.localAbsolutePath != null &&
                      widget.onOpenFolder != null)
                    const MenuItem(
                      value: 'reveal',
                      label: 'Reveal in folder',
                      icon: Icons.folder_open_outlined,
                    ),
                  const MenuItem(
                    value: 'copy_path',
                    label: 'Copy relative path',
                    icon: Icons.copy_outlined,
                  ),
                  if (editable)
                    const MenuItem(
                      value: 'copy_content',
                      label: 'Copy contents',
                      icon: Icons.content_copy_outlined,
                    ),
                  const MenuItem(
                    value: 'reload',
                    label: 'Reload from disk',
                    icon: Icons.refresh,
                    dividerBefore: true,
                  ),
                ],
                child: SizedBox(
                  width: 26,
                  height: 26,
                  child: Icon(
                    Icons.more_horiz,
                    size: 16,
                    color: colors.mutedForeground,
                  ),
                ),
              ),
            ],
          ),
        ),
        if (activeBundle != null && activeBundle.fileCount >= 2)
          _buildBundleSwitcherStrip(activeBundle, buf.relPath, colors),
        if (buf.externalChangeDetected ||
            _statusMessage != null ||
            _shaderResult != null)
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
            color: colors.tintFill(
              _statusIsError || buf.externalChangeDetected
                  ? colors.warning
                  : colors.info,
            ),
            child: Row(
              children: [
                Expanded(
                  child: Text(
                    _shaderResult ??
                        _statusMessage ??
                        'File changed on disk. Reload before saving.',
                    style: TextStyle(
                      fontSize: 12.5,
                      color: _statusIsError || buf.externalChangeDetected
                          ? colors.warningText
                          : colors.infoText,
                    ),
                  ),
                ),
                if (buf.externalChangeDetected)
                  TextButton(
                    onPressed: () =>
                        unawaited(_loadFile(buf.relPath, force: true)),
                    child: const Text('Reload'),
                  ),
                IconButton(
                  tooltip: 'Dismiss notice',
                  iconSize: 14,
                  visualDensity: VisualDensity.compact,
                  onPressed: () => setState(() {
                    _statusMessage = null;
                    _shaderResult = null;
                    buf.externalChangeDetected = false;
                  }),
                  icon: const Icon(Icons.close),
                ),
              ],
            ),
          ),
        Expanded(child: body),
      ],
    );
  }
}

class _StudioFileTabChip extends StatelessWidget {
  const _StudioFileTabChip({
    required this.tab,
    required this.selected,
    required this.dirty,
    required this.onTap,
    required this.onDoubleTap,
    required this.onClose,
  });

  final StudioOpenFileTab tab;
  final bool selected;
  final bool dirty;
  final VoidCallback onTap;
  final VoidCallback onDoubleTap;
  final VoidCallback onClose;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Padding(
      padding: const EdgeInsets.only(right: 4, top: 4, bottom: 4),
      child: TapSurface(
        key: Key('studio-file-tab-${tab.relPath}'),
        borderRadius: BorderRadius.circular(5),
        selected: selected,
        selectedColor: colors.sidebarAccent,
        onTap: onTap,
        onDoubleTap: onDoubleTap,
        child: Container(
          padding: const EdgeInsets.symmetric(horizontal: 8),
          decoration: BoxDecoration(
            borderRadius: BorderRadius.circular(5),
            border: Border.all(
              color: selected ? colors.border : colors.hairline,
            ),
          ),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              FileLanguageIcon(path: tab.relPath, size: 12.5),
              const SizedBox(width: 5),
              Text(
                tab.fileName,
                style: TextStyle(
                  fontSize: 12.5,
                  fontStyle: tab.pinned ? FontStyle.normal : FontStyle.italic,
                  fontWeight: selected ? FontWeight.w600 : FontWeight.w400,
                  color: selected ? colors.foregroundStrong : colors.foreground,
                ),
              ),
              if (dirty) ...[
                const SizedBox(width: 5),
                Container(
                  width: 6,
                  height: 6,
                  decoration: BoxDecoration(
                    color: colors.warning,
                    shape: BoxShape.circle,
                  ),
                ),
              ],
              const SizedBox(width: 4),
              TapSurface(
                key: Key('studio-file-tab-close-${tab.relPath}'),
                borderRadius: AppRadii.radiusXs,
                tooltip: 'Close ${tab.fileName}',
                onTap: onClose,
                child: Padding(
                  padding: const EdgeInsets.all(2),
                  child: Icon(
                    Icons.close,
                    size: 12,
                    color: colors.mutedForeground,
                  ),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
