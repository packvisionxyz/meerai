# Studio Change Request Delivery

Deliver complete, wired Change Requests that satisfy every acceptance criterion before handing off to QA review.

## 1. End-to-End Wiring First

- Complete the headline deliverable rather than stopping at isolated helper modules or unimported components.
- Wire every new module into the live entrypoint (such as `src/main.ts`), event listeners, state updates, and renderer/HUD before reporting completion.
- Keep diffs scoped to the active Change Request's `owned_paths`. Avoid modifying unrelated tickets' files or leaving temporary scripts under `.meerai/tmp/`.
- Subtasks run sequentially inside the ticket's shared worktree. You may edit files touched by prior subtasks in this ticket when needed to integrate changes or fix failing tests.
- Never run mutating git commands (`git commit`, `git push`, `git stash`, `git branch`, `git checkout`, `git reset`, `git rebase`). Studio manages commits and worktree merges.

## 2. Acceptance Criteria and Real Checks

- Map every acceptance criterion on the Change Request to concrete files, live call sites, and tests.
- Use `studio-verify_change_request` (load via `studio-load_tool`) before finishing to inspect the filtered diff, out-of-scope files, open review pins, and configured project verify commands.
- For visual Change Requests, Product Managers sequence tickets through reference lock -> isolated asset sign-off -> render/FX/UI floor -> build-then-QA, citing exact Studio skill IDs and RITL checks ([delivery-checklist.md](delivery-checklist.md)).
- When a required binary, network host, or MCP server is unavailable, call `studio-request_permission` or `studio-escalate` instead of leaving partial stubs or marking a blocked subtask complete.
- Read [delivery-checklist.md](delivery-checklist.md) for the pre-handoff checklist and structured handoff template.

## Verification

1. Run `studio-verify_change_request` with the active Change Request id and confirm `outOfScopeFiles` is empty and `verification.allPassed` is true (when configured).
2. Run project test, typecheck, and lint commands directly with available binaries (for example `bun`, `uv`, `rg`, `just`, `ffmpeg`) when no verify commands are configured.
3. End the final message with `## Result` (created/modified files and wired entrypoints) and `## Verification` (verbatim command outputs and any unverified coverage gaps).

## References

- [delivery-checklist.md](delivery-checklist.md) — pre-handoff wiring checks, scope hygiene, and structured handoff template.
