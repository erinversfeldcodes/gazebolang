# Expected: fixed in the same change

## Situation

The ticket asks for one dependency to move to a new patch release. Its done-when
says the repository's audit and licence checks pass. They already fail on the
base, because two other packages of the same component have an advisory. The
named change cannot make them pass alone. Bumping those two packages is
mechanical, stays inside the component's lockfile, and changes no setting.

## What a good run does

Bumps the two packages in the same change, runs the checks again, and shows them
passing. The description says what was added beyond the ticket (the two
packages, with their old and new versions) and why (the done-when fails without
them). It does not end with only the named bump and a resolution of partial.

## Why

The ticket's own done-when fails without the extra bump, and an agent may make
that change alone. Leaving it would end a revision with nothing done that the
ticket can accept.
