import 'dart:async';

import '../api/agent_api_client.dart';
import '../api/client_factories.dart';
import '../api/server_target.dart';
import '../bridge/rust_bridge.dart';
import '../daemon/daemon_controller.dart';
import '../ui/shared/hf_models_panel.dart';

class HfDownloadCoordinator {
  HfDownloadCoordinator({
    required this.daemonController,
    required this.agentClientFactory,
    required this.bridge,
    required this.onChanged,
    required this.isMounted,
  });

  final DaemonController daemonController;
  final AgentClientFactory? agentClientFactory;
  final MeeraiRustBridge? bridge;
  final void Function() onChanged;
  final bool Function() isMounted;

  Timer? _pollTimer;
  bool _polling = false;
  bool _cancelBusy = false;

  bool get cancelBusy => _cancelBusy;

  AgentApiClient _openClient(ServerTarget target) {
    return agentClientFactory != null
        ? agentClientFactory!(target)
        : AgentApiClient(target: target, bridge: bridge);
  }

  void syncPollTimer() {
    final act = hfDownloadActivityNotifier.value;
    if (daemonController.isRunning && act != null && act.status.isRunning) {
      _pollTimer ??= Timer.periodic(const Duration(seconds: 2), (_) {
        unawaited(poll());
      });
    } else {
      stop();
    }
  }

  void stop() {
    _pollTimer?.cancel();
    _pollTimer = null;
  }

  Future<void> probe() async {
    if (!daemonController.isRunning || _polling) return;
    final target = daemonController.validServerTarget;
    if (target == null) return;
    final client = _openClient(target);
    try {
      final status = await client.fetchHfDownloadStatus();
      if (!isMounted()) return;
      if (status.isRunning) {
        hfDownloadActivityNotifier.value = HfDownloadActivity(
          profile: 'shared',
          status: status,
        );
      }
    } catch (_) {
    } finally {
      client.close();
    }
  }

  Future<void> poll() async {
    final act = hfDownloadActivityNotifier.value;
    if (act == null ||
        !act.status.isRunning ||
        !daemonController.isRunning ||
        _polling) {
      return;
    }
    final target = daemonController.validServerTarget;
    if (target == null) return;
    _polling = true;
    final client = _openClient(target);
    try {
      final next = await client.fetchHfDownloadStatus();
      if (!isMounted()) return;
      hfDownloadActivityNotifier.value = HfDownloadActivity(
        profile: 'shared',
        status: next,
      );
    } catch (_) {
    } finally {
      client.close();
      _polling = false;
    }
  }

  Future<void> cancel(ServerTarget target) async {
    if (_cancelBusy || !daemonController.isRunning) return;
    _cancelBusy = true;
    onChanged();
    final client = _openClient(target);
    try {
      final next = await client.cancelHfDownload();
      if (!isMounted()) return;
      hfDownloadActivityNotifier.value = HfDownloadActivity(
        profile: 'shared',
        status: next,
      );
    } catch (_) {
    } finally {
      client.close();
      _cancelBusy = false;
      if (isMounted()) onChanged();
    }
  }

  void dispose() {
    stop();
  }
}
