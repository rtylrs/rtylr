import { GuideBeside } from '../../../../shared/components/GuideBeside';
import { GuideMarker, useTopicAvailable } from '@voxire/guide';
import React, { useId, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { resolveAppUrl } from '@voxire/config';
import { HelmetContainer } from '@voxire/components';
import { canEffectiveAccess } from '@voxire/permissions';
import { Alert, Switch } from '@voxire/ui';
import type {
  ListTicketsResponse,
  Ticket,
  UpdateSettingsRequest,
} from '@voxire/voxie/pager/v1/types';
import { Link } from '@tanstack/react-router';
import {
  BarChart3,
  BellRing,
  Check,
  Flame,
  Inbox,
  type LucideIcon,
  Megaphone,
  MonitorSmartphone,
  Play,
  Smartphone,
  SmartphoneNfc,
  WifiOff,
  Printer,
  QrCode,
  RotateCcw,
  Settings2,
  X,
} from 'lucide-react';
import { Badge, Button } from '../../../../shared/components/ui';
import { useUserStore } from '../../../../shared/stores/userStore';
import { PAGER_DISPLAY_PATH, PAGER_POSTER_PATH, PAGER_STATS_PATH } from '../../pagerPaths';
import { PAGER_ERROR, errorCode, errorStatus } from '../../shared/lib/apiError';
import MatchCode from '../../shared/components/MatchCode';
import {
  type StaffPagerClient,
  usePagerSandbox,
  useStaffPagerClient,
} from '../../shared/lib/pagerClients';
import { RINGTONES, asRingtone, previewRingtone } from '../../shared/lib/ringtones';
import { type PhoneReach, notAnswering, phoneReach } from '../../shared/lib/phoneReach';
import { normaliseTicketNumber } from '../../shared/lib/ticketNumber';
import { TICKET_POLL_INTERVAL_MS, isStaleAnswer } from '../../shared/lib/ticketPoller';
import { usePagerVenue } from '../../shared/lib/usePagerVenue';
import { VenueLogo } from '../../shared/components/VenueLogo';
import { Dropdown } from '../../shared/components/Dropdown';
import { VenueQr } from './VenueQr';
import {
  BusyBanner,
  BusyPanel,
  EtaPanel,
  EtaToggle,
  OrderActions,
  OrderSettings,
  OrderTags,
} from './BoardOrders';
import {
  type OrderStep,
  canSetEta,
  minutesUntil,
  orderSource,
  orderStage,
  pendingFirst,
} from './orderSteps';

const TICKETS_KEY = ['pager', 'tickets'] as const;
const SETTINGS_KEY = ['pager', 'settings'] as const;
const LABEL_MODES = ['either', 'number', 'name'] as const;
type LabelMode = (typeof LABEL_MODES)[number];
type QueueTab = 'new' | 'waiting' | 'ready';
// Minutes a venue or cashier can pick for the ready-time estimate; 0 is none.
const PREP_OPTIONS = [0, 3, 5, 8, 10, 15, 20, 30] as const;
const QUICK_PREP_OPTIONS = [0, 5, 10, 15, 20, 30] as const;
const REACH_ICON: Record<PhoneReach, LucideIcon> = {
  page: Smartphone,
  push: SmartphoneNfc,
  none: WifiOff,
};

type BoardError =
  | 'invalidLabel'
  | 'labelTaken'
  | 'invalidTransition'
  | 'invalidReviewUrl'
  | 'settingsAdminOnly'
  | 'orderForbidden'
  | 'orderRefused'
  | 'orderPaid'
  | 'orderGone'
  | 'invalidOrderSettings'
  | 'actionFailed';

/** `forbidden` is what a 403 means here: the order permission or the admin one. */
function boardErrorFor(error: unknown, forbidden: BoardError): BoardError {
  switch (errorCode(error)) {
    case PAGER_ERROR.invalidLabel:
      return 'invalidLabel';
    case PAGER_ERROR.labelTaken:
      return 'labelTaken';
    case PAGER_ERROR.invalidTransition:
    case PAGER_ERROR.notAnOrder:
      return 'invalidTransition';
    case PAGER_ERROR.invalidReviewUrl:
      return 'invalidReviewUrl';
    case PAGER_ERROR.orderStatusRefused:
      return 'orderRefused';
    case PAGER_ERROR.orderNotFound:
      return 'orderGone';
    case PAGER_ERROR.invalidMenuOrderTypes:
    case PAGER_ERROR.invalidCapacity:
    case PAGER_ERROR.invalidBusyMode:
      return 'invalidOrderSettings';
    default:
      return errorStatus(error) === 403 ? forbidden : 'actionFailed';
  }
}

type TicketAction = 'ready' | 'remind' | 'undo' | 'collect';

function runTicketAction(
  client: StaffPagerClient,
  action: TicketAction,
  id: string
): Promise<unknown> {
  switch (action) {
    case 'ready':
      return client.markReady({ id });
    case 'remind':
      return client.remindTicket({ id });
    case 'undo':
      return client.undoReady({ id });
    case 'collect':
      return client.collectTicket({ id });
  }
}

function asLabelMode(value: string | undefined): LabelMode {
  return LABEL_MODES.find((mode) => mode === value) ?? 'either';
}

/** Whole minutes between creation and the board's last answer. */
function minutesSince(createdAt: string | undefined, serverTime: string | undefined): number {
  const since = Date.parse(serverTime ?? '') - Date.parse(createdAt ?? '');
  return Number.isNaN(since) ? 0 : Math.max(0, Math.floor(since / 60_000));
}

interface NewPhonesDockProps {
  phones: Ticket[];
  selectedId: string | undefined;
  onSelect: (id: string) => void;
  labelMode: LabelMode;
  /** The venue's usual minutes; 0 when it gives no estimate. */
  prepMinutes: number;
  serverTime: string | undefined;
  busyId: string | undefined;
  onLabel: (id: string, label: string, prepMinutes: number | undefined, done: () => void) => void;
  onRemove: (id: string) => void;
}

/**
 * High-volume scan dock: scanned phones sit as compact selectable chips above
 * one shared quick-label bar, so 1 or 30 scans stay tidy without giant boxes.
 */
function NewPhonesDock({
  phones,
  selectedId,
  onSelect,
  labelMode,
  prepMinutes,
  serverTime,
  busyId,
  onLabel,
  onRemove,
}: NewPhonesDockProps): React.JSX.Element {
  const { t } = useTranslation('pager');
  const inputId = useId();
  const inputRef = useRef<HTMLInputElement>(null);
  const [value, setValue] = useState('');
  const active = phones.find((p) => p.id === selectedId) ?? phones[0];
  const numeric = labelMode === 'number';
  const activeCode = active?.code ?? '';
  const busy = Boolean(active && busyId === active.id);
  // Follows the venue's usual time, which can load or change after the bar
  // appears, until the cashier gives this order its own.
  const [picked, setPicked] = useState<number | null>(null);
  const prep = picked ?? prepMinutes;
  const estimates = prepMinutes > 0;
  const choices = [...new Set([...QUICK_PREP_OPTIONS, prepMinutes])].sort((a, b) => a - b);

  if (phones.length === 0) {
    return (
      <section className="pager-board-dock pager-board-dock--empty">
        <div className="pager-board-lane-head">
          <h2 className="pager-board-lane-title">
            {t('pager.board.newColumn')}
            <span className="pager-board-count">0</span>
          </h2>
        </div>
        <p className="pager-board-empty">{t('pager.board.emptyNew')}</p>
      </section>
    );
  }

  return (
    <section className="pager-board-dock">
      <div className="pager-board-lane-head">
        <GuideBeside guide="pager.board.pair" className="gap-4 pe-5 min-h-11">
          <h2 className="pager-board-lane-title">
            {t('pager.board.newColumn')}
            <span className="pager-board-count pager-board-count--accent">{phones.length}</span>
          </h2>
        </GuideBeside>
      </div>

      <ul className="pager-board-chips" role="list">
        {phones.map((ticket) => {
          const code = ticket.code ?? '';
          const minutes = minutesSince(ticket.createdAt, serverTime);
          const isSelected = active?.id === ticket.id;
          const isBusy = busyId === ticket.id;
          return (
            <li key={ticket.id} className="pager-board-chip-item">
              <button
                type="button"
                aria-pressed={isSelected}
                aria-label={t('pager.board.selectPhone', { code })}
                className={`pager-board-chip ${isSelected ? 'pager-board-chip--selected' : ''}`}
                onClick={() => {
                  if (ticket.id) onSelect(ticket.id);
                  inputRef.current?.focus();
                }}
              >
                <MatchCode
                  code={code}
                  className="pager-board-chip-code"
                  longClassName="pager-board-chip-code--long"
                />
                <span className="pager-board-chip-time">
                  {minutes < 1
                    ? t('pager.board.waitNow')
                    : t('pager.board.waitAgo', { count: minutes })}
                </span>
              </button>
              <button
                type="button"
                className="pager-board-chip-remove"
                aria-label={t('pager.board.removePhone', { code })}
                disabled={isBusy}
                onClick={() => ticket.id && onRemove(ticket.id)}
              >
                <X size={13} strokeWidth={2.5} aria-hidden="true" />
              </button>
            </li>
          );
        })}
      </ul>

      {active && (
        <form
          className="pager-board-assign"
          onSubmit={(event) => {
            event.preventDefault();
            if (value.trim() && !busy && active.id) {
              onLabel(active.id, value.trim(), estimates ? prep : undefined, () => {
                setValue('');
                setPicked(null);
                inputRef.current?.focus();
              });
            }
          }}
        >
          <div className="pager-board-assign-badge">
            <span className="pager-board-assign-caption">{t('pager.board.codeCaption')}</span>
            <MatchCode
              code={activeCode}
              className="pager-board-assign-code"
              longClassName="pager-board-assign-code--long"
            />
          </div>
          <label htmlFor={inputId} className="sr-only">
            {t(`pager.board.labelFor.${labelMode}`, { code: activeCode })}
          </label>
          <input
            ref={inputRef}
            id={inputId}
            dir="auto"
            placeholder={t(`pager.board.labelInput.${labelMode}`)}
            inputMode={numeric ? 'numeric' : 'text'}
            enterKeyHint="done"
            autoComplete="off"
            autoCapitalize={numeric ? 'characters' : 'words'}
            spellCheck={false}
            maxLength={40}
            value={value}
            onChange={(event) =>
              setValue(numeric ? normaliseTicketNumber(event.target.value) : event.target.value)
            }
            className="pager-board-assign-input"
          />
          <Button
            type="submit"
            size="sm"
            className="pager-board-assign-submit"
            disabled={!value.trim() || busy}
          >
            {t('pager.board.saveLabel')}
          </Button>
          {estimates && (
            <div
              className="flex basis-full flex-wrap items-center gap-1"
              role="group"
              aria-label={t('pager.board.readyInLabel')}
            >
              <span className="me-1 text-xs" style={{ color: 'var(--dash-text-dim)' }}>
                {t('pager.board.readyInLabel')}
              </span>
              {choices.map((choice) => (
                <button
                  key={choice}
                  type="button"
                  aria-pressed={prep === choice}
                  onClick={() => setPicked(choice)}
                  className="min-h-8 rounded-full px-2.5 text-xs font-semibold"
                  style={
                    prep === choice
                      ? { background: 'var(--dash-text)', color: 'var(--dash-surface)' }
                      : { border: '1px solid var(--dash-border)', color: 'var(--dash-text-muted)' }
                  }
                >
                  {choice === 0
                    ? t('pager.board.prepNone')
                    : t('pager.board.prepMinutes', { count: choice })}
                </button>
              ))}
            </div>
          )}
        </form>
      )}
    </section>
  );
}

interface ReviewLinkFieldProps {
  saved: string;
  disabled: boolean;
  saving: boolean;
  onSave: (link: string) => void;
}

/** The venue's review link: typed freely, saved on Save or Enter. */
function ReviewLinkField({
  saved,
  disabled,
  saving,
  onSave,
}: ReviewLinkFieldProps): React.JSX.Element {
  const { t } = useTranslation('pager');
  const id = useId();
  const [value, setValue] = useState(saved);
  const changed = value.trim() !== saved;

  return (
    <form
      className="space-y-1"
      onSubmit={(event) => {
        event.preventDefault();
        if (changed && !disabled) onSave(value.trim());
      }}
    >
      <GuideBeside guide="pager.settings.review" className="gap-4 pe-5 min-h-11">
        <label
          htmlFor={id}
          className="block text-xs font-semibold"
          style={{ color: 'var(--dash-text-muted)' }}
        >
          {t('pager.board.reviewLabel')}
        </label>
      </GuideBeside>
      <div className="flex gap-2">
        <input
          id={id}
          type="url"
          inputMode="url"
          dir="ltr"
          autoComplete="off"
          spellCheck={false}
          maxLength={500}
          placeholder="https://g.page/r/..."
          aria-describedby={`${id}-hint`}
          value={value}
          disabled={disabled}
          onChange={(event) => setValue(event.target.value)}
          className="h-11 min-w-0 flex-1 rounded-lg px-3 text-sm outline-none focus:border-[var(--dash-border-focus)] disabled:opacity-50"
          style={{
            background: 'var(--dash-input-bg)',
            border: '1px solid var(--dash-border)',
            color: 'var(--dash-text)',
          }}
        />
        <Button
          type="submit"
          size="sm"
          variant="outline"
          className="h-11"
          disabled={!changed || disabled || saving}
        >
          {t('pager.board.reviewSave')}
        </Button>
      </div>
      <p id={`${id}-hint`} className="text-xs" style={{ color: 'var(--dash-text-dim)' }}>
        {t('pager.board.reviewHint')}
      </p>
    </form>
  );
}

const Board = (): React.JSX.Element => {
  const { t } = useTranslation('pager');
  const queryClient = useQueryClient();
  const showSettingsHelp = useTopicAvailable('pager.settings');
  const showTimingHelp = useTopicAvailable('pager.board.eta');
  const showOrderHelp = useTopicAvailable('pager.board.orders');
  const enabledId = useId();
  const labelModeId = useId();
  const prepId = useId();
  const numbersId = useId();
  const ringtoneId = useId();
  const [boardError, setBoardError] = useState<BoardError | null>(null);
  const [selectedNewId, setSelectedNewId] = useState<string | undefined>(undefined);
  const [activeTab, setActiveTab] = useState<QueueTab>('new');
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [qrOpen, setQrOpen] = useState(false);
  const [busyOpen, setBusyOpen] = useState(false);
  const [etaFor, setEtaFor] = useState<string | null>(null);
  const shown = useRef<ListTicketsResponse | null>(null);
  const staffPagerClient = useStaffPagerClient();
  const sandbox = usePagerSandbox();

  const tickets = useQuery({
    queryKey: TICKETS_KEY,
    queryFn: async () => {
      const next = await staffPagerClient.listTickets({});
      // A slow answer must not overwrite a newer one already on screen.
      if (shown.current && isStaleAnswer(shown.current.serverTime, next.serverTime)) {
        return shown.current;
      }
      shown.current = next;
      return next;
    },
    refetchInterval: TICKET_POLL_INTERVAL_MS,
    refetchOnWindowFocus: true,
    staleTime: 0,
    retry: false,
  });

  const settings = useQuery({
    queryKey: SETTINGS_KEY,
    queryFn: () => staffPagerClient.getSettings({}),
  });

  // A poll that left before a change would land after it and briefly show the
  // old board, so it is dropped and the list is fetched again afterwards.
  const beforeChange = async (): Promise<void> => {
    setBoardError(null);
    await queryClient.cancelQueries({ queryKey: TICKETS_KEY });
  };
  const afterChange = (): Promise<void> => queryClient.invalidateQueries({ queryKey: TICKETS_KEY });
  // Any member moves a walk-in ticket, so a 403 on a ticket is the order permission.
  const onChangeFailed = (error: unknown): void =>
    setBoardError(boardErrorFor(error, 'orderForbidden'));
  const onSettingsFailed = (error: unknown): void =>
    setBoardError(boardErrorFor(error, 'settingsAdminOnly'));

  const labelTicket = useMutation({
    mutationFn: ({ id, label, prepMinutes }: { id: string; label: string; prepMinutes?: number }) =>
      staffPagerClient.labelTicket({ id, label, prepMinutes }),
    onMutate: beforeChange,
    onError: onChangeFailed,
    onSettled: afterChange,
  });

  const changeTicket = useMutation({
    mutationFn: ({ id, action }: { id: string; action: TicketAction }) =>
      runTicketAction(staffPagerClient, action, id),
    onMutate: beforeChange,
    onError: onChangeFailed,
    onSettled: afterChange,
  });

  const moveOrder = useMutation({
    mutationFn: ({ id, step, reason }: { id: string; step: OrderStep; reason?: string }) =>
      staffPagerClient.setOrderStatus({ id, status: step, reason }),
    onMutate: beforeChange,
    // The one cancel the POS refuses is that of a paid order.
    onError: (error, { step }) =>
      step === 'cancelled' && errorCode(error) === PAGER_ERROR.orderStatusRefused
        ? setBoardError('orderPaid')
        : onChangeFailed(error),
    onSettled: afterChange,
  });

  const setEta = useMutation({
    mutationFn: ({ id, minutes }: { id: string; minutes: number }) =>
      staffPagerClient.setTicketEta({ id, minutes }),
    onMutate: beforeChange,
    onSuccess: () => setEtaFor(null),
    onError: onChangeFailed,
    onSettled: afterChange,
  });

  const updateSettings = useMutation({
    mutationFn: (patch: UpdateSettingsRequest) => staffPagerClient.updateSettings(patch),
    onMutate: () => setBoardError(null),
    onSuccess: (next) => queryClient.setQueryData(SETTINGS_KEY, next),
    onError: onSettingsFailed,
  });

  // Busy Mode has its own call so staff who run orders can switch it, not only
  // owners and admins; the board shows it from the ticket list.
  const busyMode = useMutation({
    mutationFn: (busy: { extraMinutes: number; forMinutes?: number }) =>
      staffPagerClient.setBusyMode(busy),
    onMutate: () => setBoardError(null),
    onError: onSettingsFailed,
    onSettled: afterChange,
  });
  const setBusyMode = (extraMinutes: number, forMinutes?: number, done?: () => void): void =>
    busyMode.mutate({ extraMinutes, forMinutes }, { onSuccess: done });

  const venue = usePagerVenue();
  const customerLink = venue.joinUrl;
  // The server refuses a settings change from anyone without owner/admin status
  // or pos:pager:manage; this only saves them the round trip. In the demo the
  // visitor plays the owner.
  const isOwnerOrAdmin = useUserStore(
    (state) =>
      Boolean(state.user?.effectiveAccess?.isOwner) || Boolean(state.user?.effectiveAccess?.isAdmin)
  );
  const canManageSettings = useUserStore(
    (state) =>
      Boolean(state.user?.effectiveAccess?.isOwner) ||
      Boolean(state.user?.effectiveAccess?.isAdmin) ||
      canEffectiveAccess(state.user?.effectiveAccess, 'pos:pager:manage', 'pos')
  );
  const canEditSettings = sandbox || canManageSettings;
  const settingsLocked = !canEditSettings || !settings.data || updateSettings.isPending;

  if (errorStatus(tickets.error) === 403 || errorStatus(settings.error) === 403) {
    return (
      <Alert variant="warning">
        <HelmetContainer title={t('pager.board.pageTitle')} />
        {t('pager.board.noAccess')}
      </Alert>
    );
  }

  const labelMode = asLabelMode(settings.data?.labelMode);
  const pagerEnabled = settings.data?.enabled ?? false;
  const open = tickets.data?.tickets ?? [];
  const newPhones = open.filter((ticket) => ticket.status === 'waiting' && !ticket.labelKind);
  const waiting = pendingFirst(
    open.filter((ticket) => ticket.status === 'waiting' && ticket.labelKind)
  );
  const ready = open.filter((ticket) => ticket.status === 'ready');
  const pendingCount = waiting.filter((ticket) => orderStage(ticket) === 'pending').length;
  const canManageOrders = tickets.data?.canManageOrders ?? false;
  const canSwitchBusy = !sandbox && (canManageOrders || isOwnerOrAdmin);
  const busyExtra = tickets.data?.busyExtraMinutes ?? 0;
  const busyLeft = minutesUntil(tickets.data?.busyUntil, tickets.data?.serverTime);
  const busyId =
    (changeTicket.isPending ? changeTicket.variables?.id : undefined) ??
    (labelTicket.isPending ? labelTicket.variables?.id : undefined) ??
    (moveOrder.isPending ? moveOrder.variables?.id : undefined) ??
    (setEta.isPending ? setEta.variables?.id : undefined);

  const renderOrderTile = (ticket: Ticket, kind: 'waiting' | 'ready'): React.JSX.Element => {
    const minutes = minutesSince(ticket.createdAt, tickets.data?.serverTime);
    const isBusy = busyId === ticket.id;
    const left =
      kind === 'waiting' ? minutesUntil(ticket.expectedReadyAt, tickets.data?.serverTime) : null;
    const reach = phoneReach(ticket, tickets.data?.serverTime);
    const unanswered = notAnswering(ticket, tickets.data?.serverTime);
    const ReachIcon = REACH_ICON[reach];
    const stage = orderStage(ticket);
    const id = ticket.id ?? '';
    const label = ticket.label ?? '';
    const etaAllowed =
      kind === 'waiting' && canSetEta(stage) && (stage === null || canManageOrders);
    const etaToggle = etaAllowed ? (
      <EtaToggle
        label={label}
        open={etaFor === id}
        disabled={isBusy}
        onToggle={() => setEtaFor((current) => (current === id ? null : id))}
      />
    ) : null;
    return (
      <li
        key={ticket.id}
        className={[
          'pager-board-tile',
          kind === 'ready' ? 'pager-board-tile--ready' : '',
          stage === 'pending' ? 'pager-board-tile--pending' : '',
          unanswered ? 'pager-board-tile--unanswered' : '',
        ]
          .filter(Boolean)
          .join(' ')}
      >
        <div className="pager-board-tile-top">
          <div className="pager-board-tile-id">
            {ticket.labelKind === 'number' && (
              <span className="pager-board-tile-caption">{t('pager.board.orderCaption')}</span>
            )}
            <bdi
              className={
                ticket.labelKind === 'number'
                  ? 'pager-board-tile-label pager-board-tile-label--num'
                  : 'pager-board-tile-label'
              }
            >
              {ticket.label}
            </bdi>
          </div>
          <span className="pager-board-tile-time">
            {minutes < 1 ? t('pager.board.waitNow') : t('pager.board.waitAgo', { count: minutes })}
          </span>
        </div>

        {stage && <OrderTags stage={stage} source={orderSource(ticket)} />}

        {unanswered && (
          <p className="pager-board-tile-alert" role="status">
            <Megaphone size={14} aria-hidden="true" />
            <span>{t('pager.board.notAnswering', { label: ticket.label ?? '' })}</span>
          </p>
        )}

        <p className={`pager-board-tile-reach pager-board-tile-reach--${reach}`}>
          <ReachIcon size={13} aria-hidden="true" />
          <span>{t(`pager.board.reach.${reach}`)}</span>
        </p>

        {(ticket.acknowledgedAt || left !== null) && (
          <div className="pager-board-tile-meta">
            {ticket.acknowledgedAt && (
              <Badge variant="success">{t('pager.board.acknowledged')}</Badge>
            )}
            {left !== null && (
              <span className="text-xs font-semibold" style={{ color: 'var(--dash-text-dim)' }}>
                {left === 0 ? t('pager.board.dueNow') : t('pager.board.dueIn', { count: left })}
              </span>
            )}
          </div>
        )}

        {stage && canManageOrders && (
          <OrderActions
            label={label}
            stage={stage}
            busy={isBusy}
            onStep={(step, reason) => moveOrder.mutate({ id, step, reason })}
            onRemind={() => changeTicket.mutate({ id, action: 'remind' })}
            etaToggle={etaToggle}
          />
        )}
        {stage && !canManageOrders && (
          <p className="pager-board-tile-note">{t('pager.board.order.readOnly')}</p>
        )}

        {!stage && (
          <div className="pager-board-tile-actions">
            {kind === 'waiting' ? (
              <>
                <Button
                  size="sm"
                  variant="default"
                  className="pager-board-ready-btn flex-1"
                  aria-label={t('pager.board.actionFor', {
                    action: t('pager.board.markReady'),
                    label: ticket.label ?? '',
                  })}
                  disabled={isBusy}
                  onClick={() => changeTicket.mutate({ id: ticket.id ?? '', action: 'ready' })}
                >
                  <BellRing size={14} aria-hidden="true" />
                  {t('pager.board.markReady')}
                </Button>
                {etaToggle}
                <Button
                  size="icon"
                  variant="outline"
                  className="pager-board-icon-btn"
                  aria-label={t('pager.board.actionFor', {
                    action: t('pager.board.remove'),
                    label: ticket.label ?? '',
                  })}
                  disabled={isBusy}
                  onClick={() => changeTicket.mutate({ id: ticket.id ?? '', action: 'collect' })}
                >
                  <X size={15} aria-hidden="true" />
                </Button>
              </>
            ) : (
              <>
                <Button
                  size="sm"
                  variant="default"
                  className="pager-board-collect-btn flex-1"
                  aria-label={t('pager.board.actionFor', {
                    action: t('pager.board.collect'),
                    label: ticket.label ?? '',
                  })}
                  disabled={isBusy}
                  onClick={() => changeTicket.mutate({ id: ticket.id ?? '', action: 'collect' })}
                >
                  <Check size={14} aria-hidden="true" />
                  {t('pager.board.collect')}
                </Button>
                <Button
                  size="icon"
                  variant="outline"
                  className="pager-board-icon-btn"
                  aria-label={t('pager.board.actionFor', {
                    action: t('pager.board.remind'),
                    label: ticket.label ?? '',
                  })}
                  disabled={isBusy}
                  onClick={() => changeTicket.mutate({ id: ticket.id ?? '', action: 'remind' })}
                >
                  <BellRing size={15} aria-hidden="true" />
                </Button>
                <Button
                  size="icon"
                  variant="outline"
                  className="pager-board-icon-btn"
                  aria-label={t('pager.board.actionFor', {
                    action: t('pager.board.undo'),
                    label: ticket.label ?? '',
                  })}
                  disabled={isBusy}
                  onClick={() => changeTicket.mutate({ id: ticket.id ?? '', action: 'undo' })}
                >
                  <RotateCcw size={15} aria-hidden="true" />
                </Button>
              </>
            )}
          </div>
        )}

        {etaToggle && etaFor === id && (
          <EtaPanel
            label={label}
            left={left}
            busy={isBusy}
            onSet={(minutes) => setEta.mutate({ id, minutes })}
          />
        )}
      </li>
    );
  };

  const renderOrderLane = (
    title: string,
    emptyText: string,
    items: Ticket[],
    kind: 'waiting' | 'ready'
  ): React.JSX.Element => (
    <section className={`pager-board-lane ${kind === 'ready' ? 'pager-board-lane--ready' : ''}`}>
      <div className="pager-board-lane-head">
        <h2 className="pager-board-lane-title">
          {title}
          <span
            className={`pager-board-count ${kind === 'ready' && items.length > 0 ? 'pager-board-count--ready' : ''}`}
          >
            {items.length}
          </span>
        </h2>
        {items.some((ticket) => !orderStage(ticket) || canManageOrders) &&
          (kind === 'ready' ? (
            <GuideMarker topic="pager.board.collect" className="mx-4 my-3" />
          ) : (
            <GuideMarker topic="pager.board.ready" className="mx-4 my-3" />
          ))}
      </div>
      {kind === 'waiting' &&
        showTimingHelp &&
        items.some((ticket) => {
          const stage = orderStage(ticket);
          return canSetEta(stage) && (!stage || canManageOrders);
        }) && (
          <GuideBeside guide="pager.board.eta" className="min-h-11 gap-4 pe-5 text-xs">
            <span>{t('pager.board.eta.button')}</span>
          </GuideBeside>
        )}
      {showOrderHelp && canManageOrders && items.some((ticket) => orderStage(ticket)) && (
        <GuideBeside guide="pager.board.orders" className="min-h-11 gap-4 pe-5 text-xs">
          <span>{t('pager.board.orderCaption')}</span>
        </GuideBeside>
      )}
      {items.length === 0 ? (
        <p className="pager-board-empty">{emptyText}</p>
      ) : (
        <ul className="pager-board-grid" role="list">
          {items.map((ticket) => renderOrderTile(ticket, kind))}
        </ul>
      )}
    </section>
  );

  return (
    <>
      <HelmetContainer title={t('pager.board.pageTitle')} />
      {/* Laid out by its own width, not the window's: the demo shows it beside a phone. */}
      <div className="@container pager-board-root">
        <header className="pager-board-toolbar">
          <div className="pager-board-toolbar-start">
            {!sandbox && (
              <GuideBeside guide="pager.board" className="gap-4 pe-5 min-h-11">
                <h1 className="pager-board-heading">
                  <BellRing size={17} aria-hidden="true" />
                  <span>{t('pager.board.heading')}</span>
                </h1>
              </GuideBeside>
            )}
            {settings.data && (
              <span
                className={`pager-board-status-pill ${pagerEnabled ? 'pager-board-status-pill--on' : 'pager-board-status-pill--off'}`}
              >
                <span className="pager-board-status-dot" aria-hidden="true" />
                {t(pagerEnabled ? 'pager.board.statusOn' : 'pager.board.statusOff')}
              </span>
            )}
          </div>

          <div className="pager-board-toolbar-actions">
            {!sandbox && customerLink && (
              <Button
                size="sm"
                variant="outline"
                className={qrOpen ? 'pager-board-toggle-active' : undefined}
                aria-expanded={qrOpen}
                onClick={() => setQrOpen((openState) => !openState)}
              >
                <QrCode size={15} aria-hidden="true" />
                <span>{t('pager.board.qrButton')}</span>
              </Button>
            )}
            {!sandbox && (
              <>
                <Link
                  to={PAGER_STATS_PATH}
                  className="portal-button portal-button--outline portal-button--sm"
                >
                  <BarChart3 size={15} aria-hidden="true" />
                  {t('pager.board.statsLink')}
                </Link>
                <Link
                  to={PAGER_DISPLAY_PATH}
                  className="portal-button portal-button--outline portal-button--sm"
                >
                  <MonitorSmartphone size={15} aria-hidden="true" />
                  {t('pager.board.displayLink')}
                </Link>
                <Link
                  to={PAGER_POSTER_PATH}
                  className="portal-button portal-button--outline portal-button--sm"
                >
                  <Printer size={15} aria-hidden="true" />
                  {t('pager.board.posterLink')}
                </Link>
              </>
            )}
            {canSwitchBusy && (
              <Button
                size="sm"
                variant="outline"
                className={busyOpen || busyExtra > 0 ? 'pager-board-toggle-active' : undefined}
                aria-expanded={busyOpen}
                onClick={() => setBusyOpen((openState) => !openState)}
              >
                <Flame size={15} aria-hidden="true" />
                <span>{t('pager.board.busy.button')}</span>
              </Button>
            )}
            <Button
              size="sm"
              variant="outline"
              className={settingsOpen ? 'pager-board-toggle-active' : undefined}
              aria-expanded={settingsOpen}
              onClick={() => setSettingsOpen((openState) => !openState)}
            >
              <Settings2 size={15} aria-hidden="true" />
              <span>{t('pager.board.settingsButton')}</span>
            </Button>
          </div>
        </header>

        {boardError && <Alert variant="destructive">{t(`pager.board.${boardError}`)}</Alert>}
        {settings.data && !settings.data.enabled && (
          <Alert variant="warning">{t('pager.board.disabledNotice')}</Alert>
        )}
        {busyExtra > 0 && (
          <BusyBanner
            extra={busyExtra}
            left={busyLeft}
            canChange={canSwitchBusy}
            busy={busyMode.isPending}
            onTurnOff={() => setBusyMode(0)}
          />
        )}
        {busyOpen && canSwitchBusy && (
          <BusyPanel
            busy={busyMode.isPending}
            onStart={(extraMinutes, forMinutes) =>
              setBusyMode(extraMinutes, forMinutes, () => setBusyOpen(false))
            }
          />
        )}

        {qrOpen && customerLink && (
          <section className="pager-board-drawer pager-board-qr-drawer">
            <div className="rounded-lg bg-white p-2">
              <VenueQr url={customerLink} size={140} />
            </div>
            <div className="min-w-0 flex-1 space-y-1">
              <GuideBeside guide="pager.board.qr" className="gap-4 pe-5 min-h-11">
                <h2 className="text-sm font-semibold" style={{ color: 'var(--dash-text)' }}>
                  {t('pager.board.qrHeading')}
                </h2>
              </GuideBeside>
              <p className="text-xs" style={{ color: 'var(--dash-text-dim)' }}>
                {t('pager.board.qrHint')}
              </p>
              <a
                href={customerLink}
                target="_blank"
                rel="noreferrer"
                dir="ltr"
                className="inline-block break-all pt-1 text-xs underline"
                style={{ color: 'var(--dash-text)' }}
              >
                {customerLink}
              </a>
            </div>
          </section>
        )}

        {settingsOpen && (
          <section className="pager-board-drawer" aria-label={t('pager.board.settingsHeading')}>
            {showSettingsHelp && (
              <GuideBeside guide="pager.settings" className="min-h-11 gap-4 pe-5">
                <h2 className="text-sm font-semibold">{t('pager.board.settingsHeading')}</h2>
              </GuideBeside>
            )}
            {settings.isError ? (
              <div className="space-y-2">
                <Alert variant="destructive">{t('pager.board.loadFailed')}</Alert>
                <Button size="sm" variant="outline" onClick={() => void settings.refetch()}>
                  {t('pager.board.retry')}
                </Button>
              </div>
            ) : (
              <div className="pager-board-settings-grid">
                <div>
                  <Switch
                    id={enabledId}
                    label={t('pager.board.enabledLabel')}
                    aria-describedby={`${enabledId}-hint`}
                    checked={pagerEnabled}
                    disabled={settingsLocked}
                    onCheckedChange={(enabled) => updateSettings.mutate({ enabled })}
                  />
                  <GuideBeside guide="pager.settings.enabled" className="gap-4 pe-5 min-h-11">
                    <p
                      id={`${enabledId}-hint`}
                      className="mt-1 text-xs"
                      style={{ color: 'var(--dash-text-dim)' }}
                    >
                      {t('pager.board.enabledHint')}
                    </p>
                  </GuideBeside>
                </div>

                <div className="space-y-1">
                  <GuideBeside guide="pager.settings.labels" className="gap-4 pe-5 min-h-11">
                    <label
                      id={`${labelModeId}-label`}
                      htmlFor={labelModeId}
                      className="block text-xs font-semibold"
                      style={{ color: 'var(--dash-text-muted)' }}
                    >
                      {t('pager.board.labelModeLabel')}
                    </label>
                  </GuideBeside>
                  <Dropdown
                    id={labelModeId}
                    labelId={`${labelModeId}-label`}
                    aria-describedby={`${labelModeId}-hint`}
                    value={labelMode}
                    options={LABEL_MODES.map((mode) => ({
                      value: mode,
                      label: t(`pager.board.labelMode.${mode}`),
                    }))}
                    disabled={settingsLocked}
                    onChange={(mode) => updateSettings.mutate({ labelMode: mode })}
                  />
                  <p
                    id={`${labelModeId}-hint`}
                    className="text-xs"
                    style={{ color: 'var(--dash-text-dim)' }}
                  >
                    {t('pager.board.labelModeHint')}
                  </p>
                </div>

                <div className="space-y-1">
                  <GuideBeside guide="pager.settings.prep" className="gap-4 pe-5 min-h-11">
                    <label
                      id={`${prepId}-label`}
                      htmlFor={prepId}
                      className="block text-xs font-semibold"
                      style={{ color: 'var(--dash-text-muted)' }}
                    >
                      {t('pager.board.prepLabel')}
                    </label>
                  </GuideBeside>
                  <Dropdown
                    id={prepId}
                    labelId={`${prepId}-label`}
                    aria-describedby={`${prepId}-hint`}
                    value={String(settings.data?.prepMinutes ?? 0)}
                    options={PREP_OPTIONS.map((minutes) => ({
                      value: String(minutes),
                      label:
                        minutes === 0
                          ? t('pager.board.prepNone')
                          : t('pager.board.prepMinutes', { count: minutes }),
                    }))}
                    disabled={settingsLocked}
                    onChange={(minutes) => updateSettings.mutate({ prepMinutes: Number(minutes) })}
                  />
                  <p
                    id={`${prepId}-hint`}
                    className="text-xs"
                    style={{ color: 'var(--dash-text-dim)' }}
                  >
                    {t('pager.board.prepHint')}
                  </p>
                </div>
                <div className="space-y-1">
                  <GuideBeside guide="pager.settings.sound" className="gap-4 pe-5 min-h-11">
                    <label
                      id={`${ringtoneId}-label`}
                      htmlFor={ringtoneId}
                      className="block text-xs font-semibold"
                      style={{ color: 'var(--dash-text-muted)' }}
                    >
                      {t('pager.board.ringtoneLabel')}
                    </label>
                  </GuideBeside>
                  <div className="flex gap-2">
                    <div className="min-w-0 flex-1">
                      <Dropdown
                        id={ringtoneId}
                        labelId={`${ringtoneId}-label`}
                        aria-describedby={`${ringtoneId}-hint`}
                        value={asRingtone(settings.data?.ringtone)}
                        options={RINGTONES.map((tone) => ({
                          value: tone.id,
                          label: t(`pager.ringtones.${tone.id}`),
                        }))}
                        disabled={settingsLocked}
                        onChange={(ringtone) => {
                          previewRingtone(ringtone);
                          updateSettings.mutate({ ringtone });
                        }}
                      />
                    </div>
                    <Button
                      type="button"
                      size="sm"
                      variant="outline"
                      className="h-11"
                      aria-label={t('pager.board.ringtonePlay', {
                        tone: t(`pager.ringtones.${asRingtone(settings.data?.ringtone)}`),
                      })}
                      onClick={() => previewRingtone(asRingtone(settings.data?.ringtone))}
                    >
                      <Play size={15} aria-hidden="true" />
                    </Button>
                  </div>
                  <p
                    id={`${ringtoneId}-hint`}
                    className="text-xs"
                    style={{ color: 'var(--dash-text-dim)' }}
                  >
                    {t('pager.board.ringtoneHint')}
                  </p>
                </div>
                <div>
                  <Switch
                    id={numbersId}
                    label={t('pager.board.customerNumbersLabel')}
                    aria-describedby={`${numbersId}-hint`}
                    checked={settings.data?.customerNumbers ?? false}
                    disabled={settingsLocked}
                    onCheckedChange={(customerNumbers) =>
                      updateSettings.mutate({ customerNumbers })
                    }
                  />
                  <GuideBeside guide="pager.settings.numbers" className="gap-4 pe-5 min-h-11">
                    <p
                      id={`${numbersId}-hint`}
                      className="mt-1 text-xs"
                      style={{ color: 'var(--dash-text-dim)' }}
                    >
                      {t('pager.board.customerNumbersHint')}
                    </p>
                  </GuideBeside>
                </div>
                {/* Keyed on the saved link, so a save or another tab's change refills it. */}
                {!sandbox && (
                  <OrderSettings
                    settings={settings.data}
                    locked={settingsLocked}
                    onPatch={(patch) => updateSettings.mutate(patch)}
                  />
                )}
                <ReviewLinkField
                  key={settings.data?.reviewUrl ?? ''}
                  saved={settings.data?.reviewUrl ?? ''}
                  disabled={settingsLocked}
                  saving={updateSettings.isPending}
                  onSave={(reviewUrl) => updateSettings.mutate({ reviewUrl })}
                />

                {!sandbox && (
                  <div className="space-y-1">
                    <p
                      className="text-xs font-semibold"
                      style={{ color: 'var(--dash-text-muted)' }}
                    >
                      {t('pager.board.logoLabel')}
                    </p>
                    <div className="flex items-center gap-3">
                      <VenueLogo src={venue.logoUrl} className="pager-board-logo" />
                      <a
                        href={new URL('/settings/businesses', resolveAppUrl('dash')).href}
                        className="portal-button portal-button--outline portal-button--sm"
                      >
                        {venue.logoUrl ? t('pager.board.logoChange') : t('pager.board.logoAdd')}
                      </a>
                    </div>
                  </div>
                )}

                {!canEditSettings && (
                  <p className="text-xs" style={{ color: 'var(--dash-text-dim)' }}>
                    {t('pager.board.settingsAdminOnly')}
                  </p>
                )}
              </div>
            )}
          </section>
        )}

        {tickets.isPending && (
          <p className="text-sm" role="status" style={{ color: 'var(--dash-text-dim)' }}>
            {t('pager.board.loading')}
          </p>
        )}
        {tickets.isError && !tickets.data && (
          <div className="space-y-2">
            <Alert variant="destructive">{t('pager.board.loadFailed')}</Alert>
            <Button size="sm" variant="outline" onClick={() => void tickets.refetch()}>
              {t('pager.board.retry')}
            </Button>
          </div>
        )}
        {tickets.isError && tickets.data && (
          <p className="text-sm" role="status" style={{ color: 'var(--dash-text-dim)' }}>
            {t('pager.board.connectionLost')}
          </p>
        )}

        {tickets.data && (
          <>
            {pendingCount > 0 && (
              <div role="status">
                <button
                  type="button"
                  className="pager-board-pending-note"
                  onClick={() => setActiveTab('waiting')}
                >
                  <Inbox size={16} aria-hidden="true" />
                  <span>{t('pager.board.order.pendingNotice', { count: pendingCount })}</span>
                </button>
              </div>
            )}
            {/* Segmented tabs on compact screens: keeps 20+ tickets clean without stacked boxes. */}
            <div
              className="pager-board-tabs"
              role="tablist"
              aria-label={t('pager.board.tabsLabel')}
            >
              {(
                [
                  { id: 'new', label: t('pager.board.newColumn'), count: newPhones.length },
                  { id: 'waiting', label: t('pager.board.waitingColumn'), count: waiting.length },
                  { id: 'ready', label: t('pager.board.readyColumn'), count: ready.length },
                ] as const
              ).map((tab) => (
                <button
                  key={tab.id}
                  type="button"
                  role="tab"
                  aria-selected={activeTab === tab.id}
                  className={`pager-board-tab ${activeTab === tab.id ? 'pager-board-tab--active' : ''}`}
                  onClick={() => setActiveTab(tab.id)}
                >
                  <span>{tab.label}</span>
                  <span
                    className={`pager-board-tab-count ${tab.id === 'waiting' && pendingCount > 0 ? 'pager-board-tab-count--pending' : ''}`}
                  >
                    {tab.count}
                  </span>
                </button>
              ))}
            </div>

            <div className="pager-board-workspace" data-active-tab={activeTab}>
              <div className="pager-board-section pager-board-section--new">
                <NewPhonesDock
                  phones={newPhones}
                  selectedId={selectedNewId}
                  onSelect={setSelectedNewId}
                  labelMode={labelMode}
                  prepMinutes={settings.data?.prepMinutes ?? 0}
                  serverTime={tickets.data.serverTime}
                  busyId={busyId}
                  onLabel={(id, label, prepMinutes, done) => {
                    labelTicket.mutate(
                      { id, label, prepMinutes },
                      {
                        onSuccess: () => {
                          done();
                          setSelectedNewId(undefined);
                        },
                      }
                    );
                  }}
                  onRemove={(id) => changeTicket.mutate({ id, action: 'collect' })}
                />
              </div>

              <div className="pager-board-lanes">
                <div className="pager-board-section pager-board-section--waiting">
                  {renderOrderLane(
                    t('pager.board.waitingColumn'),
                    t('pager.board.emptyWaiting'),
                    waiting,
                    'waiting'
                  )}
                </div>
                <div className="pager-board-section pager-board-section--ready">
                  {renderOrderLane(
                    t('pager.board.readyColumn'),
                    t('pager.board.emptyReady'),
                    ready,
                    'ready'
                  )}
                </div>
              </div>
            </div>
          </>
        )}
      </div>
    </>
  );
};

export default Board;
