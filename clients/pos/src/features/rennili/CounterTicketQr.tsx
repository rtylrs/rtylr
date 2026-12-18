import React from 'react';
import { useTranslation } from 'react-i18next';
import RenniliQrCode from './RenniliQrCode';

interface CounterTicketQrProps {
  url: string;
}

/** The QR a counter customer scans to have Rennili ring their phone at each step. */
const CounterTicketQr: React.FC<CounterTicketQrProps> = ({ url }) => {
  const { t } = useTranslation();
  return (
    <figure className="flex flex-col items-center gap-2" data-testid="counter-ticket-qr">
      <div className="rounded-xl bg-white p-2">
        <RenniliQrCode url={url} size={168} />
      </div>
      <figcaption className="text-sm font-medium text-pos-text text-center">
        {t('rennili.scanCaption')}
      </figcaption>
    </figure>
  );
};

export default CounterTicketQr;
