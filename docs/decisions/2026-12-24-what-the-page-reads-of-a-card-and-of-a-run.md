# What the page reads of a card and of a run

**Context.** A card was validated without seeing what it changed, a run's log was the harness's own JSON, and a
card at work said only since when.

**A merge records where the main branch was.** `card.merged` holds `base` beside `sha`: the card's branch and its
commits go with the merge, and `base..sha` in the user's repository is what stays. The alternatives lost something:
keeping the branch fills the repository with them, storing the diff copies the project into the board's database. A
merge recorded by an earlier version has no `base`: its last commit alone is shown, and the page says so. A pull
request is merged by its forge, which makes a merge commit, one commit of all, or as many as there were: the first two
are told by their first parent, the last by the subjects, which it keeps, compared with the branch before it goes.

**A change is read when it is asked, by parts.** The list first, then the lines of one file when it is unfolded. The
server finds the two commits again each time and takes none from a request, since they are arguments of git; the page
keeps a file's lines as long as the list names the same two commits, and asks again when the branch moved. Everything
is bounded at the source (50 commits, 300 files, 10 000 lines, a time and a size on git's output), and the page draws
300 lines at a time. A list that scrolls virtually would have been a new dependency for a file few people read to its
end.

**Adapters give steps, not sentences.** `SessionEvent::Step` replaces `Activity(String)`, a text of 120 characters in
each harness's words. A step is what the page can put in the user's language; the live line and the thread are drawn
from the same ones. A tool an adapter does not know is named, never guessed.

**The thread is read again from the log, never stored.** The log was already there and is the only record: an adapter
that learns a new line makes yesterday's runs readable too. What it costs is one reading of the file, bounded.

**What a run is doing is in no event.** It changes several times a second and is worth nothing a minute later: the
journal is for what lasts. It stays in the server's memory and a page that shows a run at work asks for it every two
seconds. An agent's token reads neither, like the run's log: they tell of other cards and other projects.

**A recorded session of each harness is kept in the tests**, cleaned of every name and path, with the thread it gives:
an invented line proves the parser, not that a person can read the result.
