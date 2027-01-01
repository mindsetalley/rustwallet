import { QRCodeSVG } from "qrcode.react";
import { useWallet } from "../wallet.jsx";
import { Alert, Card, CopyButton } from "../ui.jsx";
import { COIN } from "../format.js";

export default function Receive() {
  const { status } = useWallet();
  const address = status?.address ?? "";
  return (
    <div className="page">
      <h2 className="page-title">Receive</h2>
      <Card className="receive">
        <p className="muted center">Share this address or QR code to receive {COIN}.</p>
        <div className="qr">
          <QRCodeSVG value={address} size={220} level="M" bgColor="#ffffff" fgColor="#0a0a12" marginSize={3} />
        </div>
        <div className="addr-box mono" data-testid="my-address">{address}</div>
        <div className="center"><CopyButton text={address} label="Copy address" size="md" /></div>
        <Alert kind="warn">Only send RWC from this learning network to this address. It has no value on any real blockchain.</Alert>
      </Card>
    </div>
  );
}
