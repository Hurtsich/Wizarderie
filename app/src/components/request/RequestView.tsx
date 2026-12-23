import type { ReactNode } from 'react';
import { Link } from 'react-router';
import type { Actor, Choice, Request } from '../../api/types';
import { byActor, t } from '../../i18n';
import { MarkdownText } from '../MarkdownText';
import { when } from './answer';

const muted = { color: 'var(--wz-text-muted)' } as const;
const wrap = { overflowWrap: 'anywhere' } as const;

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="flex min-w-0 flex-col gap-1.5">
      <h3 className="text-xs font-semibold uppercase" style={muted}>
        {title}
      </h3>
      {children}
    </section>
  );
}

function Items({ items, ordered }: { items: string[]; ordered?: boolean }) {
  const List = ordered ? 'ol' : 'ul';
  return (
    <List className={`${ordered ? 'list-decimal' : 'list-disc'} pl-5 text-sm`} style={wrap}>
      {items.map((item, index) => (
        <li key={index}>{item}</li>
      ))}
    </List>
  );
}

/** A link of a form opens outside the page, and only an `http` or `https` address is one (GC19). */
function isWebAddress(url: string): boolean {
  return /^https?:\/\//i.test(url);
}

function OptionBlock({ option }: { option: Choice }) {
  const pros = option.pros ?? [];
  const cons = option.cons ?? [];
  return (
    <li
      data-option-id={option.id}
      data-recommended={option.recommended ? 'true' : undefined}
      className="flex min-w-0 flex-col gap-1 p-2.5 text-sm"
      style={{
        backgroundColor: 'var(--wz-surface-muted)',
        border: `1px solid ${option.recommended ? 'var(--wz-accent)' : 'var(--wz-border)'}`,
        borderRadius: 'var(--wz-radius)',
      }}
    >
      <div className="flex flex-wrap items-center gap-2">
        <span className="font-medium" style={wrap}>
          {option.label}
        </span>
        {option.recommended ? (
          <span
            className="px-1.5 py-0.5 text-xs font-medium"
            style={{
              backgroundColor: 'var(--wz-accent-soft)',
              color: 'var(--wz-accent)',
              borderRadius: 'var(--wz-radius-sm)',
            }}
          >
            {t('request.recommended')}
          </span>
        ) : null}
      </div>
      {option.implies ? (
        <p style={wrap}>
          <span style={muted}>{t('request.implies')} </span>
          {option.implies}
        </p>
      ) : null}
      {pros.length > 0 ? (
        <div>
          <span className="text-xs font-semibold" style={muted}>
            {t('request.pros')}
          </span>
          <Items items={pros} />
        </div>
      ) : null}
      {cons.length > 0 ? (
        <div>
          <span className="text-xs font-semibold" style={muted}>
            {t('request.cons')}
          </span>
          <Items items={cons} />
        </div>
      ) : null}
    </li>
  );
}

/** What a request shows, from its stored form, top to bottom; a part the form leaves out has no heading. */
export function RequestView({ request, actor }: { request: Request; actor: Actor }) {
  const form = request.form;
  // The recommended option comes first; the others keep the order they were asked in.
  const options = [...(form.options ?? [])].sort(
    (a, b) => Number(b.recommended ?? false) - Number(a.recommended ?? false),
  );
  const recommended = options.find((o) => o.recommended);
  const steps = form.steps ?? [];
  const criteria = form.criteria ?? [];
  const links = form.links ?? [];

  return (
    <div className="flex min-w-0 flex-col gap-4">
      <header className="flex min-w-0 flex-col gap-1">
        <div className="flex flex-wrap items-center gap-2 text-xs">
          <span
            data-request-kind={request.kind}
            className="px-1.5 py-0.5 font-medium"
            style={{
              backgroundColor: 'var(--wz-accent-soft)',
              color: 'var(--wz-accent)',
              borderRadius: 'var(--wz-radius-sm)',
            }}
          >
            {t(`request.kind.${request.kind}`)}
          </span>
          <span className="font-mono" style={muted}>
            {t('card.idPrefix', { id: request.id })}
          </span>
        </div>
        <h2 className="text-lg font-semibold" style={wrap}>
          {request.text}
        </h2>
        <p className="text-xs" style={muted}>
          {t(request.asked_by === 'user' && actor.type === 'human' ? 'request.askedFromByYou' : 'request.askedFrom', {
            by: byActor(request.asked_by, actor),
            time: when(request.asked_at),
          })}
          <Link
            to={`/board?card=${request.card_id}`}
            className="ml-1 underline"
            style={{ color: 'var(--wz-accent)' }}
          >
            {t('request.cardLink', { id: request.card_id })}
          </Link>
        </p>
      </header>

      {recommended ? (
        <Section title={t('request.recommended')}>
          <p className="flex flex-wrap gap-x-2 text-sm" style={wrap}>
            <strong>{recommended.label}</strong>
            {form.why ? <span>{form.why}</span> : null}
          </p>
        </Section>
      ) : null}

      {form.context ? (
        <Section title={t('request.context')}>
          <MarkdownText text={form.context} />
        </Section>
      ) : null}

      {options.length > 0 ? (
        <Section title={t('request.options')}>
          <ul className="flex flex-col gap-2">
            {options.map((option) => (
              <OptionBlock key={option.id} option={option} />
            ))}
          </ul>
        </Section>
      ) : null}

      {steps.length > 0 ? (
        <Section title={t('request.steps')}>
          <Items items={steps} ordered />
        </Section>
      ) : null}

      {criteria.length > 0 ? (
        <Section title={t('request.criteria')}>
          <Items items={criteria} />
        </Section>
      ) : null}

      {links.length > 0 ? (
        <Section title={t('request.links')}>
          <ul className="flex flex-col gap-1 text-sm">
            {links.map((link, index) => (
              <li key={index} style={wrap}>
                {isWebAddress(link.url) ? (
                  <a
                    href={link.url}
                    target="_blank"
                    rel="noreferrer noopener"
                    className="underline"
                    style={{ color: 'var(--wz-accent)' }}
                  >
                    {link.text}
                  </a>
                ) : (
                  <span>{link.text}</span>
                )}
              </li>
            ))}
          </ul>
        </Section>
      ) : null}
    </div>
  );
}
