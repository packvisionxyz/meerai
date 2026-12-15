import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../config/server_config.dart';
import '../daemon/daemon_client.dart';
import '../daemon/daemon_controller.dart';
import '../daemon/secret_store.dart';
import '../theme/meerai_theme.dart';
import 'widgets/meerai_banner.dart';
import 'widgets/meerai_card.dart';
import 'widgets/meerai_field.dart';
import 'widgets/meerai_page_body.dart';
import 'widgets/meerai_section_header.dart';
import 'widgets/meerai_segmented_control.dart';
import 'widgets/meerai_status_badge.dart';

class AccessSecurityTab extends StatefulWidget {
  const AccessSecurityTab({
    super.key,
    required this.config,
    required this.controller,
    required this.onChanged,
  });

  final ServerConfig config;
  final DaemonController controller;
  final ValueChanged<ServerConfig> onChanged;

  @override
  State<AccessSecurityTab> createState() => _AccessSecurityTabState();
}

class _AccessSecurityTabState extends State<AccessSecurityTab> {
  late final TextEditingController _bindAddrController;
  late final TextEditingController _newOriginController;
  late final TextEditingController _usernameController;
  late final TextEditingController _cfDomainController;
  late final TextEditingController _cfAudienceController;
  late final TextEditingController _cfEmailsController;

  bool _testingJwks = false;
  JwksTestResult? _jwksResult;
  String? _secretNotice;

  @override
  void initState() {
    super.initState();
    _bindAddrController =
        TextEditingController(text: widget.config.bindAddr ?? '');
    _newOriginController = TextEditingController();
    _usernameController =
        TextEditingController(text: widget.config.auth.username ?? '');
    final cf = widget.config.auth.cloudflareAccess;
    _cfDomainController = TextEditingController(text: cf?.teamDomain ?? '');
    _cfAudienceController = TextEditingController(text: cf?.audience ?? '');
    _cfEmailsController = TextEditingController(
      text: cf == null ? '' : cf.allowedEmails.join(', '),
    );
  }

  @override
  void didUpdateWidget(covariant AccessSecurityTab oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (_bindAddrController.text != (widget.config.bindAddr ?? '')) {
      _bindAddrController.text = widget.config.bindAddr ?? '';
    }
    if (_usernameController.text != (widget.config.auth.username ?? '')) {
      _usernameController.text = widget.config.auth.username ?? '';
    }
    final cf = widget.config.auth.cloudflareAccess;
    if (_cfDomainController.text != (cf?.teamDomain ?? '')) {
      _cfDomainController.text = cf?.teamDomain ?? '';
    }
    if (_cfAudienceController.text != (cf?.audience ?? '')) {
      _cfAudienceController.text = cf?.audience ?? '';
    }
    final emailStr = cf == null ? '' : cf.allowedEmails.join(', ');
    if (_cfEmailsController.text != emailStr) {
      _cfEmailsController.text = emailStr;
    }
  }

  @override
  void dispose() {
    _bindAddrController.dispose();
    _newOriginController.dispose();
    _usernameController.dispose();
    _cfDomainController.dispose();
    _cfAudienceController.dispose();
    _cfEmailsController.dispose();
    super.dispose();
  }

  void _updateExposure(ExposureMode mode) {
    var next = widget.config.copyWith(exposure: mode);
    if (mode == ExposureMode.localOnly) {
      next = next.copyWith(
        clearBindAddr: true,
        publicOrigins: const [],
      );
    }
    widget.onChanged(next);
  }

  void _addOrigin() {
    final normalized =
        ServerConfig.normalizePublicOrigin(_newOriginController.text);
    if (normalized == null) {
      setState(() {
        _secretNotice =
            'Public URL must be a valid https://origin without path or query.';
      });
      return;
    }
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
    await widget.controller.generateOperatorSecret();
    if (!mounted) return;
    setState(() {
      _secretNotice = widget.controller.secretStatus.keychainAvailable
          ? 'Generated new operator password and stored it in the OS keychain.'
          : 'Generated new operator password in memory for this session.';
    });
  }

  Future<void> _setCustomSecret() async {
    final textController = TextEditingController();
    String? errorText;
    final submitted = await showDialog<String>(
      context: context,
      builder: (ctx) {
        return StatefulBuilder(
          builder: (ctx, setDialogState) {
            return AlertDialog(
              title: const Text('Set Operator Password'),
              contentPadding: const EdgeInsets.fromLTRB(20, 12, 20, 16),
              actionsPadding: const EdgeInsets.fromLTRB(20, 0, 20, 16),
              content: SizedBox(
                width: 360,
                child: MeeraiField(
                  label: 'Password (min 8 chars)',
                  child: TextField(
                    controller: textController,
                    obscureText: true,
                    autofocus: true,
                    decoration: InputDecoration(
                      hintText: 'Enter password',
                      errorText: errorText,
                    ),
                  ),
                ),
              ),
              actions: [
                TextButton(
                  onPressed: () => Navigator.of(ctx).pop(),
                  child: const Text('Cancel'),
                ),
                FilledButton(
                  onPressed: () {
                    final err = validateOperatorSecret(textController.text);
                    if (err != null) {
                      setDialogState(() => errorText = err);
                      return;
                    }
                    Navigator.of(ctx).pop(textController.text);
                  },
                  child: const Text('Save'),
                ),
              ],
            );
          },
        );
      },
    );
    textController.dispose();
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
    final result =
        await widget.controller.testCloudflareJwks(_cfDomainController.text);
    if (!mounted) return;
    setState(() {
      _testingJwks = false;
      _jwksResult = result;
    });
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final colors = MeeraiColors.of(context);
    final config = widget.config;
    final secretStatus = widget.controller.secretStatus;

    return MeeraiPageBody(
      children: [
        const MeeraiSectionHeader(
          title: 'Access & Security',
          description:
              'Control network exposure, allowed HTTPS origins, operator credentials, and Cloudflare Access verification.',
          icon: Icons.shield_outlined,
          iconTone: MeeraiTone.info,
        ),
        const SizedBox(height: MeeraiSpacing.lg),
        const MeeraiBanner(
          tone: MeeraiTone.info,
          message:
              'LLM providers, models, workspaces, and Hub teams are managed inside the web UI to keep Agent and Hub profiles isolated.',
        ),
        const SizedBox(height: MeeraiSpacing.lg),
        MeeraiCard(
          title: 'Network Exposure',
          subtitle: 'Loopback vs tunnel or reverse proxy host validation.',
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              MeeraiSegmentedControl<ExposureMode>(
                value: config.exposure,
                onChanged: _updateExposure,
                options: ExposureMode.values
                    .map(
                      (m) => MeeraiSegmentOption<ExposureMode>(
                        value: m,
                        label: m.label,
                      ),
                    )
                    .toList(growable: false),
              ),
              if (config.exposure == ExposureMode.remoteServer) ...[
                const SizedBox(height: MeeraiSpacing.lg),
                MeeraiField(
                  label: 'Bind IP address',
                  helperText:
                      'Recommended: 127.0.0.1 behind a reverse proxy such as Caddy or Nginx.',
                  child: TextField(
                    controller: _bindAddrController,
                    style: MeeraiTypography.monoStyle(
                      12.5,
                      color: colors.foreground,
                    ),
                    decoration: const InputDecoration(hintText: '127.0.0.1'),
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
                const SizedBox(height: MeeraiSpacing.lg),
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
                  const SizedBox(height: MeeraiSpacing.md),
                ],
                MeeraiField(
                  label: 'Allowed public HTTPS origins',
                  trailing: OutlinedButton(
                    style: MeeraiButtonStyles.fieldOutlined(context),
                    onPressed: _addOrigin,
                    child: const Text('Add'),
                  ),
                  child: TextField(
                    controller: _newOriginController,
                    style: MeeraiTypography.monoStyle(
                      12.5,
                      color: colors.foreground,
                    ),
                    decoration: const InputDecoration(
                      hintText: 'https://hub.example.com',
                    ),
                    onSubmitted: (_) => _addOrigin(),
                  ),
                ),
              ],
            ],
          ),
        ),
        const SizedBox(height: MeeraiSpacing.lg),
        MeeraiCard(
          title: 'Authentication & Credentials',
          subtitle: 'Operator sign-in mode and OS keychain password storage.',
          trailing: MeeraiStatusBadge(
            label: secretStatus.configured
                ? (secretStatus.keychainAvailable
                    ? 'Keychain stored'
                    : 'Session memory')
                : 'No password',
            tone: secretStatus.configured
                ? MeeraiTone.success
                : MeeraiTone.warning,
          ),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              MeeraiField(
                label: 'Auth mode',
                child: DropdownButtonFormField<ServerAuthMode>(
                  key: ValueKey(config.auth.mode),
                  initialValue: config.auth.mode,
                  isDense: true,
                  iconSize: 16,
                  style: theme.textTheme.bodyMedium,
                  items: ServerAuthMode.values
                      .map(
                        (mode) => DropdownMenuItem<ServerAuthMode>(
                          value: mode,
                          child: Text(
                            mode.label,
                            style: theme.textTheme.bodyMedium,
                          ),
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
              const SizedBox(height: MeeraiSpacing.lg),
              MeeraiField(
                label: 'Operator username',
                child: TextField(
                  controller: _usernameController,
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
              const SizedBox(height: MeeraiSpacing.lg),
              Divider(color: colors.border),
              const SizedBox(height: MeeraiSpacing.md),
              Row(
                children: [
                  Text(
                    'Operator password',
                    style: TextStyle(
                      fontSize: 12,
                      fontWeight: FontWeight.w500,
                      color: colors.foreground,
                    ),
                  ),
                  const Spacer(),
                  Text(
                    secretStatus.configured
                        ? (secretStatus.keychainAvailable
                            ? 'Stored in OS keychain'
                            : 'Stored in session memory')
                        : 'Not configured',
                    style: TextStyle(
                      fontSize: 11.5,
                      color: colors.mutedForeground,
                    ),
                  ),
                ],
              ),
              const SizedBox(height: MeeraiSpacing.sm),
              Wrap(
                spacing: MeeraiSpacing.sm,
                runSpacing: MeeraiSpacing.sm,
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
                  TextButton(
                    onPressed: secretStatus.configured ? _clearSecret : null,
                    child: const Text('Clear'),
                  ),
                ],
              ),
              if (_secretNotice != null) ...[
                const SizedBox(height: MeeraiSpacing.md),
                MeeraiBanner(
                  tone: MeeraiTone.info,
                  message: _secretNotice!,
                ),
              ],
            ],
          ),
        ),
        const SizedBox(height: MeeraiSpacing.lg),
        MeeraiCard(
          title: 'Cloudflare Access (Zero Trust JWT)',
          subtitle: 'Verify edge assertions locally against Cloudflare JWKS.',
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              MeeraiField(
                label: 'Team domain',
                child: TextField(
                  controller: _cfDomainController,
                  style: MeeraiTypography.monoStyle(
                    12.5,
                    color: colors.foreground,
                  ),
                  decoration: const InputDecoration(
                    hintText: 'myteam.cloudflareaccess.com',
                  ),
                  onChanged: (_) => _updateCloudflareFromFields(),
                ),
              ),
              const SizedBox(height: MeeraiSpacing.md),
              MeeraiField(
                label: 'Application Audience (AUD) tag',
                child: TextField(
                  controller: _cfAudienceController,
                  style: MeeraiTypography.monoStyle(
                    12.5,
                    color: colors.foreground,
                  ),
                  decoration: const InputDecoration(hintText: 'Optional AUD tag'),
                  onChanged: (_) => _updateCloudflareFromFields(),
                ),
              ),
              const SizedBox(height: MeeraiSpacing.md),
              MeeraiField(
                label: 'Allowed emails (optional, comma separated)',
                child: TextField(
                  controller: _cfEmailsController,
                  decoration: const InputDecoration(
                    hintText: 'operator@example.com',
                  ),
                  onChanged: (_) => _updateCloudflareFromFields(),
                ),
              ),
              const SizedBox(height: MeeraiSpacing.lg),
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
                        : const Icon(Icons.verified_user_outlined, size: 15),
                    label: const Text('Test JWKS Fetch'),
                  ),
                  const SizedBox(width: MeeraiSpacing.md),
                  if (_jwksResult != null)
                    Expanded(
                      child: Text(
                        _jwksResult!.message,
                        style: TextStyle(
                          fontSize: 12,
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
    );
  }
}
