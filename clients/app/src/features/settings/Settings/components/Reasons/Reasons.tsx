import React, { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { HelmetContainer } from '@voxire/components';
import { canEffectiveAccess } from '@voxire/permissions';
import { ArrowDown, ArrowUp, Loader2, Plus, RotateCcw, X } from 'lucide-react';
import { PageHeader } from '../../../../../shared/components/dash/PageHeader';
import {
  Button,
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
  Input,
  Label,
} from '../../../../../shared/components/ui';
import {
  isReasonListConflict,
  useReasonList,
  useSaveReasonList,
} from '../../../../../shared/hooks/queries/useReasonLists';
import { useUserStore } from '../../../../../shared/stores/userStore';
import {
  REASON_KINDS,
  addBuiltIn,
  addOwn,
  addProblem,
  fromList,
  move,
  removeAt,
  removedBuiltIns,
  sameReasons,
  toSave,
  type AddProblem,
  type EditableReason,
  type ReasonKind,
} from './reasonList';

/** Who may change the reason lists: the business settings permission, as for currencies. */
export const MANAGE_PERMISSION = 'hub:business:settings:manage';

const TOUCH = 'min-h-11 min-w-11';
const FIELD = 'h-11 text-base sm:text-sm';

const Reasons: React.FC = () => {
  const { t } = useTranslation();
  const access = useUserStore((state) => state.user?.effectiveAccess);
  const canManage = canEffectiveAccess(access, MANAGE_PERMISSION);

  return (
    <>
      <HelmetContainer title={`${t('common.nav.reasons')} · rtylr`} />
      <div className="portal-management-page space-y-6">
        <PageHeader
          title={t('common.nav.reasons')}
          description={t('settings.reasons.description')}
        />
        {!canManage ? (
          <p className="text-sm" style={{ color: 'var(--dash-text-dim)' }}>
            {t('settings.reasons.readOnly')}
          </p>
        ) : null}
        {REASON_KINDS.map((kind) => (
          <ReasonListCard key={kind} kind={kind} canManage={canManage} />
        ))}
      </div>
    </>
  );
};

/** An unsaved edit and the version it started from, which is the one it may replace. */
interface Draft {
  baseVersion: number;
  reasons: EditableReason[];
}

interface ReasonListCardProps {
  kind: ReasonKind;
  canManage: boolean;
}

const ReasonListCard: React.FC<ReasonListCardProps> = ({ kind, canManage }) => {
  const { t } = useTranslation();
  const list = useReasonList(kind);
  const save = useSaveReasonList();
  const [draft, setDraft] = useState<Draft | null>(null);
  const [text, setText] = useState('');
  const [problem, setProblem] = useState<AddProblem | null>(null);

  const titleId = `reasons-${kind}-title`;
  const inputId = `reasons-${kind}-add`;
  const problemId = `reasons-${kind}-problem`;

  const nameOf = (reason: EditableReason): string =>
    reason.kind === 'own'
      ? reason.label
      : t(`settings.reasons.builtIn.${kind}.${reason.code}`, { defaultValue: reason.code });

  if (list.isLoading) {
    return (
      <Card role="region" aria-labelledby={titleId}>
        <CardHeader>
          <CardTitle id={titleId}>{t(`settings.reasons.kinds.${kind}.title`)}</CardTitle>
        </CardHeader>
        <CardContent>
          <div className="flex items-center justify-center py-8" role="status">
            <Loader2 size={20} className="animate-spin" aria-hidden />
            <span className="sr-only">{t('settings.reasons.loading')}</span>
          </div>
        </CardContent>
      </Card>
    );
  }

  if (list.isError || !list.data) {
    return (
      <Card role="region" aria-labelledby={titleId}>
        <CardHeader>
          <CardTitle id={titleId}>{t(`settings.reasons.kinds.${kind}.title`)}</CardTitle>
        </CardHeader>
        <CardContent>
          <p role="alert">{t('settings.reasons.loadFailed')}</p>
          <Button variant="outline" className={`mt-4 ${TOUCH}`} onClick={() => void list.refetch()}>
            {t('settings.reasons.retry')}
          </Button>
        </CardContent>
      </Card>
    );
  }

  const saved = fromList(list.data);
  const version = list.data.version ?? 0;
  const reasons = draft?.reasons ?? saved;
  const changed = draft !== null && !sameReasons(draft.reasons, saved);
  const saving = save.isPending;
  const putBack = removedBuiltIns(reasons, list.data.builtIn ?? []);

  const edit = (next: EditableReason[]): void =>
    setDraft(
      sameReasons(next, saved)
        ? null
        : { baseVersion: draft?.baseVersion ?? version, reasons: next }
    );

  const submitAdd = (event: React.FormEvent): void => {
    event.preventDefault();
    const found = addProblem(reasons, text);
    setProblem(found);
    if (found) return;
    edit(addOwn(reasons, text));
    setText('');
  };

  const submitSave = (): void => {
    if (!draft) return;
    save.mutate(
      { kind, baseVersion: draft.baseVersion, reasons: toSave(draft.reasons) },
      {
        onSuccess: () => setDraft(null),
        onError: (error) => {
          if (isReasonListConflict(error)) setDraft(null);
        },
      }
    );
  };

  return (
    <Card role="region" aria-labelledby={titleId}>
      <CardHeader>
        <CardTitle id={titleId}>{t(`settings.reasons.kinds.${kind}.title`)}</CardTitle>
        <CardDescription>{t(`settings.reasons.kinds.${kind}.description`)}</CardDescription>
      </CardHeader>
      <CardContent className="space-y-4">
        <ol className="divide-y divide-[var(--dash-border)]">
          {reasons.map((reason, index) => {
            const name = nameOf(reason);
            return (
              <li key={`${reason.kind}:${name}`} className="flex items-center gap-2 py-2">
                <span className="min-w-0 flex-1 break-words text-sm">{name}</span>
                {canManage ? (
                  <span className="flex shrink-0 items-center">
                    <Button
                      variant="ghost"
                      size="sm"
                      className={TOUCH}
                      aria-label={t('settings.reasons.moveUp', { reason: name })}
                      disabled={saving || index === 0}
                      onClick={() => edit(move(reasons, index, -1))}
                    >
                      <ArrowUp aria-hidden />
                    </Button>
                    <Button
                      variant="ghost"
                      size="sm"
                      className={TOUCH}
                      aria-label={t('settings.reasons.moveDown', { reason: name })}
                      disabled={saving || index === reasons.length - 1}
                      onClick={() => edit(move(reasons, index, 1))}
                    >
                      <ArrowDown aria-hidden />
                    </Button>
                    <Button
                      variant="ghost"
                      size="sm"
                      className={TOUCH}
                      aria-label={t('settings.reasons.remove', { reason: name })}
                      disabled={saving}
                      onClick={() => edit(removeAt(reasons, index))}
                    >
                      <X aria-hidden />
                    </Button>
                  </span>
                ) : null}
              </li>
            );
          })}
          <li className="py-2">
            <span className="block text-sm">{t('settings.reasons.other')}</span>
            <span className="block text-xs" style={{ color: 'var(--dash-text-dim)' }}>
              {t('settings.reasons.otherHint')}
            </span>
          </li>
        </ol>

        {canManage ? (
          <>
            <form
              className="flex flex-col gap-2 sm:flex-row sm:items-end"
              onSubmit={submitAdd}
              noValidate
            >
              <div className="flex-1 space-y-1">
                <Label htmlFor={inputId}>{t('settings.reasons.addLabel')}</Label>
                <Input
                  id={inputId}
                  className={FIELD}
                  value={text}
                  placeholder={t('settings.reasons.addPlaceholder')}
                  aria-invalid={problem !== null}
                  aria-describedby={problem ? problemId : undefined}
                  onChange={(event) => {
                    setText(event.target.value);
                    setProblem(null);
                  }}
                />
              </div>
              <Button type="submit" className={TOUCH} disabled={saving}>
                <Plus aria-hidden />
                {t('settings.reasons.add')}
              </Button>
            </form>
            {problem ? (
              <p id={problemId} role="alert" className="text-sm text-destructive">
                {t(`settings.reasons.problems.${problem}`)}
              </p>
            ) : null}

            {putBack.length > 0 ? (
              <div className="space-y-2">
                <p className="text-sm font-medium">{t('settings.reasons.putBack')}</p>
                <div className="flex flex-wrap gap-2">
                  {putBack.map((code) => {
                    const name = nameOf({ kind: 'builtIn', code });
                    return (
                      <Button
                        key={code}
                        variant="outline"
                        size="sm"
                        className={TOUCH}
                        aria-label={t('settings.reasons.putBackReason', { reason: name })}
                        disabled={saving}
                        onClick={() => edit(addBuiltIn(reasons, code))}
                      >
                        <RotateCcw aria-hidden />
                        {name}
                      </Button>
                    );
                  })}
                </div>
              </div>
            ) : null}

            <div className="flex flex-wrap gap-2">
              <Button className={TOUCH} disabled={!changed || saving} onClick={submitSave}>
                {saving ? <Loader2 className="animate-spin" aria-hidden /> : null}
                {t('settings.reasons.save')}
              </Button>
              <Button
                variant="ghost"
                className={TOUCH}
                disabled={!changed || saving}
                onClick={() => {
                  setDraft(null);
                  setProblem(null);
                }}
              >
                {t('settings.reasons.discard')}
              </Button>
            </div>
          </>
        ) : null}
      </CardContent>
    </Card>
  );
};

export default Reasons;
