import 'package:material_ui/material_ui.dart';

import '../../api/protocol_models.dart';
import '../../theme/app_theme.dart';
import '../widgets/app_banner.dart';
import '../widgets/confirm_dialog.dart';
import '../widgets/app_divider.dart';
import '../widgets/section_header.dart';
import '../widgets/status_badge.dart';
import '../widgets/tap_surface.dart';

class EnvVaultPanel extends StatefulWidget {
  const EnvVaultPanel({
    super.key,
    required this.entries,
    required this.onSet,
    required this.onDelete,
    this.title = 'Environment & secrets',
    this.description =
        'Encrypted secrets and plain variables injected into worker runs. Provider credentials live in Providers, not here.',
    this.secretDescription =
        'Stored encrypted in the Hub vault when marked secret.',
    this.showHeader = true,
  });

  final List<WorkspaceEnvEntry> entries;
  final Future<void> Function({
    required String key,
    required String value,
    String? description,
    required bool isSecret,
  })
  onSet;
  final Future<void> Function(String key) onDelete;
  final String title;
  final String description;
  final String secretDescription;
  final bool showHeader;

  @override
  State<EnvVaultPanel> createState() => _EnvVaultPanelState();
}

class _EnvVaultPanelState extends State<EnvVaultPanel> {
  final _keyCtrl = TextEditingController();
  final _valueCtrl = TextEditingController();
  final _descCtrl = TextEditingController();
  bool _isSecret = true;
  bool _revealValue = false;
  bool _busy = false;
  String? _error;

  @override
  void dispose() {
    _keyCtrl.dispose();
    _valueCtrl.dispose();
    _descCtrl.dispose();
    super.dispose();
  }

  Future<void> _confirmDelete(String key) async {
    if (_busy) return;
    final confirmed = await showConfirmDialog(
      context,
      title: 'Delete environment variable?',
      message: 'Delete "$key" from this workspace?',
      confirmLabel: 'Delete',
    );
    if (!confirmed || !mounted) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      await widget.onDelete(key);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _submit() async {
    final key = _keyCtrl.text.trim();
    final value = _valueCtrl.text;
    final desc = _descCtrl.text.trim();
    if (key.isEmpty || value.isEmpty || _busy) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      await widget.onSet(
        key: key,
        value: value,
        description: desc.isEmpty ? null : desc,
        isSecret: _isSecret,
      );
      if (!mounted) return;
      _keyCtrl.clear();
      _valueCtrl.clear();
      _descCtrl.clear();
      _revealValue = false;
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  void _prefillForUpdate(WorkspaceEnvEntry entry) {
    setState(() {
      _keyCtrl.text = entry.key;
      _descCtrl.text = entry.description;
      _isSecret = entry.isSecret;
      _valueCtrl.clear();
      _error = null;
    });
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (widget.showHeader) ...[
          SectionHeader(
            title: widget.title,
            description: widget.description,
          ),
          const SizedBox(height: AppSpacing.lg),
        ],
        LayoutBuilder(
          builder: (context, constraints) {
            final stacked = constraints.maxWidth < 560;
            final keyField = TextField(
              key: const Key('env-vault-key-input'),
              controller: _keyCtrl,
              style: AppTypography.monoStyle(12.5),
              decoration: const InputDecoration(hintText: 'KEY_NAME'),
            );
            final valueField = TextField(
              key: const Key('env-vault-value-input'),
              controller: _valueCtrl,
              obscureText: _isSecret && !_revealValue,
              decoration: InputDecoration(
                hintText: 'Value',
                suffixIcon: _isSecret
                    ? IconButton(
                        tooltip: _revealValue ? 'Hide value' : 'Reveal value',
                        onPressed: () =>
                            setState(() => _revealValue = !_revealValue),
                        icon: Icon(
                          _revealValue
                              ? Icons.visibility_off_outlined
                              : Icons.visibility_outlined,
                          size: 15,
                        ),
                      )
                    : null,
              ),
              onSubmitted: (_) => _submit(),
            );
            final secretToggle = Semantics(
              toggled: _isSecret,
              label: 'Secret',
              child: TapSurface(
                borderRadius: AppRadii.radiusSm,
                onTap: () => setState(() => _isSecret = !_isSecret),
                child: Padding(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 4,
                    vertical: 2,
                  ),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      SizedBox(
                        width: 24,
                        height: 24,
                        child: Checkbox(
                          value: _isSecret,
                          onChanged: (v) =>
                              setState(() => _isSecret = v == true),
                        ),
                      ),
                      const SizedBox(width: 6),
                      const Text('Secret', style: TextStyle(fontSize: 13.0)),
                    ],
                  ),
                ),
              ),
            );
            final submitButton = FilledButton(
              key: const Key('env-vault-set-button'),
              style: AppButtonStyles.fieldFilled(context),
              onPressed: _busy ? null : _submit,
              child: const Text('Set'),
            );

            if (stacked) {
              return Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  keyField,
                  const SizedBox(height: AppSpacing.sm),
                  valueField,
                  const SizedBox(height: AppSpacing.sm),
                  Row(
                    children: [
                      secretToggle,
                      const Spacer(),
                      submitButton,
                    ],
                  ),
                ],
              );
            }

            return Row(
              crossAxisAlignment: CrossAxisAlignment.center,
              children: [
                SizedBox(width: 170, child: keyField),
                const SizedBox(width: AppSpacing.sm),
                Expanded(child: valueField),
                const SizedBox(width: AppSpacing.md),
                secretToggle,
                const SizedBox(width: AppSpacing.sm),
                submitButton,
              ],
            );
          },
        ),
        const SizedBox(height: 6),
        TextField(
          key: const Key('env-vault-desc-input'),
          controller: _descCtrl,
          decoration: const InputDecoration(
            hintText: 'Optional description',
          ),
        ),
        if (_error != null) ...[
          const SizedBox(height: 8),
          AppBanner(
            tone: AppTone.destructive,
            message: _error!,
          ),
        ],
        const SizedBox(height: 6),
        Text(
          widget.secretDescription,
          style: Theme.of(context).textTheme.bodySmall,
        ),
        const SizedBox(height: 16),
        const AppDivider(),
        const SizedBox(height: 14),
        Text(
          'Stored Variables (${widget.entries.length})',
          style: AppTypography.settingsHeadingStyle(colors.foreground),
        ),
        const SizedBox(height: 8),
        if (widget.entries.isEmpty)
          Text(
            'No environment variables or secrets configured.',
            style: Theme.of(context).textTheme.bodySmall,
          )
        else
          for (var i = 0; i < widget.entries.length; i++) ...[
            if (i > 0) const AppDivider(),
            Padding(
              padding: const EdgeInsets.symmetric(vertical: 7),
              child: Row(
                crossAxisAlignment: CrossAxisAlignment.center,
                children: [
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        Text(
                          widget.entries[i].key,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: AppTypography.monoStyle(12.5),
                        ),
                        if (widget.entries[i].description.isNotEmpty) ...[
                          const SizedBox(height: 2),
                          Text(
                            widget.entries[i].description,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: Theme.of(context).textTheme.bodySmall,
                          ),
                        ],
                      ],
                    ),
                  ),
                  const SizedBox(width: AppSpacing.md),
                  SizedBox(
                    width: 68,
                    child: Align(
                      alignment: Alignment.centerLeft,
                      child: StatusBadge(
                        label: widget.entries[i].isSecret ? 'secret' : 'plain',
                        tone: widget.entries[i].isSecret
                            ? AppTone.warning
                            : AppTone.neutral,
                      ),
                    ),
                  ),
                  const SizedBox(width: 4),
                  IconButton(
                    tooltip: 'Update env variable',
                    onPressed: _busy
                        ? null
                        : () => _prefillForUpdate(widget.entries[i]),
                    constraints: const BoxConstraints.tightFor(
                      width: 28,
                      height: 28,
                    ),
                    padding: EdgeInsets.zero,
                    icon: Icon(
                      Icons.edit_outlined,
                      size: 14,
                      color: colors.mutedForeground,
                    ),
                  ),
                  IconButton(
                    tooltip: 'Delete env variable',
                    onPressed: _busy
                        ? null
                        : () => _confirmDelete(widget.entries[i].key),
                    constraints: const BoxConstraints.tightFor(
                      width: 28,
                      height: 28,
                    ),
                    padding: EdgeInsets.zero,
                    icon: Icon(
                      Icons.delete_outline,
                      size: 15,
                      color: colors.mutedForeground,
                    ),
                  ),
                ],
              ),
            ),
          ],
      ],
    );
  }
}
