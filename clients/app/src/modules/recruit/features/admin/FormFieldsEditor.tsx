import { GuideBeside } from '../../../../shared/components/GuideBeside';
import React, { useState } from 'react';
import { toast } from 'sonner';
import { useTranslation } from 'react-i18next';
import {
  Plus,
  Trash2,
  Type as TypeIcon,
  AlignLeft,
  List,
  CheckSquare,
  Link as LinkIcon,
  ToggleRight,
  HelpCircle,
} from 'lucide-react';
import { EmptyState } from '@voxire/ui';

import {
  useAdminFormFields,
  useCreateFormField,
  useUpdateFormField,
  useDeleteFormField,
  type FormFieldBody,
} from '../../shared/hooks/queries/useAdmin';
import type { FormField, FormFieldKind } from '../../shared/lib/types';

/**
 * FormFieldsEditor - lets the HR admin add custom questions to the
 * apply form for a specific role. Baseline (name/email/resume/cover
 * letter) isn't editable; everything here appears after it on the
 * public apply page.
 *
 * The editor is inline rather than its own route because it's always
 * edited in the context of a role - bouncing to a separate screen
 * would make the connection between question and role unclear.
 */

const KIND_META: Record<FormFieldKind, { icon: React.ReactNode; hasOptions: boolean }> = {
  short_text: { icon: <TypeIcon className="h-3.5 w-3.5" />, hasOptions: false },
  long_text: { icon: <AlignLeft className="h-3.5 w-3.5" />, hasOptions: false },
  single_select: { icon: <List className="h-3.5 w-3.5" />, hasOptions: true },
  multi_select: { icon: <CheckSquare className="h-3.5 w-3.5" />, hasOptions: true },
  url: { icon: <LinkIcon className="h-3.5 w-3.5" />, hasOptions: false },
  boolean: { icon: <ToggleRight className="h-3.5 w-3.5" />, hasOptions: false },
};

// Exported so the locale suite can assert a label and a seed label exist for
// every kind. Both are looked up with a runtime built key.
export const KIND_ORDER: FormFieldKind[] = [
  'short_text',
  'long_text',
  'single_select',
  'multi_select',
  'url',
  'boolean',
];

interface Props {
  careerId: number;
}

const FormFieldsEditor: React.FC<Props> = ({ careerId }) => {
  const { t } = useTranslation('recruitCommon');
  const { data, isLoading } = useAdminFormFields(careerId);
  const create = useCreateFormField();
  const update = useUpdateFormField();
  const del = useDeleteFormField();

  const fields = data?.fields ?? [];

  function addDefaultQuestion(): void {
    const kind = KIND_ORDER[0];
    create.mutate(
      { careerId, kind, label: defaultLabelFor(t, kind), required: false },
      {
        onSuccess: () =>
          toast.success(
            t('recruitAdmin.questions.added', { kind: t(`recruitAdmin.questions.kind.${kind}`) })
          ),
        onError: () => toast.error(t('recruitAdmin.questions.addFailed')),
      }
    );
  }

  return (
    <div
      className="rounded-lg border p-5"
      style={{
        borderColor: 'var(--recruit-admin-border-strong)',
        background: 'rgba(255,255,255,0.02)',
      }}
    >
      <div className="mb-4 flex items-center justify-between">
        <div>
          <GuideBeside guide="recruit.role.questions" className="gap-4 pe-5 min-h-11">
            <div className="text-sm font-semibold">{t('recruitAdmin.questions.heading')}</div>
          </GuideBeside>
          <GuideBeside
            guide="recruit.role.remove"
            enabled={fields.length > 0}
            className="gap-4 pe-5 min-h-11"
          >
            <div className="text-xs text-[var(--dash-text-dim)]">
              {t('recruitAdmin.questions.hint')}
            </div>
          </GuideBeside>
        </div>
      </div>

      {isLoading ? (
        <div className="py-6 text-center text-sm text-[var(--dash-text-dim)]">
          {t('recruitAdmin.questions.loading')}
        </div>
      ) : fields.length === 0 ? (
        <div className="mb-4">
          <EmptyState
            icon={HelpCircle}
            title={t('recruitCommon.emptyStates.questionsNone')}
            action={{
              label: t('recruitCommon.emptyStates.addQuestion'),
              onClick: addDefaultQuestion,
            }}
            size="compact"
          />
        </div>
      ) : (
        <ul className="mb-4 space-y-2">
          {fields.map((f) => (
            <FormFieldRow
              key={f.id}
              field={f}
              onSave={(body) =>
                update.mutate(body, {
                  onSuccess: () => toast.success(t('recruitAdmin.questions.saved')),
                  onError: () => toast.error(t('recruitAdmin.questions.saveFailed')),
                })
              }
              onDelete={() =>
                del.mutate(
                  { id: f.id, careerId },
                  {
                    onSuccess: () => toast.success(t('recruitAdmin.questions.removed')),
                    onError: () => toast.error(t('recruitAdmin.questions.deleteFailed')),
                  }
                )
              }
            />
          ))}
        </ul>
      )}

      <div className="flex flex-wrap gap-1.5">
        {KIND_ORDER.map((k) => {
          const meta = KIND_META[k];
          return (
            <button
              key={k}
              type="button"
              onClick={() =>
                create.mutate(
                  {
                    careerId,
                    kind: k,
                    label: defaultLabelFor(t, k),
                    required: false,
                    optionsJson:
                      k === 'single_select' || k === 'multi_select'
                        ? JSON.stringify([
                            t('recruitAdmin.questions.seedOption', { number: 1 }),
                            t('recruitAdmin.questions.seedOption', { number: 2 }),
                          ])
                        : undefined,
                  },
                  {
                    onSuccess: () =>
                      toast.success(
                        t('recruitAdmin.questions.added', {
                          kind: t(`recruitAdmin.questions.kind.${k}`),
                        })
                      ),
                    onError: () => toast.error(t('recruitAdmin.questions.addFailed')),
                  }
                )
              }
              className="inline-flex items-center gap-1.5 rounded-md border border-[var(--dash-border)] px-2.5 py-1 text-xs hover:bg-[var(--dash-hover)]"
            >
              {meta.icon}
              <Plus className="h-3 w-3" />
              {t(`recruitAdmin.questions.kind.${k}`)}
            </button>
          );
        })}
      </div>
    </div>
  );
};

type Translate = (key: string, options?: Record<string, unknown>) => string;

/**
 * The seed label is persisted and then shown to the candidate on the apply
 * form, so it follows the language of the admin who created the question,
 * who can then edit it. That means `t` has to reach here rather than the
 * strings living in the module.
 */
function defaultLabelFor(t: Translate, kind: FormFieldKind): string {
  return t(`recruitAdmin.questions.defaultLabel.${kind}`);
}

// ── per-row editor ────────────────────────────────────────────────────

const FormFieldRow: React.FC<{
  field: FormField;
  onSave: (body: FormFieldBody) => void;
  onDelete: () => void;
}> = ({ field, onSave, onDelete }) => {
  const { t } = useTranslation('recruitCommon');
  const meta = (KIND_META as Record<string, (typeof KIND_META)[FormFieldKind]>)[field.kind];
  const [label, setLabel] = useState(field.label);
  const [placeholder, setPlaceholder] = useState(field.placeholder);
  const [required, setRequired] = useState(field.required);
  const [options, setOptions] = useState<string[]>(() => parseOptions(field.optionsJson));

  const hasOptions = meta?.hasOptions;

  function commit() {
    onSave({
      id: field.id,
      careerId: field.careerId,
      kind: field.kind,
      label,
      placeholder,
      required,
      optionsJson: hasOptions && options.length > 0 ? JSON.stringify(options) : '',
      position: field.position,
    });
  }

  return (
    <li
      className="rounded-md border p-3"
      style={{ borderColor: 'var(--recruit-admin-border-strong)' }}
    >
      <div className="flex flex-wrap items-center gap-2">
        <span className="inline-flex items-center gap-1 rounded-md bg-[var(--dash-hover)] px-2 py-1 text-xs text-[var(--dash-text-muted)]">
          {meta?.icon}
          {t(`recruitAdmin.questions.kind.${field.kind}`)}
        </span>
        <input
          value={label}
          onChange={(e) => setLabel(e.target.value)}
          onBlur={commit}
          className="min-w-0 flex-1 basis-32 rounded-md border bg-[var(--dash-hover)] px-2.5 py-1.5 text-sm focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[var(--dash-text)]"
          style={{ borderColor: 'var(--recruit-admin-border-strong)' }}
          placeholder={t('recruitAdmin.questions.labelPlaceholder')}
        />
        <label className="inline-flex cursor-pointer items-center gap-1 text-xs text-[var(--dash-text-muted)]">
          <input
            type="checkbox"
            checked={required}
            onChange={(e) => {
              const next = e.target.checked;
              setRequired(next);
              onSave({
                id: field.id,
                careerId: field.careerId,
                kind: field.kind,
                label,
                placeholder,
                required: next,
                optionsJson: hasOptions && options.length > 0 ? JSON.stringify(options) : '',
                position: field.position,
              });
            }}
            className="h-3.5 w-3.5"
          />
          {t('recruitAdmin.questions.required')}
        </label>
        <button
          type="button"
          onClick={() => {
            toast.warning(t('recruitAdmin.questions.confirmRemove'), {
              action: { label: t('recruitAdmin.questions.remove'), onClick: onDelete },
            });
          }}
          className="rounded-md p-1.5 text-[var(--dash-text-muted)] hover:bg-[var(--dash-hover)] hover:text-red-400"
        >
          <Trash2 className="h-3.5 w-3.5" />
        </button>
      </div>

      {(field.kind === 'short_text' || field.kind === 'long_text' || field.kind === 'url') && (
        <div className="mt-2">
          <input
            value={placeholder}
            onChange={(e) => setPlaceholder(e.target.value)}
            onBlur={commit}
            className="w-full rounded-md border bg-[var(--dash-hover)] px-2.5 py-1.5 text-xs focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[var(--dash-text)]"
            style={{ borderColor: 'var(--recruit-admin-border-strong)' }}
            placeholder={t('recruitAdmin.questions.placeholderPlaceholder')}
          />
        </div>
      )}

      {hasOptions && (
        <div className="mt-2 space-y-1.5">
          {options.map((opt, i) => (
            <div key={i} className="flex gap-2">
              <input
                value={opt}
                onChange={(e) => {
                  const next = options.map((x, j) => (i === j ? e.target.value : x));
                  setOptions(next);
                }}
                onBlur={commit}
                className="min-w-0 flex-1 rounded-md border bg-[var(--dash-hover)] px-2.5 py-1.5 text-xs focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[var(--dash-text)]"
                style={{ borderColor: 'var(--recruit-admin-border-strong)' }}
                placeholder={t('recruitAdmin.questions.optionPlaceholder', { number: i + 1 })}
              />
              <button
                type="button"
                onClick={() => {
                  const next = options.filter((_, j) => j !== i);
                  setOptions(next);
                  onSave({
                    id: field.id,
                    careerId: field.careerId,
                    kind: field.kind,
                    label,
                    placeholder,
                    required,
                    optionsJson: next.length > 0 ? JSON.stringify(next) : '',
                    position: field.position,
                  });
                }}
                className="rounded-md p-1.5 text-[var(--dash-text-muted)] hover:bg-[var(--dash-hover)] hover:text-red-400"
              >
                <Trash2 className="h-3.5 w-3.5" />
              </button>
            </div>
          ))}
          <button
            type="button"
            onClick={() => {
              const next = [...options, ''];
              setOptions(next);
            }}
            className="inline-flex items-center gap-1 rounded-md border border-dashed border-[var(--dash-border)] px-2.5 py-1 text-xs text-[var(--dash-text-muted)] hover:bg-[var(--dash-hover)]"
          >
            <Plus className="h-3 w-3" />
            {t('recruitAdmin.questions.addOption')}
          </button>
        </div>
      )}
    </li>
  );
};

function parseOptions(json: string): string[] {
  if (!json) return [];
  try {
    const parsed = JSON.parse(json);
    return Array.isArray(parsed) ? parsed.map(String) : [];
  } catch {
    return [];
  }
}

export default FormFieldsEditor;
