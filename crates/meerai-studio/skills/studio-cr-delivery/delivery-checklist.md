# Change Request Delivery Checklist

Run through these checks before marking an implementation or fix subtask complete.

## Wiring and Completeness

- Headline deliverable exists and is reachable from the app entrypoint, not only from unit tests.
- Dead-code check: new controllers, runtimes, renderers, and helpers have live importers or are explicitly documented as hooks with a test.
- Every requested UI element, button, label, and state transition has a visible render path and hit target.
- Every acceptance criterion on the Change Request maps to a specific file and verification assertion.
- Partial or blocked work is escalated via `studio_request_permission` or `studio_escalate`, never reported as complete.

## Scope and Cleanliness

- Check `diff.outOfScopeFiles` returned by `studio_verify_change_request`. Revert or split unintended edits outside `owned_paths`.
- Remove temporary scripts created under `.meerai/tmp/` before reporting completion.
- Confirm board metadata files (`studio/plan.json`, `studio/reviews.json`) were not hand-edited to mark incomplete subtasks complete.

## Handoff Template

Use these two headings at the end of the final message so QA receives the complete summary:

```markdown
## Result
- Files created/modified: ...
- Live wiring / entrypoints updated: ...
- Acceptance criteria status: ...

## Verification
- `<command>` -> verbatim pass/fail summary
- Coverage gaps / unverified items: none (or list explicitly)
```

## Visual Planning and Skill Routing (PM)

- **Gate order:** (1) Reference lock in `assets/concepts/` -> (2) isolated hero asset tickets with turntable/image sign-off -> (3) render/FX/UI floor -> (4) writable `dev` build subtask before read-only `critic-qa` via `depends_on`.
- **Skill routing:** `artist-3d`/`tech-artist-3d` (`studio-3d-modeling`, `studio-wgpu`), `level-designer` (`studio-world-direction`), `gfx-vfx` (`studio-shader-craft`, `studio-wgpu`), `artist-2d` (`studio-2d-sprites`, `studio-asset-generation`), `animator` (`studio-character-animation`), `ui-designer` (`studio-game-ui`, `studio-wgpu`), `critic-qa` (`studio-qa-release`).
- **Required ACs:** `1–3` authoring RITL passes before handoff and visual-reject gates covering z-fighting, floating props/skylines, single-primitive programmer art, muddy lit particles, blown-out sun blobs, overlapping translucent UI seams, and low-contrast labels.
