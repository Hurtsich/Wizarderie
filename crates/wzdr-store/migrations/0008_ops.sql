-- The last reading of each quota window a harness tells of (plan I4 §6.1).
CREATE TABLE quota_windows (
  harness  TEXT NOT NULL,
  name     TEXT NOT NULL,
  label    TEXT,
  used     REAL CHECK (used IS NULL OR (used >= 0 AND used <= 1)),
  reset_at INTEGER,
  status   TEXT,
  source   TEXT NOT NULL CHECK (source IN ('stream', 'status')),
  read_at  INTEGER NOT NULL,
  PRIMARY KEY (harness, name)
) WITHOUT ROWID;
