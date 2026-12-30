import { GuideBeside } from '../GuideBeside';
import React, { useLayoutEffect, useRef } from 'react';
import { useTranslation } from 'react-i18next';
import { AlertTriangle } from 'lucide-react';
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
  DialogDescription,
  DialogFooter,
  Button,
} from '../ui';
import { useTapRest } from '../../hooks/useTapRest';

export interface ConfirmDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  guide?: import('@voxire/guide').GuideTopicId;
  guideEnabled?: boolean;
  title: React.ReactNode;
  description?: React.ReactNode;
  confirmLabel?: string;
  cancelLabel?: string;
  destructive?: boolean;
  onConfirm: () => void | Promise<void>;
  isLoading?: boolean;
  /**
   * For an answer that cannot be taken back: a press right after the question
   * opens is ignored, and it stays open until `onConfirm` is done.
   */
  guardTaps?: boolean;
  /** Where focus goes afterwards. Without it, focus is lost unless the page places it. */
  onCloseAutoFocus?: (event: Event) => void;
}

export const ConfirmDialog: React.FC<ConfirmDialogProps> = ({
  open,
  onOpenChange,
  guide,
  guideEnabled,
  title,
  description,
  confirmLabel,
  cancelLabel,
  destructive,
  onConfirm,
  isLoading,
  guardTaps = false,
  onCloseAutoFocus,
}) => {
  const { t } = useTranslation();
  // Defaults resolved here rather than in the parameter list, which is evaluated
  // per render but cannot reach a hook.
  const confirmText = confirmLabel ?? t('common.confirm');
  const cancelText = cancelLabel ?? t('common.cancel');
  const confirming = useRef(false);
  const tapRest = useTapRest();
  useLayoutEffect(() => {
    if (open) tapRest.start();
  }, [open, tapRest]);
  const isStrayTap = (): boolean => guardTaps && tapRest.isResting();

  const dismiss = () => {
    if (guardTaps && confirming.current) return;
    onOpenChange(false);
  };
  const handleConfirm = async () => {
    if (confirming.current || isStrayTap()) return;
    confirming.current = true;
    try {
      await onConfirm();
    } finally {
      confirming.current = false;
    }
    onOpenChange(false);
  };

  return (
    <Dialog open={open} onOpenChange={(next) => (next ? onOpenChange(true) : dismiss())}>
      <DialogContent
        onCloseAutoFocus={onCloseAutoFocus}
        onPointerDownOutside={(event) => {
          if (isStrayTap()) event.preventDefault();
        }}
      >
        <DialogHeader>
          <div className="flex items-center gap-3">
            {destructive && (
              <div
                className="h-9 w-9 rounded-full flex items-center justify-center shrink-0"
                style={{ background: 'var(--status-cancelled-bg)' }}
              >
                <AlertTriangle size={16} style={{ color: 'var(--status-cancelled)' }} />
              </div>
            )}
            <GuideBeside guide={guide} enabled={guideEnabled} className="min-h-11 gap-4 pe-8">
              <DialogTitle>{title}</DialogTitle>
            </GuideBeside>
          </div>
          {description && <DialogDescription className="mt-2">{description}</DialogDescription>}
        </DialogHeader>
        <DialogFooter>
          <Button
            variant="secondary"
            onClick={() => {
              if (!isStrayTap()) dismiss();
            }}
            disabled={isLoading}
          >
            {cancelText}
          </Button>
          <Button
            variant={destructive ? 'destructive' : 'default'}
            onClick={handleConfirm}
            disabled={isLoading}
          >
            {confirmText}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
};

export default ConfirmDialog;
