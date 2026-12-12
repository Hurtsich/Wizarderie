import { useEffect } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { api } from './client';
import { follow } from './stream';
import type {
  Actor,
  AppliedBody,
  BoardEvent,
  Card,
  CardDetail,
  CardPatch,
  Comment,
  CommentBody,
  CreateCardBody,
  Deliverable,
  DispatcherStatus,
  FreezeCardBody,
  Home,
  Logbook,
  MessageRunBody,
  MessageRunResponse,
  MoveCardBody,
  NewNote,
  NewRequest,
  Note,
  OkResponse,
  Project,
  PromoteNote,
  ProposalBody,
  ReadMentionsBody,
  ReadMentionsReply,
  Request,
  RequestAnswer,
  ReviewCardBody,
  Role,
  Run,
  Settings,
  WhyResponse,
} from './types';

export const queryKeys = {
  whoami: ['whoami'] as const,
  projects: ['projects'] as const,
  roles: ['roles'] as const,
  settings: ['settings'] as const,
  dispatcher: ['dispatcher'] as const,
  activeRuns: ['runs', 'active'] as const,
  cards: (project?: string) => ['cards', project ?? 'all'] as const,
  card: (id: number) => ['card', id] as const,
  cardComments: (id: number) => ['card', id, 'comments'] as const,
  cardRuns: (id: number) => ['card', id, 'runs'] as const,
  cardRequests: (id: number) => ['card', id, 'requests'] as const,
  request: (id: number) => ['request', id] as const,
  cardWhy: (id: number) => ['card', id, 'why'] as const,
  runLog: (id: number) => ['run', id, 'log'] as const,
  requests: (openOnly: boolean) => ['requests', openOnly] as const,
  home: ['home'] as const,
  logbook: (hours: number) => ['logbook', hours] as const,
  logbooks: ['logbook'] as const,
  notes: ['notes'] as const,
  myCards: ['cards', 'mine'] as const,
  deliverables: (project: string | null, all: boolean) =>
    ['deliverables', project ?? 'all', all] as const,
};

export function useWhoami(enabled = true) {
  return useQuery({
    queryKey: queryKeys.whoami,
    queryFn: () => api<Actor>('GET', '/api/whoami'),
    enabled,
    retry: false,
  });
}

export function useProjects(enabled = true) {
  return useQuery({
    queryKey: queryKeys.projects,
    queryFn: () => api<Project[]>('GET', '/api/projects'),
    enabled,
  });
}

export function useRoles(enabled = true) {
  return useQuery({
    queryKey: queryKeys.roles,
    queryFn: () => api<Role[]>('GET', '/api/roles'),
    enabled,
  });
}

export function useSettings(enabled = true) {
  return useQuery({
    queryKey: queryKeys.settings,
    queryFn: () => api<Settings>('GET', '/api/settings'),
    enabled,
  });
}

/** Keeps the user's language with the board's settings. */
export function useSetLanguage() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (value: string) => api<Settings>('PUT', '/api/settings/ui.language', { value }),
    onSuccess: (settings) => {
      qc.setQueryData(queryKeys.settings, settings);
    },
  });
}

/** Changes one setting; only the user may. The reply is the whole of the settings. */
export function useSetSetting() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ key, value }: { key: string; value: string }) =>
      api<Settings>('PUT', `/api/settings/${encodeURIComponent(key)}`, { value }),
    onSuccess: (settings) => {
      qc.setQueryData(queryKeys.settings, settings);
      void qc.invalidateQueries({ queryKey: queryKeys.home });
    },
  });
}

/** What waits for the user: asked of the user's and the lead's pages only (an agent has no home). */
export function useHome(enabled = true) {
  return useQuery({
    queryKey: queryKeys.home,
    queryFn: () => api<Home>('GET', '/api/home'),
    enabled,
  });
}

export function useLogbook(hours: 12 | 24 | 72) {
  return useQuery({
    queryKey: queryKeys.logbook(hours),
    queryFn: () => api<Logbook>('GET', `/api/logbook?hours=${hours}`),
  });
}

export function useNotes() {
  return useQuery({
    queryKey: queryKeys.notes,
    queryFn: () => api<Note[]>('GET', '/api/notes?open=true'),
  });
}

export function useAddNote() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (body: NewNote) => api<Note>('POST', '/api/notes', body),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: queryKeys.notes });
    },
  });
}

export function usePromoteNote() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, body }: { id: number; body: PromoteNote }) =>
      api<Note>('POST', `/api/notes/${id}/card`, body),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: queryKeys.notes });
      void qc.invalidateQueries({ queryKey: ['cards'] });
    },
  });
}

export function useDiscardNote() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: number) => api<Note>('POST', `/api/notes/${id}/discard`),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: queryKeys.notes });
    },
  });
}

/** Marks the mentions of a card (or all of them) as read. */
export function useReadMentions() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (body: ReadMentionsBody) =>
      api<ReadMentionsReply>('POST', '/api/mentions/read', body),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: queryKeys.home });
    },
  });
}

/** The cards held by the user: assigned to them, or waiting for their review. */
export function useMyCards() {
  return useQuery({
    queryKey: queryKeys.myCards,
    queryFn: () => api<Card[]>('GET', '/api/cards?holder=user'),
  });
}

export function useDeliverables(project: string | null, all: boolean) {
  const params = new URLSearchParams();
  if (project) params.set('project', project);
  if (all) params.set('all', '1');
  const qs = params.size > 0 ? `?${params.toString()}` : '';
  return useQuery({
    queryKey: queryKeys.deliverables(project, all),
    queryFn: () => api<Deliverable[]>('GET', `/api/deliverables${qs}`),
  });
}

export function useDispatcher(enabled = true) {
  return useQuery({
    queryKey: queryKeys.dispatcher,
    queryFn: () => api<DispatcherStatus>('GET', '/api/dispatcher'),
    enabled,
  });
}

export function useActiveRuns(enabled = true) {
  return useQuery({
    queryKey: queryKeys.activeRuns,
    queryFn: () => api<Run[]>('GET', '/api/runs?active=true'),
    enabled,
  });
}

export function useCards(project?: string, enabled = true) {
  const qs = project ? `?project=${encodeURIComponent(project)}` : '';
  return useQuery({
    queryKey: queryKeys.cards(project),
    queryFn: () => api<Card[]>('GET', `/api/cards${qs}`),
    enabled,
  });
}

export function useCard(id: number | null) {
  return useQuery({
    queryKey: queryKeys.card(id ?? -1),
    queryFn: () => api<CardDetail>('GET', `/api/cards/${id}`),
    enabled: id !== null,
  });
}

export function useCardComments(id: number | null) {
  return useQuery({
    queryKey: queryKeys.cardComments(id ?? -1),
    queryFn: () => api<Comment[]>('GET', `/api/cards/${id}/comments`),
    enabled: id !== null,
  });
}

export function useCardRuns(id: number | null) {
  return useQuery({
    queryKey: queryKeys.cardRuns(id ?? -1),
    queryFn: () => api<Run[]>('GET', `/api/cards/${id}/runs`),
    enabled: id !== null,
  });
}

export function useCardRequests(id: number | null) {
  return useQuery({
    queryKey: queryKeys.cardRequests(id ?? -1),
    queryFn: () => api<Request[]>('GET', `/api/cards/${id}/requests`),
    enabled: id !== null,
  });
}

export function useCardWhy(id: number | null) {
  return useQuery({
    queryKey: queryKeys.cardWhy(id ?? -1),
    queryFn: () => api<WhyResponse>('GET', `/api/cards/${id}/why`),
    enabled: id !== null,
  });
}

export function useRunLog(id: number | null, tail = 200) {
  return useQuery({
    queryKey: queryKeys.runLog(id ?? -1),
    queryFn: () => api<string[]>('GET', `/api/runs/${id}/log?tail=${tail}`),
    enabled: id !== null,
  });
}

export function useCreateCard() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (body: CreateCardBody) => api<Card>('POST', '/api/cards', body),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: ['cards'] });
      void qc.invalidateQueries({ queryKey: queryKeys.dispatcher });
    },
  });
}

export function useUpdateCard() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, patch }: { id: number; patch: CardPatch }) =>
      api<Card>('PATCH', `/api/cards/${id}`, patch),
    onSuccess: (_card, { id }) => {
      void qc.invalidateQueries({ queryKey: ['cards'] });
      void qc.invalidateQueries({ queryKey: queryKeys.card(id) });
      void qc.invalidateQueries({ queryKey: queryKeys.cardWhy(id) });
    },
  });
}

export function useMoveCard() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, body }: { id: number; body: MoveCardBody }) =>
      api<Card>('POST', `/api/cards/${id}/move`, body),
    onSuccess: async (_card, { id }) => {
      await qc.invalidateQueries({ queryKey: ['cards'] });
      void qc.invalidateQueries({ queryKey: queryKeys.card(id) });
      void qc.invalidateQueries({ queryKey: queryKeys.cardWhy(id) });
      void qc.invalidateQueries({ queryKey: queryKeys.dispatcher });
    },
  });
}

export function useTakeCard() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: number) => api<Card>('POST', `/api/cards/${id}/take`),
    onSuccess: (_card, id) => {
      void qc.invalidateQueries({ queryKey: ['cards'] });
      void qc.invalidateQueries({ queryKey: queryKeys.card(id) });
      void qc.invalidateQueries({ queryKey: queryKeys.cardWhy(id) });
    },
  });
}

export function useReviewCard() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, body }: { id: number; body: ReviewCardBody }) =>
      api<Card>('POST', `/api/cards/${id}/review`, body),
    onSuccess: (_card, { id }) => {
      void qc.invalidateQueries({ queryKey: ['cards'] });
      void qc.invalidateQueries({ queryKey: queryKeys.card(id) });
      void qc.invalidateQueries({ queryKey: queryKeys.cardComments(id) });
      void qc.invalidateQueries({ queryKey: queryKeys.cardWhy(id) });
      void qc.invalidateQueries({ queryKey: queryKeys.dispatcher });
    },
  });
}

export function useFreezeCard() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, body }: { id: number; body: FreezeCardBody }) =>
      api<Card>('POST', `/api/cards/${id}/freeze`, body),
    onSuccess: (_card, { id }) => {
      void qc.invalidateQueries({ queryKey: ['cards'] });
      void qc.invalidateQueries({ queryKey: queryKeys.card(id) });
      void qc.invalidateQueries({ queryKey: queryKeys.cardWhy(id) });
    },
  });
}

export function useUnfreezeCard() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: number) => api<Card>('POST', `/api/cards/${id}/unfreeze`),
    onSuccess: (_card, id) => {
      void qc.invalidateQueries({ queryKey: ['cards'] });
      void qc.invalidateQueries({ queryKey: queryKeys.card(id) });
      void qc.invalidateQueries({ queryKey: queryKeys.cardWhy(id) });
    },
  });
}

export function useRelaunchCard() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: number) => api<Card>('POST', `/api/cards/${id}/relaunch`),
    onSuccess: (_card, id) => {
      void qc.invalidateQueries({ queryKey: ['cards'] });
      void qc.invalidateQueries({ queryKey: queryKeys.card(id) });
      void qc.invalidateQueries({ queryKey: queryKeys.cardWhy(id) });
    },
  });
}

export function useArchiveCard() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: number) => api<Card>('POST', `/api/cards/${id}/archive`),
    onSuccess: (_card, id) => {
      void qc.invalidateQueries({ queryKey: ['cards'] });
      void qc.invalidateQueries({ queryKey: queryKeys.card(id) });
    },
  });
}

export function useTriageProposal() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, body }: { id: number; body: ProposalBody }) =>
      api<Card>('POST', `/api/cards/${id}/proposal`, body),
    onSuccess: async (_card, { id }) => {
      await qc.invalidateQueries({ queryKey: ['cards'] });
      void qc.invalidateQueries({ queryKey: queryKeys.card(id) });
      void qc.invalidateQueries({ queryKey: queryKeys.cardWhy(id) });
      void qc.invalidateQueries({ queryKey: queryKeys.dispatcher });
    },
  });
}

export function usePostComment() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, body }: { id: number; body: CommentBody }) =>
      api<Comment>('POST', `/api/cards/${id}/comments`, body),
    onSuccess: (_comment, { id }) => {
      void qc.invalidateQueries({ queryKey: queryKeys.card(id) });
      void qc.invalidateQueries({ queryKey: queryKeys.cardComments(id) });
    },
  });
}

export function useAskRequest() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, body }: { id: number; body: NewRequest }) =>
      api<Request>('POST', `/api/cards/${id}/requests`, body),
    onSuccess: (_req, { id }) => {
      void qc.invalidateQueries({ queryKey: ['cards'] });
      void qc.invalidateQueries({ queryKey: queryKeys.card(id) });
      void qc.invalidateQueries({ queryKey: queryKeys.cardRequests(id) });
      void qc.invalidateQueries({ queryKey: queryKeys.cardWhy(id) });
      void qc.invalidateQueries({ queryKey: queryKeys.dispatcher });
    },
  });
}

export function useStopRun() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (runId: number) => api<OkResponse>('POST', `/api/runs/${runId}/stop`),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: ['cards'] });
      void qc.invalidateQueries({ queryKey: ['card'] });
      void qc.invalidateQueries({ queryKey: queryKeys.activeRuns });
      void qc.invalidateQueries({ queryKey: queryKeys.dispatcher });
    },
  });
}

export function useMessageRun() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ runId, body }: { runId: number; body: MessageRunBody }) =>
      api<MessageRunResponse>('POST', `/api/runs/${runId}/messages`, body),
    onSuccess: (res) => {
      const cardId = res.comment.card_id;
      void qc.invalidateQueries({ queryKey: queryKeys.card(cardId) });
      void qc.invalidateQueries({ queryKey: queryKeys.cardComments(cardId) });
    },
  });
}

export function useAnswerRequest() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ requestId, body }: { requestId: number; body: RequestAnswer }) =>
      api<Request>('POST', `/api/requests/${requestId}/answer`, body),
    onSuccess: (req) => {
      void qc.invalidateQueries({ queryKey: ['cards'] });
      void qc.invalidateQueries({ queryKey: queryKeys.card(req.card_id) });
      void qc.invalidateQueries({ queryKey: queryKeys.cardRequests(req.card_id) });
      void qc.invalidateQueries({ queryKey: queryKeys.cardWhy(req.card_id) });
      void qc.invalidateQueries({ queryKey: queryKeys.dispatcher });
    },
  });
}

export function useRequest(id: number | null) {
  return useQuery({
    queryKey: queryKeys.request(id ?? -1),
    queryFn: () => api<Request>('GET', `/api/requests/${id}`),
    enabled: id !== null,
  });
}

/** Says what was done with an answer: a trace and a reminder, it moves no card. */
export function useMarkApplied() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ requestId, body }: { requestId: number; body: AppliedBody }) =>
      api<Request>('POST', `/api/requests/${requestId}/applied`, body),
    onSuccess: (req) => {
      void qc.invalidateQueries({ queryKey: queryKeys.request(req.id) });
      void qc.invalidateQueries({ queryKey: queryKeys.cardRequests(req.card_id) });
      void qc.invalidateQueries({ queryKey: ['requests'] });
    },
  });
}

export function useWithdrawRequest() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (requestId: number) =>
      api<Request>('POST', `/api/requests/${requestId}/withdraw`),
    onSuccess: (req) => {
      void qc.invalidateQueries({ queryKey: ['cards'] });
      void qc.invalidateQueries({ queryKey: queryKeys.card(req.card_id) });
      void qc.invalidateQueries({ queryKey: queryKeys.cardRequests(req.card_id) });
      void qc.invalidateQueries({ queryKey: queryKeys.cardWhy(req.card_id) });
      void qc.invalidateQueries({ queryKey: queryKeys.dispatcher });
    },
  });
}

export function useResumeHarness() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => api<OkResponse>('POST', `/api/harnesses/${encodeURIComponent(id)}/resume`),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: queryKeys.dispatcher });
      void qc.invalidateQueries({ queryKey: ['cards'] });
    },
  });
}

/** Invalidates only the queries concerned by an event from the SSE stream. */
export function invalidateForEvent(qc: ReturnType<typeof useQueryClient>, event: BoardEvent): void {
  const kind = event.kind;
  const cardId = event.card_id ?? null;

  const invalidateOpenCardsAndWhy = () => {
    void qc.invalidateQueries({
      predicate: (query) =>
        query.queryKey[0] === 'card' &&
        (query.queryKey.length === 2 || query.queryKey[2] === 'why'),
    });
  };

  // What waits for the user is made of cards, runs, requests, mentions and settings.
  const invalidateHome = () => {
    void qc.invalidateQueries({ queryKey: queryKeys.home });
  };
  // The logbook is drawn from runs (its spans) and from requests and cards (its marks).
  const invalidateLogbook = () => {
    void qc.invalidateQueries({ queryKey: queryKeys.logbooks });
  };

  if (kind.startsWith('note.')) {
    // A note's text is in no event (GC18): the list is read again, nothing else moves.
    void qc.invalidateQueries({ queryKey: queryKeys.notes });
    return;
  }

  if (kind.startsWith('mention.')) {
    invalidateHome();
    return;
  }

  if (kind.startsWith('deliverable.')) {
    void qc.invalidateQueries({ queryKey: ['deliverables'] });
    return;
  }

  if (kind.startsWith('card.') || kind.startsWith('proposal.')) {
    invalidateHome();
    invalidateLogbook();
    void qc.invalidateQueries({ queryKey: ['cards'] });
    void qc.invalidateQueries({ queryKey: queryKeys.dispatcher });
    invalidateOpenCardsAndWhy();
    if (cardId !== null) {
      void qc.invalidateQueries({ queryKey: queryKeys.card(cardId) });
    }
    return;
  }

  if (kind.startsWith('run.')) {
    invalidateHome();
    invalidateLogbook();
    void qc.invalidateQueries({ queryKey: ['cards'] });
    void qc.invalidateQueries({ queryKey: queryKeys.activeRuns });
    void qc.invalidateQueries({ queryKey: queryKeys.dispatcher });
    invalidateOpenCardsAndWhy();
    if (cardId !== null) {
      void qc.invalidateQueries({ queryKey: queryKeys.cardRuns(cardId) });
      if (kind === 'run.message') {
        void qc.invalidateQueries({ queryKey: queryKeys.cardComments(cardId) });
      }
    }
    if (event.run_id != null) {
      void qc.invalidateQueries({ queryKey: queryKeys.runLog(event.run_id) });
    }
    return;
  }

  if (kind.startsWith('request.')) {
    invalidateHome();
    invalidateLogbook();
    void qc.invalidateQueries({ queryKey: ['cards'] });
    void qc.invalidateQueries({ queryKey: ['requests'] });
    void qc.invalidateQueries({ queryKey: ['request'] });
    void qc.invalidateQueries({ queryKey: queryKeys.dispatcher });
    invalidateOpenCardsAndWhy();
    if (cardId !== null) {
      void qc.invalidateQueries({ queryKey: queryKeys.cardRequests(cardId) });
    }
    return;
  }

  if (kind.startsWith('project.')) {
    void qc.invalidateQueries({ queryKey: queryKeys.projects });
    void qc.invalidateQueries({ queryKey: ['cards'] });
    return;
  }

  if (kind.startsWith('role.')) {
    void qc.invalidateQueries({ queryKey: queryKeys.roles });
    void qc.invalidateQueries({ queryKey: queryKeys.dispatcher });
    void qc.invalidateQueries({ queryKey: ['cards'] });
    invalidateOpenCardsAndWhy();
    return;
  }

  // `setting.*` and the rest: the lead's button and the count follow `delegation` and `review.cross_harness`.
  invalidateHome();
  void qc.invalidateQueries({ queryKey: queryKeys.dispatcher });
  void qc.invalidateQueries({ queryKey: queryKeys.settings });
  void qc.invalidateQueries({ queryKey: ['cards'] });
  invalidateOpenCardsAndWhy();
}

/** Subscribes to the live SSE event stream starting from the current journal tail; never polls. */
export function useBoardStream(enabled: boolean): void {
  const qc = useQueryClient();

  useEffect(() => {
    if (!enabled) return;

    let cancelled = false;
    let stopStream: (() => void) | null = null;

    const start = async () => {
      // The journal's last event is the point to follow from: one small read, never a walk through the journal.
      let after = 0;
      try {
        const last = await api<BoardEvent[]>('GET', '/api/events?tail=1');
        after = last.length > 0 ? last[last.length - 1].id : 0;
      } catch {
        // Start from 0 if the cursor lookup fails; the stream handles auth and reconnection.
      }
      if (cancelled) return;
      stopStream = follow(after, (event) => {
        invalidateForEvent(qc, event);
      });
    };

    void start();

    return () => {
      cancelled = true;
      stopStream?.();
    };
  }, [enabled, qc]);
}
