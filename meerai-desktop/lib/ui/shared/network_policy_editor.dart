import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';
import '../widgets/field.dart';
import '../widgets/select.dart';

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
    patterns: [r'^fonts\.googleapis\.com$', r'^fonts\.gstatic\.com$'],
    description: 'Google Fonts stylesheets and files',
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
      .split(RegExp(r'[\n,]+'))
      .map((line) => line.trim())
      .where((line) => line.isNotEmpty)
      .toList();
}

class NetworkPolicyEditor extends StatelessWidget {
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

  void _togglePreset(TrustedNetworkPreset preset, bool isActive) {
    final current = parseNetworkAllowlistText(allowlistController.text);
    if (isActive) {
      current.removeWhere(preset.patterns.contains);
    } else {
      for (final pattern in preset.patterns) {
        if (!current.contains(pattern)) {
          current.add(pattern);
        }
      }
      if (mode == 'deny') {
        onModeChanged('allowlist');
      }
    }
    allowlistController.text = current.join('\n');
    onAllowlistChanged();
  }

  void _enableAllPresets() {
    final current = parseNetworkAllowlistText(allowlistController.text);
    for (final pattern in defaultTrustedNetworkAllowlist) {
      if (!current.contains(pattern)) {
        current.add(pattern);
      }
    }
    if (mode == 'deny') {
      onModeChanged('allowlist');
    }
    allowlistController.text = current.join('\n');
    onAllowlistChanged();
  }

  void _clearAllowlist() {
    allowlistController.clear();
    onAllowlistChanged();
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final normalizedMode =
        const ['deny', 'allowlist', 'allow_all'].contains(mode)
        ? mode
        : 'allowlist';

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Field(
          label: 'Mode',
          child: Select<String>(
            dropdownKey: modeFieldKey,
            value: normalizedMode,
            onChanged: (next) {
              if (next != null) onModeChanged(next);
            },
            options: const [
              SelectOption(value: 'deny', label: 'Deny (offline)'),
              SelectOption(value: 'allowlist', label: 'Allowlist hosts'),
              SelectOption(value: 'allow_all', label: 'Allow all'),
            ],
          ),
        ),
        const SizedBox(height: AppSpacing.md),
        ValueListenableBuilder<TextEditingValue>(
          valueListenable: allowlistController,
          builder: (context, value, _) {
            final current = parseNetworkAllowlistText(value.text);
            final currentSet = current.toSet();
            return Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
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
                      onPressed: _enableAllPresets,
                      child: const Text('Enable all'),
                    ),
                    const SizedBox(width: 4),
                    TextButton(
                      style: AppButtonStyles.compactText(context),
                      onPressed: current.isEmpty ? null : _clearAllowlist,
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
                          final isActive = preset.patterns.every(
                            currentSet.contains,
                          );
                          final tooltip = isActive
                              ? 'Remove ${preset.label} (${preset.patterns.join(', ')})'
                              : '${preset.description}: ${preset.patterns.join(', ')}';
                          if (isActive) {
                            return Tooltip(
                              message: tooltip,
                              child: OutlinedButton.icon(
                                key: Key('network-preset-${preset.id}'),
                                style: AppButtonStyles.compactOutlined(context)
                                    .copyWith(
                                      backgroundColor:
                                          WidgetStatePropertyAll<Color>(
                                            colors.tintFill(colors.info),
                                          ),
                                      foregroundColor:
                                          WidgetStatePropertyAll<Color>(
                                            colors.toneTextColor(AppTone.info),
                                          ),
                                      side: WidgetStatePropertyAll<BorderSide>(
                                        BorderSide(
                                          color: colors.tintBorder(colors.info),
                                        ),
                                      ),
                                    ),
                                onPressed: () => _togglePreset(preset, true),
                                icon: const Icon(Icons.check, size: 13),
                                label: Text(preset.label),
                              ),
                            );
                          }
                          return Tooltip(
                            message: tooltip,
                            child: OutlinedButton(
                              key: Key('network-preset-${preset.id}'),
                              style: AppButtonStyles.compactOutlined(context),
                              onPressed: () => _togglePreset(preset, false),
                              child: Text('+ ${preset.label}'),
                            ),
                          );
                        },
                      ),
                  ],
                ),
              ],
            );
          },
        ),
        const SizedBox(height: AppSpacing.md),
        Field(
          label: 'Allowed host regexes (one per line)',
          child: TextField(
            key: allowlistFieldKey,
            controller: allowlistController,
            maxLines: 5,
            style: AppTypography.monoStyle(13.0),
            decoration: const InputDecoration(
              hintText: r'^registry\.npmjs\.org$',
            ),
          ),
        ),
        const SizedBox(height: AppSpacing.md),
        Align(
          alignment: Alignment.centerRight,
          child: FilledButton(
            key: saveButtonKey,
            style: AppButtonStyles.fieldFilled(context),
            onPressed: saving ? null : onSave,
            child: Text(saving ? 'Saving…' : saveLabel),
          ),
        ),
      ],
    );
  }
}
