import 'dart:io';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:meerai_desktop/daemon/daemon_controller.dart';
import 'package:meerai_desktop/shell/tray_bridge.dart';

Uint8List _decodePngRgba(Uint8List bytes) {
  expect(bytes.length, greaterThan(33));
  final bd = ByteData.sublistView(bytes);
  expect(
    bytes.sublist(0, 8),
    equals([0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]),
  );

  var offset = 8;
  int? width;
  int? height;
  int? bitDepth;
  int? colorType;
  final idat = BytesBuilder(copy: false);

  while (offset < bytes.length) {
    final len = bd.getUint32(offset);
    final type = String.fromCharCodes(bytes.sublist(offset + 4, offset + 8));
    final dataStart = offset + 8;
    final dataEnd = dataStart + len;
    if (type == 'IHDR') {
      width = bd.getUint32(dataStart);
      height = bd.getUint32(dataStart + 4);
      bitDepth = bytes[dataStart + 8];
      colorType = bytes[dataStart + 9];
    } else if (type == 'IDAT') {
      idat.add(bytes.sublist(dataStart, dataEnd));
    } else if (type == 'IEND') {
      break;
    }
    offset = dataEnd + 4;
  }

  expect(width, 72);
  expect(height, 72);
  expect(bitDepth, 8);
  expect(colorType, 6);

  final raw = Uint8List.fromList(zlib.decode(idat.takeBytes()));
  final stride = width! * 4;
  expect(raw.length, height! * (1 + stride));

  final pixels = Uint8List(height * stride);
  for (var y = 0; y < height; y++) {
    final rowOffset = y * (1 + stride);
    expect(raw[rowOffset], 0);
    pixels.setRange(
      y * stride,
      (y + 1) * stride,
      raw,
      rowOffset + 1,
    );
  }
  return pixels;
}

void main() {
  test('iconAssetForStatus maps every status to a PNG template asset', () {
    expect(
      TrayBridge.iconAssetForStatus(DaemonStatus.stopped),
      'assets/tray/tray_stopped.png',
    );
    expect(
      TrayBridge.iconAssetForStatus(DaemonStatus.starting),
      'assets/tray/tray_starting.png',
    );
    expect(
      TrayBridge.iconAssetForStatus(DaemonStatus.running),
      'assets/tray/tray_running.png',
    );
    expect(
      TrayBridge.iconAssetForStatus(DaemonStatus.runningNeedsAttention),
      'assets/tray/tray_attention.png',
    );
    expect(
      TrayBridge.iconAssetForStatus(DaemonStatus.error),
      'assets/tray/tray_error.png',
    );
  });

  test('tray PNG assets are distinct 72x72 monochrome alpha masks', () {
    final signatures = <String>{};

    for (final status in DaemonStatus.values) {
      final assetPath = TrayBridge.iconAssetForStatus(status);
      final file = File(assetPath);
      expect(file.existsSync(), isTrue, reason: 'Missing $assetPath');
      final bytes = file.readAsBytesSync();
      final rgba = _decodePngRgba(bytes);

      var maxAlpha = 0;
      for (var i = 0; i < rgba.length; i += 4) {
        final r = rgba[i];
        final g = rgba[i + 1];
        final b = rgba[i + 2];
        final a = rgba[i + 3];
        if (a > 0) {
          expect(r, 0, reason: '$assetPath has non-zero R at pixel ${i ~/ 4}');
          expect(g, 0, reason: '$assetPath has non-zero G at pixel ${i ~/ 4}');
          expect(b, 0, reason: '$assetPath has non-zero B at pixel ${i ~/ 4}');
        }
        if (a > maxAlpha) maxAlpha = a;
      }

      if (status == DaemonStatus.stopped) {
        expect(maxAlpha, lessThan(160));
        expect(maxAlpha, greaterThan(0));
      } else if (status == DaemonStatus.running ||
          status == DaemonStatus.runningNeedsAttention ||
          status == DaemonStatus.error) {
        expect(maxAlpha, 255);
      } else {
        expect(maxAlpha, 255);
      }

      signatures.add(String.fromCharCodes(rgba));
    }

    expect(signatures.length, DaemonStatus.values.length);
  });
}
