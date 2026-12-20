# work: Rebricked Studio specifics

## Where to work

The main folder stays on `main` and may be shared by several sessions: never switch branches there. If it holds changes
you do not recognize, work in a worktree:

```bash
git fetch origin
git worktree add ../rebricked-studio-<id> -b <branch> origin/main
```

To deliver from that worktree, without a PR: `git fetch origin && git rebase origin/main`, check again, then
`git push origin HEAD:main`. The main folder catches up with `git merge --ff-only origin/main`. If git refuses because
of changes in progress, do not force it and report it.

**As soon as the work is on `main`, clean up without asking**: `git worktree remove ../rebricked-studio-<id>` (never
`--force`), then delete the local and remote branch. Work that is paused or not yet on `main` keeps its worktree: say
so in the issue.

## Game files

- Tests that need a game read its install from an environment variable (`POTC_DIR` for LEGO Pirates of the Caribbean),
  and are skipped without it. Never copy a game file into this repository, not even into a test fixture.
- The mod repository (`S:\Git\lego-potc-remaster`) holds the reference tools: `tools/nu20.py`, `level.py`, `terr.py`,
  `led.py`, `dat.py`, `lz2k.py`. Its `tools/re/emu.py` runs the game's own scene reader. Compare output against them,
  byte for byte.
- An in-game check goes through the mod's tools (`tools/dev.sh start`, `tools/game.py`), always muted and never through
  Steam. Load the level and leave it again. Follow the mod's `AGENTS.md` on launching, saves and isolated copies.

## Before closing the issue

1. The checks of `.claude/toolkit.json` pass.
2. If the mod can adopt the change or retire a tool, open an `editor` issue in `Laconiq/lego-potc-rebricked` that links
   this one. If this issue came from the mod (`mod` label), comment on its counterpart.
3. `Closes #<n>` in the commit message, then check that the issue is closed and remove the `in-progress` label.
