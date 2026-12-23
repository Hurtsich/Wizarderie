-- How a project's cards reach its main branch, and the pull request of a card (plan I4 §6.2).
ALTER TABLE projects ADD COLUMN merge_mode TEXT NOT NULL DEFAULT 'local'
  CHECK (merge_mode IN ('local', 'pull_request'));
ALTER TABLE cards ADD COLUMN pull_request TEXT;
