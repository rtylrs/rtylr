import React from 'react';
import { Link } from '@tanstack/react-router';
import type { Task } from '../stores/flowStore';

/** The lead or deal a CRM follow-up is about. */
export const CrmRecordLink: React.FC<{ crmTask: NonNullable<Task['crmTask']> }> = ({ crmTask }) => {
  if (!crmTask.recordId) return null;
  const path = crmTask.recordKind === 'deal' ? 'deals' : 'leads';
  return (
    <Link
      to={`/crm/sales/${path}/${crmTask.recordId}`}
      // A row that holds this link opens its own task on click and Enter.
      onClick={(event) => event.stopPropagation()}
      onKeyDown={(event) => event.stopPropagation()}
      className="flow-focus min-w-0 max-w-full truncate rounded-sm text-flow-meta underline underline-offset-2"
      style={{ color: 'var(--flow-text-muted)' }}
    >
      <bdi>{crmTask.recordName || `#${crmTask.recordId}`}</bdi>
    </Link>
  );
};

export default CrmRecordLink;
