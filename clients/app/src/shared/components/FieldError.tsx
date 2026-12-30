import React from 'react';
import { flushSync } from 'react-dom';

/**
 * Why the field with this id was refused. With an `id` of its own the field points to it, and
 * focus reads it out, so an alert would say it twice.
 */
const FieldError: React.FC<{ id?: string; field: string; message: string }> = ({
  id,
  field,
  message,
}) => (
  <span
    id={id}
    role={id ? undefined : 'alert'}
    data-refuses={field}
    style={{ fontSize: 12, color: '#ef4444' }}
  >
    {message}
  </span>
);

/**
 * Shows what was refused, if anything, and goes to the first refused field. A phone shows only
 * part of a form, so without this Save seems to do nothing.
 */
export function showRefused(show: () => void): void {
  flushSync(show);
  const message = document.querySelector<HTMLElement>('[data-refuses]');
  document.getElementById(message?.dataset.refuses ?? '')?.focus();
  message?.scrollIntoView?.({ block: 'nearest' });
}

export default FieldError;
