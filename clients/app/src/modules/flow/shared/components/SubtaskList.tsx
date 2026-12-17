import React, { useRef, useState } from 'react';
import { Plus, Check, MoreHorizontal, Pencil, Trash2 } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from '@voxire/ui';
import { Subtask } from '../stores/flowStore';
import ConfirmDialog from './ConfirmDialog';

interface SubtaskListProps {
  subtasks: Subtask[];
  onToggle: (id: string) => void;
  onAdd: (title: string) => void;
  /** Opens the subtask in the task panel. Without it the title is plain text. */
  onOpen?: (id: string) => void;
  /** Saves a new title. Without it the row menu has no Rename. */
  onRename?: (id: string, title: string) => void;
  /** Deletes the subtask after the user confirms. Without it the row menu has no Delete. */
  onDelete?: (id: string) => void;
  disabled?: boolean;
  /** False drops the add field where no task can be added; the rows stay editable. */
  canAdd?: boolean;
}

export const SubtaskList: React.FC<SubtaskListProps> = ({
  subtasks,
  onToggle,
  onAdd,
  onOpen,
  onRename,
  onDelete,
  disabled,
  canAdd = true,
}) => {
  const { t } = useTranslation();
  const [newTitle, setNewTitle] = useState('');
  const [editingId, setEditingId] = useState<string | null>(null);
  const [draft, setDraft] = useState('');
  const [deleting, setDeleting] = useState<Subtask | null>(null);
  // Radix returns focus to the menu trigger when the menu closes, which would
  // blur the rename input the moment it mounts. Run the chosen action only
  // after that focus move, the same way the board's column menu does.
  const afterClose = useRef<(() => void) | null>(null);
  const completed = subtasks.filter((s) => s.completed).length;
  const pct = subtasks.length > 0 ? Math.round((completed / subtasks.length) * 100) : 0;
  const hasMenu = !disabled && (onRename || onDelete);

  const submit = () => {
    if (disabled || !newTitle.trim()) return;
    onAdd(newTitle.trim());
    setNewTitle('');
  };

  const startRename = (s: Subtask) => {
    setDraft(s.title);
    setEditingId(s.id);
  };

  const commitRename = (s: Subtask) => {
    const next = draft.trim();
    setEditingId(null);
    if (next && next !== s.title) onRename?.(s.id, next);
  };

  return (
    <div>
      {subtasks.length > 0 && (
        <>
          <div className="flex items-center gap-2 mb-2">
            <span className="text-flow-meta" style={{ color: 'var(--flow-text-muted)' }}>
              {t('flow.taskDetail.subtaskCount', { done: completed, total: subtasks.length })}
            </span>
            <div
              className="flex-1 h-1 rounded-full overflow-hidden"
              style={{ background: 'var(--flow-hover)' }}
            >
              <div
                className="h-full transition-all"
                style={{ width: `${pct}%`, background: 'var(--flow-action-bg)' }}
              />
            </div>
            <span className="text-flow-meta" style={{ color: 'var(--flow-text-dim)' }}>
              {pct}%
            </span>
          </div>
          <ul className="space-y-1">
            {subtasks.map((s) => (
              <li
                key={s.id}
                className="group flex items-center gap-1 rounded-sm hover:bg-[var(--flow-hover)] transition-colors"
              >
                <button
                  type="button"
                  role="checkbox"
                  aria-checked={s.completed}
                  aria-label={t('flow.taskDetail.subtaskToggle', { title: s.title })}
                  onClick={() => onToggle(s.id)}
                  disabled={disabled}
                  className="flow-focus flex h-11 w-11 shrink-0 items-center justify-center rounded-sm disabled:opacity-60 disabled:cursor-not-allowed md:h-7 md:w-7"
                >
                  <span
                    className="h-4 w-4 rounded-sm flex items-center justify-center"
                    style={{
                      border: '1px solid var(--flow-border)',
                      background: s.completed ? 'var(--accent)' : 'transparent',
                    }}
                  >
                    {s.completed && (
                      <Check size={10} color="var(--dash-on-accent)" strokeWidth={3} />
                    )}
                  </span>
                </button>

                {editingId === s.id ? (
                  <input
                    autoFocus
                    dir="auto"
                    value={draft}
                    aria-label={t('flow.taskDetail.subtaskRenameLabel')}
                    onChange={(e) => setDraft(e.target.value)}
                    onBlur={() => commitRename(s)}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter') {
                        e.preventDefault();
                        commitRename(s);
                      } else if (e.key === 'Escape') {
                        e.preventDefault();
                        e.stopPropagation();
                        setEditingId(null);
                      }
                    }}
                    className="flex-1 min-w-0 rounded-sm bg-transparent px-1 py-1 text-base md:text-flow-meta"
                    style={{
                      color: 'var(--flow-text)',
                      border: '1px solid var(--flow-border-control)',
                    }}
                  />
                ) : onOpen ? (
                  <button
                    type="button"
                    dir="auto"
                    onClick={() => onOpen(s.id)}
                    className="flow-focus flex-1 min-w-0 min-h-11 truncate rounded-sm px-1 text-start text-flow-meta hover:underline md:min-h-7"
                    style={{
                      color: s.completed ? 'var(--flow-text-dim)' : 'var(--flow-text)',
                      textDecoration: s.completed ? 'line-through' : undefined,
                    }}
                  >
                    {s.title}
                  </button>
                ) : (
                  <span
                    dir="auto"
                    className="flex-1 min-w-0 truncate px-1 text-flow-meta"
                    style={{
                      color: s.completed ? 'var(--flow-text-dim)' : 'var(--flow-text)',
                      textDecoration: s.completed ? 'line-through' : undefined,
                    }}
                  >
                    {s.title}
                  </span>
                )}

                {hasMenu && editingId !== s.id && (
                  <DropdownMenu>
                    <DropdownMenuTrigger
                      aria-label={t('flow.taskDetail.subtaskMenu', { title: s.title })}
                      className="flow-focus flex h-11 w-11 shrink-0 items-center justify-center rounded-sm text-[var(--flow-text-dim)] hover:bg-[var(--flow-hover)] md:h-7 md:w-7"
                    >
                      <MoreHorizontal size={13} aria-hidden="true" />
                    </DropdownMenuTrigger>
                    <DropdownMenuContent
                      align="end"
                      className="min-w-[160px]"
                      onCloseAutoFocus={(event) => {
                        const run = afterClose.current;
                        if (!run) return;
                        afterClose.current = null;
                        event.preventDefault();
                        run();
                      }}
                      style={{
                        background: 'var(--flow-card)',
                        border: '1px solid var(--flow-border)',
                        boxShadow: 'var(--flow-shadow)',
                      }}
                    >
                      {onRename && (
                        <DropdownMenuItem
                          className="text-flow-meta"
                          style={{ color: 'var(--flow-text)' }}
                          onSelect={() => {
                            afterClose.current = () => startRename(s);
                          }}
                        >
                          <Pencil size={13} aria-hidden="true" />
                          {t('flow.taskDetail.subtaskRename')}
                        </DropdownMenuItem>
                      )}
                      {onDelete && (
                        <DropdownMenuItem
                          className="text-flow-meta"
                          style={{ color: 'var(--flow-danger-fg)' }}
                          onSelect={() => {
                            afterClose.current = () => setDeleting(s);
                          }}
                        >
                          <Trash2 size={13} aria-hidden="true" />
                          {t('flowCommon.delete')}
                        </DropdownMenuItem>
                      )}
                    </DropdownMenuContent>
                  </DropdownMenu>
                )}
              </li>
            ))}
          </ul>
        </>
      )}

      {canAdd && (
        <div className="flex items-center gap-2 mt-2">
          <Plus size={12} style={{ color: 'var(--flow-text-dim)' }} />
          <input
            value={newTitle}
            onChange={(e) => setNewTitle(e.target.value)}
            onKeyDown={(e) => e.key === 'Enter' && submit()}
            placeholder={t('flow.taskDetail.subtaskAddPlaceholder')}
            disabled={disabled}
            className="flex-1 bg-transparent text-flow-meta disabled:opacity-60"
            style={{ color: 'var(--flow-text)' }}
          />
        </div>
      )}

      {onDelete && (
        <ConfirmDialog
          open={deleting !== null}
          onOpenChange={(open) => {
            if (!open) setDeleting(null);
          }}
          title={t('flow.taskDetail.subtaskDeleteTitle')}
          description={
            <>
              {t('flow.taskMenu.deleteConfirmPrefix')} <strong>{deleting?.title}</strong>
              {t('flow.taskMenu.deleteConfirmSuffix')}
            </>
          }
          confirmLabel={t('flowCommon.delete')}
          cancelLabel={t('flowCommon.cancel')}
          onConfirm={() => {
            if (!deleting) return;
            onDelete(deleting.id);
            setDeleting(null);
          }}
        />
      )}
    </div>
  );
};

export default SubtaskList;
