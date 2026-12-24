/** The chevron of a line that unfolds, the one of a board's lane: its button says the state with `aria-expanded`. */
export function FoldMark({ open }: { open: boolean }) {
  return (
    <svg
      aria-hidden="true"
      viewBox="0 0 16 16"
      className="h-3 w-3 shrink-0 self-center"
      fill="none"
      stroke="var(--wz-text-muted)"
      strokeWidth="2"
    >
      <path d={open ? 'M4 6l4 4 4-4' : 'M6 4l4 4-4 4'} strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}
