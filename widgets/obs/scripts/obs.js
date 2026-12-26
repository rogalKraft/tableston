// The protocol of OBS (obs-websocket 5, part of OBS since version 28).
'use strict';

/** SHA-256 as base64. crypto.subtle is missing in frames that do not count as secure. */
function sha256(text) {
  const K = [], H = [];
  for (let n = 2; K.length < 64; n++) {
    let prime = true;
    for (let d = 2; d * d <= n; d++) if (n % d === 0) { prime = false; break; }
    if (!prime) continue;
    const part = (x) => ((x - Math.floor(x)) * 2 ** 32) | 0;
    if (H.length < 8) H.push(part(Math.sqrt(n)));
    K.push(part(Math.cbrt(n)));
  }
  const input = new TextEncoder().encode(text), size = ((input.length + 8) >> 6 << 6) + 64;
  const data = new Uint8Array(size);
  data.set(input);
  data[input.length] = 0x80;
  const view = new DataView(data.buffer);
  view.setUint32(size - 4, input.length * 8);
  const turn = (x, n) => (x >>> n) | (x << (32 - n));
  const w = new Int32Array(64);
  for (let at = 0; at < size; at += 64) {
    for (let i = 0; i < 64; i++) {
      if (i < 16) { w[i] = view.getInt32(at + i * 4); continue; }
      const a = w[i - 15], b = w[i - 2];
      w[i] = w[i - 16] + (turn(a, 7) ^ turn(a, 18) ^ (a >>> 3)) + w[i - 7] + (turn(b, 17) ^ turn(b, 19) ^ (b >>> 10));
    }
    let [a, b, c, d, e, f, g, h] = H;
    for (let i = 0; i < 64; i++) {
      const x = (h + (turn(e, 6) ^ turn(e, 11) ^ turn(e, 25)) + ((e & f) ^ (~e & g)) + K[i] + w[i]) | 0;
      const y = ((turn(a, 2) ^ turn(a, 13) ^ turn(a, 22)) + ((a & b) ^ (a & c) ^ (b & c))) | 0;
      h = g; g = f; f = e; e = (d + x) | 0; d = c; c = b; b = a; a = (x + y) | 0;
    }
    [a, b, c, d, e, f, g, h].forEach((v, i) => { H[i] = (H[i] + v) | 0; });
  }
  return btoa(H.map((v) => String.fromCharCode(v >>> 24, (v >>> 16) & 255, (v >>> 8) & 255, v & 255)).join(''));
}

class Obs {
  /** Everything but the volume meters, which come 20 times a second. */
  static EVENTS = 0x7ff;
  static METERS = 1 << 16;

  constructor(port, password, on) {
    Object.assign(this, { port, password, on, waiting: new Map(), next: 0, ready: false, events: Obs.EVENTS });
    this.open();
  }

  open() {
    const ws = this.ws = new WebSocket(`ws://127.0.0.1:${this.port}`);
    let wrong = false;
    ws.onmessage = ({ data }) => {
      const { op, d } = JSON.parse(data);
      if (op === 0) {
        const a = d.authentication;
        if (a && !this.password) { wrong = true; this.on('password'); ws.close(); return; }
        const authentication = a && sha256(sha256(this.password + a.salt) + a.challenge);
        this.send(1, { rpcVersion: 1, authentication: authentication || undefined, eventSubscriptions: this.events });
      } else if (op === 2) {
        this.ready = true;
        this.on('ready');
      } else if (op === 5) {
        this.on(d.eventType, d.eventData || {});
      } else if (op === 7) {
        const w = this.waiting.get(d.requestId);
        this.waiting.delete(d.requestId);
        if (d.requestStatus.result) w?.ok(d.responseData || {}); else w?.no(new Error(d.requestStatus.comment || `code ${d.requestStatus.code}`));
      }
    };
    ws.onclose = ({ code }) => {
      this.ready = false;
      this.waiting.forEach((w) => w.no(new Error('closed')));
      this.waiting.clear();
      if (code === 4009) { wrong = true; this.on('password'); }
      if (!wrong) this.on('closed');
      // a wrong password does not get better by asking again and again
      setTimeout(() => this.open(), wrong ? 30000 : 3000);
    };
  }

  send(op, d) { if (this.ws.readyState === 1) this.ws.send(JSON.stringify({ op, d })); }

  call(requestType, requestData) {
    if (!this.ready) return Promise.reject(new Error('closed'));
    const requestId = String(++this.next);
    return new Promise((ok, no) => {
      this.waiting.set(requestId, { ok, no });
      this.send(6, { requestType, requestId, requestData });
    });
  }

  meters(on) {
    const events = Obs.EVENTS | (on ? Obs.METERS : 0);
    if (events === this.events) return;
    this.events = events;
    if (this.ready) this.send(3, { eventSubscriptions: events });
  }
}
