import React, { useEffect, useMemo, useRef, useState } from 'react';
import { Plus, Search } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from '@voxire/ui';
import { FLAG_KEYS, useFeatureFlag } from '@voxire/config';
import { useLabels, useCreateLabel } from '../../features/tasks/useLabels';
import { STATUS_COLORS } from '../../features/projects/statusUtils';
import { normalizeSearchText } from '../filters/taskFilters';
import { findLabelByName, MAX_LABEL_NAME_LENGTH, safeLabelColor } from '../lib/labels';
import { FLOW_MENU_SURFACE, FlowMenuItem } from './FlowSelect';
import ColorSwatchRow from './ColorSwatchRow';
import { canFlowPermission } from '../lib/roleUtils';
import { useUserStore } from '../../../../shared/stores/userStore';

interface LabelPickerItemsProps {
  selectedIds: readonly string[];
  /** The full new selection after each tick. */
  onChange: (ids: string[]) => void;
}

// Keys the menu itself must still see: moving between items, and leaving.
const MENU_KEYS = new Set(['ArrowDown', 'ArrowUp', 'Escape', 'Tab']);

/**
 * The searchable label checklist, for inside a Flow dropdown menu: the task
 * panel and New task form open it from a button (LabelPicker), the List view
 * from a cell. Ticks keep the menu open and build on each other. With
 * app.flow.labelCreate on, typing a name no label has offers people who manage
 * the Work team to create it, with a colour; Enter creates it and ticks it (T-338).
 */
export const LabelPickerItems = ({
  selectedIds,
  onChange,
}: LabelPickerItemsProps): React.JSX.Element => {
  const { t } = useTranslation();
  const createOn = useFeatureFlag(FLAG_KEYS.APP_FLOW_LABEL_CREATE);
  const access = useUserStore((state) => state.user?.effectiveAccess);
  const canCreate = createOn && canFlowPermission('flow:team:manage', access);
  const { data: labels = [] } = useLabels();
  const createLabel = useCreateLabel();
  const [query, setQuery] = useState('');
  const [pickedColor, setPickedColor] = useState<string | null>(null);
  // Held here so a second tick builds on the first before the task refetches.
  const [selected, setSelected] = useState<string[]>(() => [...selectedIds]);

  const name = query.trim();
  const shown = useMemo(() => {
    const q = normalizeSearchText(name);
    return q ? labels.filter((l) => normalizeSearchText(l.name).includes(q)) : labels;
  }, [labels, name]);
  const exactMatch = findLabelByName(labels, name);
  const offerCreate = canCreate && name.length > 0 && !exactMatch;
  const newColor = pickedColor ?? STATUS_COLORS[labels.length % STATUS_COLORS.length];

  const toggle = (id: string) => {
    const next = selected.includes(id) ? selected.filter((v) => v !== id) : [...selected, id];
    setSelected(next);
    onChange(next);
  };

  const create = () => {
    if (!offerCreate || createLabel.isPending) return;
    createLabel.mutate(
      { name, color: newColor },
      {
        onSuccess: (res) => {
          setQuery('');
          setPickedColor(null);
          const next = [...selected, String(res.label.id)];
          setSelected(next);
          onChange(next);
        },
      }
    );
  };

  const onKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    // Typing belongs to the field, not to the menu's type-to-select.
    if (!MENU_KEYS.has(e.key)) e.stopPropagation();
    if (e.key !== 'Enter') return;
    e.preventDefault();
    // Enter adds an existing label but never removes one: there is no undo.
    if (exactMatch) {
      if (!selected.includes(String(exactMatch.id))) toggle(String(exactMatch.id));
      return;
    }
    create();
  };

  const searchLabel = t(canCreate ? 'flow.labels.searchOrCreate' : 'flow.labels.search');

  // The menu focuses itself once its focus scope mounts, after this field's
  // own effects, so the field takes focus a frame later.
  const inputRef = useRef<HTMLInputElement>(null);
  useEffect(() => {
    const frame = requestAnimationFrame(() => inputRef.current?.focus());
    return () => cancelAnimationFrame(frame);
  }, []);

  return (
    <>
      <label
        className="mx-1 mb-1 flex min-h-8 items-center gap-2 rounded-md px-2"
        style={{ border: '1px solid var(--flow-border)', color: 'var(--flow-text-dim)' }}
      >
        <Search size={13} aria-hidden="true" />
        <input
          ref={inputRef}
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={onKeyDown}
          maxLength={MAX_LABEL_NAME_LENGTH}
          placeholder={searchLabel}
          aria-label={searchLabel}
          className="min-w-0 flex-1 bg-transparent text-flow-meta"
          style={{ color: 'var(--flow-text)' }}
        />
      </label>
      {labels.length === 0 && !name && (
        <p className="px-3 py-1.5 text-flow-meta" style={{ color: 'var(--flow-text-muted)' }}>
          {t(canCreate ? 'flow.labels.emptyHint' : 'flow.taskDetail.noLabels')}
        </p>
      )}
      {labels.length > 0 && shown.length === 0 && !offerCreate && (
        <p className="px-3 py-1.5 text-flow-meta" style={{ color: 'var(--flow-text-muted)' }}>
          {t('flow.labels.noMatches')}
        </p>
      )}
      {shown.map((label) => {
        const id = String(label.id);
        return (
          <FlowMenuItem
            key={id}
            checkable
            label={label.name}
            icon={
              <span
                className="h-2.5 w-2.5 shrink-0 rounded-full"
                style={{ backgroundColor: safeLabelColor(label.color) }}
                aria-hidden="true"
              />
            }
            selected={selected.includes(id)}
            onSelect={() => toggle(id)}
          />
        );
      })}
      {offerCreate && (
        <>
          <DropdownMenuSeparator />
          <DropdownMenuItem
            disabled={createLabel.isPending}
            onSelect={(event) => {
              event.preventDefault();
              create();
            }}
            className="text-flow-meta"
            style={{ color: 'var(--flow-text)' }}
          >
            <Plus size={12} aria-hidden="true" style={{ color: 'var(--flow-text-dim)' }} />
            <span
              className="h-2.5 w-2.5 shrink-0 rounded-full"
              style={{ backgroundColor: newColor }}
              aria-hidden="true"
            />
            <span className="min-w-0 flex-1 truncate">
              {t('flow.labels.createNamed', { name })}
            </span>
          </DropdownMenuItem>
          <div
            role="group"
            aria-label={t('flow.labels.newLabelColor')}
            className="px-3 pb-1.5 pt-1"
          >
            <ColorSwatchRow
              menu
              value={newColor}
              onChange={setPickedColor}
              size="sm"
              labelFor={(color) => t('flow.settings.chooseColorLabel', { color })}
            />
          </div>
        </>
      )}
    </>
  );
};

/** LabelPickerItems in a Flow dropdown opened by `trigger`. */
const LabelPicker = ({
  trigger,
  ...items
}: LabelPickerItemsProps & { trigger: React.ReactNode }): React.JSX.Element => {
  const { t, i18n } = useTranslation();
  return (
    // Radix lays menus out left to right unless told the page direction.
    <DropdownMenu dir={i18n.dir?.() === 'rtl' ? 'rtl' : 'ltr'}>
      <DropdownMenuTrigger asChild>{trigger}</DropdownMenuTrigger>
      <DropdownMenuContent
        align="start"
        aria-label={t('flow.taskDetail.labels')}
        className="max-h-[320px] w-[min(260px,calc(100vw-1.5rem))] overflow-y-auto"
        style={FLOW_MENU_SURFACE}
      >
        {/* The content unmounts on close, so each opening starts from the task's labels. */}
        <LabelPickerItems {...items} />
      </DropdownMenuContent>
    </DropdownMenu>
  );
};

export default LabelPicker;
