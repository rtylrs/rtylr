import { GuideBeside } from '../../../../../shared/components/GuideBeside';
import React, { useLayoutEffect, useMemo, useRef, useState } from 'react';
import {
  AlertCircle,
  Check,
  ChevronDown,
  ChevronUp,
  Eye,
  EyeOff,
  Link as LinkIcon,
  PanelLeft,
  Pencil,
  Plus,
  RotateCcw,
  Trash2,
  X,
} from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useProjects } from '../../projects/useProjects';
import { ListLoadFailed } from '../../../shared/components/ListLoadFailed';
import { ACCENT_DEFAULT } from '../../../shared/lib/colorUtils';
import { cn } from '../../../shared/lib/utils';
import {
  createDefaultSidebarPreferences,
  updatePreferencesCopy,
  useSidebarPreferences,
  type SidebarGroupPreference,
  type SidebarIconKey,
  type SidebarItemPreference,
  type SidebarPreferences,
} from '../../../shared/lib/sidebarPreferences';

const INTERNAL_ROUTES = [
  ['/flow/inbox', 'flowNav.inbox'],
  ['/flow/my-issues', 'flow.shell.myTasks'],
  ['/flow/team-tasks', 'flow.shell.teamTasks'],
  ['/flow/today', 'flowNav.focusToday'],
  ['/flow/projects', 'flowNav.projects'],
  ['/flow/triage', 'flow.shell.triage'],
  ['/flow/roadmap', 'flow.shell.roadmap'],
  ['/flow/cycles', 'flow.shell.cycles'],
  ['/flow/milestones', 'flow.shell.milestones'],
  ['/flow/timeline', 'flow.shell.timeline'],
  ['/flow/calendar', 'flow.shell.calendar'],
  ['/flow/views', 'flow.shell.views'],
  ['/flow/archive', 'flow.shell.archive'],
  ['/flow/team', 'flow.shell.workload'],
  ['/flow/insights', 'flow.shell.insights'],
  ['/flow/time', 'flow.time.myDay'],
  ['/flow/time/team', 'flow.time.team'],
  ['/flow/time/reports', 'flow.time.reports'],
  ['/flow/directory', 'flow.directory.heading'],
  ['/flow/presence', 'flow.presence.heading'],
  ['/settings/flow', 'flowNav.settings'],
] as const;

const removeId = (ids: string[], id: string): string[] => ids.filter((entry) => entry !== id);
const iconOptions: SidebarIconKey[] = [
  'layout-grid',
  'list-todo',
  'calendar',
  'clock',
  'eye',
  'map',
  'users',
];

const moveGroupInPreferences = (
  current: SidebarPreferences,
  groupId: string,
  offset: number
): SidebarPreferences => {
  const next = updatePreferencesCopy(current);
  const index = next.groupOrder.indexOf(groupId);
  const destination = index + offset;
  if (index < 0 || destination < 0 || destination >= next.groupOrder.length) return next;
  [next.groupOrder[index], next.groupOrder[destination]] = [
    next.groupOrder[destination],
    next.groupOrder[index],
  ];
  return next;
};

/** Swaps an item with its neighbour in the list that holds it: a group, or the top level. */
export const moveItemInPreferences = (
  current: SidebarPreferences,
  itemId: string,
  offset: -1 | 1
): SidebarPreferences => {
  const next = updatePreferencesCopy(current);
  if (next.items.find((item) => item.id === itemId)?.lockedGroup) return next;
  const ids =
    next.groups.find((group) => group.itemIds.includes(itemId))?.itemIds ?? next.topLevelItemIds;
  const index = ids.indexOf(itemId);
  const destination = index + offset;
  if (index < 0 || destination < 0 || destination >= ids.length) return next;
  [ids[index], ids[destination]] = [ids[destination], ids[index]];
  return next;
};

const itemName = (item: SidebarItemPreference, t: (key: string) => string): string =>
  item.kind === 'builtin' ? t(item.label) : item.label;

const iconButton =
  'flex h-11 w-11 shrink-0 items-center justify-center rounded-md hover:bg-[var(--flow-hover)] disabled:cursor-not-allowed disabled:opacity-35 md:h-10 md:w-10';

const ItemRow: React.FC<{
  item: SidebarItemPreference;
  index: number;
  total: number;
  update: (mutator: (draft: SidebarPreferences) => SidebarPreferences) => void;
  announce: (message: string) => void;
}> = ({ item, index, total, update, announce }) => {
  const { t } = useTranslation();
  const upRef = useRef<HTMLButtonElement>(null);
  const downRef = useRef<HTMLButtonElement>(null);
  const pressed = useRef<-1 | 1 | null>(null);
  const focused = useRef<HTMLButtonElement | null>(null);
  const name = itemName(item, t);

  // The row changes place in the page, which drops focus. Put it back on the
  // button that was pressed, or on the other one once the item is at an end.
  // A move that could not be saved goes back without a press, and in a list of
  // two that turns off the button in focus.
  useLayoutEffect(() => {
    if (pressed.current === null) {
      if (focused.current?.disabled) {
        (focused.current === upRef.current ? downRef : upRef).current?.focus();
      }
      return;
    }
    const [first, second] = pressed.current === -1 ? [upRef, downRef] : [downRef, upRef];
    pressed.current = null;
    (first.current?.disabled ? second : first).current?.focus();
  }, [index]);

  const move = (offset: -1 | 1): void => {
    pressed.current = offset;
    update((draft) => moveItemInPreferences(draft, item.id, offset));
    announce(t('flow.status.movedAnnouncement', { name, position: index + offset + 1, total }));
  };
  const trackFocus = (event: React.FocusEvent<HTMLButtonElement>): void => {
    focused.current = event.currentTarget;
  };
  const trackBlur = (): void => {
    focused.current = null;
  };
  // Every move is saved at once, so a key held down must not repeat it.
  const ignoreRepeat = (event: React.KeyboardEvent): void => {
    if (event.repeat) event.preventDefault();
  };

  return (
    <div className="flex min-h-11 items-center gap-2 rounded-lg px-2 hover:bg-[var(--flow-hover)]">
      <span
        dir="auto"
        className="line-clamp-2 min-w-0 flex-1 break-words text-left [[dir='rtl']_&]:text-right text-flow-meta md:block md:truncate"
        style={{ color: item.visible ? 'var(--flow-text)' : 'var(--flow-text-dim)' }}
      >
        {name}
      </span>
      <button
        ref={upRef}
        onFocus={trackFocus}
        onBlur={trackBlur}
        type="button"
        aria-label={t('flow.status.moveUpLabel', { name })}
        disabled={item.lockedGroup || index === 0}
        onClick={() => move(-1)}
        onKeyDown={ignoreRepeat}
        className={iconButton}
        style={{ color: 'var(--flow-text-muted)' }}
      >
        <ChevronUp size={15} aria-hidden="true" />
      </button>
      <button
        ref={downRef}
        onFocus={trackFocus}
        onBlur={trackBlur}
        type="button"
        aria-label={t('flow.status.moveDownLabel', { name })}
        disabled={item.lockedGroup || index === total - 1}
        onClick={() => move(1)}
        onKeyDown={ignoreRepeat}
        className={iconButton}
        style={{ color: 'var(--flow-text-muted)' }}
      >
        <ChevronDown size={15} aria-hidden="true" />
      </button>
      <button
        type="button"
        aria-label={item.visible ? t('flow.sidebar.hideItem') : t('flow.sidebar.showItem')}
        disabled={item.lockedVisibility}
        onClick={() =>
          update((draft) => {
            const next = updatePreferencesCopy(draft);
            const candidate = next.items.find((entry) => entry.id === item.id);
            if (candidate && !candidate.lockedVisibility) candidate.visible = !candidate.visible;
            return next;
          })
        }
        className={iconButton}
        style={{ color: 'var(--flow-text-muted)' }}
      >
        {item.visible ? <Eye size={15} /> : <EyeOff size={15} />}
      </button>
      {item.lockedVisibility && <Check size={14} style={{ color: 'var(--accent)' }} />}
    </div>
  );
};

const GroupEditor: React.FC<{
  group: SidebarGroupPreference;
  preferences: SidebarPreferences;
  update: (mutator: (draft: SidebarPreferences) => SidebarPreferences) => void;
  onMove: (offset: number) => void;
  announce: (message: string) => void;
}> = ({ group, preferences, update, onMove, announce }) => {
  const { t } = useTranslation();
  const [open, setOpen] = useState(true);
  const [editing, setEditing] = useState(false);
  const [deleteConfirm, setDeleteConfirm] = useState(false);
  const [editName, setEditName] = useState(group.label);
  const itemsById = useMemo(
    () =>
      new Map(preferences.items.map((item): [string, SidebarItemPreference] => [item.id, item])),
    [preferences.items]
  );
  const items = group.itemIds
    .map((id) => itemsById.get(id))
    .filter((item): item is SidebarItemPreference => Boolean(item));
  return (
    <section
      className="rounded-xl border p-3"
      style={{ borderColor: 'var(--flow-border)', background: 'var(--flow-surface)' }}
    >
      <div
        className={cn(
          'flex min-h-11 items-center gap-2',
          // Five buttons leave no room for the name on a phone, so it gets its own line.
          group.kind === 'custom' && 'flex-wrap justify-end md:flex-nowrap'
        )}
      >
        <button
          type="button"
          onClick={() => setOpen((value) => !value)}
          className={cn(
            'flex min-h-11 min-w-0 flex-1 items-center gap-2 text-start',
            group.kind === 'custom' && 'basis-full md:basis-0'
          )}
        >
          <PanelLeft size={15} style={{ color: 'var(--accent)' }} />
          {editing ? (
            <input
              autoFocus
              value={editName}
              onChange={(event) => setEditName(event.target.value)}
              onBlur={() => {
                const label = editName.trim();
                if (label)
                  update((draft) => {
                    const next = updatePreferencesCopy(draft);
                    const candidate = next.groups.find((entry) => entry.id === group.id);
                    if (candidate) candidate.label = label;
                    return next;
                  });
                setEditing(false);
              }}
              onKeyDown={(event) => {
                if (event.key === 'Enter') event.currentTarget.blur();
                if (event.key === 'Escape') setEditing(false);
              }}
              className="min-w-0 flex-1 rounded-md border px-2 py-1 text-flow-title"
              style={{
                background: 'var(--flow-input-bg)',
                borderColor: 'var(--flow-border-control)',
                color: 'var(--flow-text)',
              }}
            />
          ) : (
            <span
              className="min-w-0 flex-1 truncate text-flow-body font-semibold"
              style={{ color: 'var(--flow-text)' }}
            >
              {group.kind === 'custom' ? group.label : t(group.label)}
            </span>
          )}
          <ChevronDown
            size={15}
            className={cn('transition-transform', !open && '-rotate-90')}
            style={{ color: 'var(--flow-text-muted)' }}
          />
        </button>
        <button
          type="button"
          aria-label={t('flow.sidebar.moveGroupUp')}
          onClick={() => onMove(-1)}
          className={iconButton}
          style={{ color: 'var(--flow-text-muted)' }}
        >
          ↑
        </button>
        {group.kind === 'custom' && (
          <button
            type="button"
            aria-label={t('flow.sidebar.editGroup')}
            onClick={() => setEditing(true)}
            className={iconButton}
            style={{ color: 'var(--flow-text-muted)' }}
          >
            <Pencil size={15} />
          </button>
        )}
        <button
          type="button"
          aria-label={t('flow.sidebar.moveGroupDown')}
          onClick={() => onMove(1)}
          className={iconButton}
          style={{ color: 'var(--flow-text-muted)' }}
        >
          ↓
        </button>
        <button
          type="button"
          aria-label={group.visible ? t('flow.sidebar.hideGroup') : t('flow.sidebar.showGroup')}
          disabled={group.lockedVisibility}
          onClick={() =>
            update((draft) => {
              const next = updatePreferencesCopy(draft);
              const candidate = next.groups.find((entry) => entry.id === group.id);
              if (candidate && !candidate.lockedVisibility) candidate.visible = !candidate.visible;
              return next;
            })
          }
          className={iconButton}
          style={{ color: 'var(--flow-text-muted)' }}
        >
          {group.visible ? <Eye size={15} /> : <EyeOff size={15} />}
        </button>
        {group.kind === 'custom' && (
          <button
            type="button"
            aria-label={t('flow.sidebar.deleteGroup')}
            onClick={() => setDeleteConfirm((value) => !value)}
            className={iconButton}
            style={{ color: 'var(--flow-text-muted)' }}
          >
            <Trash2 size={15} />
          </button>
        )}
      </div>
      {deleteConfirm && group.kind === 'custom' && (
        <div
          className="mt-2 flex flex-wrap items-center gap-2 rounded-lg border p-2"
          style={{ borderColor: 'var(--flow-border)' }}
        >
          <span className="me-auto text-flow-meta" style={{ color: 'var(--flow-text-muted)' }}>
            {t('flow.sidebar.deleteGroup')}
          </span>
          <button
            type="button"
            onClick={() => {
              update((draft) => {
                const next = updatePreferencesCopy(draft);
                next.groups = next.groups.filter((entry) => entry.id !== group.id);
                next.groupOrder = removeId(next.groupOrder, group.id);
                next.items = next.items.map((item) =>
                  item.groupId === group.id ? { ...item, groupId: undefined } : item
                );
                next.topLevelItemIds.push(
                  ...group.itemIds.filter((id) => !next.topLevelItemIds.includes(id))
                );
                return next;
              });
              setDeleteConfirm(false);
            }}
            className="min-h-10 rounded-md px-2 text-flow-meta hover:bg-[var(--flow-hover)]"
            style={{ color: 'var(--flow-text)' }}
          >
            {t('flow.sidebar.moveItemsToTop')}
          </button>
          <button
            type="button"
            onClick={() => {
              update((draft) => {
                const next = updatePreferencesCopy(draft);
                const removed = new Set(group.itemIds);
                next.groups = next.groups.filter((entry) => entry.id !== group.id);
                next.groupOrder = removeId(next.groupOrder, group.id);
                next.items = next.items.filter((item) => !removed.has(item.id));
                next.topLevelItemIds = next.topLevelItemIds.filter((id) => !removed.has(id));
                return next;
              });
              setDeleteConfirm(false);
            }}
            className="min-h-10 rounded-md px-2 text-flow-meta hover:bg-[var(--flow-hover)]"
            style={{ color: 'var(--flow-text-muted)' }}
          >
            {t('flow.sidebar.deleteGroupAndItems')}
          </button>
        </div>
      )}
      {editing && group.kind === 'custom' && (
        <div
          className="mt-2 flex flex-wrap items-center gap-2 border-t pt-2"
          style={{ borderColor: 'var(--flow-border)' }}
        >
          <label
            className="flex min-h-10 items-center gap-2 text-flow-meta"
            style={{ color: 'var(--flow-text-muted)' }}
          >
            <input
              type="color"
              value={group.color ?? ACCENT_DEFAULT}
              onChange={(event) =>
                update((draft) => {
                  const next = updatePreferencesCopy(draft);
                  const candidate = next.groups.find((entry) => entry.id === group.id);
                  if (candidate) candidate.color = event.target.value;
                  return next;
                })
              }
              className="h-8 w-8 rounded-md border-0 p-0"
            />
            {t('flow.sidebar.groupColor')}
          </label>
          <label
            className="flex min-h-10 items-center gap-2 text-flow-meta"
            style={{ color: 'var(--flow-text-muted)' }}
          >
            {t('flow.sidebar.groupIcon')}
            <select
              value={group.icon}
              onChange={(event) =>
                update((draft) => {
                  const next = updatePreferencesCopy(draft);
                  const candidate = next.groups.find((entry) => entry.id === group.id);
                  if (candidate) candidate.icon = event.target.value as SidebarIconKey;
                  return next;
                })
              }
              className="min-h-10 rounded-md border px-2 text-flow-title"
              style={{
                background: 'var(--flow-input-bg)',
                borderColor: 'var(--flow-border-control)',
                color: 'var(--flow-text)',
              }}
            >
              {iconOptions.map((icon) => (
                <option key={icon} value={icon}>
                  {icon}
                </option>
              ))}
            </select>
          </label>
        </div>
      )}
      {open && (
        <div className="mt-2 space-y-1 border-t pt-2" style={{ borderColor: 'var(--flow-border)' }}>
          {items.map((item, index) => (
            <ItemRow
              key={item.id}
              item={item}
              index={index}
              total={items.length}
              update={update}
              announce={announce}
            />
          ))}
          {items.length === 0 && (
            <p className="px-2 py-2 text-flow-meta" style={{ color: 'var(--flow-text-dim)' }}>
              {t('flow.sidebar.emptyGroup')}
            </p>
          )}
        </div>
      )}
    </section>
  );
};

const SidebarSettingsSection: React.FC = () => {
  const { t } = useTranslation();
  const { preferences, update, isLoading, hasLoadFailed, reload } = useSidebarPreferences();
  const { data: projects = [] } = useProjects();
  const [newGroupName, setNewGroupName] = useState('');
  const [groupError, setGroupError] = useState<string | null>(null);
  const [linkLabel, setLinkLabel] = useState('');
  const [linkUrl, setLinkUrl] = useState('');
  const [selectedRoute, setSelectedRoute] = useState<string>(INTERNAL_ROUTES[0][0]);
  const [linkMode, setLinkMode] = useState<'route' | 'external'>('route');
  const [linkError, setLinkError] = useState<string | null>(null);
  const [dialog, setDialog] = useState<'group' | 'link' | null>(null);
  const [announcement, setAnnouncement] = useState('');

  const groups = preferences.groupOrder
    .map((id) => preferences.groups.find((group) => group.id === id))
    .filter((group): group is SidebarGroupPreference => Boolean(group));
  const topItems = preferences.topLevelItemIds
    .map((id) => preferences.items.find((item) => item.id === id))
    .filter((item): item is SidebarItemPreference => Boolean(item));
  const createGroup = (): void => {
    const label = newGroupName.trim();
    if (!label) {
      setGroupError(t('flow.sidebar.groupNameRequired'));
      return;
    }
    setGroupError(null);
    update((draft) => {
      const next = updatePreferencesCopy(draft);
      const id = `custom:${crypto.randomUUID()}`;
      next.groups.push({
        id,
        kind: 'custom',
        label,
        icon: 'layout-grid',
        itemIds: [],
        visible: true,
        collapsed: false,
      });
      next.groupOrder.push(id);
      return next;
    });
    setNewGroupName('');
    setGroupError(null);
    setDialog(null);
  };
  const createLink = (): void => {
    const label = linkLabel.trim();
    const url = linkMode === 'route' ? selectedRoute : linkUrl.trim();
    if (!label) {
      setLinkError(t('flow.sidebar.shortcutNameRequired'));
      return;
    }
    if (!url) {
      setLinkError(t('flow.sidebar.shortcutDestinationRequired'));
      return;
    }
    if (linkMode === 'external' && !/^https:\/\//.test(url)) {
      setLinkError(t('flow.sidebar.externalLinkInvalid'));
      return;
    }
    setLinkError(null);
    update((draft) => {
      const next = updatePreferencesCopy(draft);
      const id = `custom:link:${crypto.randomUUID()}`;
      next.items.push({
        id,
        kind: 'custom-link',
        label,
        icon: 'link' as SidebarIconKey,
        route: linkMode === 'route' ? url : undefined,
        url: linkMode === 'external' ? url : undefined,
        openInNewTab: linkMode === 'external',
        visible: true,
      });
      next.topLevelItemIds.push(id);
      return next;
    });
    setLinkLabel('');
    setLinkUrl('');
    setDialog(null);
  };
  const pinProject = (projectId: string): void =>
    update((draft) => {
      const next = updatePreferencesCopy(draft);
      const project = projects.find((entry) => entry.id === projectId);
      if (!project || next.items.some((item) => item.id === `project:${project.id}`)) return next;
      next.items.push({
        id: `project:${project.id}`,
        kind: 'project',
        label: project.name,
        route: `/flow/p/${project.id}`,
        icon: 'layout-grid',
        color: project.color,
        sourceId: project.id,
        visible: true,
      });
      next.topLevelItemIds.push(`project:${project.id}`);
      return next;
    });

  if (isLoading)
    return (
      <div className="p-6 text-flow-meta" style={{ color: 'var(--flow-text-muted)' }}>
        {t('flow.shell.loading')}
      </div>
    );
  const heading = (
    <div>
      <GuideBeside guide="flow.settings.sidebar" className="gap-4 pe-3.5">
        <h2 className="text-flow-title font-semibold" style={{ color: 'var(--flow-text)' }}>
          {t('flow.sidebar.title')}
        </h2>
      </GuideBeside>
      <p className="mt-1 max-w-2xl text-flow-meta" style={{ color: 'var(--flow-text-muted)' }}>
        {t('flow.sidebar.subtitle')}
      </p>
    </div>
  );
  if (hasLoadFailed)
    return (
      <div className="flex flex-col gap-6 sm:p-6">
        {heading}
        <ListLoadFailed onRetry={reload} />
      </div>
    );
  return (
    <div className="flex flex-col gap-6 sm:p-6">
      <p role="status" className="sr-only">
        {announcement}
      </p>
      <div className="flex flex-wrap items-start justify-between gap-3">
        {heading}
        <button
          type="button"
          onClick={() => update(() => createDefaultSidebarPreferences())}
          className="flex min-h-11 items-center gap-2 rounded-lg border px-3 text-flow-meta font-medium hover:bg-[var(--flow-hover)]"
          style={{ borderColor: 'var(--flow-border)', color: 'var(--flow-text)' }}
        >
          <RotateCcw size={14} />
          {t('flow.sidebar.reset')}
        </button>
      </div>

      <div className="order-1 flex flex-wrap gap-2">
        <button
          type="button"
          onClick={() => {
            setGroupError(null);
            setDialog('group');
          }}
          className="flex min-h-11 items-center gap-2 rounded-lg px-3 text-flow-meta font-semibold"
          style={{ background: 'var(--flow-action-bg)', color: 'var(--flow-on-accent)' }}
        >
          <Plus size={15} />
          {t('flow.sidebar.newGroup')}
        </button>
        <button
          type="button"
          onClick={() => {
            setLinkError(null);
            setDialog('link');
          }}
          className="flex min-h-11 items-center gap-2 rounded-lg border px-3 text-flow-meta font-semibold"
          style={{ borderColor: 'var(--flow-border)', color: 'var(--flow-text)' }}
        >
          <LinkIcon size={15} />
          {t('flow.sidebar.addShortcut')}
        </button>
      </div>

      <section
        className="order-3 rounded-xl border p-3"
        style={{ borderColor: 'var(--flow-border)', background: 'var(--flow-surface)' }}
      >
        <div className="mb-2 flex items-center gap-2">
          <h3 className="text-flow-body font-semibold" style={{ color: 'var(--flow-text)' }}>
            {t('flow.sidebar.topItems')}
          </h3>
        </div>
        <div className="space-y-1">
          {topItems.map((item, index) => (
            <ItemRow
              key={item.id}
              item={item}
              index={index}
              total={topItems.length}
              update={update}
              announce={setAnnouncement}
            />
          ))}
        </div>
      </section>

      <div className="order-4 space-y-3">
        {groups.map((group) => (
          <GroupEditor
            key={group.id}
            group={group}
            preferences={preferences}
            update={update}
            announce={setAnnouncement}
            onMove={(offset) => update((draft) => moveGroupInPreferences(draft, group.id, offset))}
          />
        ))}
      </div>

      {projects.length > 0 && (
        <section
          className="order-5 rounded-xl border p-4"
          style={{ borderColor: 'var(--flow-border)' }}
        >
          <h3 className="mb-1 text-flow-body font-semibold" style={{ color: 'var(--flow-text)' }}>
            {t('flow.sidebar.pinItems')}
          </h3>
          <p className="mb-3 text-flow-meta" style={{ color: 'var(--flow-text-muted)' }}>
            {t('flow.sidebar.pinItemsHint')}
          </p>
          <div className="grid gap-2 sm:grid-cols-2">
            {projects.slice(0, 12).map((project) => (
              <button
                key={project.id}
                type="button"
                onClick={() => pinProject(project.id)}
                disabled={preferences.items.some((item) => item.id === `project:${project.id}`)}
                className="flex min-h-11 items-center gap-2 rounded-lg border px-3 text-start text-flow-meta hover:bg-[var(--flow-hover)] disabled:cursor-not-allowed disabled:opacity-45"
                style={{ borderColor: 'var(--flow-border)', color: 'var(--flow-text)' }}
              >
                <Plus size={14} />
                {project.name}
              </button>
            ))}
          </div>
        </section>
      )}

      {dialog === 'group' && (
        <div
          className="order-2 rounded-xl border p-4"
          style={{ borderColor: 'var(--accent)', background: 'var(--flow-surface)' }}
        >
          <div className="mb-2 flex items-start justify-between gap-3">
            <label
              htmlFor="sidebar-group-name"
              className="block text-flow-meta font-medium"
              style={{ color: 'var(--flow-text)' }}
            >
              {t('flow.sidebar.groupName')}
            </label>
            <button
              type="button"
              aria-label={t('flowCommon.close')}
              onClick={() => {
                setNewGroupName('');
                setGroupError(null);
                setDialog(null);
              }}
              className="-mt-2 flex h-10 w-10 shrink-0 items-center justify-center rounded-md hover:bg-[var(--flow-hover)]"
              style={{ color: 'var(--flow-text-muted)' }}
            >
              <X size={15} />
            </button>
          </div>
          <div className="flex gap-2">
            <input
              id="sidebar-group-name"
              autoFocus
              value={newGroupName}
              onChange={(event) => {
                setGroupError(null);
                setNewGroupName(event.target.value);
              }}
              onKeyDown={(event) => {
                if (event.key === 'Enter') createGroup();
                if (event.key === 'Escape') {
                  setNewGroupName('');
                  setGroupError(null);
                  setDialog(null);
                }
              }}
              aria-required="true"
              aria-invalid={groupError !== null}
              className="min-h-11 min-w-0 flex-1 rounded-lg border px-3 text-flow-title"
              style={{
                background: 'var(--flow-input-bg)',
                borderColor: groupError ? 'var(--flow-danger-fg)' : 'var(--flow-border-control)',
                color: 'var(--flow-text)',
              }}
            />
            <button
              type="button"
              onClick={createGroup}
              className="min-h-11 rounded-lg px-4 text-flow-meta font-semibold"
              style={{ background: 'var(--flow-action-bg)', color: 'var(--flow-on-accent)' }}
            >
              {t('flowCommon.create')}
            </button>
          </div>
          {groupError && (
            <p
              className="mt-2 flex items-center gap-1.5 text-flow-meta"
              style={{ color: 'var(--flow-danger-fg)' }}
              role="alert"
            >
              <AlertCircle size={14} aria-hidden />
              {groupError}
            </p>
          )}
        </div>
      )}

      {dialog === 'link' && (
        <form
          onSubmit={(event) => {
            event.preventDefault();
            createLink();
          }}
          className="order-2 space-y-3 rounded-xl border p-4"
          style={{ borderColor: 'var(--accent)', background: 'var(--flow-surface)' }}
        >
          <div className="flex items-start justify-between gap-3">
            <div>
              <h3 className="text-flow-body font-semibold" style={{ color: 'var(--flow-text)' }}>
                {t('flow.sidebar.addShortcut')}
              </h3>
              <p className="mt-1 text-flow-meta" style={{ color: 'var(--flow-text-muted)' }}>
                {t('flow.sidebar.addShortcutHint')}
              </p>
            </div>
            <button
              type="button"
              aria-label={t('flowCommon.close')}
              onClick={() => {
                setLinkError(null);
                setDialog(null);
              }}
              className="flex h-10 w-10 shrink-0 items-center justify-center rounded-md hover:bg-[var(--flow-hover)]"
              style={{ color: 'var(--flow-text-muted)' }}
            >
              <X size={15} />
            </button>
          </div>
          <div className="flex gap-2">
            <button
              type="button"
              onClick={() => {
                setLinkError(null);
                setLinkMode('route');
              }}
              className={cn(
                'min-h-10 rounded-lg px-3 text-flow-meta',
                linkMode === 'route' && 'font-semibold'
              )}
              style={{
                background: linkMode === 'route' ? 'var(--flow-active)' : 'transparent',
                color: 'var(--flow-text)',
              }}
            >
              {t('flow.sidebar.internalRoute')}
            </button>
            <button
              type="button"
              onClick={() => {
                setLinkError(null);
                setLinkMode('external');
              }}
              className={cn(
                'min-h-10 rounded-lg px-3 text-flow-meta',
                linkMode === 'external' && 'font-semibold'
              )}
              style={{
                background: linkMode === 'external' ? 'var(--flow-active)' : 'transparent',
                color: 'var(--flow-text)',
              }}
            >
              {t('flow.sidebar.externalLink')}
            </button>
          </div>
          <label
            htmlFor="sidebar-shortcut-name"
            className="block text-flow-meta font-medium"
            style={{ color: 'var(--flow-text)' }}
          >
            {t('flow.sidebar.shortcutName')}
            <input
              id="sidebar-shortcut-name"
              value={linkLabel}
              onChange={(event) => {
                setLinkError(null);
                setLinkLabel(event.target.value);
              }}
              placeholder={t('flow.sidebar.shortcutName')}
              aria-required="true"
              aria-invalid={linkError !== null && linkLabel.trim().length === 0}
              className="mt-1 min-h-11 w-full rounded-lg border px-3 text-flow-title font-normal"
              style={{
                background: 'var(--flow-input-bg)',
                borderColor:
                  linkError !== null && linkLabel.trim().length === 0
                    ? 'var(--flow-danger-fg)'
                    : 'var(--flow-border-control)',
                color: 'var(--flow-text)',
              }}
            />
          </label>
          <label
            htmlFor="sidebar-shortcut-destination"
            className="block text-flow-meta font-medium"
            style={{ color: 'var(--flow-text)' }}
          >
            {linkMode === 'route'
              ? t('flow.sidebar.internalRoute')
              : t('flow.sidebar.externalLink')}
            {linkMode === 'route' ? (
              <select
                id="sidebar-shortcut-destination"
                value={selectedRoute}
                onChange={(event) => {
                  setLinkError(null);
                  setSelectedRoute(event.target.value);
                }}
                className="mt-1 min-h-11 w-full rounded-lg border px-3 text-flow-title font-normal"
                style={{
                  background: 'var(--flow-input-bg)',
                  borderColor: 'var(--flow-border-control)',
                  color: 'var(--flow-text)',
                }}
              >
                {INTERNAL_ROUTES.map(([route, label]) => (
                  <option key={route} value={route}>
                    {t(label)} · {route}
                  </option>
                ))}
              </select>
            ) : (
              <input
                id="sidebar-shortcut-destination"
                value={linkUrl}
                onChange={(event) => {
                  setLinkError(null);
                  setLinkUrl(event.target.value);
                }}
                placeholder={t('flow.sidebar.externalUrlPlaceholder')}
                aria-required="true"
                aria-invalid={linkError !== null && linkMode === 'external'}
                className="mt-1 min-h-11 w-full rounded-lg border px-3 text-flow-title font-normal"
                style={{
                  background: 'var(--flow-input-bg)',
                  borderColor:
                    linkError !== null && linkMode === 'external'
                      ? 'var(--flow-danger-fg)'
                      : 'var(--flow-border-control)',
                  color: 'var(--flow-text)',
                }}
              />
            )}
          </label>
          {linkError && (
            <p
              className="flex items-center gap-1.5 text-flow-meta"
              style={{ color: 'var(--flow-danger-fg)' }}
              role="alert"
            >
              <AlertCircle size={14} aria-hidden />
              {linkError}
            </p>
          )}
          <div className="flex justify-end">
            <button
              type="submit"
              className="min-h-11 rounded-lg px-4 text-flow-meta font-semibold"
              style={{ background: 'var(--flow-action-bg)', color: 'var(--flow-on-accent)' }}
            >
              {t('flow.sidebar.addShortcut')}
            </button>
          </div>
        </form>
      )}
    </div>
  );
};

export default SidebarSettingsSection;
