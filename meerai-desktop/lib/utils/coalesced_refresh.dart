enum CoalescedRefreshState { idle, running, rerunPending }

class CoalescedRefresh {
  CoalescedRefreshState _state = CoalescedRefreshState.idle;

  bool get isRunning => _state != CoalescedRefreshState.idle;

  void reset() {
    _state = CoalescedRefreshState.idle;
  }

  Future<void> trigger(
    Future<void> Function() action, {
    bool Function()? shouldContinue,
  }) async {
    if (_state != CoalescedRefreshState.idle) {
      _state = CoalescedRefreshState.rerunPending;
      return;
    }
    _state = CoalescedRefreshState.running;
    try {
      while (true) {
        _state = CoalescedRefreshState.running;
        await action();
        if (_state != CoalescedRefreshState.rerunPending) break;
        if (shouldContinue != null && !shouldContinue()) break;
      }
    } finally {
      _state = CoalescedRefreshState.idle;
    }
  }
}
