import React, { useEffect, useRef } from 'react';
import QRCode from 'qrcode';

interface CounterTicketQrProps {
  url: string;
}

/** The QR a counter customer scans to have Rennili ring their phone at each step. */
const CounterTicketQr: React.FC<CounterTicketQrProps> = ({ url }) => {
  const canvasRef = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    if (!canvasRef.current) return;
    QRCode.toCanvas(canvasRef.current, url, {
      width: 168,
      margin: 1,
      color: { dark: '#000000', light: '#ffffff' },
      errorCorrectionLevel: 'M',
    }).catch(console.error);
  }, [url]);

  return (
    <figure className="flex flex-col items-center gap-2" data-testid="counter-ticket-qr">
      <div className="rounded-xl bg-white p-2">
        <canvas ref={canvasRef} role="img" aria-label="Rennili QR code" className="block" />
      </div>
      <figcaption className="text-sm font-medium text-pos-text text-center">
        Scan to get a ring when your order is ready
      </figcaption>
    </figure>
  );
};

export default CounterTicketQr;
