import { GuideMarker } from '@voxire/guide';
import { GuideBeside } from '../../shared/components/GuideBeside';
import { PageHeader } from '../../shared/components/dash/PageHeader';
import { isAllowedCheckoutUrl } from '../../shared/utils/checkoutUrl';
import React, { useMemo, useState } from 'react';
import { HelmetContainer } from '@voxire/components';
import { useTranslation } from 'react-i18next';
import {
  AlertCircle,
  CalendarDays,
  Check,
  CheckCircle2,
  Clock,
  Download,
  ReceiptText,
  Sparkles,
  Users,
  WalletCards,
  XCircle,
} from 'lucide-react';
import { APP_CONFIG, APP_URLS } from '@voxire/config';
import type { AppId } from '@voxire/config';
import { EmptyState } from '../../shared/components/dash/EmptyState';
import {
  useBillingDetail,
  useBillingHistory,
  useListPlans,
  useMySubscription,
  useWhopCheckout,
  useWhopMembership,
  centsToDisplay,
  trialDaysLeft,
  type BillingDetailPayload,
  type BillingHistoryMonth,
  type BillingLineItem,
  type PlanPayload,
  type SubscriptionPayload,
} from '../../shared/hooks/queries/useSubscription';

type BillingCycle = 'monthly' | 'yearly';
type SubStatus = SubscriptionPayload['status'];

interface StatusConfig {
  label: string;
  color: string;
  bg: string;
  Icon: React.ComponentType<{ size?: number }>;
}

const STATUS_MAP: Record<SubStatus, StatusConfig> = {
  active: {
    label: 'Active',
    color: 'var(--status-active)',
    bg: 'var(--status-active-bg)',
    Icon: CheckCircle2,
  },
  trial: {
    label: 'Trial',
    color: 'var(--status-trial)',
    bg: 'var(--status-trial-bg)',
    Icon: Clock,
  },
  past_due: {
    label: '',
    color: 'var(--status-expired)',
    bg: 'var(--status-expired-bg)',
    Icon: AlertCircle,
  },
  cancelled: {
    label: 'Cancelled',
    color: 'var(--status-cancelled)',
    bg: 'var(--status-cancelled-bg)',
    Icon: XCircle,
  },
  expired: {
    label: 'Expired',
    color: 'var(--status-expired)',
    bg: 'var(--status-expired-bg)',
    Icon: AlertCircle,
  },
};

function formatMonth(iso: string): string {
  if (!iso) return 'Billing Period';
  const normalizedIso = iso.includes('-') && iso.length === 7 ? `${iso}-01` : iso;
  const date = new Date(normalizedIso);
  if (Number.isNaN(date.getTime())) return iso;
  return date.toLocaleDateString('en-US', { month: 'long', year: 'numeric', timeZone: 'UTC' });
}

function formatDate(iso: string): string {
  if (!iso) return '';
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return iso;
  return date.toLocaleDateString('en-US', {
    month: 'short',
    day: 'numeric',
    year: 'numeric',
    timeZone: 'UTC',
  });
}

function planPrice(plan: PlanPayload, cycle: BillingCycle): number {
  if (cycle === 'yearly' && plan.annualPricePerSeatCents > 0) {
    return plan.annualPricePerSeatCents * 12;
  }
  return plan.pricePerSeatCents;
}

function discountLabel(plan: PlanPayload): string | null {
  if (plan.pricePerSeatCents <= 0 || plan.annualPricePerSeatCents <= 0) return null;
  const annualMonthlyEquivalent = plan.annualPricePerSeatCents;
  const discount = Math.round((1 - annualMonthlyEquivalent / plan.pricePerSeatCents) * 100);
  return discount > 0 ? `Save ${discount}%` : null;
}

function grantDetail(planName: string, grantExpiresAt?: string | null): string {
  if (!grantExpiresAt) return `${planName} access granted`;
  return `${planName} access granted until ${formatDate(grantExpiresAt)}`;
}

function splitIncludedSeats(
  seats: number,
  includedLimit: number
): { included: number; billable: number } {
  const safeSeats = Math.max(0, seats);
  const safeLimit = Math.max(0, includedLimit);
  const included = Math.min(safeSeats, safeLimit);
  return { included, billable: Math.max(0, safeSeats - included) };
}

const SectionHeader: React.FC<{
  title: string;
  guide?: import('@voxire/guide').GuideTopicId;
  description?: string;
  action?: React.ReactNode;
}> = ({ title, description, action, guide }) => (
  <div className="flex items-end justify-between gap-4">
    <div>
      <GuideBeside guide={guide}>
        <h2 className="text-sm font-semibold" style={{ color: 'var(--dash-text)' }}>
          {title}
        </h2>
      </GuideBeside>
      {description ? (
        <p className="text-xs mt-0.5" style={{ color: 'var(--dash-text-dim)' }}>
          {description}
        </p>
      ) : null}
    </div>
    {action}
  </div>
);

const StatusBadge: React.FC<{ status: SubStatus }> = ({ status }) => {
  const { t } = useTranslation();
  const cfg = STATUS_MAP[status] ?? STATUS_MAP.expired;
  const { Icon } = cfg;
  return (
    <span
      className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-xs font-semibold"
      style={{ color: cfg.color, background: cfg.bg }}
    >
      <Icon size={10} />
      {status === 'past_due' ? t('billing.pastDue') : cfg.label}
    </span>
  );
};

const AppPill: React.FC<{ appId: string }> = ({ appId }) => {
  const id = appId as AppId;
  const config = APP_CONFIG[id];
  const name = config?.name ?? appId;
  // APP_URLS is typed Record<AppId, string>, but `id` is an `as AppId` cast on
  // an arbitrary string, so an unknown app id lands here with no entry.
  // Annotated honestly so the guard below is doing something.
  const url: string | undefined = APP_URLS[id];

  const pill = (
    <span
      className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-xs font-medium"
      style={{
        background: 'var(--accent-muted)',
        color: 'var(--accent-on-muted)',
        border: '1px solid var(--accent-border)',
      }}
    >
      {name}
    </span>
  );

  if (!url) return pill;

  return (
    <a href={url} target="_blank" rel="noopener noreferrer">
      {pill}
    </a>
  );
};

const CycleToggle: React.FC<{
  cycle: BillingCycle;
  onChange: (cycle: BillingCycle) => void;
  disabled?: boolean;
}> = ({ cycle, onChange, disabled = false }) => (
  <div
    className="inline-flex rounded-lg p-0.5"
    style={{ background: 'var(--dash-card)', border: '1px solid var(--dash-border)' }}
  >
    {(['monthly', 'yearly'] as const).map((value) => {
      const active = cycle === value;
      return (
        <button
          key={value}
          type="button"
          onClick={() => {
            if (!disabled) onChange(value);
          }}
          disabled={disabled}
          className="px-3 py-1.5 rounded-md text-xs font-semibold transition-colors capitalize disabled:cursor-not-allowed disabled:opacity-60"
          style={{
            background: active ? 'var(--dash-active)' : 'transparent',
            color: active ? 'var(--dash-text)' : 'var(--dash-text-muted)',
          }}
        >
          {value}
        </button>
      );
    })}
  </div>
);

const SummaryTile: React.FC<{
  label: React.ReactNode;
  value: string;
  detail?: string;
  icon: React.ComponentType<{ size?: number; style?: React.CSSProperties }>;
  children?: React.ReactNode;
}> = ({ label, value, detail, icon: Icon, children }) => (
  <div
    className="rounded-xl p-4 min-h-[116px] flex flex-col justify-between"
    style={{ background: 'var(--dash-card)', border: '1px solid var(--dash-border)' }}
  >
    <div className="flex items-center justify-between gap-3">
      <p
        className="text-[11px] font-semibold uppercase tracking-wider"
        style={{ color: 'var(--dash-text-dim)' }}
      >
        {label}
      </p>
      <Icon size={15} style={{ color: 'var(--dash-text-dim)' }} />
    </div>
    <div>
      <div className="flex items-center gap-2">
        <p className="text-2xl font-bold" style={{ color: 'var(--dash-text)' }}>
          {value}
        </p>
        {children}
      </div>
      {detail ? (
        <p className="text-xs mt-1" style={{ color: 'var(--dash-text-muted)' }}>
          {detail}
        </p>
      ) : null}
    </div>
  </div>
);

const BillingSummary: React.FC<{
  sub: SubscriptionPayload | null | undefined;
  billing: BillingDetailPayload | null | undefined;
}> = ({ sub, billing }) => {
  const isGranted = Boolean(sub?.isGranted ?? billing?.isGranted);
  const seats = billing?.currentSeatCount ?? sub?.seatCount ?? 0;
  const includedSeatLimit = billing?.includedSeatLimit ?? sub?.includedSeatLimit ?? 10;
  const includedSeatCount =
    billing?.includedSeatCount ??
    sub?.includedSeatCount ??
    splitIncludedSeats(seats, includedSeatLimit).included;
  const billableSeatCount =
    billing?.billableSeatCount ??
    sub?.billableSeatCount ??
    splitIncludedSeats(seats, includedSeatLimit).billable;
  const planName = sub?.planName ?? billing?.planName ?? 'No plan';
  const trialDays = trialDaysLeft(sub?.trialEndsAt ?? null);
  const nextDate = billing?.nextBillingDate ?? sub?.nextBillingDate;
  const grantExpiresAt = sub?.grantExpiresAt ?? billing?.grantExpiresAt;

  return (
    <section className="space-y-3">
      <SectionHeader title="Overview" description="Current plan, spend, seats, and renewal." />
      <div className="grid grid-cols-1 sm:grid-cols-2 xl:grid-cols-4 gap-3">
        <SummaryTile
          label="Current plan"
          value={isGranted ? 'Granted' : planName}
          detail={
            isGranted
              ? grantDetail(planName, grantExpiresAt)
              : (sub?.planSlug ?? 'Select a plan to activate billing')
          }
          icon={Sparkles}
        >
          {sub ? <StatusBadge status={sub.status} /> : null}
        </SummaryTile>
        <SummaryTile
          label="Spent this month"
          value={billing ? centsToDisplay(billing.totalCents) : '$0.00'}
          detail={billing ? formatMonth(billing.billingMonth) : 'No usage yet'}
          icon={ReceiptText}
        />
        <SummaryTile
          label={
            <>
              Seats
              <GuideMarker topic="hub.billing.seats" className="ms-2" />
            </>
          }
          value={seats.toLocaleString()}
          detail={
            isGranted
              ? 'Plan access granted'
              : `${includedSeatCount} of ${includedSeatLimit} included · ${billableSeatCount} billable`
          }
          icon={Users}
        />
        <SummaryTile
          label={sub?.status === 'trial' ? 'Trial ends' : 'Next bill'}
          value={
            sub?.status === 'trial' ? `${trialDays}d` : nextDate ? formatDate(nextDate) : 'Not set'
          }
          detail={
            sub?.status === 'trial' && sub.trialEndsAt ? formatDate(sub.trialEndsAt) : undefined
          }
          icon={CalendarDays}
        />
      </div>
    </section>
  );
};

const SuitePlanCard: React.FC<{
  plan: PlanPayload;
  action?: React.ReactNode;
  cycle: BillingCycle;
  isCurrent: boolean;
  seats: number;
  includedSeatLimit: number;
}> = ({ plan, cycle, isCurrent, seats, includedSeatLimit, action }) => {
  const price = planPrice(plan, cycle);
  const seatSplit = splitIncludedSeats(seats, includedSeatLimit);
  const cycleTotal = price * seatSplit.billable;
  const discount = cycle === 'yearly' ? discountLabel(plan) : null;
  const periodLabel = cycle === 'yearly' ? 'yr' : 'mo';

  return (
    <div
      className="rounded-xl p-4 flex flex-col gap-4"
      style={{
        background: isCurrent ? 'var(--accent-muted)' : 'var(--dash-card)',
        border: isCurrent ? '1.5px solid var(--accent-border)' : '1px solid var(--dash-border)',
      }}
    >
      <div className="flex items-start justify-between gap-3">
        <div className="min-w-0">
          <div className="flex items-center gap-2">
            <h3 className="text-base font-bold" style={{ color: 'var(--dash-text)' }}>
              {plan.name}
            </h3>
            {plan.isFeatured && !isCurrent ? (
              <span
                className="inline-flex items-center gap-1 text-[10px] font-bold px-2 py-0.5 rounded-full"
                style={{ background: 'var(--accent)', color: 'var(--dash-on-accent)' }}
              >
                <Sparkles size={9} />
                Popular
              </span>
            ) : null}
          </div>
          {plan.tagline ? (
            <p className="text-xs mt-1" style={{ color: 'var(--dash-text-muted)' }}>
              {plan.tagline}
            </p>
          ) : null}
        </div>
      </div>

      <div className="flex flex-wrap items-end justify-between gap-3">
        <div>
          <p className="text-2xl font-bold" style={{ color: 'var(--dash-text)' }}>
            {price === 0 ? 'Free' : centsToDisplay(price)}
            {price > 0 ? (
              <span className="text-xs font-medium" style={{ color: 'var(--dash-text-dim)' }}>
                /seat/{periodLabel}
              </span>
            ) : null}
          </p>
          <p className="text-xs mt-1" style={{ color: 'var(--dash-text-dim)' }}>
            {price === 0
              ? 'No subscription cost'
              : `${centsToDisplay(cycleTotal)}/${periodLabel} after ${seatSplit.included} included seat${seatSplit.included !== 1 ? 's' : ''}`}
          </p>
        </div>
        {discount ? (
          <span
            className="text-[11px] font-semibold px-2 py-1 rounded-full"
            style={{ background: 'var(--status-active-bg)', color: 'var(--status-active)' }}
          >
            {discount}
          </span>
        ) : null}
      </div>

      <div className="grid grid-cols-2 gap-2 text-xs" style={{ color: 'var(--dash-text-muted)' }}>
        <div>
          <span style={{ color: 'var(--dash-text-dim)' }}>Seats</span>
          <p className="font-semibold mt-0.5" style={{ color: 'var(--dash-text)' }}>
            {plan.maxSeats ? `Up to ${plan.maxSeats}` : 'Unlimited'}
          </p>
        </div>
        <div>
          <span style={{ color: 'var(--dash-text-dim)' }}>Locations</span>
          <p className="font-semibold mt-0.5" style={{ color: 'var(--dash-text)' }}>
            {plan.maxLocations ? `Up to ${plan.maxLocations}` : 'Unlimited'}
          </p>
        </div>
      </div>

      {action}
      {plan.features.length > 0 ? (
        <ul className="space-y-1.5">
          {plan.features.slice(0, 4).map((feature) => (
            <li
              key={feature}
              className="flex items-start gap-2 text-xs"
              style={{ color: 'var(--dash-text-muted)' }}
            >
              <Check size={12} className="mt-0.5 shrink-0" style={{ color: 'var(--accent)' }} />
              <span>{feature}</span>
            </li>
          ))}
        </ul>
      ) : null}

      <div className="flex flex-wrap gap-1.5 pt-1">
        {plan.apps.map((app) => (
          <AppPill key={app} appId={app} />
        ))}
      </div>
    </div>
  );
};

const SoloPlanCard: React.FC<{
  plan: PlanPayload;
  isCurrent: boolean;
}> = ({ plan, isCurrent }) => {
  const app = plan.apps[0] ?? plan.slug;

  return (
    <div
      className="rounded-xl p-4 flex flex-col gap-3"
      style={{
        background: isCurrent ? 'var(--accent-muted)' : 'var(--dash-card)',
        border: isCurrent ? '1.5px solid var(--accent-border)' : '1px solid var(--dash-border)',
      }}
    >
      <div className="flex items-start justify-between gap-3">
        <div className="min-w-0">
          <h3 className="text-sm font-bold" style={{ color: 'var(--dash-text)' }}>
            {plan.name}
          </h3>
          <p className="text-xs mt-1" style={{ color: 'var(--dash-text-muted)' }}>
            {plan.tagline}
          </p>
        </div>
      </div>
      <div className="flex items-center justify-between gap-3">
        <p className="text-lg font-bold" style={{ color: 'var(--dash-text)' }}>
          {plan.pricePerSeatCents === 0 ? 'Free' : centsToDisplay(plan.pricePerSeatCents)}
        </p>
        <AppPill appId={app} />
      </div>
    </div>
  );
};

const PlansSection: React.FC<{
  sub: SubscriptionPayload | null | undefined;
  billing: BillingDetailPayload | null | undefined;
  plans: PlanPayload[];
  loading: boolean;
}> = ({ sub, billing, plans, loading }) => {
  const [cycle, setCycle] = useState<BillingCycle>('monthly');
  const suitePlans = useMemo(
    () => plans.filter((plan) => !plan.isSolo).sort((a, b) => a.tierOrder - b.tierOrder),
    [plans]
  );
  const soloPlans = useMemo(
    () => plans.filter((plan) => plan.isSolo).sort((a, b) => a.tierOrder - b.tierOrder),
    [plans]
  );
  const seats = billing?.currentSeatCount ?? sub?.seatCount ?? 1;
  const includedSeatLimit = billing?.includedSeatLimit ?? sub?.includedSeatLimit ?? 10;
  const checkout = useWhopCheckout();
  const { t } = useTranslation();
  const planActionsDisabled = sub?.status === 'trial' || billing?.status === 'trial';

  return (
    <>
      <section className="space-y-3">
        <SectionHeader
          title="Plan suite"
          guide="hub.billing.cycle"
          description="Current plan selected, with monthly and yearly upgrade options."
          action={<CycleToggle cycle={cycle} onChange={setCycle} disabled={planActionsDisabled} />}
        />
        {checkout.isError && <p role="alert">{t('billing.checkoutError')}</p>}
        {planActionsDisabled ? (
          <div
            className="rounded-xl px-4 py-3 flex items-start gap-2 text-xs"
            style={{
              background: 'var(--status-trial-bg)',
              color: 'var(--status-trial)',
              border: '1px solid var(--dash-border)',
            }}
          >
            <AlertCircle size={14} className="mt-0.5 shrink-0" />
            <span>
              Plan changes are disabled while this account is in trial. Pricing is still being
              finalized for this test workspace.
            </span>
          </div>
        ) : null}
        {loading ? (
          <div className="grid grid-cols-1 xl:grid-cols-3 gap-3">
            {[1, 2, 3].map((i) => (
              <div
                key={i}
                className="h-72 rounded-xl animate-pulse"
                style={{ background: 'var(--dash-card)', border: '1px solid var(--dash-border)' }}
              />
            ))}
          </div>
        ) : (
          <div className="grid grid-cols-1 xl:grid-cols-3 gap-3">
            {suitePlans.map((plan) => (
              <SuitePlanCard
                key={plan.id}
                plan={plan}
                cycle={cycle}
                action={
                  !planActionsDisabled &&
                  sub &&
                  !sub.isGranted &&
                  !sub.whopMembershipId &&
                  seats > includedSeatLimit &&
                  (!plan.maxSeats || seats <= plan.maxSeats) &&
                  (cycle === 'yearly' ? plan.annualPricePerSeatCents : plan.pricePerSeatCents) >
                    0 ? (
                    <button
                      type="button"
                      className="rounded-lg px-3 py-2 text-sm font-semibold"
                      style={{ background: 'var(--accent)', color: 'var(--dash-on-accent)' }}
                      disabled={checkout.isPending}
                      onClick={() =>
                        checkout.mutate({ planSlug: plan.slug, yearly: cycle === 'yearly' })
                      }
                    >
                      {t('billing.checkout', { plan: plan.name })}
                    </button>
                  ) : null
                }
                isCurrent={plan.slug === sub?.planSlug}
                seats={seats}
                includedSeatLimit={includedSeatLimit}
              />
            ))}
          </div>
        )}
      </section>

      <section className="space-y-3">
        <SectionHeader
          title="Single app plans"
          description="Standalone app plans for teams that only need one workspace."
        />
        {loading ? (
          <div className="grid grid-cols-1 md:grid-cols-2 xl:grid-cols-3 gap-3">
            {[1, 2, 3].map((i) => (
              <div
                key={i}
                className="h-32 rounded-xl animate-pulse"
                style={{ background: 'var(--dash-card)', border: '1px solid var(--dash-border)' }}
              />
            ))}
          </div>
        ) : soloPlans.length > 0 ? (
          <div className="grid grid-cols-1 md:grid-cols-2 xl:grid-cols-3 gap-3">
            {soloPlans.map((plan) => (
              <SoloPlanCard key={plan.id} plan={plan} isCurrent={plan.slug === sub?.planSlug} />
            ))}
          </div>
        ) : (
          <div
            className="rounded-xl p-5 text-sm"
            style={{ background: 'var(--dash-card)', border: '1px solid var(--dash-border)' }}
          >
            <p style={{ color: 'var(--dash-text-muted)' }}>No single app plans are available.</p>
          </div>
        )}
      </section>
    </>
  );
};

const MembershipControls = ({ id }: { id: string }) => {
  const { t } = useTranslation();
  const { details, change } = useWhopMembership(id);
  const data = details.data;
  const pending = change.isPending || details.isFetching;
  const button =
    'rounded-lg px-3 py-2 text-xs font-semibold border border-current disabled:opacity-50';
  if (details.isError)
    return (
      <button type="button" className={button} onClick={() => void details.refetch()}>
        {t('billing.reload')}
      </button>
    );
  if (!data) return <span role="status">{t('billing.loading')}</span>;
  const manage =
    data.manageUrl &&
    /^https:\/\/(?:sandbox\.)?whop\.com\/billing\/manage\/[a-zA-Z0-9_]+\/?$/.test(data.manageUrl)
      ? data.manageUrl
      : null;
  const scheduled = data.cancelAtPeriodEnd;
  const ends = data.currentPeriodEnd ? formatDate(data.currentPeriodEnd) : '';
  const retrySent = change.isSuccess && change.variables === 'retry';
  return (
    <div className="flex flex-col gap-2 min-w-0">
      {scheduled && <p className="text-sm">{t('billing.ends', { date: ends })}</p>}
      {!scheduled && data.status === 'active' && isAllowedCheckoutUrl(data.seatCheckoutUrl) && (
        <a href={data.seatCheckoutUrl} className={button} target="_blank" rel="noopener noreferrer">
          {t('billing.paySeats', { amount: data.seatAmount })}
        </a>
      )}
      <div className="flex flex-wrap gap-2 items-center">
        {manage && (
          <a href={manage} className={button} target="_blank" rel="noopener noreferrer">
            {t('billing.manage')}
          </a>
        )}
        {data.status === 'active' && (
          <button
            className={button}
            type="button"
            disabled={pending}
            onClick={() => {
              if (
                window.confirm(
                  t(scheduled ? 'billing.confirmUndo' : 'billing.confirmCancel', { date: ends })
                )
              )
                change.mutate(scheduled ? 'undo' : 'cancel');
            }}
          >
            {t(scheduled ? 'billing.undo' : 'billing.cancel')}
          </button>
        )}
        {data.status === 'past_due' && data.retryPaymentId && !retrySent && (
          <button
            type="button"
            className={button}
            disabled={pending}
            onClick={() => {
              if (window.confirm(t('billing.confirmRetry', { amount: data.retryAmount })))
                change.mutate('retry');
            }}
          >
            {t('billing.retry', { amount: data.retryAmount })}
          </button>
        )}
      </div>
      {retrySent && data.status === 'past_due' && <p role="status">{t('billing.processing')}</p>}
      {change.isError && <p role="alert">{t('billing.changeError')}</p>}
    </div>
  );
};

const PaymentMethodsSection: React.FC<{ sub: SubscriptionPayload | null | undefined }> = ({
  sub,
}) => {
  const { t } = useTranslation();
  const hasPayment = !!sub?.whopMembershipId;

  return (
    <section className="space-y-3">
      <SectionHeader title="Payment methods" description="Cards and billing collection." />
      <div
        className="rounded-xl p-5 flex flex-col sm:flex-row sm:items-center gap-4"
        style={{ background: 'var(--dash-card)', border: '1px solid var(--dash-border)' }}
      >
        <div
          className="h-11 w-11 rounded-xl flex items-center justify-center shrink-0"
          style={{ background: 'var(--dash-hover)' }}
        >
          <WalletCards size={18} style={{ color: 'var(--dash-text-muted)' }} />
        </div>
        <div className="min-w-0 flex-1">
          <p className="text-sm font-semibold" style={{ color: 'var(--dash-text)' }}>
            {hasPayment ? 'Payment method on file' : 'No payment method'}
          </p>
          <p className="text-xs mt-0.5" style={{ color: 'var(--dash-text-muted)' }}>
            {hasPayment ? t('billing.whopPayment') : 'No payment method on file.'}
          </p>
        </div>
        {sub?.whopMembershipId && (
          <MembershipControls key={sub.whopMembershipId} id={sub.whopMembershipId} />
        )}
      </div>
    </section>
  );
};

function seatLineDetail(item: BillingLineItem, isGranted?: boolean): string {
  if (isGranted) {
    return `${item.seatCount} active seat${item.seatCount !== 1 ? 's' : ''} · plan access granted`;
  }
  const split = splitIncludedSeats(item.seatCount, item.includedSeatLimit ?? 0);
  const included = item.includedSeatCount ?? split.included;
  const billable = item.billableSeatCount ?? split.billable;
  return `${included} included · ${billable} billable at ${centsToDisplay(item.pricePerSeatCents)}/seat/mo`;
}

function addonLineDetail(item: BillingLineItem): string {
  const base = `${centsToDisplay(item.unitPriceCents ?? 0)}/mo addon`;
  if (!item.isGranted) return base;
  if (!item.grantExpiresAt) return `${base} · granted`;
  return `${base} · granted until ${formatDate(item.grantExpiresAt)}`;
}

const CurrentChargesSection: React.FC<{
  billing: BillingDetailPayload | null | undefined;
  loading: boolean;
  onRefresh: () => void;
}> = ({ billing, loading, onRefresh }) => {
  const { t } = useTranslation();
  const isGranted = Boolean(billing?.isGranted);
  return (
    <section className="space-y-3">
      <SectionHeader
        title="Current charges"
        guide="hub.billing.charges"
        description="Plan seats and active paid addons."
      />
      <div
        className="rounded-xl overflow-hidden"
        style={{ background: 'var(--dash-card)', border: '1px solid var(--dash-border)' }}
      >
        {loading ? (
          <div className="p-5 space-y-3">
            {[1, 2, 3].map((i) => (
              <div
                key={i}
                className="h-12 rounded-lg animate-pulse"
                style={{ background: 'var(--dash-hover)' }}
              />
            ))}
          </div>
        ) : !billing || billing.lineItems.length === 0 ? (
          <EmptyState
            icon={ReceiptText}
            title={t('billing.emptyNoUsageTitle')}
            action={{ label: t('common.refresh'), onClick: onRefresh }}
            size="compact"
          />
        ) : (
          <div>
            {isGranted || billing.includedSeatLimit > 0 ? (
              <div
                className="grid grid-cols-1 sm:grid-cols-[1fr_auto] gap-2 sm:gap-4 px-5 py-4 items-center"
                style={{ borderBottom: '1px solid var(--dash-border)' }}
              >
                <div>
                  <p className="text-sm font-medium" style={{ color: 'var(--dash-text)' }}>
                    {isGranted ? 'Granted access' : 'Free tier allowance'}
                  </p>
                  <p className="text-xs mt-0.5" style={{ color: 'var(--dash-text-dim)' }}>
                    {isGranted
                      ? `${billing.planName} plan access is covered by your grant`
                      : `${billing.includedSeatCount} of ${billing.includedSeatLimit} seats included this month`}
                  </p>
                </div>
                <p
                  className="text-sm font-semibold sm:text-right"
                  style={{ color: 'var(--status-active)' }}
                >
                  {billing.seatDiscountCents > 0
                    ? `Saves ${centsToDisplay(billing.seatDiscountCents)}`
                    : 'Included'}
                </p>
              </div>
            ) : null}
            {billing.lineItems.map((item, index) => {
              const isAddon = item.type === 'addon';
              return (
                <div
                  key={`${item.type ?? 'seat'}-${item.addonId ?? index}-${item.periodStart}`}
                  className="grid grid-cols-1 sm:grid-cols-[1fr_auto] gap-2 sm:gap-4 px-5 py-4 items-center"
                  style={{ borderBottom: '1px solid var(--dash-border)' }}
                >
                  <div>
                    <p className="text-sm font-medium" style={{ color: 'var(--dash-text)' }}>
                      {isAddon
                        ? (item.description ?? 'Paid addon')
                        : `${item.seatCount} active seat${item.seatCount !== 1 ? 's' : ''}`}
                    </p>
                    <p className="text-xs mt-0.5" style={{ color: 'var(--dash-text-dim)' }}>
                      {isAddon ? addonLineDetail(item) : seatLineDetail(item, isGranted)}
                    </p>
                  </div>
                  <p
                    className="text-sm font-semibold sm:text-right"
                    style={{ color: 'var(--dash-text)' }}
                  >
                    {centsToDisplay(item.amountCents)}
                  </p>
                </div>
              );
            })}
            <div className="px-5 py-4 flex items-center justify-between gap-4">
              <p className="text-sm font-semibold" style={{ color: 'var(--dash-text)' }}>
                Estimated total
              </p>
              <p className="text-lg font-bold" style={{ color: 'var(--dash-text)' }}>
                {centsToDisplay(billing.totalCents)}
              </p>
            </div>
          </div>
        )}
      </div>
    </section>
  );
};

const InvoiceHistorySection: React.FC<{
  history: BillingHistoryMonth[];
  loading: boolean;
  onRefresh: () => void;
}> = ({ history, loading, onRefresh }) => {
  const { t } = useTranslation();
  return (
    <section className="space-y-3">
      <SectionHeader title={t('billing.usageHistory')} description={t('billing.usageNote')} />
      <div
        className="rounded-xl overflow-hidden"
        style={{ background: 'var(--dash-card)', border: '1px solid var(--dash-border)' }}
      >
        {loading ? (
          <div className="p-5 space-y-3">
            {[1, 2, 3].map((i) => (
              <div
                key={i}
                className="h-12 rounded-lg animate-pulse"
                style={{ background: 'var(--dash-hover)' }}
              />
            ))}
          </div>
        ) : history.length === 0 ? (
          <EmptyState
            icon={Download}
            title={t('billing.emptyNoInvoicesTitle')}
            description={t('billing.emptyNoInvoicesDescription')}
            action={{ label: t('common.refresh'), onClick: onRefresh }}
          />
        ) : (
          <div>
            <div
              className="hidden sm:grid grid-cols-[1fr_auto_auto] gap-4 px-5 py-2.5 text-[11px] font-semibold uppercase tracking-wider"
              style={{
                color: 'var(--dash-text-dim)',
                borderBottom: '1px solid var(--dash-border)',
              }}
            >
              <span>Month</span>
              <span className="text-right">Status</span>
              <span className="text-right">Total</span>
            </div>
            {history.map((month, idx) => {
              const lineItems = month.lineItems ?? [];
              const seatItems = lineItems.filter((item: BillingLineItem) => item.type !== 'addon');
              const periodCount = seatItems.length;
              const averageSeats =
                periodCount > 0
                  ? Math.round(
                      seatItems.reduce((sum, item) => sum + item.seatCount, 0) / periodCount
                    )
                  : 0;
              const addonCount = lineItems.length - seatItems.length;

              return (
                <div
                  key={month.month || idx}
                  className="grid grid-cols-1 sm:grid-cols-[1fr_auto_auto] gap-2 sm:gap-4 px-5 py-4 items-center"
                  style={{ borderBottom: '1px solid var(--dash-border)' }}
                >
                  <div>
                    <p className="text-sm font-medium" style={{ color: 'var(--dash-text)' }}>
                      {formatMonth(month.month)}
                    </p>
                    <p className="text-xs mt-0.5" style={{ color: 'var(--dash-text-dim)' }}>
                      {averageSeats} avg seat{averageSeats !== 1 ? 's' : ''} · {periodCount} period
                      {periodCount !== 1 ? 's' : ''}
                      {addonCount > 0 ? ` · ${addonCount} addon${addonCount !== 1 ? 's' : ''}` : ''}
                    </p>
                  </div>
                  <span
                    className="w-fit sm:justify-self-end text-[10px] font-semibold px-2 py-0.5 rounded-full capitalize"
                    style={{
                      background:
                        month.status === 'paid'
                          ? 'var(--status-active-bg)'
                          : 'var(--status-trial-bg)',
                      color:
                        month.status === 'paid' ? 'var(--status-active)' : 'var(--status-trial)',
                    }}
                  >
                    {month.status === 'estimate' ? t('billing.estimate') : month.status}
                  </span>
                  <p
                    className="text-sm font-semibold sm:text-right"
                    style={{ color: 'var(--dash-text)' }}
                  >
                    {centsToDisplay(month.totalCents)}
                  </p>
                </div>
              );
            })}
          </div>
        )}
      </div>
    </section>
  );
};

const Billing: React.FC = (): React.JSX.Element => {
  const { t } = useTranslation();
  const { data: sub, isLoading: subLoading } = useMySubscription();
  const { data: billing, isLoading: billingLoading, refetch: refetchBilling } = useBillingDetail();
  const { data: plans = [], isLoading: plansLoading } = useListPlans();
  const {
    data: history = [],
    isLoading: historyLoading,
    refetch: refetchHistory,
  } = useBillingHistory();

  return (
    <>
      <HelmetContainer title="Billing · rtylr" />
      <div className="portal-management-page w-full space-y-8">
        <PageHeader
          guide="hub.billing"
          title={t('common.nav.billing')}
          description={t('common.management.billingDescription')}
        />

        {subLoading || billingLoading ? (
          <section className="grid grid-cols-1 sm:grid-cols-2 xl:grid-cols-4 gap-3">
            {[1, 2, 3, 4].map((i) => (
              <div
                key={i}
                className="h-28 rounded-xl animate-pulse"
                style={{ background: 'var(--dash-card)', border: '1px solid var(--dash-border)' }}
              />
            ))}
          </section>
        ) : (
          <BillingSummary sub={sub} billing={billing} />
        )}

        <CurrentChargesSection
          billing={billing}
          loading={billingLoading}
          onRefresh={() => void refetchBilling()}
        />
        <PlansSection sub={sub} billing={billing} plans={plans} loading={plansLoading} />
        <PaymentMethodsSection sub={sub} />
        <InvoiceHistorySection
          history={history}
          loading={historyLoading}
          onRefresh={() => void refetchHistory()}
        />
      </div>
    </>
  );
};

export default Billing;
