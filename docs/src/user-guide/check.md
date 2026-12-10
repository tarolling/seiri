# Checking Changes

`seiri check` compares a project's graph with a baseline [JSON report](exports.md#json-report) and prints what changed. With failure rules, it exits with an error when the structure gets worse, so it can guard pull requests in CI.

## Workflow

1. Save a baseline from a known-good state, for example the main branch:

   ```sh
   seiri export baseline.json --path .
   ```

2. Later, compare the working tree with it:

   ```sh
   seiri check --baseline baseline.json --path . --fail-on-new-cycles
   ```

The baseline can live anywhere: commit it to the repository, or produce it in CI from the base branch before checking the pull request.

## What is reported

```text
Imports: 1 added, 0 removed
  + pkg/text.py -> pkg/helpers.py
New cycles: 1
  pkg/helpers.py, pkg/text.py
Louvain modularity: 0.3000 -> 0.3194 (+0.0194)
Directory modularity: 0.2200 -> 0.3194 (+0.0994)

Check failed:
  1 new import cycle(s)
```

- **Files** and **Imports** that were added or removed.
- **New cycles**: groups of files that import each other and are not contained in any cycle of the baseline. A cycle that gained a file counts as new; one that shrank does not.
- **Louvain modularity** and **Directory modularity**, before and after. See [Graph Analysis](analysis.md).
- **Betweenness rises**: files whose betweenness centrality grew by at least `--betweenness-threshold` (default 0.1), largest rise first. These are files that are becoming chokepoints.

## Options

| Option | Description |
| --- | --- |
| `--baseline <FILE>` | The JSON report to compare against. Required. |
| `--fail-on-new-cycles` | Fail when there is a new cycle. |
| `--max-modularity-drop <AMOUNT>` | Fail when Louvain modularity drops by more than `AMOUNT`. |
| `--max-directory-modularity-drop <AMOUNT>` | Fail when directory modularity drops by more than `AMOUNT`. |
| `--betweenness-threshold <AMOUNT>` | Smallest betweenness rise to list (default 0.1). Reporting only; it never fails the check. |

`--path`, `--verbose`, and `--no-gitignore` work as for every command; see [Command-Line Usage](usage.md). With no failure options, `check` only reports and always succeeds.

## Exit codes

| Code | Meaning |
| --- | --- |
| 0 | No failure rule was broken. |
| 1 | At least one failure rule was broken. |
| 2 | The check could not run, for example because the baseline is missing or was written by an incompatible version of seiri. |

A baseline must have the same `schema_version` as the running seiri writes. After an upgrade that changes it, export the baseline again.
