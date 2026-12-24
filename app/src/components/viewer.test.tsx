import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { cleanup, render } from '@testing-library/react';
import type { ReactNode } from 'react';
import { MemoryRouter } from 'react-router';
import { afterEach, describe, expect, it } from 'vitest';
import type { Actor, Home, Request, Spec } from '../api/types';
import { byActor } from '../i18n';
import { Answers } from './home/Answers';
import { Awaiting } from './home/Awaiting';
import { SpecEditor } from './project/SpecEditor';
import { AnswerShown } from './request/AnswerShown';
import { RequestView } from './request/RequestView';

afterEach(cleanup);

const user: Actor = { type: 'human' };
const lead: Actor = { type: 'lead' };

/** The words of the page for that reader, one space between them. */
function read(node: ReactNode): string {
  const { container } = render(
    <QueryClientProvider client={new QueryClient()}>
      <MemoryRouter>{node}</MemoryRouter>
    </QueryClientProvider>,
  );
  const text = (container.textContent ?? '').replace(/\s+/g, ' ');
  cleanup();
  return text;
}

const request: Request = {
  id: 7,
  card_id: 3,
  kind: 'validation',
  text: 'Is the palette fine?',
  form: {},
  asked_by: 'user',
  asked_at: 1_700_000_000_000,
  answer: { choice: 'approved', values: {} },
  answered_by: 'user',
  answered_at: 1_700_000_100_000,
  applied_by: 'lead',
  applied_at: 1_700_000_200_000,
  applied_note: 'kept',
};

describe('who did it, said to the one who reads', () => {
  it('t05_a_reserved_actor_is_you_to_itself_only', () => {
    expect([byActor('user', user), byActor('user', lead), byActor('user')]).toEqual(['by you', 'by the user', 'by the user']);
    expect([byActor('lead', lead), byActor('lead', user)]).toEqual(['by you', 'by the lead']);
    expect([byActor('system', user), byActor('worker-1', user)]).toEqual(['by the system', 'by worker-1']);
  });

  it('t05_the_page_of_a_request_and_its_answer', () => {
    expect(read(<RequestView request={request} actor={user} />)).toContain('Your request, ');
    expect(read(<RequestView request={request} actor={lead} />)).toContain('Asked by the user, ');
    expect(read(<AnswerShown request={request} actor={lead} />)).toContain('Applied by you on ');
    expect(read(<AnswerShown request={request} actor={user} />)).toContain('Applied by the lead on ');
  });

  it('t05_the_home_page', () => {
    expect(read(<Answers answers={[request as never]} actor={lead} />)).toContain('applied by you');
    expect(read(<Answers answers={[request as never]} actor={user} />)).toContain('applied by the lead');
    const home = {
      count: 1,
      awaiting: { validations: [{ card: { id: 3, title: 'T' }, approved_by: 'lead', lead_validates: false }] },
    } as unknown as Home;
    expect(read(<Awaiting home={home} actor={lead} />)).toContain('approved by you');
    expect(read(<Awaiting home={home} actor={user} />)).toContain('approved by the lead');
  });

  it('t05_the_saved_specification', () => {
    const spec = { version: 1, text: 'x', author: 'user', created_at: 1_700_000_000_000 } as unknown as Spec;
    const of = (actor: Actor) =>
      read(<SpecEditor actor={actor} slug="repo" spec={spec} refresh={() => {}} canEdit archived={false} />);
    expect(of(user)).toContain('Version 1, saved by you on ');
    expect(of(lead)).toContain('Version 1, saved by the user on ');
  });
});
