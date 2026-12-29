import React, { useEffect, useState } from 'react';
import { Link } from '@tanstack/react-router';
import { toast } from 'sonner';
import { useTranslation } from 'react-i18next';
import { HelmetContainer } from '@voxire/components';
import { Settings as SettingsIcon } from 'lucide-react';
import { EmptyState } from '@voxire/ui';
import { INDUSTRIES } from '@voxire/config';
import { useHrSettings, useUpdateHrSettings } from '../../shared/hooks/useHrExtras';
import {
  Card,
  SectionHeader,
  Button,
  Label,
  Input,
  Select,
  Skeleton,
  useIsMobile,
} from '../../shared/components/ui';
import { HrSettings } from '../../shared/services/hrExtras';
import CompanyDirectorySetting from './CompanyDirectorySetting';

// The code is what gets stored; only the name is translated.
const SETTINGS_CURRENCIES = ['USD', 'EUR', 'GBP'] as const;

const Settings: React.FC = () => {
  const { t } = useTranslation('hrCommon');
  const isMobile = useIsMobile(900);
  const { data, isLoading, isError, refetch } = useHrSettings();
  const update = useUpdateHrSettings();

  const [form, setForm] = useState<HrSettings | null>(null);

  useEffect(() => {
    if (data && !form) setForm(data);
  }, [data, form]);

  // The directory switch must not depend on this card: when these
  // settings fail to load, the switch still has to be reachable.
  const renderGeneral = (): React.ReactNode => {
    if (isError && !form) {
      return (
        <div role="alert">
          <EmptyState
            icon={SettingsIcon}
            title={t('hrErrors.hrSettingsLoadFailed')}
            description={t('hrErrors.generic')}
            action={{ label: t('hrCommon.retry'), onClick: () => void refetch() }}
          />
        </div>
      );
    }

    if (isLoading || !form) {
      return <Skeleton height={280} />;
    }

    const save = () => {
      update.mutate(form, { onSuccess: () => toast.success(t('hrSetup.hrSettings.saved')) });
    };

    return (
      <Card>
        <div
          style={{ display: 'grid', gridTemplateColumns: isMobile ? '1fr' : '1fr 1fr', gap: 16 }}
        >
          <div>
            <Label guide="hr.settings.hours">{t('hrSetup.hrSettings.workWeekStart')}</Label>
            <Select
              value={form.workWeekStart}
              onChange={(e) =>
                setForm({ ...form, workWeekStart: e.target.value as HrSettings['workWeekStart'] })
              }
            >
              <option value="Monday">{t('hrSetup.hrSettings.monday')}</option>
              <option value="Sunday">{t('hrSetup.hrSettings.sunday')}</option>
            </Select>
          </div>
          <div>
            <Label>{t('hrSetup.hrSettings.weeklyHours')}</Label>
            <Input
              type="number"
              value={form.weeklyHours}
              onChange={(e) => setForm({ ...form, weeklyHours: Number(e.target.value) })}
            />
          </div>
          <div>
            <Label>{t('hrSetup.hrSettings.overtimeAfter')}</Label>
            <Input
              type="number"
              value={form.overtimeAfterHours}
              onChange={(e) => setForm({ ...form, overtimeAfterHours: Number(e.target.value) })}
            />
          </div>
          <div>
            <Label guide="hr.settings.pto">{t('hrSetup.hrSettings.ptoPolicy')}</Label>
            <Input
              type="number"
              value={form.ptoPolicyDays}
              onChange={(e) => setForm({ ...form, ptoPolicyDays: Number(e.target.value) })}
            />
          </div>
          <div>
            <Label guide="hr.settings.currency">{t('hrSetup.hrSettings.currency')}</Label>
            <Select
              value={form.currency}
              onChange={(e) =>
                setForm({ ...form, currency: e.target.value as HrSettings['currency'] })
              }
            >
              {SETTINGS_CURRENCIES.map((code) => (
                <option key={code} value={code}>
                  {code}, {t(`hrCommon.currencies.${code}`)}
                </option>
              ))}
            </Select>
          </div>
          <div>
            <Label>{t('hrSetup.hrSettings.industry')}</Label>
            <Select
              value={form.industry ?? ''}
              onChange={(e) => setForm({ ...form, industry: e.target.value })}
            >
              <option value="">-</option>
              {INDUSTRIES.map((i) => (
                <option key={i.value} value={i.value}>
                  {i.label}
                </option>
              ))}
            </Select>
          </div>
        </div>
        <div style={{ display: 'flex', justifyContent: 'flex-end', marginTop: 18 }}>
          <Button variant="primary" onClick={save}>
            {t('hrSetup.hrSettings.save')}
          </Button>
        </div>
      </Card>
    );
  };

  return (
    <>
      <HelmetContainer title={t('hrSetup.hrSettings.metaTitle')} />
      <div style={{ display: 'flex', flexDirection: 'column', gap: 20, maxWidth: 720 }}>
        <SectionHeader
          guide="hr.settings"
          title={t('hrSetup.hrSettings.pageTitle')}
          subtitle={t('hrSetup.hrSettings.subtitle')}
        />
        {renderGeneral()}
        <CompanyDirectorySetting />
        <Card>
          <div
            style={{
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              gap: 16,
              flexWrap: 'wrap',
            }}
          >
            <div style={{ flex: 1, minWidth: 200 }}>
              <div style={{ fontWeight: 600, color: 'var(--hr-text)' }}>
                {t('hrSetup.hrSettings.leavePoliciesTitle')}
              </div>
              <p style={{ marginTop: 4, fontSize: 12, color: 'var(--hr-text-muted)' }}>
                {t('hrSetup.hrSettings.leavePoliciesDescription')}
              </p>
            </div>
            <Link to="/settings/hr/leave-policy" style={{ textDecoration: 'none' }}>
              <Button variant="secondary">{t('hrSetup.hrSettings.manageLeavePolicies')}</Button>
            </Link>
          </div>
        </Card>
      </div>
    </>
  );
};

export default Settings;
