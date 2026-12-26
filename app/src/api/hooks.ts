import { useEffect, useMemo, useRef } from 'react';
import {
  useInfiniteQuery,
  useMutation,
  useQuery,
  useQueryClient,
  type QueryClient,
  type QueryKey,
} from '@tanstack/react-query';
import { api } from './client';
import { follow } from './stream';
import type {
  Activity,
  Actor,
  AppliedBody,
  BoardEvent,
  Card,
  CardChanges,
  CardDetail,
  CardListed,
  CardPatch,
  ChangedFile,
  ChangeSet,
  Comment,
  CommentBody,
  ConfigView,
  Consumption,
  CreateCardBody,
  Deliverable,
  Diagnostic,
  DispatcherStatus,
  FileLines,
  FreezeCardBody,
  HarnessSheet,
  Home,
  Incidents,
  Logbook,
  MessageRunBody,
  MessageRunResponse,
  MoveCardBody,
  NewNote,
  NewProject,
  NewRepository,
  NewSpec,
  NewRequest,
  Note,
  OkResponse,
  Performance,
  Project,
  ProjectPatch,
  PromoteNote,
  ProposalBody,
  ReadMentionsBody,
  ReadMentionsReply,
  Request,
  RequestAnswer,
  RequestShown,
  Repository,
  RepositoryPatch,
  ReviewCardBody,
  Role,
  Run,
  SaveRoleBody,
  Settings,
  SetupState,
  Spec,
  SpecVersion,
  Transcript,
  WhyResponse,
} from './types';

export const queryKeys = {
  whoami: ['whoami'] as const,
  projects: ['projects'] as const,
  // Under `projects`: whatever reads the projects reads this one again with them.
  project: (slug: string) => ['projects', slug] as const,
  // Not under `projects`: a project's own fields do not move when a repository does.
  repos: (slug: string) => ['repos', slug] as const,
  spec: (slug: string) => ['spec', slug] as const,
  specVersions: (slug: string) => ['spec', slug, 'versions'] as const,
  specVersion: (slug: string, version: number) => ['spec', slug, 'versions', version] as const,
  setup: ['setup'] as const,
  // Under `cards`: every card event reads it again.
  allCards: ['cards', 'all-projects'] as const,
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
  runTranscript: (id: number) => ['run', id, 'transcript'] as const,
  activity: ['activity'] as const,
  // Under `card`: every event of the card reads them again.
  cardChanges: (id: number) => ['card', id, 'changes'] as const,
  // Not under `card`: between two commits, the lines of a file never move.
  cardFileLines: (id: number, set: ChangeSet, path: string) =>
    ['card-file', id, set.base, set.head, path] as const,
  requests: (openOnly: boolean) => ['requests', openOnly] as const,
  home: ['home'] as const,
  logbook: (hours: number) => ['logbook', hours] as const,
  logbooks: ['logbook'] as const,
  notes: ['notes'] as const,
  myCards: ['cards', 'mine'] as const,
  deliverables: (project: string | null, all: boolean) =>
    ['deliverables', project ?? 'all', all] as const,
  opsHarnesses: ['ops', 'harnesses'] as const,
  opsIncidents: ['ops', 'incidents'] as const,
  opsConsumptionAll: ['ops', 'consumption'] as const,
  opsConsumption: (days: 1 | 7 | 30) => ['ops', 'consumption', days] as const,
  opsPerformanceAll: ['ops', 'performance'] as const,
  opsPerformance: (days: 7 | 30 | 90) => ['ops', 'performance', days] as const,
  opsDiagnostic: ['ops', 'diagnostic'] as const,
  config: ['config'] as const,
  timelines: ['events', 'timeline'] as const,
  timeline: (filter: TimelineFilter) => ['events', 'timeline', filter] as const,
  eventFamilies: ['events', 'families'] as const,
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

export function useProject(slug: string | null) {
  return useQuery({
    queryKey: queryKeys.project(slug ?? ''),
    queryFn: () => api<Project>('GET', `/api/projects/${encodeURIComponent(slug ?? '')}`),
    enabled: slug !== null,
  });
}

export function useCreateProject() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (body: NewProject) => api<Project>('POST', '/api/projects', body),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: queryKeys.projects });
      void qc.invalidateQueries({ queryKey: queryKeys.setup });
    },
  });
}

export function useUpdateProject() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ slug, patch }: { slug: string; patch: ProjectPatch }) =>
      api<Project>('PATCH', `/api/projects/${encodeURIComponent(slug)}`, patch),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: queryKeys.projects });
    },
  });
}

/** Archives a project, or brings it back (`archived: false`). */
export function useArchiveProject() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ slug, archived }: { slug: string; archived: boolean }) =>
      api<Project>(
        'POST',
        `/api/projects/${encodeURIComponent(slug)}/${archived ? 'archive' : 'unarchive'}`,
      ),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: queryKeys.projects });
    },
  });
}

/** Says that `slug` builds on `to`, or removes the link (`linked: false`). */
export function useLinkProject() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ slug, to, linked }: { slug: string; to: string; linked: boolean }) =>
      api<Project>(
        linked ? 'PUT' : 'DELETE',
        `/api/projects/${encodeURIComponent(slug)}/links/${encodeURIComponent(to)}`,
      ),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: queryKeys.projects });
    },
  });
}

/** The repositories more of a project, by name; its own is the project's `repo`. */
export function useRepos(slug: string | null) {
  return useQuery({
    queryKey: queryKeys.repos(slug ?? ''),
    queryFn: () => api<Repository[]>('GET', `/api/projects/${encodeURIComponent(slug ?? '')}/repos`),
    enabled: slug !== null && slug !== '',
  });
}

export function useAddRepo() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ slug, ...body }: { slug: string } & NewRepository) =>
      api<Repository>('POST', `/api/projects/${encodeURIComponent(slug)}/repos`, body),
    onSuccess: (_repo, { slug }) => {
      void qc.invalidateQueries({ queryKey: queryKeys.repos(slug) });
    },
  });
}

export function useUpdateRepo() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ slug, name, patch }: { slug: string; name: string; patch: RepositoryPatch }) =>
      api<Repository>(
        'PATCH',
        `/api/projects/${encodeURIComponent(slug)}/repos/${encodeURIComponent(name)}`,
        patch,
      ),
    onSuccess: (_repo, { slug }) => {
      void qc.invalidateQueries({ queryKey: queryKeys.repos(slug) });
    },
  });
}

export function useRemoveRepo() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ slug, name }: { slug: string; name: string }) =>
      api<Repository[]>(
        'DELETE',
        `/api/projects/${encodeURIComponent(slug)}/repos/${encodeURIComponent(name)}`,
      ),
    onSuccess: (_reply, { slug }) => {
      void qc.invalidateQueries({ queryKey: queryKeys.repos(slug) });
    },
  });
}

/** The current specification: version 0, empty, when the project has none. */
export function useSpec(slug: string | null) {
  return useQuery({
    queryKey: queryKeys.spec(slug ?? ''),
    queryFn: () => api<Spec>('GET', `/api/projects/${encodeURIComponent(slug ?? '')}/spec`),
    enabled: slug !== null,
  });
}

/** Every version, newest first, never a text. */
export function useSpecVersions(slug: string | null) {
  return useQuery({
    queryKey: queryKeys.specVersions(slug ?? ''),
    queryFn: () =>
      api<SpecVersion[]>('GET', `/api/projects/${encodeURIComponent(slug ?? '')}/spec/versions`),
    enabled: slug !== null,
  });
}

export function useSpecVersion(slug: string | null, version: number | null) {
  return useQuery({
    queryKey: queryKeys.specVersion(slug ?? '', version ?? -1),
    queryFn: () =>
      api<Spec>('GET', `/api/projects/${encodeURIComponent(slug ?? '')}/spec/versions/${version}`),
    enabled: slug !== null && version !== null,
  });
}

/** Saves a version from the one it was written from; a 409 is an `ApiError` whose `status` is 409. */
export function useSaveSpec() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ slug, ...body }: NewSpec & { slug: string }) =>
      api<Spec>('PUT', `/api/projects/${encodeURIComponent(slug)}/spec`, body),
    onSuccess: (_spec, { slug }) => {
      void qc.invalidateQueries({ queryKey: queryKeys.project(slug) });
      void qc.invalidateQueries({ queryKey: queryKeys.spec(slug) });
    },
  });
}

/** How far the installation is. A login is no event: while it is not complete, it is read every 30 s. */
export const SETUP_REFRESH_MS = 30_000;

export function useSetup(enabled = true) {
  return useQuery({
    queryKey: queryKeys.setup,
    queryFn: () => api<SetupState>('GET', '/api/setup'),
    enabled,
    refetchInterval: (query) => (query.state.data?.complete === false ? SETUP_REFRESH_MS : false),
  });
}

/** The cards of every project that is not archived. */
export function useAllCards(enabled = true) {
  const projects = useProjects(enabled);
  const cards = useQuery({
    queryKey: queryKeys.allCards,
    queryFn: () => api<CardListed[]>('GET', '/api/cards'),
    enabled,
  });
  const data = useMemo(() => {
    if (!projects.data || !cards.data) return undefined;
    const kept = new Set(projects.data.filter((p) => !p.archived_at).map((p) => p.id));
    return cards.data.filter((card) => kept.has(card.project_id));
  }, [projects.data, cards.data]);
  return {
    data,
    isLoading: projects.isLoading || cards.isLoading,
    error: projects.error ?? cards.error,
  };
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
    queryFn: () => api<CardListed[]>('GET', '/api/cards?holder=user'),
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

/** How often what an agent is at is read again: the line, its run's thread, its commits. */
const ACTIVITY_REFRESH_MS = 2_000;
const THREAD_REFRESH_MS = 3_000;
const CHANGES_REFRESH_MS = 5_000;

/** The run's log as a thread; read again every few seconds while the run is at work. */
export function useRunTranscript(id: number, active: boolean) {
  return useQuery({
    queryKey: queryKeys.runTranscript(id),
    queryFn: () => api<Transcript>('GET', `/api/runs/${id}/transcript`),
    refetchInterval: active ? THREAD_REFRESH_MS : false,
  });
}

/**
 * What the run `id` is doing. One reading for every line shown, however many they are, and none once no run at
 * work is on the page: this moves too often for the journal, so no event says it.
 */
export function useActivity(id: number) {
  const { data: me } = useWhoami();
  return useQuery({
    queryKey: queryKeys.activity,
    queryFn: () => api<Activity[]>('GET', '/api/activity'),
    // The same rights as the run's log.
    enabled: me?.type === 'human' || me?.type === 'lead',
    refetchInterval: ACTIVITY_REFRESH_MS,
    select: (active: Activity[]) => active.find((one) => one.run === id),
  });
}

/** What a card changes: read again at each of its events, and every few seconds while an agent commits. */
export function useCardChanges(id: number | null, working: boolean) {
  return useQuery({
    queryKey: queryKeys.cardChanges(id ?? -1),
    queryFn: () => api<CardChanges>('GET', `/api/cards/${id}/changes`),
    enabled: id !== null,
    refetchInterval: working ? CHANGES_REFRESH_MS : false,
  });
}

/** The lines of one file, asked when it is unfolded and kept as long as the two commits are the same. */
export function useCardFileLines(id: number, set: ChangeSet, file: ChangedFile) {
  const query = new URLSearchParams({ path: file.path });
  if (file.from) query.set('from', file.from);
  return useQuery({
    queryKey: queryKeys.cardFileLines(id, set, file.path),
    queryFn: () => api<FileLines>('GET', `/api/cards/${id}/changes/file?${query}`),
    staleTime: Infinity,
    placeholderData: (before: FileLines | undefined) => before,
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
    queryFn: () => api<RequestShown>('GET', `/api/requests/${id}`),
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
      void qc.invalidateQueries({ queryKey: queryKeys.opsHarnesses });
      void qc.invalidateQueries({ queryKey: queryKeys.opsIncidents });
      void qc.invalidateQueries({ queryKey: ['cards'] });
    },
  });
}

export function useHarnessSheets(enabled = true) {
  return useQuery({
    queryKey: queryKeys.opsHarnesses,
    queryFn: () => api<HarnessSheet[]>('GET', '/api/ops/harnesses'),
    enabled,
  });
}

/** Incidents are computed when they are read (nothing of them is stored): the page reads them again
 * while it is open, so one that opens or closes by itself — a sandbox that breaks, a window that
 * resets — shows without a reload. */
const INCIDENT_REFRESH_MS = 5_000;

export function useIncidents(enabled = true) {
  return useQuery({
    queryKey: queryKeys.opsIncidents,
    queryFn: () => api<Incidents>('GET', '/api/ops/incidents'),
    refetchInterval: INCIDENT_REFRESH_MS,
    enabled,
  });
}

export function localTzOffsetMinutes(): number {
  return -new Date().getTimezoneOffset();
}

export function useConsumption(days: 1 | 7 | 30) {
  const tzOffset = localTzOffsetMinutes();
  return useQuery({
    queryKey: [...queryKeys.opsConsumption(days), tzOffset],
    queryFn: () => api<Consumption>('GET', `/api/ops/consumption?days=${days}&tz_offset=${tzOffset}`),
  });
}

export function usePerformance(days: 7 | 30 | 90) {
  const tzOffset = localTzOffsetMinutes();
  return useQuery({
    queryKey: [...queryKeys.opsPerformance(days), tzOffset],
    queryFn: () => api<Performance>('GET', `/api/ops/performance?days=${days}&tz_offset=${tzOffset}`),
  });
}

export function useDiagnostic(enabled = true) {
  return useQuery({
    queryKey: queryKeys.opsDiagnostic,
    queryFn: () => api<Diagnostic>('GET', '/api/ops/diagnostic'),
    enabled,
  });
}

export function useConfig(enabled = true) {
  return useQuery({
    queryKey: queryKeys.config,
    queryFn: () => api<ConfigView>('GET', '/api/config'),
    enabled,
  });
}

export function useSaveRole() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ name, body }: { name: string; body: SaveRoleBody }) =>
      api<Role>('PUT', `/api/roles/${encodeURIComponent(name)}`, body),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: queryKeys.roles });
      void qc.invalidateQueries({ queryKey: queryKeys.opsHarnesses });
      void qc.invalidateQueries({ queryKey: queryKeys.setup });
      void qc.invalidateQueries({ queryKey: queryKeys.dispatcher });
    },
  });
}

export interface TimelineFilter {
  kind?: string;
  card?: number;
  project?: string;
  actor?: string;
}

const TIMELINE_PAGE = 100;

export function useEventFamilies() {
  return useQuery({
    queryKey: queryKeys.eventFamilies,
    queryFn: () => api<string[]>('GET', '/api/events/families'),
  });
}

export function useTimeline(filter: TimelineFilter) {
  const query = useInfiniteQuery({
    queryKey: queryKeys.timeline(filter),
    initialPageParam: undefined as number | undefined,
    queryFn: async ({ pageParam }) => {
      const params = new URLSearchParams();
      if (filter.kind) params.set('kind', filter.kind);
      if (filter.card !== undefined) params.set('card', String(filter.card));
      if (filter.project) params.set('project', filter.project);
      if (filter.actor) params.set('actor', filter.actor);
      if (pageParam !== undefined) params.set('before', String(pageParam));

      const filtered =
        pageParam !== undefined ||
        Boolean(filter.kind || filter.card !== undefined || filter.project || filter.actor);
      if (filtered) {
        params.set('limit', String(TIMELINE_PAGE));
        return api<BoardEvent[]>('GET', `/api/events?${params.toString()}`);
      }
      params.set('tail', String(TIMELINE_PAGE));
      const rows = await api<BoardEvent[]>('GET', `/api/events?${params.toString()}`);
      return [...rows].reverse();
    },
    getNextPageParam: (lastPage) =>
      lastPage.length < TIMELINE_PAGE ? undefined : lastPage[lastPage.length - 1]?.id,
  });

  const events = useMemo(() => {
    const seen = new Set<number>();
    const merged: BoardEvent[] = [];
    for (const page of query.data?.pages ?? []) {
      for (const item of page) {
        if (!seen.has(item.id)) {
          seen.add(item.id);
          merged.push(item);
        }
      }
    }
    return merged;
  }, [query.data]);

  return {
    ...query,
    events,
    fetchOlder: () => query.fetchNextPage(),
    hasOlder: query.hasNextPage,
    isFetchingOlder: query.isFetchingNextPage,
  };
}

const PROJECT_EVENTS: ReadonlySet<string> = new Set([
  'project.updated',
  'project.archived',
  'project.unarchived',
  'project.linked',
  'project.unlinked',
]);

/** The home and the logbook are read from the whole board: events read each at most once per window (plan §10.4). */
const EVENT_READ_WINDOW_MS = 10_000;

interface ReadWindow {
  timer: ReturnType<typeof setTimeout>;
  /** An event came after the window's read: it is owed one at the end. */
  owed: boolean;
}

/** The windows open on each client, by the first element of the key they hold back. */
const readWindows = new WeakMap<QueryClient, Map<string, ReadWindow>>();

/**
 * Reads `queryKey` at once when no window is open, and opens one. Within it the query is only marked stale
 * (a page opened meanwhile reads it) and one read is made when it ends, which opens the next window.
 */
function readOncePerWindow(qc: QueryClient, queryKey: readonly [string]): void {
  const windows = readWindows.get(qc) ?? new Map<string, ReadWindow>();
  readWindows.set(qc, windows);
  const [name] = queryKey;
  const open = windows.get(name);
  if (open) {
    open.owed = true;
    void qc.invalidateQueries({ queryKey, refetchType: 'none' });
    return;
  }
  void qc.invalidateQueries({ queryKey });
  const slot: ReadWindow = {
    owed: false,
    timer: setTimeout(() => {
      windows.delete(name);
      if (slot.owed) readOncePerWindow(qc, queryKey);
    }, EVENT_READ_WINDOW_MS),
  };
  windows.set(name, slot);
}

function closeReadWindows(qc: QueryClient): void {
  for (const { timer } of readWindows.get(qc)?.values() ?? []) clearTimeout(timer);
  readWindows.delete(qc);
}

/**
 * What the user does on this page shows without waiting for a window: every mutation that ends, done or
 * refused (the page was then behind), reads the home and the logbook at once. Returns the unsubscribe.
 */
function readAfterGestures(qc: QueryClient): () => void {
  return qc.getMutationCache().subscribe((change) => {
    if (change.type !== 'updated') return;
    if (change.action.type !== 'success' && change.action.type !== 'error') return;
    void qc.invalidateQueries({ queryKey: queryKeys.home });
    void qc.invalidateQueries({ queryKey: queryKeys.logbooks });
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
  const invalidateHome = () => readOncePerWindow(qc, queryKeys.home);
  // The logbook is drawn from runs (its spans) and from requests and cards (its marks).
  const invalidateLogbook = () => readOncePerWindow(qc, queryKeys.logbooks);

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
    if (kind.startsWith('card.')) {
      void qc.invalidateQueries({ queryKey: queryKeys.opsIncidents });
      void qc.invalidateQueries({ queryKey: queryKeys.opsPerformanceAll });
    }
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
    if (kind === 'run.ended') {
      void qc.invalidateQueries({ queryKey: queryKeys.opsIncidents });
      void qc.invalidateQueries({ queryKey: queryKeys.opsConsumptionAll });
      void qc.invalidateQueries({ queryKey: queryKeys.opsPerformanceAll });
      void qc.invalidateQueries({ queryKey: queryKeys.opsHarnesses });
    } else if (kind === 'run.started') {
      void qc.invalidateQueries({ queryKey: queryKeys.opsIncidents });
      void qc.invalidateQueries({ queryKey: queryKeys.opsHarnesses });
    }
    invalidateOpenCardsAndWhy();
    if (cardId !== null) {
      void qc.invalidateQueries({ queryKey: queryKeys.cardRuns(cardId) });
      // The last commits of a run come with its end.
      if (kind === 'run.ended') {
        void qc.invalidateQueries({ queryKey: queryKeys.cardChanges(cardId) });
      }
      if (kind === 'run.message') {
        void qc.invalidateQueries({ queryKey: queryKeys.cardComments(cardId) });
      }
    }
    if (event.run_id != null) {
      void qc.invalidateQueries({ queryKey: queryKeys.runLog(event.run_id) });
      void qc.invalidateQueries({ queryKey: queryKeys.runTranscript(event.run_id) });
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

  if (kind === 'project.repo_added' || kind === 'project.repo_updated' || kind === 'project.repo_removed') {
    // The event carries the slug and the name, never a path (GC18): that project's repositories, nothing else.
    const data = event.data as Record<string, unknown> | null;
    const slug = typeof data?.slug === 'string' ? data.slug : null;
    void qc.invalidateQueries({ queryKey: slug !== null ? queryKeys.repos(slug) : ['repos'] });
    return;
  }

  if (kind === 'project.spec_revised') {
    // The event carries the slug, never the text (GC18): the project, its specification and its versions.
    const slug = typeof (event.data as Record<string, unknown>)?.slug === 'string'
        ? String((event.data as Record<string, unknown>).slug)
        : null;
    if (slug !== null) {
      void qc.invalidateQueries({ queryKey: queryKeys.project(slug) });
      void qc.invalidateQueries({ queryKey: queryKeys.spec(slug) });
    } else {
      void qc.invalidateQueries({ queryKey: queryKeys.projects });
      void qc.invalidateQueries({ queryKey: ['spec'] });
    }
    return;
  }

  if (PROJECT_EVENTS.has(kind)) {
    void qc.invalidateQueries({ queryKey: queryKeys.projects });
    return;
  }

  if (kind.startsWith('project.')) {
    // `project.created`: the lanes and the installation's last step follow.
    void qc.invalidateQueries({ queryKey: queryKeys.projects });
    void qc.invalidateQueries({ queryKey: ['cards'] });
    void qc.invalidateQueries({ queryKey: queryKeys.setup });
    return;
  }

  if (kind === 'role.saved') {
    void qc.invalidateQueries({ queryKey: queryKeys.setup });
  }

  if (kind.startsWith('role.')) {
    void qc.invalidateQueries({ queryKey: queryKeys.roles });
    void qc.invalidateQueries({ queryKey: queryKeys.opsHarnesses });
    void qc.invalidateQueries({ queryKey: queryKeys.dispatcher });
    void qc.invalidateQueries({ queryKey: ['cards'] });
    invalidateOpenCardsAndWhy();
    return;
  }

  if (kind === 'harness.quota') {
    void qc.invalidateQueries({ queryKey: queryKeys.opsHarnesses });
    void qc.invalidateQueries({ queryKey: queryKeys.opsConsumptionAll });
    void qc.invalidateQueries({ queryKey: queryKeys.opsIncidents });
    return;
  }

  if (kind === 'harness.resumed') {
    void qc.invalidateQueries({ queryKey: queryKeys.setup });
    void qc.invalidateQueries({ queryKey: queryKeys.opsHarnesses });
    void qc.invalidateQueries({ queryKey: queryKeys.opsIncidents });
    void qc.invalidateQueries({ queryKey: queryKeys.dispatcher });
    return;
  }

  // `setting.*` and the rest: the lead's button and the count follow `delegation` and `review.cross_harness`.
  invalidateHome();
  void qc.invalidateQueries({ queryKey: queryKeys.dispatcher });
  void qc.invalidateQueries({ queryKey: queryKeys.settings });
  void qc.invalidateQueries({ queryKey: ['cards'] });
  invalidateOpenCardsAndWhy();
}

/**
 * An invalidation does not restart a first load still in flight: TanStack Query keeps the promise it has,
 * and its success clears the mark. What changed since that load left would never be read, so it is read
 * once more when it ends. Never cancelled: a busy board would starve it.
 */
function readFirstLoadsAgain(qc: QueryClient, waiting: Set<string>): void {
  const late = qc.getQueryCache().findAll({
    predicate: ({ state }) =>
      state.isInvalidated && state.data === undefined && state.fetchStatus === 'fetching',
  });
  for (const { queryKey, queryHash } of late) {
    if (waiting.has(queryHash)) continue;
    waiting.add(queryHash);
    const only = { queryKey, exact: true };
    // Not cancelling the refetch hands back the load in flight.
    void qc.refetchQueries(only, { cancelRefetch: false }).then(() => {
      waiting.delete(queryHash);
      return qc.invalidateQueries(only);
    });
  }
}

/**
 * For a page that follows the stream from a cursor of its own: reads `queryKey` again once that cursor is
 * known, so that what was committed before it is not missed. A load in flight is let end first: cancelling
 * it would drop the page it asks for, and its success would clear the mark of an invalidation.
 */
export function readAgain(qc: QueryClient, queryKey: QueryKey): void {
  const only = { queryKey, exact: true };
  const inFlight = qc.isFetching(only) ? qc.refetchQueries(only, { cancelRefetch: false }) : Promise.resolve();
  void inFlight.then(() => qc.invalidateQueries(only));
}

/**
 * Subscribes to the live SSE event stream starting from the current journal tail; never polls. A change
 * committed before that tail is not said by the stream, so everything is read again once it is known.
 * `onUnauthorized` is called once when the server refuses this page's credential (its session ended).
 */
export function useBoardStream(enabled: boolean, onUnauthorized?: () => void): void {
  const qc = useQueryClient();
  const refused = useRef(onUnauthorized);
  refused.current = onUnauthorized;

  useEffect(() => {
    if (!enabled) return;

    let cancelled = false;
    let stopStream: (() => void) | null = null;
    const stopGestures = readAfterGestures(qc);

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
      const waiting = new Set<string>();
      void qc.invalidateQueries();
      readFirstLoadsAgain(qc, waiting);
      stopStream = follow(
        after,
        (event) => {
          invalidateForEvent(qc, event);
          readFirstLoadsAgain(qc, waiting);
        },
        { onUnauthorized: () => refused.current?.() },
      );
    };

    void start();

    return () => {
      cancelled = true;
      stopStream?.();
      stopGestures();
      closeReadWindows(qc);
    };
  }, [enabled, qc]);
}
