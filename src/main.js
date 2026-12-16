const { invoke } = window.__TAURI__.core;
const $ = s => document.querySelector(s);
const store = {
  get(k, d) { try { return JSON.parse(localStorage.getItem(k)) ?? d; } catch { return d; } },
  set(k, v) { localStorage.setItem(k, JSON.stringify(v)); },
};

/* ---------- i18n (English default, switchable in Settings) ---------- */
const I18N = {
  en: {
    handleTip: 'Drag up/down to move • Hold or click to open',
    btnMusic: 'Search & play music',
    btnTabs: 'Hover to switch open apps',
    btnDisplay: 'Switch display (Screen 1 / Screen 2 / Extend)',
    btnSettings: 'Settings',
    dispInternal: 'Screen 1 only',
    dispExternal: 'Screen 2 only',
    dispExtend: 'Extend (2 screens)',
    dispClone: 'Duplicate (2 screens)',
    searchPlaceholder: 'Search songs…',
    searchBtn: 'Search',
    tabResults: 'Results',
    tabQueue: 'Queue',
    tabFavs: 'Favorites',
    tabPlaylists: 'Playlists',
    sysPrev: 'Previous (external app)',
    sysPlay: 'Play / Pause (external app)',
    sysNext: 'Next (external app)',
    notPlaying: 'Not playing',
    fav: 'Favorite',
    prev: 'Previous',
    playPause: 'Play / Pause',
    next: 'Next',
    scrollMore: 'Scroll wheel to see more',
    settingsTitle: 'Settings',
    autostart: 'Start with Windows',
    language: 'Language',
    edge: 'Screen edge',
    edgeLeft: 'Left',
    edgeRight: 'Right',
    theme: 'Theme',
    themeSystem: 'System',
    themeDark: 'Dark',
    themeLight: 'Light',
    sourcesLegend: 'Music sources (ad-free)',
    srcYoutube: 'YouTube (via yt-dlp)',
    srcLocal: 'Local music files',
    quit: 'Quit GNotch',
    speedTip: 'Playback speed (click / scroll / right-click = 1x)',
    empty: 'Empty',
    searching: 'Searching…',
    resultsCount: n => `${n} results`,
    noResults: 'No songs found',
    enableYtHint: 'No results · Enable YouTube in ⚙ Settings',
    loadingAudio: 'Loading audio stream…',
    addedQueue: 'Added to queue',
    addQueue: 'Add to queue',
    addPlaylist: 'Add to playlist',
    removeQueue: 'Remove from queue',
    removePlaylist: 'Remove from playlist',
    promptPlaylist: names => `Add to which playlist?${names.length ? ' (' + names.join(', ') + ')' : ''}`,
    defaultPlaylist: 'My Playlist',
    addedTo: n => `Added to "${n}"`,
    deletePlaylist: n => `Delete playlist "${n}"?`,
    noPlaylists: 'No playlists yet. Click ≡ on a track to create one.',
    tracksCount: n => `${n} tracks`,
    sourceErr: s => `${s} failed, trying another source…`,
    playFailed: "Couldn't play track, skipping…",
    ytReady: 'Direct YouTube stream ready (yt-dlp fallback installed).',
    ytMissing: 'Direct YouTube stream active (yt-dlp downloads only if needed).',
    checkUpdate: 'Check for updates',
    checkingUpdate: 'Checking…',
    upToDate: 'You are on the latest version.',
    updateErr: 'No release available yet.',
    localLabel: 'Local',
    secTrending: 'Trending',
    secNew: 'Newest',
    secClassic: 'Earlier',
    secMore: 'More',
    discoverStatus: 'Trending & New Releases',
    shareTitle: 'Voice Chat Share',
    shareOff: 'OFF',
    shareLive: 'LIVE',
    shareRefresh: 'Refresh audio devices',
    shareVol: 'Teammate vol',
    shareOut: 'Output',
    shareMixMic: 'Mix my mic + auto-duck',
    shareMic: 'My mic',
    shareTipBtn: 'Share music to Discord / Messenger (click: panel • right-click: ON/OFF)',
    shareMiniTip: 'Share music to Voice Chat (ON/OFF)',
    shareTip: 'Discord / Messenger: set Mic = CABLE Output & disable Noise Suppression.',
    shareSetupDesc: 'Install free VB-Cable so Discord, Messenger & games can hear GNotch music.',
    shareInstall: 'Install VB-Cable (Free)',
    shareInstalling: 'Downloading VB-Cable…',
    shareInstalledHint: 'Follow the installer window, then click Refresh.',
    shareSetupSteps: '1. Install VB-Cable & Refresh • 2. Set Mic = CABLE Output in Discord / Messenger',
    shareNeedCable: 'Virtual audio cable not found. Install VB-Cable first.',
    shareNeedPerm: 'Allow microphone permission so GNotch can route audio to CABLE Input.',
    shareNoMic: 'Sharing music (no physical mic active — teammates hear music only).',
    shareErr: e => `Share failed: ${e}`,
    defaultMic: 'Default microphone',
  },
  vi: {
    handleTip: 'Kéo lên/xuống để di chuyển • Giữ chuột hoặc bấm để mở',
    btnMusic: 'Tìm & phát nhạc',
    btnTabs: 'Di chuột để xem các tab đang mở',
    btnDisplay: 'Chuyển hiển thị màn hình (Màn 1 / Màn 2 / 2 màn)',
    btnSettings: 'Cài đặt',
    dispInternal: 'Chỉ màn hình 1',
    dispExternal: 'Chỉ màn hình 2',
    dispExtend: 'Mở rộng (2 màn hình)',
    dispClone: 'Nhân bản (2 màn hình)',
    searchPlaceholder: 'Tìm bài hát…',
    searchBtn: 'Tìm',
    tabResults: 'Kết quả',
    tabQueue: 'Hàng đợi',
    tabFavs: 'Yêu thích',
    tabPlaylists: 'Playlist',
    sysPrev: 'Bài trước (app ngoài)',
    sysPlay: 'Phát / Tạm dừng (app ngoài)',
    sysNext: 'Bài tiếp (app ngoài)',
    notPlaying: 'Chưa phát',
    fav: 'Yêu thích',
    prev: 'Bài trước',
    playPause: 'Phát / Tạm dừng',
    next: 'Bài tiếp',
    scrollMore: 'Lăn chuột để xem thêm',
    settingsTitle: 'Cài đặt',
    autostart: 'Khởi động cùng Windows',
    language: 'Ngôn ngữ',
    edge: 'Cạnh màn hình',
    edgeLeft: 'Trái',
    edgeRight: 'Phải',
    theme: 'Giao diện',
    themeSystem: 'Theo hệ thống',
    themeDark: 'Tối',
    themeLight: 'Sáng',
    sourcesLegend: 'Nguồn nhạc (không quảng cáo)',
    srcYoutube: 'YouTube (qua yt-dlp)',
    srcLocal: 'File nhạc trên máy',
    quit: 'Thoát GNotch',
    speedTip: 'Tốc độ phát (bấm / lăn chuột / chuột phải = 1x)',
    empty: 'Trống',
    searching: 'Đang tìm…',
    resultsCount: n => `${n} kết quả`,
    noResults: 'Không tìm thấy bài nào',
    enableYtHint: 'Không tìm thấy · Thử bật YouTube trong ⚙ Cài đặt',
    loadingAudio: 'Đang lấy luồng audio…',
    addedQueue: 'Đã thêm vào hàng đợi',
    addQueue: 'Thêm vào hàng đợi',
    addPlaylist: 'Thêm vào playlist',
    removeQueue: 'Bỏ khỏi hàng đợi',
    removePlaylist: 'Bỏ khỏi playlist',
    promptPlaylist: names => `Thêm vào playlist nào?${names.length ? ' (' + names.join(', ') + ')' : ''}`,
    defaultPlaylist: 'Playlist của tôi',
    addedTo: n => `Đã thêm vào "${n}"`,
    deletePlaylist: n => `Xoá playlist "${n}"?`,
    noPlaylists: 'Chưa có playlist. Bấm ≡ ở một bài để tạo.',
    tracksCount: n => `${n} bài`,
    sourceErr: s => `Nguồn ${s} lỗi, đang thử nguồn khác…`,
    playFailed: 'Không phát được bài này, chuyển bài tiếp',
    ytReady: 'Phát trực tiếp YouTube sẵn sàng (đã có dự phòng yt-dlp).',
    ytMissing: 'Đang dùng luồng YouTube trực tiếp (chỉ tải yt-dlp nếu cần).',
    checkUpdate: 'Kiểm tra cập nhật',
    checkingUpdate: 'Đang kiểm tra…',
    upToDate: 'Đang dùng phiên bản mới nhất.',
    updateErr: 'Chưa có bản phát hành mới.',
    localLabel: 'Máy',
    secTrending: 'Đang thịnh hành',
    secNew: 'Mới nhất',
    secClassic: 'Cũ hơn',
    secMore: 'Kết quả khác',
    discoverStatus: 'Thịnh hành & Mới phát hành',
    shareTitle: 'Phát nhạc vào Mic / Voice',
    shareOff: 'TẮT',
    shareLive: 'ĐANG PHÁT',
    shareRefresh: 'Quét lại thiết bị âm thanh',
    shareVol: 'Âm lượng đồng đội',
    shareOut: 'Đầu ra',
    shareMixMic: 'Gộp mic của tôi + tự giảm nhạc khi nói',
    shareMic: 'Mic của tôi',
    shareTipBtn: 'Phát nhạc qua Discord / Messenger (bấm: bảng chỉnh • chuột phải: BẬT/TẮT)',
    shareMiniTip: 'Phát nhạc cho đồng đội nghe (BẬT/TẮT)',
    shareTip: 'Discord / Messenger: chọn Mic = CABLE Output & tắt Khử ồn để nhạc trong nhất.',
    shareSetupDesc: 'Cài VB-Cable miễn phí (chính chủ) để Discord, Messenger & game nghe được nhạc từ GNotch.',
    shareInstall: 'Cài VB-Cable (Miễn phí)',
    shareInstalling: 'Đang tải VB-Cable…',
    shareInstalledHint: 'Bấm Install trong cửa sổ hiện lên, xong bấm Quét lại.',
    shareSetupSteps: '1. Cài VB-Cable & bấm Quét lại • 2. Chọn Mic = CABLE Output trên Discord / Messenger',
    shareNeedCable: 'Chưa thấy cáp âm thanh ảo. Hãy cài VB-Cable trước.',
    shareNeedPerm: 'Hãy cho phép quyền Microphone để GNotch định tuyến nhạc sang CABLE Input.',
    shareNoMic: 'Đang phát nhạc (không gộp mic thật — đồng đội chỉ nghe nhạc).',
    shareErr: e => `Không thể phát vào mic: ${e}`,
    defaultMic: 'Microphone mặc định',
  },
};

const isPlainObj = v => Boolean(v) && typeof v === 'object' && !Array.isArray(v);
const rawSaved = store.get('settings', {});
const saved = isPlainObj(rawSaved) ? rawSaved : {};
const rawSources = isPlainObj(saved.sources) ? saved.sources : {};
const settings = Object.assign(
  {
    edge: 'left', topGap: 16, theme: 'system', lang: 'en', volume: 0.8, rate: 1,
    shareVol: 0.7, shareMixMic: true, shareSinkLabel: '', shareMicLabel: '',
  },
  saved,
  { sources: Object.assign({ local: true, youtube: true, audius: true, archive: true }, rawSources) },
);
if (!Number.isFinite(settings.topGap)) settings.topGap = 16;
if (!Number.isFinite(settings.volume)) settings.volume = 0.8;
settings.volume = Math.min(1, Math.max(0, settings.volume));
if (!Number.isFinite(settings.shareVol)) settings.shareVol = 0.7;
settings.shareVol = Math.min(1, Math.max(0, settings.shareVol));
// Migrate earlier installs where YouTube defaulted to off.
if (!settings.ytDefaultV2) {
  settings.sources.youtube = true;
  settings.ytDefaultV2 = true;
  store.set('settings', settings);
}
const saveSettings = () => store.set('settings', settings);
const isRight = () => settings.edge === 'right';
const root = document.documentElement;
const tr = (k, ...args) => {
  const dict = I18N[settings.lang] || I18N.en;
  const v = dict[k] ?? I18N.en[k] ?? k;
  return typeof v === 'function' ? v(...args) : v;
};
const sourceLabel = s => (s === 'local' ? tr('localLabel') : Sources[s]?.label || s);

function applyLang() {
  root.lang = settings.lang;
  document.querySelectorAll('[data-i18n]').forEach(el => (el.textContent = tr(el.dataset.i18n)));
  document.querySelectorAll('[data-i18n-title]').forEach(el => (el.title = tr(el.dataset.i18nTitle)));
  document.querySelectorAll('[data-i18n-placeholder]').forEach(el => (el.placeholder = tr(el.dataset.i18nPlaceholder)));
  renderNow();
  renderList();
  refreshYtHint();
  syncShareUI();
}

/* ---------- notch modes, smooth transitions & auto-hide ---------- */
// Logical window bounds per mode; dock height adapts to 3 buttons (1 monitor) or 4 buttons (2+ monitors).
let hasMultiDisplay = false;
function boundsFor(m) {
  const dockH = hasMultiDisplay ? 220 : 174;
  switch (m) {
    case 'collapsed':   return [26, hasMultiDisplay ? 206 : 160];
    case 'dock':        return [74, dockH];
    case 'mini':        return [228, dockH];
    case 'tabs':        return [136, dockH];
    case 'tabsBrowser': return [196, dockH];
    case 'display':     return [136, 220];
    case 'music':       return [436, 530];
    case 'settings':    return [374, 524];
    default:            return [74, dockH];
  }
}

let mode = 'collapsed';
let modeSeq = 0;
let collapseTimer = null;
let closeAnimTimer = null;
let handleHoverTimer = null;
let musicHoverTimer = null;
let tabHoverTimer = null;
let displayHoverTimer = null;
let sysMediaTimer = null;
let hold = 0;
let dragging = false;

const handleEl = $('#handle');
const shellEl = $('#shell');
const dockEl = $('#dock');

function replayAnim(el, cls = 'anim-in') {
  el.classList.remove(cls);
  void el.offsetWidth;
  el.classList.add(cls);
}

function syncButtons() {
  $('#btn-music').classList.toggle('active', mode === 'music' || mode === 'mini');
  $('#btn-tabs').classList.toggle('active', mode === 'tabs');
  $('#btn-display').classList.toggle('active', mode === 'display');
  $('#btn-settings').classList.toggle('active', mode === 'settings');
}

function finishCollapse() {
  modeSeq++;
  stopSysMediaPoll();
  hideBrowserTabs(false);
  mode = 'collapsed';
  shellEl.classList.remove('closing');
  shellEl.hidden = true;
  $('#slot-music').hidden = true;
  $('#slot-mini').hidden = true;
  $('#slot-tabs').hidden = true;
  $('#slot-display').hidden = true;
  $('#slot-settings').hidden = true;
  handleEl.hidden = false;
  syncButtons();
  const [w, h] = boundsFor('collapsed');
  invoke('set_bounds', { width: w, height: h, topGap: settings.topGap, right: isRight() });
}

async function setMode(next, force = false) {
  clearTimeout(closeAnimTimer);
  shellEl.classList.remove('closing');
  if (next === 'display' && !hasMultiDisplay) next = 'dock';
  if (next === mode && !force) return;

  const seq = ++modeSeq;
  const prev = mode;
  if (next === 'collapsed') {
    if (prev === 'collapsed') {
      finishCollapse();
      return;
    }
    shellEl.classList.add('closing');
    closeAnimTimer = setTimeout(finishCollapse, 105);
    return;
  }

  mode = next;
  const [w, h] = boundsFor(next);
  await invoke('set_bounds', { width: w, height: h, topGap: settings.topGap, right: isRight() });
  if (seq !== modeSeq) return; // superseded by a newer mode switch or collapse while resizing

  handleEl.hidden = true;
  shellEl.hidden = false;
  $('#slot-music').hidden = next !== 'music';
  $('#slot-mini').hidden = next !== 'mini';
  $('#slot-tabs').hidden = next !== 'tabs';
  $('#slot-display').hidden = next !== 'display';
  $('#slot-settings').hidden = next !== 'settings';

  if (prev === 'collapsed') {
    replayAnim(dockEl);
    syncDisplayStatus();
  }
  if (next === 'music') {
    replayAnim($('#slot-music .flyout'));
    startSysMediaPoll();
    if (!results.length && !$('#q').value.trim()) loadDiscover();
    setTimeout(() => $('#q').focus(), 30);
  } else {
    stopSysMediaPoll();
  }
  if (next === 'mini') {
    hideBrowserTabs(false);
    replayAnim($('#slot-mini .flyout'));
    renderNow();
  } else if (next === 'tabs') {
    hideBrowserTabs(false);
    replayAnim($('#slot-tabs .tabs-strip'));
    renderTabs();
  } else if (next === 'display') {
    hideBrowserTabs(false);
    replayAnim($('#slot-display .display-strip'));
    syncDisplayStatus();
  } else if (next === 'settings') {
    hideBrowserTabs(false);
    replayAnim($('#slot-settings .flyout'));
    refreshYtHint();
  } else if (next === 'dock' || next === 'music') {
    hideBrowserTabs(false);
  }
  syncButtons();
}

function cancelCollapse() {
  clearTimeout(collapseTimer);
  if (closeAnimTimer) {
    clearTimeout(closeAnimTimer);
    closeAnimTimer = null;
    shellEl.classList.remove('closing');
  }
}

function scheduleCollapse(ms = 1100) {
  if (hold || dragging) return;
  clearTimeout(collapseTimer);
  collapseTimer = setTimeout(() => setMode('collapsed'), ms);
}

/* ---------- vertical drag (works on both collapsed handle and expanded dock) ---------- */
let dragActive = false;
let dragTarget = null;
let dragPointerId = null;
let dragStartY = 0;
let dragStartTop = 16;
let dragMoved = false;
let dragRaf = 0;
let pendingTop = 16;
let suppressDockClick = false;

handleEl.addEventListener('mouseenter', e => {
  if (dragging || dragActive || (e.buttons & 1)) return;
  cancelCollapse();
  clearTimeout(handleHoverTimer);
  // Give the user enough time (~400ms) to grab & drag the handle before auto-expanding.
  handleHoverTimer = setTimeout(() => {
    if (!dragging && !dragActive && mode === 'collapsed') setMode('dock');
  }, 400);
});

handleEl.addEventListener('mouseleave', () => {
  clearTimeout(handleHoverTimer);
});

function beginDrag(el, e) {
  if (e.button !== 0) return;
  clearTimeout(handleHoverTimer);
  clearDockHoverTimers();
  cancelCollapse();
  dragActive = true;
  dragTarget = el;
  dragPointerId = e.pointerId;
  dragMoved = false;
  dragStartY = e.screenY;
  dragStartTop = settings.topGap;
  pendingTop = settings.topGap;
  if (el === handleEl) {
    dragging = true;
    handleEl.classList.add('dragging');
    handleEl.setPointerCapture(e.pointerId);
  }
}

handleEl.addEventListener('pointerdown', e => beginDrag(handleEl, e));
dockEl.addEventListener('pointerdown', e => beginDrag(dockEl, e));

window.addEventListener('pointermove', e => {
  if (!dragActive || e.pointerId !== dragPointerId) return;
  const dy = e.screenY - dragStartY;
  const threshold = dragTarget === handleEl ? 4 : 6;
  if (!dragMoved && Math.abs(dy) >= threshold) {
    dragMoved = true;
    dragging = true;
    clearTimeout(handleHoverTimer);
    clearDockHoverTimers();
    cancelCollapse();
    dragTarget.classList.add('dragging');
    try { dragTarget.setPointerCapture(e.pointerId); } catch { /* ignore */ }
  }
  if (!dragMoved) return;
  pendingTop = dragStartTop + dy;
  if (!dragRaf) {
    dragRaf = requestAnimationFrame(async () => {
      dragRaf = 0;
      try {
        settings.topGap = await invoke('set_y', { topGap: pendingTop });
      } catch { /* ignore */ }
    });
  }
});

function endDrag(e) {
  if (!dragActive || e.pointerId !== dragPointerId) return;
  const target = dragTarget;
  const moved = dragMoved;
  dragActive = false;
  dragging = false;
  dragTarget = null;
  dragPointerId = null;
  target.classList.remove('dragging');
  try {
    if (target.hasPointerCapture(e.pointerId)) target.releasePointerCapture(e.pointerId);
  } catch { /* ignore */ }
  if (moved) {
    saveSettings();
    if (target === dockEl) {
      suppressDockClick = true;
      setTimeout(() => { suppressDockClick = false; }, 120);
    }
  } else if (target === handleEl) {
    setMode('dock');
  }
}
window.addEventListener('pointerup', endDrag);
window.addEventListener('pointercancel', endDrag);

// Prevent a button click from firing right after dragging the expanded dock.
dockEl.addEventListener('click', e => {
  if (!suppressDockClick) return;
  e.preventDefault();
  e.stopImmediatePropagation();
  suppressDockClick = false;
}, true);

// Keep open while pointer is over the dock or active flyout; collapse quickly after pointer leaves.
document.addEventListener('mouseover', e => {
  if (dragging) return;
  if (e.target.closest('#handle, #dock, .flyout-slot')) {
    cancelCollapse();
  } else if (mode !== 'collapsed') {
    scheduleCollapse(1100);
  }
});
root.addEventListener('mouseleave', () => scheduleCollapse(1100));

function clearDockHoverTimers() {
  clearTimeout(musicHoverTimer);
  clearTimeout(tabHoverTimer);
  clearTimeout(displayHoverTimer);
}

// Square 1 (Music): hover pops out mini-player whenever a track is loaded (playing or paused); click toggles full search panel.
$('#btn-music').addEventListener('mouseenter', () => {
  clearDockHoverTimers();
  if (dragging || dragActive || mode === 'music' || !current()) return;
  musicHoverTimer = setTimeout(() => {
    if (!dragging && !dragActive && mode !== 'music' && current()) setMode('mini');
  }, 120);
});
$('#btn-music').addEventListener('mouseleave', () => clearTimeout(musicHoverTimer));
$('#btn-music').onclick = () => {
  clearDockHoverTimers();
  setMode(mode === 'music' ? 'dock' : 'music');
};

// Square 2 (Open Tabs): hover pops out vertical icon-only strip level with dock.
$('#btn-tabs').addEventListener('mouseenter', () => {
  clearDockHoverTimers();
  if (dragging || dragActive) return;
  tabHoverTimer = setTimeout(() => {
    if (!dragging && !dragActive) setMode('tabs');
  }, 120);
});
$('#btn-tabs').addEventListener('mouseleave', () => clearTimeout(tabHoverTimer));
$('#btn-tabs').onclick = () => {
  clearDockHoverTimers();
  setMode('tabs', true);
};

// Square 3 (Display Switcher): shown only when 2+ physical monitors are connected.
let lastDisplayMode = '';
function applyDisplayStatus(st) {
  if (!st) return;
  const multi = st.connected >= 2;
  const changed = multi !== hasMultiDisplay;
  const modeChanged = Boolean(st.mode) && Boolean(lastDisplayMode) && st.mode !== lastDisplayMode;
  if (st.mode) lastDisplayMode = st.mode;
  hasMultiDisplay = multi;
  document.body.classList.toggle('has-multi-display', multi);
  $('#btn-display').hidden = !multi;
  document.querySelectorAll('.disp-btn').forEach(b => {
    b.classList.toggle('active', Boolean(st.mode) && b.dataset.display === st.mode);
  });
  if (!multi && mode === 'display') {
    setMode('dock', true);
    return;
  }
  if (changed || modeChanged) {
    mainRailCtrl.update();
    browserRailCtrl.update();
    const key = mode === 'tabs' && browserTabsOpen ? 'tabsBrowser' : mode;
    const [w, h] = boundsFor(key);
    invoke('set_bounds', { width: w, height: h, topGap: settings.topGap, right: isRight() }).catch(() => {});
  }
}

async function syncDisplayStatus() {
  try {
    applyDisplayStatus(await invoke('get_display_status'));
  } catch { /* ignore */ }
}

if (window.__TAURI__.event?.listen) {
  window.__TAURI__.event.listen('display-changed', e => applyDisplayStatus(e.payload));
}

$('#btn-display').addEventListener('mouseenter', () => {
  clearDockHoverTimers();
  if (dragging || dragActive || !hasMultiDisplay) return;
  displayHoverTimer = setTimeout(() => {
    if (!dragging && !dragActive && hasMultiDisplay) setMode('display');
  }, 120);
});
$('#btn-display').addEventListener('mouseleave', () => clearTimeout(displayHoverTimer));
$('#btn-display').onclick = () => {
  clearDockHoverTimers();
  if (hasMultiDisplay) setMode('display', true);
};

document.querySelectorAll('.disp-btn').forEach(btn => {
  btn.onclick = async () => {
    cancelCollapse();
    const dm = btn.dataset.display;
    document.querySelectorAll('.disp-btn').forEach(b => b.classList.toggle('active', b === btn));
    await invoke('set_display_mode', { mode: dm }).catch(() => {});
    // Re-anchor GNotch onto the newly active primary monitor and refresh active topology.
    setTimeout(() => {
      const [w, h] = boundsFor(mode === 'tabs' && browserTabsOpen ? 'tabsBrowser' : mode);
      invoke('set_bounds', { width: w, height: h, topGap: settings.topGap, right: isRight() }).catch(() => {});
      syncDisplayStatus();
    }, 900);
  };
});

// Square 4 (Settings): click to toggle settings panel.
$('#btn-settings').onclick = () => {
  clearDockHoverTimers();
  setMode(mode === 'settings' ? 'dock' : 'settings');
};

function applyLook() {
  root.dataset.theme = settings.theme;
  document.body.classList.toggle('right', isRight());
}

/* ---------- helpers ---------- */
function el(tag, props = {}, ...kids) {
  const e = Object.assign(document.createElement(tag), props);
  e.append(...kids.filter(k => k != null));
  return e;
}
const APP_LOGO = 'logo.png';
function setImgWithFallback(img, src) {
  const useLogo = () => {
    img.onerror = null;
    img.classList.add('logo-fallback');
    img.src = APP_LOGO;
  };
  if (!src) {
    useLogo();
    return img;
  }
  img.classList.remove('logo-fallback');
  img.onerror = useLogo;
  img.src = src;
  return img;
}
function makeCoverImg(src, cls = 'thumb', alt = '') {
  const img = el('img', { className: cls, alt, loading: 'lazy' });
  return setImgWithFallback(img, src);
}

/* ---------- vertical icon-only open tabs switcher (smooth spring wheel scroll) ---------- */
const tabRail = $('#tab-icons');
const TAB_STEP = 46; // 40px icon + 6px gap

function makeSmoothRail(railEl, hintEl) {
  let target = 0, pos = 0, raf = 0;
  function updateHint() {
    const max = railEl.scrollHeight - railEl.clientHeight;
    hintEl.hidden = max <= 2;
    hintEl.style.opacity = railEl.scrollTop >= max - 2 ? '0.35' : '1';
  }
  function step() {
    const diff = target - pos;
    if (Math.abs(diff) < 0.4) {
      pos = target;
      railEl.scrollTop = pos;
      raf = 0;
      updateHint();
      return;
    }
    pos += diff * 0.24;
    railEl.scrollTop = pos;
    updateHint();
    raf = requestAnimationFrame(step);
  }
  railEl.addEventListener('wheel', e => {
    const max = railEl.scrollHeight - railEl.clientHeight;
    if (max <= 0) return;
    e.preventDefault();
    if (!raf) pos = railEl.scrollTop;
    const dir = Math.sign(e.deltaY);
    target = Math.max(0, Math.min(max, Math.round(target / TAB_STEP) * TAB_STEP + dir * TAB_STEP));
    if (!raf) raf = requestAnimationFrame(step);
  }, { passive: false });
  return {
    update: updateHint,
    reset() {
      cancelAnimationFrame(raf);
      raf = 0; target = 0; pos = 0;
      railEl.scrollTop = 0;
      updateHint();
    },
  };
}

const mainRailCtrl = makeSmoothRail(tabRail, $('#tabs-more'));
const browserSlot = $('#browser-slot');
const browserTabList = $('#browser-tab-list');
const browserRailCtrl = makeSmoothRail(browserTabList, $('#btabs-more'));
let browserHoverSeq = 0;
let browserHoverTimer = null;
let browserTabsOpen = false;
let activeBrowserHwnd = null;

const SITE_RULES = [
  [/\byoutube\b/i, 'youtube.com'],
  [/\bgithub\b|^[a-z0-9_-]+\/[a-z0-9_.-]+/i, 'github.com'],
  [/\breddit\b|\br\/[a-z0-9_]+/i, 'reddit.com'],
  [/\bfacebook\b/i, 'facebook.com'],
  [/\bmessenger\b/i, 'messenger.com'],
  [/\binstagram\b/i, 'instagram.com'],
  [/\btiktok\b/i, 'tiktok.com'],
  [/\bchatgpt\b|\bopenai\b/i, 'chatgpt.com'],
  [/\bclaude\b/i, 'claude.ai'],
  [/\bgemini\b/i, 'gemini.google.com'],
  [/\bgmail\b|@gmail\.com/i, 'mail.google.com'],
  [/\bgoogle docs\b/i, 'docs.google.com'],
  [/\bgoogle drive\b/i, 'drive.google.com'],
  [/\bgoogle\b/i, 'google.com'],
  [/\bdiscord\b/i, 'discord.com'],
  [/\btwitch\b/i, 'twitch.tv'],
  [/\bnetflix\b/i, 'netflix.com'],
  [/\bspotify\b/i, 'spotify.com'],
  [/\bsoundcloud\b/i, 'soundcloud.com'],
  [/\bshopee\b/i, 'shopee.vn'],
  [/\bzalo\b/i, 'zalo.me'],
  [/\bnotion\b/i, 'notion.so'],
  [/\bfigma\b/i, 'figma.com'],
  [/\bcanva\b/i, 'canva.com'],
  [/\bstack overflow\b/i, 'stackoverflow.com'],
  [/\bwikipedia\b/i, 'wikipedia.org'],
  [/\bvoz\b/i, 'voz.vn'],
  [/\btft\b|\bteamfight tactics\b/i, 'teamfighttactics.leagueoflegends.com'],
  [/\bsteam\b/i, 'store.steampowered.com'],
  [/\bvercel\b/i, 'vercel.com'],
  [/\bcloudflare\b/i, 'cloudflare.com'],
  [/\bx\b|\btwitter\b/i, 'x.com'],
];
const BADGE_COLORS = [
  'linear-gradient(135deg,#38bdf8,#6366f1)',
  'linear-gradient(135deg,#a855f7,#ec4899)',
  'linear-gradient(135deg,#34d399,#0ea5e9)',
  'linear-gradient(135deg,#fb923c,#f43f5e)',
  'linear-gradient(135deg,#60a5fa,#8b5cf6)',
];

function makeTabBadge(title) {
  let h = 0;
  for (let i = 0; i < title.length; i++) h = (h * 31 + title.charCodeAt(i)) | 0;
  const words = title.replace(/[^\p{L}\p{N}\s]/gu, ' ').trim().split(/\s+/).filter(Boolean);
  const abbr = words.length >= 2
    ? (words[0][0] + words[1][0]).toUpperCase()
    : (words[0] || title || '?').slice(0, 2).toUpperCase();
  const badge = el('span', { className: 'site-badge', textContent: abbr });
  badge.style.background = BADGE_COLORS[Math.abs(h) % BADGE_COLORS.length];
  return badge;
}

function browserTabIcon(title) {
  const hit = SITE_RULES.find(([re]) => re.test(title));
  if (!hit) return makeTabBadge(title);
  const img = el('img', {
    src: `https://www.google.com/s2/favicons?sz=64&domain=${hit[1]}`,
    alt: title,
  });
  img.onerror = () => img.replaceWith(makeTabBadge(title));
  return img;
}

function hideBrowserTabs(resize = true) {
  clearTimeout(browserHoverTimer);
  browserHoverSeq++;
  activeBrowserHwnd = null;
  tabRail.querySelectorAll('.tab-ico.expanded').forEach(b => b.classList.remove('expanded'));
  if (!browserTabsOpen) return;
  browserTabsOpen = false;
  browserSlot.hidden = true;
  if (resize && mode === 'tabs') {
    const [w, h] = boundsFor('tabs');
    invoke('set_bounds', { width: w, height: h, topGap: settings.topGap, right: isRight() });
  }
}

async function showBrowserTabs(winInfo, btnEl) {
  if (activeBrowserHwnd === winInfo.hwnd && browserTabsOpen) return;
  const seq = ++browserHoverSeq;
  const tabs = await invoke('list_browser_tabs', { hwnd: winInfo.hwnd }).catch(() => []);
  if (seq !== browserHoverSeq || mode !== 'tabs') return;
  if (!tabs || tabs.length <= 1) {
    hideBrowserTabs(true);
    return;
  }

  activeBrowserHwnd = winInfo.hwnd;
  tabRail.querySelectorAll('.tab-ico.expanded').forEach(b => b.classList.remove('expanded'));
  btnEl.classList.add('expanded');

  const [w, h] = boundsFor('tabsBrowser');
  await invoke('set_bounds', { width: w, height: h, topGap: settings.topGap, right: isRight() });
  if (seq !== browserHoverSeq || mode !== 'tabs') return;

  browserTabList.replaceChildren(...tabs.map((t, idx) => {
    const btn = el(
      'button',
      { className: `tab-ico${t.active ? ' active-tab' : ''}`, title: t.title },
      browserTabIcon(t.title),
    );
    btn.onclick = () => {
      cancelCollapse();
      browserTabList.querySelectorAll('.tab-ico.active-tab').forEach(b => b.classList.remove('active-tab'));
      btn.classList.add('active-tab');
      invoke('select_browser_tab', { hwnd: winInfo.hwnd, index: t.index });
    };
    const li = el('li', {}, btn);
    li.style.animationDelay = `${Math.min(idx, 3) * 35}ms`;
    return li;
  }));
  const wasOpen = browserTabsOpen;
  browserTabsOpen = true;
  browserSlot.hidden = false;
  browserRailCtrl.reset();
  if (!wasOpen) replayAnim(browserSlot.querySelector('.browser-tabs'));
}

async function renderTabs() {
  const wins = await invoke('list_windows');
  if (!wins.length) {
    tabRail.replaceChildren(el('li', { className: 'tab-empty', textContent: tr('empty') }));
    $('#tabs-more').hidden = true;
    return;
  }
  tabRail.replaceChildren(...wins.map((w, idx) => {
    const label = w.exe ? `${w.title} (${w.exe})` : w.title;
    const inner = setImgWithFallback(el('img', { alt: w.exe || w.title }), w.icon);
    const btn = el('button', { className: 'tab-ico', title: label }, inner);
    btn.onclick = () => {
      cancelCollapse();
      invoke('activate_window', { hwnd: w.hwnd });
    };
    btn.addEventListener('mouseenter', () => {
      clearTimeout(browserHoverTimer);
      if (!w.is_browser) {
        hideBrowserTabs(true);
        return;
      }
      browserHoverTimer = setTimeout(() => showBrowserTabs(w, btn), 70);
    });
    btn.addEventListener('mouseleave', () => clearTimeout(browserHoverTimer));
    const li = el('li', {}, btn);
    li.style.animationDelay = `${Math.min(idx, 3) * 35}ms`;
    return li;
  }));
  mainRailCtrl.reset();
}

/* ---------- music ---------- */
const audio = $('#audio');
const validTrack = t => isPlainObj(t) && typeof t.id === 'string' && typeof t.title === 'string' && Boolean(Sources[t.source]);
const cleanTracks = v => (Array.isArray(v) ? v.filter(validTrack) : []);
const cleanPlaylists = v => {
  const out = {};
  if (!isPlainObj(v)) return out;
  for (const [k, arr] of Object.entries(v)) {
    if (!['__proto__', 'constructor', 'prototype', 'toString', 'valueOf'].includes(k)) {
      out[k] = cleanTracks(arr);
    }
  }
  return out;
};
let results = cleanTracks(store.get('lastResults', []));
let queue = cleanTracks(store.get('queue', []));
const rawQi = store.get('qi', -1);
let qi = Number.isInteger(rawQi) && rawQi >= -1 && rawQi < queue.length ? rawQi : -1;
let favs = cleanTracks(store.get('favs', []));
let playlists = cleanPlaylists(store.get('playlists', {}));
let view = 'results', openList = null;

const current = () => queue[qi];
const isFav = t => favs.some(f => f.id === t.id);
const status = msg => ($('#status').textContent = msg || '');
function saveQueue() { store.set('queue', queue); store.set('qi', qi); }

function toggleFav(t) {
  favs = isFav(t) ? favs.filter(f => f.id !== t.id) : [...favs, t];
  store.set('favs', favs); renderList(); renderNow();
}

function addToPlaylist(t) {
  hold++;
  const names = Object.keys(playlists);
  const raw = prompt(tr('promptPlaylist', names), names[0] || tr('defaultPlaylist'));
  hold--;
  const name = raw ? raw.trim() : '';
  if (!name || ['__proto__', 'constructor', 'prototype', 'toString', 'valueOf'].includes(name)) return;
  if (!Object.prototype.hasOwnProperty.call(playlists, name) || !Array.isArray(playlists[name])) {
    playlists[name] = [];
  }
  playlists[name].push(t);
  store.set('playlists', playlists);
  status(tr('addedTo', name));
}

function formatViews(n) {
  if (!Number.isFinite(n) || n <= 0) return '';
  if (n >= 1e9) return `${(n / 1e9).toFixed(1).replace(/\.0$/, '')}B`;
  if (n >= 1e6) return `${(n / 1e6).toFixed(1).replace(/\.0$/, '')}M`;
  if (n >= 1e3) return `${Math.round(n / 1e3)}K`;
  return String(n);
}

function formatAge(d) {
  if (!Number.isFinite(d) || d < 0) return '';
  if (d === 0) return 'new';
  if (d < 7) return `${d}d`;
  if (d < 30) return `${Math.floor(d / 7)}w`;
  if (d < 365) return `${Math.max(1, Math.floor(d / 30))}mo`;
  return `${Math.floor(d / 365)}y`;
}

function trackSubtitle(t) {
  const parts = [];
  if (t.artist) parts.push(t.artist);
  const v = formatViews(t.plays);
  if (v) parts.push(v);
  const age = t.ageDays != null ? formatAge(t.ageDays) : '';
  if (age) parts.push(age);
  return parts.join(' · ');
}

function trackItem(t, list, i) {
  const acts = el('div', { className: 'acts' });
  const btn = (txt, title, fn) => acts.append(el('button', { textContent: txt, title, onclick: e => { e.stopPropagation(); fn(); } }));
  btn('+', tr('addQueue'), () => { queue.push(t); saveQueue(); status(tr('addedQueue')); });
  btn(isFav(t) ? '♥' : '♡', tr('fav'), () => toggleFav(t));
  btn('≡', tr('addPlaylist'), () => addToPlaylist(t));
  if (view === 'queue') btn('✕', tr('removeQueue'), () => { queue.splice(i, 1); if (i < qi) qi--; saveQueue(); renderList(); });
  if (openList) btn('✕', tr('removePlaylist'), () => { playlists[openList].splice(i, 1); store.set('playlists', playlists); renderList(); });

  const thumb = makeCoverImg(t.cover, 'thumb', t.title);
  const li = el('li', {}, thumb,
    el('div', { className: 'txt' }, el('div', { className: 't', textContent: t.title }),
      el('div', { className: 'a', textContent: trackSubtitle(t) })),
    acts);
  if (current()?.id === t.id) li.classList.add('playing');
  li.onclick = () => (view === 'queue' ? playAt(i) : playList(list, i));
  if (t.source === 'youtube') {
    let preTimer = null;
    li.addEventListener('mouseenter', () => {
      preTimer = setTimeout(() => prefetchTrack(t), 140);
    });
    li.addEventListener('mouseleave', () => clearTimeout(preTimer));
  }
  return li;
}

function renderList() {
  document.querySelectorAll('.subtabs button').forEach(b => b.classList.toggle('active', b.dataset.view === view));
  let items;
  if (view === 'playlists' && !openList) {
    const names = Object.keys(playlists);
    items = names.length ? names.map(n => {
      const firstCover = playlists[n]?.find(t => t?.cover)?.cover || '';
      const li = el('li', {}, makeCoverImg(firstCover, 'thumb', n), el('div', { className: 'txt' },
        el('div', { className: 't', textContent: n }), el('div', { className: 'a', textContent: tr('tracksCount', playlists[n].length) })));
      li.onclick = () => { openList = n; renderList(); };
      li.oncontextmenu = e => { e.preventDefault(); if (confirm(tr('deletePlaylist', n))) { delete playlists[n]; store.set('playlists', playlists); renderList(); } };
      return li;
    }) : [el('li', { className: 'muted', textContent: tr('noPlaylists') })];
  } else {
    const list = view === 'results' ? results : view === 'queue' ? queue : view === 'favs' ? favs : playlists[openList] || [];
    const distinctBuckets = new Set(list.map(t => t.bucket || 'more'));
    const showBuckets = view === 'results' && (
      list.some(t => t.bucket === 'trending')
      || (distinctBuckets.size >= 2 && list.some(t => t.bucket === 'new' || t.bucket === 'classic'))
    );
    items = [];
    let lastBucket = null;
    list.forEach((t, i) => {
      if (showBuckets) {
        const b = t.bucket || 'more';
        if (b !== lastBucket) {
          lastBucket = b;
          const label = b === 'trending' ? tr('secTrending')
            : b === 'new' ? tr('secNew')
            : b === 'classic' ? tr('secClassic')
            : tr('secMore');
          items.push(el('li', { className: 'list-sec', textContent: label }));
        }
      }
      items.push(trackItem(t, list, i));
    });
    if (openList) {
      const back = el('li', { textContent: `← ${openList}` });
      back.onclick = () => { openList = null; renderList(); };
      items.unshift(back);
    }
    if (!list.length) items.push(el('li', { className: 'muted', textContent: tr('empty') }));
  }
  $('#list').replaceChildren(...items);
}
document.querySelectorAll('.subtabs button').forEach(b => (b.onclick = () => { view = b.dataset.view; openList = null; renderList(); }));

let searchSeq = 0;

async function loadDiscover() {
  const seq = ++searchSeq;
  const items = await discoverTracks(settings.sources).catch(() => []);
  if (seq !== searchSeq || $('#q').value.trim()) return;
  if (items.length) {
    results = items;
    status(tr('discoverStatus'));
    renderList();
  }
}

$('#search-form').onsubmit = async e => {
  e.preventDefault();
  const q = $('#q').value.trim();
  if (!q) {
    view = 'results'; openList = null;
    loadDiscover();
    return;
  }
  const seq = ++searchSeq;
  status(tr('searching'));
  view = 'results'; openList = null;
  const { items, errors } = await searchAll(q, settings.sources);
  if (seq !== searchSeq) return;
  results = items;
  store.set('lastResults', results);
  if (results.length) {
    status(tr('resultsCount', results.length));
  } else if (errors.length) {
    status(errors[0]);
  } else if (!settings.sources.youtube) {
    status(tr('enableYtHint'));
  } else {
    status(tr('noResults'));
  }
  renderList();
};

let playSeq = 0;
let erroredSeq = -1;
let loadingTrack = false;

function stopAudioNow() {
  audio.pause();
  audio.removeAttribute('src');
  audio.load();
  setSeekUI(0, 0);
}

function playList(list, i) { queue = [...list]; playAt(i); }

async function playAt(i, retried = false) {
  if (i < 0 || i >= queue.length) return;
  const seq = ++playSeq;
  loadingTrack = true;
  stopAudioNow();
  qi = i; saveQueue();
  const t = current();
  renderNow(); renderList();
  try {
    const url = await Sources[t.source].url(t, retried);
    if (seq !== playSeq) return; // user switched tracks while stream URL was loading
    audio.src = url;
    audio.defaultPlaybackRate = settings.rate;
    audio.playbackRate = settings.rate;
    AudioFX.ensure(audio);
    loadingTrack = false;
    await audio.play();
    if (seq !== playSeq) return;
    status('');
    prefetchTrack(queue[qi + 1]);
  } catch (err) {
    if (seq === playSeq) loadingTrack = false;
    if (seq !== playSeq || err?.name === 'AbortError') return;
    onPlayError(retried, seq);
  }
}

async function onPlayError(retried, seq) {
  if (seq !== playSeq || erroredSeq === seq) return;
  erroredSeq = seq;
  const t = current();
  if (!t) return;
  if (!retried) {
    if (t.source === 'youtube') {
      ytUrlCache.delete(t.ytid);
      return playAt(qi, true); // retry the exact same YouTube song via yt-dlp fallback
    }
    status(tr('sourceErr', sourceLabel(t.source)));
    const alt = await findAlternative(t, settings.sources);
    if (seq !== playSeq) return; // user switched tracks while searching fallback
    if (alt) { queue[qi] = alt; return playAt(qi, true); }
  }
  if (seq !== playSeq) return;
  status(tr('playFailed'));
  next();
}
audio.onerror = () => {
  if (audio.getAttribute('src')) onPlayError(false, playSeq);
};

function next() { if (qi < queue.length - 1) playAt(qi + 1); }
function prev() { if (audio.currentTime > 3) audio.currentTime = 0; else if (qi > 0) playAt(qi - 1); }
function togglePlay() {
  if (loadingTrack) return;
  if (!audio.getAttribute('src') && current()) return playAt(qi);
  if (audio.paused) {
    AudioFX.ensure(audio);
    audio.play();
  } else {
    audio.pause();
  }
}

const ICON_PLAY = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M8 5.5v13l10.5-6.5z" fill="currentColor"/></svg>';
const ICON_PAUSE = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7 5h3.5v14H7zm6.5 0H17v14h-3.5z" fill="currentColor"/></svg>';
let seeking = false;

function fmtTime(sec) {
  if (!Number.isFinite(sec) || sec < 0) return '0:00';
  const s = Math.floor(sec);
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const r = String(s % 60).padStart(2, '0');
  return h ? `${h}:${String(m).padStart(2, '0')}:${r}` : `${m}:${r}`;
}

function setSeekUI(cur, dur) {
  const pct = dur > 0 ? Math.max(0, Math.min(100, (cur / dur) * 100)) : 0;
  const v = Math.round(pct * 10);
  for (const el of [$('#seek'), $('#mini-seek')]) {
    el.value = v;
    el.style.setProperty('--pct', `${pct}%`);
  }
  const curStr = fmtTime(cur);
  const durStr = fmtTime(dur);
  $('#np-cur').textContent = curStr;
  $('#np-dur').textContent = durStr;
  $('#mini-cur').textContent = curStr;
  $('#mini-dur').textContent = durStr;
}

function syncProgress() {
  if (seeking) return;
  const dur = Number.isFinite(audio.duration) ? audio.duration : 0;
  setSeekUI(audio.currentTime || 0, dur);
}

function syncPlayIcons() {
  const playing = !audio.paused;
  $('#play').textContent = playing ? '⏸' : '▶';
  $('#mini-play').innerHTML = playing ? ICON_PAUSE : ICON_PLAY;
  $('#btn-music').classList.toggle('playing', playing);
}

function renderNow() {
  const t = current();
  $('#np-title').textContent = t?.title || tr('notPlaying');
  $('#np-artist').textContent = t?.artist || '';
  setImgWithFallback($('#cover'), t?.cover);
  setImgWithFallback($('#mini-cover'), t?.cover);
  $('#mini-art').title = t ? `${t.title}${t.artist ? ' — ' + t.artist : ''}` : tr('btnMusic');
  $('#fav-btn').textContent = t && isFav(t) ? '♥' : '♡';
  syncPlayIcons();
  syncProgress();
  if (t && 'mediaSession' in navigator) {
    const art = t.cover || new URL(APP_LOGO, location.href).href;
    navigator.mediaSession.metadata = new MediaMetadata({
      title: t.title, artist: t.artist || '', artwork: [{ src: art, sizes: '256x256' }],
    });
  }
}

$('#play').onclick = togglePlay;
$('#next').onclick = next;
$('#prev').onclick = prev;
$('#mini-play').onclick = () => { cancelCollapse(); togglePlay(); };
$('#mini-next').onclick = () => { cancelCollapse(); next(); };
$('#mini-prev').onclick = () => { cancelCollapse(); prev(); };
$('#mini-art').onclick = () => setMode('music');
$('#fav-btn').onclick = () => current() && toggleFav(current());
audio.onplay = () => { applyRate(settings.rate, false); syncPlayIcons(); };
audio.onpause = syncPlayIcons;
audio.onended = next;
audio.ontimeupdate = syncProgress;
audio.onloadedmetadata = () => { applyRate(settings.rate, false); syncProgress(); };
audio.ondurationchange = syncProgress;

/* ---------- playback speed (0.5x – 2x) ---------- */
const RATES = [0.5, 0.75, 1, 1.25, 1.5, 1.75, 2];

function applyRate(r, save = true) {
  const rate = RATES.includes(r) ? r : 1;
  settings.rate = rate;
  audio.defaultPlaybackRate = rate;
  audio.playbackRate = rate;
  AudioFX.setForRate(rate);
  const label = `${rate}x`;
  for (const b of [$('#rate-btn'), $('#mini-rate')]) {
    b.textContent = label;
    b.classList.toggle('fast', rate !== 1);
  }
  if (save) saveSettings();
}

for (const btn of [$('#rate-btn'), $('#mini-rate')]) {
  btn.onclick = () => {
    cancelCollapse();
    const idx = RATES.indexOf(settings.rate);
    applyRate(RATES[(idx + 1) % RATES.length]);
  };
  btn.oncontextmenu = e => {
    e.preventDefault();
    cancelCollapse();
    applyRate(1);
  };
  btn.addEventListener('wheel', e => {
    e.preventDefault();
    cancelCollapse();
    const idx = RATES.indexOf(settings.rate);
    const nextIdx = Math.max(0, Math.min(RATES.length - 1, idx + (e.deltaY < 0 ? 1 : -1)));
    applyRate(RATES[nextIdx]);
  }, { passive: false });
}
applyRate(settings.rate, false);

for (const slider of [$('#seek'), $('#mini-seek')]) {
  slider.addEventListener('pointerdown', () => { seeking = true; cancelCollapse(); });
  slider.addEventListener('input', e => {
    cancelCollapse();
    const dur = Number.isFinite(audio.duration) ? audio.duration : 0;
    const cur = (e.target.value / 1000) * dur;
    setSeekUI(cur, dur);
    if (dur > 0) audio.currentTime = cur;
  });
  const endSeek = () => { seeking = false; syncProgress(); };
  slider.addEventListener('pointerup', endSeek);
  slider.addEventListener('change', endSeek);
}
audio.volume = settings.volume;
$('#vol').value = settings.volume;
$('#vol').oninput = e => {
  settings.volume = +e.target.value;
  if (!AudioFX.setLocalVolume(settings.volume)) audio.volume = settings.volume;
  saveSettings();
};

/* ---------- Voice Chat Share (Discord / Messenger / in-game teammates) ---------- */
const shareOut = $('#share-out');
const VIRTUAL_OUT_RE = /cable input|vb-audio|voicemeeter|virtual audio|hi-fi cable|sonar.*mic|virtual cable/i;
const VIRTUAL_IN_RE = /cable output|voicemeeter out|virtual|stereo mix|what u hear/i;
let shareOutputs = [];
let shareMics = [];
let hasVirtualCable = false;

function setShareMsg(txt) {
  const m = $('#share-msg');
  m.hidden = !txt;
  m.textContent = txt || '';
}

function syncShareUI() {
  const live = AudioFX.isSharing();
  $('#share-btn').classList.toggle('live', live);
  $('#mini-share').classList.toggle('live', live);
  $('#share-toggle').classList.toggle('live', live);
  $('#share-toggle').textContent = live ? tr('shareLive') : tr('shareOff');
  $('#share-mic-row').hidden = !settings.shareMixMic;
}

async function ensureWebAudioDeviceLabels() {
  if (!navigator.mediaDevices?.enumerateDevices) return;
  const devs = await navigator.mediaDevices.enumerateDevices().catch(() => []);
  const hasLabels = devs.some(d => d.kind === 'audiooutput' && d.label);
  if (hasLabels) return;
  if (!navigator.mediaDevices.getUserMedia) return;
  // One-time prompt so WebView2 unlocks real output/input labels & setSinkId device IDs.
  hold++;
  try {
    const tmp = await navigator.mediaDevices.getUserMedia({ audio: true });
    tmp.getTracks().forEach(t => t.stop());
  } catch { /* user denied mic permission */ } finally {
    hold--;
  }
}

async function refreshShareDevices(unlockLabels = false) {
  setShareMsg('');
  const winAudio = await invoke('audio_outputs').catch(() => ({ outputs: [], has_virtual_cable: false }));
  hasVirtualCable = Boolean(winAudio.has_virtual_cable);

  if (unlockLabels && hasVirtualCable) {
    await ensureWebAudioDeviceLabels();
  }

  let outs = [];
  let mics = [];
  if (navigator.mediaDevices?.enumerateDevices) {
    const all = await navigator.mediaDevices.enumerateDevices().catch(() => []);
    outs = all.filter(d => d.kind === 'audiooutput' && d.deviceId && d.deviceId !== 'default' && d.deviceId !== 'communications');
    // Strictly exclude virtual outputs from mic list so a feedback loop is impossible.
    mics = all.filter(d => d.kind === 'audioinput' && d.deviceId && !VIRTUAL_IN_RE.test(d.label || ''));
    if (!hasVirtualCable && outs.some(d => VIRTUAL_OUT_RE.test(d.label || ''))) {
      hasVirtualCable = true;
    }
  }
  shareOutputs = outs;
  shareMics = mics;

  $('#share-ready').hidden = !hasVirtualCable;
  $('#share-setup').hidden = hasVirtualCable;

  if (hasVirtualCable) {
    const sinkSel = $('#share-sink');
    if (outs.length) {
      sinkSel.replaceChildren(...outs.map(d => el('option', { value: d.deviceId, textContent: d.label || 'Audio Output' })));
      const pick = outs.find(d => settings.shareSinkLabel && d.label === settings.shareSinkLabel)
        || outs.find(d => VIRTUAL_OUT_RE.test(d.label || ''))
        || outs[0];
      if (pick) sinkSel.value = pick.deviceId;
    } else {
      sinkSel.replaceChildren(el('option', { value: '', textContent: winAudio.virtual_name || 'CABLE Input' }));
    }

    const micSel = $('#share-mic');
    const seen = new Set(['', 'default', 'communications']);
    const realMics = mics.filter(d => {
      if (seen.has(d.deviceId)) return false;
      seen.add(d.deviceId);
      return true;
    });
    const opts = realMics.length
      ? realMics.map(d => el('option', { value: d.deviceId, textContent: d.label || 'Microphone' }))
      : [el('option', { value: '', textContent: tr('defaultMic') })];
    micSel.replaceChildren(...opts);
    // Prefer saved real hardware mic, else first non-virtual mic (never default to CABLE Output).
    const savedMic = realMics.find(d => settings.shareMicLabel && d.label === settings.shareMicLabel) || realMics[0];
    micSel.value = savedMic ? savedMic.deviceId : '';
  }
  syncShareUI();
}

async function toggleShare(fromMini = false) {
  if (AudioFX.isSharing()) {
    AudioFX.stopShare();
    setShareMsg('');
    syncShareUI();
    return;
  }
  await refreshShareDevices(true);
  if (!hasVirtualCable) {
    if (fromMini) await setMode('music');
    $('#share-box').hidden = false;
    setShareMsg(tr('shareNeedCable'));
    return;
  }
  const sinkId = $('#share-sink').value || shareOutputs.find(d => VIRTUAL_OUT_RE.test(d.label || ''))?.deviceId || '';
  if (!sinkId) {
    if (fromMini) await setMode('music');
    $('#share-box').hidden = false;
    setShareMsg(tr('shareNeedPerm'));
    syncShareUI();
    return;
  }
  const micId = $('#share-mic').value || '';
  try {
    const res = await AudioFX.startShare({
      audioEl: audio,
      outEl: shareOut,
      sinkId,
      volume: settings.shareVol,
      mixMic: settings.shareMixMic,
      micId,
    });
    setShareMsg(settings.shareMixMic && !res.micOk ? tr('shareNoMic') : '');
  } catch (e) {
    AudioFX.stopShare();
    setShareMsg(tr('shareErr', e?.message || e));
  }
  syncShareUI();
}

$('#share-vol').value = settings.shareVol;
$('#share-vol').oninput = e => {
  settings.shareVol = +e.target.value;
  AudioFX.setShareVolume(settings.shareVol);
  saveSettings();
};
$('#share-mix-mic').checked = !!settings.shareMixMic;
$('#share-mix-mic').onchange = async e => {
  settings.shareMixMic = e.target.checked;
  saveSettings();
  syncShareUI();
  if (AudioFX.isSharing()) {
    const ok = await AudioFX.setShareMic(settings.shareMixMic, $('#share-mic').value).catch(() => false);
    setShareMsg(settings.shareMixMic && !ok ? tr('shareNoMic') : '');
  }
};
$('#share-sink').onchange = async e => {
  const chosen = shareOutputs.find(d => d.deviceId === e.target.value);
  settings.shareSinkLabel = chosen?.label || '';
  saveSettings();
  if (AudioFX.isSharing()) await AudioFX.setShareSink(e.target.value).catch(() => {});
};
$('#share-mic').onchange = async e => {
  const chosen = shareMics.find(d => d.deviceId === e.target.value);
  settings.shareMicLabel = chosen?.label || '';
  saveSettings();
  if (AudioFX.isSharing() && settings.shareMixMic) {
    await AudioFX.setShareMic(true, e.target.value).catch(() => {});
  }
};

$('#share-btn').onclick = async () => {
  cancelCollapse();
  const box = $('#share-box');
  box.hidden = !box.hidden;
  if (!box.hidden) await refreshShareDevices(false);
};
$('#share-btn').oncontextmenu = e => {
  e.preventDefault();
  cancelCollapse();
  toggleShare(false);
};
$('#mini-share').onclick = () => { cancelCollapse(); toggleShare(true); };
$('#share-toggle').onclick = () => { cancelCollapse(); toggleShare(false); };
$('#share-refresh').onclick = () => refreshShareDevices(true);
$('#share-check').onclick = () => refreshShareDevices(true);
$('#share-close').onclick = () => { $('#share-box').hidden = true; };
$('#share-install').onclick = async () => {
  const btn = $('#share-install');
  btn.disabled = true;
  setShareMsg(tr('shareInstalling'));
  try {
    await invoke('install_vbcable');
    setShareMsg(tr('shareInstalledHint'));
  } catch (e) {
    setShareMsg(String(e));
  } finally {
    btn.disabled = false;
  }
};
syncShareUI();

if ('mediaSession' in navigator) {
  navigator.mediaSession.setActionHandler('play', togglePlay);
  navigator.mediaSession.setActionHandler('pause', () => audio.pause());
  navigator.mediaSession.setActionHandler('nexttrack', next);
  navigator.mediaSession.setActionHandler('previoustrack', prev);
}

/* ---------- Windows SMTC (control Spotify / browsers playing on this PC) ---------- */
async function refreshSysMedia() {
  try {
    const info = await invoke('system_media_info');
    const bar = $('#sys-media');
    if (!info) { bar.hidden = true; return; }
    bar.hidden = false;
    $('#sys-app').textContent = info.app;
    $('#sys-title').textContent = info.artist ? `${info.title} — ${info.artist}` : info.title;
    $('#sys-title').title = $('#sys-title').textContent;
    $('#sys-play').textContent = info.playing ? '⏸' : '▶';
  } catch { /* ignore */ }
}
function startSysMediaPoll() {
  stopSysMediaPoll();
  refreshSysMedia();
  sysMediaTimer = setInterval(refreshSysMedia, 1500);
}
function stopSysMediaPoll() {
  clearInterval(sysMediaTimer);
  sysMediaTimer = null;
}
async function sendSysCmd(cmd) {
  await invoke('system_media_cmd', { cmd }).catch(() => {});
  setTimeout(refreshSysMedia, 180);
}
$('#sys-prev').onclick = () => sendSysCmd('prev');
$('#sys-play').onclick = () => sendSysCmd('toggle');
$('#sys-next').onclick = () => sendSysCmd('next');

/* ---------- settings ---------- */
async function refreshYtHint() {
  const ok = await invoke('yt_available').catch(() => false);
  $('#yt-hint').textContent = ok ? tr('ytReady') : tr('ytMissing');
}
$('#set-lang').value = settings.lang;
$('#set-lang').onchange = e => {
  settings.lang = e.target.value;
  saveSettings();
  applyLang();
};
$('#set-edge').value = settings.edge;
$('#set-edge').onchange = async e => {
  settings.edge = e.target.value; saveSettings(); applyLook();
  const [w, h] = boundsFor(mode === 'tabs' && browserTabsOpen ? 'tabsBrowser' : mode);
  await invoke('set_bounds', { width: w, height: h, topGap: settings.topGap, right: isRight() });
};
$('#set-theme').value = settings.theme;
$('#set-theme').onchange = e => { settings.theme = e.target.value; saveSettings(); applyLook(); };
document.querySelectorAll('[data-src]').forEach(cb => {
  cb.checked = !!settings.sources[cb.dataset.src];
  cb.onchange = () => { settings.sources[cb.dataset.src] = cb.checked; saveSettings(); };
});
invoke('app_version').then(v => ($('#app-ver').textContent = `v${v}`)).catch(() => {});
$('#check-update').onclick = async () => {
  const msg = $('#update-msg');
  msg.hidden = false;
  msg.textContent = tr('checkingUpdate');
  try {
    const res = await invoke('check_update');
    msg.textContent = res === 'up_to_date' ? tr('upToDate') : `v${res}`;
  } catch {
    msg.textContent = tr('updateErr');
  }
};
invoke('plugin:autostart|is_enabled').then(v => ($('#set-autostart').checked = v)).catch(() => {});
$('#set-autostart').onchange = e => invoke(e.target.checked ? 'plugin:autostart|enable' : 'plugin:autostart|disable');
$('#quit').onclick = () => invoke('quit');

/* ---------- start ---------- */
applyLook();
applyLang();
syncDisplayStatus().finally(() => {
  if (mode === 'collapsed') finishCollapse();
});
