-- Every version of a project's specification, whole (plan I3 §6.2). The current text is the row whose
-- `version` is `projects.spec_version`: no text is kept twice.
CREATE TABLE project_specs (
  project_id INTEGER NOT NULL REFERENCES projects(id),
  version    INTEGER NOT NULL CHECK (version >= 1),
  text       TEXT NOT NULL,
  note       TEXT NOT NULL DEFAULT '',
  author     TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  PRIMARY KEY (project_id, version)
);
