import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../config/server_config.dart';
import '../daemon/daemon_client.dart';
import '../daemon/daemon_controller.dart';
import '../daemon/secret_store.dart';
import '../theme/app_theme.dart';
import 'widgets/app_banner.dart';
import 'widgets/confirm_dialog.dart';
import 'widgets/field.dart';
import 'widgets/form_dialog.dart';
import 'widgets/page_body.dart';
import 'widgets/segmented_control.dart';
import 'widgets/select.dart';
import 'widgets/settings_group.dart';
import 'widgets/status_badge.dart';

class AccessSecurityTab extends StatefulWidget {
  const AccessSecurityTab({
    super.key,
    required this.config,
    required this.controller,
    required this.onChanged,
    this.remoteServerUrl,
    this.remoteUrlDraft,
    this.remoteUrlError,
    this.onRemoteUrlDraftChanged,
    this.onRemoteServerUrlChanged,
  });

  final ServerConfig config;
  final DaemonController controller;
  final ValueChanged<ServerConfig> onChanged;
  final String? remoteServerUrl;
  final String? remoteUrlDraft;
  final String? remoteUrlError;
  final ValueChanged<String>? onRemoteUrlDraftChanged;
  final ValueChanged<String?>? onRemoteServerUrlChanged;

  @override
  State<AccessSecurityTab> createState() => _AccessSecurityTabState();
}

class _AccessSecurityTabState extends State<AccessSecurityTab> {
  late final TextEditingController _bindAddrController;
  late final TextEditingController _newOriginController;
  late final TextEditingController _newCorsOriginController;
  late final TextEditingController _remoteUrlController;
  late final TextEditingController _usernameController;
  late final TextEditingController _cfDomainController;
  late final TextEditingController _cfAudienceController;
  late final TextEditingController _cfEmailsController;

  final FocusNode _bindAddrFocus = FocusNode();
  final FocusNode _remoteUrlFocus = FocusNode();
  final FocusNode _usernameFocus = FocusNode();
  final FocusNode _cfDomainFocus = FocusNode();
  final FocusNode _cfAudienceFocus = FocusNode();
  final FocusNode _cfEmailsFocus = FocusNode();

  bool _testingJwks = false;
  bool _remoteUrlDirty = false;
  JwksTestResult? _jwksResult;
  String? _secretNotice;
  String? _originError;
  String? _corsError;
  String? _localRemoteUrlError;

  String? get _effectiveRemoteUrlError =>
      widget.remoteUrlError ?? _localRemoteUrlError;

  @override
  void initState() {
    super.initState();
    _bindAddrController = TextEditingController(
      text: widget.config.bindAddr ?? '',
    );
    _newOriginController = TextEditingController();
    _newCorsOriginController = TextEditingController();
    _remoteUrlController = TextEditingController(
      text: widget.remoteUrlDraft ?? widget.remoteServerUrl ?? '',
    );
    _usernameController = TextEditingController(
      text: widget.config.auth.username ?? '',
    );
    final cf = widget.config.auth.cloudflareAccess;
    _cfDomainController = TextEditingController(text: cf?.teamDomain ?? '');
    _cfAudienceController = TextEditingController(text: cf?.audience ?? '');
    _cfEmailsController = TextEditingController(
      text: cf == null ? '' : cf.allowedEmails.join(', '),
    );
    _bindAddrFocus.addListener(_onBindAddrBlur);
    _remoteUrlFocus.addListener(_onRemoteUrlBlur);
    _usernameFocus.addListener(_onUsernameBlur);
    _cfDomainFocus.addListener(_onCfDomainBlur);
    _cfAudienceFocus.addListener(_onCfAudienceBlur);
    _cfEmailsFocus.addListener(_onCfEmailsBlur);
  }

  void _onBindAddrBlur() {
    if (_bindAddrFocus.hasFocus) return;
    final expected = widget.config.bindAddr ?? '';
    if (_bindAddrController.text != expected) {
      _bindAddrController.text = expected;
    }
  }

  void _onRemoteUrlBlur() {
    if (_remoteUrlFocus.hasFocus) return;
    final trimmed = _remoteUrlController.text.trim();
    if (_remoteUrlController.text != trimmed) {
      _remoteUrlController.text = trimmed;
    }
  }

  void _onUsernameBlur() {
    if (_usernameFocus.hasFocus) return;
    final expected = widget.config.auth.username ?? '';
    if (_usernameController.text != expected) {
      _usernameController.text = expected;
    }
  }

  void _onCfDomainBlur() {
    if (_cfDomainFocus.hasFocus) return;
    final expected = widget.config.auth.cloudflareAccess?.teamDomain ?? '';
    if (_cfDomainController.text != expected) {
      _cfDomainController.text = expected;
    }
  }

  void _onCfAudienceBlur() {
    if (_cfAudienceFocus.hasFocus) return;
    final expected = widget.config.auth.cloudflareAccess?.audience ?? '';
    if (_cfAudienceController.text != expected) {
      _cfAudienceController.text = expected;
    }
  }

  void _onCfEmailsBlur() {
    if (_cfEmailsFocus.hasFocus) return;
    final cf = widget.config.auth.cloudflareAccess;
    final expected = cf == null ? '' : cf.allowedEmails.join(', ');
    if (_cfEmailsController.text != expected) {
      _cfEmailsController.text = expected;
    }
  }

  @override
  void didUpdateWidget(covariant AccessSecurityTab oldWidget) {
    super.didUpdateWidget(oldWidget);
    final bindStr = widget.config.bindAddr ?? '';
    if (!_bindAddrFocus.hasFocus && _bindAddrController.text != bindStr) {
      _bindAddrController.text = bindStr;
    }
    if (widget.remoteUrlDraft != null) {
      if (!_remoteUrlFocus.hasFocus &&
          _remoteUrlController.text != widget.remoteUrlDraft!) {
        _remoteUrlController.text = widget.remoteUrlDraft!;
      }
      _remoteUrlDirty =
          widget.remoteUrlDraft!.trim() !=
          (widget.remoteServerUrl ?? '').trim();
    } else if (!_remoteUrlFocus.hasFocus &&
        oldWidget.remoteServerUrl != widget.remoteServerUrl &&
        !_remoteUrlDirty) {
      final remoteStr = widget.remoteServerUrl ?? '';
      if (_remoteUrlController.text != remoteStr) {
        _remoteUrlController.text = remoteStr;
      }
    }
    final userStr = widget.config.auth.username ?? '';
    if (!_usernameFocus.hasFocus && _usernameController.text != userStr) {
      _usernameController.text = userStr;
    }
    final cf = widget.config.auth.cloudflareAccess;
    final domainStr = cf?.teamDomain ?? '';
    if (!_cfDomainFocus.hasFocus && _cfDomainController.text != domainStr) {
      _cfDomainController.text = domainStr;
    }
    final audStr = cf?.audience ?? '';
    if (!_cfAudienceFocus.hasFocus && _cfAudienceController.text != audStr) {
      _cfAudienceController.text = audStr;
    }
    final emailStr = cf == null ? '' : cf.allowedEmails.join(', ');
    if (!_cfEmailsFocus.hasFocus && _cfEmailsController.text != emailStr) {
      _cfEmailsController.text = emailStr;
    }
  }

  @override
  void dispose() {
    _bindAddrFocus.removeListener(_onBindAddrBlur);
    _remoteUrlFocus.removeListener(_onRemoteUrlBlur);
    _usernameFocus.removeListener(_onUsernameBlur);
    _cfDomainFocus.removeListener(_onCfDomainBlur);
    _cfAudienceFocus.removeListener(_onCfAudienceBlur);
    _cfEmailsFocus.removeListener(_onCfEmailsBlur);
    _bindAddrFocus.dispose();
    _remoteUrlFocus.dispose();
    _usernameFocus.dispose();
    _cfDomainFocus.dispose();
    _cfAudienceFocus.dispose();
    _cfEmailsFocus.dispose();
    _bindAddrController.dispose();
    _newOriginController.dispose();
    _newCorsOriginController.dispose();
    _remoteUrlController.dispose();
    _usernameController.dispose();
    _cfDomainController.dispose();
    _cfAudienceController.dispose();
    _cfEmailsController.dispose();
    super.dispose();
  }

  Future<void> _updateExposure(ExposureMode mode) async {
    if (mode == widget.config.exposure) return;
    if (mode == ExposureMode.localOnly) {
      final hasOrigins =
          widget.config.publicOrigins.isNotEmpty ||
          widget.config.corsAllowedOrigins.isNotEmpty;
      if (hasOrigins) {
        final parts = <String>[
          if (widget.config.publicOrigins.isNotEmpty)
            '${widget.config.publicOrigins.length} public origin(s)',
          if (widget.config.corsAllowedOrigins.isNotEmpty)
            '${widget.config.corsAllowedOrigins.length} CORS origin(s)',
        ];
        final confirmed = await showConfirmDialog(
          context,
          title: 'Switch to Local only?',
          message:
              'Switching to Local only will clear ${parts.join(' and ')} and reset the bind address.',
          confirmLabel: 'Switch & Clear',
        );
        if (!confirmed || !mounted) return;
      }
      setState(() {
        _originError = null;
        _corsError = null;
      });
      widget.onChanged(
        widget.config.copyWith(
          exposure: mode,
          clearBindAddr: true,
          publicOrigins: const [],
          corsAllowedOrigins: const [],
        ),
      );
      return;
    }
    widget.onChanged(widget.config.copyWith(exposure: mode));
  }

  void _addCorsOrigin() {
    final raw = _newCorsOriginController.text.trim();
    if (raw.contains('*')) {
      setState(() {
        _corsError = 'CORS origin must not contain a wildcard.';
      });
      return;
    }
    final normalized = ServerConfig.normalizePublicOrigin(raw);
    if (normalized == null || !normalized.startsWith('https://')) {
      setState(() {
        _corsError = 'CORS origin must be an exact https:// origin without path or query.';
      });
      return;
    }
    setState(() => _corsError = null);
    if (!widget.config.corsAllowedOrigins.contains(normalized)) {
      widget.onChanged(
        widget.config.copyWith(
          corsAllowedOrigins: [...widget.config.corsAllowedOrigins, normalized],
        ),
      );
    }
    _newCorsOriginController.clear();
  }

  void _removeCorsOrigin(String origin) {
    widget.onChanged(
      widget.config.copyWith(
        corsAllowedOrigins: widget.config.corsAllowedOrigins
            .where((item) => item != origin)
            .toList(growable: false),
      ),
    );
  }

  void _applyRemoteUrl(String raw) {
    final trimmed = raw.trim();
    if (trimmed.isEmpty) {
      setState(() {
        _localRemoteUrlError = null;
        _remoteUrlDirty = false;
      });
      widget.onRemoteUrlDraftChanged?.call('');
      widget.onRemoteServerUrlChanged?.call(null);
      return;
    }
    final uri = Uri.tryParse(trimmed);
    if (uri == null ||
        (uri.scheme != 'https' && uri.scheme != 'http') ||
        uri.host.isEmpty) {
      setState(() {
        _localRemoteUrlError =
            'Remote server URL must be a valid http:// or https:// URL.';
      });
      return;
    }
    setState(() {
      _localRemoteUrlError = null;
      _remoteUrlDirty = false;
    });
    widget.onRemoteUrlDraftChanged?.call(trimmed);
    widget.onRemoteServerUrlChanged?.call(trimmed);
  }

  void _addOrigin() {
    final normalized = ServerConfig.normalizePublicOrigin(
      _newOriginController.text,
    );
    if (normalized == null || !normalized.startsWith('https://')) {
      setState(() {
        _originError =
            'Public URL must be a valid https:// origin without path or query.';
      });
      return;
    }
    setState(() => _originError = null);
    if (!widget.config.publicOrigins.contains(normalized)) {
      widget.onChanged(
        widget.config.copyWith(
          publicOrigins: [...widget.config.publicOrigins, normalized],
        ),
      );
    }
    _newOriginController.clear();
  }

  void _removeOrigin(String origin) {
    widget.onChanged(
      widget.config.copyWith(
        publicOrigins: widget.config.publicOrigins
            .where((item) => item != origin)
            .toList(growable: false),
      ),
    );
  }

  void _updateCloudflareFromFields() {
    final domain = _cfDomainController.text.trim();
    final audience = _cfAudienceController.text.trim();
    final emails = _cfEmailsController.text
        .split(RegExp(r'[\s,]+'))
        .map((e) => e.trim().toLowerCase())
        .where((e) => e.isNotEmpty)
        .toList(growable: false);

    if (domain.isEmpty && audience.isEmpty && emails.isEmpty) {
      widget.onChanged(
        widget.config.copyWith(
          auth: widget.config.auth.copyWith(clearCloudflareAccess: true),
        ),
      );
      return;
    }

    widget.onChanged(
      widget.config.copyWith(
        auth: widget.config.auth.copyWith(
          cloudflareAccess: CloudflareAccessConfig(
            teamDomain: domain,
            audience: audience,
            allowedEmails: emails,
          ),
        ),
      ),
    );
  }

  Future<void> _generateSecret() async {
    if (widget.controller.secretStatus.configured) {
      final confirmed = await showConfirmDialog(
        context,
        title: 'Regenerate operator password?',
        message: 'The current operator password will be replaced. Existing sessions using the old password will need to sign in again.',
        confirmLabel: 'Regenerate',
      );
      if (!confirmed || !mounted) return;
    }
    await widget.controller.generateOperatorSecret();
    if (!mounted) return;
    setState(() {
      _secretNotice = widget.controller.secretStatus.keychainAvailable
          ? 'Generated new operator password and stored it in the OS keychain.'
          : 'Generated new operator password in memory for this session.';
    });
  }

  Future<void> _setCustomSecret() async {
    final submitted = await showDialog<String>(
      context: context,
      builder: (_) => const _SetOperatorPasswordDialog(),
    );
    if (submitted == null) return;
    await widget.controller.setOperatorSecret(submitted);
    if (!mounted) return;
    setState(() {
      _secretNotice = 'Updated operator password.';
    });
  }

  Future<void> _copySecret() async {
    final secret = await widget.controller.revealOperatorSecret();
    if (!mounted) return;
    if (secret == null || secret.isEmpty) {
      setState(() {
        _secretNotice = 'No operator password is stored yet.';
      });
      return;
    }
    await Clipboard.setData(ClipboardData(text: secret));
    if (!mounted) return;
    setState(() {
      _secretNotice = 'Operator password copied to clipboard.';
    });
  }

  Future<void> _clearSecret() async {
    final confirmed = await showConfirmDialog(
      context,
      title: 'Clear operator password?',
      message: 'The stored operator password will be removed from this device.',
      confirmLabel: 'Clear Password',
    );
    if (!confirmed || !mounted) return;
    await widget.controller.clearOperatorSecret();
    if (!mounted) return;
    setState(() {
      _secretNotice = 'Cleared stored operator password.';
    });
  }

  Future<void> _testJwks() async {
    setState(() {
      _testingJwks = true;
      _jwksResult = null;
    });
    final result = await widget.controller.testCloudflareJwks(
      _cfDomainController.text,
    );
    if (!mounted) return;
    setState(() {
      _testingJwks = false;
      _jwksResult = result;
    });
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final config = widget.config;
    final secretStatus = widget.controller.secretStatus;

    return PageBody(
      maxWidth: AppLayout.settingsContentMaxWidth,
      children: [
        const SettingsPageHeader(
          title: 'Access & Security',
          subtitle: 'Control network exposure, allowed HTTPS origins, operator credentials, and Cloudflare Access verification.',
        ),
        const SizedBox(height: AppSpacing.xl),
        const AppBanner(
          tone: AppTone.info,
          message: 'LLM providers, models, workspaces, Hub teams, and Studio projects are managed in their respective modes to keep profiles isolated.',
        ),
        const SizedBox(height: AppSpacing.xl),
        SettingsGroup(
          title: 'Network Exposure',
          subtitle: 'Loopback vs tunnel or reverse proxy host validation.',
          children: [
            Padding(
              padding: AppInsets.card,
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  SegmentedControl<ExposureMode>(
                    value: config.exposure,
                    onChanged: _updateExposure,
                    options: ExposureMode.values
                        .map(
                          (m) => SegmentOption<ExposureMode>(
                            value: m,
                            label: m.label,
                          ),
                        )
                        .toList(growable: false),
                  ),
                  if (config.exposure == ExposureMode.remoteServer) ...[
                    const SizedBox(height: AppSpacing.lg),
                    Field(
                      label: 'Bind IP address',
                      helperText: 'Recommended: 127.0.0.1 behind a reverse proxy such as Caddy or Nginx.',
                      child: TextField(
                        controller: _bindAddrController,
                        focusNode: _bindAddrFocus,
                        style: AppTypography.monoStyle(
                          13.5,
                          color: colors.foreground,
                        ),
                        decoration: const InputDecoration(
                          hintText: '127.0.0.1',
                        ),
                        onChanged: (raw) {
                          final trimmed = raw.trim();
                          widget.onChanged(
                            trimmed.isEmpty
                                ? config.copyWith(clearBindAddr: true)
                                : config.copyWith(bindAddr: trimmed),
                          );
                        },
                      ),
                    ),
                  ],
                  if (config.exposure != ExposureMode.localOnly) ...[
                    const SizedBox(height: AppSpacing.lg),
                    if (config.publicOrigins.isNotEmpty) ...[
                      Wrap(
                        spacing: 6,
                        runSpacing: 6,
                        children: config.publicOrigins
                            .map(
                              (origin) => InputChip(
                                label: Text(origin),
                                onDeleted: () => _removeOrigin(origin),
                              ),
                            )
                            .toList(growable: false),
                      ),
                      const SizedBox(height: AppSpacing.md),
                    ],
                    Field(
                      label: 'Allowed public HTTPS origins',
                      trailing: OutlinedButton(
                        style: AppButtonStyles.fieldOutlined(context),
                        onPressed: _addOrigin,
                        child: const Text('Add'),
                      ),
                      child: TextField(
                        controller: _newOriginController,
                        style: AppTypography.monoStyle(
                          13.5,
                          color: colors.foreground,
                        ),
                        decoration: InputDecoration(
                          hintText: 'https://hub.example.com',
                          errorText: _originError,
                        ),
                        onChanged: (_) {
                          if (_originError != null) {
                            setState(() => _originError = null);
                          }
                        },
                        onSubmitted: (_) => _addOrigin(),
                      ),
                    ),
                    const SizedBox(height: AppSpacing.lg),
                    if (config.corsAllowedOrigins.isNotEmpty) ...[
                      Wrap(
                        spacing: 6,
                        runSpacing: 6,
                        children: config.corsAllowedOrigins
                            .map(
                              (origin) => InputChip(
                                label: Text(origin),
                                onDeleted: () => _removeCorsOrigin(origin),
                              ),
                            )
                            .toList(growable: false),
                      ),
                      const SizedBox(height: AppSpacing.md),
                    ],
                    Field(
                      label: 'CORS allowed origins (optional)',
                      helperText: 'Exact https:// origins for cross-origin API clients. Empty sends no CORS headers.',
                      trailing: OutlinedButton(
                        style: AppButtonStyles.fieldOutlined(context),
                        onPressed: _addCorsOrigin,
                        child: const Text('Add'),
                      ),
                      child: TextField(
                        controller: _newCorsOriginController,
                        style: AppTypography.monoStyle(
                          13.5,
                          color: colors.foreground,
                        ),
                        decoration: InputDecoration(
                          hintText: 'https://app.example.com',
                          errorText: _corsError,
                        ),
                        onChanged: (_) {
                          if (_corsError != null) {
                            setState(() => _corsError = null);
                          }
                        },
                        onSubmitted: (_) => _addCorsOrigin(),
                      ),
                    ),
                  ],
                ],
              ),
            ),
          ],
        ),
        const SizedBox(height: AppSpacing.xl),
        SettingsGroup(
          title: 'Remote Server',
          subtitle: 'Point this desktop at a remote daemon instead of the local sidecar.',
          children: [
            Padding(
              padding: AppInsets.card,
              child: Field(
                label: 'Remote daemon URL',
                helperText: 'Leave empty to use the local daemon. Bearer tokens use the remote_api_token keychain slot.',
                trailing: FilledButton(
                  style: AppButtonStyles.fieldFilled(context),
                  onPressed: () => _applyRemoteUrl(_remoteUrlController.text),
                  child: const Text('Apply'),
                ),
                child: TextField(
                  controller: _remoteUrlController,
                  focusNode: _remoteUrlFocus,
                  style: AppTypography.monoStyle(
                    13.5,
                    color: colors.foreground,
                  ),
                  decoration: InputDecoration(
                    hintText: 'https://hub.example.com',
                    errorText: _effectiveRemoteUrlError,
                  ),
                  onChanged: (raw) {
                    if (_localRemoteUrlError != null) {
                      setState(() => _localRemoteUrlError = null);
                    }
                    _remoteUrlDirty =
                        raw.trim() != (widget.remoteServerUrl ?? '').trim();
                    widget.onRemoteUrlDraftChanged?.call(raw);
                  },
                  onSubmitted: (v) => _applyRemoteUrl(v),
                ),
              ),
            ),
          ],
        ),
        const SizedBox(height: AppSpacing.xl),
        SettingsGroup(
          title: 'Authentication & Credentials',
          subtitle: 'Operator sign-in mode and OS keychain password storage.',
          trailing: StatusBadge(
            label: secretStatus.configured
                ? (secretStatus.keychainAvailable
                      ? 'Keychain stored'
                      : 'Session memory')
                : 'No password',
            tone: secretStatus.configured ? AppTone.success : AppTone.warning,
          ),
          children: [
            Padding(
              padding: AppInsets.card,
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Field(
                    label: 'Auth mode',
                    child: Select<ServerAuthMode>(
                      key: ValueKey(config.auth.mode),
                      value: config.auth.mode,
                      options: ServerAuthMode.values
                          .map(
                            (mode) => SelectOption<ServerAuthMode>(
                              value: mode,
                              label: mode.label,
                            ),
                          )
                          .toList(growable: false),
                      onChanged: (mode) {
                        if (mode == null) return;
                        widget.onChanged(
                          config.copyWith(
                            auth: config.auth.copyWith(mode: mode),
                          ),
                        );
                      },
                    ),
                  ),
                  const SizedBox(height: AppSpacing.lg),
                  Field(
                    label: 'Operator username',
                    child: TextField(
                      controller: _usernameController,
                      focusNode: _usernameFocus,
                      decoration: const InputDecoration(
                        hintText: defaultBasicUsername,
                      ),
                      onChanged: (raw) {
                        final trimmed = raw.trim();
                        widget.onChanged(
                          config.copyWith(
                            auth: trimmed.isEmpty
                                ? config.auth.copyWith(clearUsername: true)
                                : config.auth.copyWith(username: trimmed),
                          ),
                        );
                      },
                    ),
                  ),
                ],
              ),
            ),
            Padding(
              padding: AppInsets.card,
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Row(
                    children: [
                      Text(
                        'Operator password',
                        style: AppTypography.rowTitle(colors.foreground),
                      ),
                      const Spacer(),
                      Text(
                        secretStatus.configured
                            ? (secretStatus.keychainAvailable
                                  ? 'Stored in OS keychain'
                                  : 'Stored in session memory')
                            : 'Not configured',
                        style: AppTypography.caption(colors.mutedForeground),
                      ),
                    ],
                  ),
                  const SizedBox(height: AppSpacing.sm),
                  Wrap(
                    spacing: AppSpacing.sm,
                    runSpacing: AppSpacing.sm,
                    children: [
                      OutlinedButton(
                        onPressed: _generateSecret,
                        child: const Text('Generate Strong Password'),
                      ),
                      OutlinedButton(
                        onPressed: _setCustomSecret,
                        child: const Text('Set Custom…'),
                      ),
                      OutlinedButton(
                        onPressed: secretStatus.configured ? _copySecret : null,
                        child: const Text('Copy Password'),
                      ),
                      OutlinedButton(
                        style: AppButtonStyles.toolbarDestructive(context),
                        onPressed: secretStatus.configured
                            ? _clearSecret
                            : null,
                        child: const Text('Clear'),
                      ),
                    ],
                  ),
                  if (_secretNotice != null) ...[
                    const SizedBox(height: AppSpacing.md),
                    AppBanner(tone: AppTone.info, message: _secretNotice!),
                  ],
                ],
              ),
            ),
          ],
        ),
        const SizedBox(height: AppSpacing.xl),
        SettingsGroup(
          title: 'Cloudflare Access (Zero Trust JWT)',
          subtitle: 'Verify edge assertions locally against Cloudflare JWKS.',
          children: [
            Padding(
              padding: AppInsets.card,
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Field(
                    label: 'Team domain',
                    child: TextField(
                      controller: _cfDomainController,
                      focusNode: _cfDomainFocus,
                      style: AppTypography.monoStyle(
                        13.5,
                        color: colors.foreground,
                      ),
                      decoration: const InputDecoration(
                        hintText: 'myteam.cloudflareaccess.com',
                      ),
                      onChanged: (_) => _updateCloudflareFromFields(),
                    ),
                  ),
                  const SizedBox(height: AppSpacing.md),
                  Field(
                    label: 'Application Audience (AUD) tag',
                    child: TextField(
                      controller: _cfAudienceController,
                      focusNode: _cfAudienceFocus,
                      style: AppTypography.monoStyle(
                        13.5,
                        color: colors.foreground,
                      ),
                      decoration: const InputDecoration(
                        hintText: 'Optional AUD tag',
                      ),
                      onChanged: (_) => _updateCloudflareFromFields(),
                    ),
                  ),
                  const SizedBox(height: AppSpacing.md),
                  Field(
                    label: 'Allowed emails (optional, comma separated)',
                    child: TextField(
                      controller: _cfEmailsController,
                      focusNode: _cfEmailsFocus,
                      decoration: const InputDecoration(
                        hintText: 'operator@example.com',
                      ),
                      onChanged: (_) => _updateCloudflareFromFields(),
                    ),
                  ),
                  const SizedBox(height: AppSpacing.lg),
                  Row(
                    children: [
                      OutlinedButton.icon(
                        onPressed: _testingJwks ? null : _testJwks,
                        icon: _testingJwks
                            ? SizedBox(
                                width: 13,
                                height: 13,
                                child: CircularProgressIndicator(
                                  strokeWidth: 2,
                                  color: colors.primary,
                                ),
                              )
                            : const Icon(
                                Icons.verified_user_outlined,
                                size: 15,
                              ),
                        label: const Text('Test JWKS Fetch'),
                      ),
                      const SizedBox(width: AppSpacing.md),
                      if (_jwksResult != null)
                        Expanded(
                          child: Text(
                            _jwksResult!.message,
                            style: TextStyle(
                              fontSize: 13.5,
                              fontWeight: FontWeight.w500,
                              color: _jwksResult!.ok
                                  ? colors.success
                                  : colors.destructive,
                            ),
                          ),
                        ),
                    ],
                  ),
                ],
              ),
            ),
          ],
        ),
      ],
    );
  }
}

class _SetOperatorPasswordDialog extends StatefulWidget {
  const _SetOperatorPasswordDialog();

  @override
  State<_SetOperatorPasswordDialog> createState() =>
      _SetOperatorPasswordDialogState();
}

class _SetOperatorPasswordDialogState
    extends State<_SetOperatorPasswordDialog> {
  final TextEditingController _controller = TextEditingController();
  String? _errorText;

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  void _submit() {
    final err = validateOperatorSecret(_controller.text);
    if (err != null) {
      setState(() => _errorText = err);
      return;
    }
    Navigator.of(context).pop(_controller.text);
  }

  @override
  Widget build(BuildContext context) {
    return FormDialog(
      title: 'Set Operator Password',
      icon: Icons.lock_outline,
      maxWidth: 400,
      body: Field(
        label: 'Password (min 8 chars)',
        child: TextField(
          controller: _controller,
          obscureText: true,
          autofocus: true,
          decoration: InputDecoration(
            hintText: 'Enter password',
            errorText: _errorText,
          ),
          onChanged: (_) {
            if (_errorText != null) {
              setState(() => _errorText = null);
            }
          },
          onSubmitted: (_) => _submit(),
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: const Text('Cancel'),
        ),
        FilledButton(onPressed: _submit, child: const Text('Save')),
      ],
    );
  }
}
