import React, { useCallback, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Circle, ChevronDown } from 'lucide-react';
import { useClickOutside, useEscapeToClose } from '@voxire/utils';
import { useFlowStore } from '../stores/flowStore';

interface ProjectSelectProps {
  value?: string;
  onChange: (projectId: string) => void;
  placeholder?: string;
  allowPersonal?: boolean;
}

export const ProjectSelect: React.FC<ProjectSelectProps> = ({
  value,
  onChange,
  placeholder,
  allowPersonal = false,
}) => {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const rootRef = useRef<HTMLDivElement>(null);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const close = useCallback(() => setOpen(false), []);
  useClickOutside(rootRef, close);
  useEscapeToClose(
    open,
    () => {
      close();
      triggerRef.current?.focus();
    },
    rootRef
  );
  const projects = useFlowStore((state) => state.projects);
  const current = projects.find((p) => p.id === value);

  return (
    <div ref={rootRef} className="relative">
      <button
        ref={triggerRef}
        type="button"
        aria-expanded={open}
        onClick={() => setOpen((o) => !o)}
        className="flex items-center gap-2 px-2.5 py-1.5 rounded-sm text-flow-meta transition-colors hover:bg-[var(--flow-hover)] w-full"
        style={{
          color: current ? 'var(--flow-text)' : 'var(--flow-text-muted)',
          background: 'var(--flow-input-bg)',
          border: '1px solid var(--flow-border-control)',
        }}
      >
        {current ? (
          <>
            <Circle size={8} className="fill-current" style={{ color: current.color }} />
            <span className="flex-1 text-start truncate">{current.name}</span>
          </>
        ) : (
          <span className="flex-1 text-start">
            {placeholder ??
              t(allowPersonal ? 'flow.projectSelect.personal' : 'flow.projectSelect.placeholder')}
          </span>
        )}
        <ChevronDown size={11} />
      </button>
      {open && (
        <div
          className="absolute top-full start-0 mt-1 rounded-lg py-1 z-50 min-w-full max-h-[240px] overflow-y-auto"
          style={{
            background: 'var(--flow-card)',
            border: '1px solid var(--flow-border)',
            boxShadow: 'var(--flow-shadow)',
          }}
        >
          {allowPersonal && (
            <button
              type="button"
              className="w-full px-3 py-2 text-start text-flow-body hover:bg-[var(--flow-hover)]"
              onClick={() => {
                onChange('');
                setOpen(false);
              }}
            >
              {t('flow.projectSelect.personal')}
            </button>
          )}
          {projects.map((p) => (
            <button
              type="button"
              key={p.id}
              onClick={() => {
                onChange(p.id);
                setOpen(false);
              }}
              className="w-full flex items-center gap-2 px-3 py-1.5 text-flow-meta hover:bg-[var(--flow-hover)] text-start"
              style={{ color: 'var(--flow-text)' }}
            >
              <Circle size={8} className="fill-current" style={{ color: p.color }} />
              {p.name}
            </button>
          ))}
        </div>
      )}
    </div>
  );
};

export default ProjectSelect;
