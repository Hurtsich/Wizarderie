import { useId, useState, useSyncExternalStore, type CSSProperties, type ReactNode } from 'react';
import { useProjects, useSetSetting, useSettings } from '../../api/hooks';
import type { CrossHarness, Settings } from '../../api/types';
import { followServer, setLocale, t, useLocale, type Locale } from '../../i18n';
import {
  getThemeMode,
  setThemeMode,
  setThemePlace,
  subscribeTheme,
  type ThemeMode,
} from '../../theme';

const cardStyle: CSSProperties = {
  backgroundColor: 'var(--wz-surface)',
  border: '1px solid var(--wz-border)',
  borderRadius: 'var(--wz-radius-lg)',
  boxShadow: 'var(--wz-shadow-sm)',
};

const inputStyle: CSSProperties = {
  backgroundColor: 'var(--wz-bg)',
  color: 'var(--wz-text)',
  border: '1px solid var(--wz-border-strong)',
  borderRadius: 'var(--wz-radius-sm)',
  maxWidth: '100%',
};

function FieldRow({
  label,
  htmlFor,
  hint,
  error,
  children,
}: {
  label: string;
  htmlFor: string;
  hint?: string;
  error?: string;
  children: ReactNode;
}) {
  return (
    <div className="flex min-w-0 flex-col gap-1">
      <label htmlFor={htmlFor} className="text-xs font-medium" style={{ color: 'var(--wz-text-muted)' }}>
        {label}
      </label>
      {children}
      {hint ? (
        <p className="text-xs" style={{ color: 'var(--wz-text-muted)' }}>
          {hint}
        </p>
      ) : null}
      <div className="min-h-5">
        {error ? (
          <p role="alert" className="text-xs" style={{ color: 'var(--wz-danger)' }}>
            {error}
          </p>
        ) : null}
      </div>
    </div>
  );
}

function BlurTextField({
  id,
  value,
  canEdit,
  inputMode,
  placeholder,
  mono,
  onSave,
  onRevert,
}: {
  id: string;
  value: string;
  canEdit: boolean;
  inputMode?: 'numeric' | 'decimal' | 'text';
  placeholder?: string;
  mono?: boolean;
  onSave: (next: string) => Promise<void>;
  onRevert?: () => void;
}) {
  const [draft, setDraft] = useState(value);
  const [prevValue, setPrevValue] = useState(value);
  if (value !== prevValue) {
    setPrevValue(value);
    setDraft(value);
  }

  return (
    <input
      id={id}
      type="text"
      inputMode={inputMode}
      value={draft}
      placeholder={placeholder}
      disabled={!canEdit}
      onChange={(e) => setDraft(e.target.value)}
      onBlur={() => {
        if (!canEdit) return;
        if (draft === value) {
          onRevert?.();
          return;
        }
        void onSave(draft);
      }}
      className="w-full px-2.5 py-1.5 text-sm disabled:cursor-not-allowed disabled:opacity-75"
      style={{
        ...inputStyle,
        fontFamily: mono ? 'var(--wz-font-mono)' : undefined,
      }}
    />
  );
}

/**
 * A length of time in hours and minutes; the setting stays in seconds. Seconds have a field of their own only
 * when the value holds some, so that leaving the fields rounds nothing. Saved when the focus leaves them all.
 */
function DurationField({
  id,
  secs,
  canEdit,
  onSave,
  onRevert,
}: {
  id: string;
  secs: number;
  canEdit: boolean;
  onSave: (next: string) => Promise<void>;
  onRevert: () => void;
}) {
  const split = (total: number) => [
    String(Math.floor(total / 3600)),
    String(Math.floor((total % 3600) / 60)),
    String(total % 60),
  ];
  const [draft, setDraft] = useState(() => split(secs));
  const [previous, setPrevious] = useState(secs);
  if (secs !== previous) {
    setPrevious(secs);
    setDraft(split(secs));
  }
  const units = ['hours', 'minutes', ...(secs % 60 === 0 ? [] : ['seconds'])];

  const leave = () => {
    if (!canEdit) return;
    // A field that is not a whole number goes to the server as typed, and its refusal is shown.
    const typed = draft.map((part) => (part.trim() === '' ? '0' : part.trim()));
    const whole = typed.every((part) => /^\d+$/.test(part));
    const total = Number(typed[0]) * 3600 + Number(typed[1]) * 60 + Number(typed[2]);
    if (whole && total === secs) {
      onRevert();
      return;
    }
    void onSave(whole ? String(total) : (typed.find((part) => !/^\d+$/.test(part)) as string));
  };

  return (
    <div
      className="flex flex-wrap items-center gap-2"
      onBlur={(e) => {
        if (!e.currentTarget.contains(e.relatedTarget)) leave();
      }}
    >
      {units.map((unit, index) => (
        <label key={unit} className="flex items-center gap-1 text-xs" style={{ color: 'var(--wz-text-muted)' }}>
          <input
            id={index === 0 ? id : `${id}-${unit}`}
            type="text"
            inputMode="numeric"
            value={draft[index]}
            disabled={!canEdit}
            onChange={(e) => setDraft(draft.map((part, i) => (i === index ? e.target.value : part)))}
            className="w-16 px-2.5 py-1.5 text-sm disabled:cursor-not-allowed disabled:opacity-75"
            style={{ ...inputStyle, fontFamily: 'var(--wz-font-mono)' }}
          />
          {t(`settings.general.${unit}`)}
        </label>
      ))}
    </div>
  );
}

function projectLabel(name: string, slug: string): string {
  return `${name} (${slug})`;
}

function GeneralForm({ settings, canEdit }: { settings: Settings; canEdit: boolean }) {
  const ids = useId();
  useLocale();
  const themeMode = useSyncExternalStore(subscribeTheme, getThemeMode);
  const projects = useProjects();
  const setSetting = useSetSetting();
  const [errors, setErrors] = useState<Record<string, string>>({});

  const clearError = (key: string) =>
    setErrors((prev) => {
      if (!(key in prev)) return prev;
      const next = { ...prev };
      delete next[key];
      return next;
    });

  const saveKey = async (key: string, value: string): Promise<boolean> => {
    if (!canEdit) return false;
    clearError(key);
    try {
      await setSetting.mutateAsync({ key, value });
      return true;
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      setErrors((prev) => ({ ...prev, [key]: message }));
      return false;
    }
  };

  const activeProjects = (projects.data ?? []).filter((p) => p.archived_at == null);

  return (
    <div className="flex min-w-0 flex-col gap-4">
      <section className="flex min-w-0 flex-col gap-3 p-4" style={cardStyle}>
        <h4 className="text-xs font-semibold uppercase" style={{ color: 'var(--wz-text-muted)' }}>
          {t('settings.general.groupDispatcher')}
        </h4>

        <div className="flex min-w-0 flex-col gap-1">
          <label className="inline-flex cursor-pointer items-center gap-2 text-sm font-medium" style={{ color: 'var(--wz-text)' }}>
            <input
              id={`${ids}-paused`}
              type="checkbox"
              checked={settings.paused}
              disabled={!canEdit}
              onChange={(e) => {
                if (!canEdit) return;
                void saveKey('dispatcher.paused', e.target.checked ? 'on' : 'off');
              }}
            />
            <span>{t('settings.general.paused')}</span>
          </label>
          <p className="text-xs" style={{ color: 'var(--wz-text-muted)' }}>
            {t('settings.general.pausedHint')}
          </p>
          <div className="min-h-5">
            {errors['dispatcher.paused'] ? (
              <p role="alert" className="text-xs" style={{ color: 'var(--wz-danger)' }}>
                {errors['dispatcher.paused']}
              </p>
            ) : null}
          </div>
        </div>

        <div className="grid min-w-0 grid-cols-1 gap-3 sm:grid-cols-2">
          <FieldRow
            label={t('settings.general.maxRuns')}
            htmlFor={`${ids}-max-runs`}
            error={errors['dispatcher.max_runs']}
          >
            <BlurTextField
              id={`${ids}-max-runs`}
              value={String(settings.max_runs)}
              canEdit={canEdit}
              inputMode="numeric"
              mono
              onSave={async (next) => {
                await saveKey('dispatcher.max_runs', next.trim());
              }}
              onRevert={() => clearError('dispatcher.max_runs')}
            />
          </FieldRow>

          <FieldRow
            label={t('settings.general.runMaxSecs')}
            htmlFor={`${ids}-run-max-secs`}
            error={errors['run.max_secs']}
          >
            <DurationField
              id={`${ids}-run-max-secs`}
              secs={settings.run_max_secs}
              canEdit={canEdit}
              onSave={async (next) => {
                await saveKey('run.max_secs', next);
              }}
              onRevert={() => clearError('run.max_secs')}
            />
          </FieldRow>

          <FieldRow
            label={t('settings.general.verifyMaxSecs')}
            htmlFor={`${ids}-verify-max-secs`}
            error={errors['merge.verify_max_secs']}
          >
            <DurationField
              id={`${ids}-verify-max-secs`}
              secs={settings.verify_max_secs}
              canEdit={canEdit}
              onSave={async (next) => {
                await saveKey('merge.verify_max_secs', next);
              }}
              onRevert={() => clearError('merge.verify_max_secs')}
            />
          </FieldRow>

          <FieldRow
            label={t('settings.general.keepDays')}
            htmlFor={`${ids}-keep-days`}
            error={errors['runs.keep_days']}
          >
            <BlurTextField
              id={`${ids}-keep-days`}
              value={String(settings.keep_days)}
              canEdit={canEdit}
              inputMode="numeric"
              mono
              onSave={async (next) => {
                await saveKey('runs.keep_days', next.trim());
              }}
              onRevert={() => clearError('runs.keep_days')}
            />
          </FieldRow>
        </div>
      </section>

      <section className="flex min-w-0 flex-col gap-3 p-4" style={cardStyle}>
        <h4 className="text-xs font-semibold uppercase" style={{ color: 'var(--wz-text-muted)' }}>
          {t('settings.general.groupReview')}
        </h4>

        <div className="flex min-w-0 flex-col gap-1">
          <label className="inline-flex cursor-pointer items-center gap-2 text-sm font-medium" style={{ color: 'var(--wz-text)' }}>
            <input
              id={`${ids}-delegation`}
              type="checkbox"
              checked={settings.delegation}
              disabled={!canEdit}
              onChange={(e) => {
                if (!canEdit) return;
                void saveKey('delegation', e.target.checked ? 'on' : 'off');
              }}
            />
            <span>{t('settings.general.delegation')}</span>
          </label>
          <p className="text-xs" style={{ color: 'var(--wz-text-muted)' }}>
            {t('settings.general.delegationHint')}
          </p>
          <div className="min-h-5">
            {errors.delegation ? (
              <p role="alert" className="text-xs" style={{ color: 'var(--wz-danger)' }}>
                {errors.delegation}
              </p>
            ) : null}
          </div>
        </div>

        <FieldRow
          label={t('settings.general.crossHarness')}
          htmlFor={`${ids}-cross-harness`}
          hint={t('settings.general.crossHarnessHint')}
          error={errors['review.cross_harness']}
        >
          <select
            id={`${ids}-cross-harness`}
            value={settings.cross_harness}
            disabled={!canEdit}
            onChange={(e) => {
              if (!canEdit) return;
              const next = e.target.value as CrossHarness;
              if (next === settings.cross_harness) return;
              void saveKey('review.cross_harness', next);
            }}
            className="w-full px-2.5 py-1.5 text-sm disabled:cursor-not-allowed disabled:opacity-75"
            style={inputStyle}
          >
            <option value="off">{t('settings.general.crossHarness.off')}</option>
            <option value="prefer">{t('settings.general.crossHarness.prefer')}</option>
            <option value="require">{t('settings.general.crossHarness.require')}</option>
          </select>
        </FieldRow>
      </section>

      <section className="flex min-w-0 flex-col gap-3 p-4" style={cardStyle}>
        <h4 className="text-xs font-semibold uppercase" style={{ color: 'var(--wz-text-muted)' }}>
          {t('settings.general.groupInterface')}
        </h4>

        <div className="grid min-w-0 grid-cols-1 gap-3 sm:grid-cols-2">
          <FieldRow
            label={t('settings.general.language')}
            htmlFor={`${ids}-language`}
            error={errors['ui.language']}
          >
            <select
              id={`${ids}-language`}
              value={settings.ui_language ?? ''}
              disabled={!canEdit}
              onChange={(e) => {
                if (!canEdit) return;
                const next = e.target.value;
                if (next === (settings.ui_language ?? '')) return;
                if (next === 'en' || next === 'fr') {
                  setLocale(next as Locale);
                } else {
                  followServer(null, true);
                }
                void saveKey('ui.language', next);
              }}
              className="w-full px-2.5 py-1.5 text-sm disabled:cursor-not-allowed disabled:opacity-75"
              style={inputStyle}
            >
              <option value="">{t('settings.general.languageSystem')}</option>
              <option value="en">{t('language.en')}</option>
              <option value="fr">{t('language.fr')}</option>
            </select>
          </FieldRow>

          <FieldRow
            label={t('settings.general.theme')}
            htmlFor={`${ids}-theme`}
            error={errors['ui.theme']}
          >
            <select
              id={`${ids}-theme`}
              value={themeMode}
              disabled={!canEdit}
              onChange={(e) => {
                if (!canEdit) return;
                const next = e.target.value as ThemeMode;
                if (next === (settings.ui_theme ?? 'auto') && next === themeMode) return;
                setThemeMode(next);
                void saveKey('ui.theme', next);
              }}
              className="w-full px-2.5 py-1.5 text-sm disabled:cursor-not-allowed disabled:opacity-75"
              style={inputStyle}
            >
              <option value="auto">{t('theme.auto')}</option>
              <option value="light">{t('theme.light')}</option>
              <option value="dark">{t('theme.dark')}</option>
            </select>
          </FieldRow>
        </div>

        <FieldRow
          label={t('settings.general.location')}
          htmlFor={`${ids}-location`}
          hint={t('settings.general.locationHint')}
          error={errors['ui.location']}
        >
          <BlurTextField
            id={`${ids}-location`}
            value={settings.ui_location ?? ''}
            canEdit={canEdit}
            inputMode="decimal"
            placeholder={t('settings.general.locationPlaceholder')}
            mono
            onSave={async (next) => {
              const trimmed = next.trim();
              const ok = await saveKey('ui.location', trimmed);
              if (ok) {
                setThemePlace(trimmed || null);
              }
            }}
            onRevert={() => clearError('ui.location')}
          />
        </FieldRow>
      </section>

      <section className="flex min-w-0 flex-col gap-3 p-4" style={cardStyle}>
        <h4 className="text-xs font-semibold uppercase" style={{ color: 'var(--wz-text-muted)' }}>
          {t('settings.general.groupLead')}
        </h4>

        <FieldRow
          label={t('settings.general.leadProject')}
          htmlFor={`${ids}-lead-project`}
          error={errors['lead.project']}
        >
          <select
            id={`${ids}-lead-project`}
            value={settings.lead_project ?? ''}
            disabled={!canEdit}
            onChange={(e) => {
              if (!canEdit) return;
              const next = e.target.value;
              if (next === (settings.lead_project ?? '')) return;
              void saveKey('lead.project', next);
            }}
            className="w-full px-2.5 py-1.5 text-sm disabled:cursor-not-allowed disabled:opacity-75"
            style={inputStyle}
          >
            <option value="">{t('settings.general.leadProjectAuto')}</option>
            {activeProjects.map((project) => (
              <option key={project.slug} value={project.slug}>
                {projectLabel(project.name, project.slug)}
              </option>
            ))}
          </select>
        </FieldRow>
      </section>
    </div>
  );
}

export function General({
  canEdit,
  onSwitchToken,
}: {
  canEdit: boolean;
  onSwitchToken?: () => void;
}) {
  const settings = useSettings();

  return (
    <section data-settings-tab="general" className="flex min-w-0 flex-col gap-4">
      <h3 className="text-base font-semibold" style={{ color: 'var(--wz-text)' }}>
        {t('settings.tabs.general')}
      </h3>

      {settings.isLoading ? (
        <p className="text-sm" style={{ color: 'var(--wz-text-muted)' }}>
          {t('settings.general.loading')}
        </p>
      ) : settings.isError ? (
        <p role="alert" className="text-sm" style={{ color: 'var(--wz-danger)' }}>
          {t('settings.general.loadError', { message: settings.error.message })}
        </p>
      ) : settings.data ? (
        <GeneralForm settings={settings.data} canEdit={canEdit} />
      ) : null}

      {onSwitchToken ? (
        <section className="flex min-w-0 flex-col items-start gap-2 p-4" style={cardStyle}>
          <h4 className="text-xs font-semibold uppercase" style={{ color: 'var(--wz-text-muted)' }}>
            {t('settings.general.groupSession')}
          </h4>
          <p className="text-xs" style={{ color: 'var(--wz-text-muted)' }}>
            {t('settings.general.sessionHint')}
          </p>
          <button
            type="button"
            onClick={onSwitchToken}
            className="cursor-pointer px-2.5 py-1.5 text-sm font-medium"
            style={inputStyle}
          >
            {t('auth.changeToken')}
          </button>
        </section>
      ) : null}
    </section>
  );
}
