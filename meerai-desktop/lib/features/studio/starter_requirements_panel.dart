import 'package:material_ui/material_ui.dart';

import '../../api/studio_api_client.dart';
import '../../theme/app_theme.dart';

class StarterRequirementsPanel extends StatelessWidget {
  const StarterRequirementsPanel({
    super.key,
    required this.requirements,
    this.toolchains = const [],
    this.loading = false,
    this.onRefresh,
  });

  final List<StudioStarterRequirementInfo> requirements;
  final List<StudioToolchainStatusInfo> toolchains;
  final bool loading;
  final VoidCallback? onRefresh;

  StudioToolchainStatusInfo? _findToolchain(String id) {
    for (final tc in toolchains) {
      if (tc.id == id) return tc;
    }
    return null;
  }

  @override
  Widget build(BuildContext context) {
    if (requirements.isEmpty) return const SizedBox.shrink();
    final colors = AppColors.of(context);
    final hasProbe = toolchains.isNotEmpty;
    final missingCount = hasProbe
        ? requirements
              .where((r) => _findToolchain(r.toolchainId)?.installed == false)
              .length
        : 0;
    return Container(
      key: const Key('studio-starter-requirements-panel'),
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
      decoration: BoxDecoration(
        color: colors.background,
        borderRadius: AppRadii.radiusSm,
        border: Border.all(
          color: missingCount > 0 ? colors.warning : colors.hairline,
        ),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              Icon(
                missingCount > 0
                    ? Icons.warning_amber_rounded
                    : Icons.checklist_outlined,
                size: 15,
                color: missingCount > 0
                    ? colors.warning
                    : colors.mutedForeground,
              ),
              const SizedBox(width: 6),
              Expanded(
                child: Text(
                  missingCount > 0
                      ? 'Prerequisites ($missingCount missing)'
                      : 'Prerequisites',
                  style: TextStyle(
                    fontSize: 12.0,
                    fontWeight: FontWeight.w600,
                    color: colors.foreground,
                  ),
                ),
              ),
              if (loading)
                SizedBox(
                  width: 12,
                  height: 12,
                  child: CircularProgressIndicator(
                    strokeWidth: 1.5,
                    color: colors.mutedForeground,
                  ),
                )
              else if (onRefresh != null)
                TextButton(
                  onPressed: onRefresh,
                  style: TextButton.styleFrom(
                    visualDensity: VisualDensity.compact,
                    padding: const EdgeInsets.symmetric(
                      horizontal: 6,
                      vertical: 2,
                    ),
                    minimumSize: Size.zero,
                    tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                  ),
                  child: const Text(
                    'Recheck',
                    style: TextStyle(fontSize: 11.5),
                  ),
                ),
            ],
          ),
          const SizedBox(height: 6),
          for (final req in requirements) ...[
            Builder(
              builder: (_) {
                final status = _findToolchain(req.toolchainId);
                final installed = status?.installed;
                final icon = installed == true
                    ? Icons.check_circle
                    : installed == false
                    ? Icons.cancel_outlined
                    : Icons.circle_outlined;
                final iconColor = installed == true
                    ? colors.success
                    : installed == false
                    ? colors.warning
                    : colors.mutedForeground;
                final sourceLabel = req.isCuratedBinary
                    ? 'Studio curated binary'
                    : 'System install';
                return Padding(
                  padding: const EdgeInsets.only(bottom: 6),
                  child: Row(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Padding(
                        padding: const EdgeInsets.only(top: 2),
                        child: Icon(icon, size: 14, color: iconColor),
                      ),
                      const SizedBox(width: 6),
                      Expanded(
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            Wrap(
                              spacing: 6,
                              runSpacing: 2,
                              crossAxisAlignment: WrapCrossAlignment.center,
                              children: [
                                Text(
                                  req.label,
                                  style: TextStyle(
                                    fontSize: 12.0,
                                    fontWeight: FontWeight.w600,
                                    color: colors.foreground,
                                  ),
                                ),
                                Text(
                                  '${req.tierLabel} · $sourceLabel',
                                  style: TextStyle(
                                    fontSize: 11.0,
                                    color: colors.mutedForeground,
                                  ),
                                ),
                                if (installed == true &&
                                    status?.version != null &&
                                    status!.version!.isNotEmpty)
                                  Text(
                                    status.version!,
                                    style: TextStyle(
                                      fontSize: 11.0,
                                      color: colors.success,
                                    ),
                                  ),
                              ],
                            ),
                            if (req.purpose.isNotEmpty)
                              Text(
                                req.purpose,
                                style: TextStyle(
                                  fontSize: 11.5,
                                  color: colors.mutedForeground,
                                ),
                              ),
                            if (installed != true && req.installHint.isNotEmpty)
                              SelectableText(
                                req.installHint,
                                style: TextStyle(
                                  fontSize: 11.5,
                                  color: colors.foreground,
                                ),
                              ),
                          ],
                        ),
                      ),
                    ],
                  ),
                );
              },
            ),
          ],
          if (missingCount > 0)
            Text(
              'You can still create the project now. Director will verify missing tools and guide setup.',
              style: TextStyle(fontSize: 11.0, color: colors.mutedForeground),
            ),
        ],
      ),
    );
  }
}
