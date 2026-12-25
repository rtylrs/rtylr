import React from 'react';
import { useTranslation } from 'react-i18next';
import type { UndoState } from '../../../shared/stores/undoneEntries';

const LABEL: Record<UndoState, string> = {
  waiting: 'register.undo.state.waiting',
  done: 'register.undo.state.done',
  refused: 'register.undo.state.refused',
};

/** Says on an entry's line where its undo stands. */
const UndoMark: React.FC<{ state: UndoState | null }> = ({ state }) => {
  const { t } = useTranslation();
  if (!state) return null;
  return (
    <span
      className={`rounded-md px-2 py-0.5 text-xs font-semibold ${
        state === 'refused' ? 'bg-amber-500/10 text-amber-300' : 'bg-white/10 text-pos-text'
      }`}
    >
      {t(LABEL[state])}
    </span>
  );
};

export default UndoMark;
