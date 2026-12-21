import { useEffect, useState, type FormEvent } from 'react';
import { QueryClient, QueryClientProvider, useQueryClient } from '@tanstack/react-query';
import { BrowserRouter, NavLink, Route, Routes } from 'react-router';
import { ApiError } from './api/client';
import {
  queryKeys,
  useBoardStream,
  useHome,
  useIncidents,
  useSetLanguage,
  useSettings,
  useWhoami,
} from './api/hooks';
import type { Actor } from './api/types';
import { followServer, LOCALES, setLocale, t, useLocale, type Locale } from './i18n';
import { ThemeSwitch } from './components/ThemeSwitch';
import { Board } from './pages/Board';
import { Deliverables } from './pages/Deliverables';
import { Docs } from './pages/Docs';
import { Home } from './pages/Home';
import { Lead } from './pages/Lead';
import { Mine } from './pages/Mine';
import { ProjectPage } from './pages/ProjectPage';
import { Projects } from './pages/Projects';
import { RequestPage } from './pages/RequestPage';
import { Settings } from './pages/Settings';
import { getShell } from './shell';
import { routeExternalLinks } from './shell/externalLinks';
import { clearStoredToken, setStoredToken } from './shell/browser';
import { followServerTheme } from './theme';

function formatActor(actor: Actor): string {
  switch (actor.type) {
    case 'human':
      return t('auth.actorHuman');
    case 'lead':
      return t('auth.actorLead');
    case 'system':
      return t('auth.actorSystem');
    case 'agent':
      return t('auth.actorAgent', { role: actor.role, instance: actor.instance });
  }
}

const NAV_CLASS = 'inline-flex items-center gap-1.5 px-2.5 py-1 font-medium';

function navStyle({ isActive }: { isActive: boolean }) {
  return {
    backgroundColor: isActive ? 'var(--wz-accent-soft)' : 'transparent',
    color: isActive ? 'var(--wz-accent)' : 'var(--wz-text-muted)',
    borderRadius: 'var(--wz-radius)',
  };
}

function AppShell() {
  const qc = useQueryClient();
  const [tokenReady, setTokenReady] = useState(false);
  const [hasToken, setHasToken] = useState(false);
  const [tokenInput, setTokenInput] = useState('');
  const [tokenRejected, setTokenRejected] = useState(false);

  useEffect(() => routeExternalLinks(document, getShell()), []);

  useEffect(() => {
    let active = true;
    void getShell()
      .serverInfo()
      .then((info) => {
        if (!active) return;
        setHasToken(Boolean(info.token));
        setTokenReady(true);
      })
      .catch(() => {
        if (!active) return;
        setHasToken(false);
        setTokenReady(true);
      });
    return () => {
      active = false;
    };
  }, []);

  const whoami = useWhoami(tokenReady && hasToken);

  // Every text below is read from the catalogue at render: this is what redraws them all on a switch.
  const locale = useLocale();
  const settings = useSettings(Boolean(whoami.data));
  const saveLanguage = useSetLanguage();
  const isUser = whoami.data?.type === 'human';
  const serverLanguage = settings.data ? (settings.data.ui_language ?? null) : undefined;
  const serverTheme = settings.data ? (settings.data.ui_theme ?? null) : undefined;

  // One stream for every page, opened when the token is accepted.
  useBoardStream(Boolean(whoami.data));

  // An agent has no home page: it is asked for the user's and the lead's only.
  const hasHome = whoami.data?.type === 'human' || whoami.data?.type === 'lead';
  const home = useHome(hasHome);
  const waiting = hasHome ? (home.data?.count ?? 0) : 0;
  const incidents = useIncidents(hasHome);
  const openIncidents = hasHome ? (incidents.data?.open?.length ?? 0) : 0;

  useEffect(() => {
    if (serverLanguage !== undefined) followServer(serverLanguage, isUser);
  }, [serverLanguage, isUser]);

  useEffect(() => {
    if (serverTheme !== undefined) followServerTheme(serverTheme, isUser);
  }, [serverTheme, isUser]);

  const chooseLanguage = (next: Locale) => {
    setLocale(next);
    // Only the user may change a setting; for anyone else the choice stays in the browser.
    if (isUser) saveLanguage.mutate(next);
  };

  const isUnauthorized =
    whoami.error instanceof ApiError && whoami.error.status === 401;

  const handleTokenSubmit = (e: FormEvent) => {
    e.preventDefault();
    const trimmed = tokenInput.trim();
    if (!trimmed) return;
    setStoredToken(trimmed);
    setTokenRejected(false);
    setHasToken(true);
    setTokenInput('');
    void qc.resetQueries({ queryKey: queryKeys.whoami });
  };

  const handleSwitchToken = () => {
    clearStoredToken();
    setTokenRejected(false);
    setHasToken(false);
  };

  if (!tokenReady || (hasToken && whoami.isLoading)) {
    return (
      <main className="mx-auto flex min-h-screen max-w-md flex-col justify-center p-6">
        <h1 className="text-2xl font-semibold">{t('app.name')}</h1>
      </main>
    );
  }

  if (!hasToken || isUnauthorized || tokenRejected || !whoami.data) {
    return (
      <main className="mx-auto flex min-h-screen max-w-md flex-col justify-center p-6">
        <div
          className="flex flex-col gap-4 p-6"
          style={{
            backgroundColor: 'var(--wz-surface)',
            border: '1px solid var(--wz-border)',
            borderRadius: 'var(--wz-radius-lg)',
            boxShadow: 'var(--wz-shadow-sm)',
          }}
        >
          <h1 className="text-2xl font-semibold">{t('app.name')}</h1>
          <p className="text-sm font-medium">{t('auth.title')}</p>
          <p
            className="text-sm"
            style={{
              color:
                isUnauthorized || tokenRejected ? 'var(--wz-danger)' : 'var(--wz-text-muted)',
            }}
          >
            {isUnauthorized || tokenRejected ? t('auth.invalidToken') : t('auth.enterToken')}
          </p>

          <form onSubmit={handleTokenSubmit} className="flex flex-col gap-3">
            <label className="flex flex-col gap-1 text-xs font-medium">
              <span>{t('auth.tokenLabel')}</span>
              <input
                type="password"
                required
                value={tokenInput}
                onChange={(e) => setTokenInput(e.target.value)}
                placeholder={t('auth.tokenPlaceholder')}
                className="px-3 py-2 text-sm font-normal"
                style={{
                  backgroundColor: 'var(--wz-bg)',
                  color: 'var(--wz-text)',
                  border: '1px solid var(--wz-border)',
                  borderRadius: 'var(--wz-radius)',
                }}
              />
            </label>
            <button
              type="submit"
              className="cursor-pointer px-4 py-2 text-sm font-semibold"
              style={{
                backgroundColor: 'var(--wz-accent)',
                color: 'var(--wz-text-inverse)',
                borderRadius: 'var(--wz-radius)',
              }}
            >
              {t('auth.submit')}
            </button>
          </form>
        </div>
      </main>
    );
  }

  const boardLink = (
    <NavLink to="/board" className={NAV_CLASS} style={navStyle}>
      {t('nav.board')}
    </NavLink>
  );

  return (
    <div className="flex min-h-screen flex-col">
      <header
        className="flex flex-wrap items-center justify-between gap-3 px-4 py-2.5"
        style={{
          backgroundColor: 'var(--wz-surface)',
          borderBottom: '1px solid var(--wz-border)',
        }}
      >
        <div className="flex flex-wrap items-center gap-x-4 gap-y-1">
          <h1 className="text-lg font-semibold" style={{ color: 'var(--wz-text)' }}>
            {t('app.name')}
          </h1>
          <nav aria-label={t('app.name')} className="flex flex-wrap items-center gap-1 text-sm">
            {hasHome ? null : boardLink}
            <NavLink to="/" end className={NAV_CLASS} style={navStyle}>
              {t('nav.home')}
              {waiting > 0 ? (
                <>
                  <span
                    aria-hidden="true"
                    className="px-1.5 text-xs font-semibold"
                    style={{
                      backgroundColor: 'var(--wz-accent)',
                      color: 'var(--wz-text-inverse)',
                      borderRadius: 'var(--wz-radius-sm)',
                    }}
                  >
                    {waiting}
                  </span>
                  <span className="sr-only">
                    {waiting === 1 ? t('nav.waitingOne') : t('nav.waiting', { count: waiting })}
                  </span>
                </>
              ) : null}
            </NavLink>
            {hasHome ? boardLink : null}
            <NavLink to="/projects" className={NAV_CLASS} style={navStyle}>
              {t('nav.projects')}
            </NavLink>
            <NavLink to="/mine" className={NAV_CLASS} style={navStyle}>
              {t('nav.mine')}
            </NavLink>
            <NavLink to="/deliverables" className={NAV_CLASS} style={navStyle}>
              {t('nav.deliverables')}
            </NavLink>
            <NavLink to="/lead" className={NAV_CLASS} style={navStyle}>
              {t('nav.lead')}
            </NavLink>
            {hasHome ? (
              <NavLink to="/settings" className={NAV_CLASS} style={navStyle}>
                {t('nav.settings')}
                {openIncidents > 0 ? (
                  <>
                    <span
                      aria-hidden="true"
                      data-testid="settings-incident-dot"
                      className="inline-block h-2 w-2 rounded-full"
                      style={{ backgroundColor: 'var(--wz-danger)' }}
                    />
                    <span className="sr-only">
                      {openIncidents === 1
                        ? t('nav.incidentsOpenOne')
                        : t('nav.incidentsOpen', { count: openIncidents })}
                    </span>
                  </>
                ) : null}
              </NavLink>
            ) : null}
            <NavLink to="/docs" className={NAV_CLASS} style={navStyle}>
              {t('nav.docs')}
            </NavLink>
          </nav>
        </div>

        <div className="flex flex-wrap items-center gap-3 text-xs">
          <div role="group" aria-label={t('language.label')} className="flex items-center gap-1">
            {LOCALES.map((option) => (
              <button
                key={option}
                type="button"
                lang={option}
                aria-pressed={option === locale}
                onClick={() => chooseLanguage(option)}
                className="cursor-pointer px-2 py-0.5 font-medium"
                style={{
                  backgroundColor: option === locale ? 'var(--wz-accent-soft)' : 'transparent',
                  color: option === locale ? 'var(--wz-accent)' : 'var(--wz-text-muted)',
                  borderRadius: 'var(--wz-radius-sm)',
                }}
              >
                {t(`language.${option}`)}
              </button>
            ))}
          </div>
          <ThemeSwitch isUser={isUser} />
          <span
            className="px-2 py-0.5 font-medium"
            style={{
              backgroundColor: 'var(--wz-surface-muted)',
              color: 'var(--wz-text)',
              borderRadius: 'var(--wz-radius-sm)',
            }}
          >
            {formatActor(whoami.data)}
          </span>
          <button
            type="button"
            onClick={handleSwitchToken}
            className="cursor-pointer underline"
            style={{ color: 'var(--wz-text-muted)' }}
          >
            {t('auth.changeToken')}
          </button>
        </div>
      </header>

      <Routes>
        <Route path="/" element={<Home actor={whoami.data} />} />
        <Route path="/board" element={<Board actor={whoami.data} />} />
        <Route path="/projects" element={<Projects actor={whoami.data} />} />
        <Route path="/projects/:slug" element={<ProjectPage actor={whoami.data} />} />
        <Route path="/mine" element={<Mine actor={whoami.data} />} />
        <Route path="/requests/:id" element={<RequestPage actor={whoami.data} />} />
        <Route path="/deliverables" element={<Deliverables />} />
        <Route path="/lead" element={<Lead />} />
        {hasHome ? <Route path="/settings" element={<Settings actor={whoami.data} />} /> : null}
        {hasHome ? <Route path="/settings/:tab" element={<Settings actor={whoami.data} />} /> : null}
        <Route path="/docs" element={<Docs />} />
        <Route path="/docs/*" element={<Docs />} />
        <Route path="*" element={<Home actor={whoami.data} />} />
      </Routes>
    </div>
  );
}

export function App() {
  const [queryClient] = useState(
    () =>
      new QueryClient({
        defaultOptions: {
          queries: {
            retry: false,
            staleTime: 5_000,
          },
        },
      }),
  );

  return (
    <QueryClientProvider client={queryClient}>
      <BrowserRouter>
        <AppShell />
      </BrowserRouter>
    </QueryClientProvider>
  );
}
