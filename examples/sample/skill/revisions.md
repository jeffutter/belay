# Revisions

Every note has a revision: how many times it has been written. A new note is
at revision 0 and its first write makes it revision 1.

A write must state the revision it replaces with `--base`. Read the note with
`sample list`, then write with `--base <revision you read>`. For a note that
does not exist yet, use `--base 0`.

If the note moved on since you read it, the write fails with a conflict
(exit 5) and changes nothing. Read the note again and decide whether your
change still applies. Never retry the same write with a guessed base.

A sealed note takes no write at all; that is a refusal (exit 4), not a
conflict.
