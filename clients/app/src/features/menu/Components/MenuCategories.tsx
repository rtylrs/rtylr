import { GuideBeside } from '../../../shared/components/GuideBeside';
import React, { useId, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useQueryClient } from '@tanstack/react-query';
import { toast } from 'sonner';
import { ChevronDown, ChevronUp, Folder, Pencil, Trash2 } from 'lucide-react';
import { canEffectiveAccess } from '@voxire/permissions';
import type { PermissionKey } from '@voxire/types';
import { ApiError } from '@voxire/voxie/erp/category/v1/client';
import {
  useCategories,
  useCreateCategory,
  useDeleteCategory,
  useReorderCategories,
  useUpdateCategory,
  type Category,
} from '../../../modules/erp/features/categories/useCategories';
import { useUserStore } from '../../../shared/stores/userStore';
import { Button, Input, Label } from '../../../shared/components/ui';
import { ConfirmDialog } from '../../../shared/components/dash';

/** The width of erp_categories.name; the server refuses longer names. */
export const MAX_CATEGORY_NAME_LENGTH = 255;

const MENU_EDIT: PermissionKey = 'menu:menus:edit';

/** A category as listed: the server always sends its id. */
type SavedCategory = Category & { id: string };

const isSaved = (category: Category): category is SavedCategory => Boolean(category.id);

type ErrorKey =
  | 'required'
  | 'tooLong'
  | 'taken'
  | 'notFound'
  | 'forbidden'
  | 'saveFailed'
  | 'deleteFailed'
  | 'listChanged'
  | 'reorderFailed';

function nameProblem(name: string, categories: Category[], ownId?: string): ErrorKey | null {
  const trimmed = name.trim();
  if (!trimmed) return 'required';
  if ([...trimmed].length > MAX_CATEGORY_NAME_LENGTH) return 'tooLong';
  const wanted = trimmed.toLocaleLowerCase();
  const clash = categories.some(
    (category) =>
      category.id !== ownId && (category.name ?? '').trim().toLocaleLowerCase() === wanted
  );
  return clash ? 'taken' : null;
}

function serverProblem(error: unknown, fallback: ErrorKey): ErrorKey {
  if (!(error instanceof ApiError)) return fallback;
  if (error.code === 'category_name_taken') return 'taken';
  if (error.code === 'category_list_changed') return 'listChanged';
  if (error.statusCode === 404) return 'notFound';
  if (error.statusCode === 403) return 'forbidden';
  return fallback;
}

const ERROR_STYLE: React.CSSProperties = { color: 'var(--status-cancelled)' };

const MenuCategories: React.FC = () => {
  const { t } = useTranslation();
  const formId = useId();
  const queryClient = useQueryClient();
  const access = useUserStore((state) => state.user?.effectiveAccess);
  // Menu editors manage categories as well as ERP catalogue staff; the server
  // checks the same pairs.
  const can = (erpPermission: PermissionKey) =>
    canEffectiveAccess(access, MENU_EDIT) ||
    canEffectiveAccess(access, 'menu:categories:edit') ||
    canEffectiveAccess(access, erpPermission);
  const canCreate = can('erp:products:create');
  const canRename = can('erp:products:edit');
  const canDelete = can('erp:products:delete');

  const { data, isLoading, isError, refetch, isFetching } = useCategories();
  const categories = (data ?? []).filter(isSaved);
  const createMutation = useCreateCategory();
  const updateMutation = useUpdateCategory();
  const deleteMutation = useDeleteCategory();
  const reorderMutation = useReorderCategories();
  // Reordering is an edit of the categories, as a rename is.
  const canReorder = canRename;

  const nameRef = useRef<HTMLInputElement>(null);
  const [newName, setNewName] = useState('');
  const [createError, setCreateError] = useState<ErrorKey | null>(null);
  const [editing, setEditing] = useState<{ id: string; name: string } | null>(null);
  const [editError, setEditError] = useState<ErrorKey | null>(null);
  const [pendingDelete, setPendingDelete] = useState<SavedCategory | null>(null);
  const [listError, setListError] = useState<ErrorKey | null>(null);

  const message = (key: ErrorKey): string => {
    switch (key) {
      case 'required':
        return t('menu.categories.errors.required');
      case 'tooLong':
        return t('menu.categories.errors.tooLong', { max: MAX_CATEGORY_NAME_LENGTH });
      case 'taken':
        return t('menu.categories.errors.taken');
      case 'notFound':
        return t('menu.categories.errors.notFound');
      case 'forbidden':
        return t('menu.categories.errors.forbidden');
      case 'saveFailed':
        return t('menu.categories.errors.saveFailed');
      case 'deleteFailed':
        return t('menu.categories.errors.deleteFailed');
      case 'listChanged':
        return t('menu.categories.errors.listChanged');
      case 'reorderFailed':
        return t('menu.categories.errors.reorderFailed');
    }
  };

  // A category that is gone, a name taken or a list changed meanwhile means
  // the list is stale.
  const refreshAfter = (problem: ErrorKey) => {
    if (problem === 'notFound' || problem === 'taken' || problem === 'listChanged') {
      void queryClient.invalidateQueries({ queryKey: ['categories'] });
    }
  };

  const handleCreate = async (event: React.FormEvent) => {
    event.preventDefault();
    if (createMutation.isPending) return;
    const problem = nameProblem(newName, categories);
    setCreateError(problem);
    if (problem) {
      nameRef.current?.focus();
      return;
    }
    const name = newName.trim();
    try {
      await createMutation.mutateAsync({ name, description: '' });
      setNewName('');
      toast.success(t('menu.categories.created', { name }));
    } catch (error) {
      const failure = serverProblem(error, 'saveFailed');
      setCreateError(failure);
      refreshAfter(failure);
    }
  };

  const handleRename = async (category: SavedCategory) => {
    if (!editing || updateMutation.isPending) return;
    const problem = nameProblem(editing.name, categories, category.id);
    setEditError(problem);
    if (problem) return;
    try {
      await updateMutation.mutateAsync({
        id: category.id,
        body: { name: editing.name.trim(), description: category.description ?? '' },
      });
      setEditing(null);
      toast.success(t('menu.categories.renamed'));
    } catch (error) {
      const failure = serverProblem(error, 'saveFailed');
      setEditError(failure);
      refreshAfter(failure);
    }
  };

  const handleDelete = async () => {
    if (!pendingDelete) return;
    setListError(null);
    try {
      await deleteMutation.mutateAsync(pendingDelete.id);
      toast.success(t('menu.categories.deleted'));
    } catch (error) {
      const failure = serverProblem(error, 'deleteFailed');
      setListError(failure);
      refreshAfter(failure);
    }
  };

  const move = async (index: number, by: -1 | 1) => {
    const target = index + by;
    if (reorderMutation.isPending || target < 0 || target >= categories.length) return;
    const ordered = [...categories];
    [ordered[index], ordered[target]] = [ordered[target], ordered[index]];
    setListError(null);
    try {
      await reorderMutation.mutateAsync(ordered);
    } catch (error) {
      const failure = serverProblem(error, 'reorderFailed');
      setListError(failure);
      refreshAfter(failure);
    }
  };

  const startEditing = (category: SavedCategory) => {
    setEditError(null);
    setEditing({ id: category.id, name: category.name ?? '' });
  };

  const renderRow = (category: SavedCategory, index: number) => {
    const name = category.name ?? '';
    const isEditing = editing?.id === category.id;
    const editErrorId = `${formId}-edit-error`;
    return (
      <li
        key={category.id}
        className="flex flex-col gap-2 py-3 sm:flex-row sm:items-center"
        style={{ borderTop: '1px solid var(--dash-border)' }}
      >
        {isEditing && editing ? (
          <form
            className="flex w-full flex-col gap-2 sm:flex-row sm:items-start"
            noValidate
            onSubmit={(event) => {
              event.preventDefault();
              void handleRename(category);
            }}
          >
            <div className="min-w-0 flex-1">
              <Input
                aria-label={t('menu.categories.renameLabel', { name })}
                value={editing.name}
                autoFocus
                aria-invalid={editError ? true : undefined}
                aria-describedby={editError ? editErrorId : undefined}
                onChange={(event) => setEditing({ id: category.id, name: event.target.value })}
                onKeyDown={(event) => {
                  if (event.key === 'Escape') setEditing(null);
                }}
              />
              {editError ? (
                <p id={editErrorId} role="alert" className="mt-1 text-xs" style={ERROR_STYLE}>
                  {message(editError)}
                </p>
              ) : null}
            </div>
            <div className="flex gap-2">
              <Button type="submit" size="sm" disabled={updateMutation.isPending}>
                {t('menu.categories.save')}
              </Button>
              <Button type="button" size="sm" variant="ghost" onClick={() => setEditing(null)}>
                {t('menu.categories.cancel')}
              </Button>
            </div>
          </form>
        ) : (
          <>
            <div className="flex min-w-0 flex-1 items-center gap-3">
              <Folder size={16} aria-hidden="true" style={{ color: 'var(--dash-text-muted)' }} />
              <div className="min-w-0">
                <p className="truncate text-sm font-medium text-primary">{name}</p>
                {category.description ? (
                  <p className="truncate text-xs" style={{ color: 'var(--dash-text-muted)' }}>
                    {category.description}
                  </p>
                ) : null}
              </div>
            </div>
            {canRename || canDelete ? (
              <div className="flex flex-wrap gap-2">
                {canReorder && categories.length > 1 ? (
                  <>
                    <Button
                      type="button"
                      size="sm"
                      variant="outline"
                      aria-label={t('menu.categories.moveUp', { name })}
                      title={t('menu.categories.moveUp', { name })}
                      disabled={index === 0 || reorderMutation.isPending}
                      onClick={() => void move(index, -1)}
                    >
                      <ChevronUp size={14} aria-hidden="true" />
                    </Button>
                    <Button
                      type="button"
                      size="sm"
                      variant="outline"
                      aria-label={t('menu.categories.moveDown', { name })}
                      title={t('menu.categories.moveDown', { name })}
                      disabled={index === categories.length - 1 || reorderMutation.isPending}
                      onClick={() => void move(index, 1)}
                    >
                      <ChevronDown size={14} aria-hidden="true" />
                    </Button>
                  </>
                ) : null}
                {canRename ? (
                  <Button
                    type="button"
                    size="sm"
                    variant="outline"
                    aria-label={t('menu.categories.renameAria', { name })}
                    onClick={() => startEditing(category)}
                  >
                    <Pencil size={14} aria-hidden="true" />
                    <span>{t('menu.categories.rename')}</span>
                  </Button>
                ) : null}
                {canDelete ? (
                  <Button
                    type="button"
                    size="sm"
                    variant="outline"
                    aria-label={t('menu.categories.deleteAria', { name })}
                    onClick={() => {
                      setListError(null);
                      setPendingDelete(category);
                    }}
                  >
                    <Trash2 size={14} aria-hidden="true" />
                    <span>{t('menu.categories.delete')}</span>
                  </Button>
                ) : null}
              </div>
            ) : null}
          </>
        )}
      </li>
    );
  };

  const titleId = `${formId}-title`;
  const nameId = `${formId}-name`;
  const createErrorId = `${formId}-create-error`;

  return (
    <section
      aria-labelledby={titleId}
      className="space-y-4 rounded-xl border p-4"
      style={{ background: 'var(--dash-card)', borderColor: 'var(--dash-border)' }}
    >
      <div>
        <GuideBeside
          guide="menu.items.categories"
          enabled={canCreate || canRename || canDelete}
          className="min-h-11 gap-4 pe-4"
        >
          <h2 id={titleId} className="text-lg font-semibold text-primary">
            {t('menu.categories.title')}
          </h2>
        </GuideBeside>
        <p className="mt-1 text-sm" style={{ color: 'var(--dash-text-muted)' }}>
          {t('menu.categories.description')}
        </p>
      </div>

      {canCreate ? (
        <form
          className="flex flex-col gap-2 sm:flex-row sm:items-end"
          noValidate
          onSubmit={handleCreate}
        >
          <div className="min-w-0 flex-1">
            <Label htmlFor={nameId}>{t('menu.categories.nameLabel')}</Label>
            <Input
              id={nameId}
              ref={nameRef}
              value={newName}
              placeholder={t('menu.categories.namePlaceholder')}
              aria-invalid={createError ? true : undefined}
              aria-describedby={createError ? createErrorId : undefined}
              onChange={(event) => {
                setNewName(event.target.value);
                if (createError) setCreateError(null);
              }}
            />
          </div>
          <Button type="submit" disabled={createMutation.isPending}>
            {t('menu.categories.add')}
          </Button>
        </form>
      ) : !canRename && !canDelete ? (
        <p className="text-sm" style={{ color: 'var(--dash-text-muted)' }}>
          {t('menu.categories.readOnly')}
        </p>
      ) : null}
      {createError ? (
        <p id={createErrorId} role="alert" className="text-xs" style={ERROR_STYLE}>
          {message(createError)}
        </p>
      ) : null}
      {listError ? (
        <p role="alert" className="text-xs" style={ERROR_STYLE}>
          {message(listError)}
        </p>
      ) : null}

      {isLoading ? (
        <p className="text-sm" role="status" style={{ color: 'var(--dash-text-muted)' }}>
          {t('menu.categories.loading')}
        </p>
      ) : isError ? (
        <div className="space-y-2">
          <p className="text-sm" style={ERROR_STYLE}>
            {t('menu.categories.loadFailed')}
          </p>
          <Button
            type="button"
            size="sm"
            variant="outline"
            disabled={isFetching}
            onClick={() => void refetch()}
          >
            {t('menu.categories.retry')}
          </Button>
        </div>
      ) : categories.length === 0 ? (
        <div data-empty-state className="space-y-3 py-4 text-center">
          <p className="text-sm font-medium text-primary">{t('menu.categories.emptyTitle')}</p>
          <p className="text-sm" style={{ color: 'var(--dash-text-muted)' }}>
            {t('menu.categories.emptyDescription')}
          </p>
          {canCreate ? (
            <Button type="button" size="sm" onClick={() => nameRef.current?.focus()}>
              {t('menu.categories.add')}
            </Button>
          ) : null}
        </div>
      ) : (
        <ul aria-labelledby={titleId}>{categories.map(renderRow)}</ul>
      )}

      <ConfirmDialog
        guide="menu.items.remove"
        guideEnabled={canDelete}
        open={pendingDelete !== null}
        onOpenChange={(open) => {
          if (!open) setPendingDelete(null);
        }}
        title={t('menu.categories.confirmDeleteTitle', { name: pendingDelete?.name ?? '' })}
        description={t('menu.categories.confirmDeleteBody')}
        confirmLabel={t('menu.categories.delete')}
        destructive
        isLoading={deleteMutation.isPending}
        onConfirm={handleDelete}
      />
    </section>
  );
};

export default MenuCategories;
