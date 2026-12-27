import 'package:flutter_svg/flutter_svg.dart';
import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';

const String _assetDir = 'assets/icons/languages';

const Set<String> _knownFileExtensions = <String>{
  'rs',
  'dart',
  'ts',
  'tsx',
  'mts',
  'cts',
  'js',
  'jsx',
  'mjs',
  'cjs',
  'py',
  'pyi',
  'go',
  'c',
  'h',
  'cpp',
  'cc',
  'cxx',
  'hpp',
  'hh',
  'java',
  'kt',
  'kts',
  'swift',
  'rb',
  'php',
  'cs',
  'scala',
  'lua',
  'zig',
  'vue',
  'svelte',
  'astro',
  'json',
  'jsonc',
  'jsonl',
  'yml',
  'yaml',
  'toml',
  'ini',
  'cfg',
  'conf',
  'env',
  'xml',
  'md',
  'mdx',
  'txt',
  'sh',
  'bash',
  'zsh',
  'fish',
  'ps1',
  'bat',
  'cmd',
  'html',
  'htm',
  'css',
  'scss',
  'sass',
  'less',
  'svg',
  'sql',
  'proto',
  'graphql',
  'gql',
  'tf',
  'hcl',
  'nix',
  'cmake',
  'gradle',
  'lock',
  'diff',
  'patch',
  'log',
};

const Set<String> _knownBareFileNames = <String>{
  'dockerfile',
  'makefile',
  'cargo.toml',
  'cargo.lock',
  'package.json',
  'pubspec.yaml',
  'pubspec.lock',
  'tsconfig.json',
  'gitignore',
  'gemfile',
  'procfile',
  'rakefile',
  'justfile',
  'cmakelists.txt',
  'agents.md',
  'readme.md',
  'claude.md',
  'license',
  'mod.rs',
  'lib.rs',
  'main.rs',
};

bool isKnownFileExtension(String ext) {
  return _knownFileExtensions.contains(ext.trim().toLowerCase());
}

bool isKnownBareFileName(String name) {
  final lower = name.trim().toLowerCase();
  if (_knownBareFileNames.contains(lower)) return true;
  if (lower == '.gitignore' ||
      lower == '.env' ||
      lower.startsWith('dockerfile.') ||
      lower.startsWith('makefile.')) {
    return true;
  }
  return false;
}

String _baseName(String path) {
  final normalized = path.replaceAll('\\', '/');
  final slash = normalized.lastIndexOf('/');
  return slash >= 0 ? normalized.substring(slash + 1) : normalized;
}

String _extOf(String path) {
  final base = _baseName(path);
  final dot = base.lastIndexOf('.');
  if (dot < 0 || dot == base.length - 1) return '';
  return base.substring(dot + 1).toLowerCase();
}

String? fileLanguageIconAsset(String path) {
  final base = _baseName(path).toLowerCase();
  final ext = _extOf(path);

  if (base == 'dockerfile' || base.startsWith('dockerfile.')) {
    return '$_assetDir/docker.svg';
  }
  if (base == 'makefile' ||
      base.startsWith('makefile.') ||
      base == 'justfile') {
    return '$_assetDir/makefile.svg';
  }
  if (base == 'cmakelists.txt') {
    return '$_assetDir/cmake.svg';
  }
  if (base == '.gitignore' || base == 'gitignore') {
    return '$_assetDir/git.svg';
  }
  if (base == '.env' || base.startsWith('.env.')) {
    return '$_assetDir/tune.svg';
  }
  if (base == 'gemfile' || base == 'rakefile') {
    return '$_assetDir/ruby.svg';
  }
  if (base.endsWith('.lock') || ext == 'lock') {
    return '$_assetDir/lock.svg';
  }

  final name = switch (ext) {
    'rs' => 'rust',
    'dart' => 'dart',
    'ts' || 'mts' || 'cts' => 'typescript',
    'tsx' => 'react_ts',
    'js' || 'mjs' || 'cjs' => 'javascript',
    'jsx' => 'react',
    'py' || 'pyi' => 'python',
    'go' => 'go',
    'c' || 'h' => 'c',
    'cpp' || 'cc' || 'cxx' || 'hpp' || 'hh' => 'cpp',
    'java' => 'java',
    'kt' || 'kts' => 'kotlin',
    'swift' => 'swift',
    'rb' => 'ruby',
    'php' => 'php',
    'cs' => 'csharp',
    'scala' => 'scala',
    'lua' => 'lua',
    'zig' => 'zig',
    'vue' => 'vue',
    'svelte' => 'svelte',
    'astro' => 'astro',
    'json' || 'jsonc' || 'jsonl' => 'json',
    'yml' || 'yaml' => 'yaml',
    'toml' => 'toml',
    'ini' || 'cfg' || 'conf' => 'settings',
    'env' => 'tune',
    'xml' => 'xml',
    'md' || 'mdx' => 'markdown',
    'txt' => 'document',
    'sh' || 'bash' || 'zsh' || 'fish' || 'ps1' || 'bat' || 'cmd' => 'console',
    'html' || 'htm' => 'html',
    'css' => 'css',
    'scss' || 'sass' => 'sass',
    'less' => 'less',
    'svg' => 'svg',
    'sql' => 'database',
    'proto' => 'proto',
    'graphql' || 'gql' => 'graphql',
    'tf' || 'hcl' => 'terraform',
    'nix' => 'nix',
    'cmake' => 'cmake',
    'gradle' => 'gradle',
    'diff' || 'patch' => 'diff',
    'log' => 'log',
    _ => null,
  };

  return name == null ? null : '$_assetDir/$name.svg';
}

Color fileLanguageAccentColor(String path, AppColors colors) {
  final base = _baseName(path).toLowerCase();
  final ext = _extOf(path);
  final dark = colors.brightness == Brightness.dark;
  if (base == 'dockerfile' || base.startsWith('dockerfile.')) {
    return dark ? const Color(0xFF38BDF8) : const Color(0xFF0284C7);
  }
  if (base == 'makefile' ||
      base.startsWith('makefile.') ||
      base == 'justfile') {
    return dark ? const Color(0xFFFBBF24) : const Color(0xFFB45309);
  }
  if (base.endsWith('.lock') || ext == 'lock') {
    return colors.mutedForeground;
  }
  return switch (ext) {
    'rs' => dark ? const Color(0xFFF97316) : const Color(0xFFEA580C),
    'dart' => dark ? const Color(0xFF38BDF8) : const Color(0xFF0284C7),
    'ts' ||
    'tsx' ||
    'mts' ||
    'cts' => dark ? const Color(0xFF60A5FA) : const Color(0xFF2563EB),
    'js' ||
    'jsx' ||
    'mjs' ||
    'cjs' => dark ? const Color(0xFFFACC15) : const Color(0xFFB45309),
    'py' || 'pyi' => dark ? const Color(0xFF60A5FA) : const Color(0xFF2563EB),
    'go' => dark ? const Color(0xFF22D3EE) : const Color(0xFF0891B2),
    'c' ||
    'h' ||
    'cpp' ||
    'cc' ||
    'cxx' ||
    'hpp' ||
    'hh' => dark ? const Color(0xFF93C5FD) : const Color(0xFF1D4ED8),
    'java' => dark ? const Color(0xFFFB923C) : const Color(0xFFC2410C),
    'kt' || 'kts' => dark ? const Color(0xFFA78BFA) : const Color(0xFF7C3AED),
    'swift' => dark ? const Color(0xFFFB7185) : const Color(0xFFE11D48),
    'rb' => dark ? const Color(0xFFF87171) : const Color(0xFFDC2626),
    'php' => dark ? const Color(0xFF818CF8) : const Color(0xFF4F46E5),
    'cs' => dark ? const Color(0xFFA78BFA) : const Color(0xFF7C3AED),
    'json' ||
    'jsonc' ||
    'jsonl' => dark ? const Color(0xFFA3E635) : const Color(0xFF4D7C0F),
    'yml' || 'yaml' => dark ? const Color(0xFFC084FC) : const Color(0xFF7E22CE),
    'toml' ||
    'ini' ||
    'cfg' ||
    'conf' => dark ? const Color(0xFFFBBF24) : const Color(0xFFB45309),
    'md' || 'mdx' => dark ? const Color(0xFF93C5FD) : const Color(0xFF1D4ED8),
    'sh' ||
    'bash' ||
    'zsh' ||
    'fish' ||
    'ps1' ||
    'bat' ||
    'cmd' => dark ? const Color(0xFF4ADE80) : const Color(0xFF15803D),
    'html' ||
    'htm' ||
    'svelte' ||
    'astro' => dark ? const Color(0xFFFB923C) : const Color(0xFFEA580C),
    'css' ||
    'scss' ||
    'sass' ||
    'less' => dark ? const Color(0xFF818CF8) : const Color(0xFF4F46E5),
    'vue' => dark ? const Color(0xFF4ADE80) : const Color(0xFF16A34A),
    'sql' => dark ? const Color(0xFF2DD4BF) : const Color(0xFF0F766E),
    _ => colors.mutedForeground,
  };
}

class FileLanguageIcon extends StatelessWidget {
  const FileLanguageIcon({
    super.key,
    required this.path,
    this.size = 13.5,
    this.fallbackColor,
  });

  final String path;
  final double size;
  final Color? fallbackColor;

  @override
  Widget build(BuildContext context) {
    final asset = fileLanguageIconAsset(path);
    if (asset != null) {
      return SizedBox.square(
        dimension: size,
        child: SvgPicture.asset(
          asset,
          width: size,
          height: size,
          fit: BoxFit.contain,
        ),
      );
    }
    final colors = AppColors.of(context);
    return Icon(
      Icons.insert_drive_file_outlined,
      size: size,
      color: fallbackColor ?? colors.mutedForeground,
    );
  }
}
