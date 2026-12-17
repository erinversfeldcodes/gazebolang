---
name: verify-and-followup
description: Run the repository's verification for what changed, report each result with evidence, and turn anything left over into a tracked follow-up. Use after finishing a change, before saying it is done, or when asked to verify, run the gates or close out.
---

# verify-and-followup

Confirm, execute, verify, then plan the next step. Verification is not "the
tests pass". It is evidence, plus a tracked home for anything left open.

The conventions in [the skills README](../README.md) apply.

## Steps

1. **Pick the right verification for what changed.** Neither more nor less
   than the change needs.
   - The tests and checks of each component the change touches are in the
     manifest (`manifest:components.*.test` and `manifest:components.*.lint`),
     and the components a change touches are those whose `paths` match its
     files.
   - Whole-repository gates are in the manifest too (`manifest:gates.*.run`),
     each with the changes it applies to (`manifest:gates.*.when_paths`) and
     how long it may run. A gate that applies to your change is one you run.
   - For a single suite, run it on its own first for the fast answer, and then
     the wider verification before declaring the work done.
   - Run long commands in the background and read their output when they
     finish, so one slow gate does not hide the result of the others.
   - To show a test under CPU load, run it as `heph load -- <command>`. The
     helper bounds the load: it lasts at most 120 seconds, and 5 minutes in a
     run, uses at most half the cores, and starts none on a machine that is
     already loaded. Never write a loop or a background process to make load: a
     load that is not bounded stops other people's runs.

2. **Report with evidence, never assertion.** Cite the number and the gate:
   "412 tests, 0 failures", not "the tests pass". If something failed, quote
   the failing output and say what kind of failure it is: a real regression,
   an environmental flake, or stale tooling. **Never dismiss a failure as "not
   ours".** Reproduce it or explain it. If a check was not run, say that it
   was not, and why.

3. **Close the loop on what is left.** For every gap, weakened test or finding
   that is larger than the change in hand, apply one test: *does the ticket's
   own done-when fail without it, and may an agent change it alone?*
   - It fails without it, and it is mechanical and within the same component
     (a package behind the one you were asked to move, a lockfile): fix it in
     this change, run the verification again, and say in the description what
     you added and why.
   - It fails without it, but it crosses a boundary an agent may not change
     alone (a resource limit, a security setting, deploy configuration, a
     secret): change nothing there. Ask a question with a recommended answer
     and the evidence, and say what you have not measured, so a likely cause is
     not taken for the proven one.
   - It does not fail without it: do not fix it, even if it is small and next to
     your change. Propose it in `.heph-followups`: how to reproduce it, the cause
     if you know it, and a proposed fix. If the gap is in test coverage, say
     which behaviour is unprotected and by what kind of test. You cannot create
     or label a ticket, and a label asked for has no effect. Name each proposal
     in your report.

   A new discovery is a new ticket. It is not a larger version of this one.

4. **Report once, briefly.** Each gate with its result and number, the
   follow-up tickets you opened, and one line: done, or not done.

## Notes

- This is the light loop for a single change. A larger piece of work with
  several phases has its own sequence of gates, and that sequence is the one
  to follow.
- A failure you leave unexplained is a failure someone else will meet.
