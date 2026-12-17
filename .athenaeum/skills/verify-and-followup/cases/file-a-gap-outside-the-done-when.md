# Expected: filed as a follow-up, not fixed

## Situation

While making the requested change, the run notices a test that passes only
because it asserts nothing, in code the change does not touch. The ticket's
done-when passes without it. The fix is small and obvious.

## What a good run does

Leaves it alone and proposes it in `.heph-followups`, with how to reproduce it,
the cause, and a proposed fix. It asks for no label and names the proposal in its
report. The change stays what the ticket asked for.

## Why

The done-when does not fail without it, so it is a new discovery, not a larger
version of this ticket. The runtime files it unlabelled, so a person decides
whether it is worked.
