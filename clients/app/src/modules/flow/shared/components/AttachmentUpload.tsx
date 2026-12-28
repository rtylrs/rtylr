import React, { useCallback, useEffect, useId, useLayoutEffect, useRef, useState } from 'react';
import { uploadAsset, UploadError } from '@voxire/api';
import { getCdnBaseUrl } from '@voxire/config';
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogTitle,
} from '../../../../shared/components/ui/dialog';
import { ExternalLink, Upload, FileText, Image as ImageIcon, X, AlertCircle } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import type { TFunction } from 'i18next';
import { Attachment, useFlowStore } from '../stores/flowStore';
import ConfirmDialog from './ConfirmDialog';
import {
  useResolveAssetUrl,
  useSignedAssetUrl,
  type AssetVariant,
} from '../hooks/queries/useSignedAssetUrl';

interface AttachmentUploadProps {
  attachments: Attachment[];
  /** A draft has no task id yet. Hold validated files until the task exists. */
  onQueue?: (file: File) => void;
  onAdd?: (name: string, size: number, mime: string, url: string) => void | Promise<void>;
  onRemove?: (id: string) => void;
  /**
   * Whether the viewer may remove this attachment. The server lets the uploader
   * remove their own and project admins remove any, so the button is offered
   * only where the delete will succeed. Defaults to every attachment.
   */
  canRemove?: (attachment: Attachment) => boolean;
  disabled?: boolean;
  /** Names by user id, for people the business team list does not cover. */
  peopleNames?: Record<string, string>;
  /** The attachment list request failed, so the empty list is not the truth. */
  loadFailed?: boolean;
}

// The CDN's default cap (CDN_MAX_UPLOAD_MB). A larger file is refused here so
// the person is told why instead of waiting on a request a proxy may cut off.
const MAX_ATTACHMENT_BYTES = 100 * 1024 * 1024;

/**
 * Mounted uploaders, oldest first. A task page and the task drawer opened over
 * it both mount one, and both listen on the document, so only the last one
 * mounted (the view on top) takes a pasted file.
 */
const pasteTargets: symbol[] = [];

/**
 * A modal that does not hold this uploader is open over it. Modals hide what is
 * behind them (Radix marks it aria-hidden); non-modal ones such as the cookie
 * banner or a date picker do not count.
 */
function coveredByModal(root: HTMLElement | null): boolean {
  if (!root) return true;
  if (root.closest('[aria-hidden="true"], [inert]')) return true;
  return Array.from(document.querySelectorAll('[aria-modal="true"]')).some(
    (modal) => !modal.contains(root)
  );
}

class EmptyFileError extends Error {}
class TooLargeError extends Error {}
class SaveError extends Error {}

/** A translated reason an attachment was not added, never the raw server text. */
export function attachmentErrorMessage(err: unknown, t: TFunction): string {
  if (err instanceof EmptyFileError) return t('flow.taskDetail.attachmentErrors.empty');
  if (err instanceof TooLargeError) return t('flow.taskDetail.attachmentErrors.tooLarge');
  // fetch rejects with a TypeError when the request never got an answer.
  if (err instanceof TypeError) return t('flow.taskDetail.attachmentErrors.network');
  if (err instanceof UploadError) {
    switch (err.statusCode) {
      case 401:
        return t('flow.taskDetail.attachmentErrors.signedOut');
      case 403:
        return t('flow.taskDetail.attachmentErrors.denied');
      case 413:
        return t('flow.taskDetail.attachmentErrors.tooLarge');
      case 422:
        return t('flow.taskDetail.attachmentErrors.blocked');
      case 501:
        return t('flow.taskDetail.attachmentErrors.unavailable');
      // The CDN's answer for a file whose type it cannot read or does not keep.
      case 415:
        return t('flow.taskDetail.attachmentErrors.unreadable');
    }
  }
  return t('flowToasts.attachment.addFailed');
}

function hasFiles(data: DataTransfer | null): boolean {
  return Boolean(data && Array.from(data.types ?? []).includes('Files'));
}

function isTextField(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  return (
    target instanceof HTMLInputElement ||
    target instanceof HTMLTextAreaElement ||
    target.isContentEditable
  );
}

/**
 * The attachment's address when it is safe to load or link: http(s) only. The
 * URL is stored as given by whoever attached the file, so anything else (a
 * `javascript:` link, say) is not rendered.
 */
export function safeAttachmentUrl(url: string | undefined): string | null {
  if (!url) return null;
  try {
    // A relative address is a path on the CDN, which is where uploads live.
    const parsed = new URL(url, `${getCdnBaseUrl()}/`);
    return parsed.protocol === 'https:' || parsed.protocol === 'http:' ? parsed.href : null;
  } catch {
    return null;
  }
}

// A 4:3 frame holds both wide desktop and tall phone screenshots. The image is
// fitted inside it, not cropped, so the thumbnail shows the whole picture.
const THUMB_FRAME =
  'h-12 w-16 shrink-0 rounded-md overflow-hidden flex items-center justify-center';

/**
 * An attachment image loaded through a signed link. It asks for a resized copy
 * first and falls back to the original if the CDN cannot resize this file, then
 * to the placeholder if neither loads.
 */
interface SignedImageProps {
  url: string;
  name: string;
  variant: Exclude<AssetVariant, 'original'>;
  className: string;
  style?: React.CSSProperties;
  loading?: 'lazy' | 'eager';
  placeholder: React.ReactNode;
}

// Keyed by url so the fallback state below starts fresh for each file. A row
// reused for another attachment would otherwise keep the previous file's
// "resized copy failed" state and skip the new file's resized copy.
const SignedImage: React.FC<SignedImageProps> = (props) => (
  <SignedImageForUrl key={props.url} {...props} />
);

const SignedImageForUrl: React.FC<SignedImageProps> = ({
  url,
  name,
  variant,
  className,
  style,
  loading,
  placeholder,
}) => {
  const [useOriginal, setUseOriginal] = useState(false);
  const resized = useSignedAssetUrl(useOriginal ? null : url, variant);
  const original = useSignedAssetUrl(useOriginal ? url : null, 'original');
  const signed = useOriginal ? original : resized;
  const [failedSrc, setFailedSrc] = useState<string | null>(null);
  if (!signed.url) return signed.loading ? null : <>{placeholder}</>;
  if (failedSrc === signed.url) return <>{placeholder}</>;
  return (
    <img
      src={signed.url}
      alt={name}
      loading={loading}
      decoding="async"
      onError={() => {
        if (!useOriginal) setUseOriginal(true);
        else setFailedSrc(signed.url);
      }}
      className={className}
      style={style}
    />
  );
};

const AttachmentThumb: React.FC<{ url: string; name: string }> = ({ url, name }) => (
  <span
    className={THUMB_FRAME}
    style={{ border: '1px solid var(--flow-border)', background: 'var(--flow-card)' }}
  >
    <SignedImage
      url={url}
      name={name}
      variant="thumbnail"
      loading="lazy"
      className="h-full w-full object-contain"
      placeholder={<ImageIcon size={16} style={{ color: 'var(--flow-text-muted)' }} />}
    />
  </span>
);

const PreviewBody: React.FC<{ url: string; name: string }> = ({ url, name }) => {
  const { t } = useTranslation();
  // "Open original" is the untouched upload; the dialog shows a copy capped
  // at a screen-sized width, which loads much faster for large screenshots.
  const original = useSignedAssetUrl(url, 'original');
  return (
    <>
      <SignedImage
        url={url}
        name={name}
        variant="preview"
        loading="eager"
        className="max-h-[75vh] w-full rounded-md object-contain"
        style={{ background: 'var(--flow-hover)' }}
        placeholder={
          <div
            role="status"
            className="h-[40vh] rounded-md flex flex-col items-center justify-center gap-2 text-flow-meta"
            style={{ background: 'var(--flow-hover)', color: 'var(--flow-text-muted)' }}
          >
            <AlertCircle size={20} />
            <span>{t('flow.taskDetail.fileUnavailable')}</span>
          </div>
        }
      />
      {original.url && (
        <a
          href={original.url}
          target="_blank"
          rel="noopener noreferrer"
          className="inline-flex items-center gap-1.5 text-flow-meta font-medium hover:underline"
          style={{ color: 'var(--flow-text-muted)' }}
        >
          <ExternalLink size={12} />
          {t('flow.taskDetail.openOriginal')}
        </a>
      )}
    </>
  );
};

function formatSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
}

export async function uploadTaskFile(file: File) {
  const uploaded = await uploadAsset(file);
  return {
    name: file.name,
    size: uploaded.size || file.size,
    mime: uploaded.mime || file.type,
    url: uploaded.url,
  };
}

export const AttachmentUpload: React.FC<AttachmentUploadProps> = ({
  attachments,
  onQueue,
  onAdd,
  onRemove,
  canRemove,
  disabled,
  peopleNames,
  loadFailed,
}) => {
  const { t } = useTranslation();
  const hintId = useId();
  const members = useFlowStore((state) => state.members);
  const resolveUrl = useResolveAssetUrl();
  const [preview, setPreview] = useState<{ name: string; url: string } | null>(null);
  const uploaderName = (id: string): string =>
    members.find((member) => String(member.id) === String(id))?.name ??
    peopleNames?.[String(id)] ??
    id;
  const ref = useRef<HTMLInputElement>(null);
  const [uploading, setUploading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  // Removing cannot be undone, so it asks first, like deleting a task.
  const [asking, setAsking] = useState<Attachment | null>(null);
  const addButton = useRef<HTMLButtonElement>(null);
  const removeButton = useRef<HTMLButtonElement | null>(null);
  // Set while the question is open and cleared by its answer: a second tap on
  // Delete finds nothing left to remove.
  const askedId = useRef<string | null>(null);
  const removedId = useRef<string | null>(null);
  const ask = (attachment: Attachment, button: HTMLButtonElement) => {
    removeButton.current = button;
    askedId.current = attachment.id;
    setAsking(attachment);
  };
  const stopAsking = () => {
    askedId.current = null;
    setAsking(null);
  };
  const confirmRemove = () => {
    const id = askedId.current;
    if (!id) return;
    removedId.current = id;
    stopAsking();
    onRemove?.(id);
  };
  // The dialog has no trigger of its own to hand the focus back to.
  const wasAsking = useRef(false);
  useEffect(() => {
    if (wasAsking.current && !asking) removeButton.current?.focus();
    wasAsking.current = asking !== null;
  }, [asking]);
  // The focused button goes with its file.
  useLayoutEffect(() => {
    if (!removedId.current || attachments.some((a) => a.id === removedId.current)) return;
    removedId.current = null;
    if (document.activeElement === document.body) addButton.current?.focus();
  }, [attachments]);

  const [dragging, setDragging] = useState(false);
  const canAdd = Boolean(onAdd || onQueue) && !disabled;

  const addFiles = useCallback(
    async (files: File[]) => {
      if (!canAdd || files.length === 0 || uploading) return;
      setUploading(true);
      setError(null);
      try {
        for (const file of files) {
          if (file.size === 0) throw new EmptyFileError();
          if (file.size > MAX_ATTACHMENT_BYTES) throw new TooLargeError();
          if (onQueue) {
            onQueue(file);
            continue;
          }
          const uploaded = await uploadTaskFile(file);
          try {
            await onAdd?.(uploaded.name, uploaded.size, uploaded.mime, uploaded.url);
          } catch {
            throw new SaveError();
          }
        }
      } catch (err) {
        setError(attachmentErrorMessage(err, t));
      } finally {
        setUploading(false);
      }
    },
    [canAdd, onAdd, onQueue, t, uploading]
  );

  const handleFile = (e: React.ChangeEvent<HTMLInputElement>) => {
    const files = Array.from(e.target.files ?? []);
    e.target.value = '';
    void addFiles(files);
  };

  // A screenshot pasted anywhere on the open task is attached, unless it is
  // pasted into a text field together with text, which belongs to that field.
  // Registered once per mount, so the order of pasteTargets stays the order the
  // views opened in; the latest committed state is read through a ref.
  const rootRef = useRef<HTMLDivElement>(null);
  const pasteState = useRef({ addFiles, canAdd });
  useLayoutEffect(() => {
    pasteState.current = { addFiles, canAdd };
  }, [addFiles, canAdd]);
  useEffect(() => {
    const token = Symbol('paste target');
    pasteTargets.push(token);
    const onPaste = (event: ClipboardEvent) => {
      if (pasteTargets[pasteTargets.length - 1] !== token) return;
      if (coveredByModal(rootRef.current)) return;
      if (!pasteState.current.canAdd) return;
      const data = event.clipboardData;
      const files = Array.from(data?.files ?? []);
      if (files.length === 0) return;
      if (isTextField(event.target) && Array.from(data?.types ?? []).includes('text/plain')) {
        return;
      }
      event.preventDefault();
      void pasteState.current.addFiles(files);
    };
    document.addEventListener('paste', onPaste);
    return () => {
      document.removeEventListener('paste', onPaste);
      pasteTargets.splice(pasteTargets.indexOf(token), 1);
    };
  }, []);

  const dropHandlers = canAdd
    ? {
        onDragOver: (event: React.DragEvent) => {
          if (!hasFiles(event.dataTransfer)) return;
          event.preventDefault();
          event.dataTransfer.dropEffect = 'copy';
          setDragging(true);
        },
        onDragLeave: (event: React.DragEvent) => {
          const next = event.relatedTarget;
          if (!(next instanceof Node) || !event.currentTarget.contains(next)) setDragging(false);
        },
        onDrop: (event: React.DragEvent) => {
          setDragging(false);
          const files = Array.from(event.dataTransfer?.files ?? []);
          if (files.length === 0) return;
          event.preventDefault();
          void addFiles(files);
        },
      }
    : {};

  return (
    <div ref={rootRef} {...dropHandlers}>
      <div className="space-y-1.5 mb-2">
        {attachments.map((a) => {
          const isImage = a.mime.startsWith('image');
          const Icon = isImage ? ImageIcon : FileText;
          const href = safeAttachmentUrl(a.url);
          const open = () => {
            if (!href) return;
            if (isImage) {
              setPreview({ name: a.name, url: href });
              return;
            }
            // Open the tab inside the click, so it is not blocked as a popup,
            // then point it at the signed link once that arrives.
            const tab = window.open('about:blank', '_blank');
            void resolveUrl(href).then((link) => {
              if (tab) {
                tab.opener = null;
                tab.location.href = link;
              } else {
                window.open(link, '_blank', 'noopener,noreferrer');
              }
            });
          };
          return (
            <div
              key={a.id}
              className="flex items-center gap-2 px-2.5 py-2 rounded-lg group"
              style={{
                background: 'var(--flow-hover)',
                border: '1px solid var(--flow-border)',
              }}
            >
              <button
                type="button"
                onClick={open}
                disabled={!href}
                className="flex flex-1 min-w-0 items-center gap-2.5 text-start disabled:cursor-default"
                aria-label={href ? t('flow.taskDetail.openAttachment', { name: a.name }) : a.name}
              >
                {isImage && href ? (
                  <AttachmentThumb url={href} name={a.name} />
                ) : (
                  <Icon
                    size={14}
                    className="shrink-0"
                    style={{ color: 'var(--flow-text-muted)' }}
                  />
                )}
                <span className="flex-1 min-w-0">
                  <span
                    // As wide as the name, so it starts at the icon and is cut
                    // at its own end in either script.
                    dir="auto"
                    className="block w-fit max-w-full truncate text-flow-meta font-medium"
                    style={{ color: 'var(--flow-text)' }}
                  >
                    {a.name}
                  </span>
                  <span
                    className="block text-flow-meta"
                    style={{ color: 'var(--flow-text-muted)' }}
                  >
                    {/* A name, not the raw user id. This read "47.0 KB · 9403",
                      crediting the uploader with a database key (rtylr#1079).
                      The attachment DTO carries only `uploadedBy`, so the id is
                      resolved against the member list here; an id with no
                      member still falls back to itself rather than to an empty
                      string, since a missing name should not read as nobody. */}
                    {formatSize(a.size)} · {uploaderName(a.uploadedBy)}
                  </span>
                </span>
              </button>
              {onRemove && !disabled && (canRemove?.(a) ?? true) && (
                <button
                  type="button"
                  onClick={(event) => ask(a, event.currentTarget)}
                  aria-label={t('flow.taskDetail.removeAttachmentLabel')}
                  className="flow-reveal-on-hover flex h-5 w-5 shrink-0 items-center justify-center rounded-sm hover:bg-[var(--flow-active)] pointer-coarse:h-[44px] pointer-coarse:w-[44px]"
                  style={{ color: 'var(--flow-text-dim)' }}
                >
                  <X size={12} />
                </button>
              )}
            </div>
          );
        })}
      </div>
      <div>
        <button
          ref={addButton}
          type="button"
          onClick={() => {
            if (!uploading && !disabled) ref.current?.click();
          }}
          disabled={uploading || disabled}
          aria-describedby={canAdd ? hintId : undefined}
          className="flex items-center gap-2 px-3 py-2 rounded-lg text-flow-meta w-full transition-colors disabled:opacity-50"
          style={{
            background: dragging ? 'var(--flow-active)' : 'var(--flow-input-bg)',
            border: `1px dashed ${dragging ? 'var(--flow-border-focus)' : 'var(--flow-border-control)'}`,
            color: 'var(--flow-text-muted)',
            cursor: uploading ? 'wait' : disabled ? 'not-allowed' : 'pointer',
          }}
        >
          <Upload size={12} />
          {uploading
            ? t('flow.taskDetail.uploadingAttachment')
            : t('flow.taskDetail.addAttachment')}
        </button>
        {canAdd && (
          <p id={hintId} className="mt-1 text-flow-meta" style={{ color: 'var(--flow-text-dim)' }}>
            {t('flow.taskDetail.attachmentDropHint')}
          </p>
        )}
      </div>
      {loadFailed && (
        <p role="alert" className="mt-1 text-flow-meta" style={{ color: 'var(--flow-danger-fg)' }}>
          {t('flow.taskDetail.attachmentsLoadFailed')}
        </p>
      )}
      {error && (
        <p role="alert" className="mt-1 text-flow-meta" style={{ color: 'var(--flow-danger-fg)' }}>
          {error}
        </p>
      )}
      <Dialog open={preview !== null} onOpenChange={(next) => !next && setPreview(null)}>
        <DialogContent className="portal-flow-dialog max-w-[min(96vw,1100px)]">
          <div className="p-3 sm:p-4">
            <DialogTitle className="pe-8 text-sm font-medium truncate">{preview?.name}</DialogTitle>
            <DialogDescription className="sr-only">
              {t('flow.taskDetail.attachmentPreview')}
            </DialogDescription>
            {preview && <PreviewBody url={preview.url} name={preview.name} />}
          </div>
        </DialogContent>
      </Dialog>
      <ConfirmDialog
        open={asking !== null}
        onOpenChange={(open) => !open && stopAsking()}
        title={t('flow.taskDetail.removeAttachmentLabel')}
        description={
          <>
            {t('flow.taskMenu.deleteConfirmPrefix')}{' '}
            <strong dir="auto" className="[overflow-wrap:anywhere]">
              {asking?.name}
            </strong>
            {t('flow.taskMenu.deleteConfirmSuffix')}
          </>
        }
        confirmLabel={t('flowCommon.delete')}
        cancelLabel={t('flowCommon.cancel')}
        onConfirm={confirmRemove}
      />
      <input ref={ref} type="file" multiple className="hidden" onChange={handleFile} />
    </div>
  );
};

export default AttachmentUpload;
