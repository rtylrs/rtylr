import React, { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { HelmetContainer } from '@voxire/components';
import { canEffectiveAccess } from '@voxire/permissions';
import { Loader2 } from 'lucide-react';
import { PageHeader } from '../../../../../shared/components/dash/PageHeader';
import {
  Button,
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from '../../../../../shared/components/ui';
import {
  useRegisterTypes,
  useSetRegisterTypes,
} from '../../../../../shared/hooks/queries/useRegisterTypes';
import { useUserStore } from '../../../../../shared/stores/userStore';
import { TILL_GROUPS, TILL_TYPES, sameSelection, withType } from './registerTypeList';

/** Who may change the selection: the business settings permission, as the API checks. */
export const MANAGE_PERMISSION = 'hub:business:settings:manage';
const VIEW_PERMISSION = 'hub:business:settings:view';

const TOUCH = 'min-h-11';
const DIM = { color: 'var(--dash-text-dim)' };

const RegisterTypes: React.FC = () => {
  const { t } = useTranslation();
  const access = useUserStore((state) => state.user?.effectiveAccess);
  const canManage = canEffectiveAccess(access, MANAGE_PERMISSION);
  const canView = canManage || canEffectiveAccess(access, VIEW_PERMISSION);
  const businessId = access?.businessId;

  return (
    <>
      <HelmetContainer title={`${t('common.nav.registerTypes')} · rtylr`} />
      <div className="portal-management-page space-y-6">
        <PageHeader
          title={t('common.nav.registerTypes')}
          description={t('settings.registerTypes.description')}
        />
        {businessId && canView ? (
          <SelectionCard
            key={`${businessId}:${canManage}`}
            businessId={businessId}
            canManage={canManage}
          />
        ) : (
          <p className="text-sm" style={DIM}>
            {t('settings.registerTypes.noAccess')}
          </p>
        )}
      </div>
    </>
  );
};

interface SelectionCardProps {
  businessId: string;
  canManage: boolean;
}

const SelectionCard: React.FC<SelectionCardProps> = ({ businessId, canManage }) => {
  const { t } = useTranslation();
  const selection = useRegisterTypes(businessId);
  const save = useSetRegisterTypes(businessId);
  const [draft, setDraft] = useState<string[] | null>(null);

  const header = (
    <CardHeader>
      <CardTitle>{t('settings.registerTypes.title')}</CardTitle>
      <CardDescription>{t('settings.registerTypes.cardDescription')}</CardDescription>
    </CardHeader>
  );

  if (selection.isPending) {
    return (
      <Card>
        {header}
        <CardContent>
          <div className="flex items-center justify-center py-8" role="status">
            <Loader2 size={20} className="animate-spin" aria-hidden />
            <span className="sr-only">{t('settings.registerTypes.loading')}</span>
          </div>
        </CardContent>
      </Card>
    );
  }

  if (selection.isError) {
    return (
      <Card>
        {header}
        <CardContent>
          <p role="alert">{t('settings.registerTypes.loadFailed')}</p>
          <Button
            variant="outline"
            className={`mt-4 ${TOUCH}`}
            onClick={() => void selection.refetch()}
          >
            {t('settings.registerTypes.retry')}
          </Button>
        </CardContent>
      </Card>
    );
  }

  const saved = selection.data;
  const enabled = draft ?? saved;
  const changed = draft !== null && !sameSelection(draft, saved);
  const saving = save.isPending;
  const noneOn = TILL_TYPES.every((type) => !enabled.includes(type.id));

  const edit = (id: string, on: boolean): void => {
    save.reset();
    const next = withType(enabled, id, on);
    setDraft(sameSelection(next, saved) ? null : next);
  };

  const submit = (event: React.FormEvent): void => {
    event.preventDefault();
    if (!draft || !changed || saving) return;
    save.mutate(draft, { onSuccess: () => setDraft(null) });
  };

  return (
    <Card>
      {header}
      <CardContent>
        <form className="space-y-5" onSubmit={submit}>
          {!canManage ? (
            <p className="text-sm" style={DIM}>
              {t('settings.registerTypes.readOnly')}
            </p>
          ) : null}
          {TILL_GROUPS.map((group) => (
            <fieldset key={group} className="space-y-1">
              <legend className="text-xs font-semibold uppercase" style={DIM}>
                {t(`settings.registerTypes.groups.${group}`)}
              </legend>
              <ul className="divide-y divide-[var(--dash-border)]">
                {TILL_TYPES.filter((type) => type.group === group).map((type) => {
                  const inputId = `register-type-${type.id}`;
                  const nameId = `${inputId}-name`;
                  const hintId = `${inputId}-hint`;
                  return (
                    <li key={type.id}>
                      <label
                        htmlFor={inputId}
                        className="flex min-h-11 cursor-pointer items-start gap-3 py-3"
                      >
                        <input
                          id={inputId}
                          type="checkbox"
                          role="switch"
                          className="mt-0.5 h-5 w-5 shrink-0 accent-[var(--dash-text)]"
                          checked={enabled.includes(type.id)}
                          disabled={!canManage || saving}
                          aria-labelledby={nameId}
                          aria-describedby={hintId}
                          onChange={(event) => edit(type.id, event.target.checked)}
                        />
                        <span className="min-w-0">
                          <span id={nameId} className="block text-sm font-medium">
                            {t(`settings.registerTypes.types.${type.id}.label`)}
                          </span>
                          <span id={hintId} className="block text-xs" style={DIM}>
                            {t(`settings.registerTypes.types.${type.id}.hint`)}
                          </span>
                        </span>
                      </label>
                    </li>
                  );
                })}
              </ul>
            </fieldset>
          ))}

          {noneOn ? (
            <p className="text-sm" style={DIM}>
              {t('settings.registerTypes.noneOn')}
            </p>
          ) : null}

          {canManage ? (
            <div className="flex flex-wrap gap-2">
              <Button type="submit" className={TOUCH} disabled={!changed || saving}>
                {saving ? <Loader2 className="animate-spin" aria-hidden /> : null}
                {t('settings.registerTypes.save')}
              </Button>
              <Button
                type="button"
                variant="ghost"
                className={TOUCH}
                disabled={!changed || saving}
                onClick={() => {
                  save.reset();
                  setDraft(null);
                }}
              >
                {t('settings.registerTypes.discard')}
              </Button>
            </div>
          ) : null}
          {save.isError ? (
            <p role="alert" className="text-sm text-destructive">
              {t('settings.registerTypes.saveFailed')}
            </p>
          ) : null}
          {save.isSuccess ? (
            <p role="status" className="text-sm">
              {t('settings.registerTypes.saved')}
            </p>
          ) : null}
        </form>
      </CardContent>
    </Card>
  );
};

export default RegisterTypes;
