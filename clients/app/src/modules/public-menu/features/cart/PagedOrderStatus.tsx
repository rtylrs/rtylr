import React, { useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useNavigate } from '@tanstack/react-router';
import { HelmetContainer } from '@voxire/components';
import type { GetPublicTicketResponse } from '@voxire/voxie/pager/v1/types';
import { BellRing, Check, ExternalLink, Lock } from 'lucide-react';
import { readyAlarm } from '../../../../shared/alarm/readyAlarm';
import { useAlarm } from '../../../../shared/alarm/useAlarm';
import { OrderProgress } from '../../../pager/shared/components/OrderProgress';
import { RenniliMark } from '../../../pager/shared/components/RenniliLogo';
import { VenueLogo } from '../../../pager/shared/components/VenueLogo';
import { alertKind, pushTextFor } from '../../../pager/shared/lib/orderSteps';
import { usePublicPagerClient } from '../../../pager/shared/lib/pagerClients';
import {
  askPushPermission,
  askPushPermissionNow,
  closeTicketNotification,
  followTicketByPush,
  iosInAppBrowser,
  iosTabWithoutPush,
  notificationPermission,
  openInSafariUrl,
  showTicketNotification,
  usePushKey,
  type PushKind,
  type PushText,
} from '../../../pager/shared/lib/pushAlerts';
import { useDynamicManifest } from '../../../pager/shared/lib/pwaManifest';
import { asRingtone, rememberedRingtone, ringtoneSrc } from '../../../pager/shared/lib/ringtones';
import {
  heardAlert,
  rememberHeardAlert,
  ringsUntilAnswered,
  ticketAlertKey,
  ticketRingKey,
  ticketsAlarmState,
} from '../../../pager/shared/lib/ticketAlarm';
import { isOpenStatus } from '../../../pager/shared/lib/ticketPoller';
import { menuOrderPushChannel } from '../../shared/lib/orderPush';
import {
  buildOrderStatusUrl,
  dismissActiveOrder,
  saveActiveOrder,
  updateActiveOrderStatus,
  useActiveOrders,
  type ActivePublicOrder,
} from '../../shared/stores/activeOrderStore';
import { useOrderTickets, type OrderTicketState } from './useOrderTickets';

const ACCENT = 'var(--menu-accent, #03aed2)';

interface PagedOrderStatusProps {
  order: ActivePublicOrder & { pagerToken: string };
  onOrderAnother: () => void;
}

interface Entry {
  order: ActivePublicOrder;
  token: string;
  state: OrderTicketState;
  heardKey: string | null;
  text: PushText;
  kind: PushKind | null;
}

/** What the menu's own order list keeps for a ticket's step; null drops the order. */
function storedStatus(ticket: GetPublicTicketResponse): string | null {
  switch (ticket.status) {
    case 'collected':
      return 'served';
    case 'cancelled':
      return 'cancelled';
    case 'expired':
      return null;
  }
  return ticket.orderStatus || 'pending';
}

function pageUrl(order: ActivePublicOrder): string {
  return new URL(buildOrderStatusUrl(order), window.location.origin).href;
}

/**
 * The menu order page for a venue that pages its orders: every active order of
 * this customer at the venue, each following its Rennili ticket and ringing at
 * every step until the customer answers.
 */
const PagedOrderStatus = ({ order, onOrderAnother }: PagedOrderStatusProps): React.JSX.Element => {
  const { t } = useTranslation('orderstatus');
  const navigate = useNavigate();
  const client = usePublicPagerClient();
  const alarm = useAlarm(readyAlarm);
  const pushKey = usePushKey();
  const [channel] = useState(() => menuOrderPushChannel());
  const [notifPerm, setNotifPerm] = useState(() => notificationPermission());
  const [pushAsked, setPushAsked] = useState(0);
  const [iosTab] = useState(() => iosTabWithoutPush());
  const [iosInApp] = useState(() => iosInAppBrowser());
  // Alerts this phone answered, by ticket; the server keeps the rest.
  const [answered, setAnswered] = useState<Record<string, string>>({});
  const [acknowledging, setAcknowledging] = useState<string | null>(null);
  const [acknowledgeFailed, setAcknowledgeFailed] = useState<string | null>(null);

  useEffect(() => {
    saveActiveOrder(order);
  }, [order]);

  // Orders stay on the page once shown, even after they end and leave the list.
  const stored = useActiveOrders(order.businessId);
  const [others, setOthers] = useState<ActivePublicOrder[]>([]);
  useEffect(() => {
    setOthers((shown) => {
      const known = new Set(shown.map((item) => item.orderId));
      const added = stored.filter(
        (item) => item.orderId !== order.orderId && !known.has(item.orderId)
      );
      return added.length ? [...shown, ...added] : shown;
    });
  }, [stored, order.orderId]);

  const orders = useMemo(() => [order, ...others], [order, others]);
  const tokens = orders.flatMap((item) => (item.pagerToken ? [item.pagerToken] : []));
  const { tickets, pollNow } = useOrderTickets(tokens);

  // What this phone had answered when the page opened. Read once per ticket, so
  // a step remembered while it rings keeps ringing until its one ring is over.
  const heardAtOpen = useRef(new Map<string, string | null>());
  const entries: Entry[] = orders.flatMap((item) => {
    if (!item.pagerToken) return [];
    const token = item.pagerToken;
    const state = tickets[token] ?? { ticket: null, notFound: false, pollFailed: false };
    if (!heardAtOpen.current.has(token)) heardAtOpen.current.set(token, heardAlert(token));
    const heardKey = answered[token] ?? heardAtOpen.current.get(token) ?? null;
    const text = pushTextFor(t, {
      label: state.ticket?.label || item.orderNumber,
      labelKind: state.ticket?.labelKind,
      venue: state.ticket?.venueName ?? '',
    });
    return [{ order: item, token, state, heardKey, text, kind: alertKind(state.ticket, heardKey) }];
  });
  const byToken = new Map(entries.map((entry) => [entry.token, entry]));
  const mainEntry = byToken.get(order.pagerToken);
  const venueTicket = entries.find((entry) => entry.state.ticket?.venueName)?.state.ticket;
  const venueName = venueTicket?.venueName ?? '';

  // Keep the menu's own list (and its banner) in step with each ticket.
  useEffect(() => {
    for (const item of orders) {
      const state = item.pagerToken ? tickets[item.pagerToken] : undefined;
      if (!state) continue;
      const status = state.notFound || !state.ticket ? null : storedStatus(state.ticket);
      if (state.notFound || (state.ticket && status === null)) dismissActiveOrder(item.orderId);
      else if (status) updateActiveOrderStatus(item.orderId, status);
    }
  }, [orders, tickets]);

  const ringtone = rememberedRingtone() ?? asRingtone(mainEntry?.state.ticket?.ringtone);
  const alarmState = ticketsAlarmState(
    entries.map((entry) => ({
      token: entry.token,
      ticket: entry.state.notFound ? null : entry.state.ticket,
      heardKey: entry.heardKey,
      title: entry.kind ? entry.text[entry.kind].title : undefined,
    })),
    ringtoneSrc(ringtone)
  );
  // sync() ignores a key it has rung already, so feeding it every render is safe.
  useEffect(() => readyAlarm.sync(alarmState));
  useEffect(() => () => readyAlarm.release(), []);

  const anyOpen = entries.some((entry) => isOpenStatus(entry.state.ticket?.status));

  // Browsers keep sound locked until a tap; any tap on the page unlocks it.
  useEffect(() => {
    if (!anyOpen || alarm.unlocked) return undefined;
    const onFirstTap = (): void => readyAlarm.unlock();
    document.addEventListener('pointerdown', onFirstTap, { once: true, passive: true });
    return () => document.removeEventListener('pointerdown', onFirstTap);
  }, [anyOpen, alarm.unlocked]);

  // One local notification per new alert: on Android it vibrates through the
  // notification even while the page is open.
  const notified = useRef(new Map<string, string>());
  const rings = entries.map((entry) => {
    const ringKey = ticketRingKey(entry.state.ticket, entry.heardKey);
    return {
      token: entry.token,
      ringKey: entry.kind ? ringKey : null,
      message: entry.kind ? entry.text[entry.kind] : null,
      url: pageUrl(entry.order),
      untilAnswered: ringsUntilAnswered(entry.state.ticket),
    };
  });
  const ringsSignature = JSON.stringify(rings);
  useEffect(() => {
    for (const ring of JSON.parse(ringsSignature) as typeof rings) {
      if (!ring.ringKey || !ring.message) {
        if (notified.current.delete(ring.token)) {
          void closeTicketNotification(ring.token, channel);
        }
        continue;
      }
      if (notified.current.get(ring.token) === ring.ringKey) continue;
      notified.current.set(ring.token, ring.ringKey);
      // A step that rings once needs no answer; remembering it keeps a reload quiet.
      if (!ring.untilAnswered) rememberHeardAlert(ring.token, ring.ringKey);
      void showTicketNotification({
        token: ring.token,
        ...ring.message,
        channel,
        url: ring.url,
        persistent: ring.untilAnswered,
      });
    }
  }, [ringsSignature, channel]);

  // Lock-screen pushes for every open order, in the visitor's language: a
  // language switch changes the text and stores it again.
  const follow = entries
    .filter((entry) => isOpenStatus(entry.state.ticket?.status))
    .map((entry) => ({ token: entry.token, text: { ...entry.text, url: pageUrl(entry.order) } }));
  const followSignature = JSON.stringify(follow);
  useEffect(() => {
    if (!pushKey) return;
    for (const { token, text } of JSON.parse(followSignature) as typeof follow) {
      // The bell on the page does not depend on this, so a failure stays quiet.
      followTicketByPush({ publicKey: pushKey, token, text, channel }).catch(() => undefined);
    }
  }, [pushKey, followSignature, pushAsked, channel]);

  useDynamicManifest(buildOrderStatusUrl(order), venueName || undefined);

  const turnOnAlerts = (): void => {
    readyAlarm.unlock();
    readyAlarm.blip();
    if (pushKey) askPushPermission(pushKey);
    const pending = askPushPermissionNow();
    if (pending) {
      void pending.then((next) => {
        setNotifPerm(next);
        setPushAsked((count) => count + 1);
      });
    } else {
      setPushAsked((count) => count + 1);
    }
  };

  // Steps that ring once and have rung: counted as heard, so the alarm moving
  // on (one ends, another is answered) never rings them a second time.
  const rungOnce = (): Record<string, string> =>
    Object.fromEntries(
      rings.flatMap((ring) =>
        ring.ringKey && !ring.untilAnswered && notified.current.get(ring.token) === ring.ringKey
          ? [[ring.token, ring.ringKey]]
          : []
      )
    );
  const wasRinging = useRef(false);
  useEffect(() => {
    if (alarm.ringing) {
      wasRinging.current = true;
      return;
    }
    if (!wasRinging.current) return;
    wasRinging.current = false;
    const heard = rungOnce();
    if (Object.keys(heard).length) setAnswered((all) => ({ ...all, ...heard }));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [alarm.ringing]);

  const acknowledge = async (entry: Entry): Promise<void> => {
    const ticket = entry.state.ticket;
    const key = ticketAlertKey(ticket);
    if (!ticket || !key) return;
    readyAlarm.silence();
    void closeTicketNotification(entry.token, channel);
    const answer = (): void => {
      rememberHeardAlert(entry.token, key);
      setAnswered((all) => ({ ...all, ...rungOnce(), [entry.token]: key }));
    };
    if (ticket.status === 'cancelled') {
      // The server keeps no answer for a closed ticket; this phone remembers it.
      answer();
      return;
    }
    setAcknowledging(entry.token);
    setAcknowledgeFailed(null);
    try {
      await client.acknowledgeTicket({ publicToken: entry.token });
      answer();
      pollNow(entry.token);
    } catch {
      setAcknowledgeFailed(entry.token);
    } finally {
      setAcknowledging(null);
    }
  };

  const needsPushPrompt = Boolean(pushKey) && notifPerm === 'default';
  const showAlertsPanel = anyOpen && (!alarm.unlocked || needsPushPrompt);
  const safariUrl = iosInApp ? openInSafariUrl() : null;

  const renderCard = (item: ActivePublicOrder, main: boolean): React.JSX.Element => {
    const entry = item.pagerToken ? byToken.get(item.pagerToken) : undefined;
    const ticket = entry?.state.ticket ?? null;
    const label = ticket?.label || item.orderNumber;
    const headingId = `order-${item.orderId}-heading`;
    // Only a ready order waits for "Got it"; other steps ring once and move on.
    const ringKey =
      entry && ringsUntilAnswered(ticket) ? ticketRingKey(ticket, entry.heardKey) : null;
    const alertKey = ticketAlertKey(ticket);
    const answeredReady =
      ticket?.status === 'ready' &&
      (Boolean(ticket.acknowledgedAt) || (alertKey !== null && alertKey === entry?.heardKey));
    return (
      <section
        key={item.orderId}
        aria-labelledby={headingId}
        className="w-full rounded-2xl border bg-white p-4 shadow-sm"
        style={{
          borderColor: ringKey ? ACCENT : 'rgba(0,0,0,0.08)',
          boxShadow: ringKey ? `0 0 0 3px ${ACCENT}` : undefined,
        }}
      >
        <h2
          id={headingId}
          className={`m-0 mb-3 text-center font-black ${main ? 'text-3xl' : 'text-xl'}`}
          style={{ color: ACCENT }}
        >
          {t('orderstatus.orderLabel')} <bdi dir="ltr">{label}</bdi>
        </h2>
        {!entry && (
          <button
            type="button"
            className="block w-full text-center text-sm font-semibold underline"
            style={{ color: ACCENT, minHeight: 44 }}
            onClick={() => void navigate({ to: buildOrderStatusUrl(item) })}
          >
            {t('orderstatus.trackOrder')}
          </button>
        )}
        {entry && entry.state.notFound && (
          <p className="m-0 text-center text-sm opacity-70">{t('orderstatus.notFoundTitle')}</p>
        )}
        {entry && !entry.state.notFound && !ticket && (
          <p className="m-0 text-center text-sm opacity-60" role="status">
            {entry.state.pollFailed ? t('orderstatus.loadFailed') : t('orderstatus.loading')}
          </p>
        )}
        {ticket && !entry?.state.notFound && (
          <OrderProgress ticket={ticket} venue={venueName} accent={ACCENT} />
        )}
        {answeredReady && (
          <p className="mt-2 mb-0 text-center text-sm opacity-80">
            {t('pager.ticket.acknowledged')}
          </p>
        )}
        {entry && ringKey && (
          <div className="mt-4 flex flex-col gap-2">
            {acknowledgeFailed === entry.token && (
              <p className="m-0 text-center text-sm font-semibold text-red-600" role="alert">
                {t('pager.ticket.acknowledgeFailed')}
              </p>
            )}
            <button
              type="button"
              disabled={acknowledging === entry.token}
              onClick={() => void acknowledge(entry)}
              className="w-full rounded-xl px-4 text-base font-bold text-white disabled:opacity-60"
              style={{ background: ACCENT, minHeight: 52 }}
            >
              {t('pager.ticket.gotIt')}
            </button>
            {alarm.ringing && (
              <button
                type="button"
                onClick={() => readyAlarm.silence()}
                className="w-full rounded-xl border-2 bg-transparent px-4 text-base font-bold"
                style={{ borderColor: ACCENT, color: ACCENT, minHeight: 48 }}
              >
                {t('pager.ticket.stopSound')}
              </button>
            )}
          </div>
        )}
        {entry?.state.pollFailed && ticket && (
          <p className="mt-2 mb-0 text-center text-xs opacity-60" role="status">
            {t('pager.ticket.connectionLost')}
          </p>
        )}
      </section>
    );
  };

  return (
    <>
      <HelmetContainer title={t('orderstatus.pageTitle')} />
      <div
        className="mx-auto flex w-full max-w-[480px] flex-col items-center"
        style={{
          minHeight: '100dvh',
          background: 'var(--menu-bg, #ffffff)',
          padding: '24px 16px 0',
        }}
      >
        <div className="flex w-full flex-1 flex-col items-center gap-4 pb-6">
          {venueName && (
            <header className="flex items-center justify-center gap-2.5">
              <VenueLogo
                src={venueTicket?.venueLogoUrl}
                className="h-9 w-9 rounded-lg object-cover"
              />
              <p className="m-0 text-lg font-bold">{venueName}</p>
            </header>
          )}

          {anyOpen && alarm.unlocked && !needsPushPrompt && (
            <p
              className="m-0 inline-flex items-center gap-1.5 rounded-full px-3 py-1 text-xs font-bold"
              style={{ background: 'rgba(22,163,74,0.12)', color: '#15803d' }}
            >
              <Check size={14} strokeWidth={2.8} aria-hidden="true" />
              {t('orderstatus.alertsOn')}
            </p>
          )}

          {showAlertsPanel && (
            <div className="flex w-full flex-col gap-3 rounded-2xl bg-black/[0.04] p-4">
              <p className="m-0 text-center text-sm">{t('pager.order.notifyHint')}</p>
              <button
                type="button"
                onClick={turnOnAlerts}
                className="inline-flex w-full items-center justify-center gap-2 rounded-xl px-4 text-base font-bold text-white"
                style={{ background: ACCENT, minHeight: 52 }}
              >
                <BellRing size={18} strokeWidth={2.3} aria-hidden="true" />
                {t('pager.order.notify')}
              </button>
            </div>
          )}

          {anyOpen && iosInApp && (
            <div className="w-full rounded-2xl border border-amber-300 bg-amber-50 p-4" role="note">
              <p className="m-0 flex items-center gap-2 text-sm font-bold">
                <ExternalLink size={16} strokeWidth={2.4} aria-hidden="true" />
                {t('pager.ticket.iosInAppTitle')}
              </p>
              <p className="mt-1 mb-0 text-sm">{t('pager.ticket.iosInAppBody')}</p>
              {safariUrl && (
                <a href={safariUrl} className="mt-2 inline-block text-sm font-bold underline">
                  {t('pager.ticket.openInSafari')}
                </a>
              )}
            </div>
          )}

          {anyOpen && iosTab && !iosInApp && (
            <div className="w-full rounded-2xl border border-amber-300 bg-amber-50 p-4" role="note">
              <p className="m-0 flex items-center gap-2 text-sm font-bold">
                <Lock size={16} strokeWidth={2.4} aria-hidden="true" />
                {t('pager.ticket.iphoneTitle')}
              </p>
              <p className="mt-1 mb-0 text-sm">{t('pager.ticket.iphoneBody')}</p>
              <p className="mt-2 mb-0 text-sm font-semibold">{t('pager.ticket.iphonePwaTitle')}</p>
              <p className="mt-1 mb-0 text-sm">{t('pager.ticket.iphonePwaSteps')}</p>
            </div>
          )}

          {renderCard(order, true)}

          {others.length > 0 && (
            <>
              <h2 className="m-0 mt-2 w-full text-start text-sm font-bold opacity-70">
                {venueName
                  ? t('orderstatus.otherOrders', { venue: venueName })
                  : t('orderstatus.orderLabel')}
              </h2>
              {others.map((item) => renderCard(item, false))}
            </>
          )}

          {anyOpen && alarm.unlocked && !iosTab && !needsPushPrompt && (
            <p className="m-0 text-center text-xs opacity-60">{t('pager.order.keepOpen')}</p>
          )}
          {anyOpen && notifPerm === 'denied' && (
            <p className="m-0 text-center text-xs opacity-60" role="note">
              {t('pager.ticket.notificationsBlocked')}
            </p>
          )}
        </div>

        <div
          className="sticky bottom-0 z-10 mt-auto flex w-full flex-col items-center gap-2"
          style={{
            padding: '12px 0 calc(16px + env(safe-area-inset-bottom, 0px))',
            background: 'var(--menu-bg, #ffffff)',
            borderTop: '1px solid rgba(0,0,0,0.06)',
          }}
        >
          <button
            type="button"
            onClick={onOrderAnother}
            className="w-full rounded-[14px] border-2 px-8 text-base font-bold"
            style={{ borderColor: ACCENT, color: ACCENT, background: 'transparent', minHeight: 48 }}
          >
            {t('orderstatus.orderAnother')}
          </button>
          <p className="m-0 inline-flex items-center gap-1 text-xs font-semibold opacity-60">
            <RenniliMark size={14} />
            {t('orderstatus.byRennili')}
          </p>
        </div>
      </div>
    </>
  );
};

export default PagedOrderStatus;
