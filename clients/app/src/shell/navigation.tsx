import { Link, useRouterState } from '@tanstack/react-router';
import {
  Coins,
  BarChart3,
  Bell,
  Briefcase,
  Building2,
  CreditCard,
  FileText,
  Flag,
  Folder,
  Globe,
  History,
  ListChecks,
  KeyRound,
  LayoutDashboard,
  Mail,
  MapPin,
  Megaphone,
  Palette,
  QrCode,
  Settings,
  Shield,
  Sparkles,
  Star,
  ToggleRight,
  ToyBrick,
  User,
  Users,
  UtensilsCrossed,
  ReceiptText,
} from 'lucide-react';
import {
  HomeIcon,
  FlowIcon,
  InsightsIcon,
  CrmIcon,
  ErpIcon,
  FinanceIcon,
  HrIcon,
  RecruitIcon,
} from '@voxire/ui';
import { useMemo, type ComponentType } from 'react';
import { FLAG_KEYS, useFeatureFlag, type FlagKey } from '@voxire/config';
import { routeKeys } from './routeTitles';
export { routeKeys };

export interface PortalNavItem {
  key?: string;
  path: string;
  icon: ComponentType<{ size?: number; className?: string }>;
  section?: 'account' | 'business' | 'apps';
  /** Shown only while this feature flag is on for the business. */
  flag?: FlagKey;
}
export const rawNavItems: PortalNavItem[] = [
  { key: 'dashboard', path: '/', icon: HomeIcon },
  { key: 'team', path: '/team', icon: Users },
  { key: 'groups', path: '/team/groups', icon: Folder },
  { key: 'roles', path: '/roles', icon: Shield },
  { key: 'auditLog', path: '/audit', icon: History },
  {
    key: 'tillHistory',
    path: '/audit/till',
    icon: ReceiptText,
    flag: FLAG_KEYS.APP_POS_REGISTER,
  },
  { key: 'extensions', path: '/extensions', icon: ToyBrick },
];
export const menuNavItems: PortalNavItem[] = [
  { key: 'menuOverview', path: '/menus', icon: LayoutDashboard },
  { key: 'menuItems', path: '/menus/items', icon: UtensilsCrossed },
  { key: 'menuStudio', path: '/menus/studio', icon: Palette },
  { key: 'menuPages', path: '/menus/pages', icon: FileText },
  { key: 'menuReviews', path: '/menus/reviews', icon: Star },
  { key: 'menuPromos', path: '/menus/promos', icon: Megaphone },
  { key: 'qrCodes', path: '/menus/qr-codes', icon: QrCode },
  { key: 'menuAnalytics', path: '/menus/analytics', icon: BarChart3 },
  { key: 'menuSettings', path: '/menus/settings', icon: Settings },
];
export const settingsNavItems: PortalNavItem[] = [
  { key: 'settings', path: '/settings', icon: Settings },
  { key: 'account', path: '/settings/account', icon: User, section: 'account' },
  { key: 'security', path: '/security', icon: Shield, section: 'account' },
  { key: 'notifications', path: '/settings/notifications', icon: Bell, section: 'account' },
  { key: 'businesses', path: '/settings/businesses', icon: Building2, section: 'account' },
  { key: 'general', path: '/settings/general', icon: Building2, section: 'business' },
  { key: 'locations', path: '/settings/locations', icon: MapPin, section: 'business' },
  {
    key: 'currencies',
    path: '/settings/currencies',
    icon: Coins,
    section: 'business',
    flag: FLAG_KEYS.APP_POS_REGISTER,
  },
  {
    key: 'reasons',
    path: '/settings/reasons',
    icon: ListChecks,
    section: 'business',
    flag: FLAG_KEYS.APP_POS_REGISTER,
  },
  {
    key: 'registerTypes',
    path: '/settings/register-types',
    icon: ToggleRight,
    section: 'business',
    flag: FLAG_KEYS.APP_POS_REGISTER,
  },
  {
    key: 'historyFlags',
    path: '/settings/history-flags',
    icon: Flag,
    section: 'business',
    flag: FLAG_KEYS.APP_POS_REGISTER,
  },
  { key: 'industry', path: '/settings/industry', icon: Briefcase, section: 'business' },
  { key: 'aiUsage', path: '/settings/ai', icon: Sparkles, section: 'business' },
  { key: 'billing', path: '/settings/billing', icon: CreditCard, section: 'business' },
  { key: 'apiKeys', path: '/api-keys', icon: KeyRound, section: 'business' },
  { key: 'recruitSettings', path: '/settings/recruit', icon: RecruitIcon, section: 'apps' },
  {
    key: 'hrPayrollSettings',
    path: '/settings/hr/payroll-config',
    icon: CreditCard,
    section: 'apps',
  },
  { key: 'hrLeaveSettings', path: '/settings/hr/leave-policy', icon: Users, section: 'apps' },
  { key: 'hrSettings', path: '/settings/hr', icon: HrIcon, section: 'apps' },
  { key: 'financeSettings', path: '/settings/finance', icon: FinanceIcon, section: 'apps' },
  { key: 'erpSettings', path: '/settings/erp', icon: ErpIcon, section: 'apps' },
  { key: 'crmSettings', path: '/settings/crm', icon: CrmIcon, section: 'apps' },
  { key: 'flowSettings', path: '/settings/flow', icon: FlowIcon, section: 'apps' },
  { key: 'insightsSettings', path: '/settings/insights', icon: InsightsIcon, section: 'apps' },
];
/** Which of the flags nav items carry are on for the business. */
export type NavFlags = Partial<Record<FlagKey, boolean>>;

/** Drops the items whose feature flag is off. A flag missing from `on` counts as off. */
export function withoutFlaggedOff<T extends { flag?: FlagKey }>(
  items: readonly T[],
  on: NavFlags
): T[] {
  return items.filter((item) => !item.flag || on[item.flag] === true);
}

/**
 * The flags nav items carry, as the business has them. A flag this hook does
 * not read counts as off, so a new flagged item stays hidden everywhere (the
 * settings list, the command palette, Caret's page cards) until it is read here.
 */
export function useNavFlags(): NavFlags {
  const posRegister = useFeatureFlag(FLAG_KEYS.APP_POS_REGISTER);
  return useMemo(() => ({ [FLAG_KEYS.APP_POS_REGISTER]: posRegister }), [posRegister]);
}

/** The items whose feature flag is on, or that carry none. */
export function useFlagShownItems<T extends { flag?: FlagKey }>(items: T[]): T[] {
  return withoutFlaggedOff(items, useNavFlags());
}

export const addonSettingsItems = [
  {
    key: 'customDomain',
    path: '/settings/domain',
    icon: Globe,
    section: 'business' as const,
    addonId: 'custom_domain',
  },
  {
    key: 'emailSettings',
    path: '/settings/email',
    icon: Mail,
    section: 'business' as const,
    addonId: 'email_marketing',
  },
];

export function PortalNavLink({
  path,
  label,
  icon: Icon,
  tourId,
  onNavigate,
}: PortalNavItem & { label: string; tourId?: string; onNavigate?: () => void }) {
  const pathname = useRouterState({ select: (state) => state.location.pathname });
  const active =
    path === '/' ||
    path === '/menus' ||
    path === '/insights' ||
    path === '/crm' ||
    path === '/erp' ||
    path === '/finance' ||
    path === '/hr' ||
    path === '/settings' ||
    path === '/automations' ||
    path === '/audit'
      ? pathname === path
      : path === '/crm/sales'
        ? pathname === path ||
          pathname.startsWith('/crm/sales/deals/') ||
          pathname === '/crm/sales/pipelines'
        : path === '/team'
          ? pathname === '/team' ||
            (pathname.startsWith('/team/') && !pathname.startsWith('/team/groups'))
          : pathname === path || pathname.startsWith(`${path}/`);
  return (
    <Link
      to={path}
      data-tour={tourId}
      aria-current={active ? 'page' : undefined}
      className={`portal-nav-link${active ? ' is-active' : ''}`}
      onClick={onNavigate}
    >
      <Icon size={17} />
      <span>{label}</span>
    </Link>
  );
}
