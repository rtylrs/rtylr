import { GuideBeside } from '../../shared/components/GuideBeside';
import { Link } from '@tanstack/react-router';
import { useState } from 'react';
import { accessClient } from '../../shared/lib/clients';
import { Button } from '../../shared/components/ui';
import { RENNILI_URL, resolveAppUrl } from '@voxire/config';
import { useTranslation } from 'react-i18next';
import { Search, Users, Folder, ChevronRight, ExternalLink, Settings } from 'lucide-react';
import { useUserStore } from '../../shared/stores/userStore';
import { useCommandPalette } from '../../shared/stores/commandPaletteStore';
import { canAccessPortalPath } from '../../shared/utils/canAccessPortalPath';
import { APP_NAMES } from '../../shared/config/appNames';
import { AppIconTile, type AppIconProps } from '@voxire/ui';
import { APP_ICONS, WORKSPACE_APP_IDS } from '../../shared/config/appIcons';
import { insightsNavItems } from '../../modules/insights/navigation';
import { RenniliMark } from '../../modules/pager/shared/components/RenniliLogo';
import './home.css';

const RenniliTileIcon = ({ size }: AppIconProps) => (
  <RenniliMark size={typeof size === 'number' ? size : 19} />
);

const RENNILI_BOARD_URL = new URL('/board', RENNILI_URL).href;

const shortcuts = [
  { path: '/team', key: 'team', description: 'teamDescription', icon: Users },
  { path: '/team/groups', key: 'groups', description: 'groupsDescription', icon: Folder },
  { path: '/settings/account', key: 'account', description: 'accountDescription', icon: Settings },
] as const;

function RequestAppAccess() {
  const { t } = useTranslation();
  const [app, setApp] = useState('');
  const [pending, setPending] = useState(false);
  const [failed, setFailed] = useState(false);
  const [sent, setSent] = useState<string[]>([]);

  async function request() {
    if (!app || pending || sent.includes(app)) return;
    setPending(true);
    setFailed(false);
    try {
      await accessClient.requestAccess({ app, roleIds: [], scopes: [] });
      setSent((previous) => [...previous, app]);
    } catch {
      setFailed(true);
    } finally {
      setPending(false);
    }
  }

  return (
    <div className="space-y-3">
      <p className="portal-home-no-apps">{t('common.portal.requestHelp')}</p>
      <div className="flex flex-wrap items-center gap-2">
        <select
          aria-label={t('common.portal.chooseApp')}
          className="min-w-0 max-w-full rounded-md border bg-transparent px-3 py-2 text-sm"
          value={app}
          disabled={pending}
          onChange={(event) => {
            setApp(event.target.value);
            setFailed(false);
          }}
        >
          <option value="">{t('common.portal.chooseApp')}</option>
          {WORKSPACE_APP_IDS.map((id) => (
            <option key={id} value={id}>
              {t(APP_NAMES[id].short)}
            </option>
          ))}
        </select>
        <GuideBeside guide="hub.home.request" className="gap-4 pe-3.5">
          <Button disabled={!app || pending || sent.includes(app)} onClick={() => void request()}>
            {t('common.requestAccess')}
          </Button>
        </GuideBeside>
      </div>
      {sent.includes(app) && <p role="status">{t('common.portal.requestSent')}</p>}
      {failed && <p role="alert">{t('common.portal.requestFailed')}</p>}
    </div>
  );
}

export default function Home() {
  const { t } = useTranslation();
  const { user } = useUserStore();
  const setPaletteOpen = useCommandPalette((state) => state.setOpen);
  const visibleApps = WORKSPACE_APP_IDS.filter((id) =>
    user?.effectiveAccess?.apps.some((app) => app.appId === id && app.licensed && app.hasAccess)
  );
  const canOpenRennili = canAccessPortalPath(user, '/pager');
  const hasVisibleApps = visibleApps.length > 0 || canOpenRennili;
  const canRequest =
    visibleApps.length === 0 &&
    user?.effectiveAccess &&
    !user.effectiveAccess.isOwner &&
    !user.effectiveAccess.isAdmin;
  const renniliName = t('appNames.short.rennili');
  return (
    <div className="portal-home">
      <div className="portal-home-intro">
        <p>{user?.businessName}</p>
        <GuideBeside guide="hub.home" className="justify-center">
          <h1>
            {t('common.portal.welcome', {
              name: user?.fullName?.split(' ')[0] || t('common.portal.home'),
            })}
          </h1>
        </GuideBeside>
        <span>{t('common.portal.welcomeDescription')}</span>
      </div>
      <button type="button" className="portal-home-search" onClick={() => setPaletteOpen(true)}>
        <Search size={19} />
        <span>{t('common.portal.search')}</span>
        <kbd>⌘K</kbd>
      </button>
      <section className="portal-home-shortcuts" aria-label={t('common.portal.shortcuts')}>
        {shortcuts
          .filter((shortcut) => canAccessPortalPath(user, shortcut.path))
          .map(({ path, key, description, icon: Icon }) => (
            <Link key={path} to={path}>
              <Icon size={20} />
              <div>
                <strong>{t(`common.nav.${key}`)}</strong>
                <p>{t(`common.portal.${description}`)}</p>
              </div>
              <ChevronRight size={16} className="rtl:rotate-180" />
            </Link>
          ))}
      </section>
      <section className="portal-home-apps">
        <div className="portal-home-section-heading">
          <h2>{t('common.nav.apps')}</h2>
        </div>
        {canRequest && <RequestAppAccess key={`${user.businessId}:${user.id}`} />}
        {hasVisibleApps && (
          <div className="portal-home-app-grid">
            {visibleApps.map((id) => {
              const Icon = APP_ICONS[id];
              const path =
                id === 'insights'
                  ? insightsNavItems.find((page) => canAccessPortalPath(user, page.path))?.path ||
                    '/'
                  : `/${id}`;
              const content = (
                <>
                  <AppIconTile
                    icon={Icon}
                    color={`var(--app-${id})`}
                    size={32}
                    className="portal-app-tile"
                  />
                  <span>{t(APP_NAMES[id].short)}</span>
                  <ChevronRight size={14} className="rtl:rotate-180" />
                </>
              );
              const label = t('common.portal.openWorkspaceApp', { app: t(APP_NAMES[id].full) });
              if (id === 'pos')
                return (
                  <a key={id} href={resolveAppUrl('pos')} aria-label={label}>
                    {content}
                  </a>
                );
              return (
                <Link key={id} to={path} aria-label={label}>
                  {content}
                </Link>
              );
            })}
            {canOpenRennili ? (
              <a
                href={RENNILI_BOARD_URL}
                target="_blank"
                rel="noopener noreferrer"
                aria-label={t('common.portal.openWorkspaceApp', { app: renniliName })}
              >
                <AppIconTile
                  icon={RenniliTileIcon}
                  color="var(--app-rennili)"
                  size={32}
                  className="portal-app-tile"
                />
                <span>{renniliName}</span>
                <ExternalLink size={14} className="rtl:-scale-x-100" />
              </a>
            ) : null}
          </div>
        )}
        {!hasVisibleApps && !canRequest && (
          <p className="portal-home-no-apps">{t('common.portal.noApps')}</p>
        )}
      </section>
    </div>
  );
}
