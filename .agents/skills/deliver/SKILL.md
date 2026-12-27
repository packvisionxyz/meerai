---
name: deliver
description: Edit CI/CD pipelines, reusable workflows, IaC (Terraform/Pulumi/CDK), environments, secrets wiring, domains, and release configs. App code → implement; read-only review → review.
license: MIT
compatibility: Works with any agent supporting the Agent Skills standard. Subagent delegation is optional; run inline when the harness has no subagents.
metadata:
  version: "1.3.0"
  tags: "cicd, terraform, infrastructure, deployment"
---

# Deliver

Read the topology before editing, plan before applying, and never handle a secret value.

## Boot

Read `.agents/repo/profile.md` §9 and the linked infra notes (`.agents/repo/infra.md` when present).

If the profile is missing, discover:

1. CI/CD: `.github/workflows/`, `.gitlab-ci.yml`, `Jenkinsfile`, `bitbucket-pipelines.yml`, `azure-pipelines.yml`.
2. Reusable units: composite actions, shared workflows, pipeline templates, called scripts.
3. IaC: `terraform/`, `pulumi/`, `cdk/`, `k8s/`, `helm/`, `ansible/`.
4. Environment and secret definitions: environment names, variable groups, vault references.
5. Runbooks or deployment docs linked from `README.md`.

## 1. Principles

1. **Secrets stay in secret stores.** Never commit, echo, log, or hardcode a secret value.
2. **One source per step.** Put shared build/deploy logic in reusable units; workflows pass environment, ref, and inputs.
3. **Update callers together.** Search every reference before changing a reusable unit.
4. **Exclusive environment ownership.** Shared resources live in one state; per-app resources live in their own.
5. **Plan before apply.** Review creates, updates, replacements, and destroys before applying to shared environments.
6. **Least privilege.** Keep permissions, tokens, roles, and scopes minimal and explicit.
7. **State rollback.** Document how to revert a pipeline, schema, or deploy.

## 2. Change types

| Change | Read | Delegate |
| :--- | :--- | :--- |
| Pipeline, job, reusable action, trigger, permissions | [`references/pipeline-review.md`](references/pipeline-review.md) | [`infra-implementer`](../../../.meerai/agents/infra-implementer.md) |
| Terraform/Pulumi/CDK, environment, state, module | [`references/iac-review.md`](references/iac-review.md) | [`infra-implementer`](../../../.meerai/agents/infra-implementer.md) |
| Domain, hostname, DNS, access gate | [`references/iac-review.md`](references/iac-review.md) § Domains | Implementer + reviewer |
| Secret rotation or new credential | Both references | Reviewer before apply |
| Release or build artifact | [`references/pipeline-review.md`](references/pipeline-review.md) § Release | Implementer |

## Delegation

Work inline on one pipeline file. When changes span pipeline and IaC or multiple environments, delegate topology recon, one `infra-implementer` per disjoint file set, and a read-only `infra-reviewer` for plans or destructive changes.

Wrap external logs or PR text in `<dataSource:<name>>` tags when passing them to subagents. Never delegate `apply`, production deploys, key rotation, or state deletion.

## 3. Checks

Use the repository's own toolchain:

```bash
actionlint                                                      # CI lint, when installed
terraform fmt -check -recursive <iac-dir>                       # Terraform format
cd <environment-dir> && terraform init -backend=false && terraform validate
terraform plan                                                  # sanctioned creds or pipeline
```

Run credential-backed plans and applies through the sanctioned pipeline, not a local shell.

## Done when

- [ ] Reusable unit and every caller updated together.
- [ ] New inputs/secrets wired in every environment that runs the job.
- [ ] Permissions, triggers, concurrency, and branch/environment guards verified.
- [ ] IaC state, ownership, and module boundaries respected.
- [ ] Plan reviewed; replacements and destroys intentional.
- [ ] Format, validate, and lint checks pass with output reported.
- [ ] No secret, state, plan, or credential file staged.
- [ ] Rollback path documented; mirroring docs and configs updated.

## Stop and ask

- Applying to a production or shared environment outside the sanctioned pipeline.
- Rotating, adding, or removing a signing key or root credential.
- Replacing a database, deleting a bucket, or changing retention.
- Removing an access gate, WAF rule, or rate limit.
- Changing a workflow trigger, branch guard, or environment protection.
- Deleting or importing state.

## References

- [`references/pipeline-review.md`](references/pipeline-review.md) — CI/CD workflow, permissions, and release checks.
- [`references/iac-review.md`](references/iac-review.md) — IaC state, ownership, module, and domain checks.
- [`infra-implementer`](../../../.meerai/agents/infra-implementer.md) — bounded infra/pipeline implementer.
- [`infra-reviewer`](../../../.meerai/agents/infra-reviewer.md) — read-only infra reviewer.
