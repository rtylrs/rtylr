import React from 'react';
import type { LucideIcon } from 'lucide-react';
import {
  Armchair,
  Banknote,
  Boxes,
  Calculator,
  ChartNoAxesCombined,
  ChefHat,
  CirclePause,
  ClipboardList,
  DoorClosed,
  History,
  Gift,
  Monitor,
  ReceiptText,
  Settings,
  User,
  WifiOff,
} from 'lucide-react';
import { NavLink } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import { FLAG_KEYS, useFeatureFlag, type FlagKey } from '@voxire/config';
import { useNavOrderCounts } from '../hooks/useNavOrderCounts';
import { useSettingsStore } from '../stores/settingsStore';
import type { POSBusinessProfile, POSFeatureKey } from '../stores/settingsStore';
import {
  formatNavCount,
  hasNavCount,
  type NavCount,
  type NavOrderCounts,
} from '../utils/navOrderCounts';

/** `label` (and a section's `title`) is a translation key, resolved at render. */
type QuickLink = {
  to: string;
  label: string | ((profile: POSBusinessProfile) => string);
  icon: LucideIcon;
  feature?: POSFeatureKey;
  /** Shown only while this server feature flag is on (the POS Register's, today). */
  flag?: FlagKey;
  counts?: keyof NavOrderCounts;
  /** Where the link goes instead while the POS Register flag is on. */
  register?: { to: string; label: string };
};

type QuickLinkSection = {
  id: string;
  title: string;
  links: QuickLink[];
};

const SECTIONS: QuickLinkSection[] = [
  {
    id: 'sales',
    title: 'shared.quickAccess.sections.sales',
    links: [
      { to: '/', label: 'shared.quickAccess.links.terminal', icon: Monitor },
      { to: '/orders', label: 'shared.quickAccess.links.orders', icon: ReceiptText, counts: 'orders' },
      { to: '/held-orders', label: 'shared.quickAccess.links.held', icon: CirclePause },
      { to: '/tables', label: 'shared.quickAccess.links.tables', icon: Armchair, feature: 'tables' },
      { to: '/kds', label: 'shared.quickAccess.links.kds', icon: ChefHat, feature: 'kitchenDisplay', counts: 'kds' },
    ],
  },
  {
    id: 'catalog',
    title: 'shared.quickAccess.sections.catalog',
    links: [
      {
        to: '/menu',
        label: (profile) =>
          profile === 'retail' ? 'shared.quickAccess.links.products' : 'shared.quickAccess.links.menu',
        icon: ClipboardList,
      },
      { to: '/inventory', label: 'shared.quickAccess.links.inventory', icon: Boxes, feature: 'inventory' },
    ],
  },
  {
    id: 'guests',
    title: 'shared.quickAccess.sections.guests',
    links: [
      { to: '/customer-lookup', label: 'shared.quickAccess.links.customers', icon: User, feature: 'customers' },
      { to: '/gift-cards', label: 'shared.quickAccess.links.giftCards', icon: Gift, feature: 'giftCards' },
    ],
  },
  {
    id: 'shift',
    title: 'shared.quickAccess.sections.shift',
    links: [
      { to: '/receipts', label: 'shared.quickAccess.links.receipts', icon: Calculator },
      { to: '/day-summary', label: 'shared.quickAccess.links.day', icon: ChartNoAxesCombined },
      { to: '/history', label: 'shared.quickAccess.links.history', icon: History, flag: FLAG_KEYS.APP_POS_REGISTER },
      {
        to: '/cash-drop',
        label: 'shared.quickAccess.links.cash',
        icon: Banknote,
        feature: 'cashDrawer',
        register: { to: '/register', label: 'shared.quickAccess.links.register' },
      },
      { to: '/close-session', label: 'shared.quickAccess.links.close', icon: DoorClosed },
      { to: '/offline', label: 'shared.quickAccess.links.offline', icon: WifiOff },
      { to: '/settings', label: 'shared.quickAccess.links.settings', icon: Settings },
    ],
  },
];

/** The new count sits on the icon and pulses; the live count sits under the label. */
const NewCountBadge: React.FC<{ count: NavCount }> = ({ count }) =>
  count.newCount > 0 ? (
    <span
      aria-hidden="true"
      data-nav-count="new"
      className="absolute -top-2 start-3 flex h-[1.125rem] min-w-[1.125rem]"
    >
      <span className="absolute inset-0 rounded-full bg-amber-400/70 motion-safe:animate-ping motion-safe:[animation-duration:2s]" />
      <span className="relative inline-flex h-full min-w-full items-center justify-center rounded-full bg-amber-400 px-1 text-[10px] font-bold leading-none text-black ring-2 ring-pos-card">
        {formatNavCount(count.newCount)}
      </span>
    </span>
  ) : null;

const LiveCountLabel: React.FC<{ count: NavCount }> = ({ count }) => {
  const { t } = useTranslation();
  return count.liveCount > 0 ? (
    <span
      aria-hidden="true"
      data-nav-count="live"
      className="rounded-full bg-white/8 px-1.5 text-[9px] font-semibold leading-[0.875rem] text-pos-muted"
    >
      {t('shared.quickAccess.live', { value: formatNavCount(count.liveCount) })}
    </span>
  ) : null;
};

const QuickAccessSidebar: React.FC = () => {
  const { t } = useTranslation();
  const enabled = useSettingsStore((s) => s.quickAccessSidebar);
  const features = useSettingsStore((s) => s.features);
  const businessProfile = useSettingsStore((s) => s.businessProfile);
  const orderCounts = useNavOrderCounts(enabled);
  const registerEnabled = useFeatureFlag(FLAG_KEYS.APP_POS_REGISTER);
  if (!enabled) return null;

  const visibleSections = SECTIONS.map((section) => ({
    ...section,
    links: section.links
      .filter((l) => (!l.feature || features[l.feature]) && (!l.flag || registerEnabled))
      .map((l) => (registerEnabled && l.register ? { ...l, ...l.register } : l)),
  })).filter((section) => section.links.length > 0);

  return (
    <aside
      aria-label={t('shared.quickAccess.navLabel')}
      className="hidden md:flex shrink-0 w-[4.75rem] flex-col border-r border-pos-border bg-pos-card overflow-y-auto py-1"
    >
      {visibleSections.map((section, sectionIndex) => (
        <div
          key={section.id}
          role="group"
          aria-label={t(section.title)}
          className={sectionIndex > 0 ? 'mt-1 border-t border-pos-border/70 pt-1.5' : ''}
        >
          <span className="block px-1 pb-1 text-center text-[9px] font-semibold uppercase tracking-wider text-pos-muted/70">
            {t(section.title)}
          </span>
          {section.links.map((l) => {
            const Icon = l.icon;
            const label = t(typeof l.label === 'function' ? l.label(businessProfile) : l.label);
            const count = l.counts && orderCounts ? orderCounts[l.counts] : undefined;
            const showCount = hasNavCount(count);
            const countLabel = showCount
              ? t('shared.quickAccess.countLabel', {
                  label,
                  newCount: formatNavCount(count.newCount),
                  liveCount: formatNavCount(count.liveCount),
                })
              : undefined;
            return (
              <NavLink
                key={l.to}
                to={l.to}
                end={l.to === '/'}
                aria-label={countLabel}
                title={countLabel}
                className={({ isActive }) =>
                  `flex flex-col items-center justify-center gap-0.5 py-2.5 text-[10px] font-medium transition-colors ${
                    isActive
                      ? 'text-pos-text bg-white/8 border-s-2 border-pos-text'
                      : 'text-pos-muted hover:text-pos-text hover:bg-white/5'
                  }`
                }
              >
                <span className="relative">
                  <Icon className="h-5 w-5" aria-hidden="true" strokeWidth={2} />
                  {showCount && <NewCountBadge count={count} />}
                </span>
                <span>{label}</span>
                {showCount && <LiveCountLabel count={count} />}
              </NavLink>
            );
          })}
        </div>
      ))}
    </aside>
  );
};

export default QuickAccessSidebar;
