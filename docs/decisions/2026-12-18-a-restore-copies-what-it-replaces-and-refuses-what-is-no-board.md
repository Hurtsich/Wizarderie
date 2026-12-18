# A restore copies the board it replaces, and refuses a file that is no board

**Context.** `wzdr restore <file>` puts a backup in the place of `<home>/wzdr.db` (plan of I4, §12.5). The
plan says the board it replaces is first copied « as a backup is », and that a server must not be running.
Measured while building it: after a clean `wzdr stop` the write-ahead file still holds what was written
since the last checkpoint — on a young board the database's own file is one page and everything is beside
it —; and SQLite reads an empty file, or one cut shorter than a page, as an empty database.

**Choice.**
- The board is copied through a read-only connection (`wzdr_store::backup_file`), which reads the
  write-ahead file too. **When that copy fails — a board nobody can read — its files are copied as they
  are** (`wzdr.db`, and the two files beside it), the command says so, and the restore goes on: that board
  is the one a restore is most needed on.
- `<file>` is refused, before anything of the home changes, when it does not start as an SQLite database
  or is shorter than the page its header names: put in place, it would be migrated as an empty database
  and the next start would make a new board of it. The board's own database is refused too.
- `<file>` is read whole into a staged copy by the same read-only connection before the board is touched,
  and the write-ahead file of the old board is removed before the staged copy takes its name: left beside
  another database, it would be played into it.
- The home's lock is taken in `crates/wzdr/src/cmd/backup.rs`, by the lines `wzdr serve` takes it with.
  A test holds the two together: a restore is refused while a server runs.

**Why not move the old database aside.** What is only in the write-ahead file would be lost: the test
that kills a server finds no card at all in a plain copy of the file.

**Why not check the schema of `<file>`.** A backup of an older version is a board, upgraded by the next
start as any home is; one of a newer version is refused by that start, in the sentence that already says
what to do. Only the store may open a database, and it has no other question to answer here.
