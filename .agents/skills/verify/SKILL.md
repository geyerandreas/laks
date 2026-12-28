---
name: verify
description: Use after making code or configuration changes to select and run the repository's relevant tests and quality checks, inspect their results, and report verified outcomes accurately.
---
# Verify changes

Use this skill after implementing a change and before reporting it complete. Verification must test the actual change, not just confirm that a command starts or that the code builds.

## Workflow

1. Read the applicable repository and project-specific instructions. Inspect `git status` and the complete diff so you know which behavior and files need verification. Preserve pre-existing user changes.
2. Find the repository's CI workflows and existing test conventions. Prefer the narrowest relevant tests first, then run the required project checks for the affected areas. Do not invent commands; use the project scripts and CI configuration.
3. Run checks in the right working directory and with the required package manager. Do not install dependencies unless a manifest changed or a required tool is missing.
4. If a check fails, inspect the failure and determine whether it is caused by the change. Fix issues caused by the change and rerun the affected check. Do not hide failures, weaken checks, or claim unrelated baseline failures were caused by this change.
5. Before finishing, confirm the diff contains only intended changes. Report the checks actually run and their outcomes; name any important checks not run and why. Never claim a test or check passed unless its result confirms success.

## This repository

Use the Rust CI checks from the repository root:

```bash
cargo build --workspace --locked
cargo test --workspace --locked
```

Run UI commands from `ui/`, using Bun:

```bash
bun run lint
bun run typecheck
bun run test:unit
```

The UI CI workflow also runs:

```bash
bun run build
bun run format:check
```

For documentation changes, run the checks from `docs/`:

```bash
bun run build
bun run lint
bun run format:check
```

Docs CI additionally runs `rumdl` with `.rumdl.toml`; if its CI action is not available locally, report that check as not run rather than substituting an unverified command.

Choose checks based on the changed files, and include all applicable required checks before declaring the work complete. For changes spanning multiple areas, verify each affected area. For workflow dependency changes, follow the `gh-actions-lock` skill and verify the lockfile as appropriate.
