import { configClient } from '../lib/clients';
import { normalizeConfigData, useConfigStore } from '../stores/configStore';

/**
 * Fetches business configuration for `businessId` from the server and records
 * either a clean load or an explicit load error so General settings never
 * prefills or saves stale business data.
 */
export async function loadBusinessConfig(
  businessId: string | number | null | undefined
): Promise<boolean> {
  const normalizedId =
    businessId !== null && businessId !== undefined && Number(businessId) > 0
      ? String(businessId)
      : null;

  const store = useConfigStore.getState();
  if (store.loadedBusinessId !== null && store.loadedBusinessId !== normalizedId) {
    store.reset();
  } else {
    store.setConfigLoadError(null);
  }

  try {
    const configRes = await configClient.getConfig({});
    const business = configRes.business ?? {};
    const config = normalizeConfigData({
      site_name: business.name,
      logo_url: business.logoUrl,
      contact_email: business.email,
      contact_number: business.phone,
      address: business.address,
      slug: business.slug,
      website: business.website,
      country: business.country,
    });
    const current = useConfigStore.getState();
    current.setWebsiteData(config);
    current.setContactInfo({
      contactEmail: (config.contactEmail as string | null) ?? null,
      contactNumber: (config.contactNumber as string | null) ?? null,
    });
    current.setMaintanance(configRes.maintenance ?? false);
    current.setAboutContent({ aboutContent: config.aboutContent ?? null });
    current.markConfigLoaded(normalizedId);
    return true;
  } catch {
    useConfigStore.getState().setConfigLoadError('settings.general.configLoadError');
    return false;
  }
}
