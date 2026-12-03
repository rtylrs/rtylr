import React, { useRef, useState } from 'react';
import { Pencil, Tag, Trash2 } from 'lucide-react';
import { toast } from 'sonner';
import { useTranslation } from 'react-i18next';
import { EmptyState } from '../../../../../shared/components/dash/EmptyState';
import { useLabels, useCreateLabel, useDeleteLabel, useUpdateLabel } from '../../tasks/useLabels';
import ConfirmDialog from '../../../shared/components/ConfirmDialog';
import { hasQueryFailed } from '../../../shared/lib/queryFailureUtils';
import { ListLoadFailed } from '../../../shared/components/ListLoadFailed';
import { LABEL_COLORS } from '../../../shared/lib/labelColors';

export const LabelsSection: React.FC = () => {
  const { t } = useTranslation();
  const labelsQuery = useLabels();
  const { data: labels = [], isLoading } = labelsQuery;
  const createLabel = useCreateLabel();
  const deleteLabel = useDeleteLabel();
  const updateLabel = useUpdateLabel();
  const [editing, setEditing] = useState<{ id: number; name: string; color: string } | null>(null);

  const handleSaveEdit = () => {
    if (!editing || !editing.name.trim()) return;
    updateLabel.mutate(
      { id: editing.id, name: editing.name.trim(), color: editing.color },
      {
        onSuccess: () => {
          setEditing(null);
          toast.success(t('flowToasts.label.updated'));
        },
      }
    );
  };

  const [newName, setNewName] = useState('');
  const [newColor, setNewColor] = useState(LABEL_COLORS[0]);
  const customColorInputRef = useRef<HTMLInputElement | null>(null);
  const nameInputRef = useRef<HTMLInputElement | null>(null);
  const [pendingDeleteLabel, setPendingDeleteLabel] = useState<{
    id: number;
    name: string;
  } | null>(null);

  const handleCreate = () => {
    const name = newName.trim();
    if (!name) {
      toast.error(t('flowErrors.generic'));
      return;
    }
    createLabel.mutate(
      { name, color: newColor },
      {
        onSuccess: () => {
          setNewName('');
          setNewColor(LABEL_COLORS[0]);
          toast.success(t('flowToasts.label.created'));
        },
      }
    );
  };

  const inputStyle = {
    background: 'var(--flow-input-bg)',
    border: '1px solid var(--flow-border-control)',
    color: 'var(--flow-text)',
  };

  return (
    <div className="space-y-6">
      <div>
        <h2 className="text-flow-title font-semibold mb-1" style={{ color: 'var(--flow-text)' }}>
          {t('flowCommon.settings.labels')}
        </h2>
        <p className="text-flow-meta" style={{ color: 'var(--flow-text-muted)' }}>
          {t('flow.settings.labels.subtitle')}
        </p>
      </div>

      {/* Create form */}
      <div
        className="rounded-xl p-4 space-y-3"
        style={{ border: '1px solid var(--flow-border)', background: 'var(--flow-card)' }}
      >
        <h3 className="text-flow-meta font-semibold" style={{ color: 'var(--flow-text)' }}>
          {t('flow.settings.labels.newLabel')}
        </h3>
        <div className="flex gap-2">
          <input
            ref={nameInputRef}
            type="text"
            placeholder={t('flow.settings.labels.namePlaceholder')}
            value={newName}
            onChange={(e) => setNewName(e.target.value)}
            onKeyDown={(e) => e.key === 'Enter' && handleCreate()}
            className="flex-1 rounded-lg px-3 py-2 text-flow-body"
            style={inputStyle}
          />
        </div>
        <div>
          <p className="text-flow-meta mb-2" style={{ color: 'var(--flow-text-muted)' }}>
            {t('flow.settings.labels.color')}
          </p>
          <div className="flex flex-wrap gap-2">
            <button
              type="button"
              onClick={() => customColorInputRef.current?.click()}
              className="relative h-6 w-6 rounded-full transition-all overflow-hidden"
              style={{
                background: `linear-gradient(135deg, ${newColor} 0%, ${newColor} 45%, #ffffff 45%, #ffffff 55%, #111111 55%, #111111 100%)`,
                outline: !LABEL_COLORS.includes(newColor) ? `2px solid ${newColor}` : 'none',
                outlineOffset: 2,
                boxShadow: !LABEL_COLORS.includes(newColor) ? '0 0 0 2px var(--flow-bg)' : 'none',
                border: '1px solid var(--flow-border-control)',
              }}
              title={t('flow.settings.labels.chooseCustomColor')}
              aria-label={t('flow.settings.labels.chooseCustomColor')}
            >
              <input
                ref={customColorInputRef}
                type="color"
                value={newColor}
                onChange={(e) => setNewColor(e.target.value)}
                className="sr-only"
                tabIndex={-1}
                aria-hidden="true"
              />
            </button>
            {LABEL_COLORS.map((c) => (
              <button
                key={c}
                type="button"
                onClick={() => setNewColor(c)}
                aria-label={t('flow.settings.chooseColorLabel', { color: c })}
                aria-pressed={newColor === c}
                className="h-6 w-6 rounded-full transition-all"
                style={{
                  background: c,
                  outline: newColor === c ? `2px solid ${c}` : 'none',
                  outlineOffset: 2,
                  boxShadow: newColor === c ? '0 0 0 2px var(--flow-bg)' : 'none',
                }}
                title={c}
              />
            ))}
          </div>
        </div>
        <button
          type="button"
          disabled={!newName.trim() || createLabel.isPending}
          onClick={handleCreate}
          className="flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-flow-meta font-semibold disabled:opacity-40"
          style={{ background: 'var(--flow-action-bg)', color: 'var(--flow-on-accent)' }}
        >
          {createLabel.isPending
            ? t('flow.settings.labels.creating')
            : t('flow.settings.labels.createLabel')}
        </button>
      </div>

      {/* Existing labels */}
      <div>
        <h3
          className="text-flow-meta font-semibold mb-3"
          style={{ color: 'var(--flow-text-muted)' }}
        >
          {t('flow.settings.labels.workspaceLabels')}
        </h3>
        {isLoading ? (
          <p className="text-flow-meta" style={{ color: 'var(--flow-text-dim)' }}>
            {t('flowCommon.loading')}
          </p>
        ) : hasQueryFailed(labelsQuery) ? (
          // A failed request emptied the list exactly as a first run does, so
          // a 500 invited the user to recreate labels they already had.
          <ListLoadFailed onRetry={() => void labelsQuery.refetch()} />
        ) : labels.length === 0 ? (
          <EmptyState
            icon={Tag}
            title={t('flow.settings.labels.emptyList')}
            action={{
              label: t('flow.settings.labels.newLabel'),
              onClick: () => nameInputRef.current?.focus(),
            }}
            size="compact"
          />
        ) : (
          <div
            className="rounded-xl divide-y divide-[var(--flow-border)]"
            style={{ border: '1px solid var(--flow-border)' }}
          >
            {labels.map((label) =>
              editing?.id === label.id ? (
                <div key={label.id} className="space-y-2 px-4 py-3">
                  <input
                    // Opened by the row's Edit button, so focus follows the action.
                    autoFocus
                    type="text"
                    value={editing.name}
                    onChange={(e) => setEditing({ ...editing, name: e.target.value })}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter') handleSaveEdit();
                      if (e.key === 'Escape') setEditing(null);
                    }}
                    aria-label={t('flow.settings.labels.namePlaceholder')}
                    className="w-full rounded-lg px-3 py-1.5 text-flow-body"
                    style={inputStyle}
                  />
                  <div className="flex flex-wrap items-center gap-2">
                    {LABEL_COLORS.map((c) => (
                      <button
                        key={c}
                        type="button"
                        onClick={() => setEditing({ ...editing, color: c })}
                        aria-label={t('flow.settings.chooseColorLabel', { color: c })}
                        aria-pressed={editing.color === c}
                        className="h-5 w-5 rounded-full"
                        style={{
                          background: c,
                          outline: editing.color === c ? `2px solid ${c}` : 'none',
                          outlineOffset: 2,
                        }}
                      />
                    ))}
                    <div className="ms-auto flex gap-2">
                      <button
                        type="button"
                        onClick={() => setEditing(null)}
                        className="rounded-lg px-3 py-1 text-flow-meta"
                        style={{ color: 'var(--flow-text-muted)' }}
                      >
                        {t('flowCommon.cancel')}
                      </button>
                      <button
                        type="button"
                        onClick={handleSaveEdit}
                        disabled={!editing.name.trim() || updateLabel.isPending}
                        className="rounded-lg px-3 py-1 text-flow-meta font-semibold disabled:opacity-40"
                        style={{
                          background: 'var(--flow-action-bg)',
                          color: 'var(--flow-on-accent)',
                        }}
                      >
                        {updateLabel.isPending ? t('flowCommon.saving') : t('flowCommon.save')}
                      </button>
                    </div>
                  </div>
                </div>
              ) : (
                <div
                  key={label.id}
                  className="flex items-center justify-between px-4 py-3 hover:bg-[var(--flow-hover)] transition-colors"
                >
                  <div className="flex items-center gap-3">
                    <span
                      className="h-3 w-3 rounded-full shrink-0"
                      style={{ background: label.color }}
                    />
                    <span
                      className="text-flow-body font-medium"
                      style={{ color: 'var(--flow-text)' }}
                    >
                      {label.name}
                    </span>
                  </div>
                  <div className="flex items-center gap-1">
                    <button
                      type="button"
                      onClick={() =>
                        setEditing({ id: label.id, name: label.name, color: label.color })
                      }
                      className="h-7 w-7 rounded-sm flex items-center justify-center hover:bg-[var(--flow-hover)]"
                      style={{ color: 'var(--flow-text-dim)' }}
                      title={t('flow.settings.labels.editLabel')}
                      aria-label={t('flow.settings.labels.editNamed', { name: label.name })}
                    >
                      <Pencil size={13} />
                    </button>
                    <button
                      type="button"
                      onClick={() => setPendingDeleteLabel({ id: label.id, name: label.name })}
                      className="h-7 w-7 rounded-sm flex items-center justify-center hover:bg-[var(--flow-hover)]"
                      style={{ color: 'var(--flow-text-dim)' }}
                      title={t('flow.settings.labels.deleteLabel')}
                      aria-label={t('flow.settings.deleteLabelLabel')}
                    >
                      <Trash2 size={13} />
                    </button>
                  </div>
                </div>
              )
            )}
          </div>
        )}
      </div>
      <ConfirmDialog
        open={pendingDeleteLabel !== null}
        onOpenChange={(o) => {
          if (!o) setPendingDeleteLabel(null);
        }}
        title={t('flow.settings.labels.deleteLabel')}
        description={
          <>
            {t('flow.settings.labels.deleteConfirmPrefix')}{' '}
            <strong>{pendingDeleteLabel?.name}</strong>
            {t('flow.settings.labels.deleteConfirmSuffix')}
          </>
        }
        confirmLabel={t('flowCommon.delete')}
        pending={deleteLabel.isPending}
        onConfirm={() => {
          if (!pendingDeleteLabel) return;
          deleteLabel.mutate(pendingDeleteLabel.id, {
            onSuccess: () => {
              toast.success(t('flowToasts.label.deleted'));
              setPendingDeleteLabel(null);
            },
            onError: () => toast.error(t('flowToasts.label.deleteFailed')),
          });
        }}
      />
    </div>
  );
};

export default LabelsSection;
