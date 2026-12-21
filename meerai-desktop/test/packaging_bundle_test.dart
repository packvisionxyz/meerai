import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:meerai_desktop/bridge/rust_bridge.dart';

void main() {
  test('AC-10: packaging scripts and release workflow bundle native bridge alongside meerai without web build tools', () {
    final dmg = File('packaging/macos/package_dmg.sh').readAsStringSync();
    expect(dmg, contains('libmeerai_desktop_bridge.dylib'));
    expect(dmg, contains('Contents/Frameworks/libmeerai_desktop_bridge.dylib'));

    final appImage =
        File('packaging/linux/package_appimage.sh').readAsStringSync();
    expect(appImage, contains('libmeerai_desktop_bridge.so'));
    expect(appImage, contains('usr/lib/libmeerai_desktop_bridge.so'));

    final msi = File('packaging/windows/package_msi.ps1').readAsStringSync();
    expect(msi, contains('meerai_desktop_bridge.dll'));

    final workflow =
        File('../.github/workflows/release-desktop.yml').readAsStringSync();
    expect(workflow, contains('meerai-desktop/rust/Cargo.toml'));
    expect(workflow, contains('MEERAI_BRIDGE_LIB'));
    expect(workflow, isNot(contains('build-web.py')));
    expect(workflow, isNot(contains('pnpm')));

    final releaseBridge = File(
      Platform.isMacOS
          ? 'rust/target/release/libmeerai_desktop_bridge.dylib'
          : Platform.isWindows
              ? 'rust/target/release/meerai_desktop_bridge.dll'
              : 'rust/target/release/libmeerai_desktop_bridge.so',
    );
    expect(
      releaseBridge.existsSync(),
      isTrue,
      reason: 'release native bridge must be built for AC-10 verification',
    );
    final bridge = MeeraiRustBridge.open(libraryPath: releaseBridge.path);
    expect(bridge.isNativeLoaded, isTrue);
    expect(bridge.listCommands(), isNotEmpty);
  });
}
