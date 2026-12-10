CREATE TABLE deliverables (               -- one row per file delivered; the files are under <home>/projects
  id           INTEGER PRIMARY KEY,
  project_id   INTEGER NOT NULL REFERENCES projects(id),
  domain       TEXT NOT NULL,                    -- [a-z0-9-]
  element      TEXT NOT NULL,                    -- [a-z0-9-]
  file         TEXT NOT NULL,                    -- a name, without a separator
  card_id      INTEGER NOT NULL REFERENCES cards(id),
  run_id       INTEGER REFERENCES runs(id),      -- NULL: delivered by the user or the lead
  what         TEXT,
  delivered_by TEXT NOT NULL,
  delivered_at INTEGER NOT NULL,
  replaced_at  INTEGER                           -- NULL: the current one
);
CREATE UNIQUE INDEX one_current_deliverable
  ON deliverables(project_id, domain, element, file) WHERE replaced_at IS NULL;
