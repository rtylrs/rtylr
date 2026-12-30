import { GuideBeside } from '../../../../shared/components/GuideBeside';
import React, { useState } from 'react';
import { pageTitle } from '../../shared/lib/pageTitle';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';
import { HelmetContainer } from '@voxire/components';
import { FileText, Trash2, AlertTriangle } from 'lucide-react';
import { EmptyState } from '@voxire/ui';
import {
  useDocuments,
  useAddDocument,
  useDeleteDocument,
  useExpiringDocuments,
} from '../../shared/hooks/useHrExtras';
import { useAllEmployees } from '../../shared/hooks/queries/useEmployees';
import { canHrPermission } from '../../shared/lib/hrPermissions';
import {
  Card,
  SectionHeader,
  Skeleton,
  Pill,
  Select,
  Label,
  ConfirmDialog,
  useIsMobile,
} from '../../shared/components/ui';
import DocumentUpload from '../../shared/components/DocumentUpload';

const TYPES = ['I-9', 'W4', 'Contract', 'NDA', 'Offer Letter', 'Other'] as const;
// I-9, W4 and NDA are names of forms, the same in every language.
const TYPE_LABELS = {
  Contract: 'hrDocuments.vault.types.contract',
  'Offer Letter': 'hrDocuments.offerLetter',
  Other: 'hrDocuments.vault.types.other',
} as const;

const Documents: React.FC = () => {
  const { t } = useTranslation('hrCommon');
  const isMobile = useIsMobile(900);
  const { data, isLoading, refetch } = useDocuments();
  const { data: expiring = [] } = useExpiringDocuments(30);
  const canManage = canHrPermission('hr:employees:manage');
  const { data: employees = [] } = useAllEmployees({ enabled: canManage });
  const add = useAddDocument();
  const del = useDeleteDocument();

  const [employeeId, setEmployeeId] = useState(0);
  const [type, setType] = useState<(typeof TYPES)[number]>('Other');
  const [deleteId, setDeleteId] = useState<number | null>(null);

  const who = employees.find((employee) => Number(employee.id) === employeeId);
  const typeLabel = (value: string): string =>
    value in TYPE_LABELS ? t(TYPE_LABELS[value as keyof typeof TYPE_LABELS]) : value;

  const onFile = (f: { name: string; sizeKb: number; url: string }): void => {
    if (!who) return;
    add.mutate(
      {
        staffId: employeeId,
        staffName: who.displayName ?? '',
        name: f.name,
        type,
        sizeKb: f.sizeKb,
        url: f.url,
      },
      { onSuccess: () => toast.success(t('hrDocuments.uploaded')) }
    );
  };

  return (
    <>
      <HelmetContainer title={pageTitle(t('hrNav.documents'))} />
      <div style={{ display: 'flex', flexDirection: 'column', gap: 20 }}>
        <SectionHeader
          guide="hr.documents"
          title={t('hrDocuments.title')}
          subtitle={t('hrDocuments.subtitle')}
        />

        {expiring.length > 0 && (
          <Card
            style={{
              display: 'flex',
              alignItems: 'center',
              gap: 12,
              borderColor: 'color-mix(in srgb, var(--hr-status-pending) 40%, transparent)',
              background: 'color-mix(in srgb, var(--hr-status-pending) 6%, transparent)',
            }}
          >
            <span
              style={{
                padding: 8,
                borderRadius: 8,
                background: 'color-mix(in srgb, var(--hr-status-pending) 15%, transparent)',
                color: 'var(--hr-status-pending)',
              }}
            >
              <AlertTriangle size={16} />
            </span>
            <div style={{ flex: 1 }}>
              <div style={{ fontSize: 13, fontWeight: 600, color: 'var(--hr-text)' }}>
                {t('hrDocuments.expiringSoon', { count: expiring.length })}
              </div>
              <div style={{ fontSize: 11, color: 'var(--hr-text-muted)' }}>
                {expiring.map((d) => `${d.name} (${d.expiresAt})`).join(', ')}
              </div>
            </div>
          </Card>
        )}

        {canManage && (
          <>
            <div
              style={{
                display: 'grid',
                gridTemplateColumns: isMobile ? '1fr' : '1fr 1fr',
                gap: 16,
              }}
            >
              <div>
                <Label guide="hr.documents.upload">{t('hrDocuments.filterEmployee')}</Label>
                <Select
                  aria-label={t('hrDocuments.filterEmployee')}
                  value={employeeId}
                  onChange={(e) => setEmployeeId(Number(e.target.value))}
                >
                  <option value={0}>{t('hrDocuments.filterSelect')}</option>
                  {employees.map((employee) => (
                    <option key={employee.id} value={employee.id}>
                      {employee.displayName}
                    </option>
                  ))}
                </Select>
              </div>
              <div>
                <Label>{t('hrDocuments.filterType')}</Label>
                <Select
                  value={type}
                  onChange={(e) => setType(e.target.value as (typeof TYPES)[number])}
                >
                  {TYPES.map((docType) => (
                    <option key={docType} value={docType}>
                      {typeLabel(docType)}
                    </option>
                  ))}
                </Select>
              </div>
            </div>

            <DocumentUpload
              onFile={onFile}
              blocked={who ? undefined : t('hrDocuments.selectEmployeeFirst')}
            />
          </>
        )}

        {isLoading ? (
          <Skeleton height={200} />
        ) : !data || data.length === 0 ? (
          <EmptyState
            icon={FileText}
            title={t('hrDocuments.emptyTitle')}
            description={t('hrDocuments.emptyDescription')}
            action={{ label: t('hrCommon.refresh'), onClick: () => refetch() }}
          />
        ) : (
          <Card style={{ padding: 0, overflow: 'hidden' }}>
            <div style={{ overflowX: 'auto' }}>
              <table
                style={{ width: '100%', minWidth: 640, borderCollapse: 'collapse', fontSize: 12 }}
              >
                <thead>
                  <tr style={{ background: 'var(--hr-hover)' }}>
                    {[
                      t('hrDocuments.table.document'),
                      t('hrDocuments.table.employee'),
                      t('hrDocuments.table.type'),
                      t('hrDocuments.table.uploaded'),
                    ].map((header, index) => (
                      <th
                        key={header}
                        style={{
                          textAlign: 'left',
                          padding: '10px 12px',
                          fontSize: 10,
                          color: 'var(--hr-text-muted)',
                          textTransform: 'uppercase',
                          fontWeight: 600,
                        }}
                      >
                        <GuideBeside
                          guide="hr.documents.delete"
                          enabled={canManage && index === 0}
                          className="gap-4 pe-5 min-h-11"
                        >
                          {header}
                        </GuideBeside>
                      </th>
                    ))}
                    <th style={{ textAlign: 'right', padding: '10px 12px' }}></th>
                  </tr>
                </thead>
                <tbody>
                  {data.map((d) => (
                    <tr key={d.id} style={{ borderTop: '1px solid var(--hr-border)' }}>
                      <td
                        style={{ padding: '10px 12px', color: 'var(--hr-text)', fontWeight: 600 }}
                      >
                        {d.name}
                      </td>
                      <td style={{ padding: '10px 12px', color: 'var(--hr-text-muted)' }}>
                        {d.staffName}
                      </td>
                      <td style={{ padding: '10px 12px' }}>
                        <Pill>{typeLabel(d.type)}</Pill>
                      </td>
                      <td style={{ padding: '10px 12px', color: 'var(--hr-text-muted)' }}>
                        {d.uploadedAt}
                      </td>
                      <td style={{ padding: '10px 12px', textAlign: 'right' }}>
                        {canManage && (
                          <button
                            type="button"
                            onClick={() => setDeleteId(d.id)}
                            style={{
                              background: 'transparent',
                              border: 'none',
                              cursor: 'pointer',
                              color: 'var(--hr-error)',
                            }}
                            aria-label={t('hrCommon.delete')}
                          >
                            <Trash2 size={13} />
                          </button>
                        )}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </Card>
        )}

        <ConfirmDialog
          open={deleteId !== null}
          title={t('hrDocuments.deleteTitle')}
          description={t('hrDocuments.deleteConfirm')}
          variant="danger"
          confirmLabel={t('hrDocuments.deleteButton')}
          onCancel={() => setDeleteId(null)}
          onConfirm={() => {
            if (deleteId !== null) {
              del.mutate(deleteId, { onSuccess: () => toast.success(t('hrDocuments.deleted')) });
              setDeleteId(null);
            }
          }}
        />
      </div>
    </>
  );
};

export default Documents;
