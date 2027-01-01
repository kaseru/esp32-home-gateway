/* Home Gateway – web UI embedded in the firmware. Plain JS, no libraries. UI strings are English, wrapped in t() (see i18n.js). */
'use strict';

/* ---------- Icon (Lucide, ISC) ---------- */
const ICONS = {
  wifi: '<path d="M12 20h.01"/><path d="M2 8.82a15 15 0 0 1 20 0"/><path d="M5 12.859a10 10 0 0 1 14 0"/><path d="M8.5 16.429a5 5 0 0 1 7 0"/>',
  'wifi-high': '<path d="M12 20h.01"/><path d="M5 12.859a10 10 0 0 1 14 0"/><path d="M8.5 16.429a5 5 0 0 1 7 0"/>',
  'wifi-low': '<path d="M12 20h.01"/><path d="M8.5 16.429a5 5 0 0 1 7 0"/>',
  'wifi-zero': '<path d="M12 20h.01"/>',
  'wifi-off': '<path d="M12 20h.01"/><path d="M8.5 16.429a5 5 0 0 1 7 0"/><path d="M5 12.859a10 10 0 0 1 5.17-2.69"/><path d="M19 12.859a10 10 0 0 0-2.007-1.523"/><path d="M2 8.82a15 15 0 0 1 4.177-2.643"/><path d="M22 8.82a15 15 0 0 0-11.288-3.764"/><path d="m2 2 20 20"/>',
  lock: '<rect width="18" height="11" x="3" y="11" rx="2" ry="2"/><path d="M7 11V7a5 5 0 0 1 10 0v4"/>',
  key: '<path d="M2.586 17.414A2 2 0 0 0 2 18.828V21a1 1 0 0 0 1 1h3a1 1 0 0 0 1-1v-1a1 1 0 0 1 1-1h1a1 1 0 0 0 1-1v-1a1 1 0 0 1 1-1h.172a2 2 0 0 0 1.414-.586l.814-.814a6.5 6.5 0 1 0-4-4z"/><circle cx="16.5" cy="7.5" r=".5" fill="currentColor"/>',
  route: '<circle cx="6" cy="19" r="3"/><path d="M9 19h8.5a3.5 3.5 0 0 0 0-7h-11a3.5 3.5 0 0 1 0-7H15"/><circle cx="18" cy="5" r="3"/>',
  tower: '<path d="M4.9 16.1C1 12.2 1 5.8 4.9 1.9"/><path d="M7.8 4.7a6.14 6.14 0 0 0-.8 7.5"/><circle cx="12" cy="9" r="2"/><path d="M16.2 4.8c2 2 2.26 5.11.8 7.47"/><path d="M19.1 1.9a9.96 9.96 0 0 1 0 14.1"/><path d="M9.5 18h5"/><path d="m8 22 4-11 4 11"/>',
  radar: '<path d="M19.07 4.93A10 10 0 0 0 6.99 3.34"/><path d="M4 6h.01"/><path d="M2.29 9.62a10 10 0 1 0 19.02-1.27"/><path d="M16.24 7.76a6 6 0 1 0-8.01 8.91"/><path d="M12 18h.01"/><path d="M17.99 11.66a6 6 0 0 1-2.22 5.01"/><circle cx="12" cy="12" r="2"/><path d="m13.41 10.59 5.66-5.66"/>',
  settings: '<path d="M9.671 4.136a2.34 2.34 0 0 1 4.659 0 2.34 2.34 0 0 0 3.319 1.915 2.34 2.34 0 0 1 2.33 4.033 2.34 2.34 0 0 0 0 3.831 2.34 2.34 0 0 1-2.33 4.033 2.34 2.34 0 0 0-3.319 1.915 2.34 2.34 0 0 1-4.659 0 2.34 2.34 0 0 0-3.32-1.915 2.34 2.34 0 0 1-2.33-4.033 2.34 2.34 0 0 0 0-3.831A2.34 2.34 0 0 1 6.35 6.051a2.34 2.34 0 0 0 3.319-1.915"/><circle cx="12" cy="12" r="3"/>',
  cpu: '<path d="M12 20v2"/><path d="M12 2v2"/><path d="M17 20v2"/><path d="M17 2v2"/><path d="M2 12h2"/><path d="M2 17h2"/><path d="M2 7h2"/><path d="M20 12h2"/><path d="M20 17h2"/><path d="M20 7h2"/><path d="M7 20v2"/><path d="M7 2v2"/><rect x="4" y="4" width="16" height="16" rx="2"/><rect x="8" y="8" width="8" height="8" rx="1"/>',
  power: '<path d="M12 2v10"/><path d="M18.4 6.6a9 9 0 1 1-12.77.04"/>',
  lightbulb: '<path d="M15 14c.2-1 .7-1.7 1.5-2.5 1-.9 1.5-2.2 1.5-3.5A6 6 0 0 0 6 8c0 1 .2 2.2 1.5 3.5.7.7 1.3 1.5 1.5 2.5"/><path d="M9 18h6"/><path d="M10 22h4"/>',
  logout: '<path d="m16 17 5-5-5-5"/><path d="M21 12H9"/><path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4"/>',
  loader: '<path d="M21 12a9 9 0 1 1-6.219-8.56"/>',
  check: '<path d="M20 6 9 17l-5-5"/>',
  'circle-check': '<circle cx="12" cy="12" r="10"/><path d="m16 9-5.5 5.5L8 12"/>',
  'triangle-alert': '<path d="m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3"/><path d="M12 9v4"/><path d="M12 17h.01"/>',
  'circle-alert': '<circle cx="12" cy="12" r="10"/><line x1="12" x2="12" y1="8" y2="12"/><line x1="12" x2="12.01" y1="16" y2="16"/>',
  x: '<path d="M18 6 6 18"/><path d="m6 6 12 12"/>',
  'arrow-up-down': '<path d="m21 16-4 4-4-4"/><path d="M17 20V4"/><path d="m3 8 4-4 4 4"/><path d="M7 4v16"/>',
  'grip-vertical': '<circle cx="9" cy="12" r="1"/><circle cx="9" cy="5" r="1"/><circle cx="9" cy="19" r="1"/><circle cx="15" cy="12" r="1"/><circle cx="15" cy="5" r="1"/><circle cx="15" cy="19" r="1"/>',
  'layout-grid': '<rect width="7" height="7" x="3" y="3" rx="1"/><rect width="7" height="7" x="14" y="3" rx="1"/><rect width="7" height="7" x="14" y="14" rx="1"/><rect width="7" height="7" x="3" y="14" rx="1"/>',
  pencil: '<path d="M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z"/><path d="m15 5 4 4"/>',
  info: '<circle cx="12" cy="12" r="10"/><path d="M12 16v-4"/><path d="M12 8h.01"/>',
  eye: '<path d="M2.062 12.348a1 1 0 0 1 0-.696 10.75 10.75 0 0 1 19.876 0 1 1 0 0 1 0 .696 10.75 10.75 0 0 1-19.876 0"/><circle cx="12" cy="12" r="3"/>',
  'eye-off': '<path d="M10.733 5.076a10.744 10.744 0 0 1 11.205 6.575 1 1 0 0 1 0 .696 10.8 10.8 0 0 1-1.444 2.49"/><path d="M14.084 14.158a3 3 0 0 1-4.242-4.242"/><path d="M17.479 17.499a10.75 10.75 0 0 1-15.417-5.151 1 1 0 0 1 0-.696 10.75 10.75 0 0 1 4.446-5.143"/><path d="m2 2 20 20"/>',
  plus: '<path d="M5 12h14"/><path d="M12 5v14"/>',
  refresh: '<path d="M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8"/><path d="M21 3v5h-5"/><path d="M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16"/><path d="M8 16H3v5"/>',
  router: '<rect width="20" height="8" x="2" y="14" rx="2"/><path d="M6.01 18H6"/><path d="M10.01 18H10"/><path d="M15 10v4"/><path d="M17.84 7.17a4 4 0 0 0-5.66 0"/><path d="M20.66 4.34a8 8 0 0 0-11.31 0"/>',
  shield: '<path d="M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z"/><path d="m9 12 2 2 4-4"/>',
  cable: '<path d="M17 19a1 1 0 0 1-1-1v-2a2 2 0 0 1 2-2h2a2 2 0 0 1 2 2v2a1 1 0 0 1-1 1z"/><path d="M17 21v-2"/><path d="M19 14V6.5a1 1 0 0 0-7 0v11a1 1 0 0 1-7 0V10"/><path d="M21 21v-2"/><path d="M3 5V3"/><path d="M4 10a2 2 0 0 1-2-2V6a1 1 0 0 1 1-1h4a1 1 0 0 1 1 1v2a2 2 0 0 1-2 2z"/><path d="M7 5V3"/>',
  plug: '<path d="M12 22v-5"/><path d="M9 8V2"/><path d="M15 8V2"/><path d="M18 8v5a4 4 0 0 1-4 4h-4a4 4 0 0 1-4-4V8Z"/>',
  battery: '<rect width="16" height="10" x="2" y="7" rx="2" ry="2"/><line x1="22" x2="22" y1="11" y2="13"/><line x1="6" x2="6" y1="11" y2="13"/><line x1="10" x2="10" y1="11" y2="13"/>',
  network: '<rect x="16" y="16" width="6" height="6" rx="1"/><rect x="2" y="16" width="6" height="6" rx="1"/><rect x="9" y="2" width="6" height="6" rx="1"/><path d="M5 16v-3a1 1 0 0 1 1-1h12a1 1 0 0 1 1 1v3"/><path d="M12 12V8"/>',
  'chevron-right': '<path d="m9 18 6-6-6-6"/>',
  upload: '<path d="M12 3v12"/><path d="m17 8-5-5-5 5"/><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/>',
  thermometer: '<path d="M14 4v10.54a4 4 0 1 1-4 0V4a2 2 0 0 1 4 0Z"/>',
  wind: '<path d="M12.8 19.6A2 2 0 1 0 14 16H2"/><path d="M17.5 8a2.5 2.5 0 1 1 2 4H2"/><path d="M9.8 4.4A2 2 0 1 1 11 8H2"/>',
  droplet: '<path d="M12 22a7 7 0 0 0 7-7c0-2-1-3.9-3-5.5s-3.5-4-4-6.5c-.5 2.5-2 4.9-4 6.5C6 11.1 5 13 5 15a7 7 0 0 0 7 7z"/>',
  'battery-low': '<rect width="16" height="10" x="2" y="7" rx="2" ry="2"/><line x1="22" x2="22" y1="11" y2="13"/><line x1="6" x2="6" y1="11" y2="13"/>',
  'memory-stick': '<path d="M6 19v-3"/><path d="M10 19v-3"/><path d="M14 19v-3"/><path d="M18 19v-3"/><path d="M8 11V9"/><path d="M16 11V9"/><path d="M12 11V9"/><path d="M2 15h20"/><path d="M2 7a2 2 0 0 1 2-2h16a2 2 0 0 1 2 2v1.1a2 2 0 0 0 0 3.837V17a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2v-5.1a2 2 0 0 0 0-3.837Z"/>',
  'hard-drive': '<line x1="22" x2="2" y1="12" y2="12"/><path d="M5.45 5.11 2 12v6a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2v-6l-3.45-6.89A2 2 0 0 0 16.76 4H7.24a2 2 0 0 0-1.79 1.11z"/><line x1="6" x2="6.01" y1="16" y2="16"/><line x1="10" x2="10.01" y1="16" y2="16"/>',
  zap: '<path d="M4 14a1 1 0 0 1-.78-1.63l9.9-10.2a.5.5 0 0 1 .86.46l-1.92 6.02A1 1 0 0 0 13 10h7a1 1 0 0 1 .78 1.63l-9.9 10.2a.5.5 0 0 1-.86-.46l1.92-6.02A1 1 0 0 0 11 14z"/>',
  activity: '<path d="M22 12h-2.48a2 2 0 0 0-1.93 1.46l-2.35 8.36a.25.25 0 0 1-.48 0L9.24 2.18a.25.25 0 0 0-.48 0l-2.35 8.36A2 2 0 0 1 4.49 12H2"/>',
  gauge: '<path d="m12 14 4-4"/><path d="M3.34 19a10 10 0 1 1 17.32 0"/>',
  'circle-dot': '<circle cx="12" cy="12" r="10"/><circle cx="12" cy="12" r="1"/>',
  'door-open': '<path d="M11 20H2"/><path d="M11 4.562v16.157a1 1 0 0 0 1.242.97L19 20V5.562a2 2 0 0 0-1.515-1.94l-4-1A2 2 0 0 0 11 4.561z"/><path d="M11 4H8a2 2 0 0 0-2 2v14"/><path d="M14 12h.01"/><path d="M22 20h-3"/>',
  flame: '<path d="M8.5 14.5A2.5 2.5 0 0 0 11 12c0-1.38-.5-2-1-3-1.072-2.143-.224-4.054 2-6 .5 2.5 2 4.9 4 6.5 2 1.6 3 3.5 3 5.5a7 7 0 1 1-14 0c0-1.153.433-2.294 1-3a2.5 2.5 0 0 0 2.5 2.5z"/>',
  blinds: '<path d="M3 3h18"/><path d="M20 7H8"/><path d="M20 11H8"/><path d="M10 19h10"/><path d="M8 15h12"/><path d="M4 3v14"/><circle cx="4" cy="19" r="2"/>',
  'chevron-up': '<path d="m18 15-6-6-6 6"/>',
  'chevron-down': '<path d="m6 9 6 6 6-6"/>',
  stop: '<rect width="12" height="12" x="6" y="6" rx="2"/>',
  copy: '<rect width="14" height="14" x="8" y="8" rx="2" ry="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/>',
  trash: '<path d="M3 6h18"/><path d="M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6"/><path d="M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2"/><line x1="10" x2="10" y1="11" y2="17"/><line x1="14" x2="14" y1="11" y2="17"/>',
  pen: '<path d="M12 3H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-7"/><path d="M18.375 2.625a1 1 0 0 1 3 3l-9.013 9.014a2 2 0 0 1-.853.505l-2.873.84a.5.5 0 0 1-.62-.62l.84-2.873a2 2 0 0 1 .506-.852z"/>',
};
const ic = (name, cls = '') => `<svg class="icon ${cls}" viewBox="0 0 24 24" aria-hidden="true">${ICONS[name]}</svg>`;
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const $ = (sel, root = document) => root.querySelector(sel);

/* ---------- State ---------- */
const S = {
  session: null,          // {setup_required, authenticated, ap_mode}
  status: null,           // /api/status
  statusFailed: false,    // lost connection to the gateway
  rebooting: false,
  route: 'widgets',
  permitUntil: 0,         // time (ms) when pairing closes, computed in the browser
  setup: { step: 1 },
  wifi: null,             // state of the open WiFi picker (first-time setup or dialog)
  dialog: null,           // name of the open dialog
  dialogArg: null,        // dialog argument (e.g. IEEE of the device being viewed)
  devices: null,          // /api/devices
  devicesError: '',
  map: null,              // /api/zigbee/map
  mapError: '',
  mapAll: false,           // map: also show secondary links (hear each other but not directly connected)
  busy: false,
  ota: null,              // {file, info, error, sending, sent, total} while the firmware update dialog is open
  keys: null,            // API keys for other controllers (Settings), loaded when the page opens
  pending: new Map(),     // on/off commands waiting for the device to answer: "ieee/ep" -> {prev, want}
  wpair: null,            // "Add Wi-Fi device" dialog: {cands, error, busy: mac being accepted} (window end in wpairUntil)
  wpairUntil: 0,          // time (ms) when the Wi-Fi pairing window closes
  tabs: loadTabs(),       // open tab of each page: {devices, settings}, kept across reloads
};

/* ---------- API ---------- */
class ApiError extends Error {
  constructor(status, data) { super(tServer(data?.error) || `HTTP ${status}`); this.status = status; this.data = data || {}; }
}
async function api(method, path, body) {
  let res;
  try {
    res = await fetch(path, {
      method,
      credentials: 'same-origin',
      headers: body ? { 'Content-Type': 'application/json', 'X-Requested-With': 'zgw' } : { 'X-Requested-With': 'zgw' },
      body: body ? JSON.stringify(body) : undefined,
    });
  } catch (e) {
    throw new ApiError(0, { error: t('Could not connect to the gateway.') });
  }
  let data = null;
  try { data = await res.json(); } catch { /* no body */ }
  if (res.status === 401 && path !== '/api/login' && path !== '/api/password') {
    S.session = { ...(S.session || {}), authenticated: false };
    render();
  }
  if (!res.ok) throw new ApiError(res.status, data);
  return data;
}

/* ---------- Formatting ---------- */
// Number formats (nf, nf0…nf3) follow the UI language; created by makeFormats() in i18n.js.
const hex4 = (n) => '0x' + Number(n).toString(16).toUpperCase().padStart(4, '0');
function fmtUptime(s) {
  s = Math.floor(s);
  const d = Math.floor(s / 86400), h = Math.floor(s / 3600) % 24, m = Math.floor(s / 60) % 60;
  if (d) return t('{d} d {h} h', { d, h });
  if (h) return t('{h} h {m} min', { h, m });
  if (m) return t('{m} min', { m });
  return t('{s} s', { s });
}
const fmtKB = (b) => `${nf.format(Math.round(b / 1024))} KB`;
const fmtClock = (sec) => `${Math.floor(sec / 60)}:${String(sec % 60).padStart(2, '0')}`;
function signal(rssi) {
  if (rssi >= -55) return { icon: 'wifi', text: t('Strong') };
  if (rssi >= -67) return { icon: 'wifi-high', text: t('Good') };
  if (rssi >= -75) return { icon: 'wifi-low', text: t('Weak') };
  return { icon: 'wifi-zero', text: t('Very weak') };
}
const permitLeft = () => Math.max(0, Math.ceil((S.permitUntil - Date.now()) / 1000));
function timeAgo(sec) {
  if (sec < 60) return t('just now');
  if (sec < 3600) return t('{n} min ago', { n: Math.floor(sec / 60) });
  return tn(Math.floor(sec / 3600), '{n} hour ago', '{n} hours ago');
}

/* Zigbee signal quality (LQI 0–255) */
function lqiLevel(lqi) {
  if (lqi == null) return { cls: '', text: t('Not measured'), bars: 0, color: 'var(--muted-foreground)' };
  if (lqi >= 120) return { cls: 'badge-success', text: t('Strong'), bars: 3, color: 'var(--success)' };
  if (lqi >= 60) return { cls: 'badge-warning', text: t('Fair'), bars: 2, color: 'var(--warning)' };
  return { cls: 'badge-error', text: t('Weak'), bars: 1, color: 'var(--destructive)' };
}
const bars = (n) => `<svg class="icon bars" viewBox="0 0 16 16" aria-hidden="true">${[0, 1, 2].map((i) =>
  `<rect x="${1 + i * 5}" y="${10 - i * 4}" width="3.5" height="${5 + i * 4}" rx="1" ${i < n ? 'fill="currentColor"' : 'class="off"'}/>`).join('')}</svg>`;
const signalBadge = (lqi) => { const l = lqiLevel(lqi); return `<span class="badge plain ${l.cls}">${bars(l.bars)}${l.text}</span>`; };
// Translated at use: t(POWER[x])
const POWER = { 1: 'Mains', 2: 'Mains (3-phase)', 3: 'Battery', 4: 'DC source', 5: 'Backup battery', 6: 'Other source' };
const isBattery = (d) => (d.power_source & 0x7f) === 3 || (d.type === 'end_device' && d.power_source < 0);
function devName(d) {
  if (!d) return t('Unknown device');
  if (d.name) return d.name;
  if (d.model) return d.model;
  if (d.wifi) return t('Wi-Fi device');
  return t('Device {addr}', { addr: hex4(d.short_addr) });
}
const devByShort = (sa) => (sa === 0 ? null : (S.devices || []).find((d) => d.short_addr === sa));
const nodeName = (sa) => (sa === 0 ? 'Gateway' : devName(devByShort(sa)) || hex4(sa));
function devIcon(d) {
  if (d.wifi) return 'wifi';
  if (d.remote) return 'circle-dot';
  if (d.alarm) return alarmInfo(d)[0];
  if (d.cover) return 'blinds';
  if (onoffEps(d).length > 1) return 'power';
  if (d.type === 'router') return 'plug';
  if (isBattery(d)) return 'battery';
  return 'cable';
}
/* Sensor readings */
const isClimate = (d) => !!(d.sensor && (d.sensor.temperature != null || d.sensor.humidity != null)) || d.saved?.temperature != null || d.saved?.humidity != null || /^TS0201|^SNZB-02|weather|sensor_ht/.test(d.model || '');
// After a restart the gateway shows the values it kept (d.saved) until the sensor reports again. old: some are such values
function sensorNow(d) {
  if (!d.saved) return d.sensor;
  const { active, ...kept } = d.saved;
  if (!Object.keys(kept).length) return d.sensor;
  return { ...kept, ...d.sensor, old: kept.temperature != null || kept.humidity != null };
}
const batteryPct = (d) => sensorNow(d)?.battery;
const lowBattery = (d) => batteryPct(d) != null && batteryPct(d) <= 20;
function readingRow(d) {
  const v = sensorNow(d);
  if (!v || (v.temperature == null && v.humidity == null)) return '';
  return `<span class="reading${v.old ? ' is-old' : ''}" aria-label="${t('Readings')}">${v.temperature != null ? `<span class="reading-main num">${nf1.format(v.temperature)}°</span>` : ''}${v.humidity != null ? `<span class="reading-sub num">${ic('droplet')}${nf0.format(v.humidity)}%</span>` : ''}</span>`;
}
/* Switches, plugs: endpoints with On/Off (0x0006), metering (0x0B04 / 0x0702) */
// Cluster names, translated at use: t(CLUSTERS[c])
const CLUSTERS = {
  0x0000: 'Basic', 0x0001: 'Power config', 0x0003: 'Identify', 0x0004: 'Groups', 0x0005: 'Scenes', 0x0006: 'On/Off',
  0x0007: 'On/Off config', 0x0008: 'Level', 0x000a: 'Time', 0x0019: 'OTA', 0x0102: 'Window covering', 0x0300: 'Color',
  0x0402: 'Temperature', 0x0405: 'Humidity', 0x0500: 'IAS Zone', 0x0702: 'Metering', 0x0b04: 'Electrical measurement',
  0x1000: 'Touchlink', 0xe000: 'Tuya', 0xe001: 'Tuya', 0xef00: 'Tuya',
};
// Tuya shutter switches (TS130F) also list On/Off next to Window covering: not a real switch there
const onoffEps = (d) => (d.endpoints || []).filter((e) => e.in.includes(0x0006) && !e.in.includes(0x0102));
const hasMeter = (d) => (d.endpoints || []).some((e) => e.in.includes(0x0b04) || e.in.includes(0x0702));
function devKind(d) {
  if (d.wifi) return wifiKind(d);
  if (d.remote) return d.remote.buttons ? t('{n}-button wireless switch', { n: d.remote.buttons }) : t('Wireless switch');
  if (d.alarm) return t(alarmInfo(d)[1]);
  if (d.cover) return t('Roller shutter or curtain');
  const n = onoffEps(d).length;
  if (!n) return '';
  if (hasMeter(d)) return t('Plug with power metering');
  return n > 1 ? t('{n}-gang switch', { n }) : t('Plug or 1-gang switch');
}
const fmtW = (w) => `${(w && Math.abs(w) < 10 ? nf1 : nf0).format(w)} W`;
// A name given on the board's setup page comes first
const epLabel = (d, e) => e.name || (onoffEps(d).length > 1 ? t(d.wifi ? 'Relay {n}' : 'Button {n}', { n: onoffEps(d).indexOf(e) + 1 }) : t('On/off'));
// Toggle switch for one endpoint; in the device list, multi-button devices also show a label ("Button 1"…)
function switchBtn(d, e, withLabel) {
  const key = `${d.ieee}/${e.ep}`;
  const busy = S.pending.has(key);
  const label = epLabel(d, e);
  return `<button type="button" class="switch-item${withLabel ? '' : ' bare'}" role="switch" aria-checked="${e.on === true}"
    ${e.on == null ? 'data-unknown' : ''} ${busy ? 'aria-busy="true" disabled' : ''}
    data-action="toggle-onoff" data-ieee="${esc(d.ieee)}" data-ep="${e.ep}"
    aria-label="${esc(label)} – ${esc(devName(d))}${e.on == null ? t(', state unknown') : ''}">
    ${withLabel ? `<span class="switch-text">${esc(label)}</span>` : ''}<span class="switch" aria-hidden="true"><span class="switch-thumb"></span></span>
  </button>`;
}
function powerReading(d) {
  if (d.power?.power == null) return '';
  return `<span class="reading" aria-label="${t('Power')}"><span class="reading-main num">${fmtW(d.power.power)}</span></span>`;
}
/* Alarm sensors (IAS zone): [icon, kind, state when triggered, state at rest] */
const ALARM = {
  contact: ['door-open', 'Door/window sensor', 'Open', 'Closed'],
  water: ['droplet', 'Water leak sensor', 'Water detected', 'Dry'],
  smoke: ['flame', 'Smoke sensor', 'Smoke detected', 'No smoke'],
  motion: ['activity', 'Motion sensor', 'Motion', 'No motion'],
  gas: ['flame', 'Gas sensor', 'Gas detected', 'No gas'],
  co: ['flame', 'CO sensor', 'CO detected', 'No CO'],
  vibration: ['activity', 'Vibration sensor', 'Vibration', 'Still'],
  other: ['shield', 'Alarm sensor', 'Alarm', 'Normal'],
};
const alarmInfo = (d) => ALARM[d.alarm?.kind] || ALARM.other;
const hazardOn = (d) => (d.wifi ? wifiInputs(d).some((e) => e.hazard && e.active) : !!(d.alarm?.hazard && d.alarm.active));
// State of the device's alarm for the red banner: a Wi-Fi board names the input that triggered
const hazardText = (d) => (d.wifi ? wifiInputs(d).filter((e) => e.hazard && e.active).map((e) => t(ALARM[e.kind][2])).join(', ') : alarmText(d));
const alarmText = (d) => (d.alarm.known ? t(alarmInfo(d)[d.alarm.active ? 2 : 3]) : t('State unknown'));
function alarmBadge(d) {
  const a = d.alarm;
  if (!a) return '';
  const cls = !a.known ? '' : a.active ? (a.hazard ? 'badge-error' : 'badge-primary') : 'badge-success';
  return `<span class="badge alarm-badge ${cls}">${alarmText(d)}</span>`;
}
// Alarm state kept from before the restart: told apart from the current state, which is unknown
const alarmBefore = (d) => (!d.alarm.known && d.saved?.active != null ? t('before the restart: {state}', { state: t(alarmInfo(d)[d.saved.active ? 2 : 3]) }) : '');
function alarmWhen(d) {
  const a = d.alarm;
  if (alarmBefore(d)) return alarmBefore(d);
  return a.changed_s >= 0 ? t('changed {ago}', { ago: timeAgo(a.changed_s) }) : lastSeen(d);
}
// A sensor changed state (WebSocket): update right away and tell the user
function onZoneEvent(ev) {
  const d = (S.devices || []).find((x) => x.ieee === ev.ieee);
  if (!d?.alarm) return;
  const was = d.alarm.active;
  Object.assign(d.alarm, { known: true, active: ev.alarm, tamper: ev.tamper, battery_low: ev.battery_low });
  if (was !== ev.alarm) {
    d.alarm.changed_s = 0;
    toast(`${devName(d)}: ${alarmText(d)}`, hazardOn(d) ? 'err' : 'ok');
  }
  redrawRemote();
}
/* Wi-Fi devices: self-made boards on the home WiFi. Relays come as On/Off endpoints like a Zigbee plug; inputs and
   sensors are in wifi.eps with their kind (contact, water…, climate or dust). */
const WSENSOR = { climate: ['thermometer', 'Temperature and humidity'], dust: ['wind', 'Fine dust (PM2.5)'], fan: ['wind', 'Fan'], ir: ['circle-dot', 'Remote control'] };
const zbDevs = () => (S.devices || []).filter((d) => !d.wifi);
const wifiInputs = (d) => (d.wifi?.eps || []).filter((e) => ALARM[e.kind]);
const wifiSensors = (d) => (d.wifi?.eps || []).filter((e) => WSENSOR[e.kind]);
function wifiKind(d) {
  const n = onoffEps(d).length, i = wifiInputs(d).length, c = wifiSensors(d).length;
  const parts = [n ? tn(n, '{n} relay', '{n} relays') : '', i ? tn(i, '{n} input', '{n} inputs') : '', c ? tn(c, '{n} sensor', '{n} sensors') : ''].filter(Boolean);
  return parts.length ? parts.join(', ') : t('No functions reported yet');
}
// Name of one input or sensor of a board: its kind, numbered when the board has several of that kind
function wifiEpLabel(d, e) {
  if (e.name) return e.name;
  const same = (d.wifi.eps || []).filter((x) => (ALARM[x.kind] ? !!ALARM[e.kind] : x.kind === e.kind));
  const base = t((WSENSOR[e.kind] || ALARM[e.kind])[1]);
  return same.length > 1 ? `${base} ${same.indexOf(e) + 1}` : base;
}
const wifiAlarmText = (e) => (e.active == null ? t('State unknown') : t(ALARM[e.kind][e.active ? 2 : 3]));
function wifiAlarmBadge(e) {
  const cls = e.active == null ? '' : e.active ? (e.hazard ? 'badge-error' : 'badge-primary') : 'badge-success';
  return `<span class="badge alarm-badge ${cls}">${wifiAlarmText(e)}</span>`;
}
// Air quality from PM2.5 (µg/m³), Vietnamese AQI steps: [up to, label, text class]
const PM_LEVELS = [[25, 'Good', ''], [50, 'Fair', ''], [80, 'Poor', 'text-warning'], [150, 'Bad', 'text-destructive'], [Infinity, 'Very bad', 'text-destructive']];
const pmLevel = (v) => PM_LEVELS.find((l) => v <= l[0]);
const pmLevelHtml = (v) => `<span class="${pmLevel(v)[2]}">${t(pmLevel(v)[1])}</span>`;
// PM1.0 and PM10, from sensors that measure them besides PM2.5
const pmMore = (e) => [['PM1.0', e.pm1], ['PM10', e.pm10]].filter(([, v]) => v != null).map(([k, v]) => ` · <span class="nowrap num">${k}: ${nf0.format(v)}</span>`).join('');
// Dust sensor that rests between readings: what it is doing, and the button for live values
const MEASURE = { idle: 'Measures every 5 minutes', warmup: 'Starting, live values in 30 seconds', live: 'Live, stops after 3 minutes' };
function measureBar(d, x) {
  if (!MEASURE[x.measure]) return '';
  const on = x.measure !== 'idle', busy = S.pending.has(`${d.ieee}/${x.ep}`);
  return `<span class="measure-bar"><span class="measure-text${on ? ' is-on' : ''}" role="status">${t(MEASURE[x.measure])}</span>
    <button type="button" class="btn btn-outline btn-sm" data-action="measure" data-ieee="${esc(d.ieee)}" data-ep="${x.ep}" data-on="${on ? '' : 1}"
    aria-label="${t(on ? 'Stop measuring' : 'Measure now')} – ${esc(devName(d))}"${busy ? ' aria-busy="true"' : ''}${busy || d.offline ? ' disabled' : ''}>${on ? t('Stop') : t('Measure now')}</button></span>`;
}
const measureNow = (ieee, ep, on) => wifiCmd(ieee, ep, on ? 'on' : 'off');
// Command to a dust sensor or a fan; `mode` is what the fan's buttons show until it answers
async function wifiCmd(ieee, ep, state, mode, key_) {
  const key = `${ieee}/${ep}`;
  if (S.pending.has(key)) return;
  const p = { mode, key: key_ };
  S.pending.set(key, p);
  redrawSwitches();
  try {
    await api('POST', '/api/devices/onoff', { ieee, ep, state });
    // Without the WebSocket the result never comes
    setTimeout(() => { if (S.pending.get(key) === p) { S.pending.delete(key); loadDevices(); } }, 8000);
  } catch (err) {
    onoffDone(key, false, err.message);
  }
}
// Fan of an air purifier: one button per speed
const FAN_MODES = [['off', 'Off'], ['low', 'Low'], ['medium', 'Medium'], ['high', 'High'], ['auto', 'Auto']];
const fanText = (x) => (x.mode == null ? t('State unknown') : x.mode === 'off' ? t('Off') : t('Running at {n}%', { n: x.speed }));
function fanBar(d, x) {
  const p = S.pending.get(`${d.ieee}/${x.ep}`), cur = p?.mode ?? x.mode;
  return `<span class="measure-bar"><span class="seg fan-seg" role="group" aria-label="${esc(wifiEpLabel(d, x))} – ${esc(devName(d))}"${p ? ' aria-busy="true"' : ''}>${FAN_MODES.map(([m, l]) =>
    `<button type="button" data-action="fan" data-ieee="${esc(d.ieee)}" data-ep="${x.ep}" data-mode="${m}" aria-pressed="${cur === m}"${p || d.offline ? ' disabled' : ''}>${t(l)}</button>`).join('')}</span></span>`;
}
// Infrared remote control: one button per signal. It only sends, the machine does not say whether it is on
const IR_KEYS = [['power', 'On/off'], ['auto', 'Auto'], ['fan', 'Fan speed'], ['turbo', 'Turbo'], ['pollen', 'Pollen'], ['sleep', 'Sleep'],
  ['timer', 'Off timer'], ['brightness', 'Light level'], ['lock', 'Child lock']];
function irBar(d, x) {
  const p = S.pending.get(`${d.ieee}/${x.ep}`);
  return `<span class="measure-bar"><span class="ir-keys" role="group" aria-label="${esc(wifiEpLabel(d, x))} – ${esc(devName(d))}">${IR_KEYS.map(([k, l]) =>
    `<button type="button" class="btn btn-outline btn-sm" data-action="ir" data-ieee="${esc(d.ieee)}" data-ep="${x.ep}" data-key="${k}"${p?.key === k ? ' aria-busy="true"' : ''}${p || d.offline ? ' disabled' : ''}>${t(l)}</button>`).join('')}</span></span>`;
}
const wifiBar = (d, x) => (x.kind === 'fan' ? fanBar : x.kind === 'ir' ? irBar : measureBar)(d, x);
const hasBar = (x) => x.measure || x.kind === 'fan' || x.kind === 'ir';
function wifiReading(e) {
  if (e.kind === 'fan') return e.mode == null ? '' : `<span class="reading"><span class="reading-sub num">${fanText(e)}</span></span>`;
  if (e.kind === 'dust') {
    return e.pm25 == null ? '' : `<span class="reading" aria-label="${t('Readings')}"><span class="reading-main num">${nf0.format(e.pm25)}</span><span class="reading-sub">µg/m³</span></span>`;
  }
  if (e.temperature == null && e.humidity == null) return '';
  return `<span class="reading" aria-label="${t('Readings')}">${e.temperature != null ? `<span class="reading-main num">${nf1.format(e.temperature)}°</span>` : ''}${e.humidity != null ? `<span class="reading-sub num">${ic('droplet')}${nf0.format(e.humidity)}%</span>` : ''}</span>`;
}
const wifiBadge = () => `<span class="badge plain">${ic('wifi')}Wi-Fi</span>`;

/* Roller shutters, curtains (window covering): open, close and stop only. The motor's position is not shown,
   it is only a guess from run time that depends on each shutter's length. */
function coverBtns(d, size = 'btn-sm') {
  const busy = S.pending.has(`${d.ieee}/cover`);
  const b = (act, icon, label) => `<button type="button" class="btn btn-outline btn-icon ${size}" data-action="cover" data-act="${act}"
    data-ieee="${esc(d.ieee)}" data-ep="${d.cover.ep}" aria-label="${t(label)} – ${esc(devName(d))}"${busy ? ' disabled' : ''}>${ic(icon)}</button>`;
  return b('open', 'chevron-up', 'Open') + b('stop', 'stop', 'Stop') + b('close', 'chevron-down', 'Close');
}
async function coverCmd(ieee, ep, action, position) {
  const key = `${ieee}/cover`;
  if (S.pending.has(key)) return;
  S.pending.set(key, {});
  redrawRemote();
  try {
    await api('POST', '/api/devices/cover', { ieee, ep, action, ...(position != null ? { position } : {}) });
  } catch (e) {
    toast(t('Could not send the command: {err}', { err: e.message }), 'err');
  }
  S.pending.delete(key);
  redrawRemote();
}

/* Wireless buttons (remotes): presses and the actions assigned to them */
const PRESS_DONE = { single: 'pressed once', double: 'pressed twice', hold: 'held', on: 'pressed On', off: 'pressed Off', toggle: 'pressed Toggle' };
const PRESS_ROW = { single: 'Press once', double: 'Press twice', hold: 'Hold', on: 'On press', off: 'Off press', toggle: 'Toggle press' };
const CMD_TEXT = { toggle: 'Toggle {name}', on: 'Turn on {name}', off: 'Turn off {name}', open: 'Open {name}', close: 'Close {name}', stop: 'Stop {name}' };
const pressText = (l) => t('Button {n} {what}', { n: l.button, what: t(PRESS_DONE[l.press] || l.press) });
function lastPress(d) {
  const l = d.remote?.last;
  return l ? `${pressText(l)}, ${timeAgo(l.ago_s)}` : t('no press since the gateway restarted');
}
// What a button can drive: every on/off endpoint and every roller shutter of the other devices
function actionTargets(self) {
  return zbDevs().filter((x) => x.ieee !== self.ieee).flatMap((x) => [
    ...onoffEps(x).map((e) => ({ d: x, ep: e.ep, cmds: ['toggle', 'on', 'off'], label: onoffEps(x).length > 1 ? `${devName(x)} · ${epLabel(x, e)}` : devName(x) })),
    ...(x.cover ? [{ d: x, ep: x.cover.ep, cmds: ['open', 'close', 'stop'], label: devName(x) }] : []),
  ]).sort((a, b) => a.label.localeCompare(b.label, LOCALE()));
}
// What a single press of this button does (its action, if the target still exists), for the button tiles
function pressAction(d, button) {
  const a = (d.remote?.actions || []).find((x) => x.button === button && x.press === 'single');
  const x = a && (S.devices || []).find((y) => y.ieee === a.target);
  if (!x) return null;
  const cover = ['open', 'close', 'stop'].includes(a.cmd);
  if (cover ? x.cover?.ep !== a.ep : !onoffEps(x).some((e) => e.ep === a.ep)) return null;
  const e = !cover && onoffEps(x).find((y) => y.ep === a.ep);
  const name = e && onoffEps(x).length > 1 ? `${devName(x)} · ${epLabel(x, e)}` : devName(x);
  return { target: a.target, ep: a.ep, cmd: a.cmd, cover, text: t(CMD_TEXT[a.cmd], { name }) };
}
// Tapping a button tile does what pressing the real button once does
function runPress(ieee, button) {
  const d = (S.devices || []).find((x) => x.ieee === ieee);
  const act = d && pressAction(d, button);
  if (!act) return;
  S.flash = { ieee, button };
  clearTimeout(S.flashTimer);
  S.flashTimer = setTimeout(() => { S.flash = null; redrawRemote(); }, 1600);
  if (act.cover) coverCmd(act.target, act.ep, act.cmd);
  else toggleOnOff(act.target, act.ep, act.cmd === 'toggle' ? undefined : act.cmd === 'on');
}
const ruleOwner = (d) => d.remote || d.alarm; // devices whose events can trigger actions
function actionSelect(d, button, press, targets, label = `${t('Button {n}', { n: button })}, ${t(PRESS_ROW[press] || press).toLowerCase()}`) {
  const cur = (ruleOwner(d).actions || []).find((a) => a.button === button && a.press === press);
  const val = cur ? `${cur.target}|${cur.ep}|${cur.cmd}` : '';
  const opts = targets.flatMap((x) => x.cmds.map((c) => [`${x.d.ieee}|${x.ep}|${c}`, t(CMD_TEXT[c], { name: x.label })]));
  if (val && !opts.some(([v]) => v === val)) opts.unshift([val, t('Device no longer available')]);
  return `<select class="input select" data-remote-action data-button="${button}" data-press="${press}" aria-label="${esc(label)}">
    <option value="">${t('Do nothing')}</option>
    ${opts.map(([v, text]) => `<option value="${esc(v)}"${v === val ? ' selected' : ''}>${esc(text)}</option>`).join('')}
  </select>`;
}
// Editor of button actions (in the device dialog); not redrawn by live updates so an open dropdown is not lost
function remoteActionsHtml(d) {
  const r = d.remote;
  const targets = actionTargets(d);
  let html = `<span class="section-label">${t('What the buttons do')}</span>`;
  if (!r.presses.length || !r.buttons) {
    return html + alertBox('info', t('Press each button once so the gateway learns what this switch sends, then choose what each press does here.'));
  }
  if (!targets.length) html += alertBox('info', t('Pair a plug, switch or roller shutter first; the buttons can then control it.'));
  for (let b = 1; b <= r.buttons; b++) {
    const flash = S.flash?.ieee === d.ieee && S.flash.button === b;
    html += `<div class="card list remote-btn${flash ? ' flash' : ''}" data-remote-button="${b}">
      <div class="list-item"><span class="btn-num num" aria-hidden="true">${b}</span><span class="grow"><span class="title">${t('Button {n}', { n: b })}</span>
        <span class="sub">${r.last?.button === b ? `${t(PRESS_DONE[r.last.press] || r.last.press)}, ${timeAgo(r.last.ago_s)}` : t('not pressed since the gateway restarted')}</span></span></div>
      ${r.presses.map((p) => `<div class="list-item wrap"><span class="grow"><span class="title">${t(PRESS_ROW[p] || p)}</span></span>${actionSelect(d, b, p, targets)}</div>`).join('')}
    </div>`;
  }
  return html + `<p class="hint">${t('The gateway runs these by itself, even when this page is closed.')}</p>`;
}
// Alarm sensor: what to do when it triggers and when it is back to rest
const ALARM_WHEN = {
  contact: ['When the door opens', 'When the door closes'],
  water: ['When water is detected', 'When it is dry again'],
  smoke: ['When smoke is detected', 'When the smoke is gone'],
  gas: ['When gas is detected', 'When the gas is gone'],
  co: ['When CO is detected', 'When the CO is gone'],
  motion: ['When motion is detected', 'When motion stops'],
};
function alarmActionsHtml(d) {
  const targets = actionTargets(d);
  const when = ALARM_WHEN[d.alarm.kind] || ['When the sensor triggers', 'When it is back to normal'];
  let html = `<span class="section-label">${t('What happens automatically')}</span>`;
  if (!targets.length) return html + alertBox('info', t('Pair a plug, switch or roller shutter first; the sensor can then control it.'));
  html += `<div class="card list">${['alarm', 'clear'].map((p, i) => `<div class="list-item wrap"><span class="grow"><span class="title">${t(when[i])}</span></span>
    ${actionSelect(d, 1, p, targets, t(when[i]))}</div>`).join('')}</div>`;
  return html + `<p class="hint">${t('The gateway runs these by itself, even when this page is closed.')}</p>`;
}
const actionsHtml = (d) => (d.remote ? remoteActionsHtml(d) : alarmActionsHtml(d));
function refreshRemoteActions(force = false) {
  const box = $('#dev-actions');
  const d = (S.devices || []).find((x) => x.ieee === S.dialogArg);
  if (!box || !d || !ruleOwner(d)) return;
  if (!force && box.contains(document.activeElement) && document.activeElement.tagName === 'SELECT') return;
  box.innerHTML = actionsHtml(d);
}
async function onRemoteActionChange(sel) {
  const d = (S.devices || []).find((x) => x.ieee === S.dialogArg);
  const owner = d && ruleOwner(d);
  if (!owner) return;
  const button = Number(sel.dataset.button), press = sel.dataset.press;
  const [ieee, ep, cmd] = sel.value ? sel.value.split('|') : [];
  const target = sel.value ? { ieee, ep: Number(ep), cmd } : null;
  const prev = (owner.actions || []).find((a) => a.button === button && a.press === press);
  sel.disabled = true;
  try {
    await api('POST', '/api/remote/action', { remote: d.ieee, button, press, target });
    owner.actions = (owner.actions || []).filter((a) => !(a.button === button && a.press === press));
    if (target) owner.actions.push({ button, press, target: ieee, ep: target.ep, cmd });
    toast(target ? t('Saved: {what}', { what: sel.selectedOptions[0].textContent }) : d.remote ? t('Button action removed') : t('Action removed'));
  } catch (e) {
    sel.value = prev ? `${prev.target}|${prev.ep}|${prev.cmd}` : '';
    toast(t(d.remote ? 'Could not save the button action: {err}' : 'Could not save the action: {err}', { err: e.message }), 'err');
  }
  sel.disabled = false;
  sel.focus();
}
// A button was just pressed (WebSocket): show it right away and highlight it briefly
function onButtonEvent(ev) {
  const d = (S.devices || []).find((x) => x.ieee === ev.ieee);
  if (d?.remote) d.remote.last = { button: ev.button, press: ev.press, ago_s: 0 };
  S.flash = { ieee: ev.ieee, button: ev.button };
  clearTimeout(S.flashTimer);
  S.flashTimer = setTimeout(() => { S.flash = null; redrawRemote(); }, 1600);
  redrawRemote();
}
function redrawRemote() {
  if (S.dialog === 'device') { refreshDeviceLive(); refreshRemoteActions(); } else if (!S.dialog) renderApp();
}

function lastSeen(d) {
  if (d.last_seen_s == null || d.last_seen_s < 0) return t('not seen since this boot');
  return t('seen {ago}', { ago: timeAgo(d.last_seen_s) });
}

/* ---------- Toast ---------- */
function toast(text, kind = 'ok') {
  const el = document.createElement('div');
  el.className = `toast ${kind}`;
  el.innerHTML = `${ic(kind === 'ok' ? 'circle-check' : 'circle-alert')}<div class="grow">${esc(text)}</div>
    <button class="btn btn-ghost btn-sm btn-icon" aria-label="${t('Dismiss notification')}">${ic('x')}</button>`;
  el.querySelector('button').onclick = () => el.remove();
  $('#toasts').append(el);
  if (kind === 'ok') setTimeout(() => el.remove(), 4000);
}

/* ---------- Shared components ---------- */
function passwordField({ id, label, hint = '', autocomplete = 'current-password', error = '' }) {
  return `<div class="field">
    <label class="label" for="${id}">${label}</label>
    <div class="input-wrap">
      <input class="input" id="${id}" name="${id}" type="password" autocomplete="${autocomplete}"
        ${error ? `aria-invalid="true" aria-describedby="${id}-err"` : hint ? `aria-describedby="${id}-hint"` : ''}>
      <button type="button" class="btn btn-ghost reveal" data-action="reveal" data-for="${id}" aria-label="${t('Show password')}" aria-pressed="false">${ic('eye')}</button>
    </div>
    ${error ? `<p class="error-text" id="${id}-err">${ic('circle-alert')}<span>${esc(error)}</span></p>` : hint ? `<p class="hint" id="${id}-hint">${hint}</p>` : ''}
  </div>`;
}
function setFieldError(id, msg) {
  const input = document.getElementById(id);
  if (!input) return;
  const field = input.closest('.field');
  field.querySelector('.error-text')?.remove();
  if (msg) {
    input.setAttribute('aria-invalid', 'true');
    input.setAttribute('aria-describedby', `${id}-err`);
    field.insertAdjacentHTML('beforeend', `<p class="error-text" id="${id}-err">${ic('circle-alert')}<span>${esc(msg)}</span></p>`);
  } else {
    input.removeAttribute('aria-invalid');
    const hint = field.querySelector('.hint');
    if (hint) input.setAttribute('aria-describedby', hint.id); else input.removeAttribute('aria-describedby');
  }
}
const alertBox = (kind, text) => `<div class="alert alert-${kind}" role="${kind === 'error' ? 'alert' : 'status'}">${ic(kind === 'error' ? 'circle-alert' : kind === 'warning' ? 'triangle-alert' : kind === 'success' ? 'circle-check' : 'info')}<p>${text}</p></div>`;
const spinnerLabel = (text) => `${ic('loader', 'spin')}${esc(text)}`;
function setBusy(btn, busy, busyText) {
  if (!btn) return;
  if (busy) { btn.dataset.label = btn.innerHTML; btn.innerHTML = spinnerLabel(busyText); btn.disabled = true; }
  else if (btn.dataset.label) { btn.innerHTML = btn.dataset.label; btn.disabled = false; }
}

/* ---------- WiFi picker (used by first-time setup and the change-network dialog) ---------- */
function newWifiState() { return { networks: null, scanning: false, scanError: '', selected: '', secure: true, manual: false, error: '' }; }
async function scanWifi() {
  const w = S.wifi;
  if (!w || w.scanning) return;
  w.scanning = true; w.scanError = ''; renderWifiPicker();
  try {
    const data = await api('GET', '/api/wifi/scan');
    w.networks = data.networks || [];
  } catch (e) {
    w.scanError = e.message;
  }
  w.scanning = false; renderWifiPicker();
}
function wifiPickerHtml() {
  const w = S.wifi;
  let list;
  if (w.scanning && !w.networks) {
    list = `<div class="wifi-list" aria-busy="true">${[0, 1, 2, 3].map(() => `<div class="wifi-opt"><span class="skeleton" style="width:20px;height:20px"></span><span class="skeleton" style="width:55%;height:14px"></span></div>`).join('')}</div>
      <p class="hint" role="status">${t('Searching for WiFi networks…')}</p>`;
  } else if (w.scanError) {
    list = alertBox('error', t('Could not find WiFi networks: {err} Press “Rescan” to try again.', { err: esc(w.scanError) }));
  } else if (w.networks && w.networks.length === 0) {
    list = alertBox('info', t('No WiFi networks found. Check that the router is on and near the gateway, then press “Rescan”, or enter the network name.'));
  } else if (w.networks) {
    list = `<div class="wifi-list" role="radiogroup" aria-label="${t('WiFi networks found')}">${w.networks.map((n) => {
      const sig = signal(n.rssi);
      const on = !w.manual && w.selected === n.ssid;
      return `<button type="button" class="wifi-opt" role="radio" aria-checked="${on}" data-action="pick-wifi" data-ssid="${esc(n.ssid)}" data-secure="${n.secure ? 1 : 0}">
        ${ic(sig.icon, 'icon-20')}
        <span class="grow">${esc(n.ssid)}</span>
        <span class="muted">${n.secure ? ic('lock') : ''}${sig.text}</span>
        ${ic('check', 'wifi-check')}
      </button>`;
    }).join('')}</div>`;
  } else list = '';

  const showPass = w.manual || (w.selected && w.secure);
  return `
    <div class="field">
      <div style="display:flex;align-items:center;justify-content:space-between;gap:8px">
        <span class="label" id="wifi-list-label">${t('WiFi network')}</span>
        <button type="button" class="btn btn-ghost btn-sm" data-action="scan-wifi" ${w.scanning ? 'disabled' : ''}>${w.scanning ? spinnerLabel(t('Searching…')) : `${ic('refresh')}${t('Rescan')}`}</button>
      </div>
      ${list}
      <button type="button" class="btn btn-ghost btn-sm" style="justify-self:start" data-action="manual-wifi" aria-expanded="${w.manual}">${ic('pen')}${w.manual ? t('Choose from the list') : t('Enter a hidden network')}</button>
    </div>
    ${w.manual ? `<div class="field">
      <label class="label" for="wifi-ssid">${t('Network name (SSID)')}</label>
      <input class="input" id="wifi-ssid" autocomplete="off" autocapitalize="off" spellcheck="false" value="${esc(w.selected)}" placeholder="${t('e.g. MyHome-2.4G')}">
    </div>` : ''}
    ${showPass ? passwordField({ id: 'wifi-pass', label: t('WiFi password'), autocomplete: 'off', hint: w.manual ? t('Leave empty if the network has no password.') : '' }) : ''}
    ${w.error ? alertBox('error', esc(w.error)) : ''}`;
}
function renderWifiPicker() {
  const host = $('#wifi-picker');
  if (!host || !S.wifi) return;
  const pass = $('#wifi-pass')?.value || '';
  const ssid = $('#wifi-ssid')?.value;
  if (ssid !== undefined) S.wifi.selected = ssid;
  host.innerHTML = wifiPickerHtml();
  if ($('#wifi-pass')) $('#wifi-pass').value = pass;
}
function readWifiChoice() {
  const w = S.wifi;
  const ssid = (w.manual ? ($('#wifi-ssid')?.value || '') : w.selected).trim();
  const password = $('#wifi-pass')?.value || '';
  if (!ssid) { w.error = w.manual ? t('Enter the WiFi network name.') : t('Choose a WiFi network from the list.'); renderWifiPicker(); return null; }
  if (password && password.length < 8) { w.error = t('WiFi passwords have at least 8 characters.'); renderWifiPicker(); return null; }
  w.error = '';
  return { ssid, password };
}
async function waitWifi(ssid, timeoutMs = 30000) {
  const end = Date.now() + timeoutMs;
  await new Promise((r) => setTimeout(r, 2000));
  while (Date.now() < end) {
    try {
      const st = await api('GET', '/api/status');
      S.status = st;
      if (st.wifi.ssid === ssid && st.wifi.state === 'connected') return { ok: true, wifi: st.wifi };
      if (st.wifi.ssid === ssid && st.wifi.state === 'failed') return { ok: false, error: tServer(st.wifi.error) };
    } catch { /* the gateway may be switching channels, try again */ }
    await new Promise((r) => setTimeout(r, 1500));
  }
  return { ok: false, error: t('Timed out waiting for the connection.') };
}

/* ---------- First-time setup ---------- */
function soloBrand() {
  return `<div class="brand"><span class="brand-mark">${ic('tower', 'icon-20')}</span><span>Home Gateway</span></div>`;
}
// EN / VI language switch
function langSwitch() {
  return `<div class="lang-switch" role="group" aria-label="Language / Ngôn ngữ">${Object.entries(LANGS).map(([k, l]) =>
    `<button type="button" data-action="set-lang" data-lang="${k}" lang="${k}" aria-pressed="${LANG === k}" title="${l.name}">${l.short}</button>`).join('')}</div>`;
}
// Header of the standalone pages (setup, login): brand + language switch
const soloHead = () => `<div class="solo-head">${soloBrand()}${langSwitch()}</div>`;
function stepsHtml(step) {
  const names = [t('Password'), t('WiFi network'), t('Done')];
  return `<ol class="steps" aria-label="${t('Setup steps')}">${names.map((n, i) => {
    const st = i + 1 < step ? 'done' : i + 1 === step ? 'current' : 'todo';
    return `<li data-state="${st}" ${st === 'current' ? 'aria-current="step"' : ''}>${t('Step {n}: {name}', { n: i + 1, name: n })}</li>`;
  }).join('')}</ol>`;
}
function renderSetup() {
  const st = S.setup;
  let body;
  if (st.step === 1) {
    body = `<form class="card solo-card" id="setup-pass-form" novalidate>
      <div><h1>${t('Set the admin password')}</h1><p class="lead">${t('This password is used to sign in to the gateway admin page from any device at home.')}</p></div>
      ${passwordField({ id: 'np', label: t('Password'), autocomplete: 'new-password', hint: t('At least 8 characters.') })}
      ${passwordField({ id: 'np2', label: t('Confirm password'), autocomplete: 'new-password' })}
      <div id="form-error"></div>
      <button class="btn btn-primary btn-block" type="submit">${t('Save password')}</button>
    </form>`;
  } else if (st.step === 2) {
    const cur = S.status?.wifi;
    body = `<form class="card solo-card" id="setup-wifi-form" novalidate>
      <div><h1>${t('Connect to home WiFi')}</h1><p class="lead">${t('The gateway needs to join your home WiFi so phones and computers at home can open the admin page.')}</p></div>
      ${cur?.state === 'connected' ? alertBox('success', t('The gateway is on <strong>{ssid}</strong>. You can keep this network or choose another one.', { ssid: esc(cur.ssid) })) : ''}
      <div id="wifi-picker" class="stack"></div>
      <div style="display:grid;gap:8px">
        <button class="btn btn-primary btn-block" type="submit">${t('Connect')}</button>
        ${cur?.state === 'connected' ? `<button class="btn btn-ghost btn-block" type="button" data-action="setup-keep-wifi">${t('Keep current network')}</button>` : ''}
      </div>
    </form>`;
  } else if (st.step === 3) {
    body = `<div class="card solo-card" role="status" aria-live="polite">
      <div><h1>${t('Connecting to WiFi')}</h1><p class="lead">${t('The gateway is joining <strong>{ssid}</strong>. This takes about 10–20 seconds.', { ssid: esc(st.ssid) })}</p></div>
      <p class="muted" style="display:flex;gap:8px;align-items:center">${ic('loader', 'spin')}${t('Waiting for the gateway to get an IP address…')}</p>
    </div>`;
  } else {
    const w = st.result?.wifi || S.status?.wifi || {};
    const host = w.hostname ? `http://${w.hostname}.local` : '';
    const ipUrl = w.ip ? `http://${w.ip}` : '';
    body = `<div class="card solo-card">
      <div><h1>${t('Setup complete')}</h1><p class="lead">${t('The gateway has joined <strong>{ssid}</strong>.', { ssid: esc(w.ssid) })}</p></div>
      <div class="rows card">
        ${host ? `<div class="row"><dt class="muted">${t('Address')}</dt><dd><a href="${host}">${host}</a></dd></div>` : ''}
        ${ipUrl ? `<div class="row"><dt class="muted">${t('IP address')}</dt><dd><a class="mono" href="${ipUrl}">${ipUrl}</a></dd></div>` : ''}
      </div>
      ${S.session?.ap_mode ? alertBox('info', noZigbee() ? t('Your phone is connected to the gateway’s setup WiFi. Switch your phone back to <strong>{ssid}</strong>, then open one of the addresses above. The setup WiFi turns off after 2 minutes.', { ssid: esc(w.ssid) }) : t('Your phone is connected to the gateway’s setup WiFi. Switch your phone back to <strong>{ssid}</strong>, then open one of the addresses above. The setup WiFi turns off after 2 minutes, then Zigbee starts.', { ssid: esc(w.ssid) })) : ''}
      <button class="btn btn-primary btn-block" data-action="setup-finish">${t('Open the admin page')}</button>
    </div>`;
  }
  $('#app').innerHTML = `<main class="solo">${soloHead()}${stepsHtml(st.step)}${body}</main>`;
  if (st.step === 2) {
    if (!S.wifi) { S.wifi = newWifiState(); scanWifi(); }
    renderWifiPicker();
  }
  $('#np')?.focus();
}

async function onSetupPassword(form) {
  const p1 = $('#np').value, p2 = $('#np2').value;
  setFieldError('np', ''); setFieldError('np2', '');
  if (p1.length < 8) { setFieldError('np', t('The password needs at least 8 characters.')); $('#np').focus(); return; }
  if (p1 !== p2) { setFieldError('np2', t('The two passwords do not match.')); $('#np2').focus(); return; }
  const btn = form.querySelector('[type=submit]');
  setBusy(btn, true, t('Saving…'));
  try {
    await api('POST', '/api/setup', { password: p1 });
    S.session = await api('GET', '/api/session');
    try { S.status = await api('GET', '/api/status'); } catch { /* still go to the next step */ }
    S.setup.step = 2;
    renderSetup();
  } catch (e) {
    setBusy(btn, false);
    $('#form-error').innerHTML = alertBox('error', t('Could not save the password: {err}', { err: esc(e.message) }));
  }
}
async function onSetupWifi(form) {
  const choice = readWifiChoice();
  if (!choice) return;
  const btn = form.querySelector('[type=submit]');
  setBusy(btn, true, t('Sending…'));
  try {
    await api('POST', '/api/wifi', choice);
  } catch (e) {
    setBusy(btn, false);
    S.wifi.error = t('Could not send the WiFi settings: {err}', { err: e.message });
    renderWifiPicker();
    return;
  }
  S.setup = { step: 3, ssid: choice.ssid };
  renderSetup();
  const r = await waitWifi(choice.ssid);
  if (r.ok) { S.setup = { step: 4, result: r }; S.wifi = null; renderSetup(); return; }
  S.setup = { step: 2 };
  renderSetup();
  S.wifi.selected = choice.ssid;
  S.wifi.error = t('Could not join “{ssid}”: {err}. Check the password and that the router has the 2.4 GHz band enabled, then try again.', { ssid: choice.ssid, err: r.error || t('unknown error') });
  renderWifiPicker();
}

/* ---------- Login ---------- */
function renderLogin(errorMsg = '') {
  $('#app').innerHTML = `<main class="solo">${soloHead()}
    <form class="card solo-card" id="login-form" novalidate>
      <div><h1>${t('Sign in')}</h1><p class="lead">${t('Enter the admin password you set when setting up the gateway.')}</p></div>
      ${passwordField({ id: 'lp', label: t('Password'), error: errorMsg })}
      <button class="btn btn-primary btn-block" type="submit">${t('Sign in')}</button>
      <p class="hint">${t('Forgot the password: connect the gateway to a computer over USB and type <span class="mono">web_reset</span> in the console to reset it.')}</p>
    </form></main>`;
  $('#lp').focus();
}
async function onLogin(form) {
  const pw = $('#lp').value;
  if (!pw) { setFieldError('lp', t('Enter the password to sign in.')); return; }
  const btn = form.querySelector('[type=submit]');
  setBusy(btn, true, t('Signing in…'));
  try {
    await api('POST', '/api/login', { password: pw });
    S.session = await api('GET', '/api/session');
    startApp();
  } catch (e) {
    setBusy(btn, false);
    if (e.status === 401) setFieldError('lp', t('Wrong password.'));
    else if (e.status === 429) setFieldError('lp', t('Too many wrong attempts. Try again in {n} seconds.', { n: e.data.retry_after || 30 }));
    else setFieldError('lp', e.message);
    $('#lp').select();
  }
}

/* ---------- App shell ---------- */
// Labels are translated at use: t(r.label)
/* ---------- Page tabs ---------- */
function loadTabs() {
  try { return JSON.parse(localStorage.getItem('zgw-tabs')) || {}; } catch { return {}; }
}
// The gateway runs on a chip without a Zigbee radio (ESP32, S2, S3, C3): Wi-Fi devices only
const noZigbee = () => S.status?.zigbee?.state === 'unsupported';
const noZigbeeNote = () => alertBox('info', t('This board ({chip}) has no Zigbee radio, so only Wi-Fi devices can be added. For Zigbee devices, run the gateway on an ESP32-C6 or ESP32-C5 board.', { chip: esc((S.status.system?.chip || 'ESP32').split(' ')[0]) }));
const PAGE_TABS = {
  devices: [['list', 'Devices', 'cable'], ['map', 'Signal map', 'route'], ['network', 'Zigbee network', 'tower']],
  settings: [['wifi', 'WiFi', 'wifi'], ['security', 'Security', 'shield'], ['led', 'Status light', 'lightbulb'], ['system', 'System', 'cpu']],
};
// The status light tab is left out on boards without an RGB LED (led: null)
const pageTabs = (page) => PAGE_TABS[page].filter(([id]) => id !== 'led' || S.status?.led !== null);
function curTab(page) {
  const ids = pageTabs(page).map(([id]) => id);
  return ids.includes(S.tabs[page]) ? S.tabs[page] : ids[0];
}
// Tab bar + the open tab's panel. counts: optional number shown next to a tab label
function tabbed(page, panel, counts = {}) {
  const cur = curTab(page);
  const bar = `<div class="page-tabs" role="tablist" aria-label="${t(ROUTES[page].label)}">${pageTabs(page).map(([id, label, icon]) => {
    const on = id === cur;
    return `<button type="button" class="page-tab" role="tab" id="tab-${page}-${id}" aria-selected="${on}" aria-controls="panel-${page}" tabindex="${on ? 0 : -1}"
      data-action="page-tab" data-page="${page}" data-tab="${id}">${ic(icon)}<span>${t(label)}</span>${counts[id] != null ? `<span class="tab-count num">${counts[id]}</span>` : ''}</button>`;
  }).join('')}</div>`;
  return `${bar}<div class="tab-panel" role="tabpanel" id="panel-${page}" aria-labelledby="tab-${page}-${cur}">${panel}</div>`;
}
function openTab(page, tab, focus = true) {
  S.tabs = { ...S.tabs, [page]: tab };
  try { localStorage.setItem('zgw-tabs', JSON.stringify(S.tabs)); } catch { /* private mode */ }
  renderApp();
  if (page === 'devices' && tab === 'map') loadMap();
  if (focus) document.getElementById(`tab-${page}-${tab}`)?.focus();
}
// Arrow keys move between tabs (WAI-ARIA tabs pattern, automatic activation)
document.addEventListener('keydown', (e) => {
  const tab = e.target.closest?.('.page-tab');
  if (!tab || !['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(e.key)) return;
  const all = [...tab.parentElement.querySelectorAll('.page-tab')];
  const i = all.indexOf(tab);
  const next = e.key === 'Home' ? all[0] : e.key === 'End' ? all[all.length - 1] : all[(i + (e.key === 'ArrowRight' ? 1 : all.length - 1)) % all.length];
  e.preventDefault();
  openTab(next.dataset.page, next.dataset.tab);
});
const ROUTES = {
  widgets: { label: 'Widgets', icon: 'layout-grid' },
  devices: { label: 'Devices', icon: 'cable' },
  settings: { label: 'Settings', icon: 'settings' },
};
function navLinks() {
  return Object.entries(ROUTES).map(([k, r]) =>
    `<a href="#/${k}" ${S.route === k ? 'aria-current="page"' : ''}>${ic(r.icon, 'icon-20')}<span>${t(r.label)}</span></a>`).join('');
}
function gatewayBadge() {
  if (S.rebooting) return `<span class="badge badge-warning">${t('Restarting')}</span>`;
  if (S.statusFailed) return `<span class="badge badge-error">${t('Disconnected')}</span>`;
  if (!S.status) return `<span class="badge">${t('Loading')}</span>`;
  if (S.status.zigbee?.state === 'off') return `<span class="badge badge-warning">${t('WiFi setup')}</span>`;
  if (S.status.zigbee?.state === 'error') return `<span class="badge badge-error">${t('Zigbee error')}</span>`;
  return `<span class="badge badge-success">${t('Running')}</span>`;
}
function renderApp() {
  if (S.wDrag) return; // a card is being dragged: redrawing would drop it
  const page = S.route === 'settings' ? pageSettings() : S.route === 'widgets' ? pageWidgets() : pageDevices();
  const banner = S.rebooting
    ? alertBox('warning', t('The gateway is restarting. This page reconnects automatically when it is back.'))
    : S.statusFailed ? alertBox('error', t('Lost connection to the gateway. Reconnecting…')) : '';
  $('#app').innerHTML = `<div class="shell">
    <aside class="sidebar" aria-label="${t('Navigation')}">
      ${soloBrand()}
      <nav class="nav">${navLinks()}</nav>
      <div class="sidebar-foot">${gatewayBadge()}<span class="hint">${esc(S.status?.firmware?.version || '')}</span></div>
    </aside>
    <div style="min-width:0">
      <header class="topbar">${soloBrand()}${gatewayBadge()}</header>
      ${banner ? `<div class="banner">${banner.replace('class="alert', 'class="alert banner')}</div>` : ''}
      <main class="main" id="main">${page}</main>
    </div>
    <nav class="tabbar" aria-label="${t('Navigation')}">${Object.entries(ROUTES).map(([k, r]) =>
      `<a class="tab" href="#/${k}" ${S.route === k ? 'aria-current="page"' : ''}>${ic(r.icon, 'icon-20')}<span>${t(r.label)}</span></a>`).join('')}</nav>
  </div>`;
  document.title = `${t(ROUTES[S.route].label)} – Home Gateway`;
  drawMap();
}

/* ---------- Devices page ---------- */
function pairButton(size = '') {
  const left = permitLeft();
  return left
    ? `<button class="btn btn-outline ${size}" data-action="open-pair">${ic('radar')}<span>${t('Pairing')} · <span class="num" data-countdown>${fmtClock(left)}</span></span></button>`
    : `<button class="btn btn-primary ${size}" data-action="open-pair">${ic('plus')}${t('Pair device')}</button>`;
}
function deviceSub(d) {
  if (d.interviewed) return [d.manufacturer, d.model && d.name ? d.model : ''].filter(Boolean).map(esc).join(' · ');
  return d.interview_tries >= 5 ? t('Could not read the manufacturer, the device does not respond') : t('Asking for manufacturer and model…');
}
function deviceRow(d) {
  if (d.wifi) return wifiRow(d);
  const eps = onoffEps(d);
  const status = !d.interviewed ? ` <span class="badge badge-warning">${t('Not identified')}</span>`
    : d.offline ? ` <span class="badge badge-error">${t('Offline')}</span>` : '';
  const flash = S.flash?.ieee === d.ieee;
  const nAct = ruleOwner(d)?.actions?.length || 0;
  const main = `<span class="item-icon${hazardOn(d) ? ' is-alarm' : eps.some((e) => e.on) || flash || d.alarm?.active ? ' is-on' : ''}">${ic(devIcon(d))}</span>
    <span class="grow">
      <span class="title">${esc(devName(d))}${status}</span>
      <span class="sub">${d.remote ? esc(devKind(d)) + (nAct ? ` · ${tn(nAct, '{n} action', '{n} actions')}` : '') : d.alarm ? esc(devKind(d)) + (nAct ? ` · ${tn(nAct, '{n} action', '{n} actions')}` : '') : d.cover ? esc(devKind(d)) : deviceSub(d)}</span>
      <span class="sub">${d.remote ? `<span class="${flash ? 'text-primary' : ''}">${lastPress(d)}</span>` : d.alarm ? alarmWhen(d) : sensorNow(d)?.old ? t('from before the restart') : lastSeen(d)}${batteryPct(d) != null ? ` · <span class="${lowBattery(d) ? 'text-warning' : ''}">${t('battery {n}%', { n: nf0.format(batteryPct(d)) })}</span>` : d.alarm?.battery_low ? ` · <span class="text-warning">${t('battery low')}</span>` : ''}</span>
    </span>
    ${readingRow(d)}${powerReading(d)}${alarmBadge(d)}
    ${signalBadge(d.lqi)}`;
  if (d.cover && !eps.length) {
    return `<div class="list-item dev-row cover-row">
    <button class="list-btn dev-open" data-action="open-device" data-ieee="${esc(d.ieee)}">${main}</button>
    <div class="dev-switches" role="group" aria-label="${t('Control {name}', { name: esc(devName(d)) })}">${coverBtns(d)}</div>
  </div>`;
  }
  if (!eps.length) {
    return `<button class="list-item list-btn" data-action="open-device" data-ieee="${esc(d.ieee)}">${main}${ic('chevron-right', 'muted chev')}</button>`;
  }
  // Has on/off buttons: the switches sit outside the click area that opens details (no button inside a button)
  const multi = eps.length > 1;
  return `<div class="list-item dev-row${multi ? ' multi' : ''}">
    <button class="list-btn dev-open" data-action="open-device" data-ieee="${esc(d.ieee)}">${main}</button>
    <div class="dev-switches" role="group" aria-label="${t('On/off {name}', { name: esc(devName(d)) })}">${eps.map((e) => switchBtn(d, e, multi)).join('')}</div>
  </div>`;
}
function wifiRow(d) {
  const eps = onoffEps(d);
  const status = d.offline ? ` <span class="badge badge-error">${t('Offline')}</span>` : '';
  const on = eps.some((e) => e.on) || wifiInputs(d).some((e) => e.active);
  const main = `<span class="item-icon${hazardOn(d) ? ' is-alarm' : on ? ' is-on' : ''}">${ic('wifi')}</span>
    <span class="grow">
      <span class="title">${esc(devName(d))}${status}</span>
      <span class="sub">${esc(wifiKind(d))}${d.name && d.model ? ` · ${esc(d.model)}` : ''}</span>
      <span class="sub">${lastSeen(d)}${d.wifi.ip ? ` · <span class="num">${esc(d.wifi.ip)}</span>` : ''}</span>
    </span>
    <span class="wifi-extra">${wifiSensors(d).map(wifiReading).join('')}${wifiInputs(d).map(wifiAlarmBadge).join('')}</span>`;
  if (!eps.length) return `<button class="list-item list-btn" data-action="open-device" data-ieee="${esc(d.ieee)}">${main}${ic('chevron-right', 'muted chev')}</button>`;
  const multi = eps.length > 1;
  return `<div class="list-item dev-row${multi ? ' multi' : ''}">
    <button class="list-btn dev-open" data-action="open-device" data-ieee="${esc(d.ieee)}">${main}</button>
    <div class="dev-switches" role="group" aria-label="${t('On/off {name}', { name: esc(devName(d)) })}">${eps.map((e) => switchBtn(d, e, multi)).join('')}</div>
  </div>`;
}
const wpairLeft = () => Math.max(0, Math.ceil((S.wpairUntil - Date.now()) / 1000));
function wpairButton() {
  const left = wpairLeft();
  return `<button class="btn ${noZigbee() ? 'btn-primary' : 'btn-outline'}" data-action="open-wpair">${ic('wifi')}${left ? `<span>${t('Looking')} · <span class="num" data-wcountdown>${fmtClock(left)}</span></span>` : t('Add Wi-Fi device')}</button>`;
}
// One card per connection type; a type with no devices is left out
function deviceGroup(id, title, devs) {
  if (!devs.length) return '';
  return `<section class="card" aria-labelledby="dev-title-${id}">
      <div class="group-head"><div class="grow"><h2 class="group-title" id="dev-title-${id}">${t(title)}</h2>
      <p class="group-desc">${tn(devs.length, '{n} device', '{n} devices')}</p></div></div>
      <div class="list">${devs.map(deviceRow).join('')}</div>
    </section>`;
}
function pageDevices() {
  const z = S.status?.zigbee;
  const headText = `<div><h1>${t('Devices')}</h1><p>${t(S.devices?.length ? 'Click a device to name it and see technical details' : noZigbee() ? 'Wi-Fi devices paired with the gateway' : 'Zigbee and Wi-Fi devices paired with the gateway')}</p></div>`;
  const head = `<div class="page-head">${headText}${z?.state === 'running' ? `<div class="head-btns">${wpairButton()}${pairButton()}</div>` : noZigbee() ? `<div class="head-btns">${wpairButton()}</div>` : ''}</div>`;
  if (z?.state === 'off') return head + alertBox('info', zbOffMsg());
  const zbNote = noZigbee() ? noZigbeeNote() : z && z.state !== 'running' ? alertBox(z.state === 'error' ? 'error' : 'info', z.state === 'error'
    ? t('Zigbee failed to start. Try restarting the gateway from Settings.') : t('Zigbee is starting, wait a few seconds…')) : '';
  if (S.devicesError && !S.devices) return head + `<div class="stack">${alertBox('error', t('Could not load the device list: {err}', { err: esc(S.devicesError) }))}<div><button class="btn btn-outline" data-action="reload-devices">${ic('refresh')}${t('Reload')}</button></div></div>`;
  if (!S.status || !S.devices) return head + zbNote + `<div class="card" aria-busy="true">${[0, 1, 2].map(() => `<div class="list-item"><span class="skeleton" style="width:36px;height:36px;border-radius:50%"></span><div class="grow" style="display:grid;gap:6px"><span class="skeleton" style="width:40%;height:14px"></span><span class="skeleton" style="width:25%;height:12px"></span></div></div>`).join('')}</div>`;
  const devs = S.devices;
  if (!devs.length) {
    // Empty: only one pair button (inside the empty state), unless pairing is open
    const empty = `<div class="empty">
      <div class="empty-icon">${ic('radar', 'icon-24')}</div>
      <h2>${t('No devices yet')}</h2>
      <p>${noZigbee() ? t('Press “Add Wi-Fi device”, then power on the board. Devices that join will appear here.') : t('Press “Pair device”, then reset the Zigbee device into pairing mode (usually hold the button for 5 seconds until the light blinks fast). Devices that join will appear here.')}</p>
      <div class="head-btns">${wpairButton()}${noZigbee() ? '' : pairButton()}</div>
    </div>`;
    return (permitLeft() ? head : `<div class="page-head">${headText}</div>`) + zbNote + devicesTabs(z, empty, 0);
  }
  const weak = devs.filter((d) => d.lqi != null && d.lqi < 60).length;
  const sorted = [...devs].sort((a, b) => devName(a).localeCompare(devName(b), LOCALE()));
  const alarms = sorted.filter(hazardOn).map((d) => alertBox('error', t('<strong>{name}: {state}.</strong> Check it right away.', { name: esc(devName(d)), state: hazardText(d) }))).join('');
  const list = `${weak ? alertBox('warning', tn(weak, '{n} device has a weak signal and may miss commands. The Signal map tab shows how it connects; usually adding one Zigbee plug in between is enough.', '{n} devices have a weak signal and may miss commands. The Signal map tab shows how they connect; usually adding one Zigbee plug in between is enough.')) : ''}
    ${deviceGroup('zigbee', 'Zigbee devices', sorted.filter((d) => !d.wifi))}
    ${deviceGroup('wifi', 'Wi-Fi devices', sorted.filter((d) => d.wifi))}`;
  return head + alarms + zbNote + devicesTabs(z, list, devs.length);
}
// Devices page: device list, signal map and network details each on their own tab (only once Zigbee runs)
function devicesTabs(z, list, n) {
  if (z?.state !== 'running') return list;
  const tab = curTab('devices');
  return tabbed('devices', tab === 'map' ? mapSection() : tab === 'network' ? channelSection(z) + netDetailSection(z) : list, { list: n });
}

/* ---------- Widgets page: each device's functions as controls, one group per device ---------- */
// Bit of each widget in the device's `hidden` mask, stored by the gateway (on/off endpoints use bits 0–7 by position)
const WIDGET_BITS = { cover: 8, alarm: 9, climate: 10, power: 11, remote: 12 };
function deviceWidgets(d) {
  // Wi-Fi board: one widget per endpoint, bit = its position on the board
  if (d.wifi) {
    return (d.wifi.eps || []).slice(0, 16).map((x, i) => {
      if (x.kind === 'switch') {
        const e = (d.endpoints || []).find((y) => y.ep === x.ep);
        return e && { kind: 'onoff', bit: i, e, icon: 'power', label: epLabel(d, e) };
      }
      if (x.kind === 'climate') return { kind: 'wclimate', bit: i, x, icon: 'thermometer', label: wifiEpLabel(d, x) };
      if (x.kind === 'dust') return { kind: 'wdust', bit: i, x, icon: 'wind', label: wifiEpLabel(d, x) };
      if (x.kind === 'ir') return { kind: 'wir', bit: i, x, icon: 'circle-dot', label: wifiEpLabel(d, x) };
      if (x.kind === 'fan') return { kind: 'wfan', bit: i, x, icon: 'wind', label: wifiEpLabel(d, x) };
      return ALARM[x.kind] && { kind: 'walarm', bit: i, x, icon: ALARM[x.kind][0], label: wifiEpLabel(d, x) };
    }).filter(Boolean);
  }
  const list = onoffEps(d).slice(0, 8).map((e, i) => ({ kind: 'onoff', bit: i, e, icon: 'power', label: epLabel(d, e) }));
  if (d.cover) list.push({ kind: 'cover', icon: 'blinds', label: t('Roller shutter') });
  if (d.alarm) list.push({ kind: 'alarm', icon: alarmInfo(d)[0], label: t(alarmInfo(d)[1]) });
  if (isClimate(d) || d.sensor?.temperature != null || d.sensor?.humidity != null) list.push({ kind: 'climate', icon: 'thermometer', label: t('Temperature and humidity') });
  if (d.power || hasMeter(d)) list.push({ kind: 'power', icon: 'zap', label: t('Power') });
  // Wireless switch: one tile per button once its buttons are known (bits 0–7, it has no on/off endpoints)
  if (d.remote?.buttons && !onoffEps(d).length) {
    for (let b = 1; b <= Math.min(d.remote.buttons, 8); b++) list.push({ kind: 'press', bit: b - 1, button: b, icon: 'circle-dot', label: t('Button {n}', { n: b }) });
  } else if (d.remote) list.push({ kind: 'remote', icon: 'circle-dot', label: t('Last press') });
  return list.map((w) => ({ ...w, bit: w.bit ?? WIDGET_BITS[w.kind] }));
}
const widgetHidden = (d, w) => ((d.hidden || 0) >> w.bit) & 1;
// One row of a device card: what the function is on the left, its value or control on the right
function wrow(lead, title, sub, right = '', cls = '') {
  return `<div class="wrow ${cls}">${lead}<span class="grow"><span class="title">${title}</span>${sub ? `<span class="sub">${sub}</span>` : ''}</span>${right}</div>`;
}
const wicon = (icon, state = '') => `<span class="item-icon ${state}">${ic(icon)}</span>`;
function widgetHtml(d, w) {
  const single = deviceWidgets(d).filter((x) => !widgetHidden(d, x)).length === 1;
  if (w.kind === 'onoff') {
    const e = w.e, busy = S.pending.has(`${d.ieee}/${e.ep}`);
    const st = e.on == null ? t('Unknown') : e.on ? t('On') : t('Off');
    // A plug alone in its card: the state is the title; a multi-gang switch: the button name is
    const multi = onoffEps(d).length > 1;
    return `<button type="button" class="wrow wrow-btn w-toggle" role="switch" aria-checked="${e.on === true}" ${e.on == null ? 'data-unknown' : ''}
      ${busy ? 'aria-busy="true" disabled' : ''} data-action="toggle-onoff" data-ieee="${esc(d.ieee)}" data-ep="${e.ep}"
      aria-label="${esc(w.label)} – ${esc(devName(d))}${e.on == null ? t(', state unknown') : ''}">
      ${wicon('power', e.on ? 'is-on' : '')}<span class="grow"><span class="title">${multi ? esc(w.label) : st}</span>${multi ? `<span class="sub">${st}</span>` : ''}</span>
      <span class="switch" aria-hidden="true"><span class="switch-thumb"></span></span></button>`;
  }
  if (w.kind === 'walarm') {
    const x = w.x, haz = x.hazard && x.active;
    return wrow(wicon(w.icon, haz ? 'is-alarm' : x.active ? 'is-on' : ''), `<span class="${haz ? 'text-destructive' : ''}">${wifiAlarmText(x)}</span>`,
      single ? '' : esc(w.label), '', haz ? 'is-alarm' : '');
  }
  if (w.kind === 'wclimate') {
    const x = w.x, has = x.temperature != null || x.humidity != null;
    return wrow(wicon('thermometer'), esc(w.label), has ? '' : t('No readings yet'),
      has ? `<span class="w-reading">${x.temperature != null ? `<span class="w-big num">${nf1.format(x.temperature)}°</span>` : ''}${x.humidity != null ? `<span class="w-small num">${ic('droplet')}${nf0.format(x.humidity)}%</span>` : ''}</span>` : '');
  }
  if (w.kind === 'wir') return wrow(wicon('circle-dot'), esc(w.label), t('Daikin air purifier, sends only'), irBar(d, w.x), 'has-bar');
  if (w.kind === 'wfan') return wrow(wicon('wind', w.x.on ? 'is-on' : ''), esc(w.label), fanText(w.x), fanBar(d, w.x), 'has-bar');
  if (w.kind === 'wdust') {
    const v = w.x.pm25;
    return wrow(wicon('wind'), esc(w.label), v == null ? t('No readings yet') : pmLevelHtml(v) + pmMore(w.x),
      (v == null ? '' : `<span class="w-reading"><span class="w-big num">${nf0.format(v)}</span><span class="w-small">µg/m³</span></span>`) + measureBar(d, w.x), w.x.measure ? 'has-bar' : '');
  }
  if (w.kind === 'cover') {
    return wrow(wicon('blinds'), single ? t('Roller shutter') : esc(w.label), '',
      `<span class="w-btns" role="group" aria-label="${t('Control {name}', { name: esc(devName(d)) })}">${coverBtns(d)}</span>`);
  }
  if (w.kind === 'alarm') {
    const a = d.alarm, haz = hazardOn(d);
    return wrow(wicon(w.icon, haz ? 'is-alarm' : a.active ? 'is-on' : ''), `<span class="${haz ? 'text-destructive' : ''}">${alarmText(d)}</span>`,
      a.changed_s >= 0 ? t('changed {ago}', { ago: timeAgo(a.changed_s) }) : alarmBefore(d), '', haz ? 'is-alarm' : '');
  }
  if (w.kind === 'climate') {
    const v = sensorNow(d) || {};
    const has = v.temperature != null || v.humidity != null;
    return wrow(wicon('thermometer'), t('Temperature and humidity'), v.old ? t('from before the restart') : has && v.updated_s >= 0 ? timeAgo(v.updated_s) : t('No readings yet'),
      has ? `<span class="w-reading${v.old ? ' is-old' : ''}">${v.temperature != null ? `<span class="w-big num">${nf1.format(v.temperature)}°</span>` : ''}${v.humidity != null ? `<span class="w-small num">${ic('droplet')}${nf0.format(v.humidity)}%</span>` : ''}</span>` : '');
  }
  if (w.kind === 'power') {
    const p = d.power;
    return wrow(wicon('zap', p?.power > 0 ? 'is-on' : ''), t('Power'), p?.energy != null ? `${t('Consumed')} <span class="num">${nf2.format(p.energy)} kWh</span>` : t('No readings yet'),
      p?.power != null ? `<span class="w-reading"><span class="w-big num">${fmtW(p.power)}</span></span>` : '');
  }
  if (w.kind === 'press') {
    const r = d.remote, b = w.button, act = pressAction(d, b);
    const flash = S.flash?.ieee === d.ieee && S.flash.button === b;
    const lead = `<span class="btn-num num${flash ? ' is-flash' : ''}" aria-hidden="true">${b}</span>`;
    const last = r.last?.button === b ? `${t(PRESS_DONE[r.last.press] || r.last.press)}, ${timeAgo(r.last.ago_s)}` : '';
    if (!act) {
      const stale = (r.actions || []).some((x) => x.button === b && x.press === 'single');
      return wrow(lead, `<span class="muted">${stale ? t('Device no longer available') : t('No action yet')}</span>`, last || t('Choose what it does in the device details'));
    }
    const busy = S.pending.has(act.cover ? `${act.target}/cover` : `${act.target}/${act.ep}`);
    return `<button type="button" class="wrow wrow-btn w-press${flash ? ' flash' : ''}" data-action="remote-press" data-ieee="${esc(d.ieee)}" data-button="${b}"
      aria-label="${esc(w.label)} – ${esc(devName(d))}: ${esc(act.text)}" ${busy ? 'aria-busy="true" disabled' : ''}>
      ${lead}<span class="grow"><span class="title">${esc(act.text)}</span>${last ? `<span class="sub">${last}</span>` : ''}</span>
      <span class="w-go">${t('Press')}</span></button>`;
  }
  const l = d.remote.last, flash = S.flash?.ieee === d.ieee;
  return wrow(wicon('circle-dot', flash ? 'is-on' : ''), l ? esc(pressText(l)) : t('No press yet'), l ? timeAgo(l.ago_s) : t('Press a button on the switch to see it here'));
}
function widgetGroup(d) {
  const shown = deviceWidgets(d).filter((w) => !widgetHidden(d, w));
  if (!shown.length) return '';
  const bat = batteryPct(d) != null ? ` · <span class="${lowBattery(d) ? 'text-warning' : ''}">${t('battery {n}%', { n: nf0.format(batteryPct(d)) })}</span>`
    : d.alarm?.battery_low ? ` · <span class="text-warning">${t('battery low')}</span>` : '';
  const status = !d.interviewed ? ` <span class="badge badge-warning">${t('Not identified')}</span>` : d.offline ? ` <span class="badge badge-error">${t('Offline')}</span>` : '';
  const on = onoffEps(d).some((e) => e.on) || wifiSensors(d).some((e) => e.on) || d.alarm?.active || wifiInputs(d).some((e) => e.active);
  return `<section class="card wgroup${d.offline ? ' is-offline' : ''}${hazardOn(d) ? ' is-alarm' : ''}" aria-label="${esc(devName(d))}">
    <button class="list-btn wgroup-head" data-action="open-device" data-ieee="${esc(d.ieee)}" aria-label="${t('Details of {name}', { name: esc(devName(d)) })}">
      <span class="grow"><span class="title">${esc(devName(d))}${status}</span><span class="sub">${lastSeen(d)}${bat}</span></span>${ic('chevron-right', 'muted chev')}
    </button>
    <div class="wrows">${shown.map((w) => widgetHtml(d, w)).join('')}</div>
  </section>`;
}
// Order of the device groups: the one being arranged, else the saved places, then the rest by name
function widgetDevices() {
  const byName = (a, b) => devName(a).localeCompare(devName(b), LOCALE());
  const devs = (S.devices || []).filter((d) => deviceWidgets(d).length);
  const rank = S.wOrder ? (d) => { const i = S.wOrder.indexOf(d.ieee); return i < 0 ? Infinity : i; } : (d) => d.position ?? Infinity;
  return devs.sort((a, b) => rank(a) - rank(b) || byName(a, b));
}
function arrangeHtml(devs) {
  const n = devs.length;
  return `<p class="hint">${t('Drag a card, or use the arrows, to change where it shows. The order saves on its own.')}</p>
    <ol class="card list wsort" aria-label="${t('Order of the widgets')}">${devs.map((d, i) => {
      const nShown = deviceWidgets(d).filter((w) => !widgetHidden(d, w)).length;
      const mv = (dir, icon, label, off) => `<button type="button" class="btn btn-ghost btn-icon" data-action="w-move" data-ieee="${esc(d.ieee)}" data-dir="${dir}"
        aria-label="${t(label, { name: esc(devName(d)) })}"${off ? ' disabled' : ''}>${ic(icon)}</button>`;
      return `<li class="list-item wsort-item${S.wDrag === d.ieee ? ' is-dragging' : ''}" draggable="true" data-ieee="${esc(d.ieee)}">
        <span class="wsort-grip muted" aria-hidden="true">${ic('grip-vertical')}</span>
        <span class="num wsort-num muted" aria-hidden="true">${i + 1}</span>
        <span class="item-icon">${ic(devIcon(d))}</span>
        <span class="grow"><span class="title">${esc(devName(d))}</span>
          <span class="sub">${nShown ? tn(nShown, '{n} widget', '{n} widgets') : t('All widgets hidden')}</span></span>
        ${mv(-1, 'chevron-up', 'Move {name} up', i === 0)}${mv(1, 'chevron-down', 'Move {name} down', i === n - 1)}
      </li>`;
    }).join('')}</ol>`;
}
function moveWidgetGroup(ieee, to) {
  const order = widgetDevices().map((d) => d.ieee);
  const from = order.indexOf(ieee);
  if (from < 0 || to < 0 || to >= order.length || to === from) return false;
  order.splice(to, 0, ...order.splice(from, 1));
  S.wOrder = order;
  clearTimeout(S.wOrderTimer);
  S.wOrderTimer = setTimeout(saveWidgetOrder, 600);
  renderApp();
  return true;
}
async function saveWidgetOrder() {
  const order = S.wOrder;
  S.wOrderTimer = null;
  if (!order) return;
  try {
    await api('POST', '/api/devices/widgets', { order });
    for (const d of S.devices || []) { const i = order.indexOf(d.ieee); d.position = i < 0 ? null : i; }
  } catch (e) {
    toast(t('Could not save the order: {err}', { err: e.message }), 'err');
  }
  if (S.wOrder === order && !S.arrange) { S.wOrder = null; renderApp(); }
}
function setArrange(on) {
  S.arrange = on;
  if (on) S.wOrder = widgetDevices().map((d) => d.ieee);
  else if (S.wOrderTimer) { clearTimeout(S.wOrderTimer); S.wOrderTimer = null; saveWidgetOrder(); }
  else S.wOrder = null;
  renderApp();
  $(`[data-action="${on ? 'arrange-done' : 'arrange'}"]`)?.focus();
}
// Drag to reorder (mouse); touch screens use the arrows
document.addEventListener('dragstart', (e) => {
  const li = e.target.closest?.('.wsort-item');
  if (!li) return;
  S.wDrag = li.dataset.ieee;
  e.dataTransfer.effectAllowed = 'move';
  e.dataTransfer.setData('text/plain', li.dataset.ieee);
  requestAnimationFrame(() => li.classList.add('is-dragging'));
});
document.addEventListener('dragover', (e) => {
  const li = S.wDrag && e.target.closest?.('.wsort-item');
  if (!li) return;
  e.preventDefault();
  if (li.dataset.ieee === S.wDrag) return;
  const r = li.getBoundingClientRect();
  const drag = document.querySelector('.wsort-item.is-dragging');
  if (drag) li.parentNode.insertBefore(drag, e.clientY > r.top + r.height / 2 ? li.nextSibling : li);
});
document.addEventListener('drop', (e) => { if (S.wDrag && e.target.closest?.('.wsort')) e.preventDefault(); });
document.addEventListener('dragend', () => {
  if (!S.wDrag) return;
  const ieee = S.wDrag;
  S.wDrag = null;
  const idx = [...document.querySelectorAll('.wsort-item')].findIndex((x) => x.dataset.ieee === ieee);
  if (!moveWidgetGroup(ieee, idx)) renderApp();
});
function pageWidgets() {
  const z = S.status?.zigbee;
  const tools = S.devices?.length && widgetDevices().length
    ? S.arrange ? `<button class="btn btn-primary" data-action="arrange-done">${ic('check')}${t('Done')}</button>`
      : `<button class="btn btn-outline" data-action="arrange">${ic('arrow-up-down')}${t('Arrange')}</button>` : '';
  const head = `<div class="page-head"><div><h1>${t('Widgets')}</h1><p>${t('Control and check every device in one place')}</p></div>${tools}</div>`;
  if (z?.state === 'off') return head + alertBox('info', zbOffMsg());
  const zbNote = z && z.state !== 'running' && !noZigbee() ? alertBox(z.state === 'error' ? 'error' : 'info', z.state === 'error'
    ? t('Zigbee failed to start. Try restarting the gateway from Settings.') : t('Zigbee is starting, wait a few seconds…')) : '';
  if (S.devicesError && !S.devices) return head + `<div class="stack">${alertBox('error', t('Could not load the device list: {err}', { err: esc(S.devicesError) }))}<div><button class="btn btn-outline" data-action="reload-devices">${ic('refresh')}${t('Reload')}</button></div></div>`;
  if (!S.status || !S.devices) return head + zbNote + `<div class="card" aria-busy="true">${[0, 1, 2].map(() => `<div class="list-item"><span class="skeleton" style="width:36px;height:36px;border-radius:50%"></span><div class="grow" style="display:grid;gap:6px"><span class="skeleton" style="width:40%;height:14px"></span><span class="skeleton" style="width:25%;height:12px"></span></div></div>`).join('')}</div>`;
  if (S.arrange && widgetDevices().length) return head + arrangeHtml(widgetDevices());
  const sorted = widgetDevices();
  const groups = sorted.map(widgetGroup).filter(Boolean);
  const nHidden = sorted.reduce((n, d) => n + deviceWidgets(d).filter((w) => widgetHidden(d, w)).length, 0);
  const alarms = sorted.filter(hazardOn).map((d) => alertBox('error', t('<strong>{name}: {state}.</strong> Check it right away.', { name: esc(devName(d)), state: hazardText(d) }))).join('');
  if (!groups.length) {
    const none = !S.devices.length;
    return head + zbNote + `<div class="empty">
      <div class="empty-icon">${ic('layout-grid', 'icon-24')}</div>
      <h2>${none ? t('No devices yet') : nHidden ? t('All widgets are hidden') : t('No widgets yet')}</h2>
      <p>${none ? noZigbee() ? t('Add a Wi-Fi device on the Devices page; its switches and readings show up here.') : t('Pair a Zigbee or Wi-Fi device on the Devices page; its switches and readings show up here.')
        : nHidden ? t('Open a device on the Devices page and turn its widgets back on.')
        : t('Switches, shutters, sensors and plugs show up here once the gateway knows what they do.')}</p>
      <a class="btn btn-primary" href="#/devices">${ic('cable')}${t('Go to Devices')}</a>
    </div>`;
  }
  return head + alarms + zbNote + `<div class="wgrid">${groups.join('')}</div>
    ${nHidden ? `<p class="hint">${tn(nHidden, '{n} widget is hidden. Open its device to show it again.', '{n} widgets are hidden. Open their device to show them again.')}</p>` : ''}`;
}
// Device dialog: which of its widgets show on the Widgets page
function widgetVisHtml(d) {
  const list = deviceWidgets(d);
  if (!list.length) return '';
  const busy = S.widgetSaving === d.ieee;
  return `<span class="section-label">${t('Widgets')}</span>
    <div class="card list">${list.map((w) => {
      const on = !widgetHidden(d, w);
      return `<div class="list-item"><span class="item-icon">${ic(w.icon)}</span><span class="grow"><span class="title">${esc(w.label)}</span>
        <span class="sub">${on ? t('Shown on the Widgets page') : t('Hidden')}</span></span>
        <button type="button" class="switch-item bare" role="switch" aria-checked="${on}" data-action="widget-vis" data-bit="${w.bit}"
          aria-label="${t('Show {what} on the Widgets page', { what: esc(w.label) })}" ${busy ? 'aria-busy="true" disabled' : ''}>
          <span class="switch" aria-hidden="true"><span class="switch-thumb"></span></span></button></div>`;
    }).join('')}</div>`;
}
function refreshWidgetVis(focusBit) {
  const box = $('#dev-widgets');
  const d = (S.devices || []).find((x) => x.ieee === S.dialogArg);
  if (!box || !d) return;
  box.innerHTML = widgetVisHtml(d);
  if (focusBit != null) box.querySelector(`[data-bit="${focusBit}"]`)?.focus();
}
async function toggleWidget(bit) {
  const d = (S.devices || []).find((x) => x.ieee === S.dialogArg);
  if (!d || S.widgetSaving) return;
  const prev = d.hidden || 0, next = prev ^ (1 << bit);
  d.hidden = next;
  S.widgetSaving = d.ieee;
  refreshWidgetVis(bit);
  try {
    await api('POST', '/api/devices/widgets', { ieee: d.ieee, hidden: next });
  } catch (e) {
    d.hidden = prev;
    toast(t('Could not save: {err}', { err: e.message }), 'err');
  }
  S.widgetSaving = null;
  refreshWidgetVis(bit);
}

const zbOffMsg = () => t('Zigbee is paused because the gateway is broadcasting its setup WiFi (both share the antenna). Zigbee starts about 2 minutes after the gateway joins your home WiFi.');

/* ---------- Zigbee network (tab of the Devices page) ---------- */
function netDetailSection(z) {
  return `<section class="card" aria-labelledby="net-detail">
      <div class="group-head"><div class="group-icon">${ic('tower', 'icon-20')}</div>
        <div class="grow"><h2 class="group-title" id="net-detail">${t('Zigbee network')}</h2><p class="group-desc">${t('Private network formed by the gateway; all paired devices join it')}</p></div></div>
      <dl class="rows" style="margin:0">
        <div class="row"><dt>${t('Role')}</dt><dd>${t('Coordinator (network center)')}</dd></div>
        <div class="row"><dt>${t('Channel')}</dt><dd class="num">${z.channel}</dd></div>
        <div class="row"><dt>PAN ID</dt><dd><span class="chip-mono">${hex4(z.pan_id)}</span></dd></div>
        <div class="row"><dt>Extended PAN ID</dt><dd><span class="chip-mono">${esc(z.ext_pan_id)}</span></dd></div>
        <div class="row"><dt>${t('Gateway address')}</dt><dd><span class="chip-mono">${hex4(z.short_addr)}</span></dd></div>
        <div class="row"><dt>${t('Device count')}</dt><dd class="num">${S.devices ? zbDevs().length : '—'}</dd></div>
      </dl>
    </section>`;
}

/* ---------- Radio channel ---------- */
// WiFi power the gateway hears on a Zigbee channel, as a label
function wifiLoad(dbm) {
  if (dbm == null || dbm < -85) return { cls: 'badge-success', text: t('Quiet') };
  if (dbm < -70) return { cls: 'badge-warning', text: t('Some WiFi') };
  return { cls: 'badge-error', text: t('Busy with WiFi') };
}
const MOVE_ACTIVE = ['notify', 'moving', 'verify'];
const MOVE_DEV = {
  waiting: ['', 'Waiting for it to wake up'], told: ['badge-success', 'Told to switch'],
  ignored: ['badge-error', 'Does not switch on request'], back: ['badge-success', 'Back on the new channel'],
  missing: ['badge-error', 'Did not come back'],
};
function moveDevRows(m) {
  return m.devices.map((x) => {
    const d = (S.devices || []).find((y) => y.ieee === x.ieee);
    const [cls, label] = x.state === 'waiting' && m.phase === 'verify' ? ['', 'Not back yet'] : MOVE_DEV[x.state] || ['', x.state];
    return `<div class="row"><dt>${esc(d ? devName(d) : x.ieee)}</dt><dd><span class="badge ${cls}">${t(label)}</span></dd></div>`;
  }).join('');
}
function moveProgress(m) {
  const head = {
    notify: t('Telling each battery device to switch to channel {ch}', { ch: m.to }),
    moving: t('Moving the network to channel {ch}…', { ch: m.to }),
    verify: t('The network is on channel {ch}. Waiting for battery devices to check in.', { ch: m.to }),
  }[m.phase];
  const canCancel = m.phase === 'notify' && m.devices.every((x) => x.state === 'waiting');
  const canBack = m.phase === 'verify' && !m.devices.some((x) => x.state === 'back');
  const confirm = m.move_in_s != null
    ? t('Every battery device was told. The network moves in {n} min unless one of them still answers on channel {ch}; press a button now to check.', { n: Math.max(1, Math.ceil(m.move_in_s / 60)), ch: m.from })
    : '';
  return `<div class="move-box">
      <p class="move-head">${ic('loader', 'spin')}<span>${head}</span></p>
      ${m.devices.length ? `<dl class="rows" style="margin:0">${moveDevRows(m)}</dl>` : ''}
      ${confirm ? `<p>${confirm}</p>` : ''}
      ${m.phase !== 'moving' && !m.repair ? `<p class="hint">${t('A battery device only listens right after it sends a reading. Press its button briefly (do not hold it) to wake it now; otherwise it can take up to 2 hours.')}</p>` : ''}
      ${m.phase === 'verify' && m.repair ? `<p>${t('Pairing is open on channel {ch}: hold the button of each battery device for about 5 seconds to pair it again. Names are kept.', { ch: m.to })}</p>` : ''}
      ${m.phase === 'notify' ? `<div class="move-now"><p class="hint">${t('Some battery devices (for example Tuya TS0201 sensors) ignore the request. To move now instead, pair them again afterwards: pairing opens on the new channel.')}</p>
        <button class="btn btn-outline btn-sm" data-action="move-now">${t('Move now, pair again')}</button></div>` : ''}
      ${canCancel ? `<div><button class="btn btn-outline btn-sm" data-action="cancel-move">${t('Stop the move')}</button></div>` : ''}
      ${canBack ? `<div><button class="btn btn-outline btn-sm" data-action="move-back">${t('Go back to channel {ch}', { ch: m.from })}</button></div>` : ''}
    </div>`;
}
function moveResult(m) {
  if (m.phase === 'done' && !m.note) return alertBox('success', t('Moved to channel {ch}. Every battery device is back.', { ch: m.to }));
  const kind = m.phase === 'cancelled' ? 'info' : 'warning';
  const missing = m.phase === 'done' && m.devices.some((x) => x.state === 'missing');
  return alertBox(kind, esc(tServer(m.note))) + (missing ? `<dl class="rows" style="margin:0">${moveDevRows(m)}</dl>` : '');
}
const TX_POWERS = [20, 14, 8, 2];
function powerRow(z) {
  const cur = z.tx_power_dbm;
  if (cur == null) return '';
  const list = TX_POWERS.includes(cur) ? TX_POWERS : [...TX_POWERS, cur].sort((a, b) => b - a);
  return `<div class="row"><dt>${t('Transmit power')}</dt><dd><div class="seg" role="group" aria-label="${t('Transmit power')}">${list.map((p) =>
    `<button type="button" data-action="tx-power" data-dbm="${p}" aria-pressed="${p === cur}">${p} dBm</button>`).join('')}</div>
    <span class="hint led-hint">${t('Lower it if far devices keep trying to reach the gateway directly instead of going through a nearby repeater.')}</span></dd></div>`;
}
async function setTxPower(dbm) {
  const z = S.status.zigbee, prev = z.tx_power_dbm;
  if (prev === dbm) return;
  const show = (p) => {
    if (S.status?.zigbee) S.status.zigbee.tx_power_dbm = p;
    renderApp();
    $(`[data-action="tx-power"][data-dbm="${p}"]`)?.focus();
  };
  show(dbm);
  try {
    show((await api('POST', '/api/zigbee/power', { dbm })).tx_power_dbm ?? dbm);
  } catch (e) {
    show(prev);
    toast(t('Could not change the transmit power: {err}', { err: e.message }), 'err');
  }
}
function channelSection(z) {
  const c = z.channel_check, m = z.channel_move;
  const active = m && MOVE_ACTIVE.includes(m.phase);
  const rows = (c?.wifi_dbm || []).map(({ channel, dbm }) => {
    const l = wifiLoad(dbm);
    const cur = channel === z.channel ? `<span class="badge">${t('In use')}</span>` : '';
    return `<div class="row"><dt>${t('Channel {ch}', { ch: channel })}${cur}</dt><dd><span class="badge ${l.cls}">${l.text}</span><span class="muted num">${dbm == null ? t('no WiFi heard') : `${Math.round(dbm)} dBm`}</span></dd></div>`;
  }).join('');
  const better = !active && c?.suggested && c.suggested !== z.channel ? c.suggested : null;
  const body = (active ? moveProgress(m) : m && m.phase_s < 86400 ? moveResult(m) : '')
    + (better ? `<div class="move-offer"><p>${t('Channel {ch} is quieter. Plugs and repeaters follow at once; battery devices are told one by one as they wake up.', { ch: better })}</p>
          <button class="btn btn-primary" data-action="open-move-channel" data-ch="${better}">${t('Move to channel {ch}', { ch: better })}</button></div>` : '');
  return `<section class="card" aria-labelledby="net-channel">
      <div class="group-head"><div class="group-icon">${ic('wifi', 'icon-20')}</div>
        <div class="grow"><h2 class="group-title" id="net-channel">${t('Radio channel')}</h2><p class="group-desc">${t('Zigbee shares the 2.4 GHz band with WiFi. A channel away from nearby WiFi gives a steadier signal.')}</p></div></div>
      ${body ? `<div class="stack channel-body">${body}</div>` : ''}
      ${rows || z.tx_power_dbm != null ? `<dl class="rows channel-rows" style="margin:0">${rows}${powerRow(z)}</dl>` : ''}
      <p class="hint channel-foot">${c ? t('Checked {ago} · {n} WiFi networks nearby', { ago: timeAgo(c.ago_s), n: c.wifi_networks }) : t('The gateway checks nearby WiFi 3 minutes after start, then every 6 hours.')}</p>
    </section>`;
}

/* ---------- Signal map ---------- */
// Merge both directions of a link, keeping the weaker one
function mapPairs() {
  const pairs = new Map();
  for (const l of S.map?.links || []) {
    const a = Math.min(l.from, l.to), b = Math.max(l.from, l.to);
    if (a === b) continue;
    const k = `${a}-${b}`;
    const p = pairs.get(k);
    const parent = l.relation === 0 || l.relation === 1;
    if (!p) pairs.set(k, { a, b, lqi: l.lqi, parent });
    else { p.lqi = Math.min(p.lqi, l.lqi); p.parent = p.parent || parent; }
  }
  return [...pairs.values()];
}
const lqiBetween = (pairs, a, b) => pairs.find((p) => p.a === Math.min(a, b) && p.b === Math.max(a, b))?.lqi ?? null;
function mapMeta() {
  const m = S.map;
  if (!m) return t('Loading…');
  if (m.scanning) return m.routers_total ? t('Asking each router ({n})…', { n: m.routers_total }) : t('Asking each router…');
  if (m.scanned_ago_s < 0) return t('Not scanned yet. The gateway scans 20 seconds after boot, then every 5 minutes.');
  const fail = m.routers_failed ? tn(m.routers_failed, ', {n} router did not respond', ', {n} routers did not respond') : '';
  return `${t('Scanned {ago}', { ago: timeAgo(m.scanned_ago_s) })} · ${tn(m.routers_total, '{n} router', '{n} routers')}${fail}`;
}
// Signal of a device: the link to its parent if known, otherwise the LQI measured by the gateway
function devLink(d, pairs, tree) {
  const p = tree.parentOf(d), kind = tree.kindOf(d);
  return { parent: p, kind, lqi: kind === 'unknown' ? d.lqi : lqiBetween(pairs, d.short_addr, p) ?? d.lqi };
}
const failedRouter = (d) => d.type === 'router' && (S.map?.failed || []).includes(d.short_addr);
// What to look at first: offline devices, then weak links, weakest first
function mapIssues(pairs, tree) {
  const out = [];
  for (const d of zbDevs()) {
    const { parent, lqi, kind } = devLink(d, pairs, tree);
    if (!d.offline && failedRouter(d)) out.push({ d, rank: 500, text: t('Did not send its neighbor table; devices behind it use the previous scan'), badge: `<span class="badge badge-warning">${t('No response')}</span>` });
    if (!d.offline && kind === 'unknown') out.push({ d, rank: 501, text: t('Unknown which router it connects through. Rescan in a few minutes'), badge: `<span class="badge">${t('Unknown')}</span>` });
    else if (d.offline) out.push({ d, rank: -1, text: t('Not responding, may be unplugged or out of range'), badge: `<span class="badge badge-error">${t('Offline')}</span>` });
    else if (lqi != null && lqi < 120) out.push({ d, rank: lqi, text: `${t('Via {name}', { name: esc(nodeName(parent)) })}${kind === 'guess' ? t(' (guessed from signal)') : ''} · <span class="nowrap">LQI <span class="num">${lqi}</span></span>`, badge: signalBadge(lqi) });
  }
  return out.sort((x, y) => x.rank - y.rank);
}
function mapStats(pairs, tree) {
  const devs = zbDevs();
  const routers = devs.filter((d) => d.type === 'router').length;
  const direct = devs.filter((d) => tree.kindOf(d) === 'known' && tree.parentOf(d) === 0).length;
  const weak = devs.filter((d) => { const l = devLink(d, pairs, tree).lqi; return d.offline || (l != null && l < 60); }).length;
  const stat = (label, value, cls = '') => `<div class="map-stat ${cls}"><span class="map-stat-v num">${value}</span><span class="map-stat-l">${label}</span></div>`;
  return `<div class="map-stats">${stat(tn(devs.length, 'device', 'devices'), devs.length)}${stat(tn(routers, 'relay router', 'relay routers'), routers)}${stat(t('direct to gateway'), direct)}${stat(weak ? t('need attention') : t('weak signal'), weak, weak ? 'bad' : '')}</div>`;
}
function mapSection() {
  const m = S.map;
  const scanning = m?.scanning;
  const btn = `<button class="btn btn-outline btn-sm" data-action="scan-map" ${scanning ? 'disabled' : ''}>${scanning ? spinnerLabel(t('Scanning…')) : `${ic('refresh')}${t('Rescan')}`}</button>`;
  const view = `<div class="seg map-view" role="group" aria-label="${t('Map view')}">
    <button type="button" data-action="map-view" data-list="0" aria-pressed="${!S.mapList}">${t('Map')}</button>
    <button type="button" data-action="map-view" data-list="1" aria-pressed="${!!S.mapList}">${t('List')}</button></div>`;
  let body, tools = btn;
  if (S.mapError && !m) body = `<div style="padding:16px 20px">${alertBox('error', t('Could not load the map: {err}', { err: esc(S.mapError) }))}</div>`;
  else if (!m || !S.devices) body = '<div style="padding:20px"><span class="skeleton" style="display:block;height:360px"></span></div>';
  else if (!zbDevs().length) body = `<p class="muted" style="padding:16px 20px">${t('No devices in the network yet. Once you pair devices, the map appears here.')}</p>`;
  else {
    const pairs = mapPairs();
    const tree = mapTree();
    const issues = mapIssues(pairs, tree);
    const extra = pairs.some((p) => !p.parent);
    if (extra) {
      tools = `<div class="seg map-mode" role="group" aria-label="${t('Links shown')}">
        <button type="button" data-action="map-mode" data-all="0" aria-pressed="${!S.mapAll}">${t('Main routes')}</button>
        <button type="button" data-action="map-mode" data-all="1" aria-pressed="${!!S.mapAll}">${t('All links')}</button></div>${btn}`;
    }
    tools = view + tools;
    const bad = issues.filter((x) => x.rank < 60), mid = issues.filter((x) => x.rank >= 60 && x.rank < 500), info = issues.filter((x) => x.rank >= 500);
    const kinds = new Set(zbDevs().map((d) => tree.kindOf(d)));
    const issueRow = (x) => `<button class="list-item list-btn" data-action="open-device" data-ieee="${esc(x.d.ieee)}">
        <span class="grow"><span class="title">${esc(devName(x.d))}</span><span class="sub">${x.text}</span></span>${x.badge}</button>`;
    const group = (title, list, max) => list.length ? `<span class="section-label">${title}</span><div class="list">${list.slice(0, max).map(issueRow).join('')}</div>${list.length > max ? `<p class="muted map-side-more">${tn(list.length - max, '{n} more device', '{n} more devices')}</p>` : ''}` : '';
    body = `${mapStats(pairs, tree)}<div class="map-body"${pktStyle()}>
      <div class="map-wrap">
        <div id="map-canvas" class="map-canvas"></div>
        <div class="map-legend" aria-hidden="true">
          <span><i style="background:var(--success)"></i>${t('Strong')}</span><span><i style="background:var(--warning)"></i>${t('Fair')}</span><span><i style="background:var(--destructive)"></i>${t('Weak')}</span>
          ${kinds.has('guess') ? `<span><i class="guess"></i>${t('Guessed from signal')}</span>` : ''}
          ${kinds.has('unknown') ? `<span><i class="unknown"></i>${t('Unknown route')}</span>` : ''}
          ${S.mapAll ? `<span><i class="dash"></i>${t('Hear each other, not directly connected')}</span>` : ''}
          <span><i class="pkt in"></i>${t('Device → gateway')}</span><span><i class="pkt out"></i>${t('Gateway → device')}</span>
          <span><i class="ack ok">${ic('check')}</i>${t('Device received it')}</span><span><i class="ack fail">${ic('x')}</i>${t('Did not reach the device')}</span>
          <span class="map-legend-tip">${t('Hover a device to see its route to the gateway, click to open details')}</span>
        </div>
      </div>
      <div class="map-side">
        ${issues.length
          ? `${group(t('Needs attention'), bad, 5)}${group(t('Fair signal'), mid, bad.length ? 3 : 5)}${group(t('Missing information'), info, 4)}
             <p class="muted map-side-tip">${t('Weak signal is usually due to distance or thick walls. Plug in another Zigbee plug in between to act as a bridge.')}</p>`
          : `<span class="section-label">${t('All devices have good signal')}</span><p class="muted map-side-tip">${t('No offline devices or weak links.')}</p>`}
      </div>
    </div>`;
  }
  return `<section class="card" aria-labelledby="map-title">
    <div class="group-head"><div class="group-icon">${ic('network', 'icon-20')}</div>
      <div class="grow"><h2 class="group-title" id="map-title">${t('Signal map')}</h2><p class="group-desc">${esc(mapMeta())}</p></div><div class="map-tools">${tools}</div></div>
    ${body}
  </section>`;
}

// Route tree: each device hangs from its parent (a router or the gateway).
// - known: parent taken from the neighbor tables; for routers the next hop of their route to the gateway (routing
//   table), or for routers that hide their table the router that hands them packets on the route from the gateway
//   (other routers' tables); or kept by the firmware from an earlier scan when a router on the way did not answer
// - guess: nobody claims it as a child (usually a distant router): guess it connects via the router/gateway that hears it best
// - unknown: no information at all; hang it from the gateway for now and draw it differently
function mapTree() {
  // Address 0 is the gateway (the tree root); a device listed with it would hang from itself and loop forever
  const devs = (S.devices || []).filter((d) => d.short_addr != null && d.short_addr !== 0);
  const known = new Set(devs.map((d) => d.short_addr));
  const pairs = mapPairs();
  const link = new Map();
  devs.forEach((d) => { if (d.parent != null && (d.parent === 0 || known.has(d.parent))) link.set(d.short_addr, { p: d.parent, kind: 'known' }); });
  // Can we walk up to the gateway (no loops, no breaks)?
  const reaches = (sa) => {
    for (let x = sa, guard = 0; guard < 50; guard++) {
      if (x === 0) return true;
      const l = link.get(x);
      if (!l || l.kind === 'unknown') return false;
      x = l.p;
    }
    return false;
  };
  devs.forEach((d) => { if (link.has(d.short_addr) && !reaches(d.short_addr)) link.delete(d.short_addr); });
  for (let changed = true; changed;) {
    changed = false;
    for (const d of devs) {
      if (link.has(d.short_addr)) continue;
      let best = null;
      for (const p of pairs) {
        if (p.a !== d.short_addr && p.b !== d.short_addr) continue;
        const o = p.a === d.short_addr ? p.b : p.a;
        const ok = o === 0 || (devByShort(o)?.type === 'router' && reaches(o));
        if (ok && (!best || p.lqi > best.lqi)) best = { p: o, lqi: p.lqi };
      }
      if (best) { link.set(d.short_addr, { p: best.p, kind: 'guess' }); changed = true; }
    }
  }
  devs.forEach((d) => { if (!link.has(d.short_addr)) link.set(d.short_addr, { p: 0, kind: 'unknown' }); });
  const parentOf = (d) => link.get(d.short_addr)?.p ?? 0;
  const kindOf = (d) => link.get(d.short_addr)?.kind ?? 'unknown';
  const kids = new Map([[0, []]]);
  devs.forEach((d) => kids.set(d.short_addr, kids.get(d.short_addr) || []));
  devs.forEach((d) => kids.get(parentOf(d)).push(d.short_addr));
  // Routers first, devices with unknown routes last, then by name, so the layout is stable between redraws
  for (const list of kids.values()) list.sort((x, y) => {
    const a = devByShort(x), b = devByShort(y);
    return (kindOf(a) === 'unknown') - (kindOf(b) === 'unknown') || (b.type === 'router') - (a.type === 'router') || devName(a).localeCompare(devName(b), LOCALE());
  });
  return { kids, parentOf, kindOf };
}
// Ring layout: gateway in the center, ring n holds devices n hops from the gateway. Each branch gets a sector
// proportional to the number of devices in it. Rings are ellipses to use the full width of wide screens.
function layoutMap(w, h, padX, padY) {
  const tree = mapTree();
  const { kids } = tree;
  const weight = new Map();
  const wOf = (n) => { if (!weight.has(n)) weight.set(n, Math.max(1, kids.get(n).reduce((s, k) => s + wOf(k), 0))); return weight.get(n); };
  const depth = new Map([[0, 0]]);
  const walk = (n) => kids.get(n).forEach((k) => { depth.set(k, depth.get(n) + 1); walk(k); });
  walk(0);
  const maxDepth = Math.max(1, ...depth.values());
  const cx = w / 2, cy = h / 2;
  const ry = (h / 2 - padY) / maxDepth;
  const rx = Math.min((w / 2 - padX) / maxDepth, ry * 1.9); // very wide screens: don't flatten the rings
  const pos = new Map([[0, { x: cx, y: cy, t: -Math.PI / 2, depth: 0 }]]);
  const place = (n, a0, a1) => {
    let a = a0;
    for (const k of kids.get(n)) {
      const span = ((a1 - a0) * wOf(k)) / wOf(n);
      const t = a + span / 2, dk = depth.get(k);
      pos.set(k, { x: cx + rx * dk * Math.cos(t), y: cy + ry * dk * Math.sin(t), t, depth: dk });
      place(k, a, a + span);
      a += span;
    }
  };
  place(0, -Math.PI / 2, (3 * Math.PI) / 2);
  return { pos, tree, maxDepth, cx, cy, rx, ry };
}
// Narrow screens: an indented tree instead of the drawing
function mapTreeList() {
  const tree = mapTree();
  const { kids } = tree;
  const pairs = mapPairs();
  const rows = [];
  const walk = (n, depth) => kids.get(n).forEach((k) => {
    const d = devByShort(k);
    const { lqi, kind } = devLink(d, pairs, tree);
    const note = d.offline ? t('Offline') : kind === 'unknown' ? t('Unknown route') : kind === 'guess' ? t('Guessed from signal') : failedRouter(d) ? t('Did not answer the neighbor table request') : '';
    rows.push(`<li style="--depth:${depth}" data-sa="${k}"><button class="tree-row list-btn" data-action="open-device" data-ieee="${esc(d.ieee)}">
      <span class="tree-dot ${d.type === 'router' ? 'r' : ''} ${d.offline ? 'off' : ''}"></span>
      <span class="grow"><span class="title">${esc(devName(d))}</span>${note ? `<span class="sub">${note}</span>` : ''}</span>${signalBadge(d.offline ? null : lqi)}</button></li>`);
    walk(k, depth + 1);
  });
  walk(0, 1);
  return `<ul class="map-tree" aria-label="${t('Devices by route to the gateway')}"><li style="--depth:0" data-sa="0"><div class="tree-row"><span class="tree-dot gw"></span><span class="grow"><span class="title">Gateway</span></span></div></li>${rows.join('')}</ul>`;
}
let measureCtx = null;
let lastMap = null; // { key, el }: last drawing, reused by drawMap when its inputs did not change
const MAP_MIN_W = 640; // narrower boxes (phones) draw at this width and shrink the drawing to fit
const phoneMq = matchMedia('(max-width: 640px)');
let mapFs = 12; // label font size in drawing units (bigger when the drawing is shrunk, so text stays readable)
function textWidth(t, weight = 400) {
  measureCtx = measureCtx || document.createElement('canvas').getContext('2d');
  measureCtx.font = `${weight} ${mapFs}px ${getComputedStyle(document.body).fontFamily}`;
  return measureCtx.measureText(t).width;
}
// Does a line segment intersect a rectangle? (Liang–Barsky)
function segHitsBox(s, b) {
  const dx = s.x2 - s.x1, dy = s.y2 - s.y1;
  let t0 = 0, t1 = 1;
  for (const [p, q] of [[-dx, s.x1 - b.x0], [dx, b.x1 - s.x1], [-dy, s.y1 - b.y0], [dy, b.y1 - s.y1]]) {
    if (p === 0) { if (q < 0) return false; continue; }
    const r = q / p;
    if (p < 0) { if (r > t1) return false; if (r > t0) t0 = r; } else { if (r < t0) return false; if (r < t1) t1 = r; }
  }
  return true;
}
// Place labels without overlap: try several positions around the node in turn (outward first). Prefer a spot that
// covers no label, node or line; otherwise accept covering a line (text has a background halo so it stays readable).
// If there is no room, hide the label (it still shows on hover).
function placeLabels(items, segs, w, h) {
  const boxes = items.map((it) => ({ x0: it.x - it.r - 2, y0: it.y - it.r - 2, x1: it.x + it.r + 2, y1: it.y + it.r + 2 }));
  const hit = (b) => b.x0 < 2 || b.x1 > w - 2 || b.y0 < 2 || b.y1 > h - 2 ||
    boxes.some((o) => b.x0 < o.x1 && b.x1 > o.x0 && b.y0 < o.y1 && b.y1 > o.y0);
  const hitAll = (b) => hit(b) || segs.some((sg) => segHitsBox(sg, b));
  const order = [...items].sort((a, b) => a.prio - b.prio);
  for (const it of order) {
    const k = mapFs / 12, tw = it.tw, th = 16 * k, g = it.r + 6, base = 4 * k; // base: text baseline below the middle
    const right = { anchor: 'start', x: it.x + g, y: it.y + base, b: { x0: it.x + g - 2, y0: it.y - th / 2, x1: it.x + g + tw + 2, y1: it.y + th / 2 } };
    const left = { anchor: 'end', x: it.x - g, y: it.y + base, b: { x0: it.x - g - tw - 2, y0: it.y - th / 2, x1: it.x - g + 2, y1: it.y + th / 2 } };
    const below = { anchor: 'middle', x: it.x, y: it.y + g + 10 * k, b: { x0: it.x - tw / 2 - 2, y0: it.y + g - 2, x1: it.x + tw / 2 + 2, y1: it.y + g + th - 2 } };
    const above = { anchor: 'middle', x: it.x, y: it.y - g - 2, b: { x0: it.x - tw / 2 - 2, y0: it.y - g - th + 2, x1: it.x + tw / 2 + 2, y1: it.y - g + 2 } };
    // Four diagonals: used when the four main directions are taken
    const diag = (sx, sy) => {
      const x = it.x + sx * (it.r * 0.7 + 4), y = it.y + sy * (it.r * 0.7 + 10 * k);
      const x0 = sx > 0 ? x - 2 : x - tw - 2;
      return { anchor: sx > 0 ? 'start' : 'end', x, y: y + base, b: { x0, y0: y - th / 2, x1: x0 + tw + 4, y1: y + th / 2 } };
    };
    const c = Math.cos(it.t), s = Math.sin(it.t);
    const main = it.center ? [below, above, right, left]
      : Math.abs(c) > 0.4 ? (c > 0 ? [right, below, above, left] : [left, below, above, right])
        : s > 0 ? [below, right, left, above] : [above, right, left, below];
    const sx = c >= 0 ? 1 : -1, sy = s >= 0 ? 1 : -1;
    const cand = [...main, diag(sx, sy), diag(-sx, sy), diag(sx, -sy), diag(-sx, -sy)];
    const ok = cand.find((p) => !hitAll(p.b)) || cand.find((p) => !hit(p.b));
    it.label = ok || { ...cand[0], hidden: true };
    if (ok) boxes.push(ok.b);
  }
  return { boxes, hitAll };
}
function drawMap() {
  const box = $('#map-canvas');
  if (!box) return;
  // Phones: the user picks the drawing or an indented list. The drawing is laid out at a minimum width and shrunk
  // to fit the box; labels get a bigger font in drawing units so they still read at about 10px on screen.
  const narrow = !!(S.mapList && phoneMq.matches); // a boolean: toggle(cls, undefined) would flip the class each redraw
  box.parentElement.classList.toggle('as-tree', narrow);
  const boxW = Math.max(box.clientWidth, 240);
  const scale = Math.min(1, boxW / MAP_MIN_W);
  mapFs = Math.max(12, Math.round((10 / scale) * 10) / 10);
  const devs = zbDevs();
  const w = scale < 1 ? MAP_MIN_W : boxW;
  // renderApp rebuilds the whole page every few seconds (status poll). If nothing the drawing depends on changed,
  // put the previous drawing back instead of redrawing, so it does not flicker and keeps hover highlight and traffic.
  const key = JSON.stringify([narrow, w, boxW, S.mapAll, LANG, S.map?.links, S.map?.failed,
    devs.map((d) => [d.short_addr, d.ieee, d.type, d.offline, d.lqi, d.parent, devName(d), devIcon(d)])]);
  if (lastMap?.key === key) { box.replaceChildren(lastMap.el); return; }
  if (narrow) { mapGeo = null; box.innerHTML = mapTreeList(); lastMap = { key, el: box.firstElementChild }; return; }
  const h = Math.round(Math.min(Math.max(w * 0.7, 460), 640));
  const { pos, tree, maxDepth, cx, cy, rx, ry } = layoutMap(w, h, 110, 36);
  const { parentOf, kindOf } = tree;
  const all = mapPairs().filter((p) => pos.has(p.a) && pos.has(p.b));
  // Main routes follow the tree (even if the neighbor tables lack that direction); LQI comes from the measured link
  const main = devs.filter((d) => pos.has(d.short_addr)).map((d) => {
    const p = parentOf(d), a = Math.min(d.short_addr, p), b = Math.max(d.short_addr, p), kind = kindOf(d);
    return { a, b, lqi: kind === 'unknown' ? null : lqiBetween(all, a, b) ?? d.lqi, parent: true, off: d.offline, kind };
  });
  const extra = S.mapAll ? all.filter((p) => !main.some((t) => t.a === p.a && t.b === p.b)) : [];
  const line = (p) => {
    const A = pos.get(p.a), B = pos.get(p.b), l = p.off || p.kind === 'unknown' ? lqiLevel(null) : lqiLevel(p.lqi);
    const cls = p.parent ? `link main${p.off ? ' off' : ''}${p.kind !== 'known' ? ` ${p.kind}` : ''}` : 'link extra';
    const what = p.kind === 'unknown' ? t('route unknown') : `${p.lqi != null ? `LQI ${p.lqi}/255 (${l.text})` : t('not measured')}${p.kind === 'guess' ? t(', guessed from signal') : ''}`;
    return `<line class="${cls}" data-a="${p.a}" data-b="${p.b}" x1="${A.x.toFixed(1)}" y1="${A.y.toFixed(1)}" x2="${B.x.toFixed(1)}" y2="${B.y.toFixed(1)}" stroke="${l.color}"><title>${esc(nodeName(p.a))} ↔ ${esc(nodeName(p.b))}: ${what}</title></line>`;
  };
  const drawn = [...extra, ...main];
  const lines = drawn.map(line).join('');
  const segs = drawn.map((p) => { const A = pos.get(p.a), B = pos.get(p.b); return { x1: A.x, y1: A.y, x2: B.x, y2: B.y }; });
  // Nodes: the gateway and routers get an icon, end devices are small dots
  const items = [[0, null], ...devs.map((d) => [d.short_addr, d])].filter(([sa]) => pos.has(sa)).map(([sa, d]) => {
    const P = pos.get(sa);
    const kind = sa === 0 ? 'gw' : d.type === 'router' ? 'router' : 'end';
    const r = kind === 'gw' ? 22 : kind === 'router' ? 15 : 7;
    const name = sa === 0 ? 'Gateway' : devName(d);
    const text = name.length > 22 ? name.slice(0, 21) + '…' : name;
    const lqi = d ? devLink(d, all, tree).lqi : null;
    const bad = d && (d.offline || (lqi != null && lqi < 60));
    const warn = d && !bad && (failedRouter(d) || kindOf(d) === 'unknown');
    return { sa, d, kind, r, name, text, x: P.x, y: P.y, t: P.t, center: sa === 0, bad, warn, lqi,
      tw: textWidth(text, kind === 'end' ? 400 : 500), prio: sa === 0 ? 0 : bad || warn ? 1 : kind === 'router' ? 2 : 3 + P.depth };
  });
  const { boxes, hitAll } = placeLabels(items, segs, w, h);
  // Ring label "n hops": find an angle on the ring that covers no node or label; if none, skip the label
  const ANGLES = [-40, -55, -25, -70, -10, 40, 25, 55, -140, -125, 140, 155].map((a) => (a * Math.PI) / 180);
  const ring = (n) => {
    const txt = tn(n, '{n} hop', '{n} hops'), tw = textWidth(txt);
    let lbl = '';
    for (const a of ANGLES) {
      const x = cx + rx * n * Math.cos(a), y = cy + ry * n * Math.sin(a);
      const k = mapFs / 12, b = { x0: x - tw / 2 - 4, y0: y - 9 * k, x1: x + tw / 2 + 4, y1: y + 9 * k };
      if (!hitAll(b)) { boxes.push(b); lbl = `<text class="map-ring-label" x="${x.toFixed(1)}" y="${(y + 4 * k).toFixed(1)}" text-anchor="middle">${txt}</text>`; break; }
    }
    return `<ellipse class="map-ring" cx="${cx}" cy="${cy}" rx="${(rx * n).toFixed(1)}" ry="${(ry * n).toFixed(1)}"/>${lbl}`;
  };
  const rings = Array.from({ length: maxDepth }, (_, i) => ring(i + 1)).join('');
  const nodes = items.map((it) => {
    const { d, kind, r, x, y, label: L } = it;
    const glyph = kind === 'gw' ? 'tower' : kind === 'router' ? devIcon(d) : null;
    const gs = kind === 'gw' ? 22 : 16;
    const icon = glyph ? `<svg class="node-ic" x="${(x - gs / 2).toFixed(1)}" y="${(y - gs / 2).toFixed(1)}" width="${gs}" height="${gs}" viewBox="0 0 24 24">${ICONS[glyph]}</svg>` : '';
    const notes = d ? [kind === 'router' ? t('router') : t('end device'),
      d.offline ? t('offline') : it.lqi != null ? t('{level} signal, LQI {lqi}', { level: lqiLevel(it.lqi).text.toLowerCase(), lqi: it.lqi }) : t('signal not measured'),
      kindOf(d) === 'unknown' ? t('route unknown') : kindOf(d) === 'guess' ? t('route guessed from signal') : '',
      failedRouter(d) ? t('did not answer the neighbor table request') : ''].filter(Boolean) : [];
    const desc = d ? `${it.name}, ${notes.join(', ')}` : 'Gateway';
    const attrs = d ? `data-action="open-device" data-ieee="${esc(d.ieee)}" tabindex="0" role="button" aria-label="${esc(desc)}"` : '';
    return `<g class="node n-${kind}${d?.offline ? ' off' : ''}${it.bad ? ' bad' : ''}" data-sa="${it.sa}" ${attrs}><title>${esc(desc)}</title>
      <circle class="hit" cx="${x.toFixed(1)}" cy="${y.toFixed(1)}" r="${Math.max(r + 6, 14)}"/>
      <circle class="dot" cx="${x.toFixed(1)}" cy="${y.toFixed(1)}" r="${r}"/>${icon}
      ${(it.bad || it.warn) && kind !== 'gw' && !d.offline ? `<circle class="flag${it.bad ? '' : ' warn'}" cx="${(x + r * 0.72).toFixed(1)}" cy="${(y - r * 0.72).toFixed(1)}" r="4"/>` : ''}
      <text class="${L.hidden ? 'lbl hidden' : 'lbl'}" x="${L.x.toFixed(1)}" y="${L.y.toFixed(1)}" text-anchor="${L.anchor}">${esc(it.text)}</text></g>`;
  }).join('');
  const weak = items.filter((it) => it.bad).length;
  box.innerHTML = `<svg width="${Math.round(w * scale)}" height="${Math.round(h * scale)}" viewBox="0 0 ${w} ${h}" style="--map-fs:${mapFs}px" role="group" aria-label="${t('Signal map: {n} devices, {weak} need attention', { n: devs.length, weak })}">
    <g class="rings" aria-hidden="true">${rings}</g><g class="links">${lines}</g><g class="traffic" aria-hidden="true"></g><g class="nodes">${nodes}</g><g class="acks" aria-hidden="true"></g></svg>`;
  const svg = box.firstElementChild;
  lastMap = { key, el: svg };
  mapGeo = { svg, pos, radius: new Map(items.map((it) => [it.sa, it.r])), up: (sa) => { const d = devByShort(sa); return d ? parentOf(d) : 0; } };
  // Hover / focus on a node: highlight its route to the gateway, dim everything else
  const focusNode = (g) => {
    svg.querySelectorAll('.hl').forEach((e) => e.classList.remove('hl'));
    if (!g) { svg.classList.remove('focus'); return; }
    let sa = Number(g.dataset.sa);
    const path = new Set([sa]);
    for (let guard = 0; sa !== 0 && guard < 50; guard++) { sa = parentOf(devByShort(sa)); path.add(sa); }
    const self = Number(g.dataset.sa);
    svg.querySelectorAll('.node').forEach((n) => { if (path.has(Number(n.dataset.sa))) n.classList.add('hl'); });
    svg.querySelectorAll('.link').forEach((l) => {
      const a = Number(l.dataset.a), b = Number(l.dataset.b);
      if ((l.classList.contains('main') && path.has(a) && path.has(b)) || a === self || b === self) l.classList.add('hl');
    });
    svg.classList.add('focus');
  };
  svg.addEventListener('pointerover', (e) => focusNode(e.target.closest('.node')));
  svg.addEventListener('pointerleave', () => focusNode(null));
  svg.addEventListener('focusin', (e) => focusNode(e.target.closest('.node')));
  svg.addEventListener('focusout', () => focusNode(null));
  svg.addEventListener('keydown', (e) => {
    const g = e.target.closest('.node[data-action]');
    if (g && (e.key === 'Enter' || e.key === ' ')) { e.preventDefault(); actions['open-device'](g); }
  });
}

/* ---------- Live traffic on the signal map ---------- */
// The firmware sends {type:'traffic', src, dst} for every packet between the gateway and a device. Each one becomes a
// glowing dot travelling along the route on the map (through the routers in between), with a ripple when it leaves
// the sender and when it reaches the receiver. Pulses keep device addresses, not coordinates, so they carry on across
// the map being redrawn. Colours follow the status light's traffic colours (pktStyle).
// For requests the gateway sends, the firmware later reports {type:'delivery', dst, ok}: whether the device
// acknowledged or answered it. A green tick or a red cross then floats up from the device, once the packet on its way
// there has arrived.
let mapGeo = null;           // set by drawMap: { svg, pos, radius, up }
const pulses = [];           // { path: [sa…], t0, out, el, ok?: delivery result to show on arrival, shown? }
const marks = [];            // { sa, t0, ok, el }: ticks / crosses floating up from a device
let pulseRaf = 0;
const HOP_MS = 520, RIPPLE_MS = 560, TRAIL = 4, MARK_MS = 1400, MARK_RISE = 30;
const CAUSE_MS = 300; // an incoming packet this recent may be what made the gateway send (see onTraffic)
// Packets on the map take the status light's receive / send colours (Settings → Status light), when the firmware has them
function pktStyle() {
  const led = S.status?.led, hex = /^#[0-9a-f]{6}$/i, v = [];
  if (hex.test(led?.rx_color || '')) v.push(`--pkt-in:${led.rx_color}`);
  if (hex.test(led?.tx_color || '')) v.push(`--pkt-out:${led.tx_color}`);
  return v.length ? ` style="${v.join(';')}"` : '';
}
const reducedMotion = matchMedia('(prefers-reduced-motion: reduce)');
// Route between two nodes along the tree: up from src to the common ancestor, then down to dst
function mapRoute(src, dst) {
  const g = mapGeo;
  const chain = (sa) => { const c = [sa]; for (let x = sa, i = 0; x !== 0 && i < 50; i++) { x = g.up(x); c.push(x); } return c; };
  const a = chain(src), b = chain(dst);
  const i = a.findIndex((x) => b.includes(x));
  if (i < 0) return [src, dst];
  return [...a.slice(0, i + 1), ...b.slice(0, b.indexOf(a[i])).reverse()];
}
function onTraffic(src, dst) {
  if (S.route !== 'devices' || document.hidden) return;
  if (!mapGeo?.svg.isConnected) { flashTreeRows(src, dst); return; }
  if (!mapGeo.pos.has(src) || !mapGeo.pos.has(dst) || pulses.length >= 24) return;
  const now = performance.now(), path = mapRoute(src, dst), out = src === 0;
  // The gateway reacts within milliseconds (a switch press → command to the shutter), but the incoming packet takes
  // HOP_MS per hop on the map. So a packet the gateway sends right after one started coming in leaves only once that
  // one has arrived; otherwise the reply would be drawn before what caused it.
  let t0 = now;
  if (out) {
    for (const p of pulses) {
      if (!p.out && now - p.t0 < CAUSE_MS) t0 = Math.max(t0, p.t0 + HOP_MS * (p.path.length - 1));
    }
  }
  pulses.push({ path, t0, out, el: null });
  if (!pulseRaf) pulseRaf = requestAnimationFrame(drawPulses);
}
// A request reached the device (ok) or not: attach the result to the packet still on its way there, so the mark shows
// when it arrives; otherwise show it now.
function onDelivery(dst, ok) {
  if (S.route !== 'devices' || document.hidden) return;
  if (!mapGeo?.svg.isConnected) { blinkTreeDot(dst, ok ? 'ack' : 'nak'); return; }
  if (!mapGeo.pos.has(dst)) return;
  const now = performance.now();
  const p = pulses.find((p) => p.out && p.ok == null && p.path[p.path.length - 1] === dst && now - p.t0 < HOP_MS * (p.path.length - 1));
  if (p) p.ok = ok;
  else addMark(dst, ok, now);
  if (!pulseRaf) pulseRaf = requestAnimationFrame(drawPulses);
}
function addMark(sa, ok, now) {
  // The same mark already rising from this device: don't stack another one on top
  if (marks.some((m) => m.sa === sa && m.ok === ok && now - m.t0 < MARK_MS / 3) || marks.length >= 24) return;
  marks.push({ sa, ok, t0: now, el: null });
}
// Narrow screens show a list: blink the dots of the two devices talking
function flashTreeRows(src, dst) {
  for (const sa of [src, dst]) blinkTreeDot(sa, 'talk');
}
function blinkTreeDot(sa, cls) {
  const dot = $(`.map-tree li[data-sa="${sa}"] .tree-dot`);
  if (!dot) return;
  dot.classList.remove('talk', 'ack', 'nak'); void dot.offsetWidth; dot.classList.add(cls);
}
const easeInOut = (k) => (k < 0.5 ? 2 * k * k : 1 - (-2 * k + 2) ** 2 / 2);
// Point at distance d along a polyline
function alongPath(pts, d) {
  for (let i = 1; i < pts.length; i++) {
    const A = pts[i - 1], B = pts[i], len = Math.hypot(B.x - A.x, B.y - A.y);
    if (d <= len || i === pts.length - 1) { const k = len ? Math.min(1, Math.max(0, d / len)) : 1; return { x: A.x + (B.x - A.x) * k, y: A.y + (B.y - A.y) * k, seg: i }; }
    d -= len;
  }
  return { ...pts[0], seg: 1 };
}
const SVGNS = 'http://www.w3.org/2000/svg';
function pulseEl(p, layer) {
  const g = document.createElementNS(SVGNS, 'g');
  g.setAttribute('class', `pulse ${p.out ? 'out' : 'in'}`);
  g.innerHTML = '<circle class="ripple" r="0"/><circle class="ripple" r="0"/>' +
    Array.from({ length: TRAIL }, () => '<circle class="trail" r="0"/>').join('') + '<circle class="head" r="0"/>';
  layer.appendChild(g);
  return g;
}
// Badge with a tick (delivered) or a cross (lost); drawn above the nodes
function markEl(m, layer) {
  const g = document.createElementNS(SVGNS, 'g');
  g.setAttribute('class', `ack ${m.ok ? 'ok' : 'fail'}`);
  g.innerHTML = `<circle r="9"/><g transform="translate(-6 -6) scale(0.5)">${ICONS[m.ok ? 'check' : 'x']}</g>`;
  layer.appendChild(g);
  return g;
}
const easeOut = (k) => 1 - (1 - k) ** 2;
const easeOutBack = (k) => 1 + 2.7 * (k - 1) ** 3 + 1.7 * (k - 1) ** 2;
function drawPulses(now) {
  pulseRaf = 0;
  const g = mapGeo;
  if (!g?.svg.isConnected || S.route !== 'devices') {
    pulses.forEach((p) => p.el?.remove()); pulses.length = 0;
    marks.forEach((m) => m.el?.remove()); marks.length = 0;
    return;
  }
  const layer = g.svg.querySelector('.traffic');
  const still = !!reducedMotion.matches;
  const liveLinks = new Set(), liveNodes = new Set();
  for (let i = pulses.length - 1; i >= 0; i--) {
    const p = pulses[i];
    const pts = p.path.map((sa) => g.pos.get(sa));
    if (pts.some((x) => !x)) { p.el?.remove(); pulses.splice(i, 1); continue; } // device gone after a redraw
    const travel = HOP_MS * (p.path.length - 1), age = now - p.t0;
    const dst = p.path[p.path.length - 1], lost = p.ok === false;
    // Arrived with its delivery result known: float the tick / cross up from the device
    if (age >= travel && p.ok != null && !p.shown) { p.shown = true; addMark(dst, p.ok, now); }
    if (age > travel + RIPPLE_MS) { p.el?.remove(); pulses.splice(i, 1); continue; }
    if (age < 0) continue; // waiting at the gateway for the packet that caused it (onTraffic)
    const k = Math.min(1, age / travel);
    const segLens = pts.slice(1).map((B, j) => Math.hypot(B.x - pts[j].x, B.y - pts[j].y));
    const total = segLens.reduce((a, b) => a + b, 0);
    const head = alongPath(pts, easeInOut(k) * total);
    // Links the packet is on (or has just crossed) light up, as do the two ends (not the receiver of a lost packet)
    for (let j = 1; j <= (k >= 1 ? pts.length - 1 : head.seg); j++) liveLinks.add(`${Math.min(p.path[j - 1], p.path[j])}-${Math.max(p.path[j - 1], p.path[j])}`);
    if (age < RIPPLE_MS) liveNodes.add(p.path[0]);
    if (k >= 1 && !lost) liveNodes.add(dst);
    if (still) continue;
    if (!p.el || !p.el.isConnected) p.el = pulseEl(p, layer);
    const [r1, r2, ...rest] = p.el.children;
    const ripple = (c, sa, t) => {
      const P = g.pos.get(sa), q = t / RIPPLE_MS;
      if (q < 0 || q > 1) { c.setAttribute('r', 0); return; }
      c.setAttribute('cx', P.x.toFixed(1)); c.setAttribute('cy', P.y.toFixed(1));
      c.setAttribute('r', ((g.radius.get(sa) || 8) + 3 + 18 * Math.sqrt(q)).toFixed(1));
      c.setAttribute('opacity', (0.75 * (1 - q)).toFixed(2));
    };
    ripple(r1, p.path[0], age);
    ripple(r2, dst, lost ? -1 : age - travel);
    // Head plus a fading tail behind it; the dot shrinks away once it has arrived
    const fade = k >= 1 ? Math.max(0, 1 - (age - travel) / 200) : 1;
    rest.forEach((c, j) => {
      const n = rest.length - 1 - j; // 0 = head, larger = further back in the tail
      const P = n ? alongPath(pts, Math.max(0, easeInOut(k) * total - n * 8)) : head;
      c.setAttribute('cx', P.x.toFixed(1)); c.setAttribute('cy', P.y.toFixed(1));
      c.setAttribute('r', ((n ? 4.6 - n * 0.7 : 6) * fade).toFixed(2));
      c.setAttribute('opacity', (n ? fade * (0.6 - n * 0.12) : fade).toFixed(2));
    });
  }
  g.svg.querySelectorAll('.link.main').forEach((l) => l.classList.toggle('live', liveLinks.has(`${l.dataset.a}-${l.dataset.b}`)));
  g.svg.querySelectorAll('.node').forEach((n) => n.classList.toggle('talk', liveNodes.has(Number(n.dataset.sa))));
  // Ticks / crosses: pop in just above the device, float up and fade (with reduced motion: stay put and fade)
  const ackLayer = g.svg.querySelector('.acks');
  for (let i = marks.length - 1; i >= 0; i--) {
    const m = marks[i], P = g.pos.get(m.sa), q = (now - m.t0) / MARK_MS;
    if (!P || !ackLayer || q > 1) { m.el?.remove(); marks.splice(i, 1); continue; }
    if (!m.el || !m.el.isConnected) m.el = markEl(m, ackLayer);
    const pop = still || q >= 0.15 ? 1 : Math.max(0, easeOutBack(q / 0.15));
    const y = P.y - (g.radius.get(m.sa) || 8) - 12 - (still ? 0 : MARK_RISE * easeOut(q));
    m.el.setAttribute('transform', `translate(${P.x.toFixed(1)} ${y.toFixed(1)}) scale(${pop.toFixed(2)})`);
    m.el.setAttribute('opacity', (q < 0.6 ? 1 : 1 - (q - 0.6) / 0.4).toFixed(2));
  }
  if (pulses.length || marks.length) pulseRaf = requestAnimationFrame(drawPulses);
}
let mapResizeTimer = null;
window.addEventListener('resize', () => { clearTimeout(mapResizeTimer); mapResizeTimer = setTimeout(drawMap, 150); });

/* ---------- Settings page ---------- */
function wifiStateBadge(w) {
  switch (w.state) {
    case 'connected': return `<span class="badge badge-success">${t('Connected')}</span>`;
    case 'connecting': return `<span class="badge badge-warning">${t('Connecting')}</span>`;
    case 'failed': return `<span class="badge badge-error">${t('Cannot connect')}</span>`;
    default: return `<span class="badge">${t('Not set up')}</span>`;
  }
}
function pageSettings() {
  const st = S.status;
  const head = `<div class="page-head"><div><h1>${t('Settings')}</h1><p>${t('WiFi, password, language and system information of the gateway')}</p></div>${langSwitch()}</div>`;
  if (!st) return head + `<div class="grid-2">${[0, 1].map(() => `<div class="card" style="padding:20px;display:grid;gap:14px" aria-busy="true">${[0, 1, 2].map(() => '<span class="skeleton" style="height:16px;width:70%"></span>').join('')}</div>`).join('')}</div>`;
  const w = st.wifi, sys = st.system, fw = st.firmware;
  const sig = w.state === 'connected' ? signal(w.rssi) : null;
  const wifiGroup = `<section class="card" aria-labelledby="g-wifi">
    <div class="group-head"><div class="group-icon">${ic('wifi', 'icon-20')}</div>
      <div class="grow"><h2 class="group-title" id="g-wifi">WiFi</h2><p class="group-desc">${t('Network the gateway uses to serve the admin page')}</p></div>${wifiStateBadge(w)}</div>
    <dl class="rows" style="margin:0">
      <div class="row"><dt>${t('Network name')}</dt><dd>${w.ssid ? esc(w.ssid) : `<span class="muted">${t('Not chosen')}</span>`}</dd></div>
      ${sig ? `<div class="row"><dt>${t('Signal')}</dt><dd>${ic(sig.icon)}${sig.text} <span class="muted num">(${w.rssi} dBm)</span></dd></div>` : ''}
      ${sig && w.bssid ? `<div class="row"><dt>${t('Access point')}</dt><dd><span class="chip-mono">${esc(w.bssid)}</span><span class="muted num">${t('channel {ch}', { ch: w.channel })}</span></dd></div>` : ''}
      ${sig && w.connected_s >= 0 ? `<div class="row"><dt>${t('Joined this access point')}</dt><dd class="num">${t('{time} ago', { time: fmtUptime(w.connected_s) })}</dd></div>` : ''}
      ${sig && w.roams ? `<div class="row"><dt>${t('Automatic AP switches')}</dt><dd><span class="num">${tn(w.roams, '{n} time', '{n} times')}</span><span class="muted">${t('to a stronger access point, since boot')}</span></dd></div>` : ''}
      ${w.ip ? `<div class="row"><dt>${t('IP address')}</dt><dd><span class="chip-mono">${esc(w.ip)}</span></dd></div>` : ''}
      ${w.hostname && w.state === 'connected' ? `<div class="row"><dt>${t('Web address')}</dt><dd><a href="http://${esc(w.hostname)}.local">http://${esc(w.hostname)}.local</a></dd></div>` : ''}
      ${w.state === 'failed' && w.error ? `<div class="row"><dt>${t('Error')}</dt><dd class="error-text">${esc(tServer(w.error))}</dd></div>` : ''}
      <div class="row"><dt>${t('Setup WiFi')}</dt><dd>${w.ap?.active ? `<span class="badge badge-warning">${t('Broadcasting')}</span><span class="mono">${esc(w.ap.ssid)}</span>` : `<span class="badge">${t('Off')}</span>`}</dd></div>
    </dl>
    <div class="group-foot"><button class="btn btn-outline" data-action="open-wifi">${ic('wifi')}${t('Change WiFi network')}</button></div>
  </section>`;
  const secGroup = `<section class="card" aria-labelledby="g-sec">
    <div class="group-head"><div class="group-icon">${ic('shield', 'icon-20')}</div>
      <div class="grow"><h2 class="group-title" id="g-sec">${t('Security')}</h2><p class="group-desc">${t('Password for signing in to the admin page')}</p></div></div>
    <dl class="rows" style="margin:0">
      <div class="row"><dt>${t('Admin password')}</dt><dd><span class="badge badge-success">${t('Set')}</span></dd></div>
      <div class="row"><dt>${t('Sign-in')}</dt><dd>${t('This browser stays signed in for 30 days')}</dd></div>
    </dl>
    <div class="group-foot">
      <button class="btn btn-outline" data-action="open-password">${ic('key')}${t('Change password')}</button>
      <button class="btn btn-ghost" data-action="logout">${ic('logout')}${t('Sign out')}</button>
    </div>
  </section>`;
  const sysGroup = `<section class="card" aria-labelledby="g-sys">
    <div class="group-head"><div class="group-icon">${ic('cpu', 'icon-20')}</div>
      <div class="grow"><h2 class="group-title" id="g-sys">${t('System')}</h2><p class="group-desc">${t('Hub hardware status, updated every 5 seconds')}</p></div></div>
    ${hwStats(sys)}
    <dl class="rows" style="margin:0">
      <div class="row"><dt>Firmware</dt><dd><span class="chip-mono">${esc(fw.version)}</span><span class="muted">build ${esc(fw.build)}</span>${fw.pending_verify ? `<span class="badge badge-warning">${t('Trial run')}</span>` : ''}</dd></div>
      <div class="row"><dt>ESP-IDF</dt><dd class="mono">${esc(fw.idf)}</dd></div>
      <div class="row"><dt>Zigbee SDK</dt><dd>${noZigbee() ? `<span class="muted">${t('Not supported on this chip')}</span>` : `<span class="mono">${esc(fw.zigbee)}</span>`}</dd></div>
      <div class="row"><dt>Chip</dt><dd>${esc(sys.chip)}</dd></div>
      <div class="row"><dt>MAC</dt><dd><span class="chip-mono">${esc(sys.mac)}</span></dd></div>
      <div class="row"><dt>${t('Uptime')}</dt><dd class="num">${fmtUptime(sys.uptime_s)}</dd></div>
      ${sys.tasks?.length ? `<div class="row"><dt>${t('Top CPU users')}</dt><dd>${sys.tasks.slice(0, 3).map((k) => `<span class="chip-mono">${esc(k.name)}</span><span class="muted num">${nf1.format(k.pct)}%</span>`).join('')}</dd></div>` : ''}
      ${sys.flash_size ? `<div class="row"><dt>${t('Flash memory')}</dt><dd class="num">${fmtMB(sys.flash_size)}${sys.app_size ? `<span class="muted">${t('firmware {used} / partition {size}', { used: fmtMB(sys.app_size), size: fmtMB(sys.app_partition_size) })}</span>` : ''}</dd></div>` : ''}
      ${sys.nvs_total ? `<div class="row"><dt>${t('Settings storage (NVS)')}</dt><dd class="num">${pct(sys.nvs_used, sys.nvs_total)}% <span class="muted">${t('{used} / {total} entries', { used: nf.format(sys.nvs_used), total: nf.format(sys.nvs_total) })}</span></dd></div>` : ''}
      <div class="row"><dt>${t('Last boot reason')}</dt><dd>${esc(tServer(sys.reset_reason))}</dd></div>
    </dl>
    <div class="group-foot">
      <button class="btn btn-outline" data-action="open-ota">${ic('upload')}${t('Update firmware')}</button>
      <button class="btn btn-ghost" data-action="open-reboot">${ic('power')}${t('Restart')}</button>
    </div>
  </section>`;
  const tab = curTab('settings');
  return head + tabbed('settings', tab === 'security' ? secGroup + apiKeysGroup() : tab === 'led' ? ledGroup(st.led) : tab === 'system' ? sysGroup : wifiGroup);
}

/* ---------- API keys (other controllers: wall panel, another gateway) ---------- */
async function loadKeys() {
  try {
    S.keys = await api('GET', '/api/keys');
  } catch (e) {
    // Firmware without the external API: hide the section
    S.keys = e.status === 404 ? { unsupported: true } : { error: e.message };
  }
  // The page behind an open dialog is redrawn too, so the list is current once it closes
  if (S.route === 'settings') renderApp();
}
function apiKeysGroup() {
  const k = S.keys;
  if (k?.unsupported) return '';
  const host = S.status?.wifi?.hostname ? `${S.status.wifi.hostname}.local` : location.host;
  let body;
  if (!k) body = `<div style="padding:16px 20px"><span class="skeleton" style="height:16px;width:60%;display:block"></span></div>`;
  else if (k.error) body = `<div style="padding:0 20px">${alertBox('error', t('Could not load the API keys: {err}', { err: esc(k.error) }))}</div>`;
  else if (!k.keys.length) body = `<p class="muted" style="padding:0 20px">${t('No keys yet. Create one for each controller that should reach the gateway.')}</p>`;
  else body = `<div class="list">${k.keys.map((x) => `<div class="list-item">
      <span class="item-icon${x.connected ? ' is-on' : ''}">${ic('key')}</span>
      <span class="grow"><span class="title">${esc(x.label)}</span>
        <span class="sub">${x.used_ago_s >= 0 ? t('last used {ago}', { ago: timeAgo(x.used_ago_s) }) : t('never used')} · <span class="mono">${esc(x.id)}</span></span></span>
      ${x.connected ? `<span class="badge badge-success">${t('Connected')}</span>` : ''}
      <button class="btn btn-ghost btn-icon" data-action="open-key-delete" data-id="${esc(x.id)}" aria-label="${t('Delete key {name}', { name: esc(x.label) })}">${ic('trash')}</button>
    </div>`).join('')}</div>`;
  const full = k?.keys && k.keys.length >= (k.max || 4);
  return `<section class="card" aria-labelledby="g-api">
    <div class="group-head"><div class="group-icon">${ic('key', 'icon-20')}</div>
      <div class="grow"><h2 class="group-title" id="g-api">${t('API keys')}</h2><p class="group-desc">${t('Let another device (a wall panel, another smart home hub) read and control your Zigbee devices')}</p></div></div>
    ${body}
    <p class="hint" style="padding:0 20px">${t('Address for the other device: {url}', { url: `<span class="chip-mono">http://${esc(host)}/api/v1</span>` })}</p>
    <div class="group-foot"><button class="btn btn-outline" data-action="open-key-new" ${full || !k?.keys ? 'disabled' : ''}>${ic('plus')}${t('Create key')}</button>
      ${full ? `<span class="hint">${t('At most 4 keys, delete one first')}</span>` : ''}</div>
  </section>`;
}
async function onKeyCreate() {
  const input = $('#key-label');
  const label = input.value.trim();
  if (!label) { setFieldError('key-label', t('Enter a name, e.g. Hall panel.')); input.focus(); return; }
  if (new TextEncoder().encode(label).length > 31) { setFieldError('key-label', t('Name too long (max 31 bytes)')); input.focus(); return; }
  const btn = $('#dlg [form=key-form]');
  setBusy(btn, true, t('Creating…'));
  try {
    const r = await api('POST', '/api/keys', { label });
    openDialog('key-show', { label, key: r.key });
    loadKeys();
  } catch (e) {
    setBusy(btn, false);
    setFieldError('key-label', e.message);
  }
}

/* ---------- Status LED ---------- */
const LED_MODES = [['boot', 'Boot blink'], ['status', 'Status'], ['off', 'Off']];
const LED_MODE_HINT = { boot: 'Blinks green at power-on, then stays dark', status: 'Blinks green at power-on, then shows the gateway status in colour', off: 'No power-on blink and no status colours' };
const LED_LEVELS = [['low', 'Low'], ['medium', 'Medium'], ['high', 'High']];
const LED_LEGEND = [['success', 'Steady green', 'Working normally'], ['info', 'Blue blinking', 'Pairing is open'],
  ['error', 'Red blinking', 'Lost the home WiFi'], ['warning', 'Yellow blinking', 'Broadcasting the setup WiFi']];
// Colours an RGB LED shows well; a colour set through the API that is not here gets its own swatch
const LED_COLORS = [['#00c8ff', 'Cyan'], ['#0040ff', 'Blue'], ['#b400ff', 'Purple'], ['#ff0000', 'Red'],
  ['#ffd000', 'Yellow'], ['#00ff00', 'Green'], ['#ffffff', 'White']];
function ledSwatches(key, cur, label) {
  const list = LED_COLORS.some(([v]) => v === cur) ? LED_COLORS : [...LED_COLORS, [cur, 'Custom']];
  return `<div class="swatches" role="radiogroup" aria-label="${label}">${list.map(([v, name]) =>
    `<button type="button" class="swatch" role="radio" aria-checked="${v === cur}" aria-label="${t(name)}" title="${t(name)}"
      data-action="led-set" data-${key}="${esc(v)}" style="--swatch:${esc(v)}"></button>`).join('')}</div>`;
}
function ledSeg(list, cur, key, label, disabled = false) {
  return `<div class="seg" role="group" aria-label="${label}">${list.map(([v, l]) =>
    `<button type="button" data-action="led-set" data-${key}="${v}" aria-pressed="${cur === v}" ${disabled ? 'disabled' : ''}>${t(l)}</button>`).join('')}</div>`;
}
function ledGroup(led) {
  if (!led) return ''; // C firmware: no LED control
  const legend = led.mode === 'status' ? `<div class="row row-top"><dt>${t('Colours')}</dt><dd><ul class="led-legend">${LED_LEGEND.map(([c, name, what]) =>
    `<li><span class="led-dot led-${c}" aria-hidden="true"></span><span><span class="led-name">${t(name)}</span> <span class="muted">· ${t(what)}</span></span></li>`).join('')}</ul></dd></div>` : '';
  return `<section class="card" aria-labelledby="g-led">
    <div class="group-head"><div class="group-icon">${ic('lightbulb', 'icon-20')}</div>
      <div class="grow"><h2 class="group-title" id="g-led">${t('Status light')}</h2><p class="group-desc">${t('RGB light on the board, shows that it has power')}</p></div></div>
    <dl class="rows" style="margin:0">
      <div class="row"><dt>${t('Mode')}</dt><dd>${ledSeg(LED_MODES, led.mode, 'mode', t('Mode'))}<span class="hint led-hint">${t(LED_MODE_HINT[led.mode] || '')}</span></dd></div>
      <div class="row"><dt>${t('Brightness')}</dt><dd>${ledSeg(LED_LEVELS, led.level, 'level', t('Brightness'), led.mode === 'off' && !led.activity)}</dd></div>
      ${legend}
      ${led.activity == null ? '' : `<div class="row"><dt>${t('Traffic blink')}</dt><dd>
        <button type="button" class="switch-item" role="switch" aria-checked="${led.activity}" data-action="led-activity">
          <span class="switch-text">${led.activity ? t('On') : t('Off')}</span><span class="switch" aria-hidden="true"><span class="switch-thumb"></span></span>
        </button><span class="hint led-hint">${t('Flashes each time the gateway receives or sends a Zigbee signal')}</span></dd></div>
      ${led.activity ? `<div class="row"><dt>${t('When receiving')}</dt><dd>${ledSwatches('rx_color', led.rx_color, t('When receiving'))}</dd></div>
      <div class="row"><dt>${t('When sending')}</dt><dd>${ledSwatches('tx_color', led.tx_color, t('When sending'))}</dd></div>` : ''}`}
    </dl>
    <div class="group-foot"><button class="btn btn-outline" data-action="led-identify">${ic('lightbulb')}${t('Blink to find the board')}</button></div>
  </section>`;
}
async function setLed(change, focus) {
  const prev = S.status.led;
  if (Object.entries(change).every(([k, v]) => prev[k] === v)) return;
  S.status.led = { ...prev, ...change };
  renderApp();
  $(focus || `[data-action="led-set"][data-${Object.keys(change)[0]}="${Object.values(change)[0]}"]`)?.focus();
  try {
    S.status.led = (await api('POST', '/api/led', change)).led;
  } catch (e) {
    S.status.led = prev;
    renderApp();
    toast(t('Could not save the light setting: {err}', { err: e.message }), 'err');
  }
}

/* ---------- Hub hardware ---------- */
const pct = (a, b) => (b ? Math.round((a / b) * 100) : 0);
function hwTile(icon, label, value, bar, level, sub) {
  return `<div class="hw-tile">
    <span class="metric-label">${ic(icon)}${label}</span>
    <span class="metric-value num">${value}</span>
    ${bar != null ? `<div class="progress progress-sm ${level}" role="meter" aria-label="${label}" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${Math.round(bar)}"><div class="progress-bar" style="width:${Math.min(100, Math.max(2, bar))}%"></div></div>` : ''}
    <span class="hint">${sub}</span>
  </div>`;
}
function tempTile(temp, label = t('Chip temperature')) {
  const level = temp == null ? '' : temp >= 75 ? 'is-error' : temp >= 60 ? 'is-warning' : '';
  const text = temp == null ? t('Not available') : temp >= 75 ? t('Too hot, move the board somewhere ventilated') : temp >= 60 ? t('A bit warm') : t('Normal');
  return hwTile('thermometer', label, temp == null ? '—' : `${nf1.format(temp)} °C`, temp == null ? null : (temp / 80) * 100, level, text);
}
// Zigbee devices that measure their own temperature; most do not
function zigbeeHwHtml(d) {
  if (!d.hw || d.offline) return '';
  return `<div class="field"><span class="section-label">${t('Device hardware')}</span>
    <div class="hw-stats in-dlg">${tempTile(d.hw.temp_c, t('Temperature inside'))}</div>
    <p class="hint">${t('Measured {ago}.', { ago: timeAgo(d.hw.updated_s) })}</p></div>`;
}
// Hardware of a Wi-Fi board, from its last heartbeat (every 30 s); boards with older firmware do not send it
function wifiHwHtml(d) {
  const h = d.wifi.hw;
  if (!h || d.offline) return '';
  const ram = h.heap_total && h.heap_free != null ? pct(h.heap_total - h.heap_free, h.heap_total) : null;
  const brown = h.reset_reason === 'Brownout';
  return `<div class="field"><span class="section-label">${t('Board hardware')}</span>
    <div class="hw-stats in-dlg">
      ${tempTile(h.temp_c)}
      ${h.rssi == null ? '' : hwTile('wifi', t('WiFi signal'), `${h.rssi} dBm`, Math.min(100, Math.max(0, (h.rssi + 100) * 2)), h.rssi < -75 ? 'is-warning' : '', signal(h.rssi).text)}
      ${ram == null ? '' : hwTile('memory-stick', 'RAM', `${ram} %`, ram, ram >= 85 ? 'is-warning' : '', t('{free} free / {total}', { free: fmtKB(h.heap_free), total: fmtKB(h.heap_total) }))}
      ${h.uptime_s == null ? '' : hwTile('power', t('Uptime'), fmtUptime(h.uptime_s), null, '', h.reset_reason ? t('Last boot: {why}', { why: esc(tServer(h.reset_reason)) }) : '')}
    </div>
    ${brown ? alertBox('warning', t('The board last restarted because its supply voltage dropped. Use a stronger 5 V supply or a shorter cable.')) : ''}
  </div>`;
}
function hwStats(sys) {
  const ramUsed = sys.heap_total ? pct(sys.heap_total - sys.heap_free, sys.heap_total) : null;
  const cpu = sys.cpu_pct;
  const app = sys.app_size && sys.app_partition_size ? pct(sys.app_size, sys.app_partition_size) : null;
  return `<div class="hw-stats">
    ${hwTile('cpu', 'CPU', cpu == null ? '—' : `${nf1.format(cpu)} %`, cpu, cpu >= 80 ? 'is-warning' : '', cpu == null ? t('Measuring…') : t('5-second average'))}
    ${ramUsed == null ? '' : hwTile('memory-stick', 'RAM', `${ramUsed} %`, ramUsed, ramUsed >= 85 ? 'is-warning' : '', t('{free} free / {total}', { free: fmtKB(sys.heap_free), total: fmtKB(sys.heap_total) }))}
    ${tempTile(sys.temp_c)}
    ${app == null ? '' : hwTile('hard-drive', t('Firmware partition'), `${app} %`, app, app >= 90 ? 'is-warning' : '', `${fmtMB(sys.app_size)} / ${fmtMB(sys.app_partition_size)}`)}
  </div>`;
}

/* ---------- Dialog ---------- */
function dialogEl() {
  let d = $('#dlg');
  if (!d) {
    d = document.createElement('dialog');
    d.id = 'dlg';
    d.className = 'dlg';
    d.setAttribute('aria-labelledby', 'dlg-title');
    d.addEventListener('close', () => {
      const was = S.dialog;
      S.dialog = null; S.wifi = null; S.ota = null;
      // Live updates skip the page behind the device dialog (e.g. a widget just hidden): catch up now
      if (was === 'device') renderApp();
    });
    // While firmware is uploading, don't allow accidental closing (Esc, click outside)
    d.addEventListener('cancel', (e) => {
      if (S.ota?.sending) e.preventDefault();
      else if (S.dialog === 'device' && S.editName) { e.preventDefault(); setNameEditing(false); }
    });
    d.addEventListener('click', (e) => { if (e.target === d && !S.ota?.sending) d.close(); });
    document.body.append(d);
  }
  return d;
}
function openDialog(name, arg = null) {
  const d = dialogEl();
  S.dialog = name;
  S.dialogArg = arg;
  S.editName = false;
  d.className = 'dlg' + (name === 'wifi' ? ' dlg-tall' : name === 'device' || name === 'pair' ? ' dlg-fit' : '');
  d.innerHTML = dialogHtml(name);
  if (!d.open) d.showModal();
  if (name === 'wifi') { S.wifi = newWifiState(); renderWifiPicker(); scanWifi(); }
  if (name === 'ota') { S.ota = { file: null, info: null, error: '', sending: false, sent: 0, total: 0 }; renderOta(); }
  if (name !== 'ota' && name !== 'device') d.querySelector('input')?.focus({ preventScroll: true });
}
const dlgHead = (title, desc) => `<div class="dlg-head"><div class="grow"><h2 id="dlg-title">${title}</h2>${desc ? `<p>${desc}</p>` : ''}</div>
  <button class="btn btn-ghost btn-icon" data-action="close-dialog" aria-label="${t('Close')}">${ic('x')}</button></div>`;
// Live part of the device dialog: switches, power readings (redrawn in place, without touching the name field)
function deviceLiveHtml(d) {
  if (d.wifi) return wifiLiveHtml(d);
  const eps = onoffEps(d);
  const p = d.power;
  const tile = (icon, label, value) => `<div class="metric"><span class="metric-label">${ic(icon)}${label}</span><span class="metric-value num">${value}</span></div>`;
  let html = '';
  if (d.offline) html += alertBox('error', t('The device did not respond to 3 reads in a row. Check that it has power, or that it is not too far from the nearest router.'));
  if (eps.length) {
    html += `<div class="field"><span class="section-label">${eps.length > 1 ? t('Buttons') : t('On/off')}</span>
      <div class="card list">${eps.map((e) => {
        const st = e.on == null ? t('State unknown') : e.on ? t('On') : t('Off');
        const multi = eps.length > 1;
        return `<div class="list-item"><span class="grow"><span class="title">${multi ? esc(epLabel(d, e)) : st}</span>
        <span class="sub">${multi ? `${st} · ` : ''}endpoint ${e.ep}</span></span>${switchBtn(d, e, false)}</div>`;
      }).join('')}</div></div>`;
  } else if (d.remote) {
    const l = d.remote.last, flash = S.flash?.ieee === d.ieee;
    html += `<div class="card list"><div class="list-item"><span class="item-icon${flash ? ' is-on' : ''}">${ic('circle-dot')}</span>
      <span class="grow"><span class="title">${l ? esc(pressText(l)) : t('No press yet')}</span>
      <span class="sub">${l ? timeAgo(l.ago_s) : t('Press a button on the switch to see it here')}</span></span></div></div>`;
  }
  if (d.cover) {
    html += `<div class="field"><span class="section-label">${t('Roller shutter')}</span>
      <div class="card list"><div class="list-item wrap"><span class="grow"><span class="title">${t('Open, close or stop')}</span></span>
        <div class="cover-btns" role="group" aria-label="${t('Control {name}', { name: esc(devName(d)) })}">${coverBtns(d, '')}</div></div></div></div>`;
  }
  if (d.alarm) {
    const a = d.alarm;
    if (hazardOn(d)) html += alertBox('error', t('<strong>{state}.</strong> Check the place where the sensor is right away.', { state: alarmText(d) }));
    html += `<div class="field"><span class="section-label">${t(alarmInfo(d)[1])}</span>
      <div class="card list"><div class="list-item"><span class="item-icon${hazardOn(d) ? ' is-alarm' : a.active ? ' is-on' : ''}">${ic(alarmInfo(d)[0])}</span>
      <span class="grow"><span class="title${hazardOn(d) ? ' text-destructive' : ''}">${alarmText(d)}</span><span class="sub">${a.changed_s >= 0 ? t('changed {ago}', { ago: timeAgo(a.changed_s) }) : alarmBefore(d) || t('no change since the gateway restarted')}</span></span></div></div></div>`;
    if (!a.known) html += `<p class="hint">${t('The sensor reports when its state changes. Trigger it once to see it here: open the door, touch the probes with a wet finger, or press its test button.')}</p>`;
    if (a.tamper) html += alertBox('warning', t('The sensor cover is open or it was taken off its mount.'));
    if (a.battery_low && !lowBattery(d)) html += alertBox('warning', t('The sensor battery is low, replace it soon.'));
    if (a.trouble) html += alertBox('warning', t('The sensor reports a fault. Try replacing the battery.'));
  }
  if (!eps.length && !d.remote && !d.cover && !d.alarm && d.endpoints == null && d.type === 'router') {
    html += `<p class="muted">${t('Asking the device which buttons it has…')}</p>`;
  }
  if (p) {
    html += `<div class="field"><span class="section-label">${t('Energy')}</span><div class="metrics">
        ${p.power != null ? tile('zap', t('Power'), fmtW(p.power)) : ''}
        ${p.voltage != null ? tile('plug', t('Voltage'), `${nf1.format(p.voltage)} V`) : ''}
        ${p.current != null ? tile('activity', t('Current'), `${nf3.format(p.current)} A`) : ''}
        ${p.energy != null ? tile('gauge', t('Consumed'), `${nf2.format(p.energy)} kWh`) : ''}
      </div><p class="hint">${t('Measured {ago}. The plug reports when readings change; if silent for over 1 minute, the gateway asks again.', { ago: timeAgo(p.updated_s) })}</p></div>`;
  } else if (hasMeter(d)) {
    html += `<p class="muted">${t('No power readings yet. The gateway has subscribed; the plug will report within a few minutes.')}</p>`;
  }
  return html + zigbeeHwHtml(d);
}
function wifiLiveHtml(d) {
  let html = '';
  if (d.offline) html += alertBox('error', t('The board has not been heard for over 90 seconds. Check that it has power and is in range of the WiFi.'));
  const eps = onoffEps(d);
  if (eps.length) {
    html += `<div class="field"><span class="section-label">${eps.length > 1 ? t('Relays') : t('On/off')}</span>
      <div class="card list">${eps.map((e) => {
        const st = e.on == null ? t('State unknown') : e.on ? t('On') : t('Off');
        const multi = eps.length > 1 || e.name;
        return `<div class="list-item"><span class="grow"><span class="title">${multi ? esc(epLabel(d, e)) : st}</span>
        <span class="sub">${multi ? `${st} · ` : ''}endpoint ${e.ep}</span></span>${switchBtn(d, e, false)}</div>`;
      }).join('')}</div></div>`;
  }
  const ins = [...wifiInputs(d), ...wifiSensors(d)];
  if (ins.length) {
    html += `<div class="field"><span class="section-label">${t('Inputs and sensors')}</span><div class="card list">${ins.map((x) => {
      const haz = x.hazard && x.active;
      const right = x.kind === 'ir' ? '' : WSENSOR[x.kind] ? wifiReading(x) || `<span class="muted">${t('No readings yet')}</span>` : wifiAlarmBadge(x);
      return `<div class="list-item${hasBar(x) ? ' has-bar' : ''}"><span class="item-icon${haz ? ' is-alarm' : x.active || x.on ? ' is-on' : ''}">${ic((WSENSOR[x.kind] || ALARM[x.kind])[0])}</span>
        <span class="grow"><span class="title">${esc(wifiEpLabel(d, x))}</span><span class="sub">endpoint ${x.ep}${x.pm25 != null ? ` · ${pmLevelHtml(x.pm25)}${pmMore(x)}` : ''}${x.tamper ? ` · ${t('cover open')}` : ''}${x.battery_low ? ` · ${t('battery low')}` : ''}</span></span>${right}${wifiBar(d, x)}</div>`;
    }).join('')}</div></div>`;
  }
  if (!eps.length && !ins.length) html += `<p class="muted">${t('The board has not said what it can do yet.')}</p>`;
  return html + wifiHwHtml(d);
}
const viaHtml = (d) => (d.parent == null ? `<span class="muted">${t('Unknown, wait for the next map scan')}</span>` : d.parent === 0 ? t('Directly to the gateway') : t('Via {name}', { name: esc(nodeName(d.parent)) }));
// "Connection" section of a battery device: its parent, and the progress / outcome of "pick parent again"
function connHtml(d) {
  const j = d.rejoin;
  const name = (a) => (a == null ? t('unknown') : a === 0 ? t('the gateway') : esc(nodeName(a)));
  const pick = `<button type="button" class="btn btn-outline btn-sm" data-action="open-rejoin" data-ieee="${esc(d.ieee)}">${ic('refresh')}${t('Pick parent again')}</button>`;
  const stop = `<button type="button" class="btn btn-ghost btn-sm" data-action="cancel-rejoin" data-ieee="${esc(d.ieee)}">${t('Stop waiting')}</button>`;
  let sub = t('Moved it? Ask it to pick the closest parent again.'), btn = pick, status = '';
  if (j?.phase === 'waiting') {
    sub = spinnerLabel(t('Waiting for the device to wake up…'));
    btn = stop;
    status = alertBox('info', t('The gateway sends the request as soon as it hears from the device. Press its button briefly (do not hold it) to wake it now.'));
  } else if (j?.phase === 'sent') {
    sub = spinnerLabel(t('Request delivered, waiting for it to join again…'));
    btn = stop;
    if (j.tries > 1) status = alertBox('info', t('Sent {n} times: the device kept talking without joining again. Trying again when it next wakes up.', { n: j.tries }));
  } else if (j?.phase === 'joined') {
    sub = spinnerLabel(t('Joined again, finding out which device it connects through…'));
    btn = '';
  } else if (j?.phase === 'done') {
    status = j.to == null ? alertBox('success', t('Back on the network. Its new parent shows after the next map scan.'))
      : j.from != null && j.to === j.from ? alertBox('info', t('Still connects through {name}: that is still the best signal it hears.', { name: name(j.to) }))
      : alertBox('success', t('Now connects through {to} (was {from}).', { to: name(j.to), from: name(j.from) }));
  } else if (j?.phase === 'failed') {
    status = alertBox('warning', esc(tServer(j.error || '')));
  }
  return `<span class="section-label">${t('Connection')}</span>
    <div class="card list"><div class="list-item wrap">
      <span class="grow"><span class="title">${viaHtml(d)}</span><span class="sub">${sub}</span></span>${btn}
    </div></div>${status}`;
}
function refreshDeviceLive() {
  const d = (S.devices || []).find((x) => x.ieee === S.dialogArg);
  const conn = $('#dev-conn');
  if (conn && d) conn.innerHTML = connHtml(d);
  const box = $('#dev-live');
  // Not while the user drags the position slider
  if (box && d) box.innerHTML = deviceLiveHtml(d);
}
// Display name: shown as text; the input only appears after pressing Edit
function nameViewHtml(d) {
  return `<span class="section-label">${t('Display name')}</span>
    <div class="card list"><div class="list-item"><span class="grow"><span class="title">${d.name ? esc(d.name) : `<span class="muted">${t('Not named, using the model name')}</span>`}</span></span>
      <button type="button" class="btn btn-outline btn-sm" data-action="edit-name">${ic('pencil')}${t('Edit')}</button></div></div>`;
}
function nameEditHtml(d) {
  return `<label class="label" for="dev-name">${t('Display name')}</label>
    <input class="input" id="dev-name" name="name" maxlength="31" autocomplete="off" value="${esc(d.name)}" placeholder="${esc(d.model || t('e.g. Living room plug'))}" aria-describedby="dev-name-hint">
    <p class="hint" id="dev-name-hint">${t('e.g. Living room plug. Up to 31 bytes (about 15 accented characters).')}</p>
    <div id="form-error"></div>`;
}
const devFootHtml = (editing, d) => editing
  ? `<button type="button" class="btn btn-outline" data-action="cancel-name">${t('Cancel')}</button>
    <button class="btn btn-primary" type="submit" form="device-form">${t('Save name')}</button>`
  : `${d?.wifi ? `<button class="btn btn-ghost foot-start text-destructive" data-action="open-wdev-remove">${ic('trash')}${t('Remove')}</button>` : ''}<button class="btn btn-outline" data-action="close-dialog">${t('Close')}</button>`;
function setNameEditing(on) {
  const d = (S.devices || []).find((x) => x.ieee === S.dialogArg);
  const box = $('#dev-name-box'), foot = $('#dev-foot');
  if (!d || !box || !foot) return;
  S.editName = on;
  box.innerHTML = on ? nameEditHtml(d) : nameViewHtml(d);
  foot.innerHTML = devFootHtml(on, d);
  if (on) { const i = $('#dev-name'); i.focus(); i.select(); } else box.querySelector('button')?.focus();
}
function endpointRows(d) {
  if (!d.endpoints?.length) return '';
  const chips = (list) => list.map((c) => `<span class="chip-mono" title="${hex4(c)}">${CLUSTERS[c] ? esc(t(CLUSTERS[c])) : hex4(c)}</span>`).join('');
  return d.endpoints.map((e) => `<div class="row"><dt>Endpoint ${e.ep}</dt><dd class="cl-list">${chips(e.in) || `<span class="muted">${t('No input clusters')}</span>`}${e.out.length ? `<span class="muted">${t('out:')}</span>${chips(e.out)}` : ''}</dd></div>`).join('');
}
// The name it has in the device list; the address only until the list knows it
function joinName(j) {
  const d = (S.devices || []).find((x) => x.ieee === j.ieee);
  return d && (d.name || d.model) ? `<strong>${esc(devName(d))}</strong>` : `<span class="mono">${hex4(j.short_addr)}</span>`;
}
function dialogHtml(name) {
  if (name === 'pair') {
    const joins = S.status?.zigbee?.recent_joins || [];
    const fresh = joins.filter((j) => j.ago_s < 600);
    return `${dlgHead(t('Pair device'))}
      <div class="dlg-body">
        <div id="pair-state">${pairStateHtml()}</div>
        ${fresh.length ? `<div class="field">
          <span class="section-label">${t('Devices joined in the last 10 minutes')}</span>
          <div class="pair-joins">${fresh.map((j) => `<span class="badge badge-success">${joinName(j)}<span>${timeAgo(j.ago_s)}</span></span>`).join('')}</div>
        </div>` : ''}
        <div class="field">
          <span class="section-label">${t('How to put a device into pairing mode')}</span>
          <ol class="howto">
            <li>${t('<strong>Plugs, switches:</strong> hold the button for 5–10 seconds until the light blinks fast.')}</li>
            <li>${t('<strong>Battery sensors:</strong> hold the reset button (often needs a pin) for about 5 seconds.')}</li>
            <li>${t('<strong>Bulbs:</strong> switch the light on and off 5–6 times in a row until it blinks.')}</li>
          </ol>
          <p class="hint">${t('Devices paired with a Tuya gateway leave the Tuya app after the reset.')}</p>
        </div>
      </div>
      <div class="dlg-foot">${pairFootHtml()}</div>`;
  }
  if (name === 'wifi') {
    return `${dlgHead(t('Change WiFi network'), t('The gateway will leave the current network and join the new one. Zigbee devices are not affected.'))}
      <form class="dlg-body" id="wifi-form" novalidate><div id="wifi-picker" class="stack"></div></form>
      <div class="dlg-foot"><button class="btn btn-outline" data-action="close-dialog">${t('Cancel')}</button>
        <button class="btn btn-primary" type="submit" form="wifi-form">${t('Connect')}</button></div>`;
  }
  if (name === 'password') {
    return `${dlgHead(t('Change password'), t('Other browsers that are signed in will have to sign in again.'))}
      <form class="dlg-body" id="password-form" novalidate>
        ${passwordField({ id: 'cp', label: t('Current password') })}
        ${passwordField({ id: 'np', label: t('New password'), autocomplete: 'new-password', hint: t('At least 8 characters.') })}
        ${passwordField({ id: 'np2', label: t('Confirm new password'), autocomplete: 'new-password' })}
        <div id="form-error"></div>
      </form>
      <div class="dlg-foot"><button class="btn btn-outline" data-action="close-dialog">${t('Cancel')}</button>
        <button class="btn btn-primary" type="submit" form="password-form">${t('Change password')}</button></div>`;
  }
  if (name === 'device') {
    const d = (S.devices || []).find((x) => x.ieee === S.dialogArg);
    if (!d) return `${dlgHead(t('Device not found'), t('The device may have left the network.'))}<div class="dlg-foot"><button class="btn btn-primary" data-action="close-dialog">${t('Close')}</button></div>`;
    if (d.wifi) return wifiDialogHtml(d);
    const l = lqiLevel(d.lqi);
    const via = viaHtml(d);
    const v = sensorNow(d);
    const tile = (icon, label, value, extra = '') => `<div class="metric"><span class="metric-label">${ic(icon)}${label}</span><span class="metric-value num">${value}</span>${extra}</div>`;
    const readings = isClimate(d) || v ? `<div class="field">
          <span class="section-label">${t('Readings')}</span>
          ${v ? `<div class="metrics${v.old ? ' is-old' : ''}">
            ${v.temperature != null ? tile('thermometer', t('Temperature'), `${nf1.format(v.temperature)} °C`) : ''}
            ${v.humidity != null ? tile('droplet', t('Humidity'), `${nf0.format(v.humidity)} %`) : ''}
            ${v.battery != null || v.voltage != null ? tile(lowBattery(d) ? 'battery-low' : 'battery', t('Battery'), v.battery != null ? `${nf0.format(v.battery)} %` : `${nf1.format(v.voltage)} V`, lowBattery(d) ? `<span class="badge badge-warning">${t('Battery low')}</span>` : v.voltage != null && v.battery != null ? `<span class="muted num">${nf1.format(v.voltage)} V</span>` : '') : ''}
          </div>
          <p class="hint">${v.old ? t('Readings from before the gateway restarted. They update when the sensor reports again.') : !(v.updated_s >= 0) ? '' : d.remote ? t('Updated {ago}.', { ago: timeAgo(v.updated_s) }) : t('Updated {ago}. The sensor reports when readings change, usually every few minutes.', { ago: timeAgo(v.updated_s) })}</p>`
          : `<p class="muted">${t('No readings yet. The gateway has subscribed; the sensor will report within a few minutes.')}</p>`}
        </div>` : '';
    return `${dlgHead(esc(devName(d)), d.interviewed ? esc([d.manufacturer, d.model].filter(Boolean).join(' · ')) : t('Could not read the manufacturer and model yet'))}
      <form class="dlg-body" id="device-form" novalidate>
        <div id="dev-live" class="stack">${deviceLiveHtml(d)}</div>
        ${ruleOwner(d) ? `<div id="dev-actions" class="field">${actionsHtml(d)}</div>` : ''}
        ${readings}
        ${deviceWidgets(d).length ? `<div class="field" id="dev-widgets">${widgetVisHtml(d)}</div>` : ''}
        <div class="field" id="dev-name-box">${nameViewHtml(d)}</div>
        ${d.type === 'end_device' ? `<div id="dev-conn" class="field">${connHtml(d)}</div>` : ''}
        <div class="field">
          <span class="section-label">${t('Technical details')}</span>
          <dl class="rows card" style="margin:0">
            <div class="row"><dt>${t('Signal')}</dt><dd>${signalBadge(d.lqi)}${d.lqi != null ? `<span class="muted num">LQI ${d.lqi}/255${d.rssi != null ? `, ${d.rssi} dBm` : ''}${S.map?.scanned_ago_s >= 0 ? t(', measured {ago}', { ago: timeAgo(S.map.scanned_ago_s) }) : ''}</span>` : ''}</dd></div>
            <div class="row"><dt>${t('Connects via')}</dt><dd>${via}</dd></div>
            ${devKind(d) ? `<div class="row"><dt>${t('Function')}</dt><dd>${devKind(d)}</dd></div>` : ''}
            <div class="row"><dt>${t('Type')}</dt><dd>${d.type === 'router' ? t('Router (mains powered, relays signal)') : d.type === 'end_device' ? t('End device') : `<span class="muted">${t('Unknown')}</span>`}</dd></div>
            <div class="row"><dt>${t('Power source')}</dt><dd>${POWER[d.power_source & 0x7f] ? t(POWER[d.power_source & 0x7f]) : `<span class="muted">${t('Unknown')}</span>`}</dd></div>
            <div class="row"><dt>${t('Manufacturer')}</dt><dd>${d.manufacturer ? `<span class="chip-mono">${esc(d.manufacturer)}</span>` : `<span class="muted">${t('Unknown')}</span>`}</dd></div>
            <div class="row"><dt>Model</dt><dd>${d.model ? `<span class="chip-mono">${esc(d.model)}</span>` : `<span class="muted">${t('Unknown')}</span>`}</dd></div>
            <div class="row"><dt>${t('Last seen')}</dt><dd>${lastSeen(d)}</dd></div>
            <div class="row"><dt>IEEE</dt><dd><span class="chip-mono">${esc(d.ieee)}</span></dd></div>
            <div class="row"><dt>${t('Network address')}</dt><dd><span class="chip-mono">${hex4(d.short_addr)}</span></dd></div>
            ${endpointRows(d)}
          </dl>
        </div>
      </form>
      <div class="dlg-foot" id="dev-foot">${devFootHtml(false)}</div>`;
  }
  if (name === 'wpair') {
    return `${dlgHead(t('Add Wi-Fi device'), t('Boards on your WiFi that run the gateway’s device firmware ask to join here'))}
      <div class="dlg-body">
        <div id="wpair-state">${wpairStateHtml()}</div>
        <div class="field"><span class="section-label">${t('Asking to join')}</span><div id="wpair-list">${wpairListHtml()}</div></div>
        <div class="field">
          <span class="section-label">${t('How to add a board')}</span>
          <ol class="howto">
            <li>${t('Set up the board’s WiFi first: a new board opens its own WiFi “zgw-dev-…”; join it with a phone and pick your home WiFi.')}</li>
            <li>${t('Press “Look for devices”. A board that is not paired asks to join every 2 seconds.')}</li>
            <li>${t('Check the address matches the label or the board’s setup page, then press Accept.')}</li>
          </ol>
          <p class="hint">${t('A board already paired with another gateway: hold its button for 10 seconds to make it forget the old pairing.')}</p>
        </div>
      </div>
      <div class="dlg-foot" id="wpair-foot">${wpairFootHtml()}</div>`;
  }
  if (name === 'wdev-remove') {
    const d = (S.devices || []).find((x) => x.ieee === S.dialogArg);
    return `${dlgHead(t('Remove {name}?', { name: esc(d ? devName(d) : t('this device')) }), t('The board forgets this gateway and asks to join again. Its widgets and name are deleted.'))}
      <div class="dlg-foot"><button class="btn btn-outline" data-action="close-dialog">${t('Cancel')}</button>
        <button class="btn btn-destructive" data-action="wdev-remove">${ic('trash')}${t('Remove')}</button></div>`;
  }
  if (name === 'ota') {
    const fw = S.status?.firmware || {};
    return `${dlgHead(t('Update firmware'), t('Zigbee devices and settings are kept, no need to pair again.'))}
      <form class="dlg-body" id="ota-form" novalidate>
        <dl class="rows card" style="margin:0">
          <div class="row"><dt>${t('Running')}</dt><dd><span class="chip-mono">${esc(fw.version || '—')}</span><span class="muted">build ${esc(fw.build || '—')}</span></dd></div>
        </dl>
        <div id="ota-body" class="stack"></div>
      </form>
      <div class="dlg-foot" id="ota-foot"></div>`;
  }
  if (name === 'rejoin') {
    const d = (S.devices || []).find((x) => x.ieee === S.dialogArg);
    return `${dlgHead(t('Pick parent again for {name}?', { name: esc(d ? devName(d) : t('this device')) }), t('The device leaves the network and joins again right away through the closest gateway or plug. No need to pair again.'))}
      <div class="dlg-body">
        ${alertBox('info', t('A battery device only receives the command while it is awake. The gateway waits and sends it as soon as it hears from the device; press its button briefly (do not hold it) to wake it now.'))}
        <p class="hint">${t('A few older devices ignore the “join again” part and stay out of the network. If it has not come back after 10 minutes, pair it again.')}</p>
      </div>
      <div class="dlg-foot"><button class="btn btn-outline" data-action="close-dialog">${t('Cancel')}</button>
        <button class="btn btn-primary" data-action="rejoin">${ic('refresh')}${t('Send command')}</button></div>`;
  }
  if (name === 'move-channel') {
    const from = S.status?.zigbee?.channel;
    const sleepers = (S.devices || []).filter((d) => d.type === 'end_device').length;
    return `${dlgHead(t('Move the network to channel {ch}?', { ch: S.dialogArg }), t('Plugs and repeaters follow right away. Battery devices are told one by one when they wake up, then the whole network moves.'))}
      <div class="dlg-body">
        ${sleepers ? alertBox('info', t('Wake each battery device by pressing its button briefly (do not hold it). One that does not wake up within 2 hours may need pairing again.')) : ''}
        <p class="hint">${t('If no battery device shows up on the new channel, the gateway goes back to channel {ch} on its own.', { ch: from })}</p>
      </div>
      <div class="dlg-foot"><button class="btn btn-outline" data-action="close-dialog">${t('Cancel')}</button>
        <button class="btn btn-primary" data-action="move-channel">${t('Start moving')}</button></div>`;
  }
  if (name === 'key-new') {
    return `${dlgHead(t('Create API key'), t('The key lets the other device read and control Zigbee devices. It cannot change WiFi, the password or the firmware.'))}
      <form class="dlg-body" id="key-form" novalidate>
        <div class="field">
          <label class="label" for="key-label">${t('Name')}</label>
          <input class="input" id="key-label" maxlength="31" autocomplete="off" placeholder="${t('e.g. Hall panel')}" aria-describedby="key-label-hint">
          <p class="hint" id="key-label-hint">${t('Which device will use it, so you know what to delete later.')}</p>
        </div>
      </form>
      <div class="dlg-foot"><button class="btn btn-outline" data-action="close-dialog">${t('Cancel')}</button>
        <button class="btn btn-primary" type="submit" form="key-form">${t('Create key')}</button></div>`;
  }
  if (name === 'key-show') {
    const a = S.dialogArg;
    return `${dlgHead(t('Key for {name}', { name: esc(a.label) }), t('Copy it into the other device now. The gateway does not show it again.'))}
      <div class="dlg-body">
        <div class="field">
          <label class="label" for="key-value">${t('API key')}</label>
          <textarea class="input mono" id="key-value" rows="2" readonly spellcheck="false" style="resize:none;height:auto;word-break:break-all;line-height:1.5">${esc(a.key)}</textarea>
        </div>
        ${alertBox('warning', t('Anyone on your home network with this key can switch your devices. If it leaks, delete it and create a new one.'))}
      </div>
      <div class="dlg-foot"><button class="btn btn-outline" data-action="copy-key">${ic('copy')}${t('Copy')}</button>
        <button class="btn btn-primary" data-action="close-dialog">${t('Done')}</button></div>`;
  }
  if (name === 'key-delete') {
    const x = S.keys?.keys?.find((k) => k.id === S.dialogArg);
    return `${dlgHead(t('Delete key {name}?', { name: esc(x?.label || S.dialogArg) }), t('The device using it loses access right away.'))}
      <div class="dlg-foot"><button class="btn btn-outline" data-action="close-dialog">${t('Cancel')}</button>
        <button class="btn btn-destructive" data-action="key-delete">${ic('trash')}${t('Delete')}</button></div>`;
  }
  if (name === 'reboot') {
    return `${dlgHead(t('Restart the gateway?'), t('Takes about 10 seconds. The Zigbee network and paired devices are kept, no need to pair again.'))}
      <div class="dlg-foot"><button class="btn btn-outline" data-action="close-dialog">${t('Cancel')}</button>
        <button class="btn btn-primary" data-action="reboot">${ic('power')}${t('Restart')}</button></div>`;
  }
  return '';
}
/* ---------- Firmware update ---------- */
const fmtMB = (b) => `${(b / 1048576).toLocaleString(LOCALE(), { maximumFractionDigits: 2 })} MB`;
// Read the start of the .bin file: ESP image header (24 bytes) + segment header (8 bytes) + esp_app_desc_t
async function readFwInfo(file) {
  const b = new Uint8Array(await file.slice(0, 256).arrayBuffer());
  if (b.length < 256 || b[0] !== 0xe9) return { error: t('This file is not ESP32 firmware. Choose zigbee_gateway.bin from the firmware-rs/build folder.') };
  const dv = new DataView(b.buffer);
  if (dv.getUint32(32, true) !== 0xabcd5432) return { error: t('The firmware file has no version information, it may be corrupted.') };
  const str = (off, len) => new TextDecoder().decode(b.subarray(off, off + len)).replace(/\0.*$/s, '');
  return { version: str(48, 32), project: str(80, 32), time: str(112, 16), date: str(128, 16) };
}
function renderOta() {
  const o = S.ota;
  const body = $('#ota-body'), foot = $('#ota-foot');
  if (!o || !body) return;
  const pct = o.total ? Math.round((o.sent / o.total) * 100) : 0;
  let html = `<div class="field">
      <span class="label" id="ota-file-label">${t('Firmware file')}</span>
      <label class="file-pick${o.sending ? ' disabled' : ''}">
        <input class="sr-only" type="file" id="ota-file" accept=".bin" ${o.sending ? 'disabled' : ''} aria-labelledby="ota-file-label" aria-describedby="ota-file-hint">
        <span class="file-btn">${ic('upload')}${o.file ? t('Choose another file') : t('Choose file')}</span>
        <span class="file-name${o.file ? '' : ' muted'}">${o.file ? esc(o.file.name) : t('No file chosen')}</span>
      </label>
      <p class="hint" id="ota-file-hint">${t('The <span class="mono">zigbee_gateway.bin</span> file in the <span class="mono">firmware-rs/build</span> folder, after running <span class="mono">tools/build.sh</span>.')}</p>
    </div>`;
  if (o.file && o.info && !o.info.error) {
    html += `<dl class="rows card" style="margin:0">
        <div class="row"><dt>${t('New version')}</dt><dd><span class="chip-mono">${esc(o.info.version)}</span><span class="muted">build ${esc(o.info.date)} ${esc(o.info.time)}</span></dd></div>
        <div class="row"><dt>${t('Size')}</dt><dd class="num">${fmtMB(o.file.size)}</dd></div>
      </dl>`;
  }
  if (o.sending) {
    const label = o.sent < o.total ? t('Uploading {pct}%', { pct }) : t('Verifying and writing firmware…');
    html += `<div class="field" aria-live="polite">
        <div class="progress-meta"><span>${label}</span><span class="muted num">${fmtMB(o.sent)} / ${fmtMB(o.total)}</span></div>
        <div class="progress" role="progressbar" aria-label="${t('Firmware upload progress')}" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${pct}"><div class="progress-bar" style="width:${pct}%"></div></div>
        <p class="hint">${t('Keep this page open until it finishes, about 30 seconds.')}</p>
      </div>`;
  }
  if (o.error) html += alertBox('error', esc(o.error));
  else if (o.info?.error) html += alertBox('error', esc(o.info.error));
  else if (!o.sending) html += alertBox('info', t('The gateway restarts after flashing. If the new version fails at boot, the gateway rolls back to the current version.'));
  const keep = $('#ota-file')?.files;
  body.innerHTML = html;
  if (keep?.length) $('#ota-file').files = keep;
  const ready = o.file && o.info && !o.info.error;
  foot.innerHTML = `<button class="btn btn-outline" data-action="close-dialog" ${o.sending ? 'disabled' : ''}>${t('Cancel')}</button>
    <button class="btn btn-primary" type="submit" form="ota-form" ${ready && !o.sending ? '' : 'disabled'}>${o.sending ? spinnerLabel(t('Updating…')) : `${ic('upload')}${t('Flash firmware')}`}</button>`;
}
async function onOtaFile(input) {
  const o = S.ota;
  const file = input.files[0] || null;
  o.file = file; o.info = null; o.error = '';
  if (file) {
    const max = S.status?.system?.app_partition_size || 4 * 1048576;
    if (file.size > max) o.info = { error: t('The file is {size}, larger than the gateway’s {max} of free space.', { size: fmtMB(file.size), max: fmtMB(max) }) };
    else {
      try { o.info = await readFwInfo(file); } catch { o.info = { error: t('Could not read the file, choose it again.') }; }
      const cur = S.status?.firmware;
      if (!o.info.error && o.info.project && cur?.project && o.info.project !== cur.project) o.info = { error: t('This is “{project}” firmware, not firmware for this gateway.', { project: o.info.project }) };
    }
  }
  renderOta();
}
function onOtaSubmit() {
  const o = S.ota;
  if (!o?.file || !o.info || o.info.error || o.sending) return;
  const prev = { ...(S.status?.firmware || {}) };
  o.sending = true; o.sent = 0; o.total = o.file.size; o.error = '';
  renderOta();
  const xhr = new XMLHttpRequest();
  xhr.open('POST', '/api/ota');
  xhr.setRequestHeader('X-Requested-With', 'zgw');
  xhr.setRequestHeader('Content-Type', 'application/octet-stream');
  let last = 0;
  xhr.upload.onprogress = (e) => {
    if (!S.ota) return;
    S.ota.sent = e.loaded;
    if (Date.now() - last > 150 || e.loaded === e.total) { last = Date.now(); renderOta(); }
  };
  const fail = (msg) => { if (!S.ota) return; S.ota.sending = false; S.ota.error = msg; renderOta(); };
  xhr.onerror = () => fail(t('Lost connection to the gateway during upload. The old firmware is still running, try again.'));
  xhr.onload = () => {
    let data = null;
    try { data = JSON.parse(xhr.responseText); } catch { /* no body */ }
    if (xhr.status === 401) { S.session = { ...(S.session || {}), authenticated: false }; render(); return; }
    if (xhr.status !== 200) return fail(t('Could not flash: {err}', { err: tServer(data?.error) || `HTTP ${xhr.status}` }));
    S.ota.sending = false;
    $('#dlg').close();
    S.rebooting = true;
    renderApp();
    toast(t('Firmware flashed, the gateway is restarting'));
    setTimeout(() => waitBack(prev), 5000);
  };
  xhr.send(o.file);
}

function wifiDialogHtml(d) {
  const w = d.wifi;
  const kinds = (w.eps || []).map((e) => `<span class="chip-mono">${e.ep}: ${esc(WKIND(e.kind))}</span>`).join('');
  return `${dlgHead(esc(devName(d)), esc([t('Wi-Fi device'), d.model].filter(Boolean).join(' · ')))}
    <form class="dlg-body" id="device-form" novalidate>
      <div id="dev-live" class="stack">${deviceLiveHtml(d)}</div>
      ${deviceWidgets(d).length ? `<div class="field" id="dev-widgets">${widgetVisHtml(d)}</div>` : ''}
      <div class="field" id="dev-name-box">${nameViewHtml(d)}</div>
      <div class="field">
        <span class="section-label">${t('Technical details')}</span>
        <dl class="rows card" style="margin:0">
          <div class="row"><dt>${t('Connection')}</dt><dd>${wifiBadge()}${d.offline ? `<span class="badge badge-error">${t('Offline')}</span>` : ''}</dd></div>
          <div class="row"><dt>${t('IP address')}</dt><dd>${w.ip ? `<span class="chip-mono">${esc(w.ip)}</span>` : `<span class="muted">${t('Unknown')}</span>`}</dd></div>
          <div class="row"><dt>${t('Last seen')}</dt><dd>${lastSeen(d)}</dd></div>
          <div class="row"><dt>Model</dt><dd>${d.model ? `<span class="chip-mono">${esc(d.model)}</span>` : `<span class="muted">${t('Unknown')}</span>`}</dd></div>
          <div class="row"><dt>${t('Firmware')}</dt><dd>${w.fw ? `<span class="chip-mono">${esc(w.fw)}</span>` : `<span class="muted">${t('Unknown')}</span>`}</dd></div>
          <div class="row"><dt>MAC</dt><dd><span class="chip-mono">${esc(w.mac)}</span></dd></div>
          <div class="row"><dt>IEEE</dt><dd><span class="chip-mono">${esc(d.ieee)}</span></dd></div>
          <div class="row"><dt>${t('Endpoints')}</dt><dd class="cl-list">${kinds || `<span class="muted">${t('None')}</span>`}</dd></div>
        </dl>
      </div>
    </form>
    <div class="dlg-foot" id="dev-foot">${devFootHtml(false, d)}</div>`;
}
/* ---------- Add Wi-Fi device ---------- */
const WKIND = (k) => (k === 'switch' ? t('relay') : WSENSOR[k] ? t(WSENSOR[k][1]) : ALARM[k] ? t(ALARM[k][1]) : k);
function wpairStateHtml() {
  const left = wpairLeft(), total = S.wpair?.total || 120;
  const C = 2 * Math.PI * 28;
  return left
    ? `<div class="countdown" role="status">
        <div class="countdown-ring"><svg viewBox="0 0 64 64" aria-hidden="true"><circle class="track" cx="32" cy="32" r="28"/><circle class="bar" cx="32" cy="32" r="28" stroke-dasharray="${C.toFixed(1)}" stroke-dashoffset="${(C * (1 - left / total)).toFixed(1)}" data-wring/></svg>${ic('wifi', 'icon-24')}</div>
        <div><div class="countdown-time" data-wcountdown>${fmtClock(left)}</div><p class="muted">${t('Looking for boards on your WiFi')}</p></div>
      </div>`
    : `<div class="countdown" style="background:var(--muted)">
        <div class="countdown-ring"><svg viewBox="0 0 64 64" aria-hidden="true"><circle class="track" cx="32" cy="32" r="28" style="stroke:var(--border)"/></svg>${ic('wifi', 'icon-24 muted')}</div>
        <div><div class="countdown-time muted">${t('Not looking')}</div><p class="muted">${t('Press “Look for devices” to see boards asking to join')}</p></div>
      </div>`;
}
function wpairListHtml() {
  const w = S.wpair;
  if (w?.error) return alertBox('error', t('Could not load the list: {err}', { err: esc(w.error) }));
  if (!w?.cands) return `<span class="skeleton" style="display:block;height:56px"></span>`;
  if (!w.cands.length) {
    return `<p class="muted">${wpairLeft() ? spinnerLabel(t('No board yet. Power on the board, it asks to join within a few seconds.')) : t('Boards asking to join show up here while the gateway is looking.')}</p>`;
  }
  return `<div class="card list">${w.cands.map((c) => {
    const busy = w.busy === c.mac;
    const what = c.eps.length ? c.eps.map((e) => WKIND(e.kind)).join(', ') : t('No functions reported');
    return `<div class="list-item"><span class="item-icon">${ic('wifi')}</span>
      <span class="grow"><span class="title">${esc(c.model || t('Wi-Fi device'))}${c.paired ? ` <span class="badge">${t('Paired before')}</span>` : ''}</span>
        <span class="sub"><span class="mono">${esc(c.mac)}</span> · <span class="num">${esc(c.ip)}</span></span>
        <span class="sub">${esc(what)}</span></span>
      <button type="button" class="btn btn-primary btn-sm" data-action="wdev-accept" data-mac="${esc(c.mac)}" ${w.busy ? 'disabled' : ''} ${busy ? 'aria-busy="true"' : ''}>${busy ? spinnerLabel(t('Adding…')) : `${ic('check')}${t('Accept')}`}</button>
    </div>`;
  }).join('')}</div>`;
}
function wpairFootHtml() {
  return wpairLeft()
    ? `<button class="btn btn-outline" data-action="wpair-stop">${t('Stop looking')}</button><button class="btn btn-primary" data-action="close-dialog">${t('Done')}</button>`
    : `<button class="btn btn-outline" data-action="close-dialog">${t('Close')}</button><button class="btn btn-primary" data-action="wpair-start">${ic('wifi')}${t('Look for devices')}</button>`;
}
function refreshWpair() {
  if (S.dialog !== 'wpair') return;
  const st = $('#wpair-state'), list = $('#wpair-list'), foot = $('#wpair-foot');
  if (st) st.innerHTML = wpairStateHtml();
  if (list && !list.contains(document.activeElement)) list.innerHTML = wpairListHtml();
  if (foot && !foot.contains(document.activeElement)) foot.innerHTML = wpairFootHtml();
}
let wpairLoading = false;
async function loadWpair() {
  if (wpairLoading) return;
  wpairLoading = true;
  try {
    const r = await api('GET', '/api/wdev');
    S.wpair = { ...(S.wpair || {}), cands: r.candidates || [], total: r.pair_total_s, error: '' };
    S.wpairUntil = r.pair_left_s ? Date.now() + r.pair_left_s * 1000 : 0;
  } catch (e) { S.wpair = { ...(S.wpair || {}), error: e.message }; }
  wpairLoading = false;
  refreshWpair();
  if (S.route === 'devices' && !S.dialog) renderApp();
}
async function setWpair(seconds, btn) {
  setBusy(btn, true, seconds ? t('Opening…') : t('Stopping…'));
  try {
    const r = await api('POST', '/api/wdev/pair', { seconds });
    S.wpairUntil = r.pair_left_s ? Date.now() + r.pair_left_s * 1000 : 0;
    if (!seconds && S.wpair) S.wpair.cands = [];
  } catch (e) {
    toast(t('Could not start looking: {err}', { err: e.message }), 'err');
  }
  refreshWpair();
  loadWpair();
}

// Where a new device can join: routers that confirmed (plugs, repeaters), so it need not be next to the gateway
function pairWhereHtml() {
  const { permit_asked: asked = 0, permit_on: on = [] } = S.status?.zigbee || {};
  if (!asked) return '';
  return `<p>${on.length ? t('Ready on {n} plugs and repeaters. Keep the device near any of them, not necessarily the gateway.', { n: on.length }) : t('Opening on plugs and repeaters…')}</p>`;
}
function pairStateHtml() {
  const left = permitLeft();
  const total = S.status?.zigbee?.permit_total_s || 180;
  const C = 2 * Math.PI * 28;
  const off = left ? C * (1 - left / total) : C;
  return left
    ? `<div class="countdown" role="status">
        <div class="countdown-ring"><svg viewBox="0 0 64 64" aria-hidden="true"><circle class="track" cx="32" cy="32" r="28"/><circle class="bar" cx="32" cy="32" r="28" stroke-dasharray="${C.toFixed(1)}" stroke-dashoffset="${off.toFixed(1)}" data-ring/></svg>${ic('radar', 'icon-24')}</div>
        <div><div class="countdown-time" data-countdown>${fmtClock(left)}</div><p class="muted">${t('Pairing is open, reset the device now')}</p>${pairWhereHtml()}</div>
      </div>`
    : `<div class="countdown" style="background:var(--muted)">
        <div class="countdown-ring"><svg viewBox="0 0 64 64" aria-hidden="true"><circle class="track" cx="32" cy="32" r="28" style="stroke:var(--border)"/></svg>${ic('radar', 'icon-24 muted')}</div>
        <div><div class="countdown-time muted">${t('Closed')}</div><p class="muted">${t('Press “Open pairing for 3 min” to add devices')}</p></div>
      </div>`;
}
function pairFootHtml() {
  return permitLeft()
    ? `<button class="btn btn-outline" data-action="stop-permit">${t('Stop pairing')}</button><button class="btn btn-primary" data-action="close-dialog">${t('Done')}</button>`
    : `<button class="btn btn-outline" data-action="close-dialog">${t('Close')}</button><button class="btn btn-primary" data-action="start-permit">${ic('radar')}${t('Open pairing for 3 min')}</button>`;
}
function refreshPairDialog() {
  if (S.dialog !== 'pair') return;
  const d = $('#dlg');
  const body = d.querySelector('.dlg-body');
  const scroll = body?.scrollTop || 0;
  d.innerHTML = dialogHtml('pair');
  d.querySelector('.dlg-body').scrollTop = scroll;
}

/* ---------- Actions ---------- */
async function setPermit(seconds, btn) {
  setBusy(btn, true, seconds ? t('Opening…') : t('Stopping…'));
  try {
    const r = await api('POST', '/api/zigbee/permit', { seconds });
    applyPermit(r.permit_join_s, r.permit_total_s, r);
    toast(!seconds ? t('Pairing stopped') : t('Pairing open for 3 minutes'));
  } catch (e) {
    setBusy(btn, false);
    toast(seconds ? t('Could not open pairing: {err}', { err: e.message }) : t('Could not stop pairing: {err}', { err: e.message }), 'err');
  }
}
function applyPermit(left, total, where) {
  S.permitUntil = left ? Date.now() + left * 1000 : 0;
  if (S.status?.zigbee) { S.status.zigbee.permit_join_s = left; if (total) S.status.zigbee.permit_total_s = total;
    if (where) Object.assign(S.status.zigbee, { permit_asked: where.permit_asked ?? where.asked, permit_on: where.permit_on ?? where.on });
  }
  if (S.session?.authenticated) { renderApp(); refreshPairDialog(); }
}

const actions = {
  reveal(btn) {
    const input = document.getElementById(btn.dataset.for);
    const show = input.type === 'password';
    input.type = show ? 'text' : 'password';
    btn.setAttribute('aria-pressed', String(show));
    btn.setAttribute('aria-label', show ? t('Hide password') : t('Show password'));
    btn.innerHTML = ic(show ? 'eye-off' : 'eye');
  },
  'set-lang'(btn) { setLang(btn.dataset.lang); },
  'scan-wifi': () => scanWifi(),
  'open-rejoin'(btn) { openDialog('rejoin', btn.dataset.ieee); },
  'open-move-channel'(btn) { openDialog('move-channel', Number(btn.dataset.ch)); },
  async 'move-channel'(btn) {
    setBusy(btn, true, t('Starting…'));
    try {
      await api('POST', '/api/zigbee/channel', { channel: S.dialogArg });
      $('#dlg').close();
      toast(t('Moving to channel {ch} started', { ch: S.dialogArg }));
      poll();
    } catch (e) {
      setBusy(btn, false);
      toast(t('Could not start the move: {err}', { err: e.message }), 'err');
    }
  },
  async 'move-now'(btn) {
    setBusy(btn, true, t('Moving…'));
    try {
      await api('POST', '/api/zigbee/channel', { now: true });
      toast(t('Moving now. Pairing opens on the new channel in about a minute.'));
    } catch (e) {
      setBusy(btn, false);
      toast(t('Could not move now: {err}', { err: e.message }), 'err');
    }
    poll();
  },
  async 'move-back'(btn) {
    setBusy(btn, true, t('Going back…'));
    try {
      await api('POST', '/api/zigbee/channel', { back: true });
      toast(t('Going back to the old channel'));
    } catch (e) {
      setBusy(btn, false);
      toast(t('Could not go back: {err}', { err: e.message }), 'err');
    }
    poll();
  },
  async 'cancel-move'(btn) {
    setBusy(btn, true, t('Stopping…'));
    try {
      await api('POST', '/api/zigbee/channel', { cancel: true });
      toast(t('Channel move stopped'));
    } catch (e) {
      toast(t('Could not stop the move: {err}', { err: e.message }), 'err');
    }
    poll();
  },
  async rejoin(btn) {
    const ieee = S.dialogArg;
    setBusy(btn, true, t('Sending command…'));
    try {
      const r = await api('POST', '/api/devices/rejoin', { ieee });
      const d = (S.devices || []).find((x) => x.ieee === ieee);
      if (d && r?.rejoin) d.rejoin = r.rejoin;
      openDialog('device', ieee); // back to the device, where the progress shows
    } catch (e) {
      setBusy(btn, false);
      toast(t('Could not send the command: {err}', { err: e.message }), 'err');
    }
  },
  async 'cancel-rejoin'(btn) {
    setBusy(btn, true, t('Stopping…'));
    try {
      await api('POST', '/api/devices/rejoin', { ieee: btn.dataset.ieee, cancel: true });
    } catch (e) {
      toast(t('Could not stop: {err}', { err: e.message }), 'err');
    }
    loadDevices();
  },
  'pick-wifi'(btn) {
    S.wifi.selected = btn.dataset.ssid;
    S.wifi.secure = btn.dataset.secure === '1';
    S.wifi.error = '';
    renderWifiPicker();
    ($('#wifi-pass') || $(`[data-ssid="${CSS.escape(btn.dataset.ssid)}"]`))?.focus();
  },
  'manual-wifi'() {
    S.wifi.manual = !S.wifi.manual;
    S.wifi.selected = '';
    S.wifi.error = '';
    renderWifiPicker();
    $('#wifi-ssid')?.focus();
  },
  async 'setup-keep-wifi'() { S.setup = { step: 4 }; S.wifi = null; renderSetup(); },
  'setup-finish'() { S.setupFlow = false; location.hash = '#/devices'; startApp(); },
  'open-pair'() { openDialog('pair'); },
  'open-wpair'() { S.wpair = { ...(S.wpair || {}), error: '' }; openDialog('wpair'); loadWpair(); },
  'wpair-start'(btn) { setWpair(120, btn); },
  'wpair-stop'(btn) { setWpair(0, btn); },
  async 'wdev-accept'(btn) {
    const mac = btn.dataset.mac;
    S.wpair.busy = mac;
    refreshWpair();
    try {
      await api('POST', '/api/wdev/accept', { mac });
      const c = S.wpair.cands.find((x) => x.mac === mac);
      toast(t('{name} added', { name: c?.model || t('Wi-Fi device') }));
      S.wpair.cands = S.wpair.cands.filter((x) => x.mac !== mac);
      loadDevices();
    } catch (e) {
      toast(t('Could not add the board: {err}', { err: e.message }), 'err');
    }
    S.wpair.busy = null;
    refreshWpair();
    $('#wpair-foot [data-action]')?.focus();
  },
  'open-wdev-remove'() { openDialog('wdev-remove', S.dialogArg); },
  async 'wdev-remove'(btn) {
    const ieee = S.dialogArg;
    const d = (S.devices || []).find((x) => x.ieee === ieee);
    setBusy(btn, true, t('Removing…'));
    try {
      await api('POST', '/api/wdev/remove', { ieee });
      $('#dlg').close();
      toast(t('{name} removed', { name: d ? devName(d) : t('Wi-Fi device') }));
      loadDevices();
    } catch (e) {
      setBusy(btn, false);
      toast(t('Could not remove: {err}', { err: e.message }), 'err');
    }
  },
  'open-device'(btn) { openDialog('device', btn.dataset.ieee); },
  'page-tab'(btn) { openTab(btn.dataset.page, btn.dataset.tab); },
  'edit-name'() { setNameEditing(true); },
  'widget-vis'(btn) { toggleWidget(Number(btn.dataset.bit)); },
  arrange() { setArrange(true); },
  'arrange-done'() { setArrange(false); },
  'w-move'(btn) {
    const { ieee } = btn.dataset, dir = Number(btn.dataset.dir);
    const i = widgetDevices().findIndex((d) => d.ieee === ieee);
    if (!moveWidgetGroup(ieee, i + dir)) return;
    // Keep focus on the moved card's arrow (or the other one once it reaches the end)
    const sel = (d) => `.wsort-item[data-ieee="${CSS.escape(ieee)}"] [data-dir="${d}"]`;
    const b = $(sel(dir));
    (b && !b.disabled ? b : $(sel(-dir)))?.focus();
  },
  'cancel-name'() { setNameEditing(false); },
  'map-mode'(btn) { S.mapAll = btn.dataset.all === '1'; renderApp(); },
  'map-view'(btn) { S.mapList = btn.dataset.list === '1'; renderApp(); },
  'remote-press'(btn) { runPress(btn.dataset.ieee, Number(btn.dataset.button)); },
  cover(btn) { coverCmd(btn.dataset.ieee, Number(btn.dataset.ep), btn.dataset.act); },
  ir(btn) { wifiCmd(btn.dataset.ieee, Number(btn.dataset.ep), `ir-${btn.dataset.key}`, null, btn.dataset.key); },
  fan(btn) { wifiCmd(btn.dataset.ieee, Number(btn.dataset.ep), btn.dataset.mode, btn.dataset.mode); },
  measure(btn) { measureNow(btn.dataset.ieee, Number(btn.dataset.ep), !!btn.dataset.on); },
  'toggle-onoff'(btn) { toggleOnOff(btn.dataset.ieee, Number(btn.dataset.ep)); },
  'reload-devices'() { S.devicesError = ''; S.devices = null; renderApp(); loadDevices(); },
  async 'scan-map'(btn) {
    setBusy(btn, true, t('Scanning…'));
    try {
      await api('POST', '/api/zigbee/map/scan');
      if (S.map) S.map.scanning = true;
      renderApp();
      setTimeout(loadMap, 3000);
    } catch (e) {
      setBusy(btn, false);
      toast(t('Could not scan: {err}', { err: e.message }), 'err');
    }
  },
  'start-permit'(btn) { setPermit(180, btn); },
  'stop-permit'(btn) { setPermit(0, btn); },
  'open-wifi'() { openDialog('wifi'); },
  'open-password'() { openDialog('password'); },
  'open-reboot'() { openDialog('reboot'); },
  'led-set'(btn) {
    const k = ['mode', 'level', 'rx_color', 'tx_color'].find((k) => btn.dataset[k] != null);
    setLed({ [k]: btn.dataset[k] });
  },
  'tx-power'(btn) { setTxPower(Number(btn.dataset.dbm)); },
  'led-activity'() { setLed({ activity: !S.status.led.activity }, '[data-action="led-activity"]'); },
  async 'led-identify'(btn) {
    setBusy(btn, true, t('Sending command…'));
    try {
      await api('POST', '/api/led', { identify: true });
      toast(t('The light on the board blinks white for 5 seconds'));
    } catch (e) {
      toast(t('Could not blink the light: {err}', { err: e.message }), 'err');
    }
    setBusy(btn, false);
  },
  'open-ota'() { openDialog('ota'); },
  'open-key-new'() { openDialog('key-new'); },
  'open-key-delete'(btn) { openDialog('key-delete', btn.dataset.id); },
  async 'copy-key'(btn) {
    const input = $('#key-value');
    try { await navigator.clipboard.writeText(input.value); } catch { input.select(); document.execCommand('copy'); }
    toast(t('Key copied'));
    btn.focus();
  },
  async 'key-delete'(btn) {
    setBusy(btn, true, t('Deleting…'));
    try {
      await api('POST', '/api/keys/delete', { id: S.dialogArg });
      $('#dlg').close();
      toast(t('Key deleted'));
      loadKeys();
    } catch (e) {
      setBusy(btn, false);
      toast(t('Could not delete the key: {err}', { err: e.message }), 'err');
    }
  },
  'close-dialog'() { $('#dlg')?.close(); },
  async logout() {
    try { await api('POST', '/api/logout'); } catch { /* ignore */ }
    S.session = { ...S.session, authenticated: false };
    render();
  },
  async reboot(btn) {
    setBusy(btn, true, t('Sending command…'));
    try {
      await api('POST', '/api/reboot');
      $('#dlg').close();
      S.rebooting = true;
      renderApp();
      toast(t('Restart command sent'));
      setTimeout(waitBack, 4000);
    } catch (e) {
      setBusy(btn, false);
      toast(t('Could not restart: {err}', { err: e.message }), 'err');
    }
  },
};

async function waitBack(prevFw = null) {
  for (let i = 0; i < 40; i++) {
    try {
      S.status = await api('GET', '/api/status');
      S.rebooting = false; S.statusFailed = false;
      applyPermit(S.status.zigbee?.permit_join_s || 0);
      renderApp();
      const fw = S.status.firmware || {};
      if (!prevFw) toast(t('The gateway is back up'));
      else if (fw.partition && fw.partition === prevFw.partition) toast(t('The new version failed to boot, so the gateway rolled back to the previous one'), 'err');
      else toast(t('Updated to version {v}', { v: fw.version }));
      connectWs();
      return;
    } catch { await new Promise((r) => setTimeout(r, 1500)); }
  }
  S.rebooting = false; S.statusFailed = true; renderApp();
}

async function onPasswordChange(form) {
  const cur = $('#cp').value, p1 = $('#np').value, p2 = $('#np2').value;
  ['cp', 'np', 'np2'].forEach((id) => setFieldError(id, ''));
  if (!cur) { setFieldError('cp', t('Enter the current password.')); $('#cp').focus(); return; }
  if (p1.length < 8) { setFieldError('np', t('The new password needs at least 8 characters.')); $('#np').focus(); return; }
  if (p1 !== p2) { setFieldError('np2', t('The two passwords do not match.')); $('#np2').focus(); return; }
  const btn = $('#dlg [form=password-form]');
  setBusy(btn, true, t('Changing…'));
  try {
    await api('POST', '/api/password', { current: cur, new: p1 });
    $('#dlg').close();
    toast(t('Password changed'));
  } catch (e) {
    setBusy(btn, false);
    if (e.status === 401) { setFieldError('cp', t('The current password is wrong.')); $('#cp').select(); }
    else $('#form-error').innerHTML = alertBox('error', t('Could not change the password: {err}', { err: esc(e.message) }));
  }
}
async function onWifiChange() {
  const choice = readWifiChoice();
  if (!choice) return;
  const btn = $('#dlg [form=wifi-form]');
  setBusy(btn, true, t('Connecting…'));
  try {
    await api('POST', '/api/wifi', choice);
  } catch (e) {
    setBusy(btn, false);
    S.wifi.error = t('Could not send the WiFi settings: {err}', { err: e.message });
    renderWifiPicker();
    return;
  }
  $('#dlg').close();
  toast(t('The gateway is switching to “{ssid}”. If this computer is not on that network, the page will lose its connection.', { ssid: choice.ssid }));
}

async function onDeviceRename() {
  const ieee = S.dialogArg;
  if (!$('#dev-name')) return; // not editing the name
  const name = $('#dev-name').value.trim();
  if (new TextEncoder().encode(name).length > 31) { setFieldError('dev-name', t('Name too long, shorten it a bit.')); $('#dev-name').focus(); return; }
  const btn = $('#dlg [form=device-form]');
  setBusy(btn, true, t('Saving…'));
  try {
    await api('POST', '/api/devices/name', { ieee, name });
    const d = (S.devices || []).find((x) => x.ieee === ieee);
    if (d) d.name = name;
    $('#dlg').close();
    renderApp();
    toast(name ? t('Renamed to “{name}”', { name }) : t('Name cleared, using the model name'));
  } catch (e) {
    setBusy(btn, false);
    $('#form-error').innerHTML = alertBox('error', t('Could not save the name: {err}', { err: esc(e.message) }));
  }
}

/* ---------- On/off ---------- */
function findEp(ieee, ep) {
  const d = (S.devices || []).find((x) => x.ieee === ieee);
  return { d, e: d?.endpoints?.find((x) => x.ep === ep) };
}
function redrawSwitches() {
  if (S.dialog === 'device') refreshDeviceLive(); else if (!S.dialog) renderApp();
}
// Flip the switch immediately on click; if the device reports an error (or doesn't answer in 3 s, reported via WebSocket), revert it
async function toggleOnOff(ieee, ep, wantState) {
  const { d, e } = findEp(ieee, ep);
  const key = `${ieee}/${ep}`;
  if (!e || S.pending.has(key)) return;
  const prev = e.on, want = wantState ?? prev !== true;
  S.pending.set(key, { prev, want });
  e.on = want;
  redrawSwitches();
  try {
    await api('POST', '/api/devices/onoff', { ieee, ep, state: want ? 'on' : 'off' });
    // Without the WebSocket we never get the result: stop waiting and reload the real state from the gateway
    setTimeout(() => { if (S.pending.get(key)?.want === want) { S.pending.delete(key); loadDevices(); } }, 8000);
  } catch (err) {
    onoffDone(key, false, err.message, d);
  }
}
function onoffDone(key, ok, error, dev) {
  const p = S.pending.get(key);
  if (!p) return;
  S.pending.delete(key);
  const [ieee, ep] = key.split('/');
  const { d, e } = findEp(ieee, Number(ep));
  // Fan: keep the pressed button lit until the new state is loaded
  const x = ok && p.mode && d?.wifi?.eps.find((y) => y.ep === Number(ep));
  if (x) x.mode = p.mode;
  if (ok && p.key) toast(t('Signal sent: {name}', { name: t(IR_KEYS.find(([k]) => k === p.key)[1]) }), 'ok');
  if (!ok) {
    if (e) e.on = p.prev;
    toast(`${devName(d || dev)}: ${error || t('could not switch on/off')}`, 'err');
  }
  redrawSwitches();
}

/* ---------- Global events ---------- */
document.addEventListener('click', (e) => {
  const btn = e.target.closest('[data-action]');
  if (!btn || btn.disabled) return;
  const fn = actions[btn.dataset.action];
  if (fn) { e.preventDefault(); fn(btn); }
});
document.addEventListener('submit', (e) => {
  e.preventDefault();
  const id = e.target.id;
  if (id === 'setup-pass-form') onSetupPassword(e.target);
  else if (id === 'setup-wifi-form') onSetupWifi(e.target);
  else if (id === 'login-form') onLogin(e.target);
  else if (id === 'password-form') onPasswordChange(e.target);
  else if (id === 'wifi-form') onWifiChange();
  else if (id === 'device-form') onDeviceRename();
  else if (id === 'ota-form') onOtaSubmit();
  else if (id === 'key-form') onKeyCreate();
});
document.addEventListener('change', (e) => {
  if (e.target.id === 'ota-file') onOtaFile(e.target);
  else if (e.target.matches('[data-remote-action]')) onRemoteActionChange(e.target);
});
document.addEventListener('input', (e) => {
  // Field showing an error: clear it as soon as the user types
  if (e.target.getAttribute('aria-invalid') === 'true') setFieldError(e.target.id, '');
});
window.addEventListener('hashchange', () => {
  const r = location.hash.replace('#/', '');
  S.route = ROUTES[r] ? r : 'widgets';
  if (S.arrange && S.route !== 'widgets') setArrange(false);
  if (S.session?.authenticated && !S.session.setup_required) { renderApp(); window.scrollTo(0, 0); if (S.route === 'devices') loadMap(); if (S.route === 'settings') loadKeys(); }
});

/* ---------- Pairing countdown ---------- */
setInterval(() => {
  if (!S.wpairUntil) return;
  const left = wpairLeft();
  if (!left) { S.wpairUntil = 0; if (S.session?.authenticated) { if (S.route === 'devices' && !S.dialog) renderApp(); refreshWpair(); } return; }
  document.querySelectorAll('[data-wcountdown]').forEach((el) => { el.textContent = fmtClock(left); });
  const ring = $('[data-wring]');
  if (ring) { const C = 2 * Math.PI * 28; ring.setAttribute('stroke-dashoffset', (C * (1 - left / (S.wpair?.total || 120))).toFixed(1)); }
}, 1000);
setInterval(() => {
  if (!S.permitUntil) return;
  const left = permitLeft();
  if (!left) { S.permitUntil = 0; if (S.session?.authenticated) { renderApp(); refreshPairDialog(); } return; }
  document.querySelectorAll('[data-countdown]').forEach((el) => { el.textContent = fmtClock(left); });
  const ring = $('[data-ring]');
  if (ring) {
    const C = 2 * Math.PI * 28;
    ring.setAttribute('stroke-dashoffset', (C * (1 - left / (S.status?.zigbee?.permit_total_s || 180))).toFixed(1));
  }
}, 1000);

/* ---------- WebSocket ---------- */
let ws = null, wsTimer = null;
function connectWs() {
  if (ws && ws.readyState <= 1) return;
  clearTimeout(wsTimer);
  ws = new WebSocket(`${location.protocol === 'https:' ? 'wss' : 'ws'}://${location.host}/ws`);
  ws.onmessage = (m) => {
    let ev; try { ev = JSON.parse(m.data); } catch { return; }
    if (ev.type === 'permit_join') applyPermit(ev.seconds, ev.total, ev);
    else if (ev.type === 'device_joined') {
      const z = S.status?.zigbee;
      if (z) {
        z.recent_joins = [{ short_addr: ev.short_addr, ieee: ev.ieee, ago_s: 0 }, ...(z.recent_joins || []).filter((j) => j.ieee !== ev.ieee)];
      }
      const known = (S.devices || []).find((x) => x.ieee === ev.ieee && (x.name || x.model));
      toast(t('Device {addr} joined the network', { addr: known ? devName(known) : hex4(ev.short_addr) }));
      renderApp(); refreshPairDialog();
    } else if (ev.type === 'devices') {
      loadDevices();
    } else if (ev.type === 'wdev_pair') {
      if (S.dialog === 'wpair' || S.wpairUntil) loadWpair(); else S.wpair = null;
    } else if (ev.type === 'rejoin') {
      const d = (S.devices || []).find((x) => x.ieee === ev.ieee);
      const name = d ? devName(d) : t('The device');
      if (ev.phase === 'done') toast(t('{name} picked its parent again', { name }));
      else if (ev.phase === 'failed') toast(t('{name} could not pick its parent again', { name }), 'err');
      loadDevices();
    } else if (ev.type === 'channel_move') {
      poll();
    } else if (ev.type === 'zone') {
      onZoneEvent(ev);
    } else if (ev.type === 'button') {
      onButtonEvent(ev);
    } else if (ev.type === 'onoff_result') {
      onoffDone(`${ev.ieee}/${ev.ep}`, ev.ok, tServer(ev.error));
    } else if (ev.type === 'traffic') {
      onTraffic(ev.src, ev.dst);
    } else if (ev.type === 'delivery') {
      onDelivery(ev.dst, ev.ok);
    } else if (ev.type === 'map') {
      loadMap(); // when the scan has finished, it also reloads the devices (new parents and signal)
    } else if (ev.type === 'wifi' && S.status) {
      S.status.wifi = ev.wifi; if (S.route === 'settings') renderApp();
    }
  };
  ws.onclose = () => { if (S.session?.authenticated) wsTimer = setTimeout(connectWs, 3000); };
}

/* ---------- Load devices / map ---------- */
let devLoading = false, mapLoading = false;
// Each rescan (every 5 min) starts by clearing links, parents and LQI, then rebuilds them router by router. Keep
// showing the last finished scan until the new one is done, so the map and signal badges do not fall apart meanwhile.
// The copy is taken only from a finished map plus a device list fetched after it (see loadMap), never mid-scan.
let mapStable = null; // { links, failed, devs: Map(ieee → { parent, lqi }) }
function keepFinishedMap() {
  if (!S.map || S.map.scanning || !S.devices) return;
  mapStable = { links: S.map.links, failed: S.map.failed, devs: new Map(S.devices.map((d) => [d.ieee, { parent: d.parent, lqi: d.lqi }])) };
}
function holdMapDuringScan() {
  if (!S.map?.scanning || !S.devices || !mapStable) return; // first scan after boot: nothing older to show
  S.map.links = mapStable.links; S.map.failed = mapStable.failed;
  for (const d of S.devices) {
    const o = mapStable.devs.get(d.ieee);
    if (o) { d.parent = o.parent; d.lqi = o.lqi; }
  }
}
async function loadDevices() {
  if (devLoading || (S.status?.zigbee?.state !== 'running' && !noZigbee())) return;
  devLoading = true;
  try {
    const r = await api('GET', '/api/devices');
    S.devices = r.devices || []; S.devicesError = '';
    // Commands still pending: keep the state just clicked; the gateway only changes it when the device answers
    for (const [key, p] of S.pending) {
      const [ieee, ep] = key.split('/');
      const { e } = findEp(ieee, Number(ep));
      if (e) e.on = p.want;
    }
    if (!mapStable) keepFinishedMap();
    holdMapDuringScan();
  } catch (e) { S.devicesError = e.message; }
  devLoading = false;
  if (S.dialog === 'device') { refreshDeviceLive(); refreshRemoteActions(); if (!S.widgetSaving && !$('#dev-widgets')?.contains(document.activeElement)) refreshWidgetVis(); return; } // don't redraw the whole dialog while the name is being edited
  if (!S.setupFlow && S.session?.authenticated) renderApp();
}
async function loadMap() {
  if (mapLoading || S.status?.zigbee?.state !== 'running') return;
  mapLoading = true;
  const wasScanning = !!S.map?.scanning;
  try { S.map = await api('GET', '/api/zigbee/map'); S.mapError = ''; holdMapDuringScan(); } catch (e) { S.mapError = e.message; }
  mapLoading = false;
  // Scan just finished: fetch the devices' new parents and signal first, then draw the new map once
  if (wasScanning && S.map && !S.map.scanning) {
    while (devLoading) await new Promise((ok) => setTimeout(ok, 100));
    await loadDevices();
    keepFinishedMap();
    return;
  }
  keepFinishedMap();
  if (S.route === 'devices' && !S.dialog) renderApp();
  if (S.map?.scanning) setTimeout(loadMap, 3000);
}

/* ---------- Periodic status polling ---------- */
let pollTimer = null;
async function poll() {
  clearTimeout(pollTimer);
  if (!S.session?.authenticated || S.rebooting) return;
  try {
    const st = await api('GET', '/api/status');
    const firstLoad = !S.status;
    S.status = st;
    S.statusFailed = false;
    S.permitUntil = st.zigbee?.permit_join_s ? Date.now() + st.zigbee.permit_join_s * 1000 : 0;
    const wl = st.wifi_devices?.pair_left_s || 0;
    if (Math.abs((S.wpairUntil ? S.wpairUntil - Date.now() : 0) - wl * 1000) > 2500) S.wpairUntil = wl ? Date.now() + wl * 1000 : 0;
    if (!S.setupFlow && S.dialog !== 'device') { renderApp(); if (!firstLoad) { refreshPairDialog(); refreshWpair(); } }
    loadDevices();
    if (S.route === 'devices' && (!S.map || firstLoad)) loadMap();
  } catch (e) {
    if (e.status !== 401 && !S.statusFailed) { S.statusFailed = true; renderApp(); }
  }
  if (S.session?.authenticated) pollTimer = setTimeout(poll, document.hidden ? 30000 : 5000);
}
document.addEventListener('visibilitychange', () => { if (!document.hidden) poll(); });

/* ---------- Language ---------- */
// Switch the UI language and redraw the current screen in place
function setLang(lang) {
  if (!LANGS[lang] || lang === LANG) return;
  applyLang(lang);
  if (!S.session) return;
  if (S.setupFlow) renderSetup();
  else if (!S.session.authenticated) renderLogin();
  else renderApp();
  $('[data-action="set-lang"][aria-pressed="true"]')?.focus();
}

/* ---------- Startup ---------- */
function startApp() {
  const r = location.hash.replace('#/', '');
  S.route = ROUTES[r] ? r : 'widgets';
  renderApp();
  poll();
  connectWs();
  if (S.route === 'settings') loadKeys();
}
function render() {
  $('#app').removeAttribute('aria-busy');
  if (!S.session) return;
  if (S.session.setup_required) S.setupFlow = true;
  if (S.setupFlow) { renderSetup(); return; }
  if (!S.session.authenticated) { clearTimeout(pollTimer); renderLogin(); return; }
  startApp();
}
(async function boot() {
  applyLang(LANG);
  const bootMsg = $('.boot');
  if (bootMsg) bootMsg.textContent = t('Connecting to the gateway…');
  try {
    S.session = await api('GET', '/api/session');
  } catch (e) {
    $('#app').innerHTML = `<main class="solo">${soloHead()}<div class="card solo-card">${alertBox('error', t('Could not connect to the gateway. Check that this device is on the same WiFi network as the gateway, then reload the page.'))}<button class="btn btn-primary" onclick="location.reload()">${ic('refresh')}${t('Reload')}</button></div></main>`;
    return;
  }
  render();
})();
