import { PageHeader } from '../../../../../shared/components/dash/PageHeader';
import React, { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { HelmetContainer } from '@voxire/components';
import { GuideMarker } from '@voxire/guide';
import { signOutPortal } from '../../../../../shared/services/workspaceSession';
import { keepPreviousData, useMutation, useQuery } from '@tanstack/react-query';
import type { LoginEntry as ApiLoginEntry } from '@voxire/voxie/hub/security/v1/types';
import { toast } from 'sonner';
import {
  CheckCircle2,
  ChevronLeft,
  ChevronRight,
  History,
  Laptop,
  Monitor,
  Smartphone,
  Tablet,
  XCircle,
} from 'lucide-react';
import { EmptyState } from '../../../../../shared/components/dash/EmptyState';
import EmployeeContactSettings from './EmployeeContactSettings';
import LanguagePicker from '../../../../../shell/LanguagePicker';
import './login-history.css';
import NavigationSettings from './NavigationSettings';
import GuideSettings from './GuideSettings';
import { AvatarPicker, AvatarPreview } from '../../../../../shared/avatar/AvatarPicker';
import { securityClient, userClient } from '../../../../../shared/lib/clients';
import { formatRelativeTime } from '../../../../../shared/lib/dateUtils';
import { exactTime, numberingLocale } from '../../../../../shared/notifications/time';
import { useUserStore } from '../../../../../shared/stores/userStore';
import { ConfirmDialog } from '../../../../../shared/components/dash';
import {
  Card,
  CardContent,
  CardHeader,
  CardTitle,
  CardDescription,
  Input,
  Label,
  Button,
  Table,
  TableHeader,
  TableBody,
  TableRow,
  TableHead,
  TableCell,
} from '../../../../../shared/components/ui';

type DeviceKind = 'mobile' | 'tablet' | 'desktop' | 'unknown';

/**
 * Facts about a device, not display text.
 *
 * This used to return a ready-made `label` and `description`, which meant a
 * module-level function was composing user-facing English: "Chrome on macOS"
 * glued with the word "on", `kind` capitalised into "Mobile", and literals for
 * "Unknown device" and "Device information unavailable" (rtylr#1266).
 *
 * `t` cannot be reached from here, and threading it in would only move the
 * problem. So the function reports what it detected and the component formats
 * it. Browser and platform names stay literal: they are proper nouns and are
 * the same in every language.
 */
interface DeviceDetails {
  kind: DeviceKind;
  /** A proper noun, or empty when the user agent said nothing useful. */
  browser: string;
  /** A proper noun, or empty when undetected. */
  platform: string;
}

function getDeviceDetails(userAgent: string): DeviceDetails {
  const ua = userAgent.toLowerCase();
  if (!ua) {
    return { kind: 'unknown', browser: '', platform: '' };
  }

  const isTablet =
    /ipad|tablet|playbook|silk/.test(ua) ||
    (/android/.test(ua) && !/android tv|googletv|smart-tv|tv/.test(ua));
  const kind: DeviceKind = isTablet
    ? 'tablet'
    : /iphone|android.*mobile|mobile/.test(ua)
      ? 'mobile'
      : /android tv|googletv|smart-tv|tv/.test(ua)
        ? 'unknown'
        : 'desktop';

  const browser = /edg\//.test(ua)
    ? 'Edge'
    : /opr\//.test(ua)
      ? 'Opera'
      : /electron/.test(ua)
        ? 'Electron'
        : /firefox|fxios/.test(ua)
          ? 'Firefox'
          : /chrome|crios/.test(ua)
            ? 'Chrome'
            : /safari/.test(ua)
              ? 'Safari'
              : '';

  const platform = /iphone/.test(ua)
    ? 'iPhone'
    : /ipad/.test(ua)
      ? 'iPad'
      : /android/.test(ua)
        ? 'Android'
        : /mac os|macintosh/.test(ua)
          ? 'macOS'
          : /windows/.test(ua)
            ? 'Windows'
            : /linux/.test(ua)
              ? 'Linux'
              : '';

  return { kind, browser, platform };
}

function getDeviceIcon(kind: DeviceKind) {
  switch (kind) {
    case 'mobile':
      return Smartphone;
    case 'tablet':
      return Tablet;
    case 'desktop':
      return Laptop;
    default:
      return Monitor;
  }
}

interface LoginHistoryItem {
  id: string;
  email: string;
  method: string;
  ip: string;
  userAgent: string;
  success: boolean;
  createdAt: string;
  device: DeviceDetails;
}

interface LoginHistoryPage {
  entries: LoginHistoryItem[];
  total: number;
  page: number;
  pageSize: number;
  hasMore: boolean;
}

const LOGIN_HISTORY_PAGE_SIZE = 20;

const Account: React.FC = () => {
  const { t, i18n } = useTranslation();
  const { user, setUser } = useUserStore();
  const [formData, setFormData] = useState({ name: '', email: '' });
  const [isEditing, setIsEditing] = useState(false);
  const [avatarPickerOpen, setAvatarPickerOpen] = useState(false);
  const [confirmInvalidateOpen, setConfirmInvalidateOpen] = useState(false);
  const [loginHistoryPage, setLoginHistoryPage] = useState(1);

  const {
    data: loginHistory,
    isLoading: isLoginHistoryLoading,
    isError: isLoginHistoryError,
    isFetching: isLoginHistoryFetching,
    refetch: refetchLoginHistory,
  } = useQuery<LoginHistoryPage>({
    queryKey: ['security', 'login-history', { page: loginHistoryPage }],
    placeholderData: keepPreviousData,
    queryFn: async () => {
      const response = await securityClient.loginHistory({
        page: loginHistoryPage,
        pageSize: LOGIN_HISTORY_PAGE_SIZE,
      });
      const entries = (response.history ?? []).map((entry: ApiLoginEntry, index) => {
        const createdAt = entry.createdAt ?? '';
        const userAgent = entry.userAgent ?? '';
        return {
          id: entry.id ?? `${createdAt}-${index}`,
          email: entry.email ?? '—',
          method: entry.method ?? '',
          ip: entry.ip ?? '',
          userAgent,
          // Generated wire booleans use `omitempty`, so a persisted false is
          // absent on the wire. Treat missing as failed rather than hiding a
          // failed sign-in as successful.
          success: entry.success ?? false,
          createdAt,
          device: getDeviceDetails(userAgent),
        };
      });

      return {
        entries,
        total: response.total ?? entries.length,
        page: response.page ?? loginHistoryPage,
        pageSize: response.pageSize ?? LOGIN_HISTORY_PAGE_SIZE,
        hasMore: response.hasMore ?? false,
      };
    },
  });

  const loginHistoryData: LoginHistoryPage = loginHistory ?? {
    entries: [],
    total: 0,
    page: loginHistoryPage,
    pageSize: LOGIN_HISTORY_PAGE_SIZE,
    hasMore: false,
  };

  useEffect(() => {
    if (user) {
      setFormData({
        name: user.fullName || '',
        email: user.email || '',
      });
    }
  }, [user]);

  const handleInputChange = (e: React.ChangeEvent<HTMLInputElement>) => {
    const { name, value } = e.target;
    setFormData((prev) => ({ ...prev, [name]: value }));
    setIsEditing(true);
  };

  const updateProfile = useMutation({
    mutationFn: () => userClient.updateProfile({ name: formData.name }),
    onSuccess: (response) => {
      const savedName = response?.user?.fullName;
      if (savedName !== undefined) {
        setFormData((current) => ({ ...current, name: savedName }));
        if (user && setUser) {
          setUser({ ...user, fullName: savedName });
        }
      }
      toast.success(t('settings.accountPage.profileSaved'));
      setIsEditing(false);
    },
    onError: () => toast.error(t('settings.accountPage.profileSaveFailed')),
  });

  const invalidateSessions = useMutation({
    mutationFn: () => securityClient.invalidateSessions({}),
    onSuccess: () => void signOutPortal('dash'),
    onError: () => toast.error(t('settings.accountPage.invalidateFailed')),
  });

  const methodLabel = (method: string): string => {
    if (!method) return t('settings.accountPage.methodUnknown');
    if (method === 'email') return t('settings.accountPage.email');
    return method.charAt(0).toUpperCase() + method.slice(1);
  };

  const handleSave = (): void => {
    updateProfile.mutate();
  };

  const handleCancel = () => {
    if (user) {
      setFormData({
        name: user.fullName || '',
        email: user.email || '',
      });
    }
    setIsEditing(false);
  };

  return (
    <>
      <HelmetContainer title={t('settings.accountPage.pageTitle')} />
      <div className="portal-management-page space-y-6">
        <PageHeader
          title={t('settings.accountPage.heading')}
          titleAdornment={<GuideMarker topic="hub.account" />}
          description={t('settings.accountPage.subheading')}
        />

        {/* Avatar */}
        <Card>
          <CardHeader>
            <div className="flex items-center gap-2">
              <CardTitle>{t('settings.avatar.title')}</CardTitle>
              <GuideMarker topic="hub.account.avatar" />
            </div>
            <CardDescription>{t('settings.avatar.description')}</CardDescription>
          </CardHeader>
          <CardContent className="pt-0">
            <div className="flex items-center gap-4">
              <AvatarPreview
                avatar={user?.avatar}
                userId={String(user?.id ?? '')}
                name={user?.fullName}
                size={64}
              />
              <Button variant="outline" onClick={() => setAvatarPickerOpen(true)}>
                {t('settings.avatar.change')}
              </Button>
              <GuideMarker topic="hub.account.change-avatar" />
            </div>
          </CardContent>
        </Card>
        {avatarPickerOpen && (
          <AvatarPicker
            open={avatarPickerOpen}
            onOpenChange={setAvatarPickerOpen}
            userId={String(user?.id ?? '')}
            name={user?.fullName}
            current={user?.avatar}
          />
        )}

        {/* Profile */}
        <Card>
          <CardHeader>
            <div className="flex items-center gap-2">
              <CardTitle>{t('settings.accountPage.profileTitle')}</CardTitle>
              <GuideMarker topic="hub.account.profile" />
            </div>
            <CardDescription>{t('settings.accountPage.profileDescription')}</CardDescription>
          </CardHeader>
          <CardContent className="pt-0 space-y-4">
            <LanguagePicker />
            <div className="grid grid-cols-2 gap-4">
              <div className="space-y-1.5">
                <Label htmlFor="name" guide="hub.account.full-name">
                  {t('settings.accountPage.fullName')}
                </Label>
                <Input
                  id="name"
                  name="name"
                  value={formData.name}
                  onChange={handleInputChange}
                  disabled={updateProfile.isPending}
                />
              </div>
              <div className="space-y-1.5">
                <Label htmlFor="email" guide="hub.account.email">
                  {t('settings.accountPage.email')}
                </Label>
                <Input
                  id="email"
                  name="email"
                  type="email"
                  dir="ltr"
                  value={formData.email}
                  disabled
                  readOnly
                />
              </div>
            </div>
            <div className="flex justify-end gap-2 pt-1">
              <Button
                variant="outline"
                onClick={handleCancel}
                disabled={!isEditing || updateProfile.isPending}
              >
                {t('common.cancel')}
              </Button>
              <Button onClick={handleSave} disabled={!isEditing || updateProfile.isPending}>
                {updateProfile.isPending
                  ? t('common.saving', 'Saving…')
                  : t('common.saveChanges', 'Save changes')}
              </Button>
            </div>
          </CardContent>
        </Card>

        <EmployeeContactSettings />

        <NavigationSettings />
        <GuideSettings />

        {/* Security */}
        <Card>
          <CardHeader>
            <div className="flex items-center gap-2">
              <CardTitle>{t('settings.accountPage.securityTitle')}</CardTitle>
              <GuideMarker topic="hub.account.security" />
            </div>
            <CardDescription>{t('settings.accountPage.securityDescription')}</CardDescription>
          </CardHeader>
          <CardContent className="pt-0">
            <p className="text-sm text-gray-500 mb-3">
              {t('settings.accountPage.invalidateAllSessionsDescription')}
            </p>
            <div className="flex items-center gap-4">
              <Button
                variant="destructive"
                size="sm"
                onClick={() => setConfirmInvalidateOpen(true)}
              >
                {t('settings.accountPage.invalidateAllSessions')}
              </Button>
              <GuideMarker topic="hub.account.invalidate-sessions" />
            </div>
          </CardContent>
        </Card>

        <ConfirmDialog
          open={confirmInvalidateOpen}
          onOpenChange={setConfirmInvalidateOpen}
          title={t('settings.accountPage.invalidateTitle')}
          description={t('settings.accountPage.invalidateDialogDescription')}
          confirmLabel={t('settings.accountPage.invalidateSessionsConfirm', 'Invalidate sessions')}
          destructive
          isLoading={invalidateSessions.isPending}
          onConfirm={async () => {
            await invalidateSessions.mutateAsync();
          }}
        />

        {/* Login History */}
        <Card>
          <CardHeader className="pb-4">
            <div className="flex items-center gap-2">
              <CardTitle>{t('settings.accountPage.historyTitle')}</CardTitle>
              <GuideMarker topic="hub.account.login-history" />
            </div>
            <CardDescription>
              {loginHistoryData.total > 0
                ? t('settings.accountPage.signInsRecorded', { count: loginHistoryData.total })
                : t('settings.accountPage.recentLoginActivity')}
            </CardDescription>
          </CardHeader>
          <CardContent className="pt-0 account-login-history">
            {isLoginHistoryError && loginHistoryData.entries.length > 0 && (
              <div
                role="alert"
                className="mb-4 flex flex-wrap items-center justify-between gap-3 rounded-lg border px-3 py-2 text-xs"
                style={{
                  background: 'rgba(239,68,68,0.08)',
                  borderColor: 'rgba(239,68,68,0.25)',
                  color: 'var(--dash-text-muted)',
                }}
              >
                <span>
                  {t('settings.accountPage.loginHistoryStale', {
                    defaultValue:
                      'Unable to refresh login history. Showing the last available data.',
                  })}
                </span>
                <Button
                  variant="outline"
                  size="sm"
                  onClick={() => void refetchLoginHistory()}
                  disabled={isLoginHistoryFetching}
                >
                  {t('common.refresh')}
                </Button>
              </div>
            )}
            <Table>
              <TableHeader>
                <TableRow>
                  <TableHead>{t('settings.accountPage.email')}</TableHead>
                  <TableHead>{t('settings.accountPage.colDevice')}</TableHead>
                  <TableHead>{t('settings.accountPage.colMethod')}</TableHead>
                  <TableHead>{t('settings.accountPage.colIpAddress')}</TableHead>
                  <TableHead>{t('settings.accountPage.colStatus')}</TableHead>
                  <TableHead>{t('settings.accountPage.colTime')}</TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {loginHistoryData.entries.length === 0 ? (
                  <TableRow>
                    <TableCell colSpan={6} className="py-10 text-center text-gray-500">
                      {isLoginHistoryLoading ? (
                        t('settings.accountPage.loadingLoginHistory', 'Loading login history…')
                      ) : isLoginHistoryError ? (
                        <div className="flex flex-col items-center gap-2">
                          <span>
                            {t('errors.generic', { defaultValue: 'Unable to load login history.' })}
                          </span>
                          <Button
                            variant="outline"
                            size="sm"
                            onClick={() => void refetchLoginHistory()}
                            disabled={isLoginHistoryFetching}
                          >
                            {t('common.refresh')}
                          </Button>
                        </div>
                      ) : (
                        <EmptyState
                          icon={History}
                          title={t('settings.account.noLoginActivityTitle')}
                          description={t('settings.account.noLoginActivityDescription')}
                          action={{
                            label: t('common.refresh'),
                            onClick: () => void refetchLoginHistory(),
                          }}
                          size="compact"
                        />
                      )}
                    </TableCell>
                  </TableRow>
                ) : (
                  loginHistoryData.entries.map((item) => {
                    const DeviceIcon = getDeviceIcon(item.device.kind);
                    return (
                      <TableRow key={item.id}>
                        <TableCell data-label={t('settings.accountPage.email')} className="whitespace-nowrap">
                          <bdi dir="ltr">{item.email}</bdi>
                        </TableCell>
                        <TableCell data-label={t('settings.accountPage.colDevice')}>
                          <div
                            className="flex items-center gap-2.5 min-w-[190px]"
                            title={item.userAgent || undefined}
                          >
                            <div className="h-8 w-8 rounded-lg bg-black/5 dark:bg-white/10 flex items-center justify-center shrink-0">
                              <DeviceIcon size={15} style={{ color: 'var(--dash-text-muted)' }} />
                            </div>
                            <div className="min-w-0">
                              <p
                                className="font-medium truncate"
                                style={{ color: 'var(--dash-text)' }}
                              >
                                {item.device.browser
                                  ? item.device.platform
                                    ? t('settings.accountPage.browserOnPlatform', {
                                        browser: item.device.browser,
                                        platform: item.device.platform,
                                      })
                                    : item.device.browser
                                  : t('settings.accountPage.unknownDevice')}
                              </p>
                              <p className="text-xs" style={{ color: 'var(--dash-text-dim)' }}>
                                {t(`settings.accountPage.deviceKind.${item.device.kind}`)}
                              </p>
                            </div>
                          </div>
                        </TableCell>
                        <TableCell
                          data-label={t('settings.accountPage.colMethod')}
                          className="whitespace-nowrap"
                          style={{ color: 'var(--dash-text-muted)' }}
                        >
                          {methodLabel(item.method)}
                        </TableCell>
                        <TableCell
                          data-label={t('settings.accountPage.colIpAddress')}
                          className="whitespace-nowrap"
                          style={{ color: 'var(--dash-text-muted)' }}
                        >
                          <bdi dir="ltr">{item.ip || '—'}</bdi>
                        </TableCell>
                        <TableCell data-label={t('settings.accountPage.colStatus')} className="whitespace-nowrap">
                          <span
                            className={`inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-xs font-medium ${
                              item.success
                                ? 'bg-emerald-500/15 text-emerald-600 dark:text-emerald-400'
                                : 'bg-red-500/15 text-red-600 dark:text-red-400'
                            }`}
                          >
                            {item.success ? <CheckCircle2 size={12} /> : <XCircle size={12} />}
                            {item.success
                              ? t('settings.accountPage.statusSuccessful', 'Successful')
                              : t('settings.accountPage.statusFailed', 'Failed')}
                          </span>
                        </TableCell>
                        <TableCell
                          data-label={t('settings.accountPage.colTime')}
                          className="text-gray-400 whitespace-nowrap"
                          title={exactTime(item.createdAt, i18n.language)}
                        >
                          {formatRelativeTime(item.createdAt, numberingLocale(i18n.language)) ||
                            '—'}
                        </TableCell>
                      </TableRow>
                    );
                  })
                )}
              </TableBody>
            </Table>

            {loginHistoryData.total > 0 && (
              <div className="flex flex-wrap items-center justify-between gap-3 border-t border-gray-100 pt-4 mt-4">
                <p className="text-xs text-gray-400">
                  {t('settings.accountPage.showingRange', {
                    from: (loginHistoryData.page - 1) * loginHistoryData.pageSize + 1,
                    to: Math.min(
                      loginHistoryData.page * loginHistoryData.pageSize,
                      loginHistoryData.total
                    ),
                    total: loginHistoryData.total,
                  })}
                </p>
                <div className="flex items-center gap-2">
                  <Button
                    variant="outline"
                    size="sm"
                    onClick={() => setLoginHistoryPage((page) => Math.max(1, page - 1))}
                    disabled={loginHistoryPage === 1 || isLoginHistoryFetching}
                  >
                    <ChevronLeft size={14} className="rtl:rotate-180" />
                    {t('common.pagination.previous', 'Previous')}
                  </Button>
                  <span className="text-xs text-gray-500 whitespace-nowrap">
                    {t('common.pagination.page', { page: loginHistoryData.page })}
                  </span>
                  <Button
                    variant="outline"
                    size="sm"
                    onClick={() => setLoginHistoryPage((page) => page + 1)}
                    disabled={!loginHistoryData.hasMore || isLoginHistoryFetching}
                  >
                    {t('common.pagination.next', 'Next')}
                    <ChevronRight size={14} className="rtl:rotate-180" />
                  </Button>
                </div>
              </div>
            )}
          </CardContent>
        </Card>
      </div>
    </>
  );
};

export default Account;
