import { GuideBeside } from '../../../../shared/components/GuideBeside';
import React, { useEffect, useId, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Switch } from '@voxire/ui';
import type { GetSettingsResponse, UpdateSettingsRequest } from '@voxire/voxie/pager/v1/types';
import { BellRing, Check, ChefHat, Clock, Flame, RotateCcw, X } from 'lucide-react';
import { Button } from '../../../../shared/components/ui';
import { Dropdown } from '../../shared/components/Dropdown';
import {
  BUSY_EXTRA_OPTIONS,
  BUSY_FOR_OPTIONS,
  ETA_MAX_MINUTES,
  ETA_MIN_MINUTES,
  ETA_STEPS,
  MENU_ORDER_TYPES,
  NEXT_STEP,
  type OrderSource,
  type OrderStage,
  type OrderStep,
  canCancel,
  capacityChoices,
  menuOrderTypesPatch,
  shiftedEta,
} from './orderSteps';

const STEP_ICON: Record<OrderStage, typeof Check> = {
  pending: Check,
  confirmed: ChefHat,
  preparing: BellRing,
  ready: Check,
};

export function OrderTags({
  stage,
  source,
}: {
  stage: OrderStage;
  source: OrderSource | null;
}): React.JSX.Element {
  const { t } = useTranslation('pager');
  return (
    <div className="pager-board-order-tags">
      <span className={`pager-board-stage pager-board-stage--${stage}`}>
        {stage === 'pending' && <span className="pager-board-stage-dot" aria-hidden="true" />}
        {t(`pager.board.order.stage.${stage}`)}
      </span>
      {source && (
        <span className="pager-board-source">{t(`pager.board.order.source.${source}`)}</span>
      )}
    </div>
  );
}

interface CancelFormProps {
  label: string;
  rejecting: boolean;
  busy: boolean;
  onCancel: (reason: string) => void;
  onKeep: () => void;
}

/** Calling an order off asks why, since the customer is told. */
function CancelForm({
  label,
  rejecting,
  busy,
  onCancel,
  onKeep,
}: CancelFormProps): React.JSX.Element {
  const { t } = useTranslation('pager');
  const id = useId();
  const [reason, setReason] = useState('');
  const input = useRef<HTMLInputElement>(null);
  // The form opens on the staff's own click, so its field takes the focus.
  useEffect(() => input.current?.focus(), []);
  const confirm = t(
    rejecting ? 'pager.board.order.confirmReject' : 'pager.board.order.confirmCancel'
  );
  return (
    <form
      className="pager-board-cancel"
      onSubmit={(event) => {
        event.preventDefault();
        if (!busy) onCancel(reason.trim());
      }}
    >
      <label htmlFor={id} className="pager-board-cancel-label">
        {t('pager.board.order.reasonLabel')}
      </label>
      <input
        id={id}
        dir="auto"
        autoComplete="off"
        maxLength={120}
        placeholder={t('pager.board.order.reasonPlaceholder')}
        value={reason}
        onChange={(event) => setReason(event.target.value)}
        className="pager-board-assign-input"
        ref={input}
      />
      <div className="pager-board-cancel-actions">
        <Button
          type="submit"
          size="sm"
          variant="destructive"
          disabled={busy}
          aria-label={t('pager.board.actionFor', { action: confirm, label })}
        >
          {confirm}
        </Button>
        <Button type="button" size="sm" variant="ghost" onClick={onKeep}>
          {t('pager.board.order.keep')}
        </Button>
      </div>
    </form>
  );
}

interface OrderActionsProps {
  label: string;
  stage: OrderStage;
  busy: boolean;
  onStep: (step: OrderStep, reason?: string) => void;
  onRemind: () => void;
  /** The ready-time button, placed with the other actions. */
  etaToggle?: React.ReactNode;
}

/** What staff who manage orders can do with an order at each step. */
export function OrderActions({
  label,
  stage,
  busy,
  onStep,
  onRemind,
  etaToggle,
}: OrderActionsProps): React.JSX.Element {
  const { t } = useTranslation('pager');
  const [cancelling, setCancelling] = useState(false);
  const actionFor = (action: string): string => t('pager.board.actionFor', { action, label });
  const primary = t(`pager.board.order.next.${stage}`);
  const PrimaryIcon = STEP_ICON[stage];
  const cancelText = t(
    stage === 'pending' ? 'pager.board.order.reject' : 'pager.board.order.cancel'
  );

  return (
    <>
      <div className="pager-board-tile-actions">
        <Button
          size="sm"
          variant="default"
          className={`${stage === 'ready' ? 'pager-board-collect-btn' : 'pager-board-ready-btn'} flex-1`}
          aria-label={actionFor(primary)}
          disabled={busy}
          onClick={() => onStep(NEXT_STEP[stage])}
        >
          <PrimaryIcon size={14} aria-hidden="true" />
          {primary}
        </Button>
        {stage === 'ready' && (
          <>
            <Button
              size="icon"
              variant="outline"
              className="pager-board-icon-btn"
              aria-label={actionFor(t('pager.board.remind'))}
              disabled={busy}
              onClick={onRemind}
            >
              <BellRing size={15} aria-hidden="true" />
            </Button>
            <Button
              size="icon"
              variant="outline"
              className="pager-board-icon-btn"
              aria-label={actionFor(t('pager.board.undo'))}
              disabled={busy}
              onClick={() => onStep('preparing')}
            >
              <RotateCcw size={15} aria-hidden="true" />
            </Button>
          </>
        )}
        {etaToggle}
        {canCancel(stage) &&
          (stage === 'pending' ? (
            <Button
              size="sm"
              variant="outline"
              className="pager-board-reject-btn"
              aria-label={actionFor(cancelText)}
              aria-expanded={cancelling}
              disabled={busy}
              onClick={() => setCancelling((open) => !open)}
            >
              {cancelText}
            </Button>
          ) : (
            <Button
              size="icon"
              variant="outline"
              className="pager-board-icon-btn pager-board-reject-btn"
              aria-label={actionFor(cancelText)}
              aria-expanded={cancelling}
              disabled={busy}
              onClick={() => setCancelling((open) => !open)}
            >
              <X size={15} aria-hidden="true" />
            </Button>
          ))}
      </div>
      {cancelling && canCancel(stage) && (
        <CancelForm
          label={label}
          rejecting={stage === 'pending'}
          busy={busy}
          onKeep={() => setCancelling(false)}
          onCancel={(reason) => onStep('cancelled', reason || undefined)}
        />
      )}
    </>
  );
}

export function EtaToggle({
  label,
  open,
  disabled,
  onToggle,
}: {
  label: string;
  open: boolean;
  disabled: boolean;
  onToggle: () => void;
}): React.JSX.Element {
  const { t } = useTranslation('pager');
  return (
    <Button
      size="icon"
      variant="outline"
      className={`pager-board-icon-btn ${open ? 'pager-board-toggle-active' : ''}`}
      aria-label={t('pager.board.actionFor', { action: t('pager.board.eta.button'), label })}
      aria-expanded={open}
      disabled={disabled}
      onClick={onToggle}
    >
      <Clock size={15} aria-hidden="true" />
    </Button>
  );
}

interface EtaPanelProps {
  label: string;
  /** Minutes left on the current estimate; null without one. */
  left: number | null;
  busy: boolean;
  onSet: (minutes: number) => void;
}

/** Moves a waiting order's estimate, in minutes from now. */
export function EtaPanel({ label, left, busy, onSet }: EtaPanelProps): React.JSX.Element {
  const { t } = useTranslation('pager');
  const id = useId();
  const [custom, setCustom] = useState('');
  const typed = Number(custom);
  const customValid =
    custom.trim() !== '' &&
    Number.isInteger(typed) &&
    typed >= ETA_MIN_MINUTES &&
    typed <= ETA_MAX_MINUTES;

  return (
    <div
      className="pager-board-eta"
      role="group"
      aria-label={t('pager.board.eta.group', { label })}
    >
      {ETA_STEPS.map((step) => {
        const next = shiftedEta(left, step);
        return (
          <button
            key={step}
            type="button"
            className="pager-board-eta-step"
            aria-label={t(step < 0 ? 'pager.board.eta.sooner' : 'pager.board.eta.later', {
              count: Math.abs(step),
            })}
            disabled={busy || next === null}
            onClick={() => next !== null && onSet(next)}
          >
            <bdi dir="ltr">{step < 0 ? `−${Math.abs(step)}` : `+${step}`}</bdi>
          </button>
        );
      })}
      <form
        className="pager-board-eta-custom"
        onSubmit={(event) => {
          event.preventDefault();
          if (customValid && !busy) onSet(typed);
        }}
      >
        <label htmlFor={id} className="sr-only">
          {t('pager.board.eta.custom')}
        </label>
        <input
          id={id}
          type="number"
          inputMode="numeric"
          min={ETA_MIN_MINUTES}
          max={ETA_MAX_MINUTES}
          placeholder={t('pager.board.eta.customPlaceholder')}
          value={custom}
          onChange={(event) => setCustom(event.target.value)}
          className="pager-board-eta-input"
        />
        <Button type="submit" size="sm" variant="outline" disabled={!customValid || busy}>
          {t('pager.board.eta.set')}
        </Button>
      </form>
    </div>
  );
}

export function BusyBanner({
  extra,
  left,
  canChange,
  busy,
  onTurnOff,
}: {
  extra: number;
  left: number | null;
  canChange: boolean;
  busy: boolean;
  onTurnOff: () => void;
}): React.JSX.Element {
  const { t } = useTranslation('pager');
  return (
    <div className="pager-board-busy" role="status">
      <Flame size={16} aria-hidden="true" />
      <p className="pager-board-busy-text">
        <strong>{t('pager.board.busy.banner', { count: extra })}</strong>
        {left !== null && left > 0 && <span>{t('pager.board.busy.left', { count: left })}</span>}
      </p>
      {canChange && (
        <Button size="sm" variant="outline" disabled={busy} onClick={onTurnOff}>
          {t('pager.board.busy.turnOff')}
        </Button>
      )}
    </div>
  );
}

function ChoiceGroup<T extends number>({
  label,
  options,
  value,
  format,
  onChange,
}: {
  label: string;
  options: readonly T[];
  value: T;
  format: (option: T) => string;
  onChange: (option: T) => void;
}): React.JSX.Element {
  return (
    <div className="space-y-1">
      <p className="text-xs font-semibold" style={{ color: 'var(--dash-text-muted)' }}>
        {label}
      </p>
      <div className="flex flex-wrap gap-1" role="group" aria-label={label}>
        {options.map((option) => (
          <button
            key={option}
            type="button"
            aria-pressed={value === option}
            onClick={() => onChange(option)}
            className="pager-board-choice"
          >
            {format(option)}
          </button>
        ))}
      </div>
    </div>
  );
}

/** Busy Mode: extra minutes on every new estimate for a while. */
export function BusyPanel({
  busy,
  onStart,
}: {
  busy: boolean;
  onStart: (extraMinutes: number, forMinutes: number) => void;
}): React.JSX.Element {
  const { t } = useTranslation('pager');
  const [extra, setExtra] = useState<(typeof BUSY_EXTRA_OPTIONS)[number]>(15);
  const [forMinutes, setForMinutes] = useState<(typeof BUSY_FOR_OPTIONS)[number]>(30);
  return (
    <section className="pager-board-drawer space-y-3" aria-label={t('pager.board.busy.heading')}>
      <div>
        <GuideBeside guide="pager.board.busy" className="gap-4 pe-5 min-h-11">
          <h2 className="text-sm font-semibold" style={{ color: 'var(--dash-text)' }}>
            {t('pager.board.busy.heading')}
          </h2>
        </GuideBeside>
        <p className="text-xs" style={{ color: 'var(--dash-text-dim)' }}>
          {t('pager.board.busy.hint')}
        </p>
      </div>
      <div className="flex flex-wrap items-end gap-4">
        <ChoiceGroup
          label={t('pager.board.busy.extraLabel')}
          options={BUSY_EXTRA_OPTIONS}
          value={extra}
          format={(minutes) => t('pager.board.busy.extraOption', { count: minutes })}
          onChange={setExtra}
        />
        <ChoiceGroup
          label={t('pager.board.busy.forLabel')}
          options={BUSY_FOR_OPTIONS}
          value={forMinutes}
          format={(minutes) => t('pager.board.prepMinutes', { count: minutes })}
          onChange={setForMinutes}
        />
        <Button
          size="sm"
          className="pager-board-ready-btn"
          disabled={busy}
          onClick={() => onStart(extra, forMinutes)}
        >
          <Flame size={14} aria-hidden="true" />
          {t('pager.board.busy.turnOn')}
        </Button>
      </div>
    </section>
  );
}

/** The venue's order settings, cells of the settings drawer's grid. */
export function OrderSettings({
  settings,
  locked,
  onPatch,
}: {
  settings: GetSettingsResponse | undefined;
  locked: boolean;
  onPatch: (patch: UpdateSettingsRequest) => void;
}): React.JSX.Element {
  const { t } = useTranslation('pager');
  const menuId = useId();
  const typesId = useId();
  const counterId = useId();
  const capacityId = useId();
  const menuOrders = settings?.menuOrders ?? false;
  const types = settings?.menuOrderTypes ?? [];
  const capacity = settings?.ordersPer15min ?? 0;

  return (
    <>
      <div>
        <Switch
          id={menuId}
          label={t('pager.board.orderSettings.menuOrdersLabel')}
          aria-describedby={`${menuId}-hint`}
          checked={menuOrders}
          disabled={locked}
          onCheckedChange={(on) => onPatch({ menuOrders: on })}
        />
        <GuideBeside guide="pager.settings.menu" className="gap-4 pe-5 min-h-11">
          <p
            id={`${menuId}-hint`}
            className="mt-1 text-xs"
            style={{ color: 'var(--dash-text-dim)' }}
          >
            {t('pager.board.orderSettings.menuOrdersHint')}
          </p>
        </GuideBeside>
      </div>

      <fieldset className="space-y-1" aria-describedby={`${typesId}-hint`}>
        <legend className="text-xs font-semibold" style={{ color: 'var(--dash-text-muted)' }}>
          {t('pager.board.orderSettings.menuOrderTypesLabel')}
        </legend>
        <div className="flex flex-wrap gap-x-4 gap-y-1">
          {MENU_ORDER_TYPES.map((type) => (
            <label key={type} className="pager-board-check">
              <input
                type="checkbox"
                checked={types.includes(type)}
                disabled={locked || !menuOrders}
                onChange={(event) =>
                  onPatch({
                    menuOrderTypes: menuOrderTypesPatch(types, type, event.target.checked),
                  })
                }
              />
              <span>{t(`pager.board.orderSettings.menuOrderType.${type}`)}</span>
            </label>
          ))}
        </div>
        <p id={`${typesId}-hint`} className="text-xs" style={{ color: 'var(--dash-text-dim)' }}>
          {t('pager.board.orderSettings.menuOrderTypesHint')}
        </p>
      </fieldset>

      <div>
        <Switch
          id={counterId}
          label={t('pager.board.orderSettings.counterOrdersLabel')}
          aria-describedby={`${counterId}-hint`}
          checked={settings?.counterOrders ?? false}
          disabled={locked}
          onCheckedChange={(on) => onPatch({ counterOrders: on })}
        />
        <p
          id={`${counterId}-hint`}
          className="mt-1 text-xs"
          style={{ color: 'var(--dash-text-dim)' }}
        >
          {t('pager.board.orderSettings.counterOrdersHint')}
        </p>
      </div>

      <div className="space-y-1">
        <GuideBeside guide="pager.settings.capacity" className="gap-4 pe-5 min-h-11">
          <label
            id={`${capacityId}-label`}
            htmlFor={capacityId}
            className="block text-xs font-semibold"
            style={{ color: 'var(--dash-text-muted)' }}
          >
            {t('pager.board.orderSettings.capacityLabel')}
          </label>
        </GuideBeside>
        <Dropdown
          id={capacityId}
          labelId={`${capacityId}-label`}
          aria-describedby={`${capacityId}-hint`}
          value={String(capacity)}
          options={capacityChoices(capacity).map((orders) => ({
            value: String(orders),
            label:
              orders === 0
                ? t('pager.board.orderSettings.capacityOff')
                : t('pager.board.orderSettings.capacityOption', { count: orders }),
          }))}
          disabled={locked}
          onChange={(orders) => onPatch({ ordersPer15min: Number(orders) })}
        />
        <p id={`${capacityId}-hint`} className="text-xs" style={{ color: 'var(--dash-text-dim)' }}>
          {t('pager.board.orderSettings.capacityHint')}
        </p>
      </div>
    </>
  );
}
