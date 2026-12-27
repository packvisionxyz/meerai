# Agent Skills

A portable bundle of five role skills for coding agents. The skills are repository-agnostic: each one
reads a per-repository profile instead of hardcoding paths, commands, or rules.

```
.agents/
├── README.md
├── CHANGELOG.md
├── skills/
│   ├── investigate/  investigate code, patterns, and rules
│   ├── implement/    implement in any layer
│   ├── deliver/      CI/CD and infrastructure-as-code
│   ├── specify/      brainstorm and write requirements
│   └── review/       review a PR, a change, or a document
├── templates/
│   └── repo-profile.md
└── repo/
    ├── profile.md   ← this repository's facts
    ├── patterns.md
    └── infra.md
```

`repo/` is repository knowledge, not part of the published skill bundle.

`orchestrate` is no longer in this bundle. meerai ships it as a built-in skill
with a plan, act, observe, adjust loop. The portable body lives at
`meerai-skills/skills/orchestrate/SKILL.md` in the meerai workspace; copy it into
any Agent Skills directory if you want it outside meerai. Keeping a project copy
here would shadow the built-in in this repository and hide drift.

## How it works

Every skill boots by reading `.agents/repo/profile.md` at the project root. The profile declares:

- layout and entry points
- commands (bootstrap, test, lint, format, codegen, deploy)
- invariants
- canonical patterns
- generated and vendored paths
- verification matrix
- documentation conventions
- infrastructure and deploy topology
- domain, personas, and entitlement gating
- frozen decisions
- recon pointers

Skills cite sections by number. If the profile is missing, they fall back to discovering the same facts
from `AGENTS.md`, `README.md`, manifests, and CI.

## Install

### meerai

Project: copy `skills/` to `<repo>/.agents/skills/`, and the role definitions to
`<repo>/.meerai/agents/`. meerai scans `.meerai`, then `.agents`, then `.claude`.

### OpenCode

Project: copy `skills/` to `<repo>/.agents/skills/`.
Global: copy `skills/` to `~/.agents/skills/`.

OpenCode discovers `.agents/skills` and `~/.agents/skills`.

### Claude Code

Claude Code reads `.claude/skills/`. Either copy the bundle there, or symlink it:

```bash
ln -s ../.agents/skills .claude/skills
```

Global: `~/.claude/skills/`.

### Other agents

Any tool that implements the Agent Skills standard reads a skills directory containing
`<skill>/SKILL.md`. Copy or symlink `skills/` into the directory that tool documents. The skill bodies
avoid tool-specific frontmatter and tool-specific tool names.

### Set up a repository

```bash
mkdir -p .agents/repo
cp <bundle>/templates/repo-profile.md .agents/repo/profile.md
# fill it in
```

Add the role definitions from [Subagents](#subagents) under `.meerai/agents/` at the project root.

Minimum viable profile: sections 2 (layout), 3 (commands), 4 (invariants), 7 (verification). Mark the
rest `Unknown` rather than guessing.

## The skills

| ID | Use when |
| :--- | :--- |
| `investigate` | Locating code, tracing a flow, finding the canonical pattern, deciding which rule applies |
| `implement` | Writing a feature, fix, endpoint, migration, command, route, query, or component |
| `deliver` | Changing pipelines, reusable workflow components, IaC, environments, secrets, domains, releases |
| `specify` | Brainstorming an idea or writing a requirement/initiative document |
| `review` | Reviewing a pull request, a local change, or a document against the code and rules |

## Subagents

Skills delegate when the harness supports it and stay runnable inline when it does not.

Role definitions are repo-native, not part of the portable skill body. Install them in the harness
agent directory that meerai scans, `.meerai/agents/` at the project root:

| Definition | Used by |
| :--- | :--- |
| `.meerai/agents/search.md` | fast read-only lookup, budgeted |
| `.meerai/agents/recon.md` | read-only reconnaissance |
| `.meerai/agents/implementer.md` | one implementation workstream |
| `.meerai/agents/verifier.md` | post-write verification |
| `.meerai/agents/infra-implementer.md` | one IaC/pipeline workstream |
| `.meerai/agents/infra-reviewer.md` | read-only infra review |

Each definition declares `mode: subagent` so it is selectable by `subagent-run` and not by
`--agent`, plus `permissions` that tighten its policy. Map roles to the harness's agent ids when it
has subagents; if it has none, run the same steps inline. Never delegate commits, pushes, deploys,
secret rotation, or destructive git operations.

| Harness | Recon | Implement |
| :--- | :--- | :--- |
| meerai | `recon` / `search` | `implementer` |
| OpenCode | `recon` / `search` | `implementer` |
| Claude Code | Explore agent | general-purpose agent |
| No subagents | inline | inline |

## Authoring a skill

- Directory name is the skill ID; use lowercase kebab-case.
- `SKILL.md` frontmatter (for workspace skills): `name`, `description`, optional `compatibility`, `metadata`. Avoid tool-specific fields so the bundle stays portable. Built-in `include_str!` skills (`crates/meerai-skills/skills/`, `crates/meerai-studio/skills/`) omit frontmatter and start directly at `# <Title>`.
- Keep `description` concise and routing-only: what the skill covers, when it triggers, and a pointer away from near-neighbor skills.
- Keep `SKILL.md` focused (`<= 500` lines) with uniform section headings (`## Boot`, numbered steps, `## Delegation`, `## Done when` / `## Verification`, `## Stop and ask`, `## References`). Put lookup tables and examples in linked reference files (`references/` for workspace skills; flat sibling `.md` files for built-in Studio skills because `skill-load` rejects `/` in `file`).
- Write in plain active voice: no filler, no wordiness, no all-caps emphasis boosters, no re-check rituals, and no reasoning scaffolds. Act and report within trust boundaries instead of adding unnecessary approval gates.
- Separate evidence labels (**Observed / Fact**, **Traced**, **Inferred**, **Untested / Open**), and wrap third-party or fetched text in `<dataSource:<name>>` tags when passing it to subagents.
- Paths inside a skill are relative to the directory containing `SKILL.md`.
- The repository contract is always `.agents/repo/profile.md` at the project root. Do not hardcode where the bundle is installed.
- Keep repository-specific paths, commands, and rules in `.agents/repo/`, not inside portable skill bodies.

## Publishing checklist

- [x] License: MIT — `LICENSE` at the bundle root, `license: MIT` in every `SKILL.md`.
- [ ] Remove or replace `.agents/repo/` with the template; it contains private repository knowledge.
- [ ] Verify no secrets, internal hostnames, customer names, or private URLs remain.
- [ ] Bump `metadata.version` in changed skills.
- [ ] Add a changelog entry.
- [ ] Validate frontmatter parses and each skill loads by ID.
- [ ] Confirm the bundle works against a fresh repository with only the template profile.
- [ ] Add install instructions for each supported tool.

## Compatibility notes

- Frontmatter uses only fields from the Agent Skills standard: `name`, `description`, `compatibility`,
  `metadata`.
- Delegation is described in prose, not tied to a named tool, so it degrades to inline execution.
- The repository profile is a plain Markdown contract; no tool reads it automatically.
