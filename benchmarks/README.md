# AI maintenance benchmarks

Run these benchmarks occasionally, when you want to compare revisions or model profiles. Live measurements require an explicit `--live` flag.

Run from the repository root with Node.js, Git, and tar. Live runs use a signed-in Codex CLI with support for `exec --json` and require cached Cargo dependencies for the editing case. Use `--codex <path-to-codex.exe>` if the CLI is installed outside the default Windows location or PATH.

| Case | Task | Pass condition |
| --- | --- | --- |
| `bulk-paste` | Correct query prefixes in a multiline paste | Only existing request source files change. The injected regression and existing request tests pass. |
| `response-preview` | Trace the received and decompressed preview limits | The answer matches the limit, both functions, the two original-byte modes, and the covering test. |

## Run

```powershell
node --test benchmarks/run.test.mjs
node benchmarks/run.mjs --case response-preview --ref worktree
node benchmarks/run.mjs --case response-preview --ref worktree --model gpt-6-luna --effort high --live
```

The dry run fingerprints the source snapshot. Each live invocation runs one case in a fresh temporary checkout. The CLI has five minutes, with subagents, web search, and memory reads disabled. The runner emits one JSON record and removes the temporary checkout. Authentication and failed checks get distinct statuses. Save the JSON summaries under the ignored `benchmarks/results/` directory.

`--ref` accepts a commit or `worktree`. The default is the reference revision. Worktree snapshots use files in the project paths listed in the runner, including new modules. Use a stable commit for comparisons you want to reproduce later.

## Reproduce the initial comparison

Use both cases with the three profiles below. The original reference used `low` throughout. For a new workflow comparison, select model and effort explicitly from the [routing guide](../docs/maintenance.md#model-routing). To isolate a revision change, keep the model, effort, CLI, case version, and service settings fixed. This matrix uses six live turns.

| Profile | Revision | Model | Effort |
| --- | --- | --- | --- |
| Reference | `b9aa87d7b239457c816a331b7c4e4e6c4df8e832` | `gpt-6-luna` | `low` |
| Refactored | `worktree` or the refactor commit | `gpt-6-luna` | `low` |
| Model comparison | Same refactored revision | `gpt-6.2-sol` | `low` |

```powershell
New-Item -ItemType Directory -Path benchmarks/results -Force | Out-Null
$rotaResults = "benchmarks/results/$(Get-Date -Format 'yyyyMMdd-HHmmss').jsonl"
foreach ($case in 'bulk-paste', 'response-preview') {
    node benchmarks/run.mjs --case $case --model gpt-6-luna --effort low --live | Add-Content -Path $rotaResults -Encoding UTF8
    node benchmarks/run.mjs --case $case --ref worktree --model gpt-6-luna --effort low --live | Add-Content -Path $rotaResults -Encoding UTF8
    node benchmarks/run.mjs --case $case --ref worktree --model gpt-6.2-sol --effort low --live | Add-Content -Path $rotaResults -Encoding UTF8
}
Get-Content $rotaResults | ForEach-Object { $_ | ConvertFrom-Json } |
    Format-Table case, ref, model, status, total_tokens, elapsed_ms
```

## Interpret results

Compare completed, passing runs for each case. Compare Luna across revisions to measure the refactor, then compare the models on the same refactored revision. Inspect cache and duration alongside total tokens. Total tokens add input and output. Cached input and reasoning are already included in those respective counts. Use repeated runs and medians for a more stable comparison. [Codex usage events](https://learn.chatgpt.com/docs/non-interactive-mode#make-output-machine-readable)

See the [initial reference](baseline.md) for measured outcomes. Use the status, failed checks, and command counts to diagnose runs before using their token counts to compare profiles.
