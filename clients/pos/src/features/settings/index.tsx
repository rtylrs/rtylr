import React, { useCallback, useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';
import { createOneKitClient } from '@voxire/api';
import { SettingsServiceClient } from '@voxire/voxie/pos/settings/v1/client';
import ScreenLayout from '../../layouts/ScreenLayout';
import { useSettingsStore } from '../../shared/stores/settingsStore';
import { useBusinessName } from '../../shared/hooks/useBusinessName';
import type { POSBusinessProfile, POSFeatureKey } from '../../shared/stores/settingsStore';
import {
  normalizePOSTheme,
  POS_THEME_OPTIONS,
  type POSTheme,
  useThemeStore,
} from '../../shared/stores/themeStore';
import { useCartStore } from '../../shared/stores/cartStore';
import { useTerminalContextStore } from '../../shared/stores/terminalContextStore';
import { operatorTokenHeader } from '../../shared/services/api/operatorToken';
import { listPrinters, listSerialPorts } from '../../shared/services/hardware/hardwareDiscovery';
import type { PrinterInfo, SerialPortInfo } from '../../shared/services/hardware/hardwareDiscovery';
import { isTauri } from '../../shared/utils/platform';
import appConfig from '../../app.json';
import { HardwareHealthCheck } from './HardwareHealthCheck';

const INPUT_CLS =
  'w-full h-11 px-3 rounded-lg bg-white/8 border border-pos-border text-base text-pos-text outline-none focus:border-white/25';
const SELECT_CLS =
  'w-full h-11 px-3 rounded-lg bg-white/8 border border-pos-border text-base text-pos-text outline-none focus:border-white/25';

const settingsClient = createOneKitClient(SettingsServiceClient, 'pos');

/** The part of i18next's `t` these helpers need. */
type Translate = (key: string) => string;

// The values are saved; only the labels are translated.
const profileOptions = (t: Translate): { value: POSBusinessProfile; label: string }[] => [
  { value: 'retail', label: t('settings.profiles.retail') },
  { value: 'quick_service', label: t('settings.profiles.quickService') },
  { value: 'restaurant', label: t('settings.profiles.restaurant') },
];

const themeLabels = (t: Translate): Record<POSTheme, string> => ({
  dark: t('settings.themes.dark'),
  light: t('settings.themes.light'),
  midnight: t('settings.themes.midnight'),
  slate: t('settings.themes.slate'),
  aurora: t('settings.themes.aurora'),
});

const featureOptions = (t: Translate): { key: POSFeatureKey; label: string }[] => [
  { key: 'tables', label: t('settings.features.tables') },
  { key: 'kitchenDisplay', label: t('settings.features.kitchenDisplay') },
  { key: 'modifiers', label: t('settings.features.modifiers') },
  { key: 'combos', label: t('settings.features.combos') },
  { key: 'tips', label: t('settings.features.tips') },
  { key: 'giftCards', label: t('settings.features.giftCards') },
  { key: 'customers', label: t('settings.features.customers') },
  { key: 'inventory', label: t('settings.features.inventory') },
  { key: 'cashDrawer', label: t('settings.features.cashDrawer') },
];

const SettingsScreen: React.FC = () => {
  const { t } = useTranslation();
  const themeLabel = themeLabels(t);
  const autoLogoutMinutes = useSettingsStore((st) => st.autoLogoutMinutes);
  const barMode = useSettingsStore((st) => st.barMode);
  const business = useSettingsStore((st) => st.business);
  const businessName = useBusinessName();
  const businessProfile = useSettingsStore((st) => st.businessProfile);
  const features = useSettingsStore((st) => st.features);
  const kdsHardware = useSettingsStore((st) => st.kdsHardware);
  const printer = useSettingsStore((st) => st.printer);
  const quickAccessSidebar = useSettingsStore((st) => st.quickAccessSidebar);
  const receiptFooter = useSettingsStore((st) => st.receiptFooter);
  const speedMode = useSettingsStore((st) => st.speedMode);
  const taxRate = useSettingsStore((st) => st.taxRate);
  const tipPresets = useSettingsStore((st) => st.tipPresets);
  const reset = useSettingsStore((st) => st.reset);
  const setAutoLogoutMinutes = useSettingsStore((st) => st.setAutoLogoutMinutes);
  const setBarMode = useSettingsStore((st) => st.setBarMode);
  const setBusiness = useSettingsStore((st) => st.setBusiness);
  const setBusinessProfile = useSettingsStore((st) => st.setBusinessProfile);
  const setFeature = useSettingsStore((st) => st.setFeature);
  const setFeatures = useSettingsStore((st) => st.setFeatures);
  const setKdsHardware = useSettingsStore((st) => st.setKdsHardware);
  const setPrinter = useSettingsStore((st) => st.setPrinter);
  const setQuickAccessSidebar = useSettingsStore((st) => st.setQuickAccessSidebar);
  const setReceiptFooter = useSettingsStore((st) => st.setReceiptFooter);
  const setSpeedMode = useSettingsStore((st) => st.setSpeedMode);
  const setTaxRate = useSettingsStore((st) => st.setTaxRate);
  const setTipPresets = useSettingsStore((st) => st.setTipPresets);
  const theme = useThemeStore((state) => state.theme);
  const setTheme = useThemeStore((state) => state.setTheme);
  const { locationId, terminalId, clearTerminalContext } = useTerminalContextStore();
  const clearCart = useCartStore((state) => state.clearCart);

  const [printers, setPrinters] = useState<PrinterInfo[]>([]);
  const [serialPorts, setSerialPorts] = useState<SerialPortInfo[]>([]);
  const [discovering, setDiscovering] = useState(false);
  const [savingPOSSettings, setSavingPOSSettings] = useState(false);
  // Draft string for the tax input so intermediate typing ("8.", "8.0")
  // isn't clobbered by the store's normalized value on every keystroke.
  const [taxDraft, setTaxDraft] = useState<string>(() => (taxRate * 100).toFixed(2));
  const nativeHardwareAvailable = isTauri();

  const discover = useCallback(async () => {
    if (!nativeHardwareAvailable) return;
    setDiscovering(true);
    try {
      const [p, sp] = await Promise.all([listPrinters(), listSerialPorts()]);
      setPrinters(p);
      setSerialPorts(sp);
      if (p.length === 0 && sp.length === 0) {
        toast.info(t('settings.hardware.noHardware'));
      } else {
        toast.success(
          t('settings.hardware.found', {
            printers: t('settings.hardware.printers', { count: p.length }),
            ports: t('settings.hardware.serialPorts', { count: sp.length }),
          })
        );
      }
    } catch {
      toast.error(t('settings.hardware.discoveryFailed'));
    } finally {
      setDiscovering(false);
    }
  }, [nativeHardwareAvailable, t]);

  useEffect(() => {
    if (nativeHardwareAvailable) {
      void discover();
    }
  }, [discover]);

  const updateTip = (index: number, value: number) => {
    const next = [...tipPresets];
    next[index] = value / 100;
    setTipPresets(next);
  };

  const savePOSSettings = async () => {
    setSavingPOSSettings(true);
    try {
      const selectedTheme: POSTheme = normalizePOSTheme(theme);
      const response = await settingsClient.updatePOSSettings(
        {
          businessProfile: businessProfile,
          theme: selectedTheme,
          features: features,
          receiptFooter: receiptFooter,
        },
        { headers: operatorTokenHeader() }
      );
      const settings = response.settings;
      if (settings) {
        setBusinessProfile(settings.businessProfile as POSBusinessProfile);
        if (settings.features) {
          setFeatures(settings.features);
        }
        setReceiptFooter(settings.receiptFooter ?? '');
        setTheme(settings.theme ?? '');
      }
      toast.success(t('settings.experience.saved'));
    } catch {
      toast.error(t('settings.experience.saveFailed'));
    } finally {
      setSavingPOSSettings(false);
    }
  };

  return (
    <ScreenLayout title={t('settings.title')}>
      <div className="p-5 max-w-3xl space-y-5">
        <Section title={t('settings.business.title')}>
          <div className="grid grid-cols-1 gap-3">
            <div>
              <label className="text-xs text-pos-muted">{t('settings.business.name')}</label>
              <input
                value={business.name}
                placeholder={businessName}
                onChange={(e) => setBusiness({ name: e.target.value })}
                className={INPUT_CLS}
              />
            </div>
            <div>
              <label className="text-xs text-pos-muted">{t('settings.business.address')}</label>
              <input
                value={business.address}
                onChange={(e) => setBusiness({ address: e.target.value })}
                className={INPUT_CLS}
              />
            </div>
            <div>
              <label className="text-xs text-pos-muted">{t('settings.business.phone')}</label>
              <input
                value={business.phone}
                onChange={(e) => setBusiness({ phone: e.target.value })}
                className={INPUT_CLS}
              />
            </div>
          </div>
        </Section>

        <Section title={t('settings.experience.title')}>
          <div className="space-y-4">
            <div>
              <label className="text-xs text-pos-muted">{t('settings.experience.workflow')}</label>
              <select
                value={businessProfile}
                onChange={(e) => setBusinessProfile(e.target.value as POSBusinessProfile)}
                className={SELECT_CLS}
              >
                {profileOptions(t).map((profile) => (
                  <option key={profile.value} value={profile.value}>
                    {profile.label}
                  </option>
                ))}
              </select>
            </div>
            <div>
              <label className="text-xs text-pos-muted">{t('settings.experience.defaultTheme')}</label>
              <select
                value={normalizePOSTheme(theme)}
                onChange={(e) => setTheme(e.target.value)}
                className={SELECT_CLS}
              >
                {POS_THEME_OPTIONS.map((option) => (
                  <option key={option.value} value={option.value}>
                    {themeLabel[option.value]}
                  </option>
                ))}
              </select>
            </div>
            <div className="grid grid-cols-1 sm:grid-cols-2 gap-2">
              {featureOptions(t).map((feature) => (
                <label
                  key={feature.key}
                  className="flex items-center gap-2 rounded-lg bg-white/5 border border-pos-border p-3 text-sm text-pos-text"
                >
                  <input
                    type="checkbox"
                    checked={features[feature.key]}
                    onChange={(e) => setFeature(feature.key, e.target.checked)}
                    className="w-5 h-5"
                  />
                  {feature.label}
                </label>
              ))}
            </div>
            <button
              type="button"
              onClick={savePOSSettings}
              disabled={savingPOSSettings}
              className="h-10 px-4 rounded-lg bg-pos-text text-pos-bg text-sm font-bold disabled:opacity-50"
            >
              {savingPOSSettings ? t('pos.order.saving') : t('settings.experience.save')}
            </button>
          </div>
        </Section>

        <Section title={t('settings.tax.title')}>
          <label className="text-xs text-pos-muted">{t('settings.tax.rate')}</label>
          <input
            type="number"
            step="0.01"
            value={taxDraft}
            onChange={(e) => {
              const next = e.target.value;
              setTaxDraft(next);
              const parsed = Number(next);
              if (next.trim() !== '' && Number.isFinite(parsed)) {
                setTaxRate(parsed / 100);
              }
            }}
            onBlur={() => setTaxDraft((taxRate * 100).toFixed(2))}
            className={INPUT_CLS}
          />
        </Section>

        {features.tips && (
          <Section title={t('settings.tips.title')}>
            <div className="grid grid-cols-4 gap-2">
              {tipPresets.map((pct, i) => (
                <input
                  key={i}
                  type="number"
                  step="1"
                  value={Math.round(pct * 100)}
                  onChange={(e) => updateTip(i, Number(e.target.value))}
                  className="h-11 px-3 rounded-lg bg-white/8 border border-pos-border text-base text-pos-text outline-none focus:border-white/25 text-center"
                />
              ))}
            </div>
          </Section>
        )}

        <Section title={t('settings.receipt.title')}>
          <label className="text-xs text-pos-muted">{t('settings.receipt.footer')}</label>
          <textarea
            value={receiptFooter}
            onChange={(e) => setReceiptFooter(e.target.value)}
            rows={3}
            className="w-full px-3 py-2 rounded-lg bg-white/8 border border-pos-border text-base text-pos-text outline-none focus:border-white/25 resize-none"
          />
        </Section>

        <Section title={t('settings.printer.title')}>
          {nativeHardwareAvailable ? (
            <div className="flex items-center justify-between">
              <p className="text-xs text-pos-muted">
                {discovering
                  ? t('settings.hardware.scanning')
                  : t('settings.hardware.detected', {
                      printers: t('settings.hardware.printers', { count: printers.length }),
                      ports: t('settings.hardware.serialPorts', { count: serialPorts.length }),
                    })}
              </p>
              <button
                type="button"
                onClick={discover}
                disabled={discovering}
                className="h-8 px-3 rounded-lg bg-white/10 text-pos-text text-xs font-semibold disabled:opacity-50"
              >
                {t('settings.hardware.refresh')}
              </button>
            </div>
          ) : (
            <p className="text-xs text-pos-muted">
              {t('settings.hardware.desktopOnly')}
            </p>
          )}

          {/* Transport */}
          <div>
            <label className="text-xs text-pos-muted">{t('settings.hardware.transport')}</label>
            <select
              value={printer.transport}
              onChange={(e) =>
                setPrinter({ transport: e.target.value as 'windows' | 'serial' | 'network' })
              }
              className={SELECT_CLS}
            >
              <option value="windows">{t('settings.hardware.windows')}</option>
              <option value="serial">{t('settings.hardware.serial')}</option>
              <option value="network">{t('settings.hardware.network')}</option>
            </select>
          </div>

          {/* Transport-specific fields */}
          {printer.transport === 'windows' && (
            <div>
              <label className="text-xs text-pos-muted">{t('settings.printer.windowsName')}</label>
              {printers.length > 0 ? (
                <select
                  value={printer.name}
                  onChange={(e) => setPrinter({ name: e.target.value })}
                  className={SELECT_CLS}
                >
                  {printers.map((p) => (
                    <option key={p.name} value={p.name}>
                      {p.isDefault
                        ? t('settings.printer.optionDefault', {
                            name: p.name,
                            connection: p.connectionType,
                          })
                        : t('settings.printer.option', { name: p.name, connection: p.connectionType })}
                    </option>
                  ))}
                </select>
              ) : (
                <input
                  value={printer.name}
                  placeholder={t('settings.hardware.example', { example: 'EPSON TM-T88VI' })}
                  onChange={(e) => setPrinter({ name: e.target.value })}
                  className={INPUT_CLS}
                />
              )}
            </div>
          )}

          {printer.transport === 'serial' && (
            <div className="grid grid-cols-2 gap-3">
              <div className="col-span-2">
                <label className="text-xs text-pos-muted">{t('settings.hardware.serialPort')}</label>
                {serialPorts.length > 0 ? (
                  <select
                    value={printer.serialPort}
                    onChange={(e) => setPrinter({ serialPort: e.target.value })}
                    className={SELECT_CLS}
                  >
                    <option value="">{t('settings.hardware.selectPort')}</option>
                    {serialPorts.map((p) => (
                      <option key={p.portName} value={p.portName}>
                        {p.portName}
                        {p.product ? ` (${p.product})` : ''}
                      </option>
                    ))}
                  </select>
                ) : (
                  <input
                    value={printer.serialPort}
                    placeholder={t('settings.hardware.exampleEither', {
                      first: '/dev/tty.usbserial-1420',
                      second: 'COM3',
                    })}
                    onChange={(e) => setPrinter({ serialPort: e.target.value })}
                    className={INPUT_CLS}
                  />
                )}
              </div>
              <div>
                <label className="text-xs text-pos-muted">{t('settings.hardware.baudRate')}</label>
                <select
                  value={printer.serialBaudRate}
                  onChange={(e) => setPrinter({ serialBaudRate: Number(e.target.value) })}
                  className={SELECT_CLS}
                >
                  {[9600, 19200, 38400, 57600, 115200].map((b) => (
                    <option key={b} value={b}>
                      {b}
                    </option>
                  ))}
                </select>
              </div>
            </div>
          )}

          {printer.transport === 'network' && (
            <div className="grid grid-cols-3 gap-3">
              <div className="col-span-2">
                <label className="text-xs text-pos-muted">{t('settings.printer.host')}</label>
                <input
                  value={printer.networkHost}
                  placeholder={t('settings.hardware.example', { example: '192.168.1.100' })}
                  onChange={(e) => setPrinter({ networkHost: e.target.value })}
                  className={INPUT_CLS}
                />
              </div>
              <div>
                <label className="text-xs text-pos-muted">{t('settings.hardware.tcpPort')}</label>
                <input
                  type="number"
                  value={printer.networkPort}
                  onChange={(e) => setPrinter({ networkPort: Number(e.target.value) })}
                  className={INPUT_CLS}
                />
              </div>
            </div>
          )}

          {/* Copies */}
          <div>
            <label className="text-xs text-pos-muted">{t('settings.printer.copies')}</label>
            <input
              type="number"
              min={1}
              max={5}
              value={printer.copies}
              onChange={(e) => setPrinter({ copies: Number(e.target.value) })}
              className={INPUT_CLS}
            />
          </div>

          {features.cashDrawer && (
            <div className="space-y-2 pt-1">
              <label className="flex items-center gap-2 text-sm text-pos-text">
                <input
                  type="checkbox"
                  checked={printer.cashDrawerKick}
                  onChange={(e) => setPrinter({ cashDrawerKick: e.target.checked })}
                  className="w-5 h-5"
                />
                {t('settings.printer.kickDrawer')}
              </label>
              {printer.cashDrawerKick && (
                <div>
                  <label className="text-xs text-pos-muted">{t('settings.printer.drawerPin')}</label>
                  <select
                    value={printer.drawerPin}
                    onChange={(e) =>
                      setPrinter({ drawerPin: Number(e.target.value) as 2 | 5 })
                    }
                    className={SELECT_CLS}
                  >
                    <option value={2}>{t('settings.printer.pin2')}</option>
                    <option value={5}>{t('settings.printer.pin5')}</option>
                  </select>
                </div>
              )}
            </div>
          )}
        </Section>

        {nativeHardwareAvailable && features.kitchenDisplay && (
          <Section title={t('settings.kds.title')}>
            <p className="text-xs text-pos-muted">
              {t('settings.kds.description')}
            </p>
            <div>
              <label className="text-xs text-pos-muted">{t('settings.hardware.transport')}</label>
              <select
                value={kdsHardware.transport}
                onChange={(e) =>
                  setKdsHardware({
                    transport: e.target.value as 'none' | 'serial' | 'network',
                  })
                }
                className={SELECT_CLS}
              >
                <option value="none">{t('settings.kds.none')}</option>
                <option value="serial">{t('settings.hardware.serial')}</option>
                <option value="network">{t('settings.hardware.network')}</option>
              </select>
            </div>
            {kdsHardware.transport === 'serial' && (
              <div className="grid grid-cols-2 gap-3">
                <div className="col-span-2">
                  <label className="text-xs text-pos-muted">{t('settings.hardware.serialPort')}</label>
                  {serialPorts.length > 0 ? (
                    <select
                      value={kdsHardware.serialPort}
                      onChange={(e) => setKdsHardware({ serialPort: e.target.value })}
                      className={SELECT_CLS}
                    >
                      <option value="">{t('settings.hardware.selectPort')}</option>
                      {serialPorts.map((p) => (
                        <option key={p.portName} value={p.portName}>
                          {p.portName}
                          {p.product ? ` (${p.product})` : ''}
                        </option>
                      ))}
                    </select>
                  ) : (
                    <input
                      value={kdsHardware.serialPort}
                      placeholder={t('settings.hardware.example', { example: '/dev/tty.usbserial-1420' })}
                      onChange={(e) => setKdsHardware({ serialPort: e.target.value })}
                      className={INPUT_CLS}
                    />
                  )}
                </div>
                <div>
                  <label className="text-xs text-pos-muted">{t('settings.hardware.baudRate')}</label>
                  <select
                    value={kdsHardware.serialBaudRate}
                    onChange={(e) => setKdsHardware({ serialBaudRate: Number(e.target.value) })}
                    className={SELECT_CLS}
                  >
                    {[9600, 19200, 38400, 115200].map((b) => (
                      <option key={b} value={b}>
                        {b}
                      </option>
                    ))}
                  </select>
                </div>
              </div>
            )}
            {kdsHardware.transport === 'network' && (
              <div className="grid grid-cols-3 gap-3">
                <div className="col-span-2">
                  <label className="text-xs text-pos-muted">{t('settings.hardware.host')}</label>
                  <input
                    value={kdsHardware.networkHost}
                    placeholder={t('settings.hardware.example', { example: '192.168.1.200' })}
                    onChange={(e) => setKdsHardware({ networkHost: e.target.value })}
                    className={INPUT_CLS}
                  />
                </div>
                <div>
                  <label className="text-xs text-pos-muted">{t('settings.hardware.port')}</label>
                  <input
                    type="number"
                    value={kdsHardware.networkPort}
                    onChange={(e) => setKdsHardware({ networkPort: Number(e.target.value) })}
                    className={INPUT_CLS}
                  />
                </div>
              </div>
            )}
          </Section>
        )}

        {nativeHardwareAvailable && (
          <Section title={t('settings.status.title')}>
            <HardwareHealthCheck
              printer={printer}
              kds={kdsHardware}
              showCashDrawer={features.cashDrawer}
              showKds={features.kitchenDisplay}
            />
          </Section>
        )}

        <Section title={t('settings.workstation.title')}>
          <div className="space-y-3">
            <div className="rounded-lg bg-white/5 border border-pos-border p-3 space-y-2">
              <div className="flex items-center justify-between gap-3">
                <div>
                  <div className="text-xs text-pos-muted">{t('settings.workstation.assignedTerminal')}</div>
                  <div className="text-sm text-pos-text">
                    {locationId && terminalId
                      ? t('settings.workstation.assignment', {
                          location: locationId,
                          terminal: terminalId,
                        })
                      : t('settings.workstation.notAssigned')}
                  </div>
                </div>
                <button
                  type="button"
                  disabled={!locationId || !terminalId}
                  onClick={() => {
                    clearCart();
                    clearTerminalContext();
                    toast.success(t('settings.workstation.cleared'));
                  }}
                  className="h-10 px-3 rounded-lg bg-white/10 text-pos-text text-xs font-semibold disabled:opacity-50"
                >
                  {t('settings.workstation.reassign')}
                </button>
              </div>
            </div>
            <div>
              <label className="text-xs text-pos-muted">{t('settings.workstation.autoLogout')}</label>
              <input
                type="number"
                min={0}
                value={autoLogoutMinutes}
                onChange={(e) => setAutoLogoutMinutes(Number(e.target.value))}
                className={INPUT_CLS}
              />
            </div>
            <label className="flex items-center gap-2 text-sm text-pos-text">
              <input
                type="checkbox"
                checked={speedMode}
                onChange={(e) => setSpeedMode(e.target.checked)}
                className="w-5 h-5"
              />
              {t('settings.workstation.speedMode')}
            </label>
            <label className="flex items-center gap-2 text-sm text-pos-text">
              <input
                type="checkbox"
                checked={barMode}
                onChange={(e) => setBarMode(e.target.checked)}
                className="w-5 h-5"
              />
              {t('settings.workstation.barMode')}
            </label>
            <label className="flex items-center gap-2 text-sm text-pos-text">
              <input
                type="checkbox"
                checked={quickAccessSidebar}
                onChange={(e) => setQuickAccessSidebar(e.target.checked)}
                className="w-5 h-5"
              />
              {t('settings.workstation.quickAccess')}
            </label>
          </div>
        </Section>

        <button
          onClick={() => {
            reset();
            toast.success(t('settings.reset.done'));
          }}
          className="h-12 px-5 rounded-lg bg-destructive text-white font-semibold"
        >
          {t('settings.reset.button')}
        </button>

        <Section title={t('settings.about.title')}>
          {[
            { label: t('settings.about.application'), value: appConfig.name },
            { label: t('settings.about.version'), value: `v${appConfig.version}` },
          ].map(({ label, value }) => (
            <div
              key={label}
              className="flex justify-between items-center py-1 border-b border-pos-border"
            >
              <span className="text-xs text-pos-muted">{label}</span>
              <span className="text-xs font-mono text-pos-text">{value}</span>
            </div>
          ))}
        </Section>
      </div>
    </ScreenLayout>
  );
};

const Section: React.FC<{ title: string; children: React.ReactNode }> = ({ title, children }) => (
  <section className="rounded-xl bg-pos-card border border-pos-border p-4 space-y-3">
    <h2 className="text-sm font-bold text-pos-text">{title}</h2>
    {children}
  </section>
);

export default SettingsScreen;
