import { useId, useState, type CSSProperties, type FormEvent, type ReactNode } from 'react';
import type { Duty, Role, SaveRoleBody } from '../../api/types';

type Network = Role['network'];
type SandboxMode = Role['sandbox'];
import { t } from '../../i18n';

const inputStyle: CSSProperties = {
  backgroundColor: 'var(--wz-bg)',
  color: 'var(--wz-text)',
  border: '1px solid var(--wz-border-strong)',
  borderRadius: 'var(--wz-radius-sm)',
  maxWidth: '100%',
};

function Field({
  label,
  htmlFor,
  hint,
  error,
  children,
}: {
  label: string;
  htmlFor?: string;
  hint?: string;
  error?: string;
  children: ReactNode;
}) {
  return (
    <div className="flex min-w-0 flex-col gap-1">
      {htmlFor ? (
        <label htmlFor={htmlFor} className="text-xs font-medium" style={{ color: 'var(--wz-text-muted)' }}>
          {label}
        </label>
      ) : (
        <span className="text-xs font-medium" style={{ color: 'var(--wz-text-muted)' }}>
          {label}
        </span>
      )}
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

type RoleFieldError = 'name' | 'harness' | 'max_instances' | 'network' | 'form';

function classifyError(message: string): RoleFieldError {
  const lower = message.toLowerCase();
  if (lower.includes('network') || lower.includes('réseau')) return 'network';
  if (lower.includes('harness') || lower.includes('harnais')) return 'harness';
  if (lower.includes('max_instances') || lower.includes('instance')) return 'max_instances';
  if (lower.includes('name') || lower.includes('nom')) return 'name';
  return 'form';
}

export function RoleForm({
  role,
  harnesses,
  canEdit,
  onSave,
  onCancel,
}: {
  role: Role | null;
  harnesses: string[];
  canEdit: boolean;
  onSave: (name: string, body: SaveRoleBody) => Promise<void>;
  onCancel: () => void;
}) {
  const ids = useId();
  const isNew = role === null;
  const isBuiltin = role?.builtin ?? false;

  const [name, setName] = useState(role?.name ?? '');
  const [duty, setDuty] = useState<Duty>(role?.duty ?? 'work');
  const [harness, setHarness] = useState(role?.harness ?? harnesses[0] ?? '');
  const [model, setModel] = useState(role?.model ?? '');
  const [effort, setEffort] = useState(role?.effort ?? '');
  const [prompt, setPrompt] = useState(role?.prompt ?? '');
  const [skillsText, setSkillsText] = useState((role?.skills ?? []).join(', '));
  const [maxInstances, setMaxInstances] = useState(String(role?.max_instances ?? 1));
  const [network, setNetwork] = useState<Network>(role?.network ?? 'host');
  const [sandbox, setSandbox] = useState<SandboxMode>(role?.sandbox ?? 'enforced');
  const [active, setActive] = useState(role?.active ?? true);
  const [pending, setPending] = useState(false);
  const [fieldErrors, setFieldErrors] = useState<Partial<Record<RoleFieldError, string>>>({});

  const harnessOptions =
    harness && !harnesses.includes(harness) ? [harness, ...harnesses] : harnesses;

  const parsedSkills = skillsText
    .split(',')
    .map((s) => s.trim())
    .filter((s) => s.length > 0);

  const parsedMax = Number.parseInt(maxInstances.trim(), 10);
  const isDirty =
    isNew ||
    role.duty !== duty ||
    role.harness !== harness ||
    (role.model ?? '') !== model.trim() ||
    (role.effort ?? '') !== effort.trim() ||
    role.prompt !== prompt ||
    role.skills.join(',') !== parsedSkills.join(',') ||
    role.max_instances !== parsedMax ||
    role.network !== network ||
    role.sandbox !== sandbox ||
    role.active !== active;

  const handleSubmit = async (e: FormEvent) => {
    e.preventDefault();
    if (!canEdit || pending) return;
    setFieldErrors({});

    const trimmedName = name.trim();
    if (isNew && !trimmedName) {
      setFieldErrors({ name: t('settings.roles.nameRequired') });
      return;
    }
    if (!isNew && !isDirty) {
      return;
    }

    const body: SaveRoleBody = {
      active,
      builtin: isBuiltin,
      duty,
      effort: effort.trim() || null,
      harness,
      max_instances: Number.isFinite(parsedMax) ? parsedMax : 0,
      model: model.trim() || null,
      name: trimmedName,
      network,
      prompt,
      sandbox,
      skills: parsedSkills,
    };

    setPending(true);
    try {
      await onSave(trimmedName, body);
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      const target = classifyError(message);
      setFieldErrors({ [target]: message });
    } finally {
      setPending(false);
    }
  };

  return (
    <form
      data-role-form={role?.name ?? 'new'}
      onSubmit={(e) => void handleSubmit(e)}
      className="flex min-w-0 flex-col gap-3 p-4"
      style={{
        backgroundColor: 'var(--wz-surface)',
        border: '1px solid var(--wz-border-strong)',
        borderRadius: 'var(--wz-radius-lg)',
        boxShadow: 'var(--wz-shadow-sm)',
      }}
    >
      <div className="grid min-w-0 grid-cols-1 gap-3 sm:grid-cols-2">
        <Field label={t('settings.roles.name')} htmlFor={isNew ? `${ids}-name` : undefined} error={fieldErrors.name}>
          {isNew ? (
            <input
              id={`${ids}-name`}
              type="text"
              value={name}
              disabled={!canEdit}
              onChange={(e) => setName(e.target.value)}
              className="w-full px-2.5 py-1.5 font-mono text-sm disabled:cursor-not-allowed disabled:opacity-75"
              style={inputStyle}
            />
          ) : (
            <span className="py-1 font-mono text-sm font-semibold" style={{ color: 'var(--wz-text)' }}>
              {role.name}
            </span>
          )}
        </Field>

        <Field label={t('settings.roles.duty')} htmlFor={!isBuiltin ? `${ids}-duty` : undefined}>
          {isBuiltin ? (
            <span className="py-1 text-sm" style={{ color: 'var(--wz-text)' }}>
              {t(`settings.roles.duty.${duty}`)}
            </span>
          ) : (
            <select
              id={`${ids}-duty`}
              value={duty}
              disabled={!canEdit}
              onChange={(e) => setDuty(e.target.value as Duty)}
              className="w-full px-2.5 py-1.5 text-sm disabled:cursor-not-allowed disabled:opacity-75"
              style={inputStyle}
            >
              <option value="work">{t('settings.roles.duty.work')}</option>
              <option value="review">{t('settings.roles.duty.review')}</option>
            </select>
          )}
        </Field>

        <Field label={t('settings.roles.harness')} htmlFor={`${ids}-harness`} error={fieldErrors.harness}>
          <select
            id={`${ids}-harness`}
            value={harness}
            disabled={!canEdit}
            onChange={(e) => setHarness(e.target.value)}
            className="w-full px-2.5 py-1.5 font-mono text-sm disabled:cursor-not-allowed disabled:opacity-75"
            style={inputStyle}
          >
            {harnessOptions.map((h) => (
              <option key={h} value={h}>
                {h}
              </option>
            ))}
          </select>
        </Field>

        <Field
          label={t('settings.roles.maxInstances')}
          htmlFor={`${ids}-max-instances`}
          error={fieldErrors.max_instances}
        >
          <input
            id={`${ids}-max-instances`}
            type="text"
            inputMode="numeric"
            value={maxInstances}
            disabled={!canEdit}
            onChange={(e) => setMaxInstances(e.target.value)}
            className="w-full px-2.5 py-1.5 font-mono text-sm disabled:cursor-not-allowed disabled:opacity-75"
            style={inputStyle}
          />
        </Field>

        <Field label={t('settings.roles.model')} htmlFor={`${ids}-model`}>
          <input
            id={`${ids}-model`}
            type="text"
            value={model}
            placeholder={t('settings.roles.emptyHarnessOwn')}
            disabled={!canEdit}
            onChange={(e) => setModel(e.target.value)}
            className="w-full px-2.5 py-1.5 font-mono text-sm disabled:cursor-not-allowed disabled:opacity-75"
            style={inputStyle}
          />
        </Field>

        <Field label={t('settings.roles.effort')} htmlFor={`${ids}-effort`}>
          <input
            id={`${ids}-effort`}
            type="text"
            value={effort}
            placeholder={t('settings.roles.emptyHarnessOwn')}
            disabled={!canEdit}
            onChange={(e) => setEffort(e.target.value)}
            className="w-full px-2.5 py-1.5 font-mono text-sm disabled:cursor-not-allowed disabled:opacity-75"
            style={inputStyle}
          />
        </Field>

        <Field label={t('settings.roles.network')} htmlFor={`${ids}-network`} error={fieldErrors.network}>
          <select
            id={`${ids}-network`}
            value={network}
            disabled={!canEdit}
            onChange={(e) => setNetwork(e.target.value as Network)}
            className="w-full px-2.5 py-1.5 text-sm disabled:cursor-not-allowed disabled:opacity-75"
            style={inputStyle}
          >
            <option value="host">{t('settings.roles.network.host')}</option>
            <option value="none">{t('settings.roles.network.none')}</option>
          </select>
        </Field>

        <Field label={t('settings.roles.sandbox')} htmlFor={`${ids}-sandbox`}>
          <select
            id={`${ids}-sandbox`}
            value={sandbox}
            disabled={!canEdit}
            onChange={(e) => setSandbox(e.target.value as SandboxMode)}
            className="w-full px-2.5 py-1.5 text-sm disabled:cursor-not-allowed disabled:opacity-75"
            style={inputStyle}
          >
            <option value="enforced">{t('settings.roles.sandbox.enforced')}</option>
            <option value="off">{t('settings.roles.sandbox.off')}</option>
          </select>
        </Field>
      </div>

      <Field label={t('settings.roles.skills')} htmlFor={`${ids}-skills`} hint={t('settings.roles.skillsHint')}>
        <input
          id={`${ids}-skills`}
          type="text"
          value={skillsText}
          disabled={!canEdit}
          onChange={(e) => setSkillsText(e.target.value)}
          className="w-full px-2.5 py-1.5 font-mono text-sm disabled:cursor-not-allowed disabled:opacity-75"
          style={inputStyle}
        />
      </Field>

      <Field label={t('settings.roles.prompt')} htmlFor={`${ids}-prompt`}>
        <textarea
          id={`${ids}-prompt`}
          rows={3}
          value={prompt}
          disabled={!canEdit}
          onChange={(e) => setPrompt(e.target.value)}
          className="w-full px-2.5 py-1.5 text-sm disabled:cursor-not-allowed disabled:opacity-75"
          style={inputStyle}
        />
      </Field>

      <label className="inline-flex cursor-pointer items-center gap-2 text-sm font-medium" style={{ color: 'var(--wz-text)' }}>
        <input
          id={`${ids}-active`}
          type="checkbox"
          checked={active}
          disabled={!canEdit}
          onChange={(e) => setActive(e.target.checked)}
        />
        <span>{t('settings.roles.active')}</span>
      </label>

      {fieldErrors.form ? (
        <p role="alert" className="text-xs" style={{ color: 'var(--wz-danger)' }}>
          {fieldErrors.form}
        </p>
      ) : null}

      <div className="flex flex-wrap items-center justify-end gap-2">
        <button
          type="button"
          onClick={onCancel}
          className="cursor-pointer px-3 py-1.5 text-xs font-medium"
          style={{
            backgroundColor: 'var(--wz-surface-muted)',
            color: 'var(--wz-text)',
            border: '1px solid var(--wz-border)',
            borderRadius: 'var(--wz-radius)',
          }}
        >
          {t('settings.roles.cancel')}
        </button>
        {canEdit ? (
          <button
            type="submit"
            disabled={pending || (!isNew && !isDirty)}
            className="cursor-pointer px-3 py-1.5 text-xs font-semibold disabled:cursor-not-allowed disabled:opacity-60"
            style={{
              backgroundColor: 'var(--wz-accent)',
              color: 'var(--wz-text-inverse)',
              borderRadius: 'var(--wz-radius)',
            }}
          >
            {t('settings.roles.save')}
          </button>
        ) : null}
      </div>
    </form>
  );
}
