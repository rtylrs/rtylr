import React, { useCallback, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';
import { uploadAsset } from '@voxire/api';
import { Upload, FileText } from 'lucide-react';
import { ACCENT } from './ui';

interface Props {
  accept?: string;
  onFile: (file: { name: string; sizeKb: number; type: string; url: string }) => void;
  hint?: string;
  /** Why no file can be added yet. Until it is gone, nothing is sent. */
  blocked?: string;
}

const DocumentUpload: React.FC<Props> = ({
  accept = '.pdf,.doc,.docx,.png,.jpg',
  onFile,
  hint,
  blocked,
}) => {
  const { t } = useTranslation('hrCommon');
  const [dragOver, setDragOver] = useState(false);
  const [uploading, setUploading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const ref = useRef<HTMLInputElement>(null);
  // The click handler checks `uploading`, but a drop or a file-input change
  // can arrive while a request is in flight. Refs update synchronously, so a
  // second gesture cannot start an overlapping upload that calls `onFile`
  // twice.
  const inFlight = useRef(false);

  const handleFile = useCallback(
    async (f: File) => {
      if (blocked) {
        toast.error(blocked);
        return;
      }
      if (inFlight.current) return;
      inFlight.current = true;
      setUploading(true);
      setError(null);
      try {
        const uploaded = await uploadAsset(f);
        onFile({
          name: f.name,
          sizeKb: Math.round((uploaded.size || f.size) / 1024),
          type: uploaded.mime || f.type || 'application/octet-stream',
          url: uploaded.url,
        });
      } catch (err) {
        setError(err instanceof Error ? err.message : t('hrDocuments.drop.failed'));
      } finally {
        inFlight.current = false;
        setUploading(false);
        if (ref.current) ref.current.value = '';
      }
    },
    [onFile, blocked, t]
  );

  const browse = (): void => {
    if (blocked) toast.error(blocked);
    else if (!uploading) ref.current?.click();
  };
  // Kept in reading order inside Arabic text.
  const types = `\u2066${accept.split(',').join(', ')}\u2069`;

  return (
    <div
      role="button"
      tabIndex={0}
      aria-disabled={!!blocked || uploading}
      onKeyDown={(e) => {
        if (e.key !== 'Enter' && e.key !== ' ') return;
        e.preventDefault();
        browse();
      }}
      onDragOver={(e) => {
        e.preventDefault();
        setDragOver(!blocked);
      }}
      onDragLeave={() => setDragOver(false)}
      onDrop={(e) => {
        e.preventDefault();
        setDragOver(false);
        const f = e.dataTransfer.files?.[0];
        if (f) void handleFile(f);
      }}
      onClick={browse}
      className="focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[var(--app-focus,var(--dash-text-dim))]"
      style={{
        padding: 24,
        borderRadius: 12,
        border: `1.5px dashed ${dragOver ? ACCENT : 'var(--hr-border)'}`,
        background: dragOver ? `${ACCENT}11` : 'var(--hr-card)',
        textAlign: 'center',
        cursor: blocked ? 'not-allowed' : uploading ? 'wait' : 'pointer',
        transition: 'background 0.15s, border-color 0.15s',
      }}
    >
      <div
        style={{
          display: 'inline-flex',
          padding: 12,
          borderRadius: 12,
          background: `${ACCENT}22`,
          color: ACCENT,
          opacity: blocked ? 0.5 : 1,
          marginBottom: 10,
        }}
      >
        {dragOver || uploading ? <Upload size={20} /> : <FileText size={20} />}
      </div>
      <div style={{ fontSize: 13, fontWeight: 600, color: 'var(--hr-text)' }}>
        {blocked ?? (uploading ? t('hrDocuments.drop.uploading') : t('hrDocuments.drop.here'))}
      </div>
      <div style={{ fontSize: 11, color: 'var(--hr-text-muted)', marginTop: 4 }}>
        {blocked ? types : (hint ?? t('hrDocuments.drop.browse', { types }))}
      </div>
      {error && <div style={{ fontSize: 11, color: '#ef4444', marginTop: 8 }}>{error}</div>}
      <input
        ref={ref}
        type="file"
        accept={accept}
        style={{ display: 'none' }}
        onClick={(e) => e.stopPropagation()}
        onChange={(e) => {
          const f = e.target.files?.[0];
          if (f) void handleFile(f);
        }}
      />
    </div>
  );
};

export default DocumentUpload;
