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
import { followServer, setLocale, t, useLocale, type Locale } from './i18n';
import { DisplayMenu } from './components/header/DisplayMenu';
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
import { clearStoredToken, exchangeCode, setStoredToken } from './shell/browser';
import { followServerTheme, setThemePlace } from './theme';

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
  const [codeRejected, setCodeRejected] = useState(false);

  useEffect(() => routeExternalLinks(document, getShell()), []);

  useEffect(() => {
    let active = true;
    void getShell()
      .serverInfo()
      .then((info) => {
        if (!active) return;
        setHasToken(Boolean(info.token));
        setCodeRejected(Boolean(info.codeRejected));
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
  useLocale();
  const settings = useSettings(Boolean(whoami.data));
  const saveLanguage = useSetLanguage();
  const isUser = whoami.data?.type === 'human';
  const serverLanguage = settings.data ? (settings.data.ui_language ?? null) : undefined;
  const serverTheme = settings.data ? (settings.data.ui_theme ?? null) : undefined;
  const serverPlace = settings.data ? (settings.data.ui_location ?? null) : undefined;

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

  // The place is the setting's, for everyone: the sun's hours are the same for every viewer of the page.
  useEffect(() => {
    if (serverPlace !== undefined) setThemePlace(serverPlace);
  }, [serverPlace]);

  const chooseLanguage = (next: Locale) => {
    setLocale(next);
    // Only the user may change a setting; for anyone else the choice stays in the browser.
    if (isUser) saveLanguage.mutate(next);
  };

  const isUnauthorized =
    whoami.error instanceof ApiError && whoami.error.status === 401;

  const handleTokenSubmit = async (e: FormEvent) => {
    e.preventDefault();
    const trimmed = tokenInput.trim();
    if (!trimmed) return;
    // Ten characters are a code of `wzdr open`; a token is far longer.
    if (/^[0-9a-z]{5}[- ]?[0-9a-z]{5}$/i.test(trimmed)) {
      try {
        // The desktop's page is not the server's: the address is the shell's to say.
        await exchangeCode(trimmed, (await getShell().serverInfo()).url);
      } catch {
        setCodeRejected(true);
        return;
      }
    } else {
      setStoredToken(trimmed);
    }
    setCodeRejected(false);
    setTokenRejected(false);
    setHasToken(true);
    setTokenInput('');
    void qc.resetQueries({ queryKey: queryKeys.whoami });
  };

  const handleSwitchToken = () => {
    clearStoredToken();
    setCodeRejected(false);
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
          {codeRejected || isUnauthorized || tokenRejected ? (
            <p role="alert" className="text-sm" style={{ color: 'var(--wz-danger)' }}>
              {codeRejected ? t('auth.codeRejected') : t('auth.invalidToken')}
            </p>
          ) : null}
          <p className="text-sm" style={{ color: 'var(--wz-text)' }}>
            {t('auth.howTo', { command: 'wzdr open' })}
          </p>
          <p className="text-sm" style={{ color: 'var(--wz-text-muted)' }}>
            {t('auth.or')}
          </p>

          <form onSubmit={(e) => void handleTokenSubmit(e)} className="flex flex-col gap-3">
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

        <DisplayMenu
          actor={formatActor(whoami.data)}
          isUser={isUser}
          onLanguage={chooseLanguage}
          onSwitchToken={hasHome ? null : handleSwitchToken}
        />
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
        {hasHome ? <Route path="/settings" element={<Settings actor={whoami.data} onSwitchToken={handleSwitchToken} />} /> : null}
        {hasHome ? <Route path="/settings/:tab" element={<Settings actor={whoami.data} onSwitchToken={handleSwitchToken} />} /> : null}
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
