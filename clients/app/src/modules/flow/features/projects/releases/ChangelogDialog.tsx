import { GuideBeside } from '../../../../../shared/components/GuideBeside';
import React, { useCallback, useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Copy, Download, RefreshCw } from 'lucide-react';
import { toast } from 'sonner';
import { getLanguage, isRTL } from '@voxire/i18n';
import type { GetReleaseChangelogResponse } from '@voxire/voxie/flow/project/v2/types';
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '../../../../../shared/components/ui/dialog';
import { Button } from '../../../../../shared/components/ui/button';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '../../../../../shared/components/ui/tabs';
import { downloadTextFile } from '../../../../../shared/lib/download';
import FlowSelect from '../../../shared/components/FlowSelect';
import { ListLoadFailed } from '../../../shared/components/ListLoadFailed';
import {
  useReleaseChangelog,
  useSaveChangelog,
  useSetReleaseTaskInternal,
  type ProjectRelease,
} from '../useReleases';
import {
  CHANGELOG_LANGUAGES,
  MAX_CHANGELOG_LENGTH,
  addTaskLine,
  buildChangelog,
  changelogFileName,
  changelogLength,
  isChangelogAudience,
  isChangelogLanguage,
  removeTaskLine,
  type ChangelogAudience,
  type ChangelogLanguage,
} from './changelog';

const LOCALES: Record<ChangelogLanguage, string> = { en: 'en-US', ar: 'ar' };

type Texts = Record<ChangelogAudience, string>;

interface ChangelogDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  projectId: string;
  release: ProjectRelease;
  /** Members with flow:tasks:edit save and mark tasks internal; others read and copy. */
  canEdit: boolean;
}

/**
 * Release changelog (T-382): written from the release's tasks as an internal
 * and a client version, editable, then copied, downloaded as Markdown or
 * saved on the release. The saved text is read when the dialog opens; the
 * internal version only reaches project members.
 */
const ChangelogDialog = ({
  open,
  onOpenChange,
  projectId,
  release,
  canEdit,
}: ChangelogDialogProps): React.JSX.Element => {
  const { t } = useTranslation();
  const changelog = useReleaseChangelog(String(release.id), open);
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-w-2xl">
        <DialogHeader>
          <DialogTitle>{t('flow.changelog.title', { version: release.version })}</DialogTitle>
          <DialogDescription>{t('flow.changelog.description')}</DialogDescription>
        </DialogHeader>
        {changelog.isError ? (
          <ListLoadFailed onRetry={() => void changelog.refetch()} />
        ) : !changelog.data || !changelog.isFetchedAfterMount ? (
          <p
            role="status"
            className="px-6 text-flow-meta"
            style={{ color: 'var(--flow-text-muted)' }}
          >
            {t('flowCommon.loading')}
          </p>
        ) : (
          // Mounted per opening, from what the server has now; later refetches
          // never overwrite what is being edited.
          <ChangelogEditor
            projectId={projectId}
            release={release}
            canEdit={canEdit}
            saved={changelog.data}
          />
        )}
      </DialogContent>
    </Dialog>
  );
};

/** A rebuild that would replace edited text, waiting for the user's word. */
type PendingRebuild = { language: ChangelogLanguage } | null;

const ChangelogEditor = ({
  projectId,
  release,
  canEdit,
  saved,
}: Omit<ChangelogDialogProps, 'open' | 'onOpenChange'> & {
  saved: GetReleaseChangelogResponse;
}) => {
  const { t, i18n } = useTranslation();
  const save = useSaveChangelog(projectId);
  const setInternal = useSetReleaseTaskInternal(projectId);
  const tasks = release.tasks ?? [];
  const hasSaved = !!saved.updatedAt;
  const showInternal = !!saved.internalVisible;
  // Saving sends both versions, so only someone who reads the internal one
  // may edit; anyone else would blank it.
  const editable = canEdit && showInternal;
  const screenLanguage = i18n.resolvedLanguage;

  const [language, setLanguage] = useState<ChangelogLanguage>(() => {
    if (hasSaved && isChangelogLanguage(saved.language)) return saved.language;
    return isChangelogLanguage(screenLanguage) ? screenLanguage : 'en';
  });
  const [audience, setAudience] = useState<ChangelogAudience>('client');
  const [text, setText] = useState<Texts | null>(() =>
    hasSaved
      ? { internal: saved.changelogInternal ?? '', client: saved.changelogClient ?? '' }
      : null
  );
  // The texts as last written from the tasks. While text still matches, a
  // rebuild loses nothing; a saved changelog counts as edited.
  const [written, setWritten] = useState<Texts | null>(null);
  const [internalOnly, setInternalOnly] = useState<Set<string>>(
    () => new Set(tasks.filter((task) => task.internalOnly).map((task) => String(task.id)))
  );
  const [pending, setPending] = useState<PendingRebuild>(null);
  const latestRun = useRef(0);

  const edited =
    text !== null &&
    (written === null || text.internal !== written.internal || text.client !== written.client);

  const rebuild = useCallback(
    async (lang: ChangelogLanguage, internalIds: Set<string>) => {
      const run = ++latestRun.current;
      // Bundles load per language, so an Arabic changelog from an English
      // screen has to load Arabic first.
      await i18n.loadLanguages(lang);
      // A quick en → ar → en must end in English: only the last run lands.
      if (run !== latestRun.current) return;
      const fixed = i18n.getFixedT(lang);
      const withFlags: ProjectRelease = {
        ...release,
        tasks: (release.tasks ?? []).map((task) => ({
          ...task,
          internalOnly: internalIds.has(String(task.id)),
        })),
      };
      const next = {
        internal: buildChangelog(withFlags, 'internal', fixed, LOCALES[lang]),
        client: buildChangelog(withFlags, 'client', fixed, LOCALES[lang]),
      };
      setText(next);
      setWritten(next);
    },
    [i18n, release]
  );

  // A release without a saved changelog is written once, when it opens. The
  // saved one's language is loaded so a tick can find its section headings.
  const started = useRef(false);
  useEffect(() => {
    if (started.current) return;
    started.current = true;
    if (hasSaved) void i18n.loadLanguages(language);
    else void rebuild(language, internalOnly);
  }, [hasSaved, i18n, language, internalOnly, rebuild]);

  // Regenerate and a language change rewrite both texts, so they ask first
  // when that would replace edits.
  const requestRebuild = (lang: ChangelogLanguage) => {
    if (edited) {
      setPending({ language: lang });
      return;
    }
    setLanguage(lang);
    void rebuild(lang, internalOnly);
  };
  const confirmRebuild = () => {
    if (!pending) return;
    setLanguage(pending.language);
    void rebuild(pending.language, internalOnly);
    setPending(null);
  };

  // A tick only takes that task's line out of the client version, or puts it
  // back; every other line stays as written. A failed call undoes it.
  const toggleInternal = (task: NonNullable<ProjectRelease['tasks']>[number]) => {
    const id = String(task.id);
    const fixed = i18n.getFixedT(language);
    const apply = (on: boolean) => {
      const edit = (client: string) =>
        on ? removeTaskLine(client, task, fixed) : addTaskLine(client, task, fixed);
      setInternalOnly((prev) => {
        const next = new Set(prev);
        if (on) next.add(id);
        else next.delete(id);
        return next;
      });
      setText((prev) => prev && { ...prev, client: edit(prev.client) });
      setWritten((prev) => prev && { ...prev, client: edit(prev.client) });
    };
    const on = !internalOnly.has(id);
    apply(on);
    setInternal.mutate(
      { releaseId: String(release.id), taskId: id, internalOnly: on },
      { onError: () => apply(!on) }
    );
  };

  const shown: ChangelogAudience = showInternal ? audience : 'client';
  const tooLong =
    text !== null &&
    (changelogLength(text.internal) > MAX_CHANGELOG_LENGTH ||
      changelogLength(text.client) > MAX_CHANGELOG_LENGTH);

  const copy = async () => {
    if (!text) return;
    try {
      await navigator.clipboard.writeText(text[shown]);
      toast.success(t('flow.changelog.copied'));
    } catch {
      toast.error(t('flowErrors.generic'));
    }
  };

  const textarea = (which: ChangelogAudience) => {
    const value = text?.[which] ?? '';
    const used = changelogLength(value);
    const over = used > MAX_CHANGELOG_LENGTH;
    const countId = `changelog-${release.id}-${which}-count`;
    return (
      <>
        <textarea
          aria-label={t(`flow.changelog.${which}`)}
          aria-describedby={countId}
          aria-invalid={over || undefined}
          value={value}
          readOnly={!editable}
          onChange={(e) => setText((prev) => prev && { ...prev, [which]: e.target.value })}
          dir={isRTL(language) ? 'rtl' : 'ltr'}
          rows={12}
          className="mt-2 w-full rounded-md p-3 font-mono text-flow-meta"
          style={{
            background: 'var(--flow-input-bg)',
            border: `1px solid ${over ? 'var(--flow-danger-fg)' : 'var(--flow-border-control)'}`,
            color: 'var(--flow-text)',
          }}
        />
        <p
          id={countId}
          className="text-end text-flow-meta"
          style={{ color: over ? 'var(--flow-danger-fg)' : 'var(--flow-text-dim)' }}
        >
          {over
            ? t('flow.changelog.tooLong', {
                max: MAX_CHANGELOG_LENGTH.toLocaleString(screenLanguage),
              })
            : t('flow.changelog.count', {
                used: used.toLocaleString(screenLanguage),
                max: MAX_CHANGELOG_LENGTH.toLocaleString(screenLanguage),
              })}
        </p>
      </>
    );
  };

  return (
    <>
      <div className="space-y-3 px-6">
        {editable && (
          <div className="flex flex-wrap items-end gap-3">
            <div className="w-40">
              <FlowSelect
                label={t('flow.changelog.language')}
                value={language}
                options={CHANGELOG_LANGUAGES.map((code) => ({
                  value: code,
                  label: getLanguage(code)?.nativeName ?? code,
                }))}
                onChange={(value) => {
                  if (isChangelogLanguage(value) && value !== language) requestRebuild(value);
                }}
              />
            </div>
            <GuideBeside guide="flow.releases.regenerate" className="gap-4 pe-3.5">
              <Button
                type="button"
                variant="outline"
                size="sm"
                onClick={() => requestRebuild(language)}
              >
                <RefreshCw size={12} aria-hidden="true" />
                {t('flow.changelog.regenerate')}
              </Button>
            </GuideBeside>
          </div>
        )}

        {pending && (
          <div
            role="alert"
            className="flex flex-wrap items-center gap-2 rounded-md px-3 py-2 text-flow-meta"
            style={{ border: '1px solid var(--flow-warn-fg)', color: 'var(--flow-text)' }}
          >
            <span className="flex-1">{t('flow.changelog.replaceBody')}</span>
            <Button type="button" variant="outline" size="sm" onClick={() => setPending(null)}>
              {t('flow.changelog.keepEditing')}
            </Button>
            <Button type="button" size="sm" onClick={confirmRebuild}>
              {t('flow.changelog.replace')}
            </Button>
          </div>
        )}

        {editable && tasks.length > 0 && (
          <GuideBeside
            guide="flow.releases.audience"
            className="gap-4 pe-3.5 items-start [&>fieldset]:min-w-0 [&>fieldset]:flex-1"
          >
            <fieldset>
              <legend
                className="mb-1 text-flow-meta font-medium"
                style={{ color: 'var(--flow-text)' }}
              >
                {t('flow.changelog.internalOnlyHeading')}
              </legend>
              <ul
                className="max-h-32 space-y-0.5 overflow-y-auto rounded-md p-1"
                style={{ border: '1px solid var(--flow-border)' }}
              >
                {tasks.map((task) => {
                  const id = String(task.id);
                  return (
                    <li key={id}>
                      <label className="flex cursor-pointer items-center gap-2 rounded-sm px-2 py-1 text-flow-meta hover:bg-[var(--flow-hover)]">
                        <input
                          type="checkbox"
                          checked={internalOnly.has(id)}
                          disabled={text === null}
                          onChange={() => toggleInternal(task)}
                        />
                        <span
                          className="font-mono"
                          style={{ color: 'var(--flow-text-dim)' }}
                          dir="ltr"
                        >
                          {task.identifier}
                        </span>
                        <span className="truncate" style={{ color: 'var(--flow-text)' }}>
                          {task.title}
                        </span>
                      </label>
                    </li>
                  );
                })}
              </ul>
            </fieldset>
          </GuideBeside>
        )}

        {text === null ? (
          <p role="status" className="text-flow-meta" style={{ color: 'var(--flow-text-muted)' }}>
            {t('flowCommon.loading')}
          </p>
        ) : showInternal ? (
          <Tabs
            value={audience}
            onValueChange={(value) => {
              if (isChangelogAudience(value)) setAudience(value);
            }}
          >
            <TabsList>
              <TabsTrigger value="client">{t('flow.changelog.client')}</TabsTrigger>
              <TabsTrigger value="internal">{t('flow.changelog.internal')}</TabsTrigger>
            </TabsList>
            {(['client', 'internal'] as const).map((which) => (
              <TabsContent key={which} value={which}>
                {textarea(which)}
              </TabsContent>
            ))}
          </Tabs>
        ) : (
          textarea('client')
        )}
      </div>
      <DialogFooter>
        <Button
          type="button"
          variant="outline"
          disabled={text === null}
          onClick={() => void copy()}
        >
          <Copy size={12} aria-hidden="true" />
          {t('flow.changelog.copy')}
        </Button>
        <Button
          type="button"
          variant="outline"
          disabled={text === null}
          onClick={() =>
            text &&
            downloadTextFile(
              changelogFileName(release.version, shown),
              text[shown],
              'text/markdown;charset=utf-8'
            )
          }
        >
          <Download size={12} aria-hidden="true" />
          {t('flow.changelog.download')}
        </Button>
        {editable && (
          <Button
            type="button"
            disabled={text === null || tooLong || save.isPending}
            onClick={() =>
              text &&
              save.mutate({
                releaseId: String(release.id),
                internal: text.internal,
                client: text.client,
                language,
              })
            }
          >
            {save.isPending ? t('flowCommon.saving') : t('flowCommon.save')}
          </Button>
        )}
      </DialogFooter>
    </>
  );
};

export default ChangelogDialog;
