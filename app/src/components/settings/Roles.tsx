import { useState, type CSSProperties } from 'react';
import { useHarnessSheets, useRoles, useSaveRole } from '../../api/hooks';
import type { Role, SaveRoleBody } from '../../api/types';
import { t } from '../../i18n';
import { StateMark } from '../StateMark';
import { RoleForm } from './RoleForm';

const cardStyle: CSSProperties = {
  backgroundColor: 'var(--wz-surface)',
  border: '1px solid var(--wz-border)',
  borderRadius: 'var(--wz-radius-lg)',
  boxShadow: 'var(--wz-shadow-sm)',
};

function sortRoles(roles: Role[]): Role[] {
  return [...roles].sort((a, b) => {
    if (a.builtin !== b.builtin) return a.builtin ? -1 : 1;
    return a.name.localeCompare(b.name);
  });
}

export function Roles({ canEdit }: { canEdit: boolean }) {
  const roles = useRoles();
  const sheets = useHarnessSheets();
  const saveRole = useSaveRole();
  const [editing, setEditing] = useState<string | 'new' | null>(null);

  const harnesses = (sheets.data ?? []).map((s) => s.id);
  const sorted = sortRoles(roles.data ?? []);
  const editingRole =
    editing && editing !== 'new' ? sorted.find((r) => r.name === editing) ?? null : null;

  const handleSave = async (name: string, body: SaveRoleBody) => {
    await saveRole.mutateAsync({ name, body });
    setEditing(null);
  };

  return (
    <section data-settings-tab="roles" className="flex min-w-0 flex-col gap-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3 className="text-base font-semibold" style={{ color: 'var(--wz-text)' }}>
          {t('settings.tabs.roles')}
        </h3>
        {canEdit ? (
          <button
            type="button"
            onClick={() => setEditing('new')}
            className="cursor-pointer px-3 py-1.5 text-xs font-semibold"
            style={{
              backgroundColor: 'var(--wz-accent)',
              color: 'var(--wz-text-inverse)',
              borderRadius: 'var(--wz-radius)',
            }}
          >
            {t('settings.roles.newRole')}
          </button>
        ) : null}
      </div>

      <p className="text-xs" style={{ color: 'var(--wz-text-muted)' }}>
        {t('settings.roles.noDeleteNote')}
      </p>

      {editing === 'new' && canEdit ? (
        <RoleForm
          key="new"
          role={null}
          harnesses={harnesses}
          canEdit={canEdit}
          onSave={handleSave}
          onCancel={() => setEditing(null)}
        />
      ) : null}

      {editingRole ? (
        <RoleForm
          key={editingRole.name}
          role={editingRole}
          harnesses={harnesses}
          canEdit={canEdit}
          onSave={handleSave}
          onCancel={() => setEditing(null)}
        />
      ) : null}

      {roles.isLoading ? (
        <p className="text-sm" style={{ color: 'var(--wz-text-muted)' }}>
          {t('settings.roles.loading')}
        </p>
      ) : roles.isError ? (
        <p role="alert" className="text-sm" style={{ color: 'var(--wz-danger)' }}>
          {t('settings.roles.loadError', { message: roles.error.message })}
        </p>
      ) : sorted.length === 0 ? (
        <p className="text-sm" style={{ color: 'var(--wz-text-muted)' }}>
          {t('settings.roles.empty')}
        </p>
      ) : (
        <ul className="flex min-w-0 flex-col gap-2">
          {sorted.map((role) => (
            <li
              key={role.name}
              data-role-row={role.name}
              className="flex flex-wrap items-center justify-between gap-2 p-3"
              style={cardStyle}
            >
              <div className="flex min-w-0 flex-wrap items-center gap-2">
                <span className="font-mono text-sm font-semibold" style={{ color: 'var(--wz-text)' }}>
                  {role.name}
                </span>
                <span className="text-xs" style={{ color: 'var(--wz-text-muted)' }}>
                  {t(`settings.roles.duty.${role.duty}`)}
                </span>
                <span
                  className="px-1.5 py-0.5 font-mono text-xs"
                  style={{
                    backgroundColor: 'var(--wz-surface-muted)',
                    color: 'var(--wz-text)',
                    borderRadius: 'var(--wz-radius-sm)',
                  }}
                >
                  {role.harness}
                </span>
                {role.model ? (
                  <span className="font-mono text-xs" style={{ color: 'var(--wz-text-muted)' }}>
                    {role.model}
                  </span>
                ) : null}
                {role.builtin ? (
                  <span
                    className="px-1.5 py-0.5 text-xs font-medium"
                    style={{
                      backgroundColor: 'var(--wz-surface-muted)',
                      color: 'var(--wz-text-muted)',
                      borderRadius: 'var(--wz-radius-sm)',
                    }}
                  >
                    {t('settings.roles.builtin')}
                  </span>
                ) : null}
                <span
                  className="inline-flex items-center px-1.5 py-0.5 text-xs font-medium"
                  style={{
                    backgroundColor: role.active ? 'var(--wz-success-soft)' : 'var(--wz-neutral-soft)',
                    color: role.active ? 'var(--wz-success)' : 'var(--wz-neutral)',
                    borderRadius: 'var(--wz-radius-sm)',
                  }}
                >
                  <StateMark shape={role.active ? 'check' : 'square'} />
                  {role.active ? t('settings.roles.active') : t('settings.roles.inactive')}
                </span>
              </div>

              <button
                type="button"
                onClick={() => setEditing(role.name)}
                className="cursor-pointer px-2.5 py-1 text-xs font-medium"
                style={{
                  backgroundColor: 'var(--wz-surface-muted)',
                  color: 'var(--wz-text)',
                  border: '1px solid var(--wz-border)',
                  borderRadius: 'var(--wz-radius)',
                }}
              >
                {canEdit ? t('settings.roles.edit') : t('settings.roles.view')}
              </button>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
