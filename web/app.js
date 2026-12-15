/* Zigbee Gateway – giao diện web nhúng trong firmware. JS thuần, không thư viện. */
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
  tower: '<path d="M4.9 16.1C1 12.2 1 5.8 4.9 1.9"/><path d="M7.8 4.7a6.14 6.14 0 0 0-.8 7.5"/><circle cx="12" cy="9" r="2"/><path d="M16.2 4.8c2 2 2.26 5.11.8 7.47"/><path d="M19.1 1.9a9.96 9.96 0 0 1 0 14.1"/><path d="M9.5 18h5"/><path d="m8 22 4-11 4 11"/>',
  radar: '<path d="M19.07 4.93A10 10 0 0 0 6.99 3.34"/><path d="M4 6h.01"/><path d="M2.29 9.62a10 10 0 1 0 19.02-1.27"/><path d="M16.24 7.76a6 6 0 1 0-8.01 8.91"/><path d="M12 18h.01"/><path d="M17.99 11.66a6 6 0 0 1-2.22 5.01"/><circle cx="12" cy="12" r="2"/><path d="m13.41 10.59 5.66-5.66"/>',
  settings: '<path d="M9.671 4.136a2.34 2.34 0 0 1 4.659 0 2.34 2.34 0 0 0 3.319 1.915 2.34 2.34 0 0 1 2.33 4.033 2.34 2.34 0 0 0 0 3.831 2.34 2.34 0 0 1-2.33 4.033 2.34 2.34 0 0 0-3.319 1.915 2.34 2.34 0 0 1-4.659 0 2.34 2.34 0 0 0-3.32-1.915 2.34 2.34 0 0 1-2.33-4.033 2.34 2.34 0 0 0 0-3.831A2.34 2.34 0 0 1 6.35 6.051a2.34 2.34 0 0 0 3.319-1.915"/><circle cx="12" cy="12" r="3"/>',
  cpu: '<path d="M12 20v2"/><path d="M12 2v2"/><path d="M17 20v2"/><path d="M17 2v2"/><path d="M2 12h2"/><path d="M2 17h2"/><path d="M2 7h2"/><path d="M20 12h2"/><path d="M20 17h2"/><path d="M20 7h2"/><path d="M7 20v2"/><path d="M7 2v2"/><rect x="4" y="4" width="16" height="16" rx="2"/><rect x="8" y="8" width="8" height="8" rx="1"/>',
  power: '<path d="M12 2v10"/><path d="M18.4 6.6a9 9 0 1 1-12.77.04"/>',
  logout: '<path d="m16 17 5-5-5-5"/><path d="M21 12H9"/><path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4"/>',
  loader: '<path d="M21 12a9 9 0 1 1-6.219-8.56"/>',
  check: '<path d="M20 6 9 17l-5-5"/>',
  'circle-check': '<circle cx="12" cy="12" r="10"/><path d="m16 9-5.5 5.5L8 12"/>',
  'triangle-alert': '<path d="m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3"/><path d="M12 9v4"/><path d="M12 17h.01"/>',
  'circle-alert': '<circle cx="12" cy="12" r="10"/><line x1="12" x2="12" y1="8" y2="12"/><line x1="12" x2="12.01" y1="16" y2="16"/>',
  x: '<path d="M18 6 6 18"/><path d="m6 6 12 12"/>',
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
  droplet: '<path d="M12 22a7 7 0 0 0 7-7c0-2-1-3.9-3-5.5s-3.5-4-4-6.5c-.5 2.5-2 4.9-4 6.5C6 11.1 5 13 5 15a7 7 0 0 0 7 7z"/>',
  'battery-low': '<rect width="16" height="10" x="2" y="7" rx="2" ry="2"/><line x1="22" x2="22" y1="11" y2="13"/><line x1="6" x2="6" y1="11" y2="13"/>',
  'memory-stick': '<path d="M6 19v-3"/><path d="M10 19v-3"/><path d="M14 19v-3"/><path d="M18 19v-3"/><path d="M8 11V9"/><path d="M16 11V9"/><path d="M12 11V9"/><path d="M2 15h20"/><path d="M2 7a2 2 0 0 1 2-2h16a2 2 0 0 1 2 2v1.1a2 2 0 0 0 0 3.837V17a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2v-5.1a2 2 0 0 0 0-3.837Z"/>',
  'hard-drive': '<line x1="22" x2="2" y1="12" y2="12"/><path d="M5.45 5.11 2 12v6a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2v-6l-3.45-6.89A2 2 0 0 0 16.76 4H7.24a2 2 0 0 0-1.79 1.11z"/><line x1="6" x2="6.01" y1="16" y2="16"/><line x1="10" x2="10.01" y1="16" y2="16"/>',
  zap: '<path d="M4 14a1 1 0 0 1-.78-1.63l9.9-10.2a.5.5 0 0 1 .86.46l-1.92 6.02A1 1 0 0 0 13 10h7a1 1 0 0 1 .78 1.63l-9.9 10.2a.5.5 0 0 1-.86-.46l1.92-6.02A1 1 0 0 0 11 14z"/>',
  activity: '<path d="M22 12h-2.48a2 2 0 0 0-1.93 1.46l-2.35 8.36a.25.25 0 0 1-.48 0L9.24 2.18a.25.25 0 0 0-.48 0l-2.35 8.36A2 2 0 0 1 4.49 12H2"/>',
  gauge: '<path d="m12 14 4-4"/><path d="M3.34 19a10 10 0 1 1 17.32 0"/>',
  pen: '<path d="M12 3H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-7"/><path d="M18.375 2.625a1 1 0 0 1 3 3l-9.013 9.014a2 2 0 0 1-.853.505l-2.873.84a.5.5 0 0 1-.62-.62l.84-2.873a2 2 0 0 1 .506-.852z"/>',
};
const ic = (name, cls = '') => `<svg class="icon ${cls}" viewBox="0 0 24 24" aria-hidden="true">${ICONS[name]}</svg>`;
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const $ = (sel, root = document) => root.querySelector(sel);

/* ---------- Trạng thái ---------- */
const S = {
  session: null,          // {setup_required, authenticated, ap_mode}
  status: null,           // /api/status
  statusFailed: false,    // mất kết nối tới gateway
  rebooting: false,
  route: 'devices',
  permitUntil: 0,         // mốc (ms) đóng ghép, tính ở trình duyệt
  setup: { step: 1 },
  wifi: null,             // trạng thái bộ chọn WiFi đang mở (cài đặt lần đầu hoặc dialog)
  dialog: null,           // tên dialog đang mở
  dialogArg: null,        // tham số dialog (vd IEEE thiết bị đang xem)
  devices: null,          // /api/devices
  devicesError: '',
  map: null,              // /api/zigbee/map
  mapError: '',
  busy: false,
  ota: null,              // {file, info, error, sending, sent, total} khi dialog cập nhật firmware đang mở
  pending: new Map(),     // lệnh bật/tắt đang chờ thiết bị trả lời: "ieee/ep" -> {prev, want}
};

/* ---------- API ---------- */
class ApiError extends Error {
  constructor(status, data) { super(data?.error || `HTTP ${status}`); this.status = status; this.data = data || {}; }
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
    throw new ApiError(0, { error: 'Không kết nối được tới gateway.' });
  }
  let data = null;
  try { data = await res.json(); } catch { /* không có thân */ }
  if (res.status === 401 && path !== '/api/login' && path !== '/api/password') {
    S.session = { ...(S.session || {}), authenticated: false };
    render();
  }
  if (!res.ok) throw new ApiError(res.status, data);
  return data;
}

/* ---------- Định dạng ---------- */
const nf = new Intl.NumberFormat('vi-VN');
const hex4 = (n) => '0x' + Number(n).toString(16).toUpperCase().padStart(4, '0');
function fmtUptime(s) {
  s = Math.floor(s);
  const d = Math.floor(s / 86400), h = Math.floor(s / 3600) % 24, m = Math.floor(s / 60) % 60;
  if (d) return `${d} ngày ${h} giờ`;
  if (h) return `${h} giờ ${m} phút`;
  if (m) return `${m} phút`;
  return `${s} giây`;
}
const fmtKB = (b) => `${nf.format(Math.round(b / 1024))} KB`;
const fmtClock = (sec) => `${Math.floor(sec / 60)}:${String(sec % 60).padStart(2, '0')}`;
function signal(rssi) {
  if (rssi >= -55) return { icon: 'wifi', text: 'Mạnh' };
  if (rssi >= -67) return { icon: 'wifi-high', text: 'Tốt' };
  if (rssi >= -75) return { icon: 'wifi-low', text: 'Yếu' };
  return { icon: 'wifi-zero', text: 'Rất yếu' };
}
const permitLeft = () => Math.max(0, Math.ceil((S.permitUntil - Date.now()) / 1000));
function timeAgo(sec) {
  if (sec < 60) return 'vừa xong';
  if (sec < 3600) return `${Math.floor(sec / 60)} phút trước`;
  return `${Math.floor(sec / 3600)} giờ trước`;
}

/* Chất lượng sóng Zigbee (LQI 0–255) */
function lqiLevel(lqi) {
  if (lqi == null) return { cls: '', text: 'Chưa đo', bars: 0, color: 'var(--muted-foreground)' };
  if (lqi >= 120) return { cls: 'badge-success', text: 'Mạnh', bars: 3, color: 'var(--success)' };
  if (lqi >= 60) return { cls: 'badge-warning', text: 'Trung bình', bars: 2, color: 'var(--warning)' };
  return { cls: 'badge-error', text: 'Yếu', bars: 1, color: 'var(--destructive)' };
}
const bars = (n) => `<svg class="icon bars" viewBox="0 0 16 16" aria-hidden="true">${[0, 1, 2].map((i) =>
  `<rect x="${1 + i * 5}" y="${10 - i * 4}" width="3.5" height="${5 + i * 4}" rx="1" ${i < n ? 'fill="currentColor"' : 'class="off"'}/>`).join('')}</svg>`;
const signalBadge = (lqi) => { const l = lqiLevel(lqi); return `<span class="badge plain ${l.cls}">${bars(l.bars)}${l.text}</span>`; };
const POWER = { 1: 'Điện lưới', 2: 'Điện lưới 3 pha', 3: 'Pin', 4: 'Nguồn DC', 5: 'Pin dự phòng', 6: 'Nguồn khác' };
const isBattery = (d) => (d.power_source & 0x7f) === 3 || (d.type === 'end_device' && d.power_source < 0);
function devName(d) {
  if (!d) return 'Thiết bị lạ';
  if (d.name) return d.name;
  if (d.model) return d.model;
  return `Thiết bị ${hex4(d.short_addr)}`;
}
const devByShort = (sa) => (sa === 0 ? null : (S.devices || []).find((d) => d.short_addr === sa));
const nodeName = (sa) => (sa === 0 ? 'Gateway' : devName(devByShort(sa)) || hex4(sa));
function devIcon(d) {
  if (onoffEps(d).length > 1) return 'power';
  if (d.type === 'router') return 'plug';
  if (isBattery(d)) return 'battery';
  return 'cable';
}
/* Số đo cảm biến */
const nf1 = new Intl.NumberFormat('vi-VN', { minimumFractionDigits: 1, maximumFractionDigits: 1 });
const nf0 = new Intl.NumberFormat('vi-VN', { maximumFractionDigits: 0 });
const isClimate = (d) => !!(d.sensor && (d.sensor.temperature != null || d.sensor.humidity != null)) || /^TS0201|^SNZB-02|weather|sensor_ht/.test(d.model || '');
const lowBattery = (d) => d.sensor?.battery != null && d.sensor.battery <= 20;
function readingRow(d) {
  const v = d.sensor;
  if (!v || (v.temperature == null && v.humidity == null)) return '';
  return `<span class="reading" aria-label="Số đo">${v.temperature != null ? `<span class="reading-main num">${nf1.format(v.temperature)}°</span>` : ''}${v.humidity != null ? `<span class="reading-sub num">${ic('droplet')}${nf0.format(v.humidity)}%</span>` : ''}</span>`;
}
/* Công tắc, ổ cắm: endpoint có On/Off (0x0006), đo điện (0x0B04 / 0x0702) */
const CLUSTERS = {
  0x0000: 'Basic', 0x0001: 'Pin', 0x0003: 'Identify', 0x0004: 'Groups', 0x0005: 'Scenes', 0x0006: 'On/Off',
  0x0007: 'On/Off config', 0x0008: 'Độ sáng', 0x000a: 'Time', 0x0019: 'OTA', 0x0102: 'Rèm', 0x0300: 'Màu',
  0x0402: 'Nhiệt độ', 0x0405: 'Độ ẩm', 0x0500: 'IAS Zone', 0x0702: 'Đo điện năng', 0x0b04: 'Đo điện',
  0x1000: 'Touchlink', 0xe000: 'Tuya', 0xe001: 'Tuya', 0xef00: 'Tuya',
};
const onoffEps = (d) => (d.endpoints || []).filter((e) => e.in.includes(0x0006));
const hasMeter = (d) => (d.endpoints || []).some((e) => e.in.includes(0x0b04) || e.in.includes(0x0702));
function devKind(d) {
  const n = onoffEps(d).length;
  if (!n) return '';
  if (hasMeter(d)) return 'Ổ cắm có đo điện';
  return n > 1 ? `Công tắc ${n} nút` : 'Ổ cắm hoặc công tắc 1 nút';
}
const nf2 = new Intl.NumberFormat('vi-VN', { maximumFractionDigits: 2 });
const nf3 = new Intl.NumberFormat('vi-VN', { maximumFractionDigits: 3 });
const fmtW = (w) => `${(w && Math.abs(w) < 10 ? nf1 : nf0).format(w)} W`;
const epLabel = (d, e) => (onoffEps(d).length > 1 ? `Nút ${onoffEps(d).indexOf(e) + 1}` : 'Bật/tắt');
// Nút gạt cho một endpoint; trong danh sách thiết bị nhiều nút thì hiện kèm nhãn "Nút 1"…
function switchBtn(d, e, withLabel) {
  const key = `${d.ieee}/${e.ep}`;
  const busy = S.pending.has(key);
  const label = epLabel(d, e);
  return `<button type="button" class="switch-item${withLabel ? '' : ' bare'}" role="switch" aria-checked="${e.on === true}"
    ${e.on == null ? 'data-unknown' : ''} ${busy ? 'aria-busy="true" disabled' : ''}
    data-action="toggle-onoff" data-ieee="${esc(d.ieee)}" data-ep="${e.ep}"
    aria-label="${esc(label)} – ${esc(devName(d))}${e.on == null ? ', chưa biết trạng thái' : ''}">
    ${withLabel ? `<span class="switch-text">${esc(label)}</span>` : ''}<span class="switch" aria-hidden="true"><span class="switch-thumb"></span></span>
  </button>`;
}
function powerReading(d) {
  if (d.power?.power == null) return '';
  return `<span class="reading" aria-label="Công suất"><span class="reading-main num">${fmtW(d.power.power)}</span></span>`;
}
function lastSeen(d) {
  if (d.last_seen_s == null || d.last_seen_s < 0) return 'chưa thấy từ lần khởi động này';
  return `thấy ${timeAgo(d.last_seen_s)}`;
}

/* ---------- Toast ---------- */
function toast(text, kind = 'ok') {
  const el = document.createElement('div');
  el.className = `toast ${kind}`;
  el.innerHTML = `${ic(kind === 'ok' ? 'circle-check' : 'circle-alert')}<div class="grow">${esc(text)}</div>
    <button class="btn btn-ghost btn-sm btn-icon" aria-label="Đóng thông báo">${ic('x')}</button>`;
  el.querySelector('button').onclick = () => el.remove();
  $('#toasts').append(el);
  if (kind === 'ok') setTimeout(() => el.remove(), 4000);
}

/* ---------- Thành phần dùng chung ---------- */
function passwordField({ id, label, hint = '', autocomplete = 'current-password', error = '' }) {
  return `<div class="field">
    <label class="label" for="${id}">${label}</label>
    <div class="input-wrap">
      <input class="input" id="${id}" name="${id}" type="password" autocomplete="${autocomplete}"
        ${error ? `aria-invalid="true" aria-describedby="${id}-err"` : hint ? `aria-describedby="${id}-hint"` : ''}>
      <button type="button" class="btn btn-ghost reveal" data-action="reveal" data-for="${id}" aria-label="Hiện mật khẩu" aria-pressed="false">${ic('eye')}</button>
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

/* ---------- Bộ chọn WiFi (dùng cho cài đặt lần đầu và dialog đổi mạng) ---------- */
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
      <p class="hint" role="status">Đang tìm mạng WiFi…</p>`;
  } else if (w.scanError) {
    list = alertBox('error', `Chưa tìm được mạng WiFi: ${esc(w.scanError)} Bấm “Tìm lại” để thử lần nữa.`);
  } else if (w.networks && w.networks.length === 0) {
    list = alertBox('info', 'Không thấy mạng WiFi nào. Kiểm tra router đang bật và ở gần gateway, rồi bấm “Tìm lại”, hoặc nhập tên mạng.');
  } else if (w.networks) {
    list = `<div class="wifi-list" role="radiogroup" aria-label="Mạng WiFi tìm thấy">${w.networks.map((n) => {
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
        <span class="label" id="wifi-list-label">Mạng WiFi</span>
        <button type="button" class="btn btn-ghost btn-sm" data-action="scan-wifi" ${w.scanning ? 'disabled' : ''}>${w.scanning ? spinnerLabel('Đang tìm…') : `${ic('refresh')}Tìm lại`}</button>
      </div>
      ${list}
      <button type="button" class="btn btn-ghost btn-sm" style="justify-self:start" data-action="manual-wifi" aria-expanded="${w.manual}">${ic('pen')}${w.manual ? 'Chọn từ danh sách' : 'Nhập tên mạng ẩn'}</button>
    </div>
    ${w.manual ? `<div class="field">
      <label class="label" for="wifi-ssid">Tên mạng (SSID)</label>
      <input class="input" id="wifi-ssid" autocomplete="off" autocapitalize="off" spellcheck="false" value="${esc(w.selected)}" placeholder="VD: Nha-Minh-5G">
    </div>` : ''}
    ${showPass ? passwordField({ id: 'wifi-pass', label: 'Mật khẩu WiFi', autocomplete: 'off', hint: w.manual ? 'Để trống nếu mạng không đặt mật khẩu.' : '' }) : ''}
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
  if (!ssid) { w.error = w.manual ? 'Nhập tên mạng WiFi.' : 'Chọn một mạng WiFi trong danh sách.'; renderWifiPicker(); return null; }
  if (password && password.length < 8) { w.error = 'Mật khẩu WiFi có ít nhất 8 ký tự.'; renderWifiPicker(); return null; }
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
      if (st.wifi.ssid === ssid && st.wifi.state === 'failed') return { ok: false, error: st.wifi.error };
    } catch { /* gateway có thể đang đổi kênh, thử lại */ }
    await new Promise((r) => setTimeout(r, 1500));
  }
  return { ok: false, error: 'Hết thời gian chờ kết nối.' };
}

/* ---------- Cài đặt lần đầu ---------- */
function soloBrand() {
  return `<div class="brand"><span class="brand-mark">${ic('tower', 'icon-20')}</span><span>Zigbee Gateway</span></div>`;
}
function stepsHtml(step) {
  const names = ['Mật khẩu', 'Mạng WiFi', 'Hoàn tất'];
  return `<ol class="steps" aria-label="Các bước cài đặt">${names.map((n, i) => {
    const st = i + 1 < step ? 'done' : i + 1 === step ? 'current' : 'todo';
    return `<li data-state="${st}" ${st === 'current' ? 'aria-current="step"' : ''}>Bước ${i + 1}: ${n}</li>`;
  }).join('')}</ol>`;
}
function renderSetup() {
  const st = S.setup;
  let body;
  if (st.step === 1) {
    body = `<form class="card solo-card" id="setup-pass-form" novalidate>
      <div><h1>Đặt mật khẩu quản trị</h1><p class="lead">Mật khẩu này dùng để đăng nhập trang quản lý gateway từ mọi thiết bị trong nhà.</p></div>
      ${passwordField({ id: 'np', label: 'Mật khẩu', autocomplete: 'new-password', hint: 'Ít nhất 8 ký tự.' })}
      ${passwordField({ id: 'np2', label: 'Nhập lại mật khẩu', autocomplete: 'new-password' })}
      <div id="form-error"></div>
      <button class="btn btn-primary btn-block" type="submit">Lưu mật khẩu</button>
    </form>`;
  } else if (st.step === 2) {
    const cur = S.status?.wifi;
    body = `<form class="card solo-card" id="setup-wifi-form" novalidate>
      <div><h1>Kết nối WiFi nhà</h1><p class="lead">Gateway cần vào mạng WiFi nhà để điện thoại, máy tính trong nhà mở được trang quản lý.</p></div>
      ${cur?.state === 'connected' ? alertBox('success', `Gateway đang ở mạng <strong>${esc(cur.ssid)}</strong>. Có thể giữ mạng này hoặc chọn mạng khác.`) : ''}
      <div id="wifi-picker" class="stack"></div>
      <div style="display:grid;gap:8px">
        <button class="btn btn-primary btn-block" type="submit">Kết nối</button>
        ${cur?.state === 'connected' ? '<button class="btn btn-ghost btn-block" type="button" data-action="setup-keep-wifi">Giữ mạng hiện tại</button>' : ''}
      </div>
    </form>`;
  } else if (st.step === 3) {
    body = `<div class="card solo-card" role="status" aria-live="polite">
      <div><h1>Đang kết nối WiFi</h1><p class="lead">Gateway đang vào mạng <strong>${esc(st.ssid)}</strong>. Mất khoảng 10–20 giây.</p></div>
      <p class="muted" style="display:flex;gap:8px;align-items:center">${ic('loader', 'spin')}Đang chờ gateway nhận địa chỉ IP…</p>
    </div>`;
  } else {
    const w = st.result?.wifi || S.status?.wifi || {};
    const host = w.hostname ? `http://${w.hostname}.local` : '';
    const ipUrl = w.ip ? `http://${w.ip}` : '';
    body = `<div class="card solo-card">
      <div><h1>Đã cài đặt xong</h1><p class="lead">Gateway đã vào mạng <strong>${esc(w.ssid)}</strong>.</p></div>
      <div class="rows card">
        ${host ? `<div class="row"><dt class="muted">Địa chỉ</dt><dd><a href="${host}">${host}</a></dd></div>` : ''}
        ${ipUrl ? `<div class="row"><dt class="muted">Địa chỉ IP</dt><dd><a class="mono" href="${ipUrl}">${ipUrl}</a></dd></div>` : ''}
      </div>
      ${S.session?.ap_mode ? alertBox('info', `Điện thoại đang nối vào WiFi cài đặt của gateway. Chuyển điện thoại về mạng <strong>${esc(w.ssid)}</strong> rồi mở một trong các địa chỉ trên. WiFi cài đặt tự tắt sau 2 phút, sau đó Zigbee mới bật.`) : ''}
      <button class="btn btn-primary btn-block" data-action="setup-finish">Mở trang quản lý</button>
    </div>`;
  }
  $('#app').innerHTML = `<main class="solo">${soloBrand()}${stepsHtml(st.step)}${body}</main>`;
  if (st.step === 2) {
    if (!S.wifi) { S.wifi = newWifiState(); scanWifi(); }
    renderWifiPicker();
  }
  $('#np')?.focus();
}

async function onSetupPassword(form) {
  const p1 = $('#np').value, p2 = $('#np2').value;
  setFieldError('np', ''); setFieldError('np2', '');
  if (p1.length < 8) { setFieldError('np', 'Mật khẩu cần ít nhất 8 ký tự.'); $('#np').focus(); return; }
  if (p1 !== p2) { setFieldError('np2', 'Hai mật khẩu chưa khớp nhau.'); $('#np2').focus(); return; }
  const btn = form.querySelector('[type=submit]');
  setBusy(btn, true, 'Đang lưu…');
  try {
    await api('POST', '/api/setup', { password: p1 });
    S.session = await api('GET', '/api/session');
    try { S.status = await api('GET', '/api/status'); } catch { /* vẫn sang bước sau */ }
    S.setup.step = 2;
    renderSetup();
  } catch (e) {
    setBusy(btn, false);
    $('#form-error').innerHTML = alertBox('error', `Chưa lưu được mật khẩu: ${esc(e.message)}`);
  }
}
async function onSetupWifi(form) {
  const choice = readWifiChoice();
  if (!choice) return;
  const btn = form.querySelector('[type=submit]');
  setBusy(btn, true, 'Đang gửi…');
  try {
    await api('POST', '/api/wifi', choice);
  } catch (e) {
    setBusy(btn, false);
    S.wifi.error = `Chưa gửi được thông tin WiFi: ${e.message}`;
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
  S.wifi.error = `Chưa vào được mạng “${choice.ssid}”: ${r.error || 'lỗi không rõ'}. Kiểm tra lại mật khẩu, router có bật băng tần 2,4 GHz không, rồi thử lại.`;
  renderWifiPicker();
}

/* ---------- Đăng nhập ---------- */
function renderLogin(errorMsg = '') {
  $('#app').innerHTML = `<main class="solo">${soloBrand()}
    <form class="card solo-card" id="login-form" novalidate>
      <div><h1>Đăng nhập</h1><p class="lead">Nhập mật khẩu quản trị đã đặt khi cài đặt gateway.</p></div>
      ${passwordField({ id: 'lp', label: 'Mật khẩu', error: errorMsg })}
      <button class="btn btn-primary btn-block" type="submit">Đăng nhập</button>
      <p class="hint">Quên mật khẩu: nối gateway vào máy tính qua cổng USB và gõ lệnh <span class="mono">web_reset</span> trên console để đặt lại.</p>
    </form></main>`;
  $('#lp').focus();
}
async function onLogin(form) {
  const pw = $('#lp').value;
  if (!pw) { setFieldError('lp', 'Nhập mật khẩu để đăng nhập.'); return; }
  const btn = form.querySelector('[type=submit]');
  setBusy(btn, true, 'Đang đăng nhập…');
  try {
    await api('POST', '/api/login', { password: pw });
    S.session = await api('GET', '/api/session');
    startApp();
  } catch (e) {
    setBusy(btn, false);
    if (e.status === 401) setFieldError('lp', 'Mật khẩu chưa đúng.');
    else if (e.status === 429) setFieldError('lp', `Nhập sai nhiều lần. Thử lại sau ${e.data.retry_after || 30} giây.`);
    else setFieldError('lp', e.message);
    $('#lp').select();
  }
}

/* ---------- Khung app ---------- */
const ROUTES = {
  devices: { label: 'Thiết bị', icon: 'cable' },
  network: { label: 'Mạng Zigbee', icon: 'tower' },
  settings: { label: 'Cài đặt', icon: 'settings' },
};
function navLinks() {
  return Object.entries(ROUTES).map(([k, r]) =>
    `<a href="#/${k}" ${S.route === k ? 'aria-current="page"' : ''}>${ic(r.icon, 'icon-20')}<span>${r.label}</span></a>`).join('');
}
function gatewayBadge() {
  if (S.rebooting) return '<span class="badge badge-warning">Đang khởi động lại</span>';
  if (S.statusFailed) return '<span class="badge badge-error">Mất kết nối</span>';
  if (!S.status) return '<span class="badge">Đang tải</span>';
  if (S.status.zigbee?.state === 'off') return '<span class="badge badge-warning">Đang cài WiFi</span>';
  if (S.status.zigbee?.state === 'error') return '<span class="badge badge-error">Zigbee lỗi</span>';
  return '<span class="badge badge-success">Đang chạy</span>';
}
function renderApp() {
  const page = S.route === 'network' ? pageNetwork() : S.route === 'settings' ? pageSettings() : pageDevices();
  const banner = S.rebooting
    ? alertBox('warning', 'Gateway đang khởi động lại. Trang tự kết nối lại khi gateway chạy xong.')
    : S.statusFailed ? alertBox('error', 'Mất kết nối với gateway. Đang thử kết nối lại…') : '';
  $('#app').innerHTML = `<div class="shell">
    <aside class="sidebar" aria-label="Điều hướng">
      ${soloBrand()}
      <nav class="nav">${navLinks()}</nav>
      <div class="sidebar-foot">${gatewayBadge()}<span class="hint">${esc(S.status?.firmware?.version || '')}</span></div>
    </aside>
    <div style="min-width:0">
      <header class="topbar">${soloBrand()}${gatewayBadge()}</header>
      ${banner ? `<div class="banner">${banner.replace('class="alert', 'class="alert banner')}</div>` : ''}
      <main class="main" id="main">${page}</main>
    </div>
    <nav class="tabbar" aria-label="Điều hướng">${Object.entries(ROUTES).map(([k, r]) =>
      `<a class="tab" href="#/${k}" ${S.route === k ? 'aria-current="page"' : ''}>${ic(r.icon, 'icon-20')}<span>${r.label}</span></a>`).join('')}</nav>
  </div>`;
  document.title = `${ROUTES[S.route].label} – Zigbee Gateway`;
  drawMap();
}

/* ---------- Trang Thiết bị ---------- */
function pairButton(size = '') {
  const left = permitLeft();
  return left
    ? `<button class="btn btn-outline ${size}" data-action="open-pair">${ic('radar')}<span>Đang ghép · <span class="num" data-countdown>${fmtClock(left)}</span></span></button>`
    : `<button class="btn btn-primary ${size}" data-action="open-pair">${ic('plus')}Ghép thiết bị</button>`;
}
function deviceSub(d) {
  if (d.interviewed) return [d.manufacturer, d.model && d.name ? d.model : ''].filter(Boolean).map(esc).join(' · ');
  return d.interview_tries >= 5 ? 'Chưa đọc được tên hãng, thiết bị không trả lời' : 'Đang hỏi tên hãng và model…';
}
function deviceRow(d) {
  const eps = onoffEps(d);
  const status = !d.interviewed ? ' <span class="badge badge-warning">Chưa nhận diện</span>'
    : d.offline ? ' <span class="badge badge-error">Mất kết nối</span>' : '';
  const main = `<span class="item-icon${eps.some((e) => e.on) ? ' is-on' : ''}">${ic(devIcon(d))}</span>
    <span class="grow">
      <span class="title">${esc(devName(d))}${status}</span>
      <span class="sub">${deviceSub(d)}</span>
      <span class="sub">${lastSeen(d)}${d.sensor?.battery != null ? ` · <span class="${lowBattery(d) ? 'text-warning' : ''}">pin ${nf0.format(d.sensor.battery)}%</span>` : ''}</span>
    </span>
    ${readingRow(d)}${powerReading(d)}
    ${signalBadge(d.lqi)}`;
  if (!eps.length) {
    return `<button class="list-item list-btn" data-action="open-device" data-ieee="${esc(d.ieee)}">${main}${ic('chevron-right', 'muted chev')}</button>`;
  }
  // Có nút bật/tắt: nút gạt nằm ngoài vùng bấm mở chi tiết (không lồng nút trong nút)
  const multi = eps.length > 1;
  return `<div class="list-item dev-row${multi ? ' multi' : ''}">
    <button class="list-btn dev-open" data-action="open-device" data-ieee="${esc(d.ieee)}">${main}</button>
    <div class="dev-switches" role="group" aria-label="Bật/tắt ${esc(devName(d))}">${eps.map((e) => switchBtn(d, e, multi)).join('')}</div>
  </div>`;
}
function pageDevices() {
  const z = S.status?.zigbee;
  const headText = `<div><h1>Thiết bị</h1><p>Thiết bị Zigbee đã ghép với gateway</p></div>`;
  const head = `<div class="page-head">${headText}${z && z.state === 'running' ? pairButton() : ''}</div>`;
  if (z?.state === 'off') return head + alertBox('info', ZB_OFF_MSG);
  if (S.devicesError && !S.devices) return head + `<div class="stack">${alertBox('error', `Chưa tải được danh sách thiết bị: ${esc(S.devicesError)}`)}<div><button class="btn btn-outline" data-action="reload-devices">${ic('refresh')}Tải lại</button></div></div>`;
  if (!S.status || !S.devices) return head + `<div class="card" aria-busy="true">${[0, 1, 2].map(() => `<div class="list-item"><span class="skeleton" style="width:36px;height:36px;border-radius:50%"></span><div class="grow" style="display:grid;gap:6px"><span class="skeleton" style="width:40%;height:14px"></span><span class="skeleton" style="width:25%;height:12px"></span></div></div>`).join('')}</div>`;
  const devs = S.devices;
  if (!devs.length) {
    // Trống: chỉ để một nút ghép (trong ô trống), trừ khi đang mở ghép
    return (permitLeft() ? head : `<div class="page-head">${headText}</div>`) + `<div class="empty">
      <div class="empty-icon">${ic('radar', 'icon-24')}</div>
      <h2>Chưa có thiết bị</h2>
      <p>Bấm “Ghép thiết bị”, rồi reset thiết bị Zigbee về chế độ ghép (thường là giữ nút 5 giây đến khi đèn nháy nhanh). Thiết bị vào mạng sẽ hiện ở đây.</p>
      ${pairButton()}
    </div>`;
  }
  const weak = devs.filter((d) => d.lqi != null && d.lqi < 60).length;
  const sorted = [...devs].sort((a, b) => devName(a).localeCompare(devName(b), 'vi'));
  return head + `${weak ? alertBox('warning', `${weak} thiết bị sóng yếu, dễ mất lệnh. Xem trang <a href="#/network">Mạng Zigbee</a> để biết nó nối qua đâu; thường chỉ cần thêm một ổ cắm Zigbee ở giữa.`) : ''}
    <section class="card" aria-labelledby="dev-title">
      <div class="group-head"><div class="grow"><h2 class="group-title" id="dev-title">${devs.length} thiết bị</h2>
      <p class="group-desc">Bấm vào thiết bị để đặt tên và xem thông tin kỹ thuật</p></div></div>
      <div class="list">${sorted.map(deviceRow).join('')}</div>
    </section>`;
}

const ZB_OFF_MSG = 'Zigbee đang tạm tắt vì gateway đang phát WiFi cài đặt (hai thứ dùng chung ăng-ten). Zigbee tự bật khoảng 2 phút sau khi gateway vào được WiFi nhà.';

/* ---------- Trang Mạng Zigbee ---------- */
function pageNetwork() {
  const z = S.status?.zigbee;
  const head = `<div class="page-head"><div><h1>Mạng Zigbee</h1><p>Mạng riêng do gateway lập, mọi thiết bị ghép sẽ vào mạng này</p></div></div>`;
  if (!z) return head + `<div class="card" aria-busy="true" style="padding:20px;display:grid;gap:14px">${[0, 1, 2, 3].map(() => '<span class="skeleton" style="height:16px;width:60%"></span>').join('')}</div>`;
  if (z.state !== 'running') {
    return head + alertBox(z.state === 'error' ? 'error' : 'info', z.state === 'error'
      ? 'Zigbee chưa khởi động được. Thử khởi động lại gateway trong mục Cài đặt.'
      : z.state === 'off' ? ZB_OFF_MSG : 'Zigbee đang khởi động, chờ vài giây…');
  }
  const left = permitLeft();
  return head + `
    <section class="hero" aria-label="Trạng thái mạng">
      <div class="hero-icon">${ic('tower', 'icon-24')}</div>
      <div class="grow">
        <h2 class="hero-title">Mạng đang hoạt động</h2>
        <p class="muted">Kênh ${z.channel}, PAN ID <span class="mono">${hex4(z.pan_id)}</span></p>
      </div>
      <div style="display:flex;gap:8px;align-items:center;flex-wrap:wrap">
        ${left
          ? `<span class="badge badge-success">Đang mở ghép, còn <span class="num" data-countdown>${fmtClock(left)}</span></span><button class="btn btn-outline" data-action="stop-permit">Dừng ghép</button>`
          : `<span class="badge">Đang đóng ghép</span>${pairButton()}`}
      </div>
    </section>
    ${mapSection()}
    <section class="card" aria-labelledby="net-detail">
      <div class="group-head"><div class="group-icon">${ic('info', 'icon-20')}</div>
        <div class="grow"><h2 class="group-title" id="net-detail">Thông tin mạng</h2><p class="group-desc">Thông số do gateway tự chọn khi lập mạng lần đầu</p></div></div>
      <dl class="rows" style="margin:0">
        <div class="row"><dt>Vai trò</dt><dd>Coordinator (trung tâm mạng)</dd></div>
        <div class="row"><dt>Kênh</dt><dd class="num">${z.channel}</dd></div>
        <div class="row"><dt>PAN ID</dt><dd><span class="chip-mono">${hex4(z.pan_id)}</span></dd></div>
        <div class="row"><dt>Extended PAN ID</dt><dd><span class="chip-mono">${esc(z.ext_pan_id)}</span></dd></div>
        <div class="row"><dt>Địa chỉ gateway</dt><dd><span class="chip-mono">${hex4(z.short_addr)}</span></dd></div>
        <div class="row"><dt>Số thiết bị</dt><dd class="num">${S.devices ? S.devices.length : '—'}</dd></div>
      </dl>
    </section>`;
}

/* ---------- Bản đồ sóng ---------- */
// Gộp hai chiều của một liên kết, lấy chiều yếu hơn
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
function mapMeta() {
  const m = S.map;
  if (!m) return 'Đang tải…';
  if (m.scanning) return `Đang hỏi từng router${m.routers_total ? ` (${m.routers_total})` : ''}…`;
  if (m.scanned_ago_s < 0) return 'Chưa quét lần nào. Gateway tự quét 20 giây sau khi khởi động, rồi 5 phút một lần.';
  const fail = m.routers_failed ? `, ${m.routers_failed} router không trả lời` : '';
  return `Quét ${timeAgo(m.scanned_ago_s)} · ${m.routers_total} router${fail}`;
}
function mapSection() {
  const m = S.map;
  const scanning = m?.scanning;
  const btn = `<button class="btn btn-outline btn-sm" data-action="scan-map" ${scanning ? 'disabled' : ''}>${scanning ? spinnerLabel('Đang quét…') : `${ic('refresh')}Quét lại`}</button>`;
  let body;
  if (S.mapError && !m) body = `<div style="padding:16px 20px">${alertBox('error', `Chưa tải được bản đồ: ${esc(S.mapError)}`)}</div>`;
  else if (!m || !S.devices) body = '<div style="padding:20px"><span class="skeleton" style="display:block;height:280px"></span></div>';
  else if (!S.devices.length) body = '<p class="muted" style="padding:16px 20px">Chưa có thiết bị nào trong mạng. Ghép thiết bị xong, bản đồ sẽ hiện ở đây.</p>';
  else {
    const pairs = mapPairs();
    const weak = pairs.filter((p) => p.lqi < 120).sort((x, y) => x.lqi - y.lqi).slice(0, 6);
    body = `<div class="map-body"><div class="map-wrap"><div id="map-canvas" class="map-canvas"></div>
      <div class="map-legend" aria-hidden="true">
        <span><i style="background:var(--success)"></i>Mạnh</span><span><i style="background:var(--warning)"></i>Trung bình</span><span><i style="background:var(--destructive)"></i>Yếu</span>
        <span><i class="dash"></i>Nghe thấy nhau, không nối trực tiếp</span>
      </div></div>
      ${pairs.length ? `<div class="map-weak">
        <span class="section-label">${weak.length ? 'Liên kết yếu nhất' : 'Mọi liên kết đều mạnh'}</span>
        ${weak.length ? `<div class="list">${weak.map((p) => `<div class="list-item"><span class="grow"><span class="title">${esc(nodeName(p.a))} ↔ ${esc(nodeName(p.b))}</span><span class="sub">LQI <span class="num">${p.lqi}</span>/255${p.parent ? ' · đường nối chính' : ''}</span></span>${signalBadge(p.lqi)}</div>`).join('')}</div>` : ''}
      </div>` : ''}</div>`;
  }
  return `<section class="card" aria-labelledby="map-title">
    <div class="group-head"><div class="group-icon">${ic('network', 'icon-20')}</div>
      <div class="grow"><h2 class="group-title" id="map-title">Bản đồ sóng</h2><p class="group-desc">${esc(mapMeta())}</p></div>${btn}</div>
    ${body}
  </section>`;
}

// Bố cục cây hướng tâm: gateway ở giữa, mỗi nhánh (router và thiết bị nối qua nó) chiếm một góc quạt
// tỉ lệ với số thiết bị trong nhánh, càng xa gateway càng nhiều bước nhảy.
function mapTree() {
  const devs = S.devices || [];
  const known = new Set(devs.map((d) => d.short_addr));
  const parentOf = (d) => {
    // Không biết cha, hoặc cha tạo thành vòng lặp: treo thẳng vào gateway
    let p = d.parent != null && (d.parent === 0 || known.has(d.parent)) ? d.parent : 0;
    for (let x = p, guard = 0; x !== 0 && guard < 50; guard++) {
      if (x === d.short_addr) { p = 0; break; }
      x = devByShort(x)?.parent ?? 0;
      if (!known.has(x)) break;
    }
    return p;
  };
  const kids = new Map([[0, []]]);
  devs.forEach((d) => kids.set(d.short_addr, kids.get(d.short_addr) || []));
  devs.forEach((d) => kids.get(parentOf(d)).push(d.short_addr));
  // Router trước, cùng loại thì theo tên, để bố cục ổn định giữa các lần vẽ
  for (const list of kids.values()) list.sort((x, y) => {
    const a = devByShort(x), b = devByShort(y);
    return (b.type === 'router') - (a.type === 'router') || devName(a).localeCompare(devName(b), 'vi');
  });
  return { kids, parentOf };
}
function layoutMap(w, h) {
  const devs = S.devices || [];
  const { kids, parentOf } = mapTree();
  const weight = new Map();
  const wOf = (n) => { if (!weight.has(n)) weight.set(n, Math.max(1, kids.get(n).reduce((s, k) => s + wOf(k), 0))); return weight.get(n); };
  const depthOf = (n) => (n === 0 ? 0 : 1 + depthOf(parentOf(devByShort(n))));
  const maxDepth = Math.max(1, ...devs.map((d) => depthOf(d.short_addr)));
  const cx = w / 2, cy = h / 2;
  const R = Math.min(w / 2 - 70, h / 2 - 34);  // chừa chỗ cho nhãn
  const step = R / maxDepth;
  const pos = new Map([[0, { x: cx, y: cy, t: 0 }]]);
  const place = (n, a0, a1, depth) => {
    let a = a0;
    for (const k of kids.get(n)) {
      const span = ((a1 - a0) * wOf(k)) / wOf(n);
      const t = a + span / 2;
      pos.set(k, { x: cx + step * (depth + 1) * Math.cos(t), y: cy + step * (depth + 1) * Math.sin(t), t });
      place(k, a, a + span, depth + 1);
      a += span;
    }
  };
  place(0, -Math.PI / 2, (3 * Math.PI) / 2, 0);
  return pos;
}
// Màn hẹp: cây thụt lề thay cho hình vẽ
function mapTreeList() {
  const { kids } = mapTree();
  const lqiTo = (a, b) => mapPairs().find((p) => (p.a === Math.min(a, b) && p.b === Math.max(a, b)))?.lqi ?? null;
  const rows = [];
  const walk = (n, depth) => kids.get(n).forEach((k) => {
    const d = devByShort(k);
    const parent = d.parent != null && (d.parent === 0 || devByShort(d.parent)) ? d.parent : null;
    const lqi = parent != null ? lqiTo(k, parent) ?? d.lqi : d.lqi;
    rows.push(`<li style="--depth:${depth}"><span class="tree-dot ${d.type === 'router' ? 'r' : ''}"></span>
      <span class="grow"><span class="title">${esc(devName(d))}</span>${parent == null ? '<span class="sub">Chưa biết nối qua đâu</span>' : ''}</span>${signalBadge(lqi)}</li>`);
    walk(k, depth + 1);
  });
  walk(0, 1);
  return `<ul class="map-tree" aria-label="Thiết bị theo đường nối vào gateway"><li style="--depth:0"><span class="tree-dot gw"></span><span class="grow"><span class="title">Gateway</span></span></li>${rows.join('')}</ul>`;
}
function drawMap() {
  const box = $('#map-canvas');
  if (!box) return;
  const narrow = box.clientWidth < 560;
  box.parentElement.classList.toggle('as-tree', narrow);
  if (narrow) { box.innerHTML = mapTreeList(); return; }
  const w = Math.max(box.clientWidth, 280);
  const h = Math.round(Math.min(Math.max(w * 0.6, 360), 520));
  const pos = layoutMap(w, h);
  const pairs = mapPairs().filter((p) => pos.has(p.a) && pos.has(p.b));
  const lines = pairs.sort((x, y) => x.parent - y.parent).map((p) => {
    const A = pos.get(p.a), B = pos.get(p.b), l = lqiLevel(p.lqi);
    return `<line x1="${A.x.toFixed(1)}" y1="${A.y.toFixed(1)}" x2="${B.x.toFixed(1)}" y2="${B.y.toFixed(1)}" stroke="${l.color}" stroke-width="${p.parent ? 2.5 : 1.5}" ${p.parent ? '' : 'stroke-dasharray="4 4" opacity="0.6"'}><title>${esc(nodeName(p.a))} ↔ ${esc(nodeName(p.b))}: LQI ${p.lqi} (${l.text})</title></line>`;
  }).join('');
  const label = (t) => (t.length > 18 ? t.slice(0, 17) + '…' : t);
  const nodes = [[0, null], ...(S.devices || []).map((d) => [d.short_addr, d])].filter(([sa]) => pos.has(sa)).map(([sa, d]) => {
    const P = pos.get(sa);
    const r = sa === 0 ? 16 : d.type === 'router' ? 11 : 7;
    const cls = sa === 0 ? 'n-gw' : d.type === 'router' ? 'n-router' : 'n-end';
    const name = sa === 0 ? 'Gateway' : devName(d);
    // Nhãn đặt hướng ra ngoài: bên phải thì căn trái, bên trái thì căn phải, trên/dưới thì căn giữa
    const cos = sa === 0 ? 0 : Math.cos(P.t), sin = sa === 0 ? 1 : Math.sin(P.t);
    const anchor = cos > 0.35 ? 'start' : cos < -0.35 ? 'end' : 'middle';
    const tx = P.x + (anchor === 'middle' ? 0 : (r + 6) * Math.sign(cos));
    const ty = anchor === 'middle' ? (sin >= 0 ? P.y + r + 15 : P.y - r - 7) : P.y + 4;
    return `<g class="node ${cls}"><title>${esc(name)}${d ? ` · ${d.type === 'router' ? 'router' : 'thiết bị cuối'} · LQI ${d.lqi ?? '—'}` : ''}</title>
      <circle cx="${P.x.toFixed(1)}" cy="${P.y.toFixed(1)}" r="${r}"/>
      <text x="${tx.toFixed(1)}" y="${ty.toFixed(1)}" text-anchor="${anchor}">${esc(label(name))}</text></g>`;
  }).join('');
  const weak = pairs.filter((p) => p.lqi < 60).length;
  box.innerHTML = `<svg width="${w}" height="${h}" viewBox="0 0 ${w} ${h}" role="img" aria-label="Bản đồ sóng: ${(S.devices || []).length} thiết bị, ${pairs.length} liên kết, ${weak} liên kết yếu">${lines}${nodes}</svg>`;
}
let mapResizeTimer = null;
window.addEventListener('resize', () => { clearTimeout(mapResizeTimer); mapResizeTimer = setTimeout(drawMap, 150); });

/* ---------- Trang Cài đặt ---------- */
function wifiStateBadge(w) {
  switch (w.state) {
    case 'connected': return '<span class="badge badge-success">Đã kết nối</span>';
    case 'connecting': return '<span class="badge badge-warning">Đang kết nối</span>';
    case 'failed': return '<span class="badge badge-error">Không kết nối được</span>';
    default: return '<span class="badge">Chưa cài đặt</span>';
  }
}
function pageSettings() {
  const st = S.status;
  const head = `<div class="page-head"><div><h1>Cài đặt</h1><p>WiFi, mật khẩu và thông tin hệ thống của gateway</p></div></div>`;
  if (!st) return head + `<div class="grid-2">${[0, 1].map(() => `<div class="card" style="padding:20px;display:grid;gap:14px" aria-busy="true">${[0, 1, 2].map(() => '<span class="skeleton" style="height:16px;width:70%"></span>').join('')}</div>`).join('')}</div>`;
  const w = st.wifi, sys = st.system, fw = st.firmware;
  const sig = w.state === 'connected' ? signal(w.rssi) : null;
  const wifiGroup = `<section class="card" aria-labelledby="g-wifi">
    <div class="group-head"><div class="group-icon">${ic('wifi', 'icon-20')}</div>
      <div class="grow"><h2 class="group-title" id="g-wifi">WiFi</h2><p class="group-desc">Mạng gateway dùng để mở trang quản lý</p></div>${wifiStateBadge(w)}</div>
    <dl class="rows" style="margin:0">
      <div class="row"><dt>Tên mạng</dt><dd>${w.ssid ? esc(w.ssid) : '<span class="muted">Chưa chọn</span>'}</dd></div>
      ${sig ? `<div class="row"><dt>Tín hiệu</dt><dd>${ic(sig.icon)}${sig.text} <span class="muted num">(${w.rssi} dBm)</span></dd></div>` : ''}
      ${sig && w.bssid ? `<div class="row"><dt>Điểm phát</dt><dd><span class="chip-mono">${esc(w.bssid)}</span><span class="muted num">kênh ${w.channel}</span></dd></div>` : ''}
      ${sig && w.connected_s >= 0 ? `<div class="row"><dt>Nối vào điểm phát này</dt><dd class="num">${fmtUptime(w.connected_s)} trước</dd></div>` : ''}
      ${sig && w.roams ? `<div class="row"><dt>Tự chuyển điểm phát</dt><dd><span class="num">${w.roams} lần</span><span class="muted">sang điểm mạnh hơn, từ lúc khởi động</span></dd></div>` : ''}
      ${w.ip ? `<div class="row"><dt>Địa chỉ IP</dt><dd><span class="chip-mono">${esc(w.ip)}</span></dd></div>` : ''}
      ${w.hostname && w.state === 'connected' ? `<div class="row"><dt>Địa chỉ truy cập</dt><dd><a href="http://${esc(w.hostname)}.local">http://${esc(w.hostname)}.local</a></dd></div>` : ''}
      ${w.state === 'failed' && w.error ? `<div class="row"><dt>Lỗi</dt><dd class="error-text">${esc(w.error)}</dd></div>` : ''}
      <div class="row"><dt>WiFi cài đặt</dt><dd>${w.ap?.active ? `<span class="badge badge-warning">Đang phát</span><span class="mono">${esc(w.ap.ssid)}</span>` : '<span class="badge">Tắt</span>'}</dd></div>
    </dl>
    <div class="group-foot"><button class="btn btn-outline" data-action="open-wifi">${ic('wifi')}Đổi mạng WiFi</button></div>
  </section>`;
  const secGroup = `<section class="card" aria-labelledby="g-sec">
    <div class="group-head"><div class="group-icon">${ic('shield', 'icon-20')}</div>
      <div class="grow"><h2 class="group-title" id="g-sec">Bảo mật</h2><p class="group-desc">Mật khẩu đăng nhập trang quản lý</p></div></div>
    <dl class="rows" style="margin:0">
      <div class="row"><dt>Mật khẩu quản trị</dt><dd><span class="badge badge-success">Đã đặt</span></dd></div>
      <div class="row"><dt>Đăng nhập</dt><dd>Trình duyệt này giữ đăng nhập 30 ngày</dd></div>
    </dl>
    <div class="group-foot">
      <button class="btn btn-outline" data-action="open-password">${ic('key')}Đổi mật khẩu</button>
      <button class="btn btn-ghost" data-action="logout">${ic('logout')}Đăng xuất</button>
    </div>
  </section>`;
  const sysGroup = `<section class="card" aria-labelledby="g-sys">
    <div class="group-head"><div class="group-icon">${ic('cpu', 'icon-20')}</div>
      <div class="grow"><h2 class="group-title" id="g-sys">Hệ thống</h2><p class="group-desc">Tình trạng phần cứng của hub, cập nhật 5 giây một lần</p></div></div>
    ${hwStats(sys)}
    <dl class="rows" style="margin:0">
      <div class="row"><dt>Firmware</dt><dd><span class="chip-mono">${esc(fw.version)}</span><span class="muted">build ${esc(fw.build)}</span>${fw.pending_verify ? '<span class="badge badge-warning">Đang chạy thử</span>' : ''}</dd></div>
      <div class="row"><dt>ESP-IDF</dt><dd class="mono">${esc(fw.idf)}</dd></div>
      <div class="row"><dt>Zigbee SDK</dt><dd class="mono">${esc(fw.zigbee)}</dd></div>
      <div class="row"><dt>Chip</dt><dd>${esc(sys.chip)}</dd></div>
      <div class="row"><dt>MAC</dt><dd><span class="chip-mono">${esc(sys.mac)}</span></dd></div>
      <div class="row"><dt>Thời gian chạy</dt><dd class="num">${fmtUptime(sys.uptime_s)}</dd></div>
      ${sys.tasks?.length ? `<div class="row"><dt>Dùng CPU nhiều nhất</dt><dd>${sys.tasks.slice(0, 3).map((t) => `<span class="chip-mono">${esc(t.name)}</span><span class="muted num">${nf1.format(t.pct)}%</span>`).join('')}</dd></div>` : ''}
      ${sys.flash_size ? `<div class="row"><dt>Bộ nhớ flash</dt><dd class="num">${fmtMB(sys.flash_size)}${sys.app_size ? `<span class="muted">firmware ${fmtMB(sys.app_size)} / vùng ${fmtMB(sys.app_partition_size)}</span>` : ''}</dd></div>` : ''}
      ${sys.nvs_total ? `<div class="row"><dt>Bộ nhớ cài đặt (NVS)</dt><dd class="num">${pct(sys.nvs_used, sys.nvs_total)}% <span class="muted">${nf.format(sys.nvs_used)} / ${nf.format(sys.nvs_total)} mục</span></dd></div>` : ''}
      <div class="row"><dt>Lần khởi động gần nhất</dt><dd>${esc(sys.reset_reason)}</dd></div>
    </dl>
    <div class="group-foot">
      <button class="btn btn-outline" data-action="open-ota">${ic('upload')}Cập nhật firmware</button>
      <button class="btn btn-ghost" data-action="open-reboot">${ic('power')}Khởi động lại</button>
    </div>
  </section>`;
  return head + `<div class="grid-2"><div class="stack">${wifiGroup}</div><div class="stack">${secGroup}</div></div>${sysGroup}`;
}

/* ---------- Phần cứng hub ---------- */
const pct = (a, b) => (b ? Math.round((a / b) * 100) : 0);
function hwTile(icon, label, value, bar, level, sub) {
  return `<div class="hw-tile">
    <span class="metric-label">${ic(icon)}${label}</span>
    <span class="metric-value num">${value}</span>
    ${bar != null ? `<div class="progress progress-sm ${level}" role="meter" aria-label="${label}" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${Math.round(bar)}"><div class="progress-bar" style="width:${Math.min(100, Math.max(2, bar))}%"></div></div>` : ''}
    <span class="hint">${sub}</span>
  </div>`;
}
function hwStats(sys) {
  const ramUsed = sys.heap_total ? pct(sys.heap_total - sys.heap_free, sys.heap_total) : null;
  const cpu = sys.cpu_pct;
  const t = sys.temp_c;
  const tLevel = t == null ? '' : t >= 75 ? 'is-error' : t >= 60 ? 'is-warning' : '';
  const tText = t == null ? 'Chưa đọc được' : t >= 75 ? 'Quá nóng, để mạch nơi thoáng' : t >= 60 ? 'Hơi nóng' : 'Bình thường';
  const app = sys.app_size && sys.app_partition_size ? pct(sys.app_size, sys.app_partition_size) : null;
  return `<div class="hw-stats">
    ${hwTile('cpu', 'CPU', cpu == null ? '—' : `${nf1.format(cpu)} %`, cpu, cpu >= 80 ? 'is-warning' : '', cpu == null ? 'Đang đo…' : 'Trung bình 5 giây')}
    ${ramUsed == null ? '' : hwTile('memory-stick', 'RAM', `${ramUsed} %`, ramUsed, ramUsed >= 85 ? 'is-warning' : '', `Trống ${fmtKB(sys.heap_free)} / ${fmtKB(sys.heap_total)}`)}
    ${hwTile('thermometer', 'Nhiệt độ chip', t == null ? '—' : `${nf1.format(t)} °C`, t == null ? null : (t / 80) * 100, tLevel, tText)}
    ${app == null ? '' : hwTile('hard-drive', 'Vùng firmware', `${app} %`, app, app >= 90 ? 'is-warning' : '', `${fmtMB(sys.app_size)} / ${fmtMB(sys.app_partition_size)}`)}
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
    d.addEventListener('close', () => { S.dialog = null; S.wifi = null; S.ota = null; });
    // Đang gửi firmware thì không cho đóng nhầm (Esc, bấm ra ngoài)
    d.addEventListener('cancel', (e) => { if (S.ota?.sending) e.preventDefault(); });
    d.addEventListener('click', (e) => { if (e.target === d && !S.ota?.sending) d.close(); });
    document.body.append(d);
  }
  return d;
}
function openDialog(name, arg = null) {
  const d = dialogEl();
  S.dialog = name;
  S.dialogArg = arg;
  d.className = 'dlg' + (name === 'wifi' || name === 'pair' || name === 'device' ? ' dlg-tall' : '');
  d.innerHTML = dialogHtml(name);
  if (!d.open) d.showModal();
  if (name === 'wifi') { S.wifi = newWifiState(); renderWifiPicker(); scanWifi(); }
  if (name === 'ota') { S.ota = { file: null, info: null, error: '', sending: false, sent: 0, total: 0 }; renderOta(); }
  if (name !== 'ota') d.querySelector('input')?.focus();
}
const dlgHead = (title, desc) => `<div class="dlg-head"><div class="grow"><h2 id="dlg-title">${title}</h2>${desc ? `<p>${desc}</p>` : ''}</div>
  <button class="btn btn-ghost btn-icon" data-action="close-dialog" aria-label="Đóng">${ic('x')}</button></div>`;
// Phần thay đổi theo thời gian thực trong hộp thoại thiết bị: nút gạt, số đo điện (vẽ lại tại chỗ, không đụng ô tên)
function deviceLiveHtml(d) {
  const eps = onoffEps(d);
  const p = d.power;
  const tile = (icon, label, value) => `<div class="metric"><span class="metric-label">${ic(icon)}${label}</span><span class="metric-value num">${value}</span></div>`;
  let html = '';
  if (d.offline) html += alertBox('error', 'Thiết bị không trả lời 3 lần đọc liên tiếp. Kiểm tra thiết bị còn điện, hoặc nó ở quá xa router gần nhất.');
  if (eps.length) {
    html += `<div class="field"><span class="section-label">${eps.length > 1 ? 'Các nút' : 'Bật/tắt'}</span>
      <div class="card list">${eps.map((e) => {
        const st = e.on == null ? 'Chưa biết trạng thái' : e.on ? 'Đang bật' : 'Đang tắt';
        const multi = eps.length > 1;
        return `<div class="list-item"><span class="grow"><span class="title">${multi ? esc(epLabel(d, e)) : st}</span>
        <span class="sub">${multi ? `${st} · ` : ''}endpoint ${e.ep}</span></span>${switchBtn(d, e, false)}</div>`;
      }).join('')}</div></div>`;
  } else if (d.endpoints == null && d.type === 'router') {
    html += '<p class="muted">Đang hỏi thiết bị có những nút nào…</p>';
  }
  if (p) {
    html += `<div class="field"><span class="section-label">Điện năng</span><div class="metrics">
        ${p.power != null ? tile('zap', 'Công suất', fmtW(p.power)) : ''}
        ${p.voltage != null ? tile('plug', 'Điện áp', `${nf1.format(p.voltage)} V`) : ''}
        ${p.current != null ? tile('activity', 'Dòng điện', `${nf3.format(p.current)} A`) : ''}
        ${p.energy != null ? tile('gauge', 'Đã dùng', `${nf2.format(p.energy)} kWh`) : ''}
      </div><p class="hint">Đo ${timeAgo(p.updated_s)}. Ổ tự báo khi số đo thay đổi; im lặng quá 1 phút thì gateway hỏi lại.</p></div>`;
  } else if (hasMeter(d)) {
    html += '<p class="muted">Chưa có số đo điện. Gateway đã đăng ký nhận, ổ cắm sẽ gửi trong ít phút.</p>';
  }
  return html;
}
function refreshDeviceLive() {
  const box = $('#dev-live');
  const d = (S.devices || []).find((x) => x.ieee === S.dialogArg);
  if (box && d) box.innerHTML = deviceLiveHtml(d);
}
function endpointRows(d) {
  if (!d.endpoints?.length) return '';
  const chips = (list) => list.map((c) => `<span class="chip-mono" title="${hex4(c)}">${CLUSTERS[c] ? esc(CLUSTERS[c]) : hex4(c)}</span>`).join('');
  return d.endpoints.map((e) => `<div class="row"><dt>Endpoint ${e.ep}</dt><dd class="cl-list">${chips(e.in) || '<span class="muted">Không có cluster vào</span>'}${e.out.length ? `<span class="muted">ra:</span>${chips(e.out)}` : ''}</dd></div>`).join('');
}
function dialogHtml(name) {
  if (name === 'pair') {
    const joins = S.status?.zigbee?.recent_joins || [];
    const fresh = joins.filter((j) => j.ago_s < 600);
    return `${dlgHead('Ghép thiết bị', 'Gateway cho phép thiết bị mới vào mạng trong thời gian đếm ngược')}
      <div class="dlg-body">
        <div id="pair-state">${pairStateHtml()}</div>
        <div class="field">
          <span class="section-label">Cách đưa thiết bị vào chế độ ghép</span>
          <ol class="howto">
            <li><strong>Ổ cắm, công tắc:</strong> giữ nút 5–10 giây đến khi đèn nháy nhanh.</li>
            <li><strong>Cảm biến chạy pin:</strong> giữ nút reset (thường cần que chọc) khoảng 5 giây.</li>
            <li><strong>Bóng đèn:</strong> bật tắt công tắc 5–6 lần liên tục đến khi đèn nháy.</li>
          </ol>
          <p class="hint">Thiết bị đang ghép với gateway Tuya sẽ rời app Tuya sau khi reset.</p>
        </div>
        <div class="field">
          <span class="section-label">Thiết bị vào mạng trong 10 phút qua</span>
          <div id="pair-joins">${fresh.length ? `<div class="card list">${fresh.map((j) => `<div class="list-item"><span class="item-icon">${ic('cable')}</span><div class="grow"><div class="title">Thiết bị <span class="mono">${hex4(j.short_addr)}</span></div><div class="sub">${timeAgo(j.ago_s)}</div></div><span class="badge badge-success">Đã vào mạng</span></div>`).join('')}</div>` : '<p class="muted">Chưa có thiết bị nào. Thiết bị vào mạng sẽ hiện ngay tại đây.</p>'}</div>
        </div>
      </div>
      <div class="dlg-foot">${pairFootHtml()}</div>`;
  }
  if (name === 'wifi') {
    return `${dlgHead('Đổi mạng WiFi', 'Gateway sẽ rời mạng hiện tại và vào mạng mới. Thiết bị Zigbee không bị ảnh hưởng.')}
      <form class="dlg-body" id="wifi-form" novalidate><div id="wifi-picker" class="stack"></div></form>
      <div class="dlg-foot"><button class="btn btn-outline" data-action="close-dialog">Huỷ</button>
        <button class="btn btn-primary" type="submit" form="wifi-form">Kết nối</button></div>`;
  }
  if (name === 'password') {
    return `${dlgHead('Đổi mật khẩu', 'Trình duyệt khác đang đăng nhập sẽ phải đăng nhập lại.')}
      <form class="dlg-body" id="password-form" novalidate>
        ${passwordField({ id: 'cp', label: 'Mật khẩu hiện tại' })}
        ${passwordField({ id: 'np', label: 'Mật khẩu mới', autocomplete: 'new-password', hint: 'Ít nhất 8 ký tự.' })}
        ${passwordField({ id: 'np2', label: 'Nhập lại mật khẩu mới', autocomplete: 'new-password' })}
        <div id="form-error"></div>
      </form>
      <div class="dlg-foot"><button class="btn btn-outline" data-action="close-dialog">Huỷ</button>
        <button class="btn btn-primary" type="submit" form="password-form">Đổi mật khẩu</button></div>`;
  }
  if (name === 'device') {
    const d = (S.devices || []).find((x) => x.ieee === S.dialogArg);
    if (!d) return `${dlgHead('Không tìm thấy thiết bị', 'Thiết bị có thể đã rời mạng.')}<div class="dlg-foot"><button class="btn btn-primary" data-action="close-dialog">Đóng</button></div>`;
    const l = lqiLevel(d.lqi);
    const via = d.parent == null ? '<span class="muted">Chưa biết, chờ lần quét bản đồ sau</span>' : d.parent === 0 ? 'Nối thẳng vào gateway' : `Qua ${esc(nodeName(d.parent))}`;
    const v = d.sensor;
    const tile = (icon, label, value, extra = '') => `<div class="metric"><span class="metric-label">${ic(icon)}${label}</span><span class="metric-value num">${value}</span>${extra}</div>`;
    const readings = isClimate(d) || v ? `<div class="field">
          <span class="section-label">Số đo</span>
          ${v ? `<div class="metrics">
            ${v.temperature != null ? tile('thermometer', 'Nhiệt độ', `${nf1.format(v.temperature)} °C`) : ''}
            ${v.humidity != null ? tile('droplet', 'Độ ẩm', `${nf0.format(v.humidity)} %`) : ''}
            ${v.battery != null || v.voltage != null ? tile(lowBattery(d) ? 'battery-low' : 'battery', 'Pin', v.battery != null ? `${nf0.format(v.battery)} %` : `${nf1.format(v.voltage)} V`, lowBattery(d) ? '<span class="badge badge-warning">Sắp hết pin</span>' : v.voltage != null && v.battery != null ? `<span class="muted num">${nf1.format(v.voltage)} V</span>` : '') : ''}
          </div>
          <p class="hint">Cập nhật ${timeAgo(v.updated_s)}. Cảm biến tự gửi khi số đo thay đổi, thường vài phút một lần.</p>`
          : '<p class="muted">Chưa có số đo. Gateway đã đăng ký nhận, cảm biến sẽ gửi trong vài phút tới.</p>'}
        </div>` : '';
    return `${dlgHead(esc(devName(d)), d.interviewed ? esc([d.manufacturer, d.model].filter(Boolean).join(' · ')) : 'Chưa đọc được tên hãng và model')}
      <form class="dlg-body" id="device-form" novalidate>
        <div id="dev-live" class="stack">${deviceLiveHtml(d)}</div>
        ${readings}
        <div class="field">
          <label class="label" for="dev-name">Tên hiển thị</label>
          <input class="input" id="dev-name" name="name" maxlength="31" autocomplete="off" value="${esc(d.name)}" placeholder="${esc(d.model || 'Ví dụ: Ổ cắm phòng khách')}" aria-describedby="dev-name-hint">
          <p class="hint" id="dev-name-hint">Ví dụ: Ổ cắm phòng khách. Tối đa khoảng 15 chữ có dấu.</p>
        </div>
        <div id="form-error"></div>
        <div class="field">
          <span class="section-label">Thông tin kỹ thuật</span>
          <dl class="rows card" style="margin:0">
            <div class="row"><dt>Sóng</dt><dd>${signalBadge(d.lqi)}${d.lqi != null ? `<span class="muted num">LQI ${d.lqi}/255${d.rssi != null ? `, ${d.rssi} dBm` : ''}${S.map?.scanned_ago_s >= 0 ? `, đo ${timeAgo(S.map.scanned_ago_s)}` : ''}</span>` : ''}</dd></div>
            <div class="row"><dt>Nối vào mạng</dt><dd>${via}</dd></div>
            ${devKind(d) ? `<div class="row"><dt>Chức năng</dt><dd>${devKind(d)}</dd></div>` : ''}
            <div class="row"><dt>Loại</dt><dd>${d.type === 'router' ? 'Router (cắm điện, chuyển tiếp sóng)' : d.type === 'end_device' ? 'Thiết bị cuối' : '<span class="muted">Chưa biết</span>'}</dd></div>
            <div class="row"><dt>Nguồn điện</dt><dd>${POWER[d.power_source & 0x7f] || '<span class="muted">Chưa biết</span>'}</dd></div>
            <div class="row"><dt>Hãng</dt><dd>${d.manufacturer ? `<span class="chip-mono">${esc(d.manufacturer)}</span>` : '<span class="muted">Chưa biết</span>'}</dd></div>
            <div class="row"><dt>Model</dt><dd>${d.model ? `<span class="chip-mono">${esc(d.model)}</span>` : '<span class="muted">Chưa biết</span>'}</dd></div>
            <div class="row"><dt>Lần cuối</dt><dd>${lastSeen(d)}</dd></div>
            <div class="row"><dt>IEEE</dt><dd><span class="chip-mono">${esc(d.ieee)}</span></dd></div>
            <div class="row"><dt>Địa chỉ mạng</dt><dd><span class="chip-mono">${hex4(d.short_addr)}</span></dd></div>
            ${endpointRows(d)}
          </dl>
        </div>
      </form>
      <div class="dlg-foot"><button class="btn btn-outline" data-action="close-dialog">Huỷ</button>
        <button class="btn btn-primary" type="submit" form="device-form">Lưu tên</button></div>`;
  }
  if (name === 'ota') {
    const fw = S.status?.firmware || {};
    return `${dlgHead('Cập nhật firmware', 'Thiết bị Zigbee và cài đặt giữ nguyên, không cần ghép lại.')}
      <form class="dlg-body" id="ota-form" novalidate>
        <dl class="rows card" style="margin:0">
          <div class="row"><dt>Đang chạy</dt><dd><span class="chip-mono">${esc(fw.version || '—')}</span><span class="muted">build ${esc(fw.build || '—')}</span></dd></div>
        </dl>
        <div id="ota-body" class="stack"></div>
      </form>
      <div class="dlg-foot" id="ota-foot"></div>`;
  }
  if (name === 'reboot') {
    return `${dlgHead('Khởi động lại gateway?', 'Mất khoảng 10 giây. Mạng Zigbee và thiết bị đã ghép giữ nguyên, không cần ghép lại.')}
      <div class="dlg-foot"><button class="btn btn-outline" data-action="close-dialog">Huỷ</button>
        <button class="btn btn-primary" data-action="reboot">${ic('power')}Khởi động lại</button></div>`;
  }
  return '';
}
/* ---------- Cập nhật firmware ---------- */
const fmtMB = (b) => `${(b / 1048576).toLocaleString('vi-VN', { maximumFractionDigits: 2 })} MB`;
// Đọc phần đầu file .bin: header ảnh ESP (24 byte) + header đoạn (8 byte) + esp_app_desc_t
async function readFwInfo(file) {
  const b = new Uint8Array(await file.slice(0, 256).arrayBuffer());
  if (b.length < 256 || b[0] !== 0xe9) return { error: 'File này không phải firmware ESP32. Chọn file zigbee_gateway.bin trong thư mục firmware/build.' };
  const dv = new DataView(b.buffer);
  if (dv.getUint32(32, true) !== 0xabcd5432) return { error: 'File firmware thiếu thông tin phiên bản, có thể đã hỏng.' };
  const str = (off, len) => new TextDecoder().decode(b.subarray(off, off + len)).replace(/\0.*$/s, '');
  return { version: str(48, 32), project: str(80, 32), time: str(112, 16), date: str(128, 16) };
}
function renderOta() {
  const o = S.ota;
  const body = $('#ota-body'), foot = $('#ota-foot');
  if (!o || !body) return;
  const pct = o.total ? Math.round((o.sent / o.total) * 100) : 0;
  let html = `<div class="field">
      <span class="label" id="ota-file-label">File firmware</span>
      <label class="file-pick${o.sending ? ' disabled' : ''}">
        <input class="sr-only" type="file" id="ota-file" accept=".bin" ${o.sending ? 'disabled' : ''} aria-labelledby="ota-file-label" aria-describedby="ota-file-hint">
        <span class="file-btn">${ic('upload')}${o.file ? 'Chọn file khác' : 'Chọn file'}</span>
        <span class="file-name${o.file ? '' : ' muted'}">${o.file ? esc(o.file.name) : 'Chưa chọn file'}</span>
      </label>
      <p class="hint" id="ota-file-hint">File <span class="mono">zigbee_gateway.bin</span> trong thư mục <span class="mono">firmware/build</span>, sau khi chạy <span class="mono">idf.py build</span>.</p>
    </div>`;
  if (o.file && o.info && !o.info.error) {
    html += `<dl class="rows card" style="margin:0">
        <div class="row"><dt>Bản mới</dt><dd><span class="chip-mono">${esc(o.info.version)}</span><span class="muted">build ${esc(o.info.date)} ${esc(o.info.time)}</span></dd></div>
        <div class="row"><dt>Dung lượng</dt><dd class="num">${fmtMB(o.file.size)}</dd></div>
      </dl>`;
  }
  if (o.sending) {
    const label = o.sent < o.total ? `Đang tải lên ${pct}%` : 'Đang kiểm tra và ghi firmware…';
    html += `<div class="field" aria-live="polite">
        <div class="progress-meta"><span>${label}</span><span class="muted num">${fmtMB(o.sent)} / ${fmtMB(o.total)}</span></div>
        <div class="progress" role="progressbar" aria-label="Tiến độ tải firmware" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${pct}"><div class="progress-bar" style="width:${pct}%"></div></div>
        <p class="hint">Giữ trang này mở đến khi xong, khoảng 30 giây.</p>
      </div>`;
  }
  if (o.error) html += alertBox('error', esc(o.error));
  else if (o.info?.error) html += alertBox('error', esc(o.info.error));
  else if (!o.sending) html += alertBox('info', 'Gateway tự khởi động lại sau khi nạp. Nếu bản mới lỗi ngay lúc khởi động, gateway tự quay về bản đang chạy.');
  const keep = $('#ota-file')?.files;
  body.innerHTML = html;
  if (keep?.length) $('#ota-file').files = keep;
  const ready = o.file && o.info && !o.info.error;
  foot.innerHTML = `<button class="btn btn-outline" data-action="close-dialog" ${o.sending ? 'disabled' : ''}>Huỷ</button>
    <button class="btn btn-primary" type="submit" form="ota-form" ${ready && !o.sending ? '' : 'disabled'}>${o.sending ? spinnerLabel('Đang cập nhật…') : `${ic('upload')}Nạp firmware`}</button>`;
}
async function onOtaFile(input) {
  const o = S.ota;
  const file = input.files[0] || null;
  o.file = file; o.info = null; o.error = '';
  if (file) {
    if (file.size > 4 * 1048576) o.info = { error: `File nặng ${fmtMB(file.size)}, vượt chỗ trống 4 MB của gateway.` };
    else {
      try { o.info = await readFwInfo(file); } catch { o.info = { error: 'Không đọc được file, chọn lại.' }; }
      const cur = S.status?.firmware;
      if (!o.info.error && o.info.project && cur?.project && o.info.project !== cur.project) o.info = { error: `Đây là firmware “${o.info.project}”, không phải firmware của gateway này.` };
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
  xhr.onerror = () => fail('Mất kết nối tới gateway khi đang tải lên. Firmware cũ vẫn chạy, thử lại.');
  xhr.onload = () => {
    let data = null;
    try { data = JSON.parse(xhr.responseText); } catch { /* không có thân */ }
    if (xhr.status === 401) { S.session = { ...(S.session || {}), authenticated: false }; render(); return; }
    if (xhr.status !== 200) return fail(`Chưa nạp được: ${data?.error || `HTTP ${xhr.status}`}`);
    S.ota.sending = false;
    $('#dlg').close();
    S.rebooting = true;
    renderApp();
    toast('Đã nạp firmware, gateway đang khởi động lại');
    setTimeout(() => waitBack(prev), 5000);
  };
  xhr.send(o.file);
}

function pairStateHtml() {
  const left = permitLeft();
  const total = S.status?.zigbee?.permit_total_s || 180;
  const C = 2 * Math.PI * 28;
  const off = left ? C * (1 - left / total) : C;
  return left
    ? `<div class="countdown" role="status">
        <div class="countdown-ring"><svg viewBox="0 0 64 64" aria-hidden="true"><circle class="track" cx="32" cy="32" r="28"/><circle class="bar" cx="32" cy="32" r="28" stroke-dasharray="${C.toFixed(1)}" stroke-dashoffset="${off.toFixed(1)}" data-ring/></svg>${ic('radar', 'icon-24')}</div>
        <div><div class="countdown-time" data-countdown>${fmtClock(left)}</div><p class="muted">Đang mở ghép, reset thiết bị ngay bây giờ</p></div>
      </div>`
    : `<div class="countdown" style="background:var(--muted)">
        <div class="countdown-ring"><svg viewBox="0 0 64 64" aria-hidden="true"><circle class="track" cx="32" cy="32" r="28" style="stroke:var(--border)"/></svg>${ic('radar', 'icon-24 muted')}</div>
        <div><div class="countdown-time muted">Đã đóng</div><p class="muted">Bấm “Mở ghép 3 phút” để thêm thiết bị</p></div>
      </div>`;
}
function pairFootHtml() {
  return permitLeft()
    ? `<button class="btn btn-outline" data-action="stop-permit">Dừng ghép</button><button class="btn btn-primary" data-action="close-dialog">Xong</button>`
    : `<button class="btn btn-outline" data-action="close-dialog">Đóng</button><button class="btn btn-primary" data-action="start-permit">${ic('radar')}Mở ghép 3 phút</button>`;
}
function refreshPairDialog() {
  if (S.dialog !== 'pair') return;
  const d = $('#dlg');
  const body = d.querySelector('.dlg-body');
  const scroll = body?.scrollTop || 0;
  d.innerHTML = dialogHtml('pair');
  d.querySelector('.dlg-body').scrollTop = scroll;
}

/* ---------- Hành động ---------- */
async function setPermit(seconds, btn) {
  setBusy(btn, true, seconds ? 'Đang mở…' : 'Đang dừng…');
  try {
    const r = await api('POST', '/api/zigbee/permit', { seconds });
    applyPermit(r.permit_join_s, r.permit_total_s);
    toast(seconds ? 'Đã mở ghép thiết bị trong 3 phút' : 'Đã dừng ghép thiết bị');
  } catch (e) {
    setBusy(btn, false);
    toast(`Chưa ${seconds ? 'mở' : 'dừng'} ghép được: ${e.message}`, 'err');
  }
}
function applyPermit(left, total) {
  S.permitUntil = left ? Date.now() + left * 1000 : 0;
  if (S.status?.zigbee) { S.status.zigbee.permit_join_s = left; if (total) S.status.zigbee.permit_total_s = total; }
  if (S.session?.authenticated) { renderApp(); refreshPairDialog(); }
}

const actions = {
  reveal(btn) {
    const input = document.getElementById(btn.dataset.for);
    const show = input.type === 'password';
    input.type = show ? 'text' : 'password';
    btn.setAttribute('aria-pressed', String(show));
    btn.setAttribute('aria-label', show ? 'Ẩn mật khẩu' : 'Hiện mật khẩu');
    btn.innerHTML = ic(show ? 'eye-off' : 'eye');
  },
  'scan-wifi': () => scanWifi(),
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
  'open-device'(btn) { openDialog('device', btn.dataset.ieee); },
  'toggle-onoff'(btn) { toggleOnOff(btn.dataset.ieee, Number(btn.dataset.ep)); },
  'reload-devices'() { S.devicesError = ''; S.devices = null; renderApp(); loadDevices(); },
  async 'scan-map'(btn) {
    setBusy(btn, true, 'Đang quét…');
    try {
      await api('POST', '/api/zigbee/map/scan');
      if (S.map) S.map.scanning = true;
      renderApp();
      setTimeout(loadMap, 3000);
    } catch (e) {
      setBusy(btn, false);
      toast(`Chưa quét được: ${e.message}`, 'err');
    }
  },
  'start-permit'(btn) { setPermit(180, btn); },
  'stop-permit'(btn) { setPermit(0, btn); },
  'open-wifi'() { openDialog('wifi'); },
  'open-password'() { openDialog('password'); },
  'open-reboot'() { openDialog('reboot'); },
  'open-ota'() { openDialog('ota'); },
  'close-dialog'() { $('#dlg')?.close(); },
  async logout() {
    try { await api('POST', '/api/logout'); } catch { /* bỏ qua */ }
    S.session = { ...S.session, authenticated: false };
    render();
  },
  async reboot(btn) {
    setBusy(btn, true, 'Đang gửi lệnh…');
    try {
      await api('POST', '/api/reboot');
      $('#dlg').close();
      S.rebooting = true;
      renderApp();
      toast('Đã gửi lệnh khởi động lại');
      setTimeout(waitBack, 4000);
    } catch (e) {
      setBusy(btn, false);
      toast(`Chưa khởi động lại được: ${e.message}`, 'err');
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
      if (!prevFw) toast('Gateway đã chạy lại');
      else if (fw.partition && fw.partition === prevFw.partition) toast('Bản mới không khởi động được nên gateway đã quay về bản cũ', 'err');
      else toast(`Đã cập nhật lên bản ${fw.version}`);
      connectWs();
      return;
    } catch { await new Promise((r) => setTimeout(r, 1500)); }
  }
  S.rebooting = false; S.statusFailed = true; renderApp();
}

async function onPasswordChange(form) {
  const cur = $('#cp').value, p1 = $('#np').value, p2 = $('#np2').value;
  ['cp', 'np', 'np2'].forEach((id) => setFieldError(id, ''));
  if (!cur) { setFieldError('cp', 'Nhập mật khẩu hiện tại.'); $('#cp').focus(); return; }
  if (p1.length < 8) { setFieldError('np', 'Mật khẩu mới cần ít nhất 8 ký tự.'); $('#np').focus(); return; }
  if (p1 !== p2) { setFieldError('np2', 'Hai mật khẩu chưa khớp nhau.'); $('#np2').focus(); return; }
  const btn = $('#dlg [form=password-form]');
  setBusy(btn, true, 'Đang đổi…');
  try {
    await api('POST', '/api/password', { current: cur, new: p1 });
    $('#dlg').close();
    toast('Đã đổi mật khẩu');
  } catch (e) {
    setBusy(btn, false);
    if (e.status === 401) { setFieldError('cp', 'Mật khẩu hiện tại chưa đúng.'); $('#cp').select(); }
    else $('#form-error').innerHTML = alertBox('error', `Chưa đổi được mật khẩu: ${esc(e.message)}`);
  }
}
async function onWifiChange() {
  const choice = readWifiChoice();
  if (!choice) return;
  const btn = $('#dlg [form=wifi-form]');
  setBusy(btn, true, 'Đang kết nối…');
  try {
    await api('POST', '/api/wifi', choice);
  } catch (e) {
    setBusy(btn, false);
    S.wifi.error = `Chưa gửi được thông tin WiFi: ${e.message}`;
    renderWifiPicker();
    return;
  }
  $('#dlg').close();
  toast(`Gateway đang chuyển sang mạng “${choice.ssid}”. Nếu máy này không cùng mạng đó, trang sẽ mất kết nối.`);
}

async function onDeviceRename() {
  const ieee = S.dialogArg;
  const name = $('#dev-name').value.trim();
  if (new TextEncoder().encode(name).length > 31) { setFieldError('dev-name', 'Tên quá dài, bớt vài chữ.'); $('#dev-name').focus(); return; }
  const btn = $('#dlg [form=device-form]');
  setBusy(btn, true, 'Đang lưu…');
  try {
    await api('POST', '/api/devices/name', { ieee, name });
    const d = (S.devices || []).find((x) => x.ieee === ieee);
    if (d) d.name = name;
    $('#dlg').close();
    renderApp();
    toast(name ? `Đã đổi tên thành “${name}”` : 'Đã xoá tên, dùng lại tên model');
  } catch (e) {
    setBusy(btn, false);
    $('#form-error').innerHTML = alertBox('error', `Chưa lưu được tên: ${esc(e.message)}`);
  }
}

/* ---------- Bật/tắt ---------- */
function findEp(ieee, ep) {
  const d = (S.devices || []).find((x) => x.ieee === ieee);
  return { d, e: d?.endpoints?.find((x) => x.ep === ep) };
}
function redrawSwitches() {
  if (S.dialog === 'device') refreshDeviceLive(); else if (!S.dialog) renderApp();
}
// Đổi nút gạt ngay khi bấm; thiết bị báo lỗi (hoặc không trả lời 3 giây, báo qua WebSocket) thì trả về như cũ
async function toggleOnOff(ieee, ep) {
  const { d, e } = findEp(ieee, ep);
  const key = `${ieee}/${ep}`;
  if (!e || S.pending.has(key)) return;
  const prev = e.on, want = prev !== true;
  S.pending.set(key, { prev, want });
  e.on = want;
  redrawSwitches();
  try {
    await api('POST', '/api/devices/onoff', { ieee, ep, state: want ? 'on' : 'off' });
    // Mất WebSocket thì không nhận được kết quả: thôi chờ, lấy lại trạng thái thật từ gateway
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
  if (!ok && e) {
    e.on = p.prev;
    toast(`${devName(d || dev)}: ${error || 'chưa bật/tắt được'}`, 'err');
  }
  redrawSwitches();
}

/* ---------- Sự kiện chung ---------- */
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
});
document.addEventListener('change', (e) => {
  if (e.target.id === 'ota-file') onOtaFile(e.target);
});
document.addEventListener('input', (e) => {
  // Trường đã báo lỗi: gõ lại thì gỡ lỗi ngay
  if (e.target.getAttribute('aria-invalid') === 'true') setFieldError(e.target.id, '');
});
window.addEventListener('hashchange', () => {
  const r = location.hash.replace('#/', '');
  S.route = ROUTES[r] ? r : 'devices';
  if (S.session?.authenticated && !S.session.setup_required) { renderApp(); window.scrollTo(0, 0); if (S.route === 'network') loadMap(); }
});

/* ---------- Đồng hồ đếm ngược ghép ---------- */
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
    if (ev.type === 'permit_join') applyPermit(ev.seconds, ev.total);
    else if (ev.type === 'device_joined') {
      const z = S.status?.zigbee;
      if (z) {
        z.recent_joins = [{ short_addr: ev.short_addr, ieee: ev.ieee, ago_s: 0 }, ...(z.recent_joins || []).filter((j) => j.short_addr !== ev.short_addr)];
      }
      toast(`Thiết bị ${hex4(ev.short_addr)} đã vào mạng`);
      renderApp(); refreshPairDialog();
    } else if (ev.type === 'devices') {
      loadDevices();
    } else if (ev.type === 'onoff_result') {
      onoffDone(`${ev.ieee}/${ev.ep}`, ev.ok, ev.error);
    } else if (ev.type === 'map') {
      loadMap();
      if (!S.map?.scanning) loadDevices(); // quét xong: sóng từng thiết bị đã cập nhật
    } else if (ev.type === 'wifi' && S.status) {
      S.status.wifi = ev.wifi; if (S.route === 'settings') renderApp();
    }
  };
  ws.onclose = () => { if (S.session?.authenticated) wsTimer = setTimeout(connectWs, 3000); };
}

/* ---------- Tải thiết bị / bản đồ ---------- */
let devLoading = false, mapLoading = false;
async function loadDevices() {
  if (devLoading || S.status?.zigbee?.state !== 'running') return;
  devLoading = true;
  try {
    const r = await api('GET', '/api/devices');
    S.devices = r.devices || []; S.devicesError = '';
    // Lệnh còn đang chờ: giữ trạng thái vừa bấm, gateway chỉ đổi khi thiết bị trả lời
    for (const [key, p] of S.pending) {
      const [ieee, ep] = key.split('/');
      const { e } = findEp(ieee, Number(ep));
      if (e) e.on = p.want;
    }
  } catch (e) { S.devicesError = e.message; }
  devLoading = false;
  if (S.dialog === 'device') { refreshDeviceLive(); return; } // không vẽ lại cả hộp thoại khi đang sửa tên
  if (!S.setupFlow && S.session?.authenticated) renderApp();
}
async function loadMap() {
  if (mapLoading || S.status?.zigbee?.state !== 'running') return;
  mapLoading = true;
  try { S.map = await api('GET', '/api/zigbee/map'); S.mapError = ''; } catch (e) { S.mapError = e.message; }
  mapLoading = false;
  if (S.route === 'network' && !S.dialog) renderApp();
  if (S.map?.scanning) setTimeout(loadMap, 3000);
}

/* ---------- Tải trạng thái định kỳ ---------- */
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
    if (!S.setupFlow && S.dialog !== 'device') { renderApp(); if (!firstLoad) refreshPairDialog(); }
    loadDevices();
    if (S.route === 'network' && (!S.map || firstLoad)) loadMap();
  } catch (e) {
    if (e.status !== 401 && !S.statusFailed) { S.statusFailed = true; renderApp(); }
  }
  if (S.session?.authenticated) pollTimer = setTimeout(poll, document.hidden ? 30000 : 5000);
}
document.addEventListener('visibilitychange', () => { if (!document.hidden) poll(); });

/* ---------- Khởi động ---------- */
function startApp() {
  const r = location.hash.replace('#/', '');
  S.route = ROUTES[r] ? r : 'devices';
  renderApp();
  poll();
  connectWs();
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
  try {
    S.session = await api('GET', '/api/session');
  } catch (e) {
    $('#app').innerHTML = `<main class="solo">${soloBrand()}<div class="card solo-card">${alertBox('error', 'Không kết nối được tới gateway. Kiểm tra máy đang cùng mạng WiFi với gateway rồi tải lại trang.')}<button class="btn btn-primary" onclick="location.reload()">${ic('refresh')}Tải lại</button></div></main>`;
    return;
  }
  render();
})();
