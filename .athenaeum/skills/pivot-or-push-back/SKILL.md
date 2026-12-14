---
name: pivot-or-push-back
description: When a ticket states a cause that nobody measured, or the evidence you meet contradicts what the ticket says, measure first, then either change your approach to the same outcome or end blocked with the finding and what you would need. Use when a ticket says its cause is a candidate or a guess, when a change you made did not move the figure the ticket is about, when a revision is handed a figure that did not move, or when you cannot run what you need to measure in your container.
---

# pivot-or-push-back

A ticket is a change to make, and making a change risks meeting a problem the
ticket did not know about. The ticket's description is a hypothesis written
before anyone looked. It is not obeyed against the evidence. Doing exactly
what it says when the evidence says it will not work produces a change that
looks finished and is not.

The conventions in [the skills README](../README.md) apply.

## When this applies

- The ticket names a cause and says it was not measured ("a candidate cause",
  "probably", "I think").
- Evidence you gathered contradicts the ticket: the figure it blames is small
  next to the one it wants moved, the code path it names is not reached, the
  failure it describes does not happen.
- You changed something and the figure the ticket is about did not move, or
  the run was handed a result that says it did not.
- A figure moved by an amount you cannot tell from the noise it has when
  nothing changes.

## Steps

1. **State the aim apart from the means.** The aim is the outcome the ticket
   wants (a check passes, a figure falls below a limit, an error stops). The
   means is what the ticket proposes. Write both down. The aim is what you are
   held to; the means is a suggestion.

2. **Measure before you change anything more.** Read the figure the aim is
   about, where the ticket says it is read from. Then measure the thing the
   ticket blames, on its own, in the same units. If the blamed part is a small
   fraction of the whole, the ticket's cause is not the cause. Measure twice
   without a change to see the noise, so that a difference can be told from it.

3. **Choose one of three, and say which, from the figures.**
   - **Carry on.** The measurement supports the ticket. Make the change.
   - **Change the approach to the same outcome.** The measurement points
     elsewhere, and what it points at is within what you may change and can
     measure here. Make that change instead.
   - **Push back.** The cause is not in anything you may change or can measure
     here, or the aim cannot be met. End blocked (see below).

4. **Say it where it will be read.** If you changed the approach, the pull
   request's description says so: what the ticket proposed, what you measured
   (the figures and how you got them), what you did instead, and why it serves
   the same outcome. A reader who finds a different change from the one the
   ticket described must find the reason in the same place. Do not carry a
   bound, a limit or a workaround over from an earlier attempt without a
   measurement that says it helps.

5. **Two changes of approach without the figure moving is the limit.** Stop
   after the second. Do not make a third change of the same kind. End blocked
   with the figures. Where the run was handed an aim result (the figure
   before, the figure after and the verdict), quote it. A change whose effect
   is a small fraction of an unexplained remainder is not the fix, however
   correct it is.

## Ending blocked

A run that cannot do the task says so. It does not end having changed
something close to the ticket. Write `blocked: ` and the reason to the
resolution file the run's instructions name. The reason is one short
paragraph holding:

- **The finding**: what you measured, with the numbers and the command that
  gave them. Quote an error exactly.
- **Why that stops the task**: which part of the ticket's premise it
  contradicts, or which part of the aim is out of reach.
- **What you would need**: the exact thing that would let it continue (a
  service, a credential, a bigger machine, a measurement only the deployed
  system can give, a decision), and who would have it.

A run that ends blocked is not a failure. A run that ends with a change that
does not serve the aim, or a failure that does not say why, leaves the next
reader to find all of this again.

## An investigation you cannot do here

Some measurements need what your container does not have: the deployed
system, production data, a larger machine. Do not guess and do not skip it.
Propose the investigation as a follow-up through the channel the run's
instructions name (the follow-ups file the runtime reads): how to run the
measurement, what you expect to learn from it, and what you already
measured. You propose and never create or label a ticket; a person reviews
the proposal before anything starts. If the task cannot go on without it,
also end blocked and say what you proposed in the reason.

## What not to do

- Do not add a bound, a cap or a limit because the ticket asks for one when
  you have not shown that the thing it bounds is the cause.
- Do not treat a change that is correct, reviewed and passing as evidence that
  it served the aim. Only the figure the aim names is.
- Do not end failed when the honest finding is "the cause is not in what I can
  change or measure here". That is blocked, with the figures.
- Do not stretch the ticket to make your change fit it, and do not rewrite the
  aim to match what you did.
