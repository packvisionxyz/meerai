import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';

import '../config/server_config.dart';
import '../daemon/daemon_client.dart';
import '../daemon/daemon_controller.dart';
import '../daemon/secret_store.dart';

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
              content: TextField(
                controller: textController,
                obscureText: true,
                autofocus: true,
                decoration: InputDecoration(
                  labelText: 'Password (min 8 chars)',
                  errorText: errorText,
                  border: const OutlineInputBorder(),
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
    final config = widget.config;
    final secretStatus = widget.controller.secretStatus;

    return ListView(
      padding: const EdgeInsets.all(24),
      children: [
        Text('Access & Security', style: theme.textTheme.titleLarge),
        const SizedBox(height: 4),
        Text(
          'Control network exposure, allowed HTTPS origins, operator credentials, and Cloudflare Access verification.',
          style: theme.textTheme.bodyMedium?.copyWith(
            color: theme.colorScheme.onSurfaceVariant,
          ),
        ),
        const SizedBox(height: 16),
        Card.outlined(
          child: Padding(
            padding: const EdgeInsets.all(14),
            child: Row(
              children: [
                Icon(
                  Icons.info_outline,
                  color: theme.colorScheme.primary,
                  size: 20,
                ),
                const SizedBox(width: 12),
                Expanded(
                  child: Text(
                    'LLM providers, models, workspaces, and Hub teams are managed inside the web UI to keep Agent and Hub profiles isolated.',
                    style: theme.textTheme.bodySmall,
                  ),
                ),
              ],
            ),
          ),
        ),
        const SizedBox(height: 20),
        Text('Exposure mode', style: theme.textTheme.titleSmall),
        const SizedBox(height: 8),
        SegmentedButton<ExposureMode>(
          segments: ExposureMode.values
              .map(
                (m) => ButtonSegment<ExposureMode>(
                  value: m,
                  label: Text(m.label),
                ),
              )
              .toList(growable: false),
          selected: {config.exposure},
          onSelectionChanged: (selection) => _updateExposure(selection.first),
        ),
        if (config.exposure == ExposureMode.remoteServer) ...[
          const SizedBox(height: 16),
          TextField(
            controller: _bindAddrController,
            decoration: const InputDecoration(
              labelText: 'Bind IP address',
              helperText:
                  'Recommended: 127.0.0.1 behind a reverse proxy such as Caddy or Nginx.',
              border: OutlineInputBorder(),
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
        ],
        if (config.exposure != ExposureMode.localOnly) ...[
          const SizedBox(height: 20),
          Text('Allowed public HTTPS origins', style: theme.textTheme.titleSmall),
          const SizedBox(height: 8),
          if (config.publicOrigins.isNotEmpty)
            Wrap(
              spacing: 8,
              runSpacing: 8,
              children: config.publicOrigins
                  .map(
                    (origin) => InputChip(
                      label: Text(origin),
                      onDeleted: () => _removeOrigin(origin),
                    ),
                  )
                  .toList(growable: false),
            ),
          const SizedBox(height: 8),
          Row(
            children: [
              Expanded(
                child: TextField(
                  controller: _newOriginController,
                  decoration: const InputDecoration(
                    labelText: 'Add HTTPS origin',
                    hintText: 'https://hub.example.com',
                    border: OutlineInputBorder(),
                  ),
                  onSubmitted: (_) => _addOrigin(),
                ),
              ),
              const SizedBox(width: 8),
              OutlinedButton(
                onPressed: _addOrigin,
                child: const Text('Add'),
              ),
            ],
          ),
        ],
        const SizedBox(height: 24),
        const Divider(),
        const SizedBox(height: 16),
        Text('Authentication', style: theme.textTheme.titleSmall),
        const SizedBox(height: 12),
        DropdownButtonFormField<ServerAuthMode>(
          key: ValueKey(config.auth.mode),
          initialValue: config.auth.mode,
          decoration: const InputDecoration(
            labelText: 'Auth mode',
            border: OutlineInputBorder(),
          ),
          items: ServerAuthMode.values
              .map(
                (mode) => DropdownMenuItem<ServerAuthMode>(
                  value: mode,
                  child: Text(mode.label),
                ),
              )
              .toList(growable: false),
          onChanged: (mode) {
            if (mode == null) return;
            widget.onChanged(
              config.copyWith(auth: config.auth.copyWith(mode: mode)),
            );
          },
        ),
        const SizedBox(height: 16),
        TextField(
          controller: _usernameController,
          decoration: const InputDecoration(
            labelText: 'Operator username',
            hintText: defaultBasicUsername,
            border: OutlineInputBorder(),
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
        const SizedBox(height: 16),
        Card.outlined(
          child: Padding(
            padding: const EdgeInsets.all(16),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Row(
                  children: [
                    Text('Operator password', style: theme.textTheme.titleSmall),
                    const Spacer(),
                    Text(
                      secretStatus.configured
                          ? (secretStatus.keychainAvailable
                              ? 'Stored in OS keychain'
                              : 'Stored in session memory')
                          : 'Not configured',
                      style: theme.textTheme.labelMedium?.copyWith(
                        color: theme.colorScheme.onSurfaceVariant,
                      ),
                    ),
                  ],
                ),
                const SizedBox(height: 12),
                Wrap(
                  spacing: 8,
                  runSpacing: 8,
                  children: [
                    FilledButton.tonal(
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
                  const SizedBox(height: 10),
                  Text(
                    _secretNotice!,
                    style: theme.textTheme.bodySmall?.copyWith(
                      color: theme.colorScheme.primary,
                    ),
                  ),
                ],
              ],
            ),
          ),
        ),
        const SizedBox(height: 24),
        const Divider(),
        const SizedBox(height: 16),
        Text('Cloudflare Access (Zero Trust JWT)',
            style: theme.textTheme.titleSmall),
        const SizedBox(height: 12),
        TextField(
          controller: _cfDomainController,
          decoration: const InputDecoration(
            labelText: 'Team domain',
            hintText: 'myteam.cloudflareaccess.com',
            border: OutlineInputBorder(),
          ),
          onChanged: (_) => _updateCloudflareFromFields(),
        ),
        const SizedBox(height: 12),
        TextField(
          controller: _cfAudienceController,
          decoration: const InputDecoration(
            labelText: 'Application Audience (AUD) tag',
            border: OutlineInputBorder(),
          ),
          onChanged: (_) => _updateCloudflareFromFields(),
        ),
        const SizedBox(height: 12),
        TextField(
          controller: _cfEmailsController,
          decoration: const InputDecoration(
            labelText: 'Allowed emails (optional, comma separated)',
            hintText: 'operator@example.com',
            border: OutlineInputBorder(),
          ),
          onChanged: (_) => _updateCloudflareFromFields(),
        ),
        const SizedBox(height: 12),
        Row(
          children: [
            OutlinedButton.icon(
              onPressed: _testingJwks ? null : _testJwks,
              icon: _testingJwks
                  ? const SizedBox(
                      width: 14,
                      height: 14,
                      child: CircularProgressIndicator(strokeWidth: 2),
                    )
                  : const Icon(Icons.verified_user_outlined, size: 16),
              label: const Text('Test JWKS Fetch'),
            ),
            const SizedBox(width: 12),
            if (_jwksResult != null)
              Expanded(
                child: Text(
                  _jwksResult!.message,
                  style: theme.textTheme.bodySmall?.copyWith(
                    color: _jwksResult!.ok
                        ? theme.colorScheme.primary
                        : theme.colorScheme.error,
                  ),
                ),
              ),
          ],
        ),
      ],
    );
  }
}
