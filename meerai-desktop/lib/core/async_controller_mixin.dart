import 'package:flutter/foundation.dart';

import '../api/api_errors.dart';

mixin AsyncControllerMixin on ChangeNotifier {
  bool _isDisposed = false;
  String? _controllerError;
  String? _controllerNotice;

  bool get isDisposed => _isDisposed;
  String? get error => _controllerError;
  String? get notice => _controllerNotice;

  void safeNotify() {
    if (!_isDisposed) notifyListeners();
  }

  void setError(String? message, {bool notify = true}) {
    _controllerError = message;
    if (notify) safeNotify();
  }

  void setNotice(String? message, {bool notify = true}) {
    _controllerNotice = message;
    if (notify) safeNotify();
  }

  void dismissError() {
    if (_controllerError == null) return;
    _controllerError = null;
    safeNotify();
  }

  void dismissNotice() {
    if (_controllerNotice == null) return;
    _controllerNotice = null;
    safeNotify();
  }

  Future<T?> runGuarded<T>(
    Future<T> Function() action, {
    bool clearError = true,
  }) async {
    if (clearError) {
      _controllerError = null;
    }
    try {
      return await action();
    } catch (err) {
      _controllerError = formatApiError(err);
      safeNotify();
      return null;
    }
  }

  @override
  void dispose() {
    _isDisposed = true;
    super.dispose();
  }
}
