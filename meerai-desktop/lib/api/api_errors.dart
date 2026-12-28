import 'dart:io';

bool isLoopbackHost(String host) {
  final normalized = host.trim().toLowerCase();
  return normalized == '127.0.0.1' ||
      normalized == 'localhost' ||
      normalized == '::1' ||
      normalized == '[::1]';
}

bool isRetryableTransportError(Object error) {
  if (error is SocketException) return true;
  if (error is HttpException) {
    final lower = error.message.toLowerCase();
    return lower.contains('connection closed') ||
        lower.contains('connection reset');
  }
  return false;
}

bool isNotFoundApiError(Object error) {
  if (error is HttpException) {
    return error.message.contains('(404)') ||
        error.message.contains('notFound');
  }
  return false;
}

String formatApiError(Object error) {
  if (error is SocketException) {
    return 'Could not reach the local Meerai service. Check that it is running and retry.';
  }
  if (error is HttpException) {
    final msg = error.message;
    final uriIdx = msg.indexOf(', uri = ');
    return uriIdx == -1 ? msg : msg.substring(0, uriIdx);
  }
  return error.toString();
}
