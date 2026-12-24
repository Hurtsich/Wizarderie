import { useId, useState, type ReactNode } from 'react';
import { FoldMark } from './FoldMark';

/**
 * A list that a narrow window folds behind its title, so that what is read comes first; a wide one shows
 * it as it is. `closeOn` folds it again when it changes: a choice made in the list closes it.
 */
export function PhoneFold({ label, closeOn, children }: { label: string; closeOn: string; children: ReactNode }) {
  const [openOn, setOpenOn] = useState<string | null>(null);
  const open = openOn === closeOn;
  const panel = useId();
  return (
    <div className="flex flex-col gap-2">
      <button
        type="button"
        aria-expanded={open}
        aria-controls={panel}
        onClick={() => setOpenOn(open ? null : closeOn)}
        className="flex min-h-11 cursor-pointer items-center justify-between gap-2 px-2 text-left text-sm font-medium lg:hidden"
        style={{
          backgroundColor: 'var(--wz-surface-muted)',
          color: 'var(--wz-text)',
          borderRadius: 'var(--wz-radius)',
        }}
      >
        <span>{label}</span>
        <FoldMark open={open} />
      </button>
      <div id={panel} className={`${open ? 'block' : 'hidden'} lg:block`}>
        {children}
      </div>
    </div>
  );
}
