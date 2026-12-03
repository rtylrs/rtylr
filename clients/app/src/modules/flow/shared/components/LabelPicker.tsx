import React, { useEffect, useRef, useState } from 'react';
import { Check, Plus } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useLabels, useCreateLabel } from '../../features/tasks/useLabels';
import { LABEL_COLORS, nextLabelColor } from '../lib/labelColors';

interface LabelPickerProps {
  selectedIds: string[];
  onToggle: (id: string) => void;
  onClose: () => void;
}

/**
 * Searchable label list. Typing a name that no label has offers to create it;
 * Enter creates it (or toggles the exact match) and selects it.
 */
export const LabelPicker: React.FC<LabelPickerProps> = ({ selectedIds, onToggle, onClose }) => {
  const { t } = useTranslation();
  const { data: labels = [] } = useLabels();
  const createLabel = useCreateLabel();
  const rootRef = useRef<HTMLDivElement>(null);
  const [query, setQuery] = useState('');
  const [pickedColor, setPickedColor] = useState<string | null>(null);

  useEffect(() => {
    // The boundary is the parent, which holds the button that opens the
    // picker: a click there toggles it, so it must not also count as outside.
    const onPointerDown = (e: MouseEvent) => {
      const boundary = rootRef.current?.parentElement;
      if (boundary && !boundary.contains(e.target as Node)) onClose();
    };
    // The dialogs that host the picker close on Escape from a capture listener
    // on document, so the picker has to claim it earlier, on window.
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== 'Escape' || !rootRef.current?.contains(e.target as Node)) return;
      e.stopPropagation();
      onClose();
    };
    document.addEventListener('mousedown', onPointerDown);
    window.addEventListener('keydown', onKeyDown, true);
    return () => {
      document.removeEventListener('mousedown', onPointerDown);
      window.removeEventListener('keydown', onKeyDown, true);
    };
  }, [onClose]);

  const name = query.trim();
  const needle = name.toLocaleLowerCase();
  const visible = needle
    ? labels.filter((l) => l.name.toLocaleLowerCase().includes(needle))
    : labels;
  const exactMatch = labels.find((l) => l.name.toLocaleLowerCase() === needle);
  const canCreate = name.length > 0 && !exactMatch;
  const newColor = pickedColor ?? nextLabelColor(labels.length);

  const handleCreate = () => {
    if (!canCreate || createLabel.isPending) return;
    createLabel.mutate(
      { name, color: newColor },
      {
        onSuccess: (res) => {
          setQuery('');
          setPickedColor(null);
          onToggle(String(res.label.id));
        },
      }
    );
  };

  const handleKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.key !== 'Enter') return;
    e.preventDefault();
    if (exactMatch) onToggle(String(exactMatch.id));
    else handleCreate();
  };

  return (
    <div
      ref={rootRef}
      className="absolute top-full start-0 z-50 mt-1 w-[240px] rounded-lg p-2 shadow-lg"
      style={{ background: 'var(--flow-card)', border: '1px solid var(--flow-border)' }}
    >
      <input
        // The picker only exists while open, so focusing on mount is the open action.
        autoFocus
        type="text"
        value={query}
        onChange={(e) => setQuery(e.target.value)}
        onKeyDown={handleKeyDown}
        placeholder={t('flow.labels.searchOrCreate')}
        aria-label={t('flow.labels.searchOrCreate')}
        className="flow-focus mb-1 w-full rounded-md px-2 py-1 text-flow-meta"
        style={{
          background: 'var(--flow-input-bg)',
          border: '1px solid var(--flow-border-control)',
          color: 'var(--flow-text)',
        }}
      />

      <div className="max-h-[220px] space-y-0.5 overflow-y-auto">
        {labels.length === 0 && !name && (
          <p className="px-2 py-1 text-flow-meta" style={{ color: 'var(--flow-text-dim)' }}>
            {t('flow.labels.emptyHint')}
          </p>
        )}
        {labels.length > 0 && visible.length === 0 && !canCreate && (
          <p className="px-2 py-1 text-flow-meta" style={{ color: 'var(--flow-text-dim)' }}>
            {t('flow.labels.noMatches')}
          </p>
        )}
        {visible.map((l) => {
          const active = selectedIds.includes(String(l.id));
          return (
            <button
              type="button"
              key={l.id}
              onClick={() => onToggle(String(l.id))}
              aria-pressed={active}
              className="flow-focus flex w-full items-center gap-2 rounded-sm px-2 py-1 text-start hover:bg-[var(--flow-hover)]"
            >
              <span className="h-2 w-2 shrink-0 rounded-full" style={{ background: l.color }} />
              <span
                className="flex-1 truncate text-flow-meta"
                style={{ color: 'var(--flow-text)', fontWeight: active ? 600 : 400 }}
              >
                {l.name}
              </span>
              {active && <Check size={12} aria-hidden="true" style={{ color: l.color }} />}
            </button>
          );
        })}
      </div>

      {canCreate && (
        <div
          className="mt-1 space-y-1.5 pt-1.5"
          style={{ borderTop: '1px solid var(--flow-border)' }}
        >
          <button
            type="button"
            onClick={handleCreate}
            disabled={createLabel.isPending}
            className="flow-focus flex w-full items-center gap-2 rounded-sm px-2 py-1 text-start hover:bg-[var(--flow-hover)] disabled:opacity-50"
          >
            <Plus size={12} aria-hidden="true" style={{ color: 'var(--flow-text-dim)' }} />
            <span className="h-2 w-2 shrink-0 rounded-full" style={{ background: newColor }} />
            <span className="flex-1 truncate text-flow-meta" style={{ color: 'var(--flow-text)' }}>
              {t('flow.labels.createNamed', { name })}
            </span>
          </button>
          <div
            role="group"
            aria-label={t('flow.labels.newLabelColor')}
            className="flex flex-wrap gap-1.5 px-2 pb-1"
          >
            {LABEL_COLORS.map((c) => (
              <button
                key={c}
                type="button"
                onClick={() => setPickedColor(c)}
                aria-label={t('flow.settings.chooseColorLabel', { color: c })}
                aria-pressed={newColor === c}
                className="flow-focus h-4 w-4 rounded-full"
                style={{
                  background: c,
                  outline: newColor === c ? `2px solid ${c}` : 'none',
                  outlineOffset: 2,
                }}
              />
            ))}
          </div>
        </div>
      )}
    </div>
  );
};

export default LabelPicker;
