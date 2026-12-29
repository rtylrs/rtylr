import { GuideBeside } from '../../shared/components/GuideBeside';
import React, { useContext } from 'react';
import { useState, useRef, useEffect } from 'react';
import { useTranslation } from 'react-i18next';
import { QueryClientContext, useQuery } from '@tanstack/react-query';
import { Check, Copy, ExternalLink } from 'lucide-react';
import { cn } from '@voxire/ui';
import { HelmetContainer } from '@voxire/components';
import { toast } from 'sonner';
import { QRCode } from 'react-qrcode-logo';
import { saveAs } from 'file-saver';
import { configClient } from '../../shared/lib/clients';
import { useUserStore } from '../../shared/stores/userStore';
import { useCustomDomain } from '../../shared/hooks/queries/useBusiness';
import { useMenuBranches, useMenuTables } from '../../shared/hooks/queries/useMenuBuilder';
import { QrCodeTemplate, QrCodeTemplates, QrOptions } from './templates';

import { PORTAL_URL, buildPublicMenuUrl, buildPublicMenuUrlById } from '@voxire/config';

interface QrTargetControlsProps {
  businessSlug: string;
  businessId?: string | number;
  selectedBranchSlug: string;
  selectedTableId: string;
  useCustomDomain: boolean;
  onBranchChange: (slug: string) => void;
  onTableChange: (id: string, label: string) => void;
  onUseCustomDomainChange: (checked: boolean) => void;
  onVerifiedDomainChange: (domain: string) => void;
  onResolvedSlugChange: (slug: string) => void;
}

const QrTargetControls: React.FC<QrTargetControlsProps> = ({
  businessSlug,
  businessId,
  selectedBranchSlug,
  selectedTableId,
  useCustomDomain: useCustomDomainChecked,
  onBranchChange,
  onTableChange,
  onUseCustomDomainChange,
  onVerifiedDomainChange,
  onResolvedSlugChange,
}) => {
  const { t } = useTranslation();
  const numericBusinessId = Number(businessId ?? 0);
  const { data: configSlugData = '' } = useQuery<string>({
    queryKey: ['qr-business-slug', numericBusinessId],
    enabled: !businessSlug && numericBusinessId > 0,
    queryFn: async () => {
      const response = await configClient.getConfig({});
      return response.business?.slug?.trim() ?? '';
    },
  });
  const effectiveSlug = businessSlug || configSlugData;

  useEffect(() => {
    if (configSlugData) onResolvedSlugChange(configSlugData);
  }, [configSlugData, onResolvedSlugChange]);

  const { data: branches = [] } = useMenuBranches(effectiveSlug);
  const { data: allTables = [] } = useMenuTables();
  const { data: domainData } = useCustomDomain();

  const verifiedDomain =
    domainData?.status === 'verified' && domainData.domain ? domainData.domain : '';

  useEffect(() => {
    onVerifiedDomainChange(verifiedDomain);
  }, [verifiedDomain, onVerifiedDomainChange]);

  const selectedBranch = branches.find((b) => b.slug === selectedBranchSlug);
  const filteredTables = selectedBranch
    ? allTables.filter((tb) => tb.locationId === 0 || tb.locationId === selectedBranch.id)
    : allTables;

  if (branches.length === 0 && filteredTables.length === 0 && !verifiedDomain) {
    return null;
  }

  return (
    <div
      className="flex flex-wrap items-center gap-3 rounded-xl border p-4"
      style={{ background: 'var(--dash-card)', borderColor: 'var(--dash-border)' }}
    >
      {branches.length > 0 && (
        <GuideBeside guide="menu.code.branch" className="min-h-11 gap-4 pe-4">
          <label className="flex min-w-0 flex-wrap items-center gap-2 text-xs text-muted [overflow-wrap:anywhere]">
            <span>{t('design.qr.branch', 'Branch')}</span>
            <select
              aria-label={t('design.qr.branch', 'Branch')}
              value={selectedBranchSlug}
              onChange={(e) => {
                onBranchChange(e.target.value);
                onTableChange('', '');
              }}
              className="min-h-11 min-w-0 rounded-lg border px-2.5 py-1.5 text-base"
              style={{
                background: 'var(--dash-input-bg)',
                borderColor: 'var(--dash-border)',
                color: 'var(--dash-text)',
              }}
            >
              <option value="">{t('design.qr.allBranches', 'All branches')}</option>
              {branches.map((b) => (
                <option key={b.id} value={b.slug}>
                  {b.name}
                </option>
              ))}
            </select>
          </label>
        </GuideBeside>
      )}
      {filteredTables.length > 0 && (
        <label className="flex min-w-0 flex-wrap items-center gap-2 text-xs text-muted [overflow-wrap:anywhere]">
          <span>{t('design.qr.tableCounter', 'Table / Counter')}</span>
          <select
            aria-label={t('design.qr.tableCounter', 'Table / Counter')}
            value={selectedTableId}
            onChange={(e) => {
              const found = filteredTables.find((tb) => tb.id === e.target.value);
              onTableChange(e.target.value, found?.label ?? '');
            }}
            className="min-h-11 min-w-0 rounded-lg border px-2.5 py-1.5 text-base"
            style={{
              background: 'var(--dash-input-bg)',
              borderColor: 'var(--dash-border)',
              color: 'var(--dash-text)',
            }}
          >
            <option value="">{t('design.qr.generalMenuQr', 'General menu QR')}</option>
            {filteredTables.map((tb) => (
              <option key={tb.id} value={tb.id}>
                {tb.label}
              </option>
            ))}
          </select>
        </label>
      )}
      {verifiedDomain && (
        <GuideBeside guide="menu.code.domain" className="min-h-11 gap-4 pe-4">
          <label className="flex min-w-0 flex-wrap items-center gap-2 text-xs text-muted [overflow-wrap:anywhere]">
            <input
              type="checkbox"
              checked={useCustomDomainChecked}
              onChange={(e) => onUseCustomDomainChange(e.target.checked)}
            />
            <span>
              {t('design.qr.useCustomDomain', {
                domain: verifiedDomain,
                defaultValue: 'Use custom domain ({{domain}})',
              })}
            </span>
          </label>
        </GuideBeside>
      )}
    </div>
  );
};

function QrCode() {
  const { t } = useTranslation();
  const { user } = useUserStore();
  const queryClient = useContext(QueryClientContext);
  const [resolvedSlug, setResolvedSlug] = useState('');
  const businessSlug = user?.businessSlug || user?.business_slug || resolvedSlug;
  const businessId = user?.businessId ?? user?.id;

  const [selectedBranchSlug, setSelectedBranchSlug] = useState('');
  const [selectedTableId, setSelectedTableId] = useState('');
  const [selectedTableLabel, setSelectedTableLabel] = useState('');
  const [customDomain, setCustomDomain] = useState('');
  const [useCustomDomain, setUseCustomDomain] = useState(false);

  // A slug gives the branded https://<slug>.rtylr.com[/<branch>] URL;
  // without one the business is addressed by id in the POS-style /b/<id>/menu form.
  const baseMenuUrl =
    useCustomDomain && customDomain
      ? `https://${customDomain}${selectedBranchSlug ? `/menu/${selectedBranchSlug}` : '/menu'}`
      : businessSlug
        ? buildPublicMenuUrl(businessSlug, selectedBranchSlug || undefined)
        : businessId != null
          ? buildPublicMenuUrlById(businessId)
          : PORTAL_URL;

  const menuUrl = selectedTableId
    ? `${baseMenuUrl}?table=${encodeURIComponent(selectedTableId)}&tableLabel=${encodeURIComponent(selectedTableLabel || `Table ${selectedTableId}`)}`
    : baseMenuUrl;
  const initialUrl = menuUrl;

  const [qrOptions, setQrOptions] = useState<QrOptions>({
    url: initialUrl,
    size: 150,
    fgColor: '#000000',
    bgColor: '#ffffff',
    logoImage: false,
    logoWidth: 50,
    logoHeight: 50,
    eyeRadius: 10,
    qrStyle: 'squares',
  });
  const [isLogoLoaded, setIsLogoLoaded] = useState(false);
  const [copiedUrl, setCopiedUrl] = useState(false);

  const qrRef = useRef(null);

  const handleCopyUrl = async () => {
    const urlToCopy = qrOptions.url || menuUrl;
    if (!urlToCopy) return;
    try {
      await navigator.clipboard.writeText(urlToCopy);
      setCopiedUrl(true);
      toast.success(t('qrCodes.linkCopied', 'Menu link copied'));
      setTimeout(() => setCopiedUrl(false), 1800);
    } catch {
      toast.error(t('qrCodes.copyFailed', 'Could not copy link'));
    }
  };

  useEffect(() => {
    setQrOptions((current) => ({
      ...current,
      url: menuUrl,
    }));
  }, [menuUrl]);

  const handleInputChange = (e: React.ChangeEvent<HTMLInputElement | HTMLSelectElement>) => {
    const target = e.target as HTMLInputElement;
    const value =
      target.type === 'checkbox'
        ? target.checked
        : target.type === 'number'
          ? // <input type="number"> reports a string; react-qrcode-logo only
            // honors eyeRadius/logoWidth/logoHeight when they are numbers.
            Number(target.value) || 0
          : target.value;
    const name = target.name;
    setQrOptions((current) => ({ ...current, [name]: value }));
  };

  const handleDownload = async () => {
    if (qrOptions.logoImage && !isLogoLoaded) {
      toast.error('Please wait for the logo to load before downloading.');
      return;
    }

    if (!qrRef.current) return;
    try {
      const { default: html2canvas } = await import('html2canvas');
      const canvas = await html2canvas(qrRef.current);
      canvas.toBlob((blob) => {
        if (blob) {
          saveAs(blob, 'qr-code.png');
        } else {
          toast.error(t('qrCodes.exportFailed', 'Failed to export the QR code.'));
        }
      });
    } catch {
      toast.error(t('qrCodes.exportFailed', 'Failed to export the QR code.'));
    }
  };

  useEffect(() => {
    if (!qrOptions.logoImage) {
      setIsLogoLoaded(true);
      return;
    }
    const logoSrc = typeof user?.logo === 'string' ? user.logo : '';
    if (!logoSrc) {
      // No logo exists, so nothing is awaited and the download must not be blocked.
      setIsLogoLoaded(true);
      return;
    }
    let cancelled = false;
    setIsLogoLoaded(false);
    const img = new Image();
    img.onload = () => {
      if (!cancelled) setIsLogoLoaded(true);
    };
    img.onerror = () => {
      if (cancelled) return;
      toast.error('Failed to load logo image.');
      setIsLogoLoaded(false);
    };
    img.src = logoSrc;
    return () => {
      cancelled = true;
      img.onload = null;
      img.onerror = null;
    };
  }, [qrOptions.logoImage, user?.logo]);

  return (
    <>
      <HelmetContainer title="QR code generator · rtylr" />
      <div className="space-y-6">
        <GuideBeside guide="menu.code" className="min-h-11 gap-4 pe-4">
          <h1 className="text-2xl font-bold text-primary">QR Code Generator</h1>
        </GuideBeside>
        {queryClient && (
          <QrTargetControls
            businessSlug={businessSlug}
            businessId={businessId}
            selectedBranchSlug={selectedBranchSlug}
            selectedTableId={selectedTableId}
            useCustomDomain={useCustomDomain}
            onBranchChange={setSelectedBranchSlug}
            onTableChange={(id, label) => {
              setSelectedTableId(id);
              setSelectedTableLabel(label);
            }}
            onUseCustomDomainChange={setUseCustomDomain}
            onVerifiedDomainChange={setCustomDomain}
            onResolvedSlugChange={setResolvedSlug}
          />
        )}
        <div className="grid grid-cols-1 lg:grid-cols-2 gap-6">
          <div
            className="rounded-xl p-5 border shadow-card space-y-4"
            style={{ background: 'var(--dash-card)', borderColor: 'var(--dash-border)' }}
          >
            <div className="flex flex-wrap gap-2">
              {QrCodeTemplates.map((template) => (
                <div
                  key={template.name}
                  className={cn(
                    'cursor-pointer rounded-lg border-2 p-1 transition-colors',
                    template.name === qrOptions.name ? 'border-accent' : 'border-black/10'
                  )}
                >
                  <QrCodeTemplate
                    {...template}
                    url={qrOptions.url}
                    logo={(user?.logo as string) ?? ''}
                    setQrOptions={() => {
                      setQrOptions({
                        ...qrOptions,
                        ...template,
                        size: 150,
                      });
                    }}
                  />
                </div>
              ))}
            </div>

            <div className="flex flex-wrap items-center gap-3">
              <label className="text-sm font-medium text-primary w-40">Background Color</label>
              <input
                type="color"
                name="backgroundColor"
                value={qrOptions.backgroundColor}
                onChange={handleInputChange}
              />
            </div>

            <div className="flex flex-wrap items-center gap-3">
              <label className="text-sm font-medium text-primary w-40">QR Background Color</label>
              <input
                type="color"
                name="bgColor"
                value={qrOptions.bgColor}
                onChange={handleInputChange}
              />
            </div>

            <div className="flex flex-wrap items-center gap-3">
              <label className="text-sm font-medium text-primary w-40">Color</label>
              <input
                type="color"
                name="fgColor"
                value={qrOptions.fgColor}
                onChange={handleInputChange}
              />
            </div>

            <div className="flex flex-wrap items-center gap-3">
              <label className="text-sm font-medium text-primary w-40">Text Color</label>
              <input
                type="color"
                name="textColor"
                value={qrOptions.textColor}
                onChange={handleInputChange}
              />
            </div>

            <div className="flex flex-wrap items-center gap-3">
              <label className="text-sm font-medium text-primary w-40">Logo Width</label>
              <input
                className="border border-black/10 rounded px-2 py-1 text-sm w-20"
                type="number"
                name="logoWidth"
                value={qrOptions.logoWidth}
                onChange={handleInputChange}
              />
            </div>

            <div className="flex flex-wrap items-center gap-3">
              <label className="text-sm font-medium text-primary w-40">Logo Height</label>
              <input
                className="border border-black/10 rounded px-2 py-1 text-sm w-20"
                type="number"
                name="logoHeight"
                value={qrOptions.logoHeight}
                onChange={handleInputChange}
              />
            </div>

            <div className="flex flex-wrap items-center gap-3">
              <label className="text-sm font-medium text-primary w-40">Eye Radius</label>
              <input
                className="border border-black/10 rounded px-2 py-1 text-sm w-20"
                type="number"
                name="eyeRadius"
                value={qrOptions.eyeRadius}
                onChange={handleInputChange}
              />
            </div>

            <div className="flex flex-wrap items-center gap-3">
              <label className="text-sm font-medium text-primary w-40">Eye Color</label>
              <input
                type="color"
                name="eyeColor"
                value={qrOptions.eyeColor}
                onChange={handleInputChange}
              />
            </div>

            <div className="flex flex-wrap items-center gap-3">
              <GuideBeside guide="menu.code.style" className="min-h-11 gap-4 pe-4">
                <label className="text-sm font-medium text-primary w-40">QR Style</label>
              </GuideBeside>
              <select
                className="min-h-11 min-w-0 rounded border border-[var(--dash-border)] px-2 py-1 text-base"
                name="qrStyle"
                value={qrOptions.qrStyle}
                onChange={handleInputChange}
              >
                <option value="squares">Squares</option>
                <option value="dots">Dots</option>
                <option value="fluid">Fluid</option>
              </select>
            </div>

            <div className="flex flex-wrap items-center gap-3">
              <label className="text-sm font-medium text-primary w-40">Title</label>
              <input
                className="min-h-11 min-w-0 basis-40 flex-1 rounded border border-[var(--dash-border)] px-2 py-1 text-base"
                type="text"
                name="text"
                value={qrOptions.text}
                onChange={handleInputChange}
              />
            </div>

            <div className="flex flex-wrap items-center gap-3">
              <label className="text-sm font-medium text-primary w-40">Description</label>
              <input
                className="min-h-11 min-w-0 basis-40 flex-1 rounded border border-[var(--dash-border)] px-2 py-1 text-base"
                type="text"
                name="description"
                value={qrOptions.description}
                onChange={handleInputChange}
              />
            </div>

            <div className="flex flex-wrap items-center gap-3">
              <label className="text-sm font-medium text-primary w-40">Display Logo</label>
              <input
                type="checkbox"
                name="logoImage"
                checked={qrOptions.logoImage}
                onChange={handleInputChange}
              />
            </div>
          </div>

          <div
            className="rounded-xl p-5 border shadow-card flex flex-col items-center gap-4"
            style={{ background: 'var(--dash-card)', borderColor: 'var(--dash-border)' }}
          >
            {/* Live Generated Menu URL + Copy Link */}
            <div
              className="w-full rounded-lg border px-3 py-2 flex items-center justify-between gap-2"
              style={{ background: 'var(--dash-surface)', borderColor: 'var(--dash-border)' }}
            >
              <code
                dir="ltr"
                className="text-xs truncate flex-1 select-all"
                style={{ color: 'var(--dash-text)' }}
              >
                {qrOptions.url}
              </code>
              <div className="flex items-center gap-1 shrink-0">
                <button
                  type="button"
                  onClick={() => void handleCopyUrl()}
                  className="inline-flex items-center gap-1 px-2.5 py-1 rounded-md text-xs font-medium border hover:bg-[var(--dash-hover)] transition-colors"
                  style={{ borderColor: 'var(--dash-border)', color: 'var(--dash-text)' }}
                >
                  {copiedUrl ? <Check size={13} /> : <Copy size={13} />}
                  {copiedUrl ? t('common.copied', 'Copied') : t('qrCodes.copyLink', 'Copy link')}
                </button>
                <a
                  href={qrOptions.url}
                  target="_blank"
                  rel="noopener noreferrer"
                  aria-label={t('qrCodes.openMenu', 'Open menu')}
                  className="inline-flex items-center p-1.5 rounded-md border hover:bg-[var(--dash-hover)] transition-colors"
                  style={{ borderColor: 'var(--dash-border)', color: 'var(--dash-text-muted)' }}
                >
                  <ExternalLink size={13} />
                </a>
              </div>
            </div>
            <div
              ref={qrRef}
              className="flex flex-col items-center justify-center rounded-lg overflow-hidden max-w-full"
              style={{
                width: qrOptions.size + 200,
                height: qrOptions.size + 200,
                maxWidth: '100%',
                backgroundColor: qrOptions.backgroundColor || qrOptions.bgColor,
              }}
            >
              {qrOptions.text && (
                <p style={{ color: qrOptions.textColor || qrOptions.fgColor }}>
                  <strong>{qrOptions.text}</strong>
                </p>
              )}
              <QRCode
                value={qrOptions.url}
                size={qrOptions.size + 100}
                fgColor={qrOptions.fgColor}
                bgColor={qrOptions.bgColor}
                logoImage={qrOptions.logoImage ? (user?.logo as string) : ''}
                logoWidth={qrOptions.logoWidth}
                logoHeight={qrOptions.logoHeight}
                eyeRadius={qrOptions.eyeRadius}
                qrStyle={qrOptions.qrStyle}
                eyeColor={qrOptions.eyeColor}
                logoPadding={5}
                removeQrCodeBehindLogo
              />
              {qrOptions.description && (
                <p style={{ color: qrOptions.textColor || qrOptions.fgColor }}>
                  {qrOptions.description}
                </p>
              )}
            </div>
            <GuideBeside guide="menu.code.download" className="min-h-11 gap-4 pe-4">
              <button
                type="button"
                className="px-4 py-2 bg-[var(--dash-active)] text-[var(--dash-text)] rounded-lg text-sm font-medium hover:opacity-90 transition-opacity"
                onClick={handleDownload}
              >
                Download QR Code
              </button>
            </GuideBeside>
          </div>
        </div>
      </div>
    </>
  );
}

export default QrCode;
