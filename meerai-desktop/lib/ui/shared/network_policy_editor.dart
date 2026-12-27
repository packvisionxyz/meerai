import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';
import '../widgets/field.dart';
import '../widgets/form_dialog.dart';
import '../widgets/select.dart';
import '../widgets/tap_surface.dart';

class TrustedNetworkPreset {
  const TrustedNetworkPreset({
    required this.id,
    required this.label,
    required this.patterns,
    required this.description,
  });

  final String id;
  final String label;
  final List<String> patterns;
  final String description;
}

const List<TrustedNetworkPreset> trustedNetworkPresets = [
  TrustedNetworkPreset(
    id: 'npm',
    label: 'npm',
    patterns: [r'^registry\.npmjs\.org$'],
    description: 'npm package registry',
  ),
  TrustedNetworkPreset(
    id: 'pypi',
    label: 'PyPI',
    patterns: [r'^pypi\.org$', r'^files\.pythonhosted\.org$'],
    description: 'Python Package Index',
  ),
  TrustedNetworkPreset(
    id: 'github',
    label: 'GitHub',
    patterns: [
      r'^github\.com$',
      r'^api\.github\.com$',
      r'^raw\.githubusercontent\.com$',
      r'^objects\.githubusercontent\.com$',
      r'^codeload\.github\.com$',
    ],
    description: 'GitHub repos, API, and downloads',
  ),
  TrustedNetworkPreset(
    id: 'crates',
    label: 'crates.io',
    patterns: [
      r'^crates\.io$',
      r'^index\.crates\.io$',
      r'^static\.crates\.io$',
    ],
    description: 'Rust package registry',
  ),
  TrustedNetworkPreset(
    id: 'pub_dev',
    label: 'pub.dev',
    patterns: [r'^pub\.dev$', r'^storage\.googleapis\.com$'],
    description: 'Dart and Flutter packages',
  ),
  TrustedNetworkPreset(
    id: 'golang',
    label: 'Go Modules',
    patterns: [r'^proxy\.golang\.org$', r'^sum\.golang\.org$'],
    description: 'Go module proxy and checksum DB',
  ),
  TrustedNetworkPreset(
    id: 'js_cdns',
    label: 'JS CDNs',
    patterns: [
      r'^cdn\.jsdelivr\.net$',
      r'^unpkg\.com$',
      r'^esm\.sh$',
      r'^cdnjs\.cloudflare\.com$',
    ],
    description: 'Public JavaScript and asset CDNs',
  ),
  TrustedNetworkPreset(
    id: 'huggingface',
    label: 'Hugging Face',
    patterns: [
      r'^huggingface\.co$',
      r'^cdn-lfs\.huggingface\.co$',
      r'^cdn-lfs-us-1\.huggingface\.co$',
    ],
    description: 'Hugging Face models and datasets',
  ),
  TrustedNetworkPreset(
    id: 'docker',
    label: 'Docker Hub',
    patterns: [
      r'^registry-1\.docker\.io$',
      r'^auth\.docker\.io$',
      r'^production\.cloudflare\.docker\.com$',
    ],
    description: 'Docker Hub container registry',
  ),
  TrustedNetworkPreset(
    id: 'docs',
    label: 'Docs & MDN',
    patterns: [r'^developer\.mozilla\.org$', r'^docs\.rs$'],
    description: 'MDN and Rust API documentation',
  ),
  TrustedNetworkPreset(
    id: 'google_fonts',
    label: 'Google Fonts',
    patterns: [
      r'^fonts\.google\.com$',
      r'^fonts\.googleapis\.com$',
      r'^fonts\.gstatic\.com$',
    ],
    description: 'Google Fonts catalog, stylesheets, and files',
  ),
  TrustedNetworkPreset(
    id: 'gitlab',
    label: 'GitLab',
    patterns: [r'^gitlab\.com$'],
    description: 'GitLab repositories and releases',
  ),
  TrustedNetworkPreset(
    id: 'maven',
    label: 'Maven',
    patterns: [r'^repo1\.maven\.org$'],
    description: 'Maven Central repository',
  ),
  TrustedNetworkPreset(
    id: 'nuget',
    label: 'NuGet',
    patterns: [r'^api\.nuget\.org$'],
    description: '.NET NuGet package feed',
  ),
  TrustedNetworkPreset(
    id: 'rubygems',
    label: 'RubyGems',
    patterns: [r'^rubygems\.org$'],
    description: 'RubyGems package registry',
  ),
  TrustedNetworkPreset(
    id: 'cloudflare',
    label: 'Cloudflare',
    patterns: [r'^api\.cloudflare\.com$'],
    description: 'Cloudflare API',
  ),
  TrustedNetworkPreset(
    id: 'vercel',
    label: 'Vercel',
    patterns: [r'^api\.vercel\.com$'],
    description: 'Vercel API',
  ),
  TrustedNetworkPreset(
    id: 'wikimedia',
    label: 'Wikimedia',
    patterns: [r'^upload\.wikimedia\.org$', r'^en\.wikipedia\.org$'],
    description: 'Wikipedia and Wikimedia assets',
  ),
];

final List<String> defaultTrustedNetworkAllowlist = (() {
  final out = <String>[];
  for (final preset in trustedNetworkPresets) {
    for (final pattern in preset.patterns) {
      if (!out.contains(pattern)) {
        out.add(pattern);
      }
    }
  }
  return List<String>.unmodifiable(out);
})();

List<String> parseNetworkAllowlistText(String raw) {
  return raw
      .split(RegExp(r'[\r\n]+'))
      .map((line) => line.trim())
      .where((line) => line.isNotEmpty)
      .toList();
}

String formatNetworkAllowlistEntryForDisplay(String pattern) {
  final trimmed = pattern.trim();
  if (trimmed.isEmpty) return '';
  final wildcard = RegExp(
    r'^\^\(\?:\\?\[\^.\]\+\\\.\)\+([a-zA-Z0-9_\\.\-]+)(?::(\d+))?\$$',
  ).firstMatch(trimmed);
  if (wildcard != null) {
    final domain = wildcard.group(1)!.replaceAll(r'\.', '.');
    final port = wildcard.group(2);
    return port != null ? '*.$domain:$port' : '*.$domain';
  }
  final exact = RegExp(r'^\^([a-zA-Z0-9_\\.\-]+)(?::(\d+))?\$$')
      .firstMatch(trimmed);
  if (exact != null) {
    final candidate = exact.group(1)!;
    if (!RegExp(r'\\[^.]').hasMatch(candidate)) {
      final host = candidate.replaceAll(r'\.', '.');
      final port = exact.group(2);
      return port != null ? '$host:$port' : host;
    }
  }
  return trimmed;
}

const Set<String> _sharedPublicSuffixes = {
  'co.uk',
  'org.uk',
  'ac.uk',
  'gov.uk',
  'com.au',
  'net.au',
  'org.au',
  'co.jp',
  'ne.jp',
  'or.jp',
  'co.kr',
  'com.br',
  'com.cn',
  'com.sg',
  'com.tw',
  'com.hk',
  'co.nz',
  'co.in',
  'github.io',
  'githubusercontent.com',
  'googleapis.com',
  'appspot.com',
  'cloudfunctions.net',
  'cloudfront.net',
  'amazonaws.com',
  'azurewebsites.net',
  'vercel.app',
  'netlify.app',
  'pages.dev',
  'workers.dev',
  'herokuapp.com',
  'fly.dev',
  'onrender.com',
  'firebaseapp.com',
  'web.app',
  'r2.dev',
  's3.amazonaws.com',
};

String suggestNetworkUrlPattern(String raw) {
  var value = formatNetworkAllowlistEntryForDisplay(raw).trim();
  if (value.isEmpty) return '';
  final lower = value.toLowerCase();
  if (lower.startsWith('https://')) {
    value = value.substring('https://'.length);
  } else if (lower.startsWith('http://')) {
    value = value.substring('http://'.length);
  }
  value = value.split(RegExp(r'[/?#]')).first.trim().toLowerCase();
  if (value.contains('@')) {
    value = value.split('@').last;
  }
  String host = value;
  String portSuffix = '';
  final colon = value.lastIndexOf(':');
  if (colon > 0 && !value.substring(0, colon).contains(':')) {
    final maybePort = value.substring(colon + 1);
    if (RegExp(r'^\d+$').hasMatch(maybePort)) {
      host = value.substring(0, colon);
      portSuffix = ':$maybePort';
    }
  }
  while (host.endsWith('.')) {
    host = host.substring(0, host.length - 1);
  }
  if (host.isEmpty) return '';
  if (host.startsWith('*.')) return '$host$portSuffix';
  final labels = host.split('.');
  if (labels.length >= 3) {
    final parent = host.substring(labels.first.length + 1);
    if (!_sharedPublicSuffixes.contains(parent)) {
      return '*.$parent$portSuffix';
    }
  }
  return '$host$portSuffix';
}

bool _isLocalOrIpHost(String pattern) {
  var host = pattern.trim().toLowerCase();
  if (host.startsWith('*.')) host = host.substring(2);
  final colon = host.lastIndexOf(':');
  if (colon > 0 && !host.substring(0, colon).contains(':')) {
    host = host.substring(0, colon);
  }
  if (host.isEmpty ||
      host == 'localhost' ||
      host.endsWith('.localhost') ||
      host.endsWith('.local') ||
      !host.contains('.')) {
    return true;
  }
  return RegExp(r'^\d{1,3}(\.\d{1,3}){3}$').hasMatch(host);
}

List<String> extractSuggestedNetworkPatternsFromText(String text) {
  final out = <String>[];
  void addCandidate(String raw) {
    final suggested = suggestNetworkUrlPattern(raw);
    if (suggested.isEmpty || _isLocalOrIpHost(suggested)) return;
    if (!out.contains(suggested)) {
      out.add(suggested);
    }
  }

  for (final match in RegExp(r'''https?://[^\s"'<>)\]]+''').allMatches(text)) {
    final raw = match.group(0)!;
    addCandidate(raw.replaceAll(RegExp(r'[.,;:]+$'), ''));
  }
  for (final match in RegExp(
    r"(?:blocked network host|host)\s+'([^']+)'",
    caseSensitive: false,
  ).allMatches(text)) {
    addCandidate(match.group(1)!);
  }
  return out;
}

List<String> mergeNetworkAllowlistPatterns(
  List<String> existing,
  List<String> additions,
) {
  final out = List<String>.from(existing);
  for (final item in additions) {
    final trimmed = item.trim();
    if (trimmed.isNotEmpty && !out.contains(trimmed)) {
      out.add(trimmed);
    }
  }
  return out;
}

class AddNetworkUrlResult {
  const AddNetworkUrlResult({
    required this.patterns,
    required this.resumeAfterAdd,
  });

  final List<String> patterns;
  final bool resumeAfterAdd;
}

Future<AddNetworkUrlResult?> showAddNetworkUrlDialog(
  BuildContext context, {
  String initialPatterns = '',
  bool showResumeOption = false,
}) {
  return showDialog<AddNetworkUrlResult>(
    context: context,
    builder: (_) => _AddNetworkUrlDialog(
      initialPatterns: initialPatterns,
      showResumeOption: showResumeOption,
    ),
  );
}

class _AddNetworkUrlDialog extends StatefulWidget {
  const _AddNetworkUrlDialog({
    required this.initialPatterns,
    required this.showResumeOption,
  });

  final String initialPatterns;
  final bool showResumeOption;

  @override
  State<_AddNetworkUrlDialog> createState() => _AddNetworkUrlDialogState();
}

class _AddNetworkUrlDialogState extends State<_AddNetworkUrlDialog> {
  late final TextEditingController _ctrl = TextEditingController(
    text: widget.initialPatterns,
  );
  bool _resumeAfterAdd = true;

  @override
  void dispose() {
    _ctrl.dispose();
    super.dispose();
  }

  void _submit() {
    final patterns = parseNetworkAllowlistText(_ctrl.text);
    if (patterns.isEmpty) return;
    Navigator.of(context).pop(
      AddNetworkUrlResult(
        patterns: patterns,
        resumeAfterAdd: widget.showResumeOption && _resumeAfterAdd,
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final patterns = parseNetworkAllowlistText(_ctrl.text);
    final primaryLabel = widget.showResumeOption && _resumeAfterAdd
        ? 'Add & Resume'
        : 'Add URL pattern';

    return FormDialog(
      title: 'Add URL pattern to allowlist',
      icon: Icons.public_outlined,
      iconTone: AppTone.info,
      maxWidth: 460,
      body: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Field(
            label: 'URL pattern(s) (one per line)',
            child: TextField(
              key: const Key('add-network-url-pattern-input'),
              controller: _ctrl,
              autofocus: true,
              maxLines: 4,
              onChanged: (_) => setState(() {}),
              style: AppTypography.monoStyle(13.0),
              decoration: const InputDecoration(
                hintText: '*.example.com\nfonts.googleapis.com',
              ),
            ),
          ),
          const SizedBox(height: 6),
          Text(
            'Approve domain or wildcard patterns (e.g. *.example.com or api.example.com), not full URLs.',
            style: AppTypography.caption(colors.mutedForeground),
          ),
          if (widget.showResumeOption) ...[
            const SizedBox(height: AppSpacing.sm),
            Row(
              children: [
                Checkbox(
                  value: _resumeAfterAdd,
                  onChanged: (v) => setState(() => _resumeAfterAdd = v ?? true),
                ),
                Expanded(
                  child: GestureDetector(
                    onTap: () =>
                        setState(() => _resumeAfterAdd = !_resumeAfterAdd),
                    child: Text(
                      'Resume ticket after adding',
                      style: AppTypography.bodySecondary(colors.foreground),
                    ),
                  ),
                ),
              ],
            ),
          ],
        ],
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: const Text('Cancel'),
        ),
        FilledButton(
          key: const Key('add-network-url-pattern-submit'),
          onPressed: patterns.isEmpty ? null : _submit,
          child: Text(primaryLabel),
        ),
      ],
    );
  }
}

class NetworkPolicyEditor extends StatefulWidget {
  const NetworkPolicyEditor({
    super.key,
    required this.mode,
    required this.allowlistController,
    required this.onModeChanged,
    required this.onAllowlistChanged,
    required this.onSave,
    this.saving = false,
    this.saveLabel = 'Save network policy',
    this.modeFieldKey,
    this.allowlistFieldKey,
    this.saveButtonKey,
  });

  final String mode;
  final TextEditingController allowlistController;
  final ValueChanged<String> onModeChanged;
  final VoidCallback onAllowlistChanged;
  final VoidCallback? onSave;
  final bool saving;
  final String saveLabel;
  final Key? modeFieldKey;
  final Key? allowlistFieldKey;
  final Key? saveButtonKey;

  @override
  State<NetworkPolicyEditor> createState() => _NetworkPolicyEditorState();
}

class _NetworkPolicyEditorState extends State<NetworkPolicyEditor> {
  final TextEditingController _customUrlsCtrl = TextEditingController();
  Set<String> _selectedPresetIds = <String>{};
  bool _syncing = false;

  @override
  void initState() {
    super.initState();
    widget.allowlistController.addListener(_onParentChanged);
    _syncFromParent();
  }

  @override
  void didUpdateWidget(covariant NetworkPolicyEditor oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.allowlistController != widget.allowlistController) {
      oldWidget.allowlistController.removeListener(_onParentChanged);
      widget.allowlistController.addListener(_onParentChanged);
      _syncFromParent();
    }
  }

  @override
  void dispose() {
    widget.allowlistController.removeListener(_onParentChanged);
    _customUrlsCtrl.dispose();
    super.dispose();
  }

  void _onParentChanged() {
    if (_syncing) return;
    setState(_syncFromParent);
  }

  void _syncFromParent() {
    final entries = parseNetworkAllowlistText(widget.allowlistController.text);
    final entrySet = entries.toSet();
    final selected = <String>{};
    final covered = <String>{};
    for (final preset in trustedNetworkPresets) {
      if (preset.patterns.every(entrySet.contains)) {
        selected.add(preset.id);
        covered.addAll(preset.patterns);
      }
    }
    final customLines = <String>[];
    for (final entry in entries) {
      if (!covered.contains(entry)) {
        final display = formatNetworkAllowlistEntryForDisplay(entry);
        if (display.isNotEmpty && !customLines.contains(display)) {
          customLines.add(display);
        }
      }
    }
    _selectedPresetIds = selected;
    final nextText = customLines.join('\n');
    if (_customUrlsCtrl.text != nextText) {
      _syncing = true;
      try {
        _customUrlsCtrl.value = TextEditingValue(
          text: nextText,
          selection: TextSelection.collapsed(offset: nextText.length),
        );
      } finally {
        _syncing = false;
      }
    }
  }

  void _writeCombinedToParent({bool activateAllowlist = false}) {
    final combined = <String>[];
    final seen = <String>{};
    for (final preset in trustedNetworkPresets) {
      if (_selectedPresetIds.contains(preset.id)) {
        for (final pattern in preset.patterns) {
          if (seen.add(pattern)) {
            combined.add(pattern);
          }
        }
      }
    }
    for (final line in parseNetworkAllowlistText(_customUrlsCtrl.text)) {
      if (seen.add(line)) {
        combined.add(line);
      }
    }
    if (activateAllowlist && widget.mode == 'deny') {
      widget.onModeChanged('allowlist');
    }
    _syncing = true;
    try {
      widget.allowlistController.text = combined.join('\n');
    } finally {
      _syncing = false;
    }
    widget.onAllowlistChanged();
  }

  void _togglePreset(TrustedNetworkPreset preset) {
    final next = Set<String>.from(_selectedPresetIds);
    final enabling = !next.contains(preset.id);
    if (enabling) {
      next.add(preset.id);
    } else {
      next.remove(preset.id);
    }
    setState(() => _selectedPresetIds = next);
    _writeCombinedToParent(activateAllowlist: enabling);
  }

  void _selectAllPresets() {
    setState(() {
      _selectedPresetIds = {
        for (final preset in trustedNetworkPresets) preset.id,
      };
    });
    _writeCombinedToParent(activateAllowlist: true);
  }

  void _clearAll() {
    setState(() => _selectedPresetIds = <String>{});
    _syncing = true;
    try {
      _customUrlsCtrl.clear();
    } finally {
      _syncing = false;
    }
    _writeCombinedToParent();
  }

  void _onCustomUrlsChanged(String value) {
    if (_syncing) return;
    final hasCustom = parseNetworkAllowlistText(value).isNotEmpty;
    _writeCombinedToParent(activateAllowlist: hasCustom);
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final normalizedMode =
        const ['deny', 'allowlist', 'allow_all'].contains(widget.mode)
        ? widget.mode
        : 'allowlist';
    final hasSelection =
        _selectedPresetIds.isNotEmpty ||
        parseNetworkAllowlistText(_customUrlsCtrl.text).isNotEmpty;

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Field(
          label: 'Mode',
          child: Select<String>(
            dropdownKey: widget.modeFieldKey,
            value: normalizedMode,
            onChanged: (next) {
              if (next != null) widget.onModeChanged(next);
            },
            options: const [
              SelectOption(value: 'deny', label: 'Deny (offline)'),
              SelectOption(value: 'allowlist', label: 'Allowlist hosts'),
              SelectOption(value: 'allow_all', label: 'Allow all'),
            ],
          ),
        ),
        const SizedBox(height: AppSpacing.md),
        Row(
          children: [
            Text(
              'Trusted URLs',
              style: TextStyle(
                fontSize: 13.0,
                fontWeight: FontWeight.w600,
                color: colors.foregroundStrong,
              ),
            ),
            const Spacer(),
            TextButton(
              style: AppButtonStyles.compactText(context),
              onPressed:
                  _selectedPresetIds.length == trustedNetworkPresets.length
                  ? null
                  : _selectAllPresets,
              child: const Text('Select all'),
            ),
            const SizedBox(width: 4),
            TextButton(
              style: AppButtonStyles.compactText(context),
              onPressed: !hasSelection ? null : _clearAll,
              child: const Text('Clear'),
            ),
          ],
        ),
        const SizedBox(height: 6),
        Wrap(
          spacing: 6,
          runSpacing: 6,
          children: [
            for (final preset in trustedNetworkPresets)
              Builder(
                builder: (context) {
                  final isActive = _selectedPresetIds.contains(preset.id);
                  final tooltip = isActive
                      ? 'Uncheck to remove ${preset.label} (${preset.patterns.join(', ')})'
                      : '${preset.description}: ${preset.patterns.join(', ')}';
                  return TapSurface(
                    key: Key('network-preset-${preset.id}'),
                    tooltip: tooltip,
                    borderRadius: AppRadii.radiusSm,
                    selected: isActive,
                    selectedColor: colors.tintFill(colors.info),
                    semanticLabel: preset.label,
                    onTap: () => _togglePreset(preset),
                    child: DecoratedBox(
                      decoration: BoxDecoration(
                        borderRadius: AppRadii.radiusSm,
                        border: Border.all(
                          color: isActive
                              ? colors.tintBorder(colors.info)
                              : colors.border,
                        ),
                      ),
                      child: Padding(
                        padding: const EdgeInsets.symmetric(
                          horizontal: 8,
                          vertical: 5,
                        ),
                        child: Row(
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            Icon(
                              isActive
                                  ? Icons.check_box
                                  : Icons.check_box_outline_blank,
                              size: 15,
                              color: isActive
                                  ? colors.toneTextColor(AppTone.info)
                                  : colors.mutedForeground,
                            ),
                            const SizedBox(width: 5),
                            Text(
                              preset.label,
                              style: TextStyle(
                                fontSize: 12.5,
                                fontWeight: isActive
                                    ? FontWeight.w500
                                    : FontWeight.w400,
                                color: isActive
                                    ? colors.toneTextColor(AppTone.info)
                                    : colors.foreground,
                              ),
                            ),
                          ],
                        ),
                      ),
                    ),
                  );
                },
              ),
          ],
        ),
        const SizedBox(height: AppSpacing.md),
        Field(
          label: 'Custom URLs or hosts (one per line)',
          child: TextField(
            key: widget.allowlistFieldKey,
            controller: _customUrlsCtrl,
            onChanged: _onCustomUrlsChanged,
            maxLines: 5,
            style: AppTypography.monoStyle(13.0),
            decoration: const InputDecoration(
              hintText:
                  'https://api.example.com\ncdn.example.com\n*.example.org',
            ),
          ),
        ),
        const SizedBox(height: AppSpacing.md),
        Align(
          alignment: Alignment.centerRight,
          child: FilledButton(
            key: widget.saveButtonKey,
            style: AppButtonStyles.fieldFilled(context),
            onPressed: widget.saving ? null : widget.onSave,
            child: Text(widget.saving ? 'Saving…' : widget.saveLabel),
          ),
        ),
      ],
    );
  }
}
