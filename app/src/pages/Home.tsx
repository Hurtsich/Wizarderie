import { useDispatcher, useHome, useSetup } from '../api/hooks';
import type { Actor } from '../api/types';
import { Answers } from '../components/home/Answers';
import { Awaiting } from '../components/home/Awaiting';
import { FirstCard } from '../components/home/FirstCard';
import { Logbook } from '../components/home/Logbook';
import { Notes } from '../components/home/Notes';
import { Sessions } from '../components/home/Sessions';
import { useValidations, Validated } from '../components/home/Validated';
import { SetupBlock } from '../components/setup/SetupBlock';
import { t } from '../i18n';
import { getShell } from '../shell';

/** What waits for the user, what runs, and what ran: everything is what `GET /api/home` and the logbook say. */
export function Home({ actor }: { actor: Actor }) {
  const isUser = actor.type === 'human';
  const allowed = isUser || actor.type === 'lead';
  const home = useHome(allowed);
  const setup = useSetup(isUser);
  const dispatcher = useDispatcher(allowed);
  const { list, validate, takeFocus } = useValidations();
  const incompleteSetup =
    isUser && setup.data?.complete === false && Array.isArray(setup.data.steps)
      ? setup.data
      : null;

  return (
    <main
      data-page="home"
      className="mx-auto flex w-full max-w-5xl flex-1 flex-col gap-4 px-4 py-3"
    >
      <h2 className="text-lg font-semibold" style={{ color: 'var(--wz-text)' }}>
        {t('home.title')}
      </h2>
      {!allowed ? (
        <p className="text-sm" style={{ color: 'var(--wz-text-muted)' }}>
          {t('home.noHome')}
        </p>
      ) : home.data ? (
        <>
          {incompleteSetup ? (
            <SetupBlock state={incompleteSetup} inShell={Boolean(getShell().lead)} />
          ) : null}
          <Awaiting
            home={home.data}
            actor={actor}
            onValidate={(id, title) => void validate(id, title)}
          />
          <Validated list={list} viewer={actor} takeFocus={takeFocus} />
          {incompleteSetup ? null : <FirstCard actor={actor} />}
          <Answers answers={home.data.answers ?? []} actor={actor} />
          <Notes />
          <Sessions sessions={home.data.sessions ?? []} dispatcher={dispatcher.data} />
          <Logbook />
        </>
      ) : (
        <p role="status" className="text-sm" style={{ color: 'var(--wz-text-muted)' }}>
          {home.isError ? t('home.error') : t('home.loading')}
        </p>
      )}
    </main>
  );
}
