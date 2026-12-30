import React, { useEffect, useRef, useState } from 'react';
import { MapPin, Monitor, Plus, Loader2, RotateCw } from 'lucide-react';
import { createOneKitClient } from '@voxire/api';
import { AccessServiceClient } from '@voxire/voxie/pos/access/v1/client';
import { LocationServiceClient } from '@voxire/voxie/pos/location/v1/client';
import { TerminalServiceClient } from '@voxire/voxie/pos/terminal/v1/client';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';
import { useUserStore } from '../../shared/stores/userStore';
import { isForbidden, isNotAssigned } from '../../shared/stores/employeeSessionStore';
import { RtylrWordmark } from '../../shared/components/RtylrWordmark';
import {
  createdLocationId,
  createdTerminalId,
  filterTerminalsForLocation,
  getOrCreateTerminalDeviceId,
  mapBranchLocations,
  mergeLocationOptions,
  type LocationOption,
  type TerminalOption,
} from './locationSelection';

const accessClient = createOneKitClient(AccessServiceClient, 'pos');
const locationClient = createOneKitClient(LocationServiceClient, 'pos');
const terminalClient = createOneKitClient(TerminalServiceClient, 'pos');

interface Props {
  onComplete: (locationId: number, terminalId: number) => void;
}

type Step = 'location' | 'create' | 'terminal';

/** Loads a failed list again. It stays focusable while it loads, so a keyboard keeps its place. */
const RetryButton: React.FC<{ busy: boolean; onRetry: () => void }> = ({ busy, onRetry }) => {
  const { t } = useTranslation();
  const Icon = busy ? Loader2 : RotateCw;
  return (
    <button
      type="button"
      aria-disabled={busy}
      aria-busy={busy}
      onClick={() => {
        if (!busy) onRetry();
      }}
      className="inline-flex min-h-11 items-center justify-center gap-2 rounded-lg border border-pos-border bg-pos-card px-4 text-sm font-medium text-pos-text outline-none transition-colors hover:border-blue-500/50 focus-visible:ring-2 focus-visible:ring-blue-500 aria-disabled:opacity-60"
    >
      <Icon aria-hidden="true" className={`h-4 w-4 ${busy ? 'animate-spin' : ''}`} />
      {t(busy ? 'login.location.retrying' : 'login.location.retry')}
    </button>
  );
};

const LocationSelect: React.FC<Props> = ({ onComplete }) => {
  const { t } = useTranslation();
  // Location creation is available to business owners and admins. The server
  // remains authoritative for the corresponding permission.
  const effectiveAccess = useUserStore((s) => s.effectiveAccess);
  const canCreateLocation = Boolean(effectiveAccess?.isOwner || effectiveAccess?.isAdmin);
  // Only owners, admins and roles with terminal management register a till, and the
  // server also requires the location's assignment. Others get a note, not a dead form.
  const canRegisterTerminal = Boolean(
    effectiveAccess?.isOwner ||
      effectiveAccess?.isAdmin ||
      effectiveAccess?.apps?.some(
        (app) =>
          app.appId === 'pos' &&
          app.licensed &&
          app.hasAccess &&
          app.permissions?.includes('pos:terminals:manage')
      )
  );
  const [step, setStep] = useState<Step>('location');
  const [locations, setLocations] = useState<LocationOption[]>([]);
  const [terminals, setTerminals] = useState<TerminalOption[]>([]);
  const [selectedLocation, setSelectedLocation] = useState<LocationOption | null>(null);
  const [loading, setLoading] = useState(true);
  const [creatingTerminal, setCreatingTerminal] = useState(false);
  const [creatingLocation, setCreatingLocation] = useState(false);
  const [newTerminalName, setNewTerminalName] = useState('');
  const [newLocationName, setNewLocationName] = useState('');
  const [newLocationAddress, setNewLocationAddress] = useState('');
  const [newLocationPhone, setNewLocationPhone] = useState('');
  const [locationError, setLocationError] = useState(false);
  const [terminalError, setTerminalError] = useState(false);
  const [retrying, setRetrying] = useState(false);
  const terminalRequest = useRef(0);

  // The server lists every location to owners, admins and POS staff managers,
  // and only the assigned ones to everyone else. Never widen it with the
  // business location list: the till may only open where the member works.
  const loadLocations = async () => {
    let assigned: LocationOption[];
    try {
      const data = await accessClient.getMyLocations({});
      assigned = mapBranchLocations(data.locations ?? []);
    } catch {
      setLocations([]);
      setLocationError(true);
      setLoading(false);
      return;
    }

    setLocations(assigned);
    setLocationError(false);

    if (assigned.length === 1) {
      await handleLocationSelect(assigned[0]);
    } else if (assigned.length === 0 && canCreateLocation) {
      // Owner/admin first-run onboarding. Staff/store managers with no
      // assignments stay on the location step and see the "ask your owner" note.
      setStep('create');
    }
    setLoading(false);
  };

  useEffect(() => {
    void loadLocations();
  }, []);

  /** False when a newer request or the way back overtook it. */
  const loadTerminals = async (loc: LocationOption): Promise<boolean> => {
    const request = ++terminalRequest.current;
    try {
      const data = await terminalClient.listTerminals({});
      if (request !== terminalRequest.current) return false;
      const filtered = filterTerminalsForLocation(data.terminals ?? [], loc.locationId);
      setTerminals(filtered);
      setTerminalError(false);
      if (filtered.length === 0) {
        setNewTerminalName((prev) => prev || t('login.location.defaultTerminalName'));
      }
    } catch {
      if (request !== terminalRequest.current) return false;
      setTerminals([]);
      setTerminalError(true);
    }
    return true;
  };

  const handleLocationSelect = async (loc: LocationOption) => {
    setSelectedLocation(loc);
    setStep('terminal');
    setLoading(true);
    setTerminalError(false);
    await loadTerminals(loc);
    setLoading(false);
  };

  // The error stays on the screen while a retry runs, so nothing jumps.
  const retryLocations = async () => {
    setRetrying(true);
    await loadLocations();
    setRetrying(false);
  };

  const retryTerminals = async (loc: LocationOption) => {
    setRetrying(true);
    if (await loadTerminals(loc)) setRetrying(false);
  };

  const handleCreateLocation = async () => {
    if (!canCreateLocation) return;
    if (!newLocationName.trim()) return;
    setCreatingLocation(true);
    try {
      const data = await locationClient.createLocation({
        name: newLocationName.trim(),
        address: newLocationAddress.trim(),
        phone: newLocationPhone.trim(),
        isActive: true,
      });
      const loc: LocationOption = {
        locationId: createdLocationId(data.locationId ?? ''),
        name: newLocationName.trim(),
        address: newLocationAddress.trim(),
        phone: newLocationPhone.trim(),
      };
      setLocations((prev) => mergeLocationOptions(prev, [loc]));
      await handleLocationSelect(loc);
    } catch (error) {
      toast.error(error instanceof Error ? error.message : t('login.location.createLocationError'));
    } finally {
      setCreatingLocation(false);
    }
  };

  const handleTerminalSelect = (terminal: TerminalOption) => {
    if (!selectedLocation) return;
    onComplete(selectedLocation.locationId, terminal.id);
  };

  const handleCreateTerminal = async () => {
    if (!selectedLocation || !newTerminalName.trim()) return;
    setCreatingTerminal(true);
    try {
      const data = await terminalClient.createTerminal({
        branchId: String(selectedLocation.locationId),
        name: newTerminalName.trim(),
        deviceId: getOrCreateTerminalDeviceId(),
      });
      onComplete(selectedLocation.locationId, createdTerminalId(data.terminalId ?? ''));
    } catch (error) {
      if (isNotAssigned(error)) {
        toast.error(t('login.location.createTerminalNotAssigned'));
      } else if (isForbidden(error)) {
        toast.error(t('login.location.createTerminalNotAllowed'));
      } else {
        toast.error(error instanceof Error ? error.message : t('login.location.createTerminalError'));
      }
    } finally {
      setCreatingTerminal(false);
    }
  };

  const isFirstLocation = locations.length === 0;

  const subtitle =
    step === 'location'
      ? t('login.location.selectLocation')
      : step === 'create'
        ? isFirstLocation
          ? t('login.location.welcomeFirst')
          : t('login.location.addNewLocation')
        : t('login.location.selectTerminal', { name: selectedLocation?.name ?? '' });

  if (loading) {
    return (
      <div className="min-h-screen flex items-center justify-center bg-pos-bg">
        <Loader2 className="w-8 h-8 animate-spin text-pos-muted" />
      </div>
    );
  }

  return (
    <div className="min-h-screen flex items-center justify-center bg-pos-bg p-6">
      <div className="w-full max-w-lg">
        {/* Header */}
        <div className="text-center mb-8">
          <RtylrWordmark suffix="POS" className="text-2xl" />
          <p className="text-sm text-pos-muted mt-1">{subtitle}</p>
        </div>

        {step === 'location' && (
          <div className="grid gap-3">
            {locationError && (
              <div className="text-center py-12">
                <MapPin className="w-10 h-10 mx-auto text-pos-muted mb-3" />
                <p role="alert" className="mb-4 text-sm text-destructive">
                  {t('login.location.loadLocationsError')}
                </p>
                <RetryButton busy={retrying} onRetry={() => void retryLocations()} />
              </div>
            )}
            {!locationError && locations.length === 0 && !canCreateLocation && (
              <div className="text-center py-12">
                <MapPin className="w-10 h-10 mx-auto text-pos-muted mb-3" />
                <p className="text-sm text-pos-text font-medium">{t('login.location.noLocations')}</p>
                <p className="text-xs text-pos-muted mt-1">
                  {t('login.location.noLocationsHint')}
                </p>
              </div>
            )}
            {locations.map((loc) => (
              <button
                key={loc.locationId}
                onClick={() => handleLocationSelect(loc)}
                className="w-full flex items-center gap-4 p-5 rounded-xl bg-pos-card border border-pos-border hover:border-blue-500/50 transition-colors text-start"
              >
                <div className="w-12 h-12 rounded-xl bg-blue-500/10 flex items-center justify-center shrink-0">
                  <MapPin className="w-5 h-5 text-blue-500" />
                </div>
                <div className="flex-1 min-w-0">
                  <p className="text-sm font-semibold text-pos-text">{loc.name}</p>
                  {loc.address && (
                    <p className="text-xs text-pos-muted truncate mt-0.5">{loc.address}</p>
                  )}
                </div>
              </button>
            ))}
            {!locationError && canCreateLocation && (
              <button
                onClick={() => setStep('create')}
                className="w-full flex items-center justify-center gap-2 p-4 rounded-xl border border-dashed border-pos-border text-pos-muted hover:text-pos-text hover:border-blue-500/50 transition-colors text-sm"
              >
                <Plus className="w-4 h-4" />
                {t('login.location.addLocation')}
              </button>
            )}
          </div>
        )}

        {step === 'create' && (
          <div className="space-y-4">
            {locations.length > 0 && (
              <button
                onClick={() => setStep('location')}
                className="text-xs text-pos-muted hover:text-pos-text transition-colors"
              >
                <span aria-hidden="true" className="pos-directional-icon inline-block">←</span> {t('login.location.backToLocations')}
              </button>
            )}

            <div className="p-5 rounded-xl bg-pos-card border border-pos-border space-y-3">
              {isFirstLocation && (
                <p className="text-xs text-pos-muted">
                  {t('login.location.firstLocationHint')}
                </p>
              )}
              <input
                type="text"
                value={newLocationName}
                onChange={(e) => setNewLocationName(e.target.value)}
                placeholder={t('login.location.namePlaceholder')}
                className="w-full h-11 px-3 rounded-lg text-sm bg-pos-bg border border-pos-border text-pos-text placeholder:text-pos-muted outline-none focus:border-blue-500/50"
              />
              <input
                type="text"
                value={newLocationAddress}
                onChange={(e) => setNewLocationAddress(e.target.value)}
                placeholder={t('login.location.addressPlaceholder')}
                className="w-full h-11 px-3 rounded-lg text-sm bg-pos-bg border border-pos-border text-pos-text placeholder:text-pos-muted outline-none focus:border-blue-500/50"
              />
              <input
                type="text"
                value={newLocationPhone}
                onChange={(e) => setNewLocationPhone(e.target.value)}
                placeholder={t('login.location.phonePlaceholder')}
                className="w-full h-11 px-3 rounded-lg text-sm bg-pos-bg border border-pos-border text-pos-text placeholder:text-pos-muted outline-none focus:border-blue-500/50"
              />
              <button
                onClick={handleCreateLocation}
                disabled={!newLocationName.trim() || creatingLocation}
                className="w-full h-11 rounded-lg text-sm font-semibold bg-blue-500 text-white disabled:opacity-50 flex items-center justify-center"
              >
                {creatingLocation ? (
                  <Loader2 className="w-4 h-4 animate-spin" />
                ) : (
                  t('login.location.createLocation')
                )}
              </button>
            </div>

            {isFirstLocation && (
              <p className="text-center text-xs text-pos-muted">
                {t('login.location.staffHint')}
              </p>
            )}
          </div>
        )}

        {step === 'terminal' && (
          <div className="space-y-4">
            {/* Back button */}
            {(locations.length > 1 || terminalError) && (
              <button
                onClick={() => {
                  terminalRequest.current += 1;
                  setRetrying(false);
                  setStep('location');
                  setSelectedLocation(null);
                }}
                className="text-xs text-pos-muted hover:text-pos-text transition-colors"
              >
                <span aria-hidden="true" className="pos-directional-icon inline-block">←</span> {t('login.location.backToLocations')}
              </button>
            )}

            <div className="grid gap-3">
              {terminalError && selectedLocation && (
                <div className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-destructive/40 bg-destructive/10 px-3 py-2">
                  <p role="alert" className="min-w-0 flex-1 basis-48 text-xs text-destructive">
                    {t('login.location.loadTerminalsError')}
                  </p>
                  <RetryButton
                    busy={retrying}
                    onRetry={() => void retryTerminals(selectedLocation)}
                  />
                </div>
              )}
              {terminals.map((terminal) => (
                <button
                  key={terminal.id}
                  onClick={() => handleTerminalSelect(terminal)}
                  className="w-full flex items-center gap-4 p-5 rounded-xl bg-pos-card border border-pos-border hover:border-blue-500/50 transition-colors text-start"
                >
                  <div className="w-12 h-12 rounded-xl bg-emerald-500/10 flex items-center justify-center shrink-0">
                    <Monitor className="w-5 h-5 text-emerald-500" />
                  </div>
                  <div className="flex-1">
                    <p className="text-sm font-semibold text-pos-text">{terminal.name}</p>
                    <p className="text-xs text-pos-muted capitalize">
                      {terminal.type === 'pos' ? t('login.location.posTerminal') : terminal.type}
                    </p>
                  </div>
                </button>
              ))}

              {!canRegisterTerminal && (
                <p className="rounded-xl border border-dashed border-pos-border p-5 text-sm text-pos-muted">
                  {t('login.location.registerNeedsAdmin')}
                </p>
              )}

              {/* Register new terminal */}
              {canRegisterTerminal && (
                <div className="p-5 rounded-xl bg-pos-card border border-dashed border-pos-border">
                  <div className="flex items-center gap-3 mb-3">
                    <Plus className="w-4 h-4 text-pos-muted" />
                    <p className="text-sm font-medium text-pos-text">
                      {terminals.length === 0
                        ? t('login.location.registerThisTerminal')
                        : t('login.location.registerNewTerminal')}
                    </p>
                  </div>
                  <div className="flex gap-2">
                    <input
                      type="text"
                      value={newTerminalName}
                      onChange={(e) => setNewTerminalName(e.target.value)}
                      placeholder={t('login.location.terminalNamePlaceholder')}
                      className="flex-1 h-10 px-3 rounded-lg text-sm bg-pos-bg border border-pos-border text-pos-text placeholder:text-pos-muted outline-none focus:border-blue-500/50"
                    />
                    <button
                      onClick={handleCreateTerminal}
                      disabled={!newTerminalName.trim() || creatingTerminal}
                      className="h-10 px-4 rounded-lg text-sm font-medium bg-blue-500 text-white disabled:opacity-50"
                    >
                      {creatingTerminal ? <Loader2 className="w-4 h-4 animate-spin" /> : t('login.location.add')}
                    </button>
                  </div>
                </div>
              )}
            </div>
          </div>
        )}
      </div>
    </div>
  );
};

export default LocationSelect;
