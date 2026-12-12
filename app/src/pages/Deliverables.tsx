import { useMemo, useState } from 'react';
import { Link } from 'react-router';
import { useDeliverables, useProjects } from '../api/hooks';
import type { Deliverable } from '../api/types';
import { actorName, dateLocale, t } from '../i18n';

interface Element {
  name: string;
  files: Deliverable[];
}

interface Domain {
  name: string;
  elements: Element[];
}

/** Domain, then element, then file: the newest delivery first inside an element. */
function group(items: Deliverable[]): Domain[] {
  const domains = new Map<string, Map<string, Deliverable[]>>();
  for (const item of items) {
    const elements = domains.get(item.domain) ?? new Map<string, Deliverable[]>();
    const files = elements.get(item.element) ?? [];
    files.push(item);
    elements.set(item.element, files);
    domains.set(item.domain, elements);
  }
  return [...domains]
    .sort(([a], [b]) => a.localeCompare(b))
    .map(([name, elements]) => ({
      name,
      elements: [...elements]
        .sort(([a], [b]) => a.localeCompare(b))
        .map(([element, files]) => ({
          name: element,
          files: [...files].sort((a, b) => b.delivered_at - a.delivered_at || b.id - a.id),
        })),
    }));
}

function day(ms: number): string {
  return new Date(ms).toLocaleDateString(dateLocale(), {
    year: 'numeric',
    month: '2-digit',
    day: '2-digit',
  });
}

/** What was delivered, by domain and element. The page lists; it opens no file. */
export function Deliverables() {
  const { data: projects = [] } = useProjects();
  const [slug, setSlug] = useState('');
  const [showReplaced, setShowReplaced] = useState(false);
  const active = projects.some((p) => p.slug === slug) ? slug : (projects[0]?.slug ?? '');
  return (
    <main data-page="deliverables" className="flex min-w-0 flex-1 flex-col gap-4 px-4 py-3">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h2 className="text-lg font-semibold">{t('nav.deliverables')}</h2>
        <div className="flex flex-wrap items-center gap-4 text-xs font-medium">
          {projects.length > 0 ? (
            <label className="flex items-center gap-2">
              <span style={{ color: 'var(--wz-text-muted)' }}>{t('board.projectLabel')}</span>
              <select
                aria-label={t('board.projectLabel')}
                value={active}
                onChange={(e) => setSlug(e.target.value)}
                className="px-2.5 py-1 text-sm font-normal"
                style={{
                  backgroundColor: 'var(--wz-surface)',
                  color: 'var(--wz-text)',
                  border: '1px solid var(--wz-border)',
                  borderRadius: 'var(--wz-radius)',
                }}
              >
                {projects.map((project) => (
                  <option key={project.id} value={project.slug}>
                    {project.name}
                  </option>
                ))}
              </select>
            </label>
          ) : null}
          <label className="flex items-center gap-2">
            <input
              type="checkbox"
              checked={showReplaced}
              onChange={(e) => setShowReplaced(e.target.checked)}
            />
            <span>{t('deliverables.showReplaced')}</span>
          </label>
        </div>
      </div>

      {active ? (
        <DeliverableList project={active} all={showReplaced} />
      ) : (
        <p className="text-sm" style={{ color: 'var(--wz-text-muted)' }}>
          {t('board.noProjects')}
        </p>
      )}
    </main>
  );
}

/** The project is named before the list asks: the route refuses a request that names none. */
function DeliverableList({ project, all }: { project: string; all: boolean }) {
  const { data: items = [], isLoading, error } = useDeliverables(project, all);
  const domains = useMemo(() => group(items), [items]);
  return (
    <>
      {error ? (
        <p className="text-sm" style={{ color: 'var(--wz-danger)' }}>
          {t('deliverables.loadError', {
            message: error instanceof Error ? error.message : String(error),
          })}
        </p>
      ) : isLoading ? (
        <p className="text-sm" style={{ color: 'var(--wz-text-muted)' }}>
          {t('deliverables.loading')}
        </p>
      ) : domains.length === 0 ? (
        <p className="text-sm" style={{ color: 'var(--wz-text-muted)' }}>
          {t('deliverables.empty')}
        </p>
      ) : (
        domains.map((domain) => (
          <section
            key={domain.name}
            data-domain={domain.name}
            className="flex min-w-0 flex-col gap-2"
          >
            <h3 className="text-sm font-semibold" style={{ overflowWrap: 'anywhere' }}>
              {domain.name}
            </h3>
            {domain.elements.map((element) => (
              <div
                key={element.name}
                data-element={element.name}
                className="flex min-w-0 flex-col gap-1.5 p-3"
                style={{
                  backgroundColor: 'var(--wz-surface)',
                  border: '1px solid var(--wz-border)',
                  borderRadius: 'var(--wz-radius)',
                }}
              >
                <h4 className="text-xs font-semibold" style={{ overflowWrap: 'anywhere' }}>
                  {element.name}
                </h4>
                <ul className="flex flex-col gap-2">
                  {element.files.map((file) => (
                    <li
                      key={file.id}
                      data-deliverable={file.id}
                      className="flex min-w-0 flex-col gap-0.5 text-xs"
                      style={file.replaced_at != null ? { opacity: 0.7 } : undefined}
                    >
                      <span className="font-mono" style={{ overflowWrap: 'anywhere' }}>
                        {file.file}
                      </span>
                      {file.what ? (
                        <span style={{ overflowWrap: 'anywhere' }}>{file.what}</span>
                      ) : null}
                      <span
                        className="flex flex-wrap items-center gap-x-2"
                        style={{ color: 'var(--wz-text-muted)' }}
                      >
                        <span>{day(file.delivered_at)}</span>
                        <Link
                          to={`/board?card=${file.card_id}`}
                          className="underline"
                          style={{ color: 'var(--wz-accent)' }}
                        >
                          {t('card.idPrefix', { id: file.card_id })}
                        </Link>
                        <span>{actorName(file.delivered_by)}</span>
                        {file.replaced_at != null ? (
                          <span data-badge="replaced" className="font-medium">
                            {t('deliverables.replaced', {
                              date: day(file.replaced_at),
                            })}
                          </span>
                        ) : null}
                      </span>
                    </li>
                  ))}
                </ul>
              </div>
            ))}
          </section>
        ))
      )}
    </>
  );
}
