import { useState } from 'react';
import { Link, useParams } from 'react-router';
import { ApiError } from '../api/client';
import { useAnswerRequest, useMarkApplied, useRequest, useWithdrawRequest } from '../api/hooks';
import type { Actor, RequestAnswer } from '../api/types';
import { mayWithdraw, when } from '../components/request/answer';
import { AnswerForm } from '../components/request/AnswerForm';
import { AnswerShown } from '../components/request/AnswerShown';
import { RequestView } from '../components/request/RequestView';
import { t, useLocale } from '../i18n';

const muted = { color: 'var(--wz-text-muted)' } as const;

function Frame({ id, children }: { id?: string; children: React.ReactNode }) {
  return (
    <main
      data-page="request"
      data-request={id}
      className="mx-auto w-full min-w-0 max-w-3xl flex-1 px-4 py-3"
    >
      {children}
    </main>
  );
}

function Missing({ id }: { id: string }) {
  return (
    <Frame id={id}>
      <p data-request-missing className="text-sm">
        {t('request.notFound', { id })}{' '}
        <Link to="/" className="underline" style={{ color: 'var(--wz-accent)' }}>
          {t('request.backHome')}
        </Link>
      </p>
    </Frame>
  );
}

/** A request's page: what it shows, then its form, or its answer. */
export function RequestPage({ actor }: { actor: Actor }) {
  useLocale();
  const { id } = useParams();
  const requestId = id !== undefined && /^\d+$/.test(id) ? Number(id) : null;
  const request = useRequest(requestId);
  const answer = useAnswerRequest();
  const applied = useMarkApplied();
  const withdraw = useWithdrawRequest();
  const [error, setError] = useState<string | null>(null);

  if (requestId === null) return <Missing id={id ?? ''} />;
  if (request.isPending) {
    return (
      <Frame id={id}>
        <p className="text-sm" style={muted}>
          {t('request.loading')}
        </p>
      </Frame>
    );
  }
  if (request.isError || !request.data) {
    const gone = request.error instanceof ApiError && request.error.status === 404;
    if (gone) return <Missing id={String(requestId)} />;
    return (
      <Frame id={id}>
        <p role="alert" className="text-sm" style={{ color: 'var(--wz-danger)' }}>
          {request.error instanceof Error ? request.error.message : t('request.loadFailed')}
        </p>
      </Frame>
    );
  }

  const req = request.data;
  const open = req.answered_at == null && req.withdrawn_at == null;
  const reason = (e: unknown) => (e instanceof Error ? e.message : String(e));

  const send = async (body: RequestAnswer) => {
    setError(null);
    try {
      await answer.mutateAsync({ requestId: req.id, body });
    } catch (e) {
      setError(reason(e));
      throw e;
    }
  };
  const markApplied = async (note: string) => {
    setError(null);
    try {
      await applied.mutateAsync({ requestId: req.id, body: note ? { note } : {} });
    } catch (e) {
      setError(reason(e));
      throw e;
    }
  };
  const takeBack = async () => {
    setError(null);
    try {
      await withdraw.mutateAsync(req.id);
    } catch (e) {
      setError(reason(e));
    }
  };

  // An agent of the card applies the answer itself: its next session is told the answer and told
  // to say what it did with it. The page offers the marking only when nobody else will do it.
  const mayMark =
    (actor.type === 'human' || actor.type === 'lead') && !(req.agent_applies ?? false);

  return (
    <Frame id={id}>
      <div className="flex min-w-0 flex-col gap-4">
        <RequestView request={req} actor={actor} />

        {open && actor.type === 'human' ? <AnswerForm request={req} onSend={send} error={error} /> : null}

        {open && actor.type !== 'human' ? (
          <p data-waiting className="text-sm" style={muted}>
            {t('request.waiting')}
          </p>
        ) : null}

        {req.answered_at != null ? (
          <AnswerShown request={req} actor={actor} onApplied={mayMark ? markApplied : undefined} error={error} />
        ) : null}

        {req.withdrawn_at != null ? (
          <p data-withdrawn className="text-sm" style={muted}>
            {t('request.withdrawnDate', { time: when(req.withdrawn_at) })}
          </p>
        ) : null}

        {mayWithdraw(actor, req) ? (
          <div>
            <button
              type="button"
              onClick={() => void takeBack()}
              className="cursor-pointer text-sm underline"
              style={muted}
            >
              {t('request.withdraw')}
            </button>
          </div>
        ) : null}
        {open && actor.type !== 'human' && error ? (
          <p role="alert" className="text-sm" style={{ color: 'var(--wz-danger)' }}>
            {error}
          </p>
        ) : null}
      </div>
    </Frame>
  );
}
