import { recruitNavItems } from '../modules/recruit/navigation';
import '../modules/recruit/recruit.css';
import { getHrNavItems, hrNavItems } from '../modules/hr/navigation';
import { useHRConfigStore } from '../modules/hr/shared/stores/hrConfigStore';
import '../modules/hr/hr.css';
import {
  Fragment,
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  lazy,
  Suspense,
  type ReactNode,
  type CSSProperties,
} from 'react';
import { Link, useNavigate, useRouterState } from '@tanstack/react-router';
import { useTranslation } from 'react-i18next';
import { resolveApiBase } from '@voxire/config';
import { ThemeScopeProvider } from '@voxire/ui';
import {
  useMediaQuery,
  deriveAccentFgAcross,
  deriveActionFill,
  deriveOnAccent,
  compositeOver,
  NEAR_WHITE,
} from '@voxire/utils';
import { useThemeStore } from '../shared/stores/themeStore';
import {
  PanelLeft,
  Search,
  Bell,
  BellOff,
  Webhook,
  Plus,
  X,
  ChevronsLeft,
  Pin,
} from 'lucide-react';
import { AutomationsIcon } from '@voxire/ui';
import {
  CaretHostProvider,
  CaretIcon,
  CaretPanel,
  onCaretToolSuccess,
  syncCaretAccess,
  useCaretStore,
  useCaretSettingsStore,
  type CaretHost,
  type CaretPageSpec,
} from '@voxire/caret';
import { useQueryClient } from '@tanstack/react-query';
import { useUserStore } from '../shared/stores/userStore';
import { useSyncNotificationLanguage } from '../shared/hooks/useSyncNotificationLanguage';
import { useLiveNotifications, useTitleCount } from '../shared/notifications/live';
import { useCommandPalette } from '../shared/stores/commandPaletteStore';
import { useNotifications } from '../shared/hooks/queries/useNotifications';
import { BellPanel } from '../shared/notifications/BellPanel';
import { usePaused } from '../shared/notifications/PauseControl';
import { useReaderZone } from '../shared/notifications/timeOptions';
import { shortWhen } from '../shared/notifications/when';
import { useKeyboardShortcuts } from '../shared/hooks/useKeyboardShortcuts';
import { useOnboardingTour } from '../shared/hooks/useOnboardingTour';
import CommandPalette from './command-palette/CommandPalette';
import { buildPortalPageContext, buildPortalSystemContext } from '../shared/lib/portalCaretContext';
import { canAccessPortalPath } from '../shared/utils/canAccessPortalPath';
import InsightsHeader from '../modules/insights/InsightsHeader';
import BusinessSwitcher from '../features/business-switcher/BusinessSwitcher';
import { getFinanceHomePath, financeNavItems } from '../modules/finance/navigation';
import { erpNavItems } from '../modules/erp/navigation';
import { crmNavItems, crmSalesNavItems, crmSidebarItems } from '../modules/crm/navigation';
import { insightsNavItems } from '../modules/insights/navigation';
import ProfileMenu from './ProfileMenu';
import { HeaderIdentity } from './HeaderIdentity';
import { Tooltip } from '../shared/components/ui/tooltip';
import SettingsModal from '../features/settings/SettingsModal';
import { useSettingsModalStore } from '../features/settings/settingsModalStore';
import { PortalHeaderActionsProvider } from './PortalHeaderActions';
import { PortalGuide } from './PortalGuide';
import { GuideIntroNote } from './GuideIntroNote';
import { GuideHelpButton } from './GuideHelpButton';
import { SidebarCollapseProvider } from './SidebarCollapseContext';
import { PortalMenuButton, PortalMenuProvider, usePortalMenuDismiss } from './PortalMenu';
import {
  rawNavItems,
  menuNavItems,
  PortalNavLink,
  routeKeys,
  useFlagShownItems,
} from './navigation';
import { arrangeItems, portalLayoutKey, usePortalLayout } from './portalLayout';
import { RAIL_BOTTOM, RAIL_ICONS, railItems, type RailItem } from './railItems';
import { spotlightControl } from './spotlight';
import PortalPageCard from '../features/caret/PortalPageCard';
import { useFlowStore } from '../modules/flow/shared/stores/flowStore';
const FlowQuickCreate = lazy(() => import('../modules/flow/shared/components/QuickCreate'));
import './portal.css';
import './caret.css';
import '../modules/crm/crm.css';
import '../modules/erp/erp.css';
import '../modules/finance/finance.css';
import RtylrLogo from '../shared/components/RtylrLogo';

interface RailEntry extends RailItem {
  active: boolean;
}

// Keep in sync with the --app-* launcher colours in globals.css.
const APP_ACCENTS: Partial<Record<string, string>> = {
  insights: '#6fa3db',
  flow: '#ef4444',
  crm: '#8b5cf6',
  erp: '#64c5b9',
  hr: '#10b981',
  finance: '#f59e0b',
};

function initialCollapsed() {
  try {
    return localStorage.getItem('portal-sidebar-collapsed') === 'true';
  } catch {
    return false;
  }
}

const APP_BAR_HIDDEN_KEY = 'portal-app-bar-hidden';

function initialAppBarHidden() {
  try {
    return localStorage.getItem(APP_BAR_HIDDEN_KEY) === 'true';
  } catch {
    return false;
  }
}

/**
 * Caret keeps a second menu button in its closed chat list, and has none on
 * screen while the app bar shows. A hidden button ignores focus, so try each,
 * then the arrow on the app bar.
 */
function focusMenuButton() {
  for (const selector of ['[data-portal-menu-button]', '.portal-app-bar-toggle']) {
    for (const button of document.querySelectorAll<HTMLElement>(selector)) {
      button.focus();
      if (document.activeElement === button) return;
    }
  }
}

export default function PortalShell({ children }: { children: ReactNode }) {
  const { t, i18n } = useTranslation();
  const { user } = useUserStore();
  const pathname = useRouterState({ select: (state) => state.location.pathname });
  const search = useRouterState({ select: (state) => state.location.searchStr });
  const [collapsed, setCollapsed] = useState(initialCollapsed);
  const [mobileOpen, setMobileOpen] = useState(false);
  const [appBarHidden, setAppBarHidden] = useState(initialAppBarHidden);
  const [menuSlot, setMenuSlot] = useState<HTMLElement | null>(null);
  const isMobile = useMediaQuery('(max-width: 900px)');
  const menuOpen = isMobile && mobileOpen;
  const systemDark = useMediaQuery('(prefers-color-scheme: dark)');
  const theme = useThemeStore((state) => state.theme);
  const appId = (
    pathname.startsWith('/settings/') ? pathname.split('/')[2] : pathname.split('/')[1]
  )?.split('-')[0];
  const accent = APP_ACCENTS[appId];
  const grounds =
    theme === 'dark' || (theme === 'system' && systemDark)
      ? ['#0a0a0a', '#111111', '#161616']
      : ['#f8f8f8', '#ffffff'];
  // Solid buttons take a fill white text reads on wherever the accent is a
  // mid-tone (CRM violet, Flow red); see deriveActionFill.
  const actionFill = deriveActionFill(accent ?? '#111111');
  const onAction = deriveOnAccent(actionFill);
  const appStyle: CSSProperties & Record<string, string> = accent
    ? {
        '--app-action-bg': actionFill,
        '--app-on-action': onAction,
        '--app-action-hover': `color-mix(in srgb, ${actionFill} 90%, ${onAction === NEAR_WHITE ? 'black' : 'white'})`,
        '--app-selection-bg': `color-mix(in srgb, ${accent} 12%, transparent)`,
        '--app-on-selection': deriveAccentFgAcross(
          accent,
          grounds.map((ground) => compositeOver(accent, 0.12, ground))
        ),
        '--app-focus': deriveAccentFgAcross(accent, grounds),
        '--accent': accent,
        '--app-logo-fold': accent,
        '--accent-foreground': deriveOnAccent(accent),
        '--color-accent-foreground': deriveOnAccent(accent),
        '--color-accent': accent,
        '--color-ring': deriveAccentFgAcross(accent, grounds),
        '--accent-muted': `color-mix(in srgb, ${accent} 12%, transparent)`,
        '--accent-border': `color-mix(in srgb, ${accent} 30%, transparent)`,
        '--accent-focus': deriveAccentFgAcross(accent, grounds),
        '--accent-fg': deriveAccentFgAcross(accent, grounds),
        '--accent-on-muted': deriveAccentFgAcross(
          accent,
          grounds.map((ground) => compositeOver(accent, 0.12, ground))
        ),
        '--dash-on-accent': deriveOnAccent(accent),
        '--hub-on-accent': deriveOnAccent(accent),
        ...(appId === 'flow'
          ? {
              '--flow-action-bg': actionFill,
              '--flow-on-accent': onAction,
              '--flow-active': `color-mix(in srgb, ${accent} 12%, transparent)`,
              '--flow-border-focus': deriveAccentFgAcross(accent, grounds),
              '--flow-focus-ring': deriveAccentFgAcross(accent, grounds),
            }
          : {}),
        ...(appId === 'hr'
          ? {
              '--hr-accent': accent,
              '--hr-payroll-accent': accent,
              '--hr-on-accent': deriveOnAccent(accent),
            }
          : {}),
        ...(appId === 'crm' ? { '--crm-action': actionFill, '--crm-on-action': onAction } : {}),
      }
    : {};
  const settingsOpen = useSettingsModalStore((state) => state.path !== null);
  const quickCreateOpen = useFlowStore((state) => state.quickCreateOpen);
  const appBarToggleRef = useRef<HTMLButtonElement>(null);
  const menuCloseRef = useRef<HTMLButtonElement>(null);
  const mainRef = useRef<HTMLElement>(null);
  const { setOpen: setPaletteOpen } = useCommandPalette();
  const { isOpen: caretOpen, toggle: toggleCaret } = useCaretStore();
  const [caretMounted, setCaretMounted] = useState(caretOpen);
  const caretWidth = useCaretSettingsStore((state) => state.panelWidth);
  const { data: notifications = [] } = useNotifications();
  const portalLayout = usePortalLayout(user?.id);
  useSyncNotificationLanguage(user?.id ? String(user.id) : undefined, i18n.language);
  useLiveNotifications(user?.id ? String(user.id) : undefined);
  const unreadCount = notifications.filter((notification) => !notification.read).length;
  useTitleCount(unreadCount);
  const pausedUntil = usePaused();
  const readerZone = useReaderZone();
  const bellRef = useRef<HTMLButtonElement>(null);
  const [bellOpen, setBellOpen] = useState(false);
  const closeBell = useCallback(() => setBellOpen(false), []);
  const isInsights = pathname === '/insights' || pathname.startsWith('/insights/');
  const isAutomations = pathname === '/automations' || pathname.startsWith('/automations/');
  const isCaret = pathname === '/caret';
  const isRecruit = pathname === '/recruit' || pathname.startsWith('/recruit/');
  const isHr = pathname === '/hr' || pathname.startsWith('/hr/');
  const hrConfig = useHRConfigStore((state) => state.config);
  const isFinance = pathname === '/finance' || pathname.startsWith('/finance/');
  const isErp = pathname === '/erp' || pathname.startsWith('/erp/');
  const isCrm = pathname === '/crm' || pathname.startsWith('/crm/');
  const isFlow = pathname === '/flow' || pathname.startsWith('/flow/');
  const isMenuApp =
    pathname === '/menus' ||
    pathname.startsWith('/menus/') ||
    pathname === '/menu' ||
    pathname === '/create-item' ||
    pathname === '/create-banner' ||
    pathname === '/design' ||
    pathname === '/qr-codes' ||
    pathname.startsWith('/qr-codes/');
  const insightsPage = insightsNavItems.find((item) => item.path === pathname);
  const pageKey =
    routeKeys[pathname] ||
    Object.keys(routeKeys)
      .filter((key) => key !== '/' && pathname.startsWith(`${key}/`))
      .sort((a, b) => b.length - a.length)
      .map((key) => routeKeys[key])[0];
  const crmPage = [...crmNavItems, ...crmSalesNavItems]
    .filter(
      (item) =>
        pathname === item.path || (item.path !== '/crm' && pathname.startsWith(`${item.path}/`))
    )
    .sort((a, b) => b.path.length - a.path.length)[0];
  const erpPage = erpNavItems
    .filter(
      (item) =>
        pathname === item.path || (item.path !== '/erp' && pathname.startsWith(`${item.path}/`))
    )
    .sort((a, b) => b.path.length - a.path.length)[0];
  const financePage = financeNavItems
    .filter(
      (item) =>
        pathname === item.path || (item.path !== '/finance' && pathname.startsWith(`${item.path}/`))
    )
    .sort((a, b) => b.path.length - a.path.length)[0];
  const hrPage = hrNavItems
    .filter(
      (item) =>
        pathname === item.path || (item.path !== '/hr' && pathname.startsWith(`${item.path}/`))
    )
    .sort((a, b) => b.path.length - a.path.length)[0];
  const recruitPage = recruitNavItems.find((item) => pathname === item.path);
  const pageTitle = isRecruit
    ? t(`recruitAdmin.nav.${recruitPage?.key ?? 'careers'}`)
    : isHr
      ? t(`hrNav.${hrPage?.key ?? 'appName'}`)
      : isFinance
        ? t(`financeNav.${financePage?.key ?? 'appName'}`)
        : isErp
          ? t(`erpNav.${erpPage?.key ?? 'appName'}`)
          : isCrm
            ? t(`crmNav.${crmPage?.key ?? 'appName'}`)
            : isFlow
              ? t('appNames.short.flow')
              : isInsights
                ? t(`insightsNav.${insightsPage?.key || 'overview'}`)
                : pathname.startsWith('/team/groups')
                  ? t('common.nav.groups')
                  : pageKey
                    ? t(`common.nav.${pageKey}`)
                    : t('common.portal.home');
  const shownInsights = useFlagShownItems(insightsNavItems);
  const shownWorkspace = useFlagShownItems(rawNavItems);
  const nav = (
    isInsights
      ? shownInsights
      : isAutomations
        ? [
            { key: 'automationWorkflows', path: '/automations', icon: AutomationsIcon },
            { key: 'newAutomation', path: '/automations/new', icon: Plus },
            { key: 'webhooks', path: '/automations/webhooks', icon: Webhook },
          ]
        : isRecruit
          ? [...recruitNavItems]
          : isHr
            ? getHrNavItems(hrConfig)
            : isFinance
              ? financeNavItems.filter(
                  (item) => item.path !== '/finance' || getFinanceHomePath(user) === '/finance'
                )
              : isErp
                ? [...erpNavItems]
                : isCrm
                  ? [...crmSidebarItems]
                  : isMenuApp
                    ? [...menuNavItems]
                    : arrangeItems(
                        shownWorkspace.map((item) => ({
                          ...item,
                          id: item.key ?? item.path,
                        })),
                        portalLayout?.workspace
                      ).top
  ).filter((item) => canAccessPortalPath(user, item.path));
  const apps = useMemo(
    () =>
      user?.effectiveAccess?.apps
        .filter((app) => app.licensed && app.hasAccess)
        .map((app) => app.appId),
    [user?.effectiveAccess]
  );
  const caretContext = useMemo(
    () => ({ pathname, search, businessName: user?.businessName, apps }),
    [pathname, search, user?.businessName, apps]
  );
  useKeyboardShortcuts();
  const tourExpected = pathname === '/' && canAccessPortalPath(user, '/team');
  // The tour's overlay would cover the settings modal, so it waits for it to close.
  useOnboardingTour(tourExpected && !settingsOpen);
  useEffect(() => {
    if (caretOpen) setCaretMounted(true);
  }, [caretOpen]);
  useEffect(() => {
    try {
      localStorage.setItem('portal-sidebar-collapsed', String(collapsed));
    } catch {
      /* Preferences remain usable when storage is blocked. */
    }
  }, [collapsed]);
  const closeMenu = useCallback(() => setMobileOpen(false), []);
  usePortalMenuDismiss(menuOpen, i18n.dir() === 'rtl', closeMenu);
  useEffect(() => {
    if (!isMobile) setMobileOpen(false);
  }, [isMobile]);
  useEffect(() => {
    if (!menuOpen) return;
    (menuCloseRef.current ?? appBarToggleRef.current)?.focus();
    return focusMenuButton;
  }, [menuOpen]);
  const toggleAppBar = () => {
    const hidden = !appBarHidden;
    setAppBarHidden(hidden);
    try {
      localStorage.setItem(APP_BAR_HIDDEN_KEY, String(hidden));
    } catch {
      /* The choice still applies when storage is blocked. */
    }
    if (hidden) {
      closeMenu();
      // The button that had focus is gone with the bar.
      requestAnimationFrame(focusMenuButton);
    }
  };
  useEffect(() => {
    mainRef.current?.scrollTo({ top: 0 });
  }, [pathname]);
  useEffect(() => {
    const key = (event: KeyboardEvent) => {
      if (event.defaultPrevented || event.repeat) return;
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'j') {
        event.preventDefault();
        if (!isCaret) toggleCaret();
        return;
      }
      if ((event.metaKey || event.ctrlKey) && event.key === '\\') {
        event.preventDefault();
        setCollapsed((value) => !value);
      }
    };
    window.addEventListener('keydown', key);
    return () => window.removeEventListener('keydown', key);
  }, [toggleCaret, isCaret]);
  const toggleNavigation = () => setCollapsed((value) => !value);
  const actions = (
    <div className="portal-topbar-actions">
      {!isCaret && (
        <button
          type="button"
          className="portal-icon-button"
          onClick={toggleCaret}
          aria-label="Caret"
          title="Caret"
          aria-pressed={caretOpen}
          data-tour="caret"
        >
          <CaretIcon size={18} />
        </button>
      )}
      <button
        type="button"
        className="portal-icon-button"
        onClick={() => setPaletteOpen(true)}
        aria-label={t('common.nav.openCommandPalette')}
        data-portal-command-trigger
        title={t('common.nav.openCommandPalette')}
      >
        <Search size={18} />
      </button>
      <button
        type="button"
        ref={bellRef}
        className="portal-icon-button"
        aria-label={
          unreadCount
            ? t('common.nav.notificationsUnread', { count: unreadCount })
            : t('common.nav.notifications')
        }
        aria-haspopup="dialog"
        aria-expanded={bellOpen}
        title={
          pausedUntil
            ? t('notifications.pause.bellTitle', {
                time: shortWhen(pausedUntil, readerZone, i18n.language),
              })
            : t('common.nav.notifications')
        }
        onClick={() => setBellOpen((value) => !value)}
      >
        {pausedUntil ? <BellOff size={18} /> : <Bell size={18} />}
        {unreadCount > 0 && (
          <span className="portal-notification-count" aria-hidden="true">
            {unreadCount > 99 ? '99+' : unreadCount}
          </span>
        )}
      </button>
      <BellPanel
        open={bellOpen}
        onClose={closeBell}
        anchorRef={bellRef}
        fullScreen={isMobile}
        unreadCount={unreadCount}
      />
    </div>
  );
  const isHomeApp =
    !isInsights &&
    !isFlow &&
    !isCaret &&
    !isAutomations &&
    !isCrm &&
    !isErp &&
    !isFinance &&
    !isHr &&
    !isRecruit &&
    !isMenuApp;
  const activeRail = isInsights
    ? 'insights'
    : isFlow
      ? 'flow'
      : isCrm
        ? 'crm'
        : isErp
          ? 'erp'
          : isFinance
            ? 'finance'
            : isHr
              ? 'hr'
              : isMenuApp
                ? 'menu'
                : isAutomations
                  ? 'automations'
                  : isCaret
                    ? 'caret'
                    : isHomeApp
                      ? 'home'
                      : '';
  const railEntries: RailEntry[] = railItems(user, t).map((item) => ({
    ...item,
    active: item.id === 'settings' ? settingsOpen : item.id === activeRail,
  }));
  const rail = arrangeItems(railEntries, portalLayout?.rail, RAIL_BOTTOM);
  const railButton = (entry: RailEntry, group: 'top' | 'bottom') =>
    entry.id === 'profile' ? (
      <ProfileMenu key={entry.id} opensDown={group === 'top'} />
    ) : (
      <Tooltip
        key={entry.id}
        content={entry.label}
        side={i18n.dir() === 'rtl' ? 'left' : 'right'}
        focusable={false}
        contentClassName={`portal-rail-tooltip portal-rail-tooltip-${entry.id}`}
      >
        {entry.href ? (
          <a
            href={entry.href}
            target={entry.external ? '_blank' : undefined}
            rel={entry.external ? 'noopener noreferrer' : undefined}
            className="portal-rail-button"
            aria-label={entry.label}
            onClick={closeMenu}
          >
            <entry.icon size={21} />
          </a>
        ) : (
          <Link
            to={entry.to}
            data-tour={entry.id === 'settings' ? 'settings' : undefined}
            className={`portal-rail-button${entry.active ? ' is-active' : ''}`}
            aria-label={entry.label}
            aria-current={entry.active && entry.id !== 'settings' ? 'page' : undefined}
            // Picking an app keeps an open menu open, on that app's pages.
            // Settings and Caret have none to show.
            onClick={entry.id === 'settings' || entry.id === 'caret' ? closeMenu : undefined}
          >
            <entry.icon size={21} />
          </Link>
        )}
      </Tooltip>
    );
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const caretAccess = JSON.stringify([user?.id, user?.businessId, user?.effectiveAccess]);
  useLayoutEffect(() => {
    if (syncCaretAccess(caretAccess)) {
      queryClient.removeQueries({ queryKey: ['caret'] });
      void queryClient.invalidateQueries({ queryKey: ['caret'] });
    }
  }, [caretAccess, queryClient]);
  // A page Caret points at opens with Caret still beside it; on a phone the
  // panel would cover the page, so it steps aside.
  const openPage = useCallback(
    ({ path, action }: CaretPageSpec) => {
      const caret = useCaretStore.getState();
      if (isMobile) caret.close();
      else if (!caret.isOpen) caret.open();
      void navigate({ href: path });
      if (action) spotlightControl(action);
    },
    [isMobile, navigate]
  );
  // The card's sketch only needs the order, which changes far less often
  // than the entries are rebuilt.
  const railOrder = [rail.top, rail.bottom]
    .map((group) => group.map((e) => e.id).join(','))
    .join('|');
  const railPreview = useMemo(() => {
    const [top, bottom] = railOrder.split('|').map((ids) =>
      ids
        .split(',')
        .filter(Boolean)
        .map((id) => ({ id, icon: RAIL_ICONS[id] }))
    );
    return { top, bottom };
  }, [railOrder]);
  const caretHost = useMemo<CaretHost>(
    () => ({
      openPage,
      renderPage: (spec) => <PortalPageCard spec={spec} rail={railPreview} onOpen={openPage} />,
      replyFailures: {
        texts: {
          reply_failed: t('common.caret.replyFailed'),
          reply_failed_after_change: t('common.caret.replyFailedAfterChange'),
        },
        tryAgain: t('common.tryAgain'),
      },
    }),
    [openPage, railPreview, t]
  );
  // What Caret changes shows at once: its Portal tools refresh the layout,
  // and an approved change refreshes whatever is on screen.
  useEffect(
    () =>
      onCaretToolSuccess((event) => {
        if (event.name.startsWith('portal.')) {
          void queryClient.invalidateQueries({ queryKey: portalLayoutKey });
        } else if (event.approved) {
          void queryClient.invalidateQueries();
        }
      }),
    [queryClient]
  );
  const menu = useMemo(
    () => ({ open: menuOpen, setOpen: setMobileOpen, slot: menuSlot }),
    [menuOpen, menuSlot]
  );
  const appLabel = isAutomations
    ? t('common.nav.automations')
    : isRecruit
      ? t('appNames.short.recruit')
      : isHr
        ? t('appNames.short.hr')
        : isFinance
          ? t('appNames.short.finance')
          : isErp
            ? t('appNames.short.erp')
            : isCrm
              ? t('appNames.short.crm')
              : isFlow
                ? t('appNames.short.flow')
                : isMenuApp
                  ? t('appNames.short.menu')
                  : isInsights
                    ? t('appNames.short.insights')
                    : t('common.portal.workspace');
  const appNavigation = (mobile = false) => (
    <>
      {(isHomeApp || isMenuApp) && <BusinessSwitcher />}
      <nav
        id={mobile ? 'portal-mobile-navigation' : 'portal-app-navigation'}
        className="portal-app-navigation"
        aria-label={t('common.portal.pageNavigation')}
      >
        {!mobile && <p className="portal-section-label">{appLabel}</p>}
        {nav.map((item, index) => {
          const group = 'group' in item ? item.group : undefined;
          const previous = index > 0 ? nav[index - 1] : undefined;
          const startsGroup =
            group && (!previous || !('group' in previous) || previous.group !== group);
          return (
            <Fragment key={item.path}>
              {startsGroup && (
                <p className="portal-section-label portal-nav-group">
                  {t(`crmNav.sections.${group}`)}
                </p>
              )}
              <PortalNavLink
                path={item.path}
                icon={item.icon}
                tourId={mobile ? undefined : item.key}
                label={t(
                  `${isRecruit ? 'recruitAdmin.nav' : isHr ? 'hrNav' : isFinance ? 'financeNav' : isErp ? 'erpNav' : isCrm ? 'crmNav' : isInsights ? 'insightsNav' : 'common.nav'}.${item.key}`
                )}
              />
            </Fragment>
          );
        })}
      </nav>
    </>
  );
  const sidebar = (
    <>
      <div className="portal-sidebar-heading">
        <Link to="/" className="portal-wordmark" aria-label="RTYLR">
          <RtylrLogo />
        </Link>
        <button
          type="button"
          className="portal-icon-button"
          onClick={toggleNavigation}
          aria-label={t('common.portal.collapseSidebar')}
          aria-expanded={!collapsed}
          aria-controls="portal-app-navigation"
        >
          <PanelLeft size={18} />
        </button>
      </div>
      {appNavigation()}
    </>
  );
  const shell = (
    <div
      className={`portal-shell${appBarHidden ? ' is-app-bar-hidden' : ''}${menuOpen ? ' is-menu-open' : ''}`}
      data-app={accent ? appId : undefined}
      style={appStyle}
    >
      <SettingsModal />
      <a className="portal-skip-link" href="#main-content" inert={menuOpen}>
        {t('common.skipToMainContent')}
      </a>
      <nav
        id="portal-app-bar"
        className="portal-rail"
        aria-label={t('common.portal.appNavigation')}
      >
        <button
          type="button"
          ref={appBarToggleRef}
          className="portal-rail-button portal-app-bar-toggle"
          onClick={toggleAppBar}
          aria-label={t(`common.portal.${appBarHidden ? 'keepAppBar' : 'hideAppBar'}`)}
        >
          {appBarHidden ? <Pin size={17} /> : <ChevronsLeft size={18} />}
        </button>
        <div className="portal-rail-apps">
          {rail.top.map((entry, index) => (
            <Fragment key={entry.id}>
              {entry.id === 'automations' && index > 0 && (
                <div className="portal-rail-divider" role="separator" />
              )}
              {railButton(entry, 'top')}
            </Fragment>
          ))}
        </div>
        <div className="portal-rail-spacer" />
        {rail.bottom.map((entry) => railButton(entry, 'bottom'))}
      </nav>
      {menuOpen && (
        <>
          {/* Hidden from screen readers where the panel has its own close button. */}
          <button
            type="button"
            className="portal-menu-backdrop"
            onClick={closeMenu}
            tabIndex={-1}
            aria-label={t('common.closePanel')}
            aria-hidden={!isCaret}
          />
          {!isCaret && (
            <div className="portal-menu-panel">
              <div className="portal-menu-heading">
                <h2>{appLabel}</h2>
                <button
                  type="button"
                  ref={menuCloseRef}
                  className="portal-icon-button"
                  onClick={closeMenu}
                  aria-label={t('common.closePanel')}
                >
                  <X size={18} />
                </button>
              </div>
              {isFlow ? (
                <div className="portal-menu-slot" ref={setMenuSlot} />
              ) : (
                appNavigation(true)
              )}
            </div>
          )}
        </>
      )}
      <div className="portal-workspace" inert={menuOpen}>
        {!isInsights && !isFlow && !isCaret && !collapsed && (
          <aside className="portal-sidebar">{sidebar}</aside>
        )}
        <div className="portal-app-panel">
          {isInsights ? (
            <InsightsHeader actions={actions} />
          ) : !isFlow && !isCaret ? (
            <header className="portal-topbar">
              <div className="portal-topbar-start">
                <PortalMenuButton />
                {collapsed && (
                  <button
                    type="button"
                    className="portal-icon-button portal-show-sidebar"
                    onClick={toggleNavigation}
                    aria-label={t('common.toggleNavigation')}
                    aria-expanded={false}
                    aria-controls="portal-app-navigation"
                  >
                    <PanelLeft size={19} />
                  </button>
                )}
                <span>{pageTitle}</span>
              </div>
              {isCrm && <HeaderIdentity user={user} />}
              {/* The margins keep it beside the other header buttons. */}
              <GuideHelpButton className="ms-auto -me-2" />
              {actions}
            </header>
          ) : null}
          <main
            id="main-content"
            ref={mainRef}
            tabIndex={-1}
            className={`portal-page${isRecruit ? ' is-recruit' : ''}${isHr ? ' is-hr' : ''}${isFinance ? ' is-finance' : ''}${isErp ? ' is-erp' : ''}${isCrm ? ' is-crm' : ''}${isFlow ? ' is-flow' : ''}${isCaret ? ' is-caret' : ''}`}
          >
            <PortalHeaderActionsProvider value={actions}>
              <SidebarCollapseProvider value={{ collapsed, setCollapsed }}>
                {children}
              </SidebarCollapseProvider>
            </PortalHeaderActionsProvider>
          </main>
        </div>
        <div
          className="portal-caret"
          inert={!caretOpen || isCaret}
          aria-hidden={!caretOpen || isCaret}
          style={{
            width: caretOpen && !isCaret ? `min(${caretWidth}px, calc(100vw - 72px))` : 0,
            visibility: caretOpen && !isCaret ? 'visible' : 'hidden',
          }}
        >
          {!isCaret && (caretOpen || caretMounted) && (
            <CaretPanel
              apiBaseUrl={resolveApiBase()}
              variant="inline"
              shortcutsEnabled={false}
              appId={
                isRecruit
                  ? 'recruit'
                  : isHr
                    ? 'hr'
                    : isFinance
                      ? 'finance'
                      : isErp
                        ? 'erp'
                        : isCrm
                          ? 'crm'
                          : isFlow
                            ? 'flow'
                            : isInsights
                              ? 'insights'
                              : 'dash'
              }
              userId={Number(user?.id) || 0}
              systemContext={buildPortalSystemContext(caretContext)}
              pageContext={buildPortalPageContext(caretContext)}
            />
          )}
        </div>
      </div>
      <CommandPalette />
      {quickCreateOpen && (
        <Suspense fallback={null}>
          <FlowQuickCreate />
        </Suspense>
      )}
    </div>
  );
  return (
    <ThemeScopeProvider style={appStyle}>
      <CaretHostProvider value={caretHost}>
        <PortalMenuProvider value={menu}>
          <PortalGuide>
            {shell}
            <GuideIntroNote tourExpected={tourExpected} />
          </PortalGuide>
        </PortalMenuProvider>
      </CaretHostProvider>
    </ThemeScopeProvider>
  );
}
