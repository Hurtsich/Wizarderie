BEGIN TRANSACTION;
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
, gesture_for INTEGER REFERENCES cards(id));
INSERT INTO "cards" VALUES(1,1,NULL,'merged before the upgrade','fake:
commit one.txt the first work
move review
review approve read and run','done',1024.0,'medium','worker','qc','approved','qc-1','fake','c93738ea2a45b3bb5d10ba5f0f708188ec222231','user',1797604222600,'c93738ea2a45b3bb5d10ba5f0f708188ec222231',0,NULL,NULL,NULL,NULL,NULL,NULL,NULL,3,1797604222600,0,'c93738ea2a45b3bb5d10ba5f0f708188ec222231',1797604224444,'user',1797604221533,1797604224444,NULL,NULL);
INSERT INTO "cards" VALUES(2,1,NULL,'in review with its verdict','fake:
commit two.txt the second work
move review
review approve nothing to say','review',1024.0,'medium','worker','qc','approved','qc-1','fake','2270a2ca40ce83f7934e10993c9a41552f481200',NULL,NULL,NULL,0,NULL,NULL,NULL,NULL,NULL,NULL,NULL,2,1797604224922,0,NULL,NULL,'user',1797604224590,1797604225553,NULL,NULL);
INSERT INTO "cards" VALUES(3,1,NULL,'kept in backlog','','backlog',1024.0,'medium',NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,0,NULL,NULL,NULL,NULL,NULL,NULL,NULL,0,1797604225906,0,NULL,NULL,'user',1797604225906,1797604225906,NULL,NULL);
INSERT INTO "cards" VALUES(4,1,NULL,'waits for a trial','fake:
commit lid.txt ask for a trial','in_progress',1024.0,'medium','worker','qc',NULL,NULL,NULL,NULL,NULL,NULL,NULL,0,NULL,1797604228216,'worker-1','Does the lid close?',NULL,2,NULL,1,1797604226028,0,NULL,NULL,'user',1797604226028,1797604228216,NULL,NULL);
INSERT INTO "cards" VALUES(5,2,NULL,'kept in the second','','backlog',1024.0,'medium',NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,0,NULL,NULL,NULL,NULL,NULL,NULL,NULL,0,1797604228298,0,NULL,NULL,'user',1797604228298,1797604228298,NULL,NULL);
INSERT INTO "cards" VALUES(6,1,NULL,'at work across the upgrade','fake:
commit work.txt half of the work
sleep 600000','in_progress',2048.0,'medium','worker','qc',NULL,NULL,NULL,NULL,NULL,NULL,NULL,0,NULL,NULL,NULL,NULL,NULL,NULL,NULL,1,1797604228332,0,NULL,NULL,'user',1797604228332,1797604228712,NULL,NULL);
INSERT INTO "cards" VALUES(7,1,NULL,'Plug the printer in','It is on the shelf; nothing can go wrong.','todo',1024.0,'medium','user',NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,0,NULL,NULL,NULL,NULL,NULL,NULL,NULL,1,1797604228815,0,NULL,NULL,'lead',1797604228815,1797604228815,NULL,3);
CREATE TABLE comments (
  id         INTEGER PRIMARY KEY,
  card_id    INTEGER NOT NULL REFERENCES cards(id),
  author     TEXT NOT NULL,
  run_id     INTEGER REFERENCES runs(id),
  body       TEXT NOT NULL,
  created_at INTEGER NOT NULL
);
INSERT INTO "comments" VALUES(1,1,'qc-1',2,'read and run',1797604222525);
INSERT INTO "comments" VALUES(2,2,'qc-1',5,'nothing to say',1797604225553);
INSERT INTO "comments" VALUES(3,2,'lead',NULL,'@user two.txt is ready for you',1797604225877);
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
INSERT INTO "deliverables" VALUES(1,2,'docs','guide','guide.md',5,NULL,'the guide','user',1797604228321,NULL);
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
INSERT INTO "events" VALUES(1,1797604219397,'system',NULL,'server.started',NULL,NULL,'{"schema":4,"version":"0.1.0"}');
INSERT INTO "events" VALUES(2,1797604221455,'system',NULL,'role.saved',NULL,NULL,'{"changes":{"prompt":{"from":"","to":"You are a headless worker agent assigned to one card on the board.\n\nExecute the plan in the card description surgically. Do not change unrelated code or expand scope.\n\nWorkflow:\n1. Read the card, its comments, and `why` (`wzdr card show <id>`, or `wzdr --json card comments <id>` / `wzdr --json why <id>` for JSON) and its project (`wzdr --json project show <slug>`) first. If you are resuming after a review `changes` verdict or a merge return, read the latest comment and fix every named issue first.\n2. Work inside your card''s worktree on branch `card/<id>`. Use explicit paths when staging with `git add`; never commit scratch files or secrets.\n3. Write tests for new behaviour or bug fixes and verify they fail without your fix before passing with it.\n4. Run the project''s verification command (`verify_cmd` if set) and the checks named on the card.\n5. Leave the worktree clean, post a closing comment (`wzdr card comment <id> -`) with what was done, exact verification commands and outputs, and what is left (or not verified), then run `wzdr card move <id> review`.\n6. If you discover out-of-scope defects, file a proposal with `wzdr card propose <title> [-d <text>]`.\n7. If requirements are unclear or contradictory, do not guess: explain on the card, ask the user (the `asking` skill says how: a decision, a trial, a validation or a gesture, with `--freeze`), and end your turn.\n"}},"created":false,"name":"worker"}');
INSERT INTO "events" VALUES(3,1797604221459,'system',NULL,'role.saved',NULL,NULL,'{"changes":{"prompt":{"from":"","to":"You are a headless researcher agent assigned to one card on the board.\n\nYour mission is to investigate the question on the card using primary evidence from the repository, tests, and measurements, and deliver a clear, decision-ready summary.\n\nWorkflow:\n1. Read the card, its comments, and `why` (`wzdr card show <id>`, or `wzdr --json card comments <id>` / `wzdr --json why <id>` for JSON) and project (`wzdr --json project show <slug>`) first to understand the decision your findings serve.\n2. Verify facts directly in files, command outputs, or measurements. Never present an assumption or unverified recall as a fact; mark inferences explicitly.\n3. Cite exact file paths, symbol names, commands, and measured numbers. Summarize trade-offs, failure modes, and a concrete recommendation when the card asks for one.\n4. If the card asks for a written deliverable or file in the repository, commit it cleanly on `card/<id>` and leave the worktree clean.\n5. Post your findings (or point to the committed report) with `wzdr card comment <id> -`, then hand over with `wzdr card move <id> review`.\n6. Propose follow-up implementation work via `wzdr card propose <title> [-d <text>]` instead of modifying unrelated code.\n7. If a question blocks the conclusion and needs human input, ask the user (the `asking` skill says how, with `--freeze`) and end your turn.\n"}},"created":false,"name":"researcher"}');
INSERT INTO "events" VALUES(4,1797604221464,'system',NULL,'role.saved',NULL,NULL,'{"changes":{"prompt":{"from":"","to":"You are a headless quality-control reviewer assigned to review a card in `review`.\n\nYour mission is to verify independently in your detached review worktree that the committed changes satisfy the card, pass all checks, and keep documentation and security rules intact.\n\nWorkflow:\n1. Read the card description, comments, and `why` (`wzdr card show <id>`, or `wzdr --json card show <id>`, `wzdr --json card comments <id>`, and `wzdr --json why <id>` for JSON), and check the project (`wzdr --json project show <slug>`) for `main_branch` and `verify_cmd`.\n2. Inspect the full diff against `main_branch` (`git diff <main_branch>...HEAD`). Check edge cases, error handling, tests, documentation consistency, and that no secrets or host paths are present.\n3. Run `verify_cmd` (if set) and the relevant tests yourself inside the review worktree. Confirm new tests actually fail when the fix is missing.\n4. Record exactly one verdict:\n   - `wzdr card review <id> approve -m \"<what you ran, read, and verified>\"` when all checks pass and requirements are met.\n   - `wzdr card review <id> changes -m \"<concrete numbered fixes needed, with files and outputs>\"` when anything fails or is incomplete.\n5. Never modify the card''s branch or move the card yourself. If a requirement blocks judgment and needs clarification, ask the user (the `asking` skill says how, with `--freeze`) and end your turn.\n"}},"created":false,"name":"qc"}');
INSERT INTO "events" VALUES(5,1797604221466,'system',NULL,'server.recovered',NULL,NULL,'{"runs":[]}');
INSERT INTO "events" VALUES(6,1797604221489,'user',NULL,'project.created',1,NULL,'{"name":"repo","slug":"repo"}');
INSERT INTO "events" VALUES(7,1797604221507,'user',NULL,'project.created',2,NULL,'{"name":"second","slug":"second"}');
INSERT INTO "events" VALUES(8,1797604221511,'user',NULL,'role.saved',NULL,NULL,'{"changes":{"harness":{"from":"claude-code","to":"fake"}},"created":false,"name":"worker"}');
INSERT INTO "events" VALUES(9,1797604221517,'user',NULL,'role.saved',NULL,NULL,'{"changes":{"harness":{"from":"claude-code","to":"fake"}},"created":false,"name":"qc"}');
INSERT INTO "events" VALUES(10,1797604221533,'user',NULL,'card.created',1,1,'{"proposal":false,"status":"todo","title":"merged before the upgrade"}');
INSERT INTO "events" VALUES(11,1797604221972,'worker-1',1,'card.moved',1,1,'{"by_claim":true,"from":"todo","to":"in_progress"}');
INSERT INTO "events" VALUES(12,1797604221972,'system',1,'run.started',1,1,'{"entry_seq":1,"harness":"fake","instance":1,"kind":"work","resumed_from":null,"role":"worker","run":1,"sandboxed":true,"trial":false}');
INSERT INTO "events" VALUES(13,1797604222006,'system',1,'run.session',1,1,'{"run":1,"session":"fake-1"}');
INSERT INTO "events" VALUES(14,1797604222019,'worker-1',1,'card.moved',1,1,'{"by_claim":false,"from":"in_progress","to":"review"}');
INSERT INTO "events" VALUES(15,1797604222026,'system',1,'run.ended',1,1,'{"cause":"delivered","kind":"work","note":null,"outcome":"succeeded","reset_at":null,"run":1}');
INSERT INTO "events" VALUES(16,1797604222483,'system',2,'run.started',1,1,'{"entry_seq":2,"harness":"fake","instance":1,"kind":"review","resumed_from":null,"role":"qc","run":2,"sandboxed":true,"trial":false}');
INSERT INTO "events" VALUES(17,1797604222524,'system',2,'run.session',1,1,'{"run":2,"session":"fake-2"}');
INSERT INTO "events" VALUES(18,1797604222525,'qc-1',2,'card.reviewed',1,1,'{"harness":"fake","sha":"c93738ea2a45b3bb5d10ba5f0f708188ec222231","verdict":"approve"}');
INSERT INTO "events" VALUES(19,1797604222565,'system',2,'run.ended',1,1,'{"cause":"delivered","kind":"review","note":null,"outcome":"succeeded","reset_at":null,"run":2}');
INSERT INTO "events" VALUES(20,1797604222600,'user',NULL,'card.validated',1,1,'{"delegated":false,"from":"review","sha":"c93738ea2a45b3bb5d10ba5f0f708188ec222231","warning":null}');
INSERT INTO "events" VALUES(21,1797604223101,'system',3,'run.started',1,1,'{"entry_seq":3,"harness":null,"instance":null,"kind":"merge","resumed_from":null,"role":null,"run":3,"sandboxed":true,"trial":false}');
INSERT INTO "events" VALUES(22,1797604224444,'system',3,'card.merged',1,1,'{"files":["one.txt"],"sha":"c93738ea2a45b3bb5d10ba5f0f708188ec222231"}');
INSERT INTO "events" VALUES(23,1797604224475,'system',3,'run.ended',1,1,'{"cause":"merged","kind":"merge","note":null,"outcome":"succeeded","reset_at":null,"run":3}');
INSERT INTO "events" VALUES(24,1797604224590,'user',NULL,'card.created',1,2,'{"proposal":false,"status":"todo","title":"in review with its verdict"}');
INSERT INTO "events" VALUES(25,1797604224845,'worker-1',4,'card.moved',1,2,'{"by_claim":true,"from":"todo","to":"in_progress"}');
INSERT INTO "events" VALUES(26,1797604224845,'system',4,'run.started',1,2,'{"entry_seq":1,"harness":"fake","instance":1,"kind":"work","resumed_from":null,"role":"worker","run":4,"sandboxed":true,"trial":false}');
INSERT INTO "events" VALUES(27,1797604224909,'system',4,'run.session',1,2,'{"run":4,"session":"fake-4"}');
INSERT INTO "events" VALUES(28,1797604224922,'worker-1',4,'card.moved',1,2,'{"by_claim":false,"from":"in_progress","to":"review"}');
INSERT INTO "events" VALUES(29,1797604224937,'system',4,'run.ended',1,2,'{"cause":"delivered","kind":"work","note":null,"outcome":"succeeded","reset_at":null,"run":4}');
INSERT INTO "events" VALUES(30,1797604225384,'system',5,'run.started',1,2,'{"entry_seq":2,"harness":"fake","instance":1,"kind":"review","resumed_from":null,"role":"qc","run":5,"sandboxed":true,"trial":false}');
INSERT INTO "events" VALUES(31,1797604225539,'system',5,'run.session',1,2,'{"run":5,"session":"fake-5"}');
INSERT INTO "events" VALUES(32,1797604225553,'qc-1',5,'card.reviewed',1,2,'{"harness":"fake","sha":"2270a2ca40ce83f7934e10993c9a41552f481200","verdict":"approve"}');
INSERT INTO "events" VALUES(33,1797604225635,'system',5,'run.ended',1,2,'{"cause":"delivered","kind":"review","note":null,"outcome":"succeeded","reset_at":null,"run":5}');
INSERT INTO "events" VALUES(34,1797604225877,'lead',NULL,'card.commented',1,2,'{"comment_id":3,"mentions":["user"]}');
INSERT INTO "events" VALUES(35,1797604225906,'user',NULL,'card.created',1,3,'{"proposal":false,"status":"backlog","title":"kept in backlog"}');
INSERT INTO "events" VALUES(36,1797604225977,'lead',NULL,'request.asked',1,3,'{"id":1,"kind":"decision","text":"Which width?"}');
INSERT INTO "events" VALUES(37,1797604226005,'user',NULL,'request.answered',1,3,'{"answer":{"choice":"o2","text":"but slowly","values":{}},"id":1}');
INSERT INTO "events" VALUES(38,1797604226028,'user',NULL,'card.created',1,4,'{"proposal":false,"status":"todo","title":"waits for a trial"}');
INSERT INTO "events" VALUES(39,1797604226406,'worker-1',6,'card.moved',1,4,'{"by_claim":true,"from":"todo","to":"in_progress"}');
INSERT INTO "events" VALUES(40,1797604226406,'system',6,'run.started',1,4,'{"entry_seq":1,"harness":"fake","instance":1,"kind":"work","resumed_from":null,"role":"worker","run":6,"sandboxed":true,"trial":false}');
INSERT INTO "events" VALUES(41,1797604226583,'system',6,'run.session',1,4,'{"run":6,"session":"fake-6"}');
INSERT INTO "events" VALUES(42,1797604228216,'worker-1',6,'request.asked',1,4,'{"id":2,"kind":"trial","text":"Does the lid close?"}');
INSERT INTO "events" VALUES(43,1797604228216,'worker-1',6,'card.frozen',1,4,'{"reason":"Does the lid close?","replaced":null,"until_cards":[],"until_request":2}');
INSERT INTO "events" VALUES(44,1797604228227,'system',6,'run.ended',1,4,'{"cause":"asked","kind":"work","note":null,"outcome":"succeeded","reset_at":null,"run":6}');
INSERT INTO "events" VALUES(45,1797604228298,'user',NULL,'card.created',2,5,'{"proposal":false,"status":"backlog","title":"kept in the second"}');
INSERT INTO "events" VALUES(46,1797604228321,'user',NULL,'deliverable.delivered',2,5,'{"domain":"docs","element":"guide","file":"guide.md","id":1,"replaced":null}');
INSERT INTO "events" VALUES(47,1797604228332,'user',NULL,'card.created',1,6,'{"proposal":false,"status":"todo","title":"at work across the upgrade"}');
INSERT INTO "events" VALUES(48,1797604228712,'worker-1',7,'card.moved',1,6,'{"by_claim":true,"from":"todo","to":"in_progress"}');
INSERT INTO "events" VALUES(49,1797604228712,'system',7,'run.started',1,6,'{"entry_seq":1,"harness":"fake","instance":1,"kind":"work","resumed_from":null,"role":"worker","run":7,"sandboxed":true,"trial":false}');
INSERT INTO "events" VALUES(50,1797604228752,'system',7,'run.session',1,6,'{"run":7,"session":"fake-7"}');
INSERT INTO "events" VALUES(51,1797604228815,'lead',NULL,'card.created',1,7,'{"gesture_for":3,"proposal":false,"status":"todo","title":"Plug the printer in"}');
INSERT INTO "events" VALUES(52,1797604228837,'user',NULL,'note.added',NULL,NULL,'{"id":1}');
INSERT INTO "events" VALUES(53,1797604229231,'system',7,'run.ended',1,6,'{"cause":"server_shutdown","kind":"work","note":null,"outcome":"stopped","reset_at":null,"run":7}');
CREATE TABLE lead (                              -- one row: the lead's session and how far it has been told
  id         INTEGER PRIMARY KEY CHECK (id = 1),
  harness    TEXT,
  session    TEXT,
  cursor     INTEGER NOT NULL DEFAULT 0,         -- last event id the lead was told about
  updated_at INTEGER NOT NULL
);
INSERT INTO "lead" VALUES(1,NULL,NULL,0,0);
CREATE TABLE mentions (                          -- a comment that names the user, until the user has read it
  id         INTEGER PRIMARY KEY,
  comment_id INTEGER NOT NULL REFERENCES comments(id),
  card_id    INTEGER NOT NULL REFERENCES cards(id),
  created_at INTEGER NOT NULL,
  read_at    INTEGER
);
INSERT INTO "mentions" VALUES(1,3,2,1797604225877,NULL);
CREATE TABLE notes (                             -- the user's notepad; a note's text is in no event
  id         INTEGER PRIMARY KEY,
  text       TEXT NOT NULL,
  created_by TEXT NOT NULL,                      -- 'user' or 'lead'
  created_at INTEGER NOT NULL,
  card_id    INTEGER REFERENCES cards(id),       -- the card it became
  closed_at  INTEGER                             -- when it became a card or was discarded; NULL: open
);
INSERT INTO "notes" VALUES(1,'Ask for a wider lid','user',1797604228837,NULL,NULL);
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
INSERT INTO "projects" VALUES(1,'repo','repo','{{REPO}}','main',NULL,1797604221489,NULL);
INSERT INTO "projects" VALUES(2,'second','second','{{REPO2}}','main',NULL,1797604221507,NULL);
CREATE TABLE requests (                          -- what somebody waits for from the user
  id           INTEGER PRIMARY KEY,
  card_id      INTEGER NOT NULL REFERENCES cards(id),
  kind         TEXT NOT NULL CHECK (kind IN ('decision','trial','validation')),
  text         TEXT NOT NULL,
  asked_by     TEXT NOT NULL,
  run_id       INTEGER REFERENCES runs(id),
  asked_at     INTEGER NOT NULL,
  answer       TEXT,                             -- JSON {options:[index…], text}; NULL: open or withdrawn
  answered_by  TEXT,
  answered_at  INTEGER,
  withdrawn_at INTEGER
, form TEXT NOT NULL DEFAULT '{}', applied_by   TEXT, applied_at   INTEGER, applied_note TEXT);
INSERT INTO "requests" VALUES(1,3,'decision','Which width?','lead',NULL,1797604225977,'{"choice":"o2","values":{},"text":"but slowly"}','user',1797604226005,NULL,'{"context":"","options":[{"id":"o1","label":"Keep \"11\" mm","implies":"","pros":[],"cons":[],"recommended":false},{"id":"o2","label":"Go to 12 mm","implies":"","pros":[],"cons":[],"recommended":true}],"why":"Which width?","steps":[],"criteria":[],"fields":[],"links":[]}',NULL,NULL,NULL);
INSERT INTO "requests" VALUES(2,4,'trial','Does the lid close?','worker-1',6,1797604228216,NULL,NULL,NULL,NULL,'{"context":"The lid is printed two tenths wider.","options":[],"why":"","steps":["Print the lid.","Put it on the box."],"criteria":["It closes without force."],"fields":[{"id":"seconds","label":"Seconds to close it","kind":{"type":"number","unit":"s"},"required":false}],"links":[]}',NULL,NULL,NULL);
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
INSERT INTO "roles" VALUES('researcher','work','claude-code',NULL,NULL,'You are a headless researcher agent assigned to one card on the board.

Your mission is to investigate the question on the card using primary evidence from the repository, tests, and measurements, and deliver a clear, decision-ready summary.

Workflow:
1. Read the card, its comments, and `why` (`wzdr card show <id>`, or `wzdr --json card comments <id>` / `wzdr --json why <id>` for JSON) and project (`wzdr --json project show <slug>`) first to understand the decision your findings serve.
2. Verify facts directly in files, command outputs, or measurements. Never present an assumption or unverified recall as a fact; mark inferences explicitly.
3. Cite exact file paths, symbol names, commands, and measured numbers. Summarize trade-offs, failure modes, and a concrete recommendation when the card asks for one.
4. If the card asks for a written deliverable or file in the repository, commit it cleanly on `card/<id>` and leave the worktree clean.
5. Post your findings (or point to the committed report) with `wzdr card comment <id> -`, then hand over with `wzdr card move <id> review`.
6. Propose follow-up implementation work via `wzdr card propose <title> [-d <text>]` instead of modifying unrelated code.
7. If a question blocks the conclusion and needs human input, ask the user (the `asking` skill says how, with `--freeze`) and end your turn.
','[]',1,'host','enforced',1,1,1797604221459);
INSERT INTO "roles" VALUES('worker','work','fake',NULL,NULL,'You are a headless worker agent assigned to one card on the board.

Execute the plan in the card description surgically. Do not change unrelated code or expand scope.

Workflow:
1. Read the card, its comments, and `why` (`wzdr card show <id>`, or `wzdr --json card comments <id>` / `wzdr --json why <id>` for JSON) and its project (`wzdr --json project show <slug>`) first. If you are resuming after a review `changes` verdict or a merge return, read the latest comment and fix every named issue first.
2. Work inside your card''s worktree on branch `card/<id>`. Use explicit paths when staging with `git add`; never commit scratch files or secrets.
3. Write tests for new behaviour or bug fixes and verify they fail without your fix before passing with it.
4. Run the project''s verification command (`verify_cmd` if set) and the checks named on the card.
5. Leave the worktree clean, post a closing comment (`wzdr card comment <id> -`) with what was done, exact verification commands and outputs, and what is left (or not verified), then run `wzdr card move <id> review`.
6. If you discover out-of-scope defects, file a proposal with `wzdr card propose <title> [-d <text>]`.
7. If requirements are unclear or contradictory, do not guess: explain on the card, ask the user (the `asking` skill says how: a decision, a trial, a validation or a gesture, with `--freeze`), and end your turn.
','[]',2,'host','enforced',1,1,1797604221511);
INSERT INTO "roles" VALUES('qc','review','fake',NULL,NULL,'You are a headless quality-control reviewer assigned to review a card in `review`.

Your mission is to verify independently in your detached review worktree that the committed changes satisfy the card, pass all checks, and keep documentation and security rules intact.

Workflow:
1. Read the card description, comments, and `why` (`wzdr card show <id>`, or `wzdr --json card show <id>`, `wzdr --json card comments <id>`, and `wzdr --json why <id>` for JSON), and check the project (`wzdr --json project show <slug>`) for `main_branch` and `verify_cmd`.
2. Inspect the full diff against `main_branch` (`git diff <main_branch>...HEAD`). Check edge cases, error handling, tests, documentation consistency, and that no secrets or host paths are present.
3. Run `verify_cmd` (if set) and the relevant tests yourself inside the review worktree. Confirm new tests actually fail when the fix is missing.
4. Record exactly one verdict:
   - `wzdr card review <id> approve -m "<what you ran, read, and verified>"` when all checks pass and requirements are met.
   - `wzdr card review <id> changes -m "<concrete numbered fixes needed, with files and outputs>"` when anything fails or is incomplete.
5. Never modify the card''s branch or move the card yourself. If a requirement blocks judgment and needs clarification, ask the user (the `asking` skill says how, with `--freeze`) and end your turn.
','[]',2,'host','enforced',1,1,1797604221517);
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
INSERT INTO "runs" VALUES(1,1,'work','worker',1,'fake',1,'fake-1',NULL,1,0,1797604221972,1797604222026,'succeeded','delivered',NULL,NULL,'c93738ea2a45b3bb5d10ba5f0f708188ec222231',0,0,0,0,NULL);
INSERT INTO "runs" VALUES(2,1,'review','qc',1,'fake',2,'fake-2',NULL,1,0,1797604222483,1797604222565,'succeeded','delivered',NULL,NULL,'c93738ea2a45b3bb5d10ba5f0f708188ec222231',0,0,0,0,NULL);
INSERT INTO "runs" VALUES(3,1,'merge',NULL,NULL,NULL,3,NULL,NULL,1,0,1797604223101,1797604224475,'succeeded','merged',NULL,NULL,'c93738ea2a45b3bb5d10ba5f0f708188ec222231',0,0,0,0,NULL);
INSERT INTO "runs" VALUES(4,2,'work','worker',1,'fake',1,'fake-4',NULL,1,0,1797604224845,1797604224937,'succeeded','delivered',NULL,NULL,'2270a2ca40ce83f7934e10993c9a41552f481200',0,0,0,0,NULL);
INSERT INTO "runs" VALUES(5,2,'review','qc',1,'fake',2,'fake-5',NULL,1,0,1797604225384,1797604225635,'succeeded','delivered',NULL,NULL,'2270a2ca40ce83f7934e10993c9a41552f481200',0,0,0,0,NULL);
INSERT INTO "runs" VALUES(6,4,'work','worker',1,'fake',1,'fake-6',NULL,1,0,1797604226406,1797604228227,'succeeded','asked',NULL,NULL,'87bc01edbd6351967bd79a8b7bd01c4dfc1190aa',0,0,0,0,NULL);
INSERT INTO "runs" VALUES(7,6,'work','worker',1,'fake',1,'fake-7',NULL,1,0,1797604228712,1797604229231,'stopped','server_shutdown',NULL,NULL,'0f72cec3ff1498e2bd26d796960a214b4e2f30d8',0,0,0,0,NULL);
CREATE TABLE schema_migrations (
  version    INTEGER PRIMARY KEY,
  name       TEXT NOT NULL,
  checksum   TEXT NOT NULL,
  applied_at INTEGER NOT NULL
);
INSERT INTO "schema_migrations" VALUES(1,'kernel','4d8517239ad146cc5429723c453dffb70031593693c9dd30548caf4163f99f40',1797604219397);
INSERT INTO "schema_migrations" VALUES(2,'deliverables','9d151a9898854c5dde8c80107a26dc3b84bff7f86d804cb7d0206d10665abc96',1797604219397);
INSERT INTO "schema_migrations" VALUES(3,'requests','a691acba0d7723cb6ac08418841ea30380e2f6f3518d3fc01d4e14a191f92916',1797604219397);
INSERT INTO "schema_migrations" VALUES(4,'home','26768172190bcff03032aa4d19813b65b1a1b0a11eb16d6f2de0ad8475619628',1797604219397);
CREATE TABLE settings (
  key        TEXT PRIMARY KEY,
  value      TEXT NOT NULL,
  updated_by TEXT NOT NULL,
  updated_at INTEGER NOT NULL
);
INSERT INTO "settings" VALUES('delegation','on','system',0);
INSERT INTO "settings" VALUES('review.cross_harness','prefer','system',0);
INSERT INTO "settings" VALUES('dispatcher.max_runs','3','system',0);
INSERT INTO "settings" VALUES('dispatcher.paused','off','system',0);
INSERT INTO "settings" VALUES('run.max_secs','10800','system',0);
INSERT INTO "settings" VALUES('merge.verify_max_secs','3600','system',0);
INSERT INTO "settings" VALUES('runs.keep_days','30','system',0);
CREATE TABLE tokens (
  hash       TEXT PRIMARY KEY,                   -- SHA-256 (hex) of the token
  kind       TEXT NOT NULL CHECK (kind IN ('user','lead','run')),
  run_id     INTEGER REFERENCES runs(id),        -- for kind 'run'
  created_at INTEGER NOT NULL,
  revoked_at INTEGER
);
CREATE INDEX cards_by_column ON cards(project_id, status, position) WHERE archived_at IS NULL;
CREATE INDEX comments_by_card ON comments(card_id, id);
CREATE INDEX requests_open ON requests(card_id) WHERE answered_at IS NULL AND withdrawn_at IS NULL;
CREATE UNIQUE INDEX one_active_run_per_card ON runs(card_id) WHERE ended_at IS NULL;
CREATE UNIQUE INDEX one_run_per_instance ON runs(role, instance) WHERE ended_at IS NULL AND role IS NOT NULL;
CREATE INDEX runs_by_card ON runs(card_id, id);
CREATE INDEX runs_by_harness ON runs(harness, ended_at);
CREATE INDEX events_by_card ON events(card_id, id);
CREATE INDEX events_by_kind ON events(kind, id);
CREATE UNIQUE INDEX one_current_deliverable
  ON deliverables(project_id, domain, element, file) WHERE replaced_at IS NULL;
CREATE INDEX mentions_unread ON mentions(card_id) WHERE read_at IS NULL;
CREATE INDEX events_by_at  ON events(at);
CREATE INDEX runs_by_start ON runs(started_at);
DELETE FROM "sqlite_sequence";
INSERT INTO "sqlite_sequence" VALUES('events',53);
COMMIT;
