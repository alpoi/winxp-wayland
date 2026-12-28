---
name: next
description: Pick up, do and record a task from this repo's plan (PLAN.md, plan/). Use when the user asks for the next thing, names a task or something the plan covers, or asks to add, reorder or record work.
argument-hint: "[task]"
---

# Work on the plan

PLAN.md has the queue and the format ("How `plan/` is written"). One task a session.

## 1. Pick

1. Run `git status` and `tools/plan`. Take the task the user named, or else the first one. Finish uncommitted work on an earlier task first.
2. Run `tools/plan show TASK`. If it needs a task that isn't done, say so and take that one.
3. Put all its **ask** items to the user at once, before starting. Record each answer: the item becomes a **build** or **fix**, or goes under Accepted with "the user's choice" as its reason.
4. If it's more than a session's work, split it in the plan first, then take the first part.
5. Say in one line which task you're on.

## 2. Do

1. **check** items first, where they decide what to build. Put XP in the state, with a scene in `tools/scenes/` for each new one.
2. Then **build** and **fix**: numbers first (`ctl tree`, `xp.sh probe`), then pixels (`tools/compare`), as CLAUDE.md says.
3. Before calling it done, rerun the area's scenes that the change could touch.

## 3. Record

Update the plan as each item is settled, not at the end: a session can stop at any time.

| What happened | In `plan/AREA.md` |
|---|---|
| Built or fixed, and compared with XP | Delete the item |
| Checked, and it matches | Delete the item; keep a scene of it |
| Checked, and it differs | Make it a **fix**, or Accepted with its size and reason |
| Fixed, but a difference is left | Delete the item, and add what's left, however small, as a **fix** or under Accepted |
| Found something else | Add it to the task it would be done with, in any area; don't do it now |
| Couldn't be checked | Leave the item, and say on it what stopped you |

- **Accepted** is for limits, accidents of XP's and rounding, never for "not now": that's a **fix**.
- A task without items is done: delete its section, its line in PLAN.md's queue, and other tasks' `Needs:` on it.
- A new task takes a `###` section and a line in the queue, by what the user would notice first. Tell the user where you put it. Otherwise only the user reorders the queue.
- Update the area's "Works" line when something new works, and Decisions and Risks when they change. How it works and what was measured go in the code's comments, not the plan.

## 4. Finish

1. `tools/plan check`, `nix develop -c cargo test` if the shell changed, and `nix flake check`.
2. Report briefly: what's done, what was found, and the queue's next task. Don't start it. Commit only when asked, the plan's changes with the code's.
