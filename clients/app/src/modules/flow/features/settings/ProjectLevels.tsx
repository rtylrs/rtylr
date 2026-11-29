import React from 'react';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';
import ProjectIcon from '../../shared/components/ProjectIcon';
import { useProjects } from '../projects/useProjects';
import { apiProjectToProject } from '../../shared/lib/projectMapper';
import {
  LEVELS,
  type Level,
  useNotificationLevels,
  useSetNotificationLevel,
} from '../../../../shared/hooks/queries/useNotificationTargeting';

/**
 * Every open project with how much of it the person hears about. The same
 * choice is on each project's bell; this lists them in one place.
 */
const ProjectLevels: React.FC = () => {
  const { t } = useTranslation();
  // Settings opens outside the Flow pages, so the list is read here rather
  // than from the store those pages fill.
  const { data: apiProjects = [] } = useProjects();
  const projects = apiProjects.filter((p) => !p.archivedAt).map(apiProjectToProject);
  const { data: levels = [] } = useNotificationLevels();
  const setLevel = useSetNotificationLevel();

  const open = projects.filter((p) => !p.archived).sort((a, b) => a.name.localeCompare(b.name));
  const levelOf = (projectId: string): Level =>
    levels.find((l) => l.app === 'flow' && l.scopeType === 'project' && l.scopeId === projectId)
      ?.level ?? 'default';

  return (
    <section aria-labelledby="flow-project-levels-title" className="space-y-2">
      <div>
        <h3
          id="flow-project-levels-title"
          className="text-flow-body font-semibold"
          style={{ color: 'var(--flow-text)' }}
        >
          {t('flow.notifyLevel.listTitle')}
        </h3>
        <p className="text-flow-meta" style={{ color: 'var(--flow-text-muted)' }}>
          {t('flow.notifyLevel.listDescription')}
        </p>
      </div>
      {open.length === 0 ? (
        <p className="text-flow-meta" style={{ color: 'var(--flow-text-dim)' }}>
          {t('flow.notifyLevel.noProjects')}
        </p>
      ) : (
        <ul
          className="rounded-lg divide-y"
          style={{ border: '1px solid var(--flow-border)', borderColor: 'var(--flow-border)' }}
        >
          {open.map((project) => {
            const id = `flow-project-level-${project.id}`;
            return (
              <li
                key={project.id}
                className="flex items-center gap-2.5 px-3 py-2"
                style={{ borderColor: 'var(--flow-border)' }}
              >
                <ProjectIcon
                  icon={project.icon}
                  size={14}
                  className="shrink-0"
                  style={{ color: project.color }}
                />
                <label
                  htmlFor={id}
                  className="min-w-0 flex-1 truncate text-flow-meta"
                  style={{ color: 'var(--flow-text)' }}
                >
                  {project.name}
                </label>
                <select
                  id={id}
                  className="notif-filter-select"
                  value={levelOf(project.id)}
                  onChange={(event) =>
                    setLevel.mutate(
                      {
                        app: 'flow',
                        scopeType: 'project',
                        scopeId: project.id,
                        level: event.target.value as Level,
                      },
                      { onError: () => toast.error(t('flow.notifyLevel.failed')) }
                    )
                  }
                >
                  {LEVELS.map((level) => (
                    <option key={level} value={level}>
                      {t(`flow.notifyLevel.${level}.title`)}
                    </option>
                  ))}
                </select>
              </li>
            );
          })}
        </ul>
      )}
    </section>
  );
};

export default ProjectLevels;
