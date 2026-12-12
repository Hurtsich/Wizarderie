import { useState } from "react";
import {
  useAddNote,
  useDiscardNote,
  useNotes,
  useProjects,
  usePromoteNote,
} from "../../api/hooks";
import type { Note } from "../../api/types";
import { t } from "../../i18n";

const FIELD = {
  border: "1px solid var(--wz-border)",
  borderRadius: "var(--wz-radius)",
  backgroundColor: "var(--wz-surface)",
  color: "var(--wz-text)",
} as const;
const BUTTON = "px-2 py-1 text-xs font-medium";
const PRIMARY = {
  backgroundColor: "var(--wz-accent)",
  color: "var(--wz-text-inverse)",
  borderRadius: "var(--wz-radius)",
} as const;
const QUIET = {
  border: "1px solid var(--wz-border)",
  color: "var(--wz-text)",
  borderRadius: "var(--wz-radius)",
} as const;

function firstLine(text: string): string {
  return text.split("\n", 1)[0].trim();
}

function NoteItem({ note }: { note: Note }) {
  const { data: projects = [] } = useProjects();
  const promote = usePromoteNote();
  const discard = useDiscardNote();
  const [open, setOpen] = useState(false);
  const [project, setProject] = useState("");
  const [title, setTitle] = useState(firstLine(note.text));
  const chosen = project || projects[0]?.slug || "";

  return (
    <li
      className="flex flex-col gap-2 px-3 py-2 text-sm"
      data-note-id={note.id}
    >
      <span
        className="whitespace-pre-wrap break-words"
        style={{ color: "var(--wz-text)" }}
      >
        {note.text}
      </span>
      {open ? (
        <form
          className="flex flex-wrap items-center gap-2"
          onSubmit={(e) => {
            e.preventDefault();
            if (!chosen) return;
            promote.mutate({
              id: note.id,
              body: { project: chosen, title: title.trim() || null },
            });
          }}
        >
          <select
            aria-label={t("home.notes.project")}
            value={chosen}
            onChange={(e) => setProject(e.target.value)}
            className="px-2 py-1 text-xs"
            style={FIELD}
          >
            {projects.map((p) => (
              <option key={p.slug} value={p.slug}>
                {p.name}
              </option>
            ))}
          </select>
          <input
            aria-label={t("home.notes.title")}
            value={title}
            onChange={(e) => setTitle(e.target.value)}
            className="min-w-0 flex-1 px-2 py-1 text-xs"
            style={FIELD}
          />
          <button type="submit" className={BUTTON} style={PRIMARY}>
            {t("home.notes.create")}
          </button>
          <button
            type="button"
            className={BUTTON}
            style={QUIET}
            onClick={() => setOpen(false)}
          >
            {t("home.notes.cancel")}
          </button>
        </form>
      ) : (
        <div className="flex gap-2">
          <button
            type="button"
            className={BUTTON}
            style={QUIET}
            onClick={() => setOpen(true)}
          >
            {t("home.notes.makeCard")}
          </button>
          <button
            type="button"
            className={BUTTON}
            style={QUIET}
            onClick={() => discard.mutate(note.id)}
          >
            {t("home.notes.discard")}
          </button>
        </div>
      )}
    </li>
  );
}

export function Notes() {
  const { data: notes = [] } = useNotes();
  const add = useAddNote();
  const [text, setText] = useState("");

  const send = () => {
    const value = text.trim();
    if (!value) return;
    add.mutate({ text: value }, { onSuccess: () => setText("") });
  };

  return (
    <section
      data-block="notes"
      aria-label={t("home.notes")}
      style={{
        backgroundColor: "var(--wz-surface)",
        border: "1px solid var(--wz-border)",
        borderRadius: "var(--wz-radius-lg)",
      }}
    >
      <h3
        className="px-3 pt-2 text-xs font-semibold uppercase"
        style={{ color: "var(--wz-text-muted)" }}
      >
        {t("home.notes")}
      </h3>
      <div className="px-3 py-2">
        <input
          aria-label={t("home.notes.label")}
          placeholder={t("home.notes.placeholder")}
          value={text}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") {
              e.preventDefault();
              send();
            }
          }}
          className="w-full px-2 py-1.5 text-sm"
          style={FIELD}
        />
      </div>
      {notes.length === 0 ? (
        <p
          className="px-3 pb-2 text-xs"
          style={{ color: "var(--wz-text-muted)" }}
        >
          {t("home.notes.none")}
        </p>
      ) : (
        <ul>
          {notes.map((n) => (
            <NoteItem key={n.id} note={n} />
          ))}
        </ul>
      )}
    </section>
  );
}
