# What holds a pull request costs the card nothing

**Context.** A local merge sends a card back to its author, or holds it after two failures of the machine. A
pull request depends on things no author can mend: the network, the forge, a remote, a main branch with
commits not pushed, files of the user's in the way.

**Choice.** All of these end the run `forge_unavailable`, `stopped` and not counted, or start no run when
they can be read without the network. The card is tried again every five minutes and says
`project_not_ready` with the reason. This includes a main branch ahead of `origin` found only by the fetch,
where a local merge would say `main_moved`, and files in the way, where it would say `workspace`: both are
counted, and two tries would hold a card for what the user puts right in a minute. A push that the forge
refuses is the exception (`workspace`): trying again for ever would not change the answer.

A round that reads the open pull requests stops at the first that does not answer, so that a forge that is
away costs one wait and not one a card; the cards that did not answer are read last at the next round, so that
one bad address does not hide the others.
