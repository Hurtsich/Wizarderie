import { Link } from 'react-router';
import type { DispatcherStatus, Session } from '../../api/types';
import { t } from '../../i18n';
import { formatShortTime } from '../CardTile';
import { LiveLine } from '../run/LiveLine';

export function Sessions({
  sessions,
  dispatcher,
}: {
  sessions: Session[];
  dispatcher?: DispatcherStatus;
}) {
  return (
    <section
      data-block="sessions"
      aria-label={t('home.sessions')}
      style={{
        backgroundColor: 'var(--wz-surface)',
        border: '1px solid var(--wz-border)',
        borderRadius: 'var(--wz-radius-lg)',
      }}
    >
      <h3
        className="px-3 pt-2 text-xs font-semibold uppercase"
        style={{ color: 'var(--wz-text-muted)' }}
      >
        {t('home.sessions')}
      </h3>
      <ul>
        {dispatcher ? (
          <li
            data-lead={dispatcher.lead.present ? 'present' : 'absent'}
            className="px-3 py-2 text-sm"
            style={{ color: 'var(--wz-text)' }}
          >
            {dispatcher.lead.present
              ? t('home.sessions.leadPresent')
              : t('home.sessions.leadAbsent')}
          </li>
        ) : null}
        {sessions.map((s) => (
          <li key={s.run} data-session-run={s.run}>
            <Link
              to={`/board?card=${s.card}`}
              className="block px-3 py-2 text-sm hover:underline"
              style={{ color: 'var(--wz-text)' }}
            >
              <span className="font-mono text-xs">{s.who}</span>
              {`${t('home.sep')}${t(`home.sessions.kind.${s.kind}`)}${t('home.sep')}${t('home.num', { id: s.card })} ${s.title} `}
              <span className="text-xs" style={{ color: 'var(--wz-text-muted)' }}>
                {t('home.sessions.since', { time: formatShortTime(s.since) })}
              </span>
              <LiveLine run={s.run} kind={s.kind} />
            </Link>
          </li>
        ))}
      </ul>
      {sessions.length === 0 ? (
        <p className="px-3 pb-2 text-xs" style={{ color: 'var(--wz-text-muted)' }}>
          {t('home.sessions.none')}
        </p>
      ) : null}
    </section>
  );
}
