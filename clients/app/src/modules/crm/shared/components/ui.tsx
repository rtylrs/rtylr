import { useGuide, useTopicAvailable, type GuideTopicId } from '@voxire/guide';
import { GuideBeside } from '../../../../shared/components/GuideBeside';
import React, { useEffect, useRef, useState } from 'react';
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
  DialogFooter,
} from '../../../../shared/components/ui/dialog';
import { useTranslation } from 'react-i18next';
import { Link } from '@tanstack/react-router';
import { motion } from 'motion/react';
import { Loader2 } from 'lucide-react';

export const ACCENT = 'var(--crm-accent)';

// ── Card ─────────────────────────────────────────────────────────
export const Card: React.FC<
  React.PropsWithChildren<{ style?: React.CSSProperties; padded?: boolean }>
> = ({ children, style, padded = true }) => (
  <div
    style={{
      background: 'var(--hub-card)',
      border: '1px solid var(--hub-border)',
      borderRadius: '10px',
      padding: padded ? '16px' : 0,
      ...style,
    }}
  >
    {children}
  </div>
);

// ── PageHeader ───────────────────────────────────────────────────
export const PageHeader: React.FC<{
  guide?: GuideTopicId;
  title: string;
  subtitle?: string;
  actions?: React.ReactNode;
}> = ({ guide, title, subtitle, actions }) => (
  <div className="mb-5 flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
    <div className="min-w-0">
      <GuideBeside guide={guide}>
        <h2 style={{ fontSize: '26px', fontWeight: 700, color: 'var(--hub-text)', margin: 0 }}>
          {title}
        </h2>
      </GuideBeside>
      {subtitle && (
        <p style={{ fontSize: '13px', color: 'var(--hub-text-muted)', margin: '6px 0 0' }}>
          {subtitle}
        </p>
      )}
    </div>
    {actions && <div className="flex flex-wrap gap-2 sm:flex-nowrap">{actions}</div>}
  </div>
);

// ── Button ───────────────────────────────────────────────────────
export const Button: React.FC<
  React.ButtonHTMLAttributes<HTMLButtonElement> & {
    variant?: 'primary' | 'ghost' | 'danger' | 'outline';
    ref?: React.Ref<HTMLButtonElement>;
  }
> = ({ variant = 'primary', style, children, ...props }) => {
  const base: React.CSSProperties = {
    minHeight: '38px',
    padding: '8px 14px',
    borderRadius: '8px',
    fontSize: '13px',
    fontWeight: 600,
    cursor: 'pointer',
    border: '1px solid transparent',
    transition: 'all 0.15s',
    display: 'inline-flex',
    alignItems: 'center',
    gap: '6px',
    whiteSpace: 'nowrap',
  };
  const variants: Record<string, React.CSSProperties> = {
    primary: { background: 'var(--crm-action)', color: 'var(--crm-on-action)' },
    ghost: { background: 'transparent', color: 'var(--hub-text-muted)' },
    outline: {
      background: 'transparent',
      color: 'var(--hub-text)',
      border: '1px solid var(--hub-border)',
    },
    danger: { background: '#dc2626', color: '#fff' },
  };
  const filled = variant === 'primary' || variant === 'danger';
  const disabledFill: React.CSSProperties = {
    background: 'var(--hub-hover)',
    color: 'var(--hub-text-muted)',
    border: '1px solid var(--hub-border)',
  };
  return (
    <button
      type="button"
      {...props}
      className={filled ? 'portal-crm-button is-filled' : 'portal-crm-button'}
      style={{
        ...base,
        ...(filled && props.disabled ? disabledFill : variants[variant]),
        ...style,
      }}
    >
      {children}
    </button>
  );
};

// ── Input ────────────────────────────────────────────────────────
interface FieldProps {
  label?: string;
  guide?: GuideTopicId;
}

function FieldLabel({
  guide,
  label,
  id,
  children,
}: FieldProps & { id?: string; children: React.ReactElement<{ id?: string }> }) {
  const context = useGuide();
  const available = useTopicAvailable(guide);
  const generatedId = React.useId();
  const style: React.CSSProperties = {
    display: 'flex',
    flexDirection: 'column',
    gap: '6px',
    width: '100%',
  };
  const text = label && (
    <span style={{ fontSize: '12px', color: 'var(--hub-text-muted)', fontWeight: 600 }}>
      {label}
    </span>
  );
  // Keep the field mounted while preferences and rollout flags load.
  if (!context || !guide || !label)
    return (
      <label style={style}>
        {text}
        {children}
      </label>
    );
  const fieldId = id ?? generatedId;
  return (
    <div style={available ? { ...style, gap: 14 } : style}>
      <GuideBeside guide={guide}>
        <label htmlFor={fieldId}>{text}</label>
      </GuideBeside>
      {React.cloneElement(children, { id: fieldId })}
    </div>
  );
}

export const Input: React.FC<React.InputHTMLAttributes<HTMLInputElement> & FieldProps> = ({
  guide,
  label,
  style,
  ...props
}) => (
  <FieldLabel guide={guide} label={label} id={props.id}>
    <input
      {...props}
      style={{
        height: '40px',
        padding: '0 12px',
        borderRadius: '8px',
        background: 'var(--hub-input-bg)',
        border: '1px solid var(--hub-border)',
        color: 'var(--hub-text)',
        fontSize: '13px',
        outline: 'none',
        ...style,
      }}
    />
  </FieldLabel>
);

// ── Textarea ─────────────────────────────────────────────────────
export const Textarea: React.FC<React.TextareaHTMLAttributes<HTMLTextAreaElement> & FieldProps> = ({
  guide,
  label,
  style,
  ...props
}) => (
  <FieldLabel guide={guide} label={label} id={props.id}>
    <textarea
      {...props}
      style={{
        minHeight: '80px',
        padding: '10px 12px',
        borderRadius: '8px',
        background: 'var(--hub-input-bg)',
        border: '1px solid var(--hub-border)',
        color: 'var(--hub-text)',
        fontSize: '13px',
        outline: 'none',
        fontFamily: 'inherit',
        resize: 'vertical',
        ...style,
      }}
    />
  </FieldLabel>
);

// ── Select ───────────────────────────────────────────────────────
export const Select: React.FC<React.SelectHTMLAttributes<HTMLSelectElement> & FieldProps> = ({
  guide,
  label,
  style,
  children,
  ...props
}) => (
  <FieldLabel guide={guide} label={label} id={props.id}>
    <select
      {...props}
      style={{
        height: '40px',
        padding: '0 10px',
        borderRadius: '8px',
        background: 'var(--hub-input-bg)',
        border: '1px solid var(--hub-border)',
        color: 'var(--hub-text)',
        fontSize: '13px',
        outline: 'none',
        cursor: 'pointer',
        ...style,
      }}
    >
      {children}
    </select>
  </FieldLabel>
);

// ── Modal ────────────────────────────────────────────────────────
/** How long a second tap of a double tap on the opener can still arrive. */
const SECOND_TAP_MS = 500;

/**
 * An open dialog turns pointer events off outside it, so a tap on a toast goes through to the
 * backdrop. Only the place of the tap tells the two apart.
 */
function isOnToast({ clientX, clientY }: PointerEvent): boolean {
  return Array.from(document.querySelectorAll('[data-sonner-toast]')).some((toast) => {
    const box = toast.getBoundingClientRect();
    return (
      clientX >= box.left && clientX <= box.right && clientY >= box.top && clientY <= box.bottom
    );
  });
}

export const Modal: React.FC<{
  guide?: GuideTopicId;
  guideEnabled?: boolean;
  open: boolean;
  onClose: () => void;
  title: string;
  children: React.ReactNode;
  footer?: React.ReactNode;
  size?: 'sm' | 'md' | 'lg';
}> = ({ guide, guideEnabled, open, onClose, title, children, footer, size = 'md' }) => {
  const widths = { sm: '400px', md: '560px', lg: '760px' };
  const [wasOpen, setWasOpen] = useState(false);
  const [opener, setOpener] = useState<Element | null>(null);
  // Read while rendering: an `autoFocus` field takes the focus before any effect runs.
  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) setOpener(document.activeElement);
  }
  const openedAt = useRef(0);
  const isSecondTap = useRef(false);
  useEffect(() => {
    if (open) openedAt.current = performance.now();
  }, [open]);
  return (
    <Dialog
      open={open}
      onOpenChange={(value) => {
        if (!value) onClose();
      }}
    >
      <DialogContent
        aria-describedby={undefined}
        // Inline, because `.portal-form-dialog` is unlayered and beats a utility.
        style={{
          maxWidth: widths[size],
          display: 'flex',
          flexDirection: 'column',
          overflow: 'hidden',
        }}
        onPointerDownOutside={(event) => {
          if (isOnToast(event.detail.originalEvent)) event.preventDefault();
        }}
        // Radix returns the focus to a `DialogTrigger`, which these dialogs do not have.
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          if (opener instanceof HTMLElement) opener.focus({ preventScroll: true });
        }}
        onPointerDownCapture={(event) => {
          // When the finger landed, not when a busy phone got round to this handler.
          isSecondTap.current =
            event.pointerType === 'touch' && event.timeStamp - openedAt.current < SECOND_TAP_MS;
        }}
        onClickCapture={(event) => {
          // `detail` is 0 for a click made with the keyboard.
          if (!isSecondTap.current || event.detail === 0) return;
          isSecondTap.current = false;
          event.preventDefault();
          event.stopPropagation();
        }}
      >
        <DialogHeader>
          <GuideBeside guide={guide} enabled={guideEnabled} className="min-h-11 gap-4 pe-8">
            <DialogTitle>{title}</DialogTitle>
          </GuideBeside>
        </DialogHeader>
        {/* The top padding, taken back by the margin, keeps a focus ring from being clipped. */}
        <div className="-mt-2 min-h-0 overflow-y-auto px-6 pb-6 pt-2">{children}</div>
        {footer && <DialogFooter>{footer}</DialogFooter>}
      </DialogContent>
    </Dialog>
  );
};

// ── ConfirmModal ─────────────────────────────────────────────────
export const ConfirmModal: React.FC<{
  guide?: GuideTopicId;
  guideEnabled?: boolean;
  open: boolean;
  onClose: () => void;
  onConfirm: () => void;
  title: string;
  description?: string;
  confirmLabel?: string;
  variant?: 'primary' | 'danger';
}> = ({
  open,
  onClose,
  onConfirm,
  title,
  description,
  guide,
  guideEnabled,
  confirmLabel,
  variant = 'primary',
}) => {
  const { t } = useTranslation();
  return (
    <Modal
      open={open}
      onClose={onClose}
      title={title}
      size="sm"
      footer={
        <>
          <Button variant="outline" onClick={onClose}>
            {t('crmCommon.cancel')}
          </Button>
          <Button
            variant={variant}
            onClick={() => {
              onConfirm();
              onClose();
            }}
          >
            {confirmLabel ?? t('crmCommon.confirm')}
          </Button>
        </>
      }
    >
      {description && (
        <GuideBeside guide={guide} enabled={guideEnabled}>
          <p
            style={{ fontSize: '13px', color: 'var(--hub-text-muted)', margin: 0, lineHeight: 1.6 }}
          >
            {description}
          </p>
        </GuideBeside>
      )}
    </Modal>
  );
};

// ── Skeleton ─────────────────────────────────────────────────────
export const Skeleton: React.FC<{
  width?: string | number;
  height?: string | number;
  style?: React.CSSProperties;
}> = ({ width = '100%', height = '14px', style }) => (
  <div
    style={{
      width,
      height,
      borderRadius: '6px',
      background:
        'linear-gradient(90deg, var(--hub-hover) 0%, var(--hub-active) 50%, var(--hub-hover) 100%)',
      backgroundSize: '200% 100%',
      animation: 'crm-skeleton 1.4s ease-in-out infinite',
      ...style,
    }}
  />
);

// ── SkeletonList ─────────────────────────────────────────────────
export const SkeletonList: React.FC<{ count?: number }> = ({ count = 4 }) => (
  <div style={{ display: 'flex', flexDirection: 'column', gap: '10px' }}>
    {Array.from({ length: count }).map((_, i) => (
      <div key={i} style={{ display: 'flex', alignItems: 'center', gap: '12px' }}>
        <Skeleton width={32} height={32} style={{ borderRadius: '8px', flexShrink: 0 }} />
        <div style={{ flex: 1, display: 'flex', flexDirection: 'column', gap: '6px' }}>
          <Skeleton width="40%" height="12px" />
          <Skeleton width="70%" height="10px" />
        </div>
      </div>
    ))}
  </div>
);

// ── Breadcrumbs ──────────────────────────────────────────────────
export const Breadcrumbs: React.FC<{ items: Array<{ label: string; to?: string }> }> = ({
  items,
}) => (
  <nav
    style={{
      display: 'flex',
      alignItems: 'center',
      gap: '6px',
      fontSize: '12px',
      color: 'var(--hub-text-muted)',
      marginBottom: '12px',
    }}
  >
    {items.map((item, i) => (
      <React.Fragment key={i}>
        {item.to ? (
          <Link to={item.to} style={{ color: 'var(--hub-text-muted)', textDecoration: 'none' }}>
            {item.label}
          </Link>
        ) : (
          <span dir="auto" style={{ color: 'var(--hub-text)' }}>
            {item.label}
          </span>
        )}
        {i < items.length - 1 && <span style={{ color: 'var(--hub-text-muted)' }}>/</span>}
      </React.Fragment>
    ))}
  </nav>
);

// ── LoadingSpinner ───────────────────────────────────────────────
export const LoadingSpinner: React.FC<{ size?: number }> = ({ size = 16 }) => (
  <motion.span
    animate={{ rotate: 360 }}
    transition={{ repeat: Infinity, duration: 1, ease: 'linear' }}
    style={{ display: 'inline-flex' }}
  >
    <Loader2 size={size} />
  </motion.span>
);
