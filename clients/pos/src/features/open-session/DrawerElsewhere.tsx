import React, { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { createOneKitClient } from '@voxire/api';
import { AccessServiceClient } from '@voxire/voxie/pos/access/v1/client';
import { mapBranchLocations } from '../login/locationSelection';

const accessClient = createOneKitClient(AccessServiceClient, 'pos');

/** Where the drawer is still open. Names the location only for someone assigned to it. */
const DrawerElsewhere: React.FC<{ locationId: number }> = ({ locationId }) => {
  const { t } = useTranslation();
  const [name, setName] = useState<string>();

  useEffect(() => {
    let active = true;
    accessClient
      .getMyLocations({})
      .then(({ locations }) => {
        const place = mapBranchLocations(locations ?? []).find((loc) => loc.locationId === locationId);
        if (active) setName(place?.name);
      })
      // Without a name the message still says what is the matter.
      .catch(() => undefined);
    return () => {
      active = false;
    };
  }, [locationId]);

  return <>{name ? t('openSession.openAt', { location: name }) : t('openSession.openElsewhere')}</>;
};

export default DrawerElsewhere;
