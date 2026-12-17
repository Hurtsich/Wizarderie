-- A project says more of itself: one line, a status, the version of its specification (plan I3 §6.1,
-- measured Q1). `repo` keeps its UNIQUE: a repository is one project's.
ALTER TABLE projects ADD COLUMN description  TEXT NOT NULL DEFAULT '';
ALTER TABLE projects ADD COLUMN status       TEXT NOT NULL DEFAULT 'active'
  CHECK (status IN ('scoping','active','done'));
ALTER TABLE projects ADD COLUMN spec_version INTEGER NOT NULL DEFAULT 0;

CREATE TABLE project_links (                      -- « from builds on to »
  from_id    INTEGER NOT NULL REFERENCES projects(id),
  to_id      INTEGER NOT NULL REFERENCES projects(id),
  created_by TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  PRIMARY KEY (from_id, to_id),
  CHECK (from_id <> to_id)
) WITHOUT ROWID;
