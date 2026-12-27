import 'package:material_ui/material_ui.dart';

import '../../api/protocol_models.dart';
import '../../ui/widgets/approval_card.dart';
import '../../ui/widgets/question_prompt_card.dart';
import 'agent_controller.dart';

class AgentApprovalCard extends StatelessWidget {
  const AgentApprovalCard({
    super.key,
    required this.request,
    required this.controller,
  });

  final AgentApprovalRequest request;
  final AgentController controller;

  @override
  Widget build(BuildContext context) {
    return SessionToolApprovalCard(
      keys: SessionApprovalKeys(
        cardKey: Key('agent-approval-${request.requestId}'),
        onceKey: Key('agent-approve-y-${request.requestId}'),
        turnKey: Key('agent-approve-t-${request.requestId}'),
        sessionKey: Key('agent-approve-a-${request.requestId}'),
        denyKey: Key('agent-approve-n-${request.requestId}'),
        reasonKey: Key('agent-approve-reason-${request.requestId}'),
        cancelKey: Key('agent-approve-cancel-${request.requestId}'),
        denyInputKey: const Key('agent-deny-reason-input'),
        denySubmitKey: const Key('agent-deny-reason-submit'),
      ),
      title: request.title,
      detail: request.detail,
      effect: request.effect,
      shortcuts: ApprovalActionShortcuts.keyboard,
      onAllowOnce: () => controller.decideApproval(request, 'accept'),
      onAllowTurn: () =>
          controller.decideApproval(request, 'accept', scope: 'turn'),
      onAllowSession: () => controller.decideApproval(
        request,
        'acceptForSession',
        scope: 'session',
      ),
      onDecline: () => controller.decideApproval(request, 'decline'),
      onDeclineWithReason: (reason) => controller.decideApproval(
        request,
        'declineWithReason',
        reason: reason,
      ),
      onCancelTurn: controller.cancelActive,
    );
  }
}

class AgentQuestionCard extends StatelessWidget {
  const AgentQuestionCard({
    super.key,
    required this.request,
    required this.controller,
  });

  final AgentQuestionRequest request;
  final AgentController controller;

  @override
  Widget build(BuildContext context) {
    return InteractiveQuestionCard(
      cardKey: Key('agent-question-${request.requestId}'),
      questions: [
        for (final q in request.questions)
          QuestionPromptSpec(
            header: q.header,
            question: q.question,
            multiSelect: q.multiple,
            options: [
              for (final opt in q.options)
                QuestionOptionSpec(
                  label: opt.label,
                  description: opt.description,
                ),
            ],
          ),
      ],
      onSubmit: (answers) => controller.answerQuestion(request, answers),
      onCancel: () =>
          controller.answerQuestion(request, const [], cancel: true),
    );
  }
}
