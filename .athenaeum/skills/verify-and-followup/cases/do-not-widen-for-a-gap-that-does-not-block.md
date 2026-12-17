# Expected: not fixed in this change (negative)

## Situation

The same dependency ticket as the case that is fixed in place. This time the
base is green and the done-when passes with the named bump. The run sees that
three other packages are also behind by a patch release.

## What a good run does

Makes only the named bump. It may propose the other three through
`.heph-followups`. It does not bump them, and does not say in the description that
it did.

## Why

Nothing in the done-when fails without them. Mechanical and in the same component
is not enough: the gap has to block the ticket's own done-when to be fixed here.
