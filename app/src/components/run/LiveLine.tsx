import { useActivity } from '../../api/hooks';
import type { Run } from '../../api/types';
import { t } from '../../i18n';
import { formatShortTime } from '../CardTile';
import { doingText } from './actionText';

/** An action under way for longer than this says since when. */
const LONG_MS = 60_000;

/** What a run at work is doing now, on one line: « runs the tests ». Nothing when the server has nothing to say. */
export function LiveLine({ run, kind }: { run: number; kind: Run['kind'] }) {
  const { data, dataUpdatedAt } = useActivity(run);
  if (!data) return null;
  const { text, whole } = doingText(data.doing, kind);
  const long = dataUpdatedAt - data.since > LONG_MS;
  return (
    <span
      data-live-line={run}
      title={whole}
      className="block min-w-0 truncate text-xs"
      style={{ color: 'var(--wz-text-muted)' }}
    >
      {text}
      {long ? ` ${t('live.since', { time: formatShortTime(data.since) })}` : null}
    </span>
  );
}
