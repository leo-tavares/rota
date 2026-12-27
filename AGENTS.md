# Rota

Keep responses concise and direct. Read the [project guide](outputs/AGENTS.md) before working on the client or its tests.

## Project agents

The project defines six optional Codex agents in `.codex/agents/`. Delegate only when the task benefits from the relevant role. The primary agent coordinates the work and reviews the final result.

- `product_owner` clarifies requirements and acceptance criteria.
- `architect` evaluates architecture, compatibility, and security.
- `senior_developer` handles complex implementation and technical review.
- `developer` implements scoped features and fixes.
- `junior_developer` handles focused changes, tests, and documentation.
- `ui_ux` implements and validates interface improvements with the impeccable skill.

Assign one editor per file at a time. Parallelize independent research or review and integrate overlapping edits sequentially. Agents inherit the session's permissions.

Keep token use proportional to the task. Assign agents only when they provide a distinct benefit, give each a focused objective and file scope, and avoid overlapping work. Read relevant sections rather than entire files when possible. Return concise findings, changed files, verification results, and unresolved issues. Maintain the level of review and testing the change requires.
