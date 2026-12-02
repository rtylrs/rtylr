import React, { useEffect, useRef } from 'react';
import QRCode from 'qrcode';

interface RenniliQrCodeProps {
  url: string;
  /** Rendered width in CSS pixels. */
  size: number;
}

/** A Rennili ticket QR, black on white with error correction M like the printed one. */
const RenniliQrCode: React.FC<RenniliQrCodeProps> = ({ url, size }) => {
  const canvasRef = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    if (!canvasRef.current) return;
    QRCode.toCanvas(canvasRef.current, url, {
      width: size,
      margin: 1,
      color: { dark: '#000000', light: '#ffffff' },
      errorCorrectionLevel: 'M',
    }).catch(console.error);
  }, [url, size]);

  return <canvas ref={canvasRef} role="img" aria-label="Rennili QR code" className="block" />;
};

export default RenniliQrCode;
