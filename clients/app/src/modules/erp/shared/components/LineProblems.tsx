import React from 'react';
import { useTranslation } from 'react-i18next';
import { fieldOf, type LineField, type LineProblem } from '../lib/draftLines';

interface ProblemProps {
  'aria-invalid'?: true;
  'aria-describedby'?: string;
  'data-problem'?: true;
}

/** Ties a field to its message in `LineProblems`, and marks it as the place to go to. */
export const problemProps = (
  id: string,
  problems: readonly LineProblem[],
  field: LineField
): ProblemProps =>
  problems.some((problem) => fieldOf(problem) === field)
    ? { 'aria-invalid': true, 'aria-describedby': `${id}-${field}`, 'data-problem': true }
    : {};

/** What one line misses, right under its fields. */
const LineProblems: React.FC<{ id: string; problems: readonly LineProblem[] }> = ({
  id,
  problems,
}) => {
  const { t } = useTranslation();
  if (problems.length === 0) return null;
  return (
    <div className="mt-1 space-y-0.5 text-xs leading-5" style={{ color: 'var(--hub-text)' }}>
      {problems.map((problem) => (
        <p key={problem} id={`${id}-${fieldOf(problem)}`}>
          {t(`erp.lines.${problem}`)}
        </p>
      ))}
    </div>
  );
};

export default LineProblems;
