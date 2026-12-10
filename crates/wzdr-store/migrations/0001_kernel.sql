CREATE TABLE projects (
  id          INTEGER PRIMARY KEY,
  slug        TEXT NOT NULL UNIQUE,              -- [a-z0-9-], immutable
  name        TEXT NOT NULL,
  repo        TEXT NOT NULL UNIQUE,              -- absolute path of the repository's main checkout
  main_branch TEXT NOT NULL DEFAULT 'main',
  verify_cmd  TEXT,                              -- the merge queue's check command; NULL: none
  created_at  INTEGER NOT NULL,
  archived_at INTEGER
);

CREATE TABLE roles (
  name          TEXT PRIMARY KEY,                -- [a-z0-9-]; `user`, `lead`, `system` are refused
  duty          TEXT NOT NULL CHECK (duty IN ('work','review')),
  harness       TEXT NOT NULL,                   -- an adapter id: 'claude-code'
  model         TEXT,
  effort        TEXT,
  prompt        TEXT NOT NULL DEFAULT '',        -- the role's own prompt
  skills        TEXT NOT NULL DEFAULT '[]',      -- JSON list of skill names
  max_instances INTEGER NOT NULL DEFAULT 1 CHECK (max_instances >= 1),
  network       TEXT NOT NULL DEFAULT 'host'     CHECK (network IN ('host','none')),
  sandbox       TEXT NOT NULL DEFAULT 'enforced' CHECK (sandbox IN ('enforced','off')),
  builtin       INTEGER NOT NULL DEFAULT 0,
  active        INTEGER NOT NULL DEFAULT 1,
  updated_at    INTEGER NOT NULL
);

CREATE TABLE cards (
  id          INTEGER PRIMARY KEY,
  project_id  INTEGER NOT NULL REFERENCES projects(id),
  parent_id   INTEGER REFERENCES cards(id),      -- same project, no cycle
  title       TEXT NOT NULL,
  description TEXT NOT NULL DEFAULT '',
  status      TEXT NOT NULL CHECK (status IN ('backlog','todo','in_progress','review','done')),
  position    REAL NOT NULL,
  priority    TEXT NOT NULL DEFAULT 'medium' CHECK (priority IN ('low','medium','high','urgent')),
  assignee    TEXT,                              -- a work role, 'user' or 'lead'
  reviewer    TEXT,                              -- a review role, 'user' or 'lead'; NULL: the dispatcher picks
  review_state     TEXT CHECK (review_state IN ('approved','changes_requested')),
  reviewed_by      TEXT,                         -- actor label of the verdict in force
  reviewed_harness TEXT,                         -- its harness; NULL for a human or the lead
  approved_sha     TEXT,                         -- tip of the card's branch when it was approved
  validated_by  TEXT,
  validated_at  INTEGER,
  validated_sha TEXT,                            -- tip of the branch when it was validated: what the merge accepts
  delegated     INTEGER NOT NULL DEFAULT 0,      -- validated by the lead, by delegation
  returned_cause TEXT,                           -- the merge queue sent the card back: its EndCause
  frozen_at            INTEGER,
  frozen_by            TEXT,
  frozen_reason        TEXT,
  frozen_until_cards   TEXT,                     -- JSON list of card ids; NULL: none
  frozen_until_request INTEGER REFERENCES requests(id),
  proposal    TEXT CHECK (proposal IN ('open','accepted','dismissed')),  -- NULL: not a proposal
  entry_seq   INTEGER NOT NULL DEFAULT 0,        -- +1 each time the card asks for a run again (§8.2)
  entered_at  INTEGER NOT NULL,                  -- when entry_seq last changed
  rework_rounds INTEGER NOT NULL DEFAULT 0,      -- « changes » received since the last relaunch
  merged_sha  TEXT,                              -- main's commit after the merge; '' when there was nothing to merge
  merged_at   INTEGER,
  created_by  TEXT NOT NULL,
  created_at  INTEGER NOT NULL,
  updated_at  INTEGER NOT NULL,
  archived_at INTEGER
);
CREATE INDEX cards_by_column ON cards(project_id, status, position) WHERE archived_at IS NULL;

CREATE TABLE comments (
  id         INTEGER PRIMARY KEY,
  card_id    INTEGER NOT NULL REFERENCES cards(id),
  author     TEXT NOT NULL,
  run_id     INTEGER REFERENCES runs(id),
  body       TEXT NOT NULL,
  created_at INTEGER NOT NULL
);
CREATE INDEX comments_by_card ON comments(card_id, id);

CREATE TABLE requests (                          -- what somebody waits for from the user
  id           INTEGER PRIMARY KEY,
  card_id      INTEGER NOT NULL REFERENCES cards(id),
  kind         TEXT NOT NULL CHECK (kind IN ('decision','trial','validation')),
  text         TEXT NOT NULL,
  options      TEXT NOT NULL DEFAULT '[]',       -- JSON list of labels; a decision has 2 to 5
  asked_by     TEXT NOT NULL,
  run_id       INTEGER REFERENCES runs(id),
  asked_at     INTEGER NOT NULL,
  answer       TEXT,                             -- JSON {options:[index…], text}; NULL: open or withdrawn
  answered_by  TEXT,
  answered_at  INTEGER,
  withdrawn_at INTEGER
);
CREATE INDEX requests_open ON requests(card_id) WHERE answered_at IS NULL AND withdrawn_at IS NULL;

CREATE TABLE runs (
  id           INTEGER PRIMARY KEY,
  card_id      INTEGER NOT NULL REFERENCES cards(id),
  kind         TEXT NOT NULL CHECK (kind IN ('work','review','merge')),
  role         TEXT,                             -- NULL for a merge
  instance     INTEGER,                          -- 1..max_instances of the role; NULL for a merge
  harness      TEXT,
  entry_seq    INTEGER NOT NULL,                 -- the card's entry this run answers
  session      TEXT,                             -- the harness's session id, once known
  resumed_from INTEGER REFERENCES runs(id),
  sandboxed    INTEGER NOT NULL DEFAULT 1,
  trial        INTEGER NOT NULL DEFAULT 0,       -- the probe of a suspended harness
  started_at   INTEGER NOT NULL,
  ended_at     INTEGER,
  outcome      TEXT CHECK (outcome IN ('succeeded','failed','stopped')),
  cause        TEXT,                             -- an EndCause; NULL while the run is active
  note         TEXT,                             -- one line for a human; never parsed
  reset_at     INTEGER,                          -- the provider's reset instant, for harness_limit
  head_sha     TEXT,                             -- tip of the card's branch when the run ended
  input_tokens       INTEGER NOT NULL DEFAULT 0,
  output_tokens      INTEGER NOT NULL DEFAULT 0,
  cache_read_tokens  INTEGER NOT NULL DEFAULT 0,
  cache_write_tokens INTEGER NOT NULL DEFAULT 0,
  cost_usd     REAL,
  CHECK ((ended_at IS NULL) = (outcome IS NULL))
);
CREATE UNIQUE INDEX one_active_run_per_card ON runs(card_id) WHERE ended_at IS NULL;
CREATE UNIQUE INDEX one_run_per_instance ON runs(role, instance) WHERE ended_at IS NULL AND role IS NOT NULL;
CREATE INDEX runs_by_card ON runs(card_id, id);
CREATE INDEX runs_by_harness ON runs(harness, ended_at);

CREATE TABLE tokens (
  hash       TEXT PRIMARY KEY,                   -- SHA-256 (hex) of the token
  kind       TEXT NOT NULL CHECK (kind IN ('user','lead','run')),
  run_id     INTEGER REFERENCES runs(id),        -- for kind 'run'
  created_at INTEGER NOT NULL,
  revoked_at INTEGER
);

CREATE TABLE settings (
  key        TEXT PRIMARY KEY,
  value      TEXT NOT NULL,
  updated_by TEXT NOT NULL,
  updated_at INTEGER NOT NULL
);

CREATE TABLE lead (                              -- one row: the lead's session and how far it has been told
  id         INTEGER PRIMARY KEY CHECK (id = 1),
  harness    TEXT,
  session    TEXT,
  cursor     INTEGER NOT NULL DEFAULT 0,         -- last event id the lead was told about
  updated_at INTEGER NOT NULL
);

CREATE TABLE events (
  id         INTEGER PRIMARY KEY AUTOINCREMENT,
  at         INTEGER NOT NULL,
  actor      TEXT NOT NULL,
  run_id     INTEGER,
  kind       TEXT NOT NULL,
  project_id INTEGER,
  card_id    INTEGER,
  data       TEXT NOT NULL DEFAULT '{}'
);
CREATE INDEX events_by_card ON events(card_id, id);
CREATE INDEX events_by_kind ON events(kind, id);

-- The seed: the built-in roles, the settings of a board nobody has configured, the lead's row.
-- `updated_at` 0: never changed since it was seeded.
INSERT INTO roles (name, duty, harness, max_instances, builtin, updated_at) VALUES
  ('worker',     'work',   'claude-code', 2, 1, 0),
  ('researcher', 'work',   'claude-code', 1, 1, 0),
  ('qc',         'review', 'claude-code', 2, 1, 0);

INSERT INTO settings (key, value, updated_by, updated_at) VALUES
  ('delegation',            'on',     'system', 0),
  ('review.cross_harness',  'prefer', 'system', 0),
  ('dispatcher.max_runs',   '3',      'system', 0),
  ('dispatcher.paused',     'off',    'system', 0),
  ('run.max_secs',          '10800',  'system', 0),
  ('merge.verify_max_secs', '3600',   'system', 0),
  ('runs.keep_days',        '30',     'system', 0);

INSERT INTO lead (id, updated_at) VALUES (1, 0);
