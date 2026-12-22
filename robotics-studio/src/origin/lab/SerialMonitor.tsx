import { useEffect, useRef, useState } from 'react';

type Port = { open(options: { baudRate: number }): Promise<void>; close(): Promise<void>; readable: ReadableStream<Uint8Array> | null };
type Serial = { requestPort(): Promise<Port> };

/** User-selected, receive-only serial connection; no robot protocol is assumed. */
export function SerialMonitor() {
  const [baud, setBaud] = useState('115200'), [status, setStatus] = useState('Disconnected'), [output, setOutput] = useState('');
  const [busy, setBusy] = useState(false);
  const reader = useRef<ReadableStreamDefaultReader<Uint8Array> | null>(null), stopping = useRef(false), mounted = useRef(true);
  useEffect(() => { mounted.current = true; return () => { mounted.current = false; stopping.current = true; void reader.current?.cancel().catch(() => {}); }; }, []);
  const connect = async () => {
    const serial = (navigator as Navigator & { serial?: Serial }).serial, rate = Number(baud);
    if (!serial) { setStatus('Web Serial is not available in this browser.'); return; }
    if (!Number.isInteger(rate) || rate < 300 || rate > 4000000) { setStatus('Enter a baud rate between 300 and 4000000.'); return; }
    setBusy(true); stopping.current = false;
    let port: Port | null = null, opened = false;
    try {
      port = await serial.requestPort();
      if (stopping.current || !mounted.current) return;
      await port.open({ baudRate: rate }); opened = true;
      if (stopping.current || !mounted.current) return;
      setStatus('Connected — receiving serial text');
      const decoder = new TextDecoder();
      while (!stopping.current && port.readable) {
        const active = port.readable.getReader(); reader.current = active;
        try {
          while (!stopping.current) {
            const result = await active.read();
            if (result.done) break;
            const text = decoder.decode(result.value, { stream: true });
            if (mounted.current) setOutput(value => (value + text).slice(-16000));
          }
        } finally { reader.current = null; active.releaseLock(); }
        break;
      }
      if (mounted.current) setStatus('Disconnected');
    } catch (error) { if (mounted.current) setStatus(error instanceof Error ? error.message : String(error)); }
    finally { if (opened && port) await port.close().catch(() => {}); if (mounted.current) setBusy(false); }
  };
  return <details className="origin-runtime-details"><summary>Hardware connection</summary>
    <p>Choose a serial device to monitor its text output. This does not send motor commands or provide a robot driver.</p>
    <label>Baud rate <input aria-label="Serial baud rate" value={baud} onChange={event => setBaud(event.target.value)} disabled={busy} /></label>
    <button type="button" onClick={() => void connect()} disabled={busy}>Connect serial device</button>{' '}
    <button type="button" onClick={() => { stopping.current = true; void reader.current?.cancel().catch(() => {}); }} disabled={!busy}>Disconnect</button>
    <p role="status">{status}</p><pre aria-label="Serial output">{output || 'No serial data received.'}</pre>
  </details>;
}
