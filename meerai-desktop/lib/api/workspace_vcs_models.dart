class WorkspaceGitChangeEntryInfo {
  const WorkspaceGitChangeEntryInfo({
    required this.status,
    required this.path,
    this.staged = false,
    this.unstaged = false,
  });

  final String status;
  final String path;
  final bool staged;
  final bool unstaged;

  factory WorkspaceGitChangeEntryInfo.fromJson(Map<String, dynamic> json) {
    return WorkspaceGitChangeEntryInfo(
      status: json['status']?.toString() ?? 'M',
      path: json['path']?.toString() ?? '',
      staged: json['staged'] == true,
      unstaged: json['unstaged'] == true,
    );
  }
}

class WorkspaceGitChangesInfo {
  const WorkspaceGitChangesInfo({
    this.scopeId = '',
    this.isGitRepo = false,
    this.entries = const [],
  });

  final String scopeId;
  final bool isGitRepo;
  final List<WorkspaceGitChangeEntryInfo> entries;

  factory WorkspaceGitChangesInfo.fromJson(Map<String, dynamic> json) {
    return WorkspaceGitChangesInfo(
      scopeId:
          json['projectId']?.toString() ?? json['workspace']?.toString() ?? '',
      isGitRepo: json['isGitRepo'] == true,
      entries: (json['entries'] as List<dynamic>? ?? const [])
          .whereType<Map>()
          .map(
            (e) => WorkspaceGitChangeEntryInfo.fromJson(
              Map<String, dynamic>.from(e),
            ),
          )
          .toList(growable: false),
    );
  }
}

class WorkspaceGitDiffCellInfo {
  const WorkspaceGitDiffCellInfo({this.lineNo, required this.text});

  final int? lineNo;
  final String text;

  factory WorkspaceGitDiffCellInfo.fromJson(Map<String, dynamic> json) {
    return WorkspaceGitDiffCellInfo(
      lineNo: (json['lineNo'] as num?)?.toInt(),
      text: json['text']?.toString() ?? '',
    );
  }
}

class WorkspaceGitDiffRowInfo {
  const WorkspaceGitDiffRowInfo({
    required this.kind,
    this.hunkHeader,
    this.left,
    this.right,
  });

  final String kind;
  final String? hunkHeader;
  final WorkspaceGitDiffCellInfo? left;
  final WorkspaceGitDiffCellInfo? right;

  factory WorkspaceGitDiffRowInfo.fromJson(Map<String, dynamic> json) {
    final l = json['left'];
    final r = json['right'];
    return WorkspaceGitDiffRowInfo(
      kind: json['kind']?.toString() ?? 'context',
      hunkHeader: json['hunkHeader']?.toString(),
      left: l is Map
          ? WorkspaceGitDiffCellInfo.fromJson(Map<String, dynamic>.from(l))
          : null,
      right: r is Map
          ? WorkspaceGitDiffCellInfo.fromJson(Map<String, dynamic>.from(r))
          : null,
    );
  }
}

class WorkspaceGitFileDiffInfo {
  const WorkspaceGitFileDiffInfo({
    required this.path,
    required this.status,
    this.additions = 0,
    this.deletions = 0,
    this.rows = const [],
  });

  final String path;
  final String status;
  final int additions;
  final int deletions;
  final List<WorkspaceGitDiffRowInfo> rows;

  factory WorkspaceGitFileDiffInfo.fromJson(Map<String, dynamic> json) {
    return WorkspaceGitFileDiffInfo(
      path: json['path']?.toString() ?? '',
      status: json['status']?.toString() ?? 'M',
      additions: (json['additions'] as num?)?.toInt() ?? 0,
      deletions: (json['deletions'] as num?)?.toInt() ?? 0,
      rows: (json['rows'] as List<dynamic>? ?? const [])
          .whereType<Map>()
          .map(
            (e) =>
                WorkspaceGitDiffRowInfo.fromJson(Map<String, dynamic>.from(e)),
          )
          .toList(growable: false),
    );
  }
}

class WorkspaceDocDiffLineInfo {
  const WorkspaceDocDiffLineInfo({required this.kind, required this.text});

  final String kind;
  final String text;

  factory WorkspaceDocDiffLineInfo.fromJson(Map<String, dynamic> json) {
    return WorkspaceDocDiffLineInfo(
      kind: json['kind']?.toString() ?? 'context',
      text: json['text']?.toString() ?? '',
    );
  }
}

class WorkspaceDocProposalInfo {
  const WorkspaceDocProposalInfo({
    this.relPath = '',
    required this.baseSha256,
    required this.proposedContent,
    this.diffLines = const [],
    required this.generatedBy,
    this.subtitle,
  });

  final String relPath;
  final String baseSha256;
  final String proposedContent;
  final List<WorkspaceDocDiffLineInfo> diffLines;
  final String generatedBy;
  final String? subtitle;

  factory WorkspaceDocProposalInfo.fromJson(Map<String, dynamic> json) {
    return WorkspaceDocProposalInfo(
      relPath: json['relPath']?.toString() ?? '',
      baseSha256: json['baseSha256']?.toString() ?? '',
      proposedContent: json['proposedContent']?.toString() ?? '',
      diffLines: (json['diffLines'] as List<dynamic>? ?? const [])
          .whereType<Map>()
          .map(
            (e) =>
                WorkspaceDocDiffLineInfo.fromJson(Map<String, dynamic>.from(e)),
          )
          .toList(growable: false),
      generatedBy: json['generatedBy']?.toString() ?? 'structured',
    );
  }
}

class WorkspaceDocApplyResultInfo {
  const WorkspaceDocApplyResultInfo({
    required this.content,
    required this.sha256,
    this.checkpointId,
  });

  final String content;
  final String sha256;
  final String? checkpointId;
}

class WorkspaceChangesAdapter {
  const WorkspaceChangesAdapter({
    required this.listChanges,
    required this.getFileDiff,
    required this.stageFile,
    this.revertFile,
    this.stageAll,
  });

  final Future<WorkspaceGitChangesInfo> Function() listChanges;
  final Future<WorkspaceGitFileDiffInfo> Function({
    required String path,
    String status,
  })
  getFileDiff;
  final Future<void> Function({required String path, required bool staged})
  stageFile;
  final Future<void> Function({
    required String path,
    String status,
    bool staged,
    bool unstaged,
  })?
  revertFile;
  final Future<void> Function()? stageAll;
}

class WorkspaceDocProposalAdapter {
  const WorkspaceDocProposalAdapter({
    required this.propose,
    required this.apply,
  });

  final Future<WorkspaceDocProposalInfo> Function(String prompt) propose;
  final Future<WorkspaceDocApplyResultInfo> Function({
    required String content,
    String? baseSha256,
  })
  apply;
}
