import { GuideBeside } from '../../../../shared/components/GuideBeside';
import React, { useEffect, useId, useMemo, useRef, useState } from 'react';
import { flushSync } from 'react-dom';
import { useTranslation } from 'react-i18next';
import { HelmetContainer } from '@voxire/components';
import { useNavigate } from '@tanstack/react-router';
import { motion } from 'motion/react';
import { toast } from 'sonner';
import { EmptyState } from '@voxire/ui';
import {
  Users,
  Star,
  AlertTriangle,
  Clock,
  TrendingUp,
  Plus,
  ChevronRight,
  X,
  Trash2,
} from 'lucide-react';
import {
  useListSegments,
  useDeleteSegment,
  useCreateSegment,
} from '../../shared/hooks/queries/useSegments';
import { Button, ConfirmModal, Modal } from '../../shared/components/ui';
import { canCrmPermission } from '../../shared/lib/crmPermissions';
import { hasQueryFailed } from '../../../../shared/lib/queryFailureUtils';
import {
  getSegmentRuleOperators,
  SEGMENT_OPERATOR_LABEL_KEYS,
  SEGMENT_RULE_FIELDS,
  SEGMENT_RULE_VALUES,
  serializeSegmentRule,
  type SegmentRule,
} from '../../shared/lib/segmentRules';

const ACCENT = 'var(--crm-accent)';

interface Segment {
  id: string;
  name: string;
  description: string;
  customerCount: number;
  icon: React.ComponentType<{ size?: number; style?: React.CSSProperties }>;
  color: string;
  rules: string[];
  trend: string;
  trendUp: boolean;
}

/** A field of the dialog that has to be filled in: it says so, and says it again when it was not. */
function RequiredField({
  id,
  label,
  error,
  children,
}: {
  id: string;
  label: string;
  error?: string;
  children: React.ReactNode;
}) {
  const { t } = useTranslation();
  return (
    <div>
      <div className="mb-1.5 flex items-baseline justify-between gap-2">
        <label
          htmlFor={id}
          style={{
            fontSize: '11px',
            fontWeight: 600,
            color: 'var(--hub-text-muted)',
            textTransform: 'uppercase',
            letterSpacing: '0.05em',
          }}
        >
          {label}
        </label>
        <span style={{ fontSize: '11px', color: 'var(--hub-text-muted)' }}>
          {t('crm.segmentBuilder.required')}
        </span>
      </div>
      {children}
      {error && (
        <p id={`${id}-error`} role="alert" className="mt-1.5 text-[13px] text-destructive">
          {error}
        </p>
      )}
    </div>
  );
}

function RuleBuilder({ onClose }: { onClose: () => void }) {
  const { t } = useTranslation();
  // Held here, not by the page: an answer that comes after this dialog closed must not reach the next one.
  const createSegment = useCreateSegment();
  // `isPending` is a render late, which lets the second click of a double click through.
  const isCreating = useRef(false);
  const [rules, setRules] = useState<SegmentRule[]>([
    { id: 1, field: 'totalSpent', operator: '>', value: '500' },
  ]);
  const [segmentName, setSegmentName] = useState('');
  const [description, setDescription] = useState('');
  const [showMissing, setShowMissing] = useState(false);
  const nameId = useId();
  const descriptionId = useId();
  const nameRef = useRef<HTMLInputElement>(null);
  const descriptionRef = useRef<HTMLTextAreaElement>(null);
  const nameMissing = showMissing && !segmentName.trim();
  const descriptionMissing = showMissing && !description.trim();

  const create = () => {
    if (isCreating.current) return;
    isCreating.current = true;
    createSegment.mutate(
      { name: segmentName, description, rules: rules.map(serializeSegmentRule) },
      {
        onSuccess: () => {
          toast.success(t('crm.segments.created'));
          onClose();
        },
        onError: () => {
          toast.error(t('crm.segments.createFailed'));
        },
        onSettled: () => {
          isCreating.current = false;
        },
      }
    );
  };

  const save = () => {
    const firstMissing = !segmentName.trim()
      ? nameRef.current
      : !description.trim()
        ? descriptionRef.current
        : null;
    if (!firstMissing) {
      create();
      return;
    }
    // The message is on the page before the focus arrives, so it is read with the field.
    flushSync(() => setShowMissing(true));
    firstMissing.focus();
    document.getElementById(`${firstMissing.id}-error`)?.scrollIntoView({ block: 'nearest' });
  };

  const addRule = () => {
    setRules((prev) => [...prev, { id: Date.now(), field: 'tier', operator: '=', value: 'Gold' }]);
  };

  const removeRule = (id: number) => setRules((prev) => prev.filter((r) => r.id !== id));

  const updateRule = (id: number, key: 'field' | 'operator' | 'value', val: string) => {
    setRules((prev) =>
      prev.map((r) => {
        if (r.id !== id) return r;
        if (key === 'field') {
          const nextField = SEGMENT_RULE_FIELDS.find((field) => field === val);
          if (!nextField) return r;
          const nextOperators = getSegmentRuleOperators(nextField);
          return {
            ...r,
            field: nextField,
            operator: nextOperators[0],
            value: SEGMENT_RULE_VALUES[nextField][0],
          };
        }
        return { ...r, [key]: val } as SegmentRule;
      })
    );
  };

  const selectStyle: React.CSSProperties = {
    padding: '0 10px',
    borderRadius: '7px',
    border: '1px solid var(--hub-border)',
    background: 'var(--hub-input-bg)',
    color: 'var(--hub-text)',
    cursor: 'pointer',
    outline: 'none',
  };
  const textStyle: React.CSSProperties = {
    width: '100%',
    borderRadius: '8px',
    border: '1px solid var(--hub-border)',
    background: 'var(--hub-input-bg)',
    color: 'var(--hub-text)',
    outline: 'none',
    boxSizing: 'border-box',
  };
  const textSize = "text-left text-[16px] sm:text-[13px] [[dir='rtl']_&]:text-right";
  const selectSize = 'h-11 text-[16px] sm:h-8 sm:text-[12px]';

  return (
    <Modal
      guide="crm.segments.quick"
      guideEnabled={canCrmPermission('crm:segments:manage')}
      open
      onClose={onClose}
      title={t('crm.segmentBuilder.title')}
      footer={
        <>
          <Button variant="outline" onClick={onClose}>
            {t('crmCommon.cancel')}
          </Button>
          <Button
            onClick={save}
            // Not `disabled`, which would drop the focus.
            aria-disabled={createSegment.isPending}
            aria-busy={createSegment.isPending}
            style={createSegment.isPending ? { opacity: 0.6, cursor: 'progress' } : undefined}
          >
            {createSegment.isPending
              ? t('crm.segmentBuilder.creating')
              : t('crm.segmentBuilder.createSegment')}
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-5">
        <RequiredField
          id={nameId}
          label={t('crm.segmentBuilder.nameLabel')}
          error={nameMissing ? t('crm.segmentBuilder.nameMissing') : undefined}
        >
          <input
            ref={nameRef}
            id={nameId}
            dir="auto"
            aria-required
            aria-invalid={nameMissing}
            aria-describedby={nameMissing ? `${nameId}-error` : undefined}
            className={`${textSize} h-11 sm:h-9`}
            value={segmentName}
            onChange={(e) => setSegmentName(e.target.value)}
            placeholder="e.g. High-Value Silver Members"
            style={{ ...textStyle, padding: '0 12px' }}
          />
        </RequiredField>

        <RequiredField
          id={descriptionId}
          label={t('crm.campaigns.descriptionLabel')}
          error={descriptionMissing ? t('crm.segmentBuilder.descriptionMissing') : undefined}
        >
          <textarea
            ref={descriptionRef}
            id={descriptionId}
            // An empty field has no direction of its own, so its placeholder keeps the page's.
            dir={description ? 'auto' : undefined}
            aria-required
            aria-invalid={descriptionMissing}
            aria-describedby={descriptionMissing ? `${descriptionId}-error` : undefined}
            rows={2}
            className={`${textSize} block`}
            value={description}
            onChange={(e) => setDescription(e.target.value)}
            placeholder={t('crm.segmentBuilder.descriptionPlaceholder')}
            style={{
              ...textStyle,
              padding: '10px 12px',
              fontFamily: 'inherit',
              resize: 'vertical',
            }}
          />
        </RequiredField>

        {/* Rules */}
        <div>
          <p
            style={{
              fontSize: '11px',
              fontWeight: 600,
              color: 'var(--hub-text-muted)',
              margin: '0 0 8px',
              textTransform: 'uppercase',
              letterSpacing: '0.05em',
            }}
          >
            {t('crm.segmentBuilder.allRules')}
          </p>
          <div className="crm-rule-selects flex flex-col gap-3 sm:gap-2">
            {rules.map((rule, i) => (
              <div key={rule.id} className="flex flex-wrap items-center gap-2 sm:flex-nowrap">
                {i > 0 && (
                  <span
                    className="w-full shrink-0 sm:w-7"
                    style={{ fontSize: '11px', fontWeight: 600, color: ACCENT }}
                  >
                    {t('crm.segmentBuilder.and')}
                  </span>
                )}
                {i === 0 && <div className="hidden w-7 shrink-0 sm:block" />}
                <select
                  className={`${selectSize} w-full sm:w-auto`}
                  style={selectStyle}
                  value={rule.field}
                  onChange={(e) => updateRule(rule.id, 'field', e.target.value)}
                >
                  {SEGMENT_RULE_FIELDS.map((field) => (
                    <option key={field} value={field}>
                      {t(`crm.segmentFields.${field}`)}
                    </option>
                  ))}
                </select>
                <select
                  className={`${selectSize} w-full sm:w-auto`}
                  style={selectStyle}
                  value={rule.operator}
                  onChange={(e) => updateRule(rule.id, 'operator', e.target.value)}
                >
                  {getSegmentRuleOperators(rule.field).map((op) => (
                    <option key={op} value={op}>
                      {t(SEGMENT_OPERATOR_LABEL_KEYS[op])}
                    </option>
                  ))}
                </select>
                <select
                  className={`${selectSize} min-w-0 flex-1 sm:flex-initial`}
                  style={selectStyle}
                  value={rule.value}
                  onChange={(e) => updateRule(rule.id, 'value', e.target.value)}
                >
                  {SEGMENT_RULE_VALUES[rule.field].map((v) => (
                    <option key={v}>{v}</option>
                  ))}
                </select>
                {rules.length > 1 && (
                  <button
                    type="button"
                    aria-label={t('crm.segments.removeRule')}
                    onClick={() => removeRule(rule.id)}
                    className="grid h-11 w-11 shrink-0 place-items-center sm:h-auto sm:w-auto sm:p-1"
                    style={{
                      background: 'none',
                      border: 'none',
                      cursor: 'pointer',
                      color: 'var(--hub-text-dim)',
                    }}
                  >
                    <X size={13} />
                  </button>
                )}
              </div>
            ))}
          </div>
          <button
            aria-label={t('crm.segmentBuilder.addRule')}
            type="button"
            onClick={addRule}
            className="min-h-11 sm:min-h-0"
            style={{
              display: 'flex',
              alignItems: 'center',
              gap: '5px',
              marginTop: '10px',
              padding: '6px 10px',
              borderRadius: '7px',
              fontSize: '12px',
              fontWeight: 500,
              background: 'transparent',
              border: '1px dashed var(--hub-border)',
              color: 'var(--hub-text-muted)',
              cursor: 'pointer',
            }}
          >
            <Plus size={12} />
            {t('crm.segmentBuilder.addRule')}
          </button>
        </div>
      </div>
    </Modal>
  );
}

function SegmentCard({
  segment,
  index,
  onClick,
  onDelete,
  deletePending,
  canDelete,
}: {
  segment: Segment;
  index: number;
  onClick?: () => void;
  onDelete: () => void;
  deletePending: boolean;
  canDelete: boolean;
}) {
  const { t } = useTranslation();
  const Icon = segment.icon;
  return (
    <motion.div
      initial={{ opacity: 0, y: 10 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ delay: index * 0.06, duration: 0.2 }}
      onClick={onClick}
      style={{
        background: 'var(--hub-card)',
        border: '1px solid var(--hub-border)',
        borderRadius: '12px',
        padding: '20px',
        display: 'flex',
        flexDirection: 'column',
        gap: '14px',
        cursor: onClick ? 'pointer' : 'default',
      }}
    >
      {/* Header */}
      <div className="flex items-start justify-between gap-2">
        <div className="flex min-w-0 items-center gap-2.5">
          <div
            style={{
              width: '36px',
              height: '36px',
              borderRadius: '10px',
              background: `${segment.color}15`,
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'center',
              flexShrink: 0,
            }}
          >
            <Icon size={17} style={{ color: segment.color }} />
          </div>
          <div className="min-w-0">
            <div
              className="wrap-anywhere"
              style={{ fontSize: '14px', fontWeight: 600, color: 'var(--hub-text)' }}
            >
              <span dir="auto">{segment.name}</span>
            </div>
            <div style={{ fontSize: '11px', color: segment.trendUp ? '#10b981' : '#ef4444' }}>
              {segment.trend}
            </div>
          </div>
        </div>
        <div className="text-end">
          <div style={{ fontSize: '22px', fontWeight: 700, color: 'var(--hub-text)' }}>
            {segment.customerCount.toLocaleString()}
          </div>
          <div style={{ fontSize: '11px', color: 'var(--hub-text-muted)' }}>customers</div>
        </div>
      </div>

      {/* Description */}
      <p style={{ fontSize: '12px', color: 'var(--hub-text-muted)', lineHeight: 1.5, margin: 0 }}>
        <span dir="auto">{segment.description}</span>
      </p>

      {/* Rules preview */}
      <div style={{ display: 'flex', flexDirection: 'column', gap: '4px' }}>
        {segment.rules.map((rule) => (
          <div
            key={rule}
            style={{
              display: 'flex',
              alignItems: 'center',
              gap: '6px',
              padding: '5px 10px',
              borderRadius: '6px',
              background: 'var(--hub-hover)',
              border: '1px solid var(--hub-border)',
            }}
          >
            <span
              style={{
                width: '4px',
                height: '4px',
                borderRadius: '50%',
                background: segment.color,
                flexShrink: 0,
              }}
            />
            <span dir="ltr" style={{ fontSize: '11px', color: 'var(--hub-text-muted)' }}>
              {rule}
            </span>
          </div>
        ))}
      </div>

      {/* Actions */}
      <div style={{ display: 'flex', gap: '6px' }} onClick={(e) => e.stopPropagation()}>
        <button
          type="button"
          onClick={(e) => {
            e.stopPropagation();
            onClick?.();
          }}
          className="min-h-11 sm:min-h-0"
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            flex: 1,
            padding: '8px 12px',
            borderRadius: '8px',
            fontSize: '12px',
            fontWeight: 600,
            background: `${segment.color}10`,
            color: segment.color,
            border: `1px solid ${segment.color}25`,
            cursor: 'pointer',
            transition: 'background 0.15s',
          }}
          onMouseEnter={(e) => {
            (e.currentTarget as HTMLElement).style.background = `${segment.color}20`;
          }}
          onMouseLeave={(e) => {
            (e.currentTarget as HTMLElement).style.background = `${segment.color}10`;
          }}
        >
          <span>{t('crm.actions.viewCustomers')}</span>
          <ChevronRight size={13} />
        </button>
        {canDelete && (
          <button
            type="button"
            onClick={(e) => {
              e.stopPropagation();
              onDelete();
            }}
            disabled={deletePending}
            aria-label={t('crm.segments.deleteSegment')}
            className="min-w-11 justify-center sm:min-w-0"
            style={{
              padding: '6px 10px',
              borderRadius: '8px',
              background: 'rgba(239,68,68,0.08)',
              border: '1px solid rgba(239,68,68,0.25)',
              color: '#ef4444',
              cursor: deletePending ? 'not-allowed' : 'pointer',
              opacity: deletePending ? 0.6 : 1,
              display: 'flex',
              alignItems: 'center',
            }}
          >
            <Trash2 size={12} />
          </button>
        )}
      </div>
    </motion.div>
  );
}

const iconMap: Record<string, React.ComponentType<{ size?: number }>> = {
  Star,
  Users,
  AlertTriangle,
  Clock,
  TrendingUp,
};

const Segments: React.FC = () => {
  const { t } = useTranslation();
  const navigate = useNavigate();
  // Segment deletion has no dedicated resource; `crm:segments` is the operator-tier
  // resource that already covers this asset, consistent with customer deletion being
  // gated at operator-tier (`crm:customers:manage`) rather than walled off to admin.
  const canDeleteSegment = canCrmPermission('crm:segments:manage');
  const segmentsQuery = useListSegments();
  const segmentsLoadFailed = hasQueryFailed(segmentsQuery);
  const segmentsLoading = segmentsQuery.isPending && !segmentsLoadFailed;
  const { data: fetchedSegments } = segmentsQuery;
  const removeSegment = useDeleteSegment();
  const [builderOpen, setBuilderOpen] = useState(false);
  const newSegmentRef = useRef<HTMLButtonElement>(null);
  const builderWasOpen = useRef(false);
  // The dialog has no trigger of its own to give the focus back to.
  useEffect(() => {
    if (builderWasOpen.current && !builderOpen) newSegmentRef.current?.focus();
    builderWasOpen.current = builderOpen;
  }, [builderOpen]);
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);
  const segments: Segment[] = useMemo(() => {
    if (!fetchedSegments) return [];
    return fetchedSegments.map((s) => ({
      ...s,
      icon: iconMap[s.icon ?? ''] ?? Users,
    }));
  }, [fetchedSegments]);

  const handleDelete = (id: string): void => {
    removeSegment.mutate(id, {
      onSuccess: () => {
        toast.success(t('crm.segments.deleted'));
        setConfirmDeleteId(null);
      },
      onError: () => {
        toast.error(t('crm.segments.deleteFailed'));
        setConfirmDeleteId(null);
      },
    });
  };

  const deleteTarget = segments.find((s) => s.id === confirmDeleteId);

  return (
    <>
      <HelmetContainer title={`${t('crm.segments.pageTitle')} · rtylr`} />
      <div style={{ display: 'flex', flexDirection: 'column', gap: '20px', maxWidth: '1280px' }}>
        {/* Header */}
        <div className="flex flex-col items-start gap-3 sm:flex-row sm:items-center sm:justify-between">
          <div>
            <GuideBeside guide="crm.segments" className="gap-4 pe-5 min-h-11">
              <h2
                style={{ fontSize: '18px', fontWeight: 700, color: 'var(--hub-text)', margin: 0 }}
              >
                {t('crm.segments.pageTitle')}
              </h2>
            </GuideBeside>
            <p style={{ fontSize: '13px', color: 'var(--hub-text-muted)', margin: '2px 0 0' }}>
              {segmentsLoadFailed
                ? t('crmErrors.refreshAndTryAgain')
                : segmentsLoading
                  ? t('crmCommon.loading')
                  : `${t('crm.segments.activeCount', { count: segments.length })} · ${t(
                      'crm.segments.customersTotal',
                      { count: segments.reduce((sum, s) => sum + s.customerCount, 0) }
                    )}`}
            </p>
          </div>
          <button
            type="button"
            ref={newSegmentRef}
            onClick={() => setBuilderOpen(true)}
            className="min-h-11 whitespace-nowrap sm:min-h-0"
            style={{
              display: 'flex',
              alignItems: 'center',
              gap: '6px',
              padding: '8px 16px',
              borderRadius: '8px',
              fontSize: '13px',
              fontWeight: 600,
              background: 'var(--crm-action)',
              color: 'var(--crm-on-action)',
              border: 'none',
              cursor: 'pointer',
            }}
          >
            <Plus size={15} />
            {t('crmNav.newSegment')}
          </button>
        </div>

        {/* Segment grid */}
        {segmentsLoading ? (
          <p role="status" style={{ color: 'var(--hub-text-muted)' }}>
            {t('crmCommon.loading')}
          </p>
        ) : segmentsLoadFailed ? (
          <div role="alert">
            <EmptyState
              icon={AlertTriangle}
              title={t('crmErrors.generic')}
              description={t('crmErrors.refreshAndTryAgain')}
              action={{
                label: t('crm.actions.refresh'),
                onClick: () => void segmentsQuery.refetch(),
              }}
            />
          </div>
        ) : (
          <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-[repeat(3,1fr)]">
            {segments.map((segment, i) => (
              <SegmentCard
                key={segment.id}
                segment={segment}
                index={i}
                onClick={() => navigate({ to: `/crm/segments/${segment.id}` })}
                onDelete={() => setConfirmDeleteId(segment.id)}
                deletePending={removeSegment.isPending}
                canDelete={canDeleteSegment}
              />
            ))}
          </div>
        )}

        {canDeleteSegment && (
          <ConfirmModal
            guide="crm.segments.delete"
            open={confirmDeleteId !== null}
            onClose={() => setConfirmDeleteId(null)}
            onConfirm={() => confirmDeleteId !== null && handleDelete(confirmDeleteId)}
            title={t('crm.segments.deleteConfirmTitle')}
            description={
              deleteTarget
                ? `Are you sure you want to delete "${deleteTarget.name}"? This action cannot be undone.`
                : ''
            }
            confirmLabel={t('crmCommon.delete')}
            variant="danger"
          />
        )}

        {builderOpen && <RuleBuilder onClose={() => setBuilderOpen(false)} />}
      </div>
    </>
  );
};

export default Segments;
