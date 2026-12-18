# The innermost repository names the project of the current folder

**Context.** A command that names no project takes the one whose repository holds the current folder, and
refuses when that project is archived. A repository may sit inside another's folder, so two projects can hold
the same folder, one of them archived.

**Choice.** The repository with the longest path wins, among every project's own repository and repositories
more — as for the repository a card gets. The command line asks each project for its repositories before it
answers.

**Why not the first match, own repositories first.** An archived project whose folder holds an active one
would then refuse in the active one's folder.
