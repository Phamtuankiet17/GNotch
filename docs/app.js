// GNotch landing page: direct latest .exe resolver, bilingual EN/VI toggle, & live interactive notch demo.
(() => {
  const REPO = 'Phamtuankiet17/GNotch';
  const FALLBACK_URL = `https://github.com/${REPO}/releases/latest`;
  const $ = s => document.querySelector(s);

  const I18N = {
    en: {
      navDemo: 'Try it', navFeatures: 'Features', navGallery: 'Gallery', navInstall: 'Install', navFaq: 'FAQ', navDownload: 'Download',
      heroTitle: 'Tuck everything<br>into the edge.',
      heroSub: 'A lightweight (~60 MB RAM) Liquid Glass edge notch for Windows & gamers. Play ad-free music, share songs into Discord or Messenger, switch apps & browser tabs, and control dual monitors — without leaving your flow.',
      dlBtn: 'Download for Windows', howBtn: 'How to install', metaRam: '~60 MB RAM • Auto-updates', copyBtn: 'Copy', copied: 'Copied!',
      deskHint: '← Hover or click the edge bar to try GNotch',
      ctlMonOn: '2 Monitors: ON', ctlMonOff: '2 Monitors: OFF',
      ctlEdgeL: 'Edge: Left', ctlEdgeR: 'Edge: Right',
      ctlThemeD: 'Theme: Dark', ctlThemeL: 'Theme: Light',
      ctlTuck: 'Tuck / Expand',
      featHeading: 'Everything you need, tucked out of sight',
      f1t: 'Built for gamers (~60 MB RAM)',
      f1d: 'Runs quietly in a ~5 MB Rust binary with GPU acceleration disabled so it never eats FPS. Drag it anywhere along the edge to avoid your game HUD or minimap.',
      f2t: 'Ad-free Trending & New music',
      f2d: 'Search YouTube Music, local files, Audius, and Internet Archive with zero ads. Automatically surfaces Trending hits first, followed by New Releases, with studio audio mastering.',
      f3t: 'Share music into Discord & Messenger',
      f3d: 'Broadcast your music to teammates with a voice-codec optimized EQ, independent teammate volume, real mic mixing, and automatic -9 dB ducking whenever you make a callout.',
      f4t: 'Instant app & browser tab switcher',
      f4d: 'Hover to pop out running apps with real Win32 icons. Click once to focus or again to minimize, and hover Chrome, Edge, or Brave to jump straight to any open tab.',
      f5t: 'Smart multi-monitor display switch',
      f5d: 'Switch between Screen 1, Screen 2, Extend, and Duplicate on hover. Automatically appears when you connect a second monitor and hides cleanly on single-screen setups.',
      f6t: 'Tiny footprint & silent auto-updates',
      f6d: 'Just a ~2 MB installer and ~12 MB total on disk. Signed updates download and apply silently in the background — no GitHub visits or manual re-installs required.',
      galHeading: 'See GNotch in action',
      g1t: 'Hover the edge, everything slides out',
      g1d: 'Open the Liquid Glass dock, pop out the mini-player, jump across apps and browser tabs, switch displays, or search ad-free music — then let it tuck back automatically.',
      g2t: 'Clean Liquid Glass settings',
      g2d: 'Toggle Start with Windows, switch English or Vietnamese, pick Left or Right edge, Dark / Light / System themes, ad-free sources, and one-click update checks.',
      instHeading: 'Install in 15 seconds',
      step1: '<b>Download the installer</b> using the button on this page — it grabs the latest <code>GNotch_*_x64-setup.exe</code> (~2 MB) directly with no GitHub account or extra runtimes needed.',
      step2: '<b>Run the setup</b>. If Windows SmartScreen appears on first launch (GNotch is indie &amp; free, without a paid EV cert), click <b>More info</b> → <b>Run anyway</b>.',
      step3: '<b>Hover the left edge</b> to open GNotch — or drag the pull-handle up and down to place it wherever you like. Future updates install silently in the background.',
      dlNow: 'Download Installer (.exe)', allRel: 'All releases',
      voiceTitle: 'Sharing music in Discord / Messenger',
      voiceDesc: 'Want teammates to hear your music? Click the <b>Mic icon</b> inside GNotch\'s Music player:',
      v1: 'Click <b>Install VB-Cable (Free)</b> once if you don\'t have a virtual audio cable yet.',
      v2: 'Set <b>CABLE Output</b> as your Microphone in Discord, Messenger, or your game.',
      v3: 'Keep <b>Mix my mic + auto-duck</b> ON so teammates hear both your voice and music cleanly.',
      faqHeading: 'Frequently asked questions',
      q1: 'Does GNotch lower FPS in games?',
      a1: 'No. GNotch runs in a single compact Rust + WebView2 process using ~60 MB RAM with hardware GPU acceleration disabled, and stays tucked into a 10px edge handle until you hover it.',
      q2: 'Why does Windows SmartScreen show a warning on first install?',
      a2: 'GNotch is a free, open-source project without a paid Microsoft EV code-signing certificate. Click <b>More info → Run anyway</b>, or inspect the full source code and automated GitHub Actions builds anytime.',
      q3: 'Do I need to install Node.js, Rust, or yt-dlp?',
      a3: 'No. The Windows installer uses Windows\' built-in WebView2 and streams YouTube Music directly (~120 ms start time). If the direct stream ever fails, GNotch automatically fetches yt-dlp as a fallback.',
      q4: 'How do updates work?',
      a4: 'Every official build is cryptographically signed with Tauri Updater. GNotch checks for updates silently on launch and installs new releases automatically — you never need to re-download from GitHub.',
      q5: 'How do I uninstall GNotch?',
      a5: 'Open Windows <b>Settings → Apps → Installed apps</b>, find <b>GNotch</b>, and click <b>Uninstall</b>. Everything removes cleanly.',
      footTag: 'Free & Open-Source under MIT License', reportBug: 'Report a bug',
      downloadsSuffix: n => `${n.toLocaleString()} downloads`,
    },
    vi: {
      navDemo: 'Dùng thử', navFeatures: 'Tính năng', navGallery: 'Giao diện', navInstall: 'Cài đặt', navFaq: 'Hỏi đáp', navDownload: 'Tải về',
      heroTitle: 'Gom mọi tiện ích<br>vào cạnh màn hình.',
      heroSub: 'Thanh notch Liquid Glass siêu nhẹ (~60 MB RAM) dành cho Windows & game thủ. Nghe nhạc không quảng cáo, phát nhạc sang Discord / Messenger, chuyển app & tab trình duyệt và đổi chế độ 2 màn hình ngay tức thì.',
      dlBtn: 'Tải về cho Windows', howBtn: 'Hướng dẫn cài', metaRam: '~60 MB RAM • Tự động cập nhật', copyBtn: 'Sao chép', copied: 'Đã chép!',
      deskHint: '← Di chuột hoặc bấm thanh cạnh để dùng thử',
      ctlMonOn: '2 Màn hình: BẬT', ctlMonOff: '2 Màn hình: TẮT',
      ctlEdgeL: 'Cạnh: Trái', ctlEdgeR: 'Cạnh: Phải',
      ctlThemeD: 'Giao diện: Tối', ctlThemeL: 'Giao diện: Sáng',
      ctlTuck: 'Thu gọn / Mở',
      featHeading: 'Đủ mọi thứ bạn cần, gọn gàng không vướng mắt',
      f1t: 'Tối ưu cho game thủ (~60 MB RAM)',
      f1d: 'Chạy nền bằng Rust siêu nhẹ (~5 MB), tắt tăng tốc GPU nên không ăn FPS. Kéo lên/xuống tuỳ ý dọc cạnh màn hình để tránh che HUD hay minimap.',
      f2t: 'Nghe nhạc không quảng cáo (Trending & Mới)',
      f2d: 'Tìm nhạc từ YouTube Music, thư mục máy, Audius & Archive không quảng cáo. Luôn gợi ý bài đang thịnh hành trước rồi tới nhạc mới phát hành, tích hợp xử lý âm thanh tự động.',
      f3t: 'Phát nhạc cho đồng đội qua Discord / Messenger',
      f3d: 'Chia sẻ nhạc vào kênh voice với bộ lọc tối ưu cho codec giọng nói, chỉnh âm lượng riêng cho đồng đội, gộp mic thật và tự giảm nhạc -9 dB khi bạn nói.',
      f4t: 'Chuyển nhanh ứng dụng & tab trình duyệt',
      f4d: 'Di chuột để hiện icon các app đang mở (bấm lần 1 mở, lần 2 thu nhỏ); di vào Chrome, Edge hay Brave để chuyển thẳng sang từng tab đang mở.',
      f5t: 'Chuyển nhanh hiển thị nhiều màn hình',
      f5d: 'Đổi qua lại Chỉ màn 1, Chỉ màn 2, Mở rộng hoặc Nhân bản chỉ bằng một cú di chuột. Tự động hiện khi cắm màn hình thứ 2 và tự ẩn khi dùng 1 màn hình.',
      f6t: 'Siêu nhẹ & tự động cập nhật ngầm',
      f6d: 'Bộ cài chỉ ~2 MB, chiếm ~12 MB tổng cộng trên ổ đĩa. Bản mới có chữ ký bảo mật sẽ tự tải và cập nhật ngầm — không cần quay lại GitHub tải thủ công.',
      galHeading: 'Xem GNotch hoạt động',
      g1t: 'Di chuột vào cạnh, mọi thứ trượt ra mượt mà',
      g1d: 'Mở dock Liquid Glass, điều khiển mini-player, nhảy nhanh giữa các app/tab trình duyệt, chuyển màn hình hoặc tìm nhạc không quảng cáo rồi tự thu gọn lại.',
      g2t: 'Cài đặt tối giản, dễ dùng',
      g2d: 'Bật khởi động cùng Windows, đổi Anh / Việt, chọn cạnh Trái / Phải, giao diện Tối / Sáng / Hệ thống, quản lý nguồn nhạc và kiểm tra cập nhật.',
      instHeading: 'Cài đặt trong 15 giây',
      step1: '<b>Tải bộ cài trực tiếp</b> bằng nút Tải về trên trang này — nhận ngay file <code>GNotch_*_x64-setup.exe</code> (~2 MB) mà không cần vào GitHub hay cài thêm công cụ nào.',
      step2: '<b>Chạy file cài đặt</b>. Nếu Windows SmartScreen hiện cảnh báo ở lần đầu (dự án miễn phí chưa mua chứng chỉ EV trả phí), bấm <b>More info</b> → <b>Run anyway</b>.',
      step3: '<b>Di chuột vào cạnh trái</b> để mở GNotch — hoặc kéo thanh lên/xuống tới vị trí thuận tay. Mọi bản cập nhật sau này sẽ tự cài ngầm.',
      dlNow: 'Tải bộ cài (.exe)', allRel: 'Tất cả phiên bản',
      voiceTitle: 'Phát nhạc cho đồng đội trên Discord / Messenger',
      voiceDesc: 'Muốn đồng đội nghe nhạc cùng lúc chơi game? Bấm nút <b>Mic</b> trong trình phát nhạc của GNotch:',
      v1: 'Bấm <b>Cài VB-Cable (Miễn phí)</b> 1 lần duy nhất nếu máy chưa có cáp âm thanh ảo.',
      v2: 'Trong Discord, Messenger hoặc game, chọn Microphone là <b>CABLE Output</b>.',
      v3: 'Giữ bật <b>Gộp mic + tự giảm nhạc</b> để đồng đội nghe rõ cả giọng bạn lẫn nhạc.',
      faqHeading: 'Câu hỏi thường gặp',
      q1: 'Chạy GNotch khi chơi game có tụt FPS không?',
      a1: 'Không. GNotch dùng Rust + WebView2 đã tắt tăng tốc GPU, chỉ tốn khoảng ~60 MB RAM và thu gọn thành thanh 10px ở mép màn hình khi không dùng.',
      q2: 'Tại sao Windows SmartScreen hiện cảnh báo ở lần đầu cài?',
      a2: 'Vì GNotch là dự án mã nguồn mở miễn phí nên chưa mua chứng chỉ EV trả phí của Microsoft. Bạn bấm <b>More info → Run anyway</b> là cài được bình thường, toàn bộ mã nguồn đều công khai trên GitHub.',
      q3: 'Có cần cài Node.js, Rust hay yt-dlp trước không?',
      a3: 'Không cần. Bộ cài dùng sẵn WebView2 có trong Windows và phát trực tiếp luồng YouTube Music (~120ms); chỉ tự tải dự phòng yt-dlp nếu luồng trực tiếp bị lỗi.',
      q4: 'Khi có bản mới thì cập nhật kiểu gì?',
      a4: 'Mọi bản phát hành đều được ký số qua Tauri Updater. GNotch tự kiểm tra và cập nhật ngầm ở lần mở máy kế tiếp — bạn không cần tải lại từ GitHub.',
      q5: 'Gỡ cài đặt có sạch không?',
      a5: 'Vào <b>Settings → Apps → Installed apps</b> trên Windows, tìm <b>GNotch</b> và bấm <b>Uninstall</b> là gỡ sạch hoàn toàn.',
      footTag: 'Miễn phí & Mã nguồn mở (Giấy phép MIT)', reportBug: 'Báo lỗi',
      downloadsSuffix: n => `${n.toLocaleString()} lượt tải`,
    },
  };

  let lang = (localStorage.getItem('gnotch_web_lang') || (navigator.language?.startsWith('vi') ? 'vi' : 'en')) === 'vi' ? 'vi' : 'en';
  let latestDownloadUrl = FALLBACK_URL;
  let totalDownloads = 0;

  function applyLang() {
    const d = I18N[lang];
    document.documentElement.lang = lang;
    $('#lang-btn').textContent = lang === 'en' ? 'VI' : 'EN';
    document.querySelectorAll('[data-i18n]').forEach(el => {
      const k = el.dataset.i18n;
      if (d[k]) el.innerHTML = d[k];
    });
    document.querySelectorAll('[data-i18n-html]').forEach(el => {
      const k = el.dataset.i18nHtml;
      if (d[k]) el.innerHTML = d[k];
    });
    if (totalDownloads > 0) {
      $('#meta-dl-wrap').hidden = false;
      $('#meta-dl').textContent = d.downloadsSuffix(totalDownloads);
    }
    syncDemoCtlLabels();
  }

  $('#lang-btn').onclick = () => {
    lang = lang === 'en' ? 'vi' : 'en';
    localStorage.setItem('gnotch_web_lang', lang);
    applyLang();
  };

  // Resolve the direct .exe installer URL from GitHub Releases so visitors download in 1 click without visiting GitHub!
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
        $('#ver-pill').textContent = `${rel.tag_name} • Windows 10 / 11 • Free & Open-Source`;
        $('#meta-ver').textContent = rel.tag_name;
      }
      // Sum total downloads across recent releases (non-blocking)
      fetch(`https://api.github.com/repos/${REPO}/releases?per_page=30`)
        .then(x => x.ok ? x.json() : [])
        .then(list => {
          totalDownloads = list.reduce((acc, r) => acc + (r.assets || []).reduce((s, a) => s + (a.download_count || 0), 0), 0);
          if (totalDownloads > 0) {
            $('#meta-dl-wrap').hidden = false;
            $('#meta-dl').textContent = I18N[lang].downloadsSuffix(totalDownloads);
          }
        })
        .catch(() => {});
    } catch {
      // Fallback: use Tauri's static latest.json redirect (never rate-limited by GitHub API!)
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
            $('#ver-pill').textContent = `v${j.version} • Windows 10 / 11 • Free & Open-Source`;
            $('#meta-ver').textContent = `v${j.version}`;
          }
        }
      } catch { /* keep fallback releases/latest link */ }
    }
  }

  $('#copy-btn').onclick = async () => {
    try {
      await navigator.clipboard.writeText($('#ps-cmd').textContent);
      $('#copy-btn').textContent = I18N[lang].copied;
      setTimeout(() => ($('#copy-btn').textContent = I18N[lang].copyBtn), 1600);
    } catch { /* ignore */ }
  };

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

  dHandle.addEventListener('mouseenter', () => setDemoOpen(true));
  dHandle.onclick = () => setDemoOpen(true);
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
    b.addEventListener('mouseenter', () => {
      document.querySelectorAll('#d-tabs .d-rail:first-child .d-app').forEach(x => x.classList.toggle('active', x === b));
      $('#d-btabs').hidden = b.id !== 'd-chrome';
    });
  });

  function syncDemoCtlLabels() {
    const d = I18N[lang];
    $('#t-mon').textContent = twoMon ? d.ctlMonOn : d.ctlMonOff;
    $('#t-edge').textContent = rightEdge ? d.ctlEdgeR : d.ctlEdgeL;
    $('#t-theme').textContent = lightTheme ? d.ctlThemeL : d.ctlThemeD;
  }

  $('#t-mon').onclick = () => {
    twoMon = !twoMon;
    $('#t-mon').classList.toggle('on', twoMon);
    $('#t-mon').setAttribute('aria-pressed', String(twoMon));
    desk.classList.toggle('one-mon', !twoMon);
    $('#d-btn-disp').hidden = !twoMon;
    if (!twoMon && demoMode === 'display') setDemoMode('mini');
    dStatus.textContent = twoMon ? '2 Monitors detected • Display button shown' : '1 Monitor • Compact 3-button dock';
    syncDemoCtlLabels();
  };
  $('#t-edge').onclick = () => {
    rightEdge = !rightEdge;
    $('#t-edge').classList.toggle('on', rightEdge);
    desk.classList.toggle('right-edge', rightEdge);
    $('#d-set-ed').textContent = rightEdge ? 'Right' : 'Left';
    syncDemoCtlLabels();
  };
  $('#t-theme').onclick = () => {
    lightTheme = !lightTheme;
    $('#t-theme').classList.toggle('on', lightTheme);
    desk.classList.toggle('light-mode', lightTheme);
    $('#d-set-th').textContent = lightTheme ? 'Light' : 'Dark';
    syncDemoCtlLabels();
  };
  $('#t-tuck').onclick = () => setDemoOpen(!demoOpen);

  setInterval(() => {
    if (!playing) return;
    prog = prog >= 98 ? 8 : prog + 0.8;
    $('#d-prog-bar').style.width = `${prog}%`;
  }, 600);

  applyLang();
  setDemoOpen(true);
  setDemoMode('mini');
  loadLatestRelease();
})();
