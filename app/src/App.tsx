import { useEffect, useState, type FormEvent } from 'react';
import { QueryClient, QueryClientProvider, useQueryClient } from '@tanstack/react-query';
import { BrowserRouter, NavLink, Route, Routes } from 'react-router';
import { ApiError } from './api/client';
import { queryKeys, useSetLanguage, useSettings, useWhoami } from './api/hooks';
import type { Actor } from './api/types';
import { followServer, LOCALES, setLocale, t, useLocale, type Locale } from './i18n';
import { Board } from './pages/Board';
import { Lead } from './pages/Lead';
import { getShell } from './shell';
import { clearStoredToken, setStoredToken } from './shell/browser';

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

function AppShell() {
  const qc = useQueryClient();
  const [tokenReady, setTokenReady] = useState(false);
  const [hasToken, setHasToken] = useState(false);
  const [tokenInput, setTokenInput] = useState('');
  const [tokenRejected, setTokenRejected] = useState(false);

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

  useEffect(() => {
    if (serverLanguage !== undefined) followServer(serverLanguage, isUser);
  }, [serverLanguage, isUser]);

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

  return (
    <div className="flex min-h-screen flex-col">
      <header
        className="flex flex-wrap items-center justify-between gap-3 px-4 py-2.5"
        style={{
          backgroundColor: 'var(--wz-surface)',
          borderBottom: '1px solid var(--wz-border)',
        }}
      >
        <div className="flex items-center gap-4">
          <h1 className="text-lg font-semibold" style={{ color: 'var(--wz-text)' }}>
            {t('app.name')}
          </h1>
          <nav aria-label={t('board.title')} className="flex items-center gap-2 text-sm">
            <NavLink
              to="/"
              end
              className="px-2.5 py-1 font-medium"
              style={({ isActive }) => ({
                backgroundColor: isActive ? 'var(--wz-accent-soft)' : 'transparent',
                color: isActive ? 'var(--wz-accent)' : 'var(--wz-text-muted)',
                borderRadius: 'var(--wz-radius)',
              })}
            >
              {t('nav.board')}
            </NavLink>
            <NavLink
              to="/lead"
              className="px-2.5 py-1 font-medium"
              style={({ isActive }) => ({
                backgroundColor: isActive ? 'var(--wz-accent-soft)' : 'transparent',
                color: isActive ? 'var(--wz-accent)' : 'var(--wz-text-muted)',
                borderRadius: 'var(--wz-radius)',
              })}
            >
              {t('nav.lead')}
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
        <Route path="/" element={<Board actor={whoami.data} />} />
        <Route path="/lead" element={<Lead />} />
        <Route path="*" element={<Board actor={whoami.data} />} />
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
