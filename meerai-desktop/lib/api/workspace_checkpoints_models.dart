class WorkspaceCheckpointSummary {
  const WorkspaceCheckpointSummary({
    required this.id,
    required this.label,
    required this.commitOid,
    required this.treeOid,
    this.parentId,
    required this.createdAtMs,
    required this.createdBy,
    this.reason,
    this.snapshotId,
    this.tags = const [],
    required this.filesTracked,
    required this.filesChanged,
  });

  final String id;
  final String label;
  final String commitOid;
  final String treeOid;
  final String? parentId;
  final int createdAtMs;
  final String createdBy;
  final String? reason;
  final String? snapshotId;
  final List<String> tags;
  final int filesTracked;
  final int filesChanged;

  factory WorkspaceCheckpointSummary.fromJson(Map<String, dynamic> json) {
    final rawTags = json['tags'];
    return WorkspaceCheckpointSummary(
      id: json['id']?.toString() ?? '',
      label: json['label']?.toString() ?? '',
      commitOid:
          json['commitOid']?.toString() ?? json['commit_oid']?.toString() ?? '',
      treeOid:
          json['treeOid']?.toString() ?? json['tree_oid']?.toString() ?? '',
      parentId: json['parentId']?.toString() ?? json['parent_id']?.toString(),
      createdAtMs:
          (json['createdAtMs'] ?? json['created_at_ms'] as num? ?? 0) is num
          ? ((json['createdAtMs'] ?? json['created_at_ms']) as num).toInt()
          : 0,
      createdBy:
          json['createdBy']?.toString() ?? json['created_by']?.toString() ?? '',
      reason: json['reason']?.toString(),
      snapshotId:
          json['snapshotId']?.toString() ?? json['snapshot_id']?.toString(),
      tags: rawTags is List
          ? rawTags.map((e) => e.toString()).toList(growable: false)
          : const [],
      filesTracked:
          ((json['filesTracked'] ?? json['files_tracked']) as num?)?.toInt() ??
          0,
      filesChanged:
          ((json['filesChanged'] ?? json['files_changed']) as num?)?.toInt() ??
          0,
    );
  }
}

class WorkspaceCheckpointDiffEntry {
  const WorkspaceCheckpointDiffEntry({
    required this.path,
    required this.kind,
    this.addedLines,
    this.deletedLines,
  });

  final String path;
  final String kind;
  final int? addedLines;
  final int? deletedLines;

  factory WorkspaceCheckpointDiffEntry.fromJson(Map<String, dynamic> json) {
    return WorkspaceCheckpointDiffEntry(
      path: json['path']?.toString() ?? '',
      kind: json['kind']?.toString() ?? 'modified',
      addedLines: ((json['addedLines'] ?? json['added_lines']) as num?)
          ?.toInt(),
      deletedLines: ((json['deletedLines'] ?? json['deleted_lines']) as num?)
          ?.toInt(),
    );
  }
}

class WorkspaceCheckpointDiff {
  const WorkspaceCheckpointDiff({
    required this.fromRef,
    required this.toRef,
    required this.filesChanged,
    required this.files,
    this.patch,
    this.patchTruncated = false,
  });

  final String fromRef;
  final String toRef;
  final int filesChanged;
  final List<WorkspaceCheckpointDiffEntry> files;
  final String? patch;
  final bool patchTruncated;

  factory WorkspaceCheckpointDiff.fromJson(Map<String, dynamic> json) {
    final rawFiles = json['files'];
    return WorkspaceCheckpointDiff(
      fromRef:
          json['fromRef']?.toString() ?? json['from_ref']?.toString() ?? '',
      toRef: json['toRef']?.toString() ?? json['to_ref']?.toString() ?? '',
      filesChanged:
          ((json['filesChanged'] ?? json['files_changed']) as num?)?.toInt() ??
          0,
      files: rawFiles is List
          ? rawFiles
                .whereType<Map>()
                .map(
                  (e) => WorkspaceCheckpointDiffEntry.fromJson(
                    Map<String, dynamic>.from(e),
                  ),
                )
                .toList(growable: false)
          : const [],
      patch: json['patch']?.toString(),
      patchTruncated:
          json['patchTruncated'] == true || json['patch_truncated'] == true,
    );
  }
}

class WorkspaceCheckpointRestoreReport {
  const WorkspaceCheckpointRestoreReport({
    required this.restoredTo,
    required this.safetyCheckpoint,
    required this.filesRestored,
    required this.filesDeleted,
    this.partialPaths = const [],
    this.changedPaths = const [],
  });

  final WorkspaceCheckpointSummary restoredTo;
  final WorkspaceCheckpointSummary safetyCheckpoint;
  final int filesRestored;
  final int filesDeleted;
  final List<String> partialPaths;
  final List<String> changedPaths;

  factory WorkspaceCheckpointRestoreReport.fromJson(Map<String, dynamic> json) {
    return WorkspaceCheckpointRestoreReport(
      restoredTo: WorkspaceCheckpointSummary.fromJson(
        Map<String, dynamic>.from(
          (json['restoredTo'] ?? json['restored_to']) as Map,
        ),
      ),
      safetyCheckpoint: WorkspaceCheckpointSummary.fromJson(
        Map<String, dynamic>.from(
          (json['safetyCheckpoint'] ?? json['safety_checkpoint']) as Map,
        ),
      ),
      filesRestored:
          ((json['filesRestored'] ?? json['files_restored']) as num?)
              ?.toInt() ??
          0,
      filesDeleted:
          ((json['filesDeleted'] ?? json['files_deleted']) as num?)?.toInt() ??
          0,
      partialPaths: (json['partialPaths'] ?? json['partial_paths']) is List
          ? ((json['partialPaths'] ?? json['partial_paths']) as List)
                .map((e) => e.toString())
                .toList(growable: false)
          : const [],
      changedPaths: (json['changedPaths'] ?? json['changed_paths']) is List
          ? ((json['changedPaths'] ?? json['changed_paths']) as List)
                .map((e) => e.toString())
                .toList(growable: false)
          : const [],
    );
  }
}

class WorkspaceWorktreeItem {
  const WorkspaceWorktreeItem({
    required this.id,
    required this.label,
    required this.role,
    required this.path,
    required this.exists,
    required this.dirty,
    this.changedFiles = const [],
  });

  final String id;
  final String label;
  final String role;
  final String path;
  final bool exists;
  final bool dirty;
  final List<String> changedFiles;

  factory WorkspaceWorktreeItem.fromJson(Map<String, dynamic> json) {
    final rawFiles = json['changedFiles'] ?? json['changed_files'];
    return WorkspaceWorktreeItem(
      id: json['id']?.toString() ?? '',
      label: json['label']?.toString() ?? '',
      role: json['role']?.toString() ?? '',
      path: json['path']?.toString() ?? '',
      exists: json['exists'] == true,
      dirty: json['dirty'] == true,
      changedFiles: rawFiles is List
          ? rawFiles.map((e) => e.toString()).toList(growable: false)
          : const [],
    );
  }
}

class WorkspaceWorktreeDiff {
  const WorkspaceWorktreeDiff({
    required this.id,
    required this.path,
    required this.filesChanged,
    required this.files,
    this.patch,
    this.patchTruncated = false,
  });

  final String id;
  final String path;
  final int filesChanged;
  final List<WorkspaceCheckpointDiffEntry> files;
  final String? patch;
  final bool patchTruncated;

  factory WorkspaceWorktreeDiff.fromJson(Map<String, dynamic> json) {
    final rawFiles = json['files'];
    return WorkspaceWorktreeDiff(
      id: json['id']?.toString() ?? '',
      path: json['path']?.toString() ?? '',
      filesChanged:
          ((json['filesChanged'] ?? json['files_changed']) as num?)?.toInt() ??
          0,
      files: rawFiles is List
          ? rawFiles
                .whereType<Map>()
                .map(
                  (e) => WorkspaceCheckpointDiffEntry.fromJson(
                    Map<String, dynamic>.from(e),
                  ),
                )
                .toList(growable: false)
          : const [],
      patch: json['patch']?.toString(),
      patchTruncated:
          json['patchTruncated'] == true || json['patch_truncated'] == true,
    );
  }
}

class WorkspaceWorktreeApplyReport {
  const WorkspaceWorktreeApplyReport({
    required this.id,
    required this.safetyCheckpoint,
    required this.appliedCheckpoint,
    required this.filesApplied,
    required this.filesDeleted,
    this.changedPaths = const [],
    this.worktreeRemoved = false,
  });

  final String id;
  final WorkspaceCheckpointSummary safetyCheckpoint;
  final WorkspaceCheckpointSummary appliedCheckpoint;
  final int filesApplied;
  final int filesDeleted;
  final List<String> changedPaths;
  final bool worktreeRemoved;

  factory WorkspaceWorktreeApplyReport.fromJson(Map<String, dynamic> json) {
    return WorkspaceWorktreeApplyReport(
      id: json['id']?.toString() ?? '',
      safetyCheckpoint: WorkspaceCheckpointSummary.fromJson(
        Map<String, dynamic>.from(
          (json['safetyCheckpoint'] ?? json['safety_checkpoint']) as Map,
        ),
      ),
      appliedCheckpoint: WorkspaceCheckpointSummary.fromJson(
        Map<String, dynamic>.from(
          (json['appliedCheckpoint'] ?? json['applied_checkpoint']) as Map,
        ),
      ),
      filesApplied:
          ((json['filesApplied'] ?? json['files_applied']) as num?)?.toInt() ??
          0,
      filesDeleted:
          ((json['filesDeleted'] ?? json['files_deleted']) as num?)?.toInt() ??
          0,
      changedPaths: (json['changedPaths'] ?? json['changed_paths']) is List
          ? ((json['changedPaths'] ?? json['changed_paths']) as List)
                .map((e) => e.toString())
                .toList(growable: false)
          : const [],
      worktreeRemoved:
          json['worktreeRemoved'] == true || json['worktree_removed'] == true,
    );
  }
}
