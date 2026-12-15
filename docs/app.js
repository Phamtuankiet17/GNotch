// GNotch landing page: direct latest .exe resolver & live interactive notch demo.
(() => {
  const REPO = 'Phamtuankiet17/GNotch';
  const FALLBACK_URL = `https://github.com/${REPO}/releases/latest`;
  const $ = s => document.querySelector(s);

  let latestDownloadUrl = FALLBACK_URL;

  // Resolve the direct .exe installer URL from GitHub Releases so visitors download in 1 click without visiting GitHub.
  async function loadLatestRelease() {
    try {
      const r = await fetch(`https://api.github.com/repos/${REPO}/releases/latest`, { signal: AbortSignal.timeout(6000) });
      if (!r.ok) throw new Error('API');
      const rel = await r.json();
      const exe = (rel.assets || []).find(a => /setup\.exe$/i.test(a.name)) || (rel.assets || []).find(a => /\.exe$/i.test(a.name));
      if (exe?.browser_download_url) {
        latestDownloadUrl = exe.browser_download_url;
        document.querySelectorAll('.dl-link').forEach(a => {
          a.href = latestDownloadUrl;
          a.setAttribute('download', exe.name);
        });
        const mb = (exe.size / (1024 * 1024)).toFixed(2);
        $('#meta-size').textContent = `${mb} MB installer`;
        $('#ps-cmd').textContent = `curl -L -o "$env:TEMP\\GNotch-setup.exe" "${latestDownloadUrl}"; & "$env:TEMP\\GNotch-setup.exe"`;
      }
      if (rel.tag_name) {
        $('#meta-ver').textContent = rel.tag_name;
      }
      fetch(`https://api.github.com/repos/${REPO}/releases?per_page=30`)
        .then(x => x.ok ? x.json() : [])
        .then(list => {
          const total = list.reduce((acc, r) => acc + (r.assets || []).reduce((s, a) => s + (a.download_count || 0), 0), 0);
          if (total > 0) {
            $('#meta-dl-wrap').hidden = false;
            $('#meta-dl').textContent = `${total.toLocaleString()} downloads`;
          }
        })
        .catch(() => {});
    } catch {
      try {
        const r = await fetch(`https://github.com/${REPO}/releases/latest/download/latest.json`, { signal: AbortSignal.timeout(5000) });
        if (r.ok) {
          const j = await r.json();
          const url = j.platforms?.['windows-x86_64']?.url;
          if (url) {
            latestDownloadUrl = url;
            document.querySelectorAll('.dl-link').forEach(a => (a.href = url));
          }
          if (j.version) {
            $('#meta-ver').textContent = `v${j.version}`;
          }
        }
      } catch { /* keep fallback releases/latest link */ }
    }
  }

  $('#copy-btn').onclick = async () => {
    try {
      await navigator.clipboard.writeText($('#ps-cmd').textContent);
      $('#copy-btn').textContent = 'Copied!';
      setTimeout(() => ($('#copy-btn').textContent = 'Copy'), 1600);
    } catch { /* ignore */ }
  };

  /* ---------- Responsive Mobile Navigation Drawer ---------- */
  const menuBtn = $('#nav-menu-btn');
  const navDrawer = $('#nav-drawer');
  if (menuBtn && navDrawer) {
    const setMenu = open => {
      navDrawer.hidden = !open;
      menuBtn.setAttribute('aria-expanded', String(open));
    };
    menuBtn.onclick = e => {
      e.stopPropagation();
      setMenu(navDrawer.hidden);
    };
    navDrawer.querySelectorAll('a').forEach(a => a.addEventListener('click', () => setMenu(false)));
    document.addEventListener('click', e => {
      if (!navDrawer.hidden && !navDrawer.contains(e.target) && !menuBtn.contains(e.target)) setMenu(false);
    });
    document.addEventListener('keydown', e => {
      if (e.key === 'Escape' && !navDrawer.hidden) setMenu(false);
    });
    window.addEventListener('resize', () => {
      if (window.innerWidth > 900 && !navDrawer.hidden) setMenu(false);
    });
  }

  /* ---------- Interactive GNotch Desktop Sandbox ---------- */
  const desk = $('#desk');
  const dHandle = $('#d-handle');
  const dShell = $('#d-shell');
  const dStatus = $('#desk-status');
  const dHint = $('#desk-hint');
  let demoOpen = true;
  let demoMode = 'mini';
  let twoMon = true;
  let rightEdge = false;
  let lightTheme = false;
  let playing = true;
  let sharing = false;
  const rates = [0.75, 1, 1.25, 1.5];
  let rateIdx = 1;
  let prog = 42;

  function setDemoOpen(open) {
    demoOpen = open;
    dHandle.hidden = open;
    dShell.hidden = !open;
    dHint.style.opacity = open ? '0' : '1';
    dHint.style.pointerEvents = open ? 'none' : 'auto';
    dStatus.textContent = open ? `GNotch • ${demoMode.toUpperCase()}` : 'GNotch • Tucked to edge';
  }

  function setDemoMode(m) {
    if (m === 'display' && !twoMon) m = 'mini';
    demoMode = m;
    if (!demoOpen) setDemoOpen(true);
    ['mini', 'tabs', 'display', 'settings'].forEach(k => {
      $(`#d-${k}`).hidden = k !== m;
    });
    document.querySelectorAll('#d-dock .d-btn').forEach(b => b.classList.toggle('active', b.dataset.dmode === m));
    dStatus.textContent = `GNotch • ${m === 'mini' ? 'Mini-Player' : m === 'tabs' ? 'Apps & Browser Tabs' : m === 'display' ? 'Display Switcher' : 'Settings'}`;
  }

  if (window.matchMedia('(hover: none)').matches) {
    const hintText = dHint.querySelector('span');
    if (hintText) hintText.textContent = 'Tap here to try GNotch';
  }
  dHandle.addEventListener('mouseenter', () => setDemoOpen(true));
  dHandle.onclick = () => setDemoOpen(true);
  dHint.onclick = () => setDemoOpen(true);
  document.querySelectorAll('#d-dock .d-btn').forEach(b => {
    b.addEventListener('mouseenter', () => {
      if (b.dataset.dmode !== 'settings') setDemoMode(b.dataset.dmode);
    });
    b.onclick = () => setDemoMode(b.dataset.dmode);
  });

  $('#d-play').onclick = () => {
    playing = !playing;
    $('#d-play').textContent = playing ? '⏸' : '▶';
    dStatus.textContent = playing ? 'Playing • Studio Mastering ON' : 'Paused';
  };
  $('#d-rate').onclick = () => {
    rateIdx = (rateIdx + 1) % rates.length;
    const r = rates[rateIdx];
    $('#d-rate').textContent = `${r}x`;
    dStatus.textContent = r < 1 ? `Speed ${r}x • Auto Slowed + Reverb` : `Speed ${r}x • Punchy Mastering`;
  };
  $('#d-share').onclick = () => {
    sharing = !sharing;
    $('#d-share').classList.toggle('on', sharing);
    dStatus.textContent = sharing ? 'Voice Chat Share LIVE • Auto-Duck ON' : 'Voice Chat Share OFF';
  };
  document.querySelectorAll('#d-display .d-app').forEach(b => {
    b.onclick = () => {
      document.querySelectorAll('#d-display .d-app').forEach(x => x.classList.toggle('active', x === b));
      dStatus.textContent = `Display → ${b.dataset.disp}`;
    };
  });
  document.querySelectorAll('#d-tabs .d-rail:first-child .d-app').forEach(b => {
    const selectTabApp = () => {
      document.querySelectorAll('#d-tabs .d-rail:first-child .d-app').forEach(x => x.classList.toggle('active', x === b));
      $('#d-btabs').hidden = b.id !== 'd-chrome';
    };
    b.addEventListener('mouseenter', selectTabApp);
    b.addEventListener('click', selectTabApp);
  });

  $('#t-mon').onclick = () => {
    twoMon = !twoMon;
    $('#t-mon').classList.toggle('on', twoMon);
    $('#t-mon').setAttribute('aria-pressed', String(twoMon));
    $('#t-mon').textContent = twoMon ? '2 Monitors: ON' : '2 Monitors: OFF';
    desk.classList.toggle('one-mon', !twoMon);
    $('#d-btn-disp').hidden = !twoMon;
    if (!twoMon && demoMode === 'display') setDemoMode('mini');
    dStatus.textContent = twoMon ? '2 Monitors detected • Display button shown' : '1 Monitor • Compact 3-button dock';
  };
  $('#t-edge').onclick = () => {
    rightEdge = !rightEdge;
    $('#t-edge').classList.toggle('on', rightEdge);
    $('#t-edge').textContent = rightEdge ? 'Edge: Right' : 'Edge: Left';
    desk.classList.toggle('right-edge', rightEdge);
    $('#d-set-ed').textContent = rightEdge ? 'Right' : 'Left';
  };
  $('#t-theme').onclick = () => {
    lightTheme = !lightTheme;
    $('#t-theme').classList.toggle('on', lightTheme);
    $('#t-theme').textContent = lightTheme ? 'Theme: Light' : 'Theme: Dark';
    desk.classList.toggle('light-mode', lightTheme);
    $('#d-set-th').textContent = lightTheme ? 'Light' : 'Dark';
  };
  $('#t-tuck').onclick = () => setDemoOpen(!demoOpen);

  setInterval(() => {
    if (!playing) return;
    prog = prog >= 98 ? 8 : prog + 0.8;
    $('#d-prog-bar').style.width = `${prog}%`;
  }, 600);

  setDemoOpen(false);
  loadLatestRelease();
})();
