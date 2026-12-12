CREATE TABLE mentions (                          -- a comment that names the user, until the user has read it
  id         INTEGER PRIMARY KEY,
  comment_id INTEGER NOT NULL REFERENCES comments(id),
  card_id    INTEGER NOT NULL REFERENCES cards(id),
  created_at INTEGER NOT NULL,
  read_at    INTEGER
);
CREATE INDEX mentions_unread ON mentions(card_id) WHERE read_at IS NULL;

CREATE TABLE notes (                             -- the user's notepad; a note's text is in no event
  id         INTEGER PRIMARY KEY,
  text       TEXT NOT NULL,
  created_by TEXT NOT NULL,                      -- 'user' or 'lead'
  created_at INTEGER NOT NULL,
  card_id    INTEGER REFERENCES cards(id),       -- the card it became
  closed_at  INTEGER                             -- when it became a card or was discarded; NULL: open
);

CREATE INDEX events_by_at  ON events(at);        -- the logbook reads a window of time
CREATE INDEX runs_by_start ON runs(started_at);
