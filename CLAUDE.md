@AGENTS.md

# Claude Code only

- `CLAUDE.local.md` imports `AGENTS.local.md`, and git ignores both. `.worktreeinclude` copies them into
  worktrees that Claude Code makes, but not into ones made with `git worktree add`. Check that both arrived.
- Nothing copies them back, and removing a worktree deletes them. Change them in the main checkout, and
  move anything worth keeping out of `scratch/` before you finish.
