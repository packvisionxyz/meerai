import 'package:material_ui/material_ui.dart';

class WorkspaceGitDefaults {
  const WorkspaceGitDefaults({this.userName, this.userEmail});

  final String? userName;
  final String? userEmail;

  factory WorkspaceGitDefaults.fromJson(Map<String, dynamic> json) {
    final name = (json['userName'] as String?)?.trim();
    final email = (json['userEmail'] as String?)?.trim();
    return WorkspaceGitDefaults(
      userName: (name == null || name.isEmpty) ? null : name,
      userEmail: (email == null || email.isEmpty) ? null : email,
    );
  }
}

class GitAuthorFields extends StatelessWidget {
  const GitAuthorFields({
    super.key,
    required this.nameController,
    required this.emailController,
    required this.nameKey,
    required this.emailKey,
    this.nameLabel = 'Git author name',
    this.emailLabel = 'Git author email',
    this.nameHint = 'Your Name',
    this.emailHint = 'you@example.com',
    this.outlined = false,
    this.spacing = 12,
  });

  final TextEditingController nameController;
  final TextEditingController emailController;
  final Key nameKey;
  final Key emailKey;
  final String nameLabel;
  final String emailLabel;
  final String nameHint;
  final String emailHint;
  final bool outlined;
  final double spacing;

  @override
  Widget build(BuildContext context) {
    final border = outlined ? const OutlineInputBorder() : null;
    return Row(
      children: [
        Expanded(
          child: TextField(
            key: nameKey,
            controller: nameController,
            decoration: InputDecoration(
              labelText: nameLabel,
              hintText: nameHint,
              isDense: true,
              border: border,
            ),
          ),
        ),
        SizedBox(width: spacing),
        Expanded(
          child: TextField(
            key: emailKey,
            controller: emailController,
            decoration: InputDecoration(
              labelText: emailLabel,
              hintText: emailHint,
              isDense: true,
              border: border,
            ),
          ),
        ),
      ],
    );
  }
}
