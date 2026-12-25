import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/widgets/status_badge.dart';

class AudioPreviewView extends StatelessWidget {
  const AudioPreviewView({
    super.key,
    required this.client,
    required this.projectId,
    required this.assets,
  });

  final StudioApiClient? client;
  final String projectId;
  final List<StudioAssetInfo> assets;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final audioAssets = assets
        .where((a) => a.kind == 'audio' || a.kind == 'sfx')
        .toList(growable: false);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Row(
          children: [
            Expanded(
              child: Text(
                'SFX Bank & Audio Assets',
                style: TextStyle(
                  fontSize: 13.5,
                  fontWeight: FontWeight.w600,
                  color: colors.foregroundStrong,
                ),
              ),
            ),
            const StatusBadge(label: 'OGG/MP3 transcoding: opt-in ffmpeg'),
          ],
        ),
        const SizedBox(height: 10),
        Expanded(
          child: audioAssets.isEmpty
              ? Center(
                  child: Text(
                    'Index .wav or .sfx.json files to inspect waveforms, jitter, and spatial cues.',
                    style: TextStyle(fontSize: 12, color: colors.mutedForeground),
                  ),
                )
              : ListView.builder(
                  itemCount: audioAssets.length,
                  itemBuilder: (context, idx) {
                    final a = audioAssets[idx];
                    return Container(
                      margin: const EdgeInsets.only(bottom: 8),
                      padding: const EdgeInsets.all(10),
                      decoration: BoxDecoration(
                        color: colors.card,
                        border: Border.all(color: colors.hairline),
                        borderRadius: BorderRadius.circular(6),
                      ),
                      child: Row(
                        children: [
                          Expanded(
                            child: Text(
                              a.relPath,
                              style: TextStyle(
                                fontSize: 12,
                                color: colors.foregroundStrong,
                              ),
                            ),
                          ),
                          StatusBadge(label: a.kind),
                        ],
                      ),
                    );
                  },
                ),
        ),
      ],
    );
  }
}
