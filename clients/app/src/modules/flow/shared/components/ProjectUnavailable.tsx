import React from 'react';
import { useTranslation } from 'react-i18next';
import { ItemNotHere } from './ItemNotHere';
import { ListLoadFailed } from './ListLoadFailed';

interface ProjectUnavailableProps {
  projectId: string;
  isLoading: boolean;
  /** The request failed. A missing or refused project is not a failure. */
  loadFailed: boolean;
  onRetry: () => void;
}

/**
 * What a project screen shows while it has no project: loading, a failed load
 * to retry, or a project this business does not have. Render it before looking
 * at the screen's own requests: those are refused too when the project is in
 * another business, and would read as a failed load.
 */
export const ProjectUnavailable: React.FC<ProjectUnavailableProps> = ({
  projectId,
  isLoading,
  loadFailed,
  onRetry,
}) => {
  const { t } = useTranslation();
  if (loadFailed) return <ListLoadFailed onRetry={onRetry} />;
  if (isLoading) {
    return (
      <div className="p-6" style={{ color: 'var(--flow-text-muted)' }}>
        {t('flow.project.loading')}
      </div>
    );
  }
  return <ItemNotHere item="project" id={projectId} />;
};
