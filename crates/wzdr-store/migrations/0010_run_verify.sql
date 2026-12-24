-- The project's check that failed a merge, as facts the page says in its own language: the command,
-- its exit code and the end of its output (plan §9.4). NULL for every other end of a run.
ALTER TABLE runs ADD COLUMN verify TEXT;
