-- A repository more of a project (plan I3 §7.3, measured Q8). The project's own stays `projects.repo`.
CREATE TABLE project_repos (
  id          INTEGER PRIMARY KEY,
  project_id  INTEGER NOT NULL REFERENCES projects(id),
  name        TEXT NOT NULL,
  path        TEXT NOT NULL UNIQUE,
  main_branch TEXT NOT NULL DEFAULT 'main',
  verify_cmd  TEXT,
  created_at  INTEGER NOT NULL,
  UNIQUE (project_id, name)
);
-- A repository is one project's, whichever table holds it.
CREATE TRIGGER project_repos_one_owner BEFORE INSERT ON project_repos
WHEN EXISTS (SELECT 1 FROM projects WHERE repo = NEW.path)
BEGIN SELECT RAISE(ABORT, 'UNIQUE constraint failed: a project has this repository'); END;
CREATE TRIGGER projects_one_owner BEFORE INSERT ON projects
WHEN EXISTS (SELECT 1 FROM project_repos WHERE path = NEW.repo)
BEGIN SELECT RAISE(ABORT, 'UNIQUE constraint failed: a project has this repository'); END;
ALTER TABLE cards ADD COLUMN repo_id INTEGER REFERENCES project_repos(id);
